use anyhow::{anyhow, Context, Result};
use arboard::ImageData;
use chrono::Local;
use image::{GenericImage, RgbaImage};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fs;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size};
use xcap::Monitor;

static SCREENSHOT_SESSION: LazyLock<Mutex<Option<ScreenshotSession>>> =
    LazyLock::new(|| Mutex::new(None));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenshotCapture {
    pub path: String,
    pub file_name: String,
    pub captured_at: String,
    pub width: u32,
    pub height: u32,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenshotSelection {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
struct ScreenshotSession {
    overlay_x: i32,
    overlay_y: i32,
}

#[derive(Debug, Clone)]
struct MonitorSnapshot {
    name: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    image: RgbaImage,
}

pub async fn begin_capture_session(app: AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || prepare_overlay(&app))
        .await
        .map_err(|error| anyhow!("Screenshot start task join failed: {error}"))?
}

pub async fn cancel_capture_session(app: AppHandle) -> Result<()> {
    clear_session();
    if let Some(window) = app.get_webview_window("capture") {
        let _ = window.hide();
    }
    let _ = app.emit("screenshot:cancelled", ());
    Ok(())
}

pub async fn complete_capture_session(
    app: AppHandle,
    selection: ScreenshotSelection,
) -> Result<ScreenshotCapture> {
    tauri::async_runtime::spawn_blocking(move || capture_selection(&app, selection))
        .await
        .map_err(|error| anyhow!("Screenshot capture task join failed: {error}"))?
}

fn prepare_overlay(app: &AppHandle) -> Result<()> {
    let bounds = virtual_desktop_bounds()?;
    let session = ScreenshotSession {
        overlay_x: bounds.x,
        overlay_y: bounds.y,
    };
    *SCREENSHOT_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = Some(session);

    let Some(window) = app.get_webview_window("capture") else {
        anyhow::bail!("Screenshot overlay window is not configured.");
    };

    window
        .set_position(Position::Physical(PhysicalPosition::new(
            bounds.x, bounds.y,
        )))
        .ok();
    window
        .set_size(Size::Physical(PhysicalSize::new(
            bounds.width,
            bounds.height,
        )))
        .ok();
    let _ = window.set_always_on_top(true);
    let _ = window.show();
    let _ = window.set_focus();
    let _ = app.emit(
        "screenshot:armed",
        serde_json::json!({
            "x": bounds.x,
            "y": bounds.y,
            "width": bounds.width,
            "height": bounds.height
        }),
    );
    Ok(())
}

fn capture_selection(app: &AppHandle, selection: ScreenshotSelection) -> Result<ScreenshotCapture> {
    let session = SCREENSHOT_SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| anyhow!("Screenshot session is not active."))?;

    let width = selection.width.round().max(1.0) as u32;
    let height = selection.height.round().max(1.0) as u32;
    if width < 4 || height < 4 {
        anyhow::bail!("Screenshot region is too small.");
    }

    let absolute_x = session.overlay_x + selection.x.round() as i32;
    let absolute_y = session.overlay_y + selection.y.round() as i32;

    let snapshot = capture_virtual_desktop()?;
    let crop_x = absolute_x - snapshot.origin_x;
    let crop_y = absolute_y - snapshot.origin_y;
    if crop_x < 0 || crop_y < 0 {
        anyhow::bail!("Screenshot region is outside the virtual desktop.");
    }

    let crop_x = crop_x as u32;
    let crop_y = crop_y as u32;
    if crop_x + width > snapshot.image.width() || crop_y + height > snapshot.image.height() {
        anyhow::bail!("Screenshot region exceeds the virtual desktop bounds.");
    }

    let image =
        image::imageops::crop_imm(&snapshot.image, crop_x, crop_y, width, height).to_image();
    write_image_to_clipboard(&image)?;

    let captured_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let display_name = snapshot
        .monitors
        .iter()
        .find(|monitor| {
            absolute_x >= monitor.x
                && absolute_y >= monitor.y
                && absolute_x < monitor.x + monitor.width as i32
                && absolute_y < monitor.y + monitor.height as i32
        })
        .map(|monitor| monitor.name.clone())
        .unwrap_or_else(|| "display".to_string());
    let file_name = format!(
        "voiceslate-{}-selection.png",
        Local::now().format("%Y%m%d-%H%M%S"),
    );
    let output_path = screenshot_output_dir(app)?.join(&file_name);
    image
        .save(&output_path)
        .with_context(|| format!("Failed to save screenshot to {}", output_path.display()))?;

    if let Some(window) = app.get_webview_window("capture") {
        let _ = window.hide();
    }
    clear_session();

    let capture = ScreenshotCapture {
        path: output_path.to_string_lossy().to_string(),
        file_name,
        captured_at,
        width,
        height,
        display_name,
    };
    let _ = app.emit("screenshot:capture", &capture);
    Ok(capture)
}

fn write_image_to_clipboard(image: &RgbaImage) -> Result<()> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|error| anyhow!("Failed to access clipboard: {error}"))?;
    clipboard
        .set_image(ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Owned(image.clone().into_raw()),
        })
        .map_err(|error| anyhow!("Failed to set clipboard image: {error}"))?;
    Ok(())
}

fn clear_session() {
    *SCREENSHOT_SESSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn screenshot_output_dir(app: &AppHandle) -> Result<PathBuf> {
    let base_dir = app
        .path()
        .app_data_dir()
        .or_else(|_| std::env::current_dir())
        .context("Failed to resolve an output directory for screenshots")?;
    let dir = base_dir.join("screenshots");
    fs::create_dir_all(&dir)
        .with_context(|| format!("Failed to create screenshot directory {}", dir.display()))?;
    Ok(dir)
}

fn virtual_desktop_bounds() -> Result<VirtualDesktopCapture> {
    capture_virtual_desktop()
}

fn capture_virtual_desktop() -> Result<VirtualDesktopCapture> {
    let monitors = Monitor::all().context("Failed to enumerate monitors")?;
    if monitors.is_empty() {
        anyhow::bail!("No monitors available for screenshot capture.");
    }

    let mut snapshots = Vec::new();
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;

    for monitor in monitors {
        let x = monitor.x().unwrap_or(0);
        let y = monitor.y().unwrap_or(0);
        let width = monitor.width().unwrap_or(0);
        let height = monitor.height().unwrap_or(0);
        let name = monitor
            .friendly_name()
            .or_else(|_| monitor.name())
            .unwrap_or_else(|_| "display".to_string());
        let image = monitor
            .capture_image()
            .with_context(|| format!("Failed to capture monitor {name}"))?;

        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + width as i32);
        max_y = max_y.max(y + height as i32);

        snapshots.push(MonitorSnapshot {
            name,
            x,
            y,
            width,
            height,
            image,
        });
    }

    let total_width = (max_x - min_x).max(1) as u32;
    let total_height = (max_y - min_y).max(1) as u32;
    let mut canvas = RgbaImage::new(total_width, total_height);
    for monitor in &snapshots {
        let offset_x = (monitor.x - min_x) as u32;
        let offset_y = (monitor.y - min_y) as u32;
        canvas
            .copy_from(&monitor.image, offset_x, offset_y)
            .with_context(|| format!("Failed to compose monitor {}", monitor.name))?;
    }

    Ok(VirtualDesktopCapture {
        x: min_x,
        y: min_y,
        width: total_width,
        height: total_height,
        origin_x: min_x,
        origin_y: min_y,
        image: canvas,
        monitors: snapshots,
    })
}

#[derive(Debug, Clone)]
struct VirtualDesktopCapture {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    origin_x: i32,
    origin_y: i32,
    image: RgbaImage,
    monitors: Vec<MonitorSnapshot>,
}

#[cfg(test)]
mod tests {
    use super::ScreenshotSelection;

    #[test]
    fn selection_serializes_and_deserializes() {
        let json = serde_json::to_string(&ScreenshotSelection {
            x: 12.5,
            y: 20.0,
            width: 320.0,
            height: 180.0,
        })
        .expect("serialize");
        let parsed: ScreenshotSelection = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.width.round() as u32, 320);
        assert_eq!(parsed.height.round() as u32, 180);
    }
}
