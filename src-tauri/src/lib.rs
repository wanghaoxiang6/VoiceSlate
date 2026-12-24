pub mod app_detector;
pub mod audio;
pub mod corpus;
pub mod experiments;
pub mod llm;
pub mod memory;
pub mod output;
pub mod pipeline;
pub mod quick_actions;
pub mod screenshot;
pub mod storage;
pub mod stt;
pub mod voice_identity;
pub mod voice_profile;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Emitter;
use tauri::Manager;
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_store::StoreExt;
use tracing_subscriber::EnvFilter;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Default cloud API base URL. Override with the `API_BASE_URL` environment variable.
pub const DEFAULT_API_BASE_URL: &str = "http://127.0.0.1:8788";
const LOCAL_BACKEND_BOOT_TIMEOUT_MS: u64 = 30_000;
const LOCAL_BACKEND_HEALTH_TIMEOUT_MS: u64 = 900;

/// Read the cloud API base URL from the environment, falling back to the compiled default.
pub fn api_base_url() -> String {
    std::env::var("API_BASE_URL").unwrap_or_else(|_| DEFAULT_API_BASE_URL.to_string())
}

fn should_boot_local_backend(base_url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(base_url) else {
        return false;
    };
    matches!(parsed.host_str(), Some("127.0.0.1" | "localhost"))
        && parsed.scheme() == "http"
        && parsed.port_or_known_default().unwrap_or(0) > 0
}

fn local_backend_health_url(base_url: &str) -> Option<String> {
    if !should_boot_local_backend(base_url) {
        return None;
    }
    Some(format!("{}/health", base_url.trim_end_matches('/')))
}

fn bundled_resource_path(
    app: &tauri::AppHandle,
    relative: impl AsRef<std::path::Path>,
) -> Option<std::path::PathBuf> {
    if let Ok(base) = app.path().resource_dir() {
        let candidate = base.join(relative.as_ref());
        if candidate.exists() {
            return Some(candidate);
        }
    }

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(exe_dir) = current_exe.parent() {
            let candidate = exe_dir.join("resources").join(relative.as_ref());
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    None
}

fn dev_project_path(relative: impl AsRef<std::path::Path>) -> Option<std::path::PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    let direct = cwd.join(relative.as_ref());
    if direct.exists() {
        return Some(direct);
    }
    let parent = cwd.parent()?.join(relative.as_ref());
    parent.exists().then_some(parent)
}

fn resolve_backend_script_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    bundled_resource_path(app, std::path::Path::new("backend").join("server.mjs"))
        .or_else(|| dev_project_path("resources/backend/server.mjs"))
}

fn resolve_backend_root_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    bundled_resource_path(app, "backend").or_else(|| dev_project_path("resources/backend"))
}

fn resolve_backend_node_path(app: &tauri::AppHandle) -> std::path::PathBuf {
    if let Ok(explicit) = std::env::var("VOICE_SLATE_BACKEND_NODE") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return std::path::PathBuf::from(trimmed);
        }
    }

    bundled_resource_path(app, std::path::Path::new("node-runtime").join("node.exe"))
        .or_else(|| {
            dev_project_path(
                std::path::Path::new("tools")
                    .join("node-runtime")
                    .join("node.exe"),
            )
        })
        .unwrap_or_else(|| std::path::PathBuf::from("node"))
}

async fn is_backend_healthy(health_url: &str) -> bool {
    let client = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap_or_default();
    match client
        .get(health_url)
        .timeout(Duration::from_millis(LOCAL_BACKEND_HEALTH_TIMEOUT_MS))
        .send()
        .await
    {
        Ok(response) => response.status().is_success(),
        Err(_) => false,
    }
}

fn spawn_local_backend_process(
    app: &tauri::AppHandle,
    data_dir: &std::path::Path,
    api_base: &str,
) -> anyhow::Result<()> {
    let script_path = resolve_backend_script_path(app)
        .ok_or_else(|| anyhow::anyhow!("local backend script was not found"))?;
    let backend_root = resolve_backend_root_path(app)
        .ok_or_else(|| anyhow::anyhow!("local backend root was not found"))?;
    let node_path = resolve_backend_node_path(app);

    let parsed = url::Url::parse(api_base)?;
    let host = parsed.host_str().unwrap_or("127.0.0.1").to_string();
    let port = parsed.port_or_known_default().unwrap_or(8788).to_string();

    let backend_data_dir = data_dir.join("cloud-backend");
    std::fs::create_dir_all(&backend_data_dir)?;
    let stdout_path = backend_data_dir.join("server.stdout.log");
    let stderr_path = backend_data_dir.join("server.stderr.log");
    let stdout = std::fs::File::create(stdout_path)?;
    let stderr = std::fs::File::create(stderr_path)?;

    let mut command = std::process::Command::new(node_path);
    command
        .arg(script_path)
        .current_dir(backend_root)
        .env("NO_PROXY", "127.0.0.1,localhost,::1")
        .env("STT_DEFAULT_PROVIDER", "cloud-opus")
        .env("CLOUD_STT_UPSTREAM_PROVIDER", "volcengine-flash")
        .env("VOICE_SLATE_BACKEND_HOST", host)
        .env("VOICE_SLATE_BACKEND_PORT", port)
        .env("VOICE_SLATE_BACKEND_URL", api_base)
        .env("VOICE_SLATE_BACKEND_DATA_DIR", &backend_data_dir)
        .stdin(std::process::Stdio::null())
        .stdout(stdout)
        .stderr(stderr);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
        .spawn()
        .map(|_| ())
        .map_err(|error| anyhow::anyhow!("failed to spawn local backend: {}", error))
}

fn ensure_local_backend_service(app: tauri::AppHandle, data_dir: std::path::PathBuf) {
    let api_base = api_base_url();
    let Some(health_url) = local_backend_health_url(&api_base) else {
        tracing::info!(
            "Skipping local backend bootstrap because API_BASE_URL is not local: {}",
            api_base
        );
        return;
    };

    tauri::async_runtime::spawn(async move {
        if is_backend_healthy(&health_url).await {
            tracing::info!("Local backend already healthy at {}", health_url);
            return;
        }

        match spawn_local_backend_process(&app, &data_dir, &api_base) {
            Ok(()) => tracing::info!("Spawned local backend bootstrap process"),
            Err(error) => {
                tracing::warn!("Failed to spawn local backend: {}", error);
                return;
            }
        }

        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(LOCAL_BACKEND_BOOT_TIMEOUT_MS) {
            if is_backend_healthy(&health_url).await {
                tracing::info!("Local backend became healthy at {}", health_url);
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        tracing::warn!(
            "Local backend did not become healthy within {} ms",
            LOCAL_BACKEND_BOOT_TIMEOUT_MS
        );
    });
}

#[cfg(target_os = "windows")]
fn set_windows_launcher_autostart(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let install_dir = exe
        .parent()
        .ok_or_else(|| "Failed to resolve VoiceSlate install directory".to_string())?;
    let launcher = install_dir.join("launch-voiceslate-local.vbs");
    if enabled && !launcher.is_file() {
        return Err("未找到启动脚本，请使用完整的 Windows 安装目录".into());
    }
    let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

    let status = if enabled {
        let value = format!("wscript.exe \"{}\"", launcher.display());
        std::process::Command::new("reg")
            .args(["add", run_key, "/v", "VoiceSlate", "/t", "REG_SZ", "/d"])
            .arg(value)
            .args(["/f"])
            .status()
            .map_err(|e| e.to_string())?
    } else {
        std::process::Command::new("reg")
            .args(["delete", run_key, "/v", "VoiceSlate", "/f"])
            .status()
            .map_err(|e| e.to_string())?
    };

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "Failed to update Windows startup registry, exit code {:?}",
            status.code()
        ))
    }
}

#[cfg(not(target_os = "windows"))]
fn set_platform_autostart(app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let autolaunch = app.autolaunch();
    if enabled {
        autolaunch.enable().map_err(|e| e.to_string())
    } else {
        autolaunch.disable().map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "windows")]
fn set_platform_autostart(_app: &tauri::AppHandle, enabled: bool) -> Result<(), String> {
    set_windows_launcher_autostart(enabled)
}

fn init_diagnostic_logging() {
    let log_dir = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        })
        .join("com.voiceslate.app")
        .join("logs");
    let _ = std::fs::create_dir_all(&log_dir);

    let file_appender = tracing_appender::rolling::daily(log_dir, "voiceslate.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    Box::leak(Box::new(guard));

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive(
                "voiceslate=debug"
                    .parse()
                    .expect("static directive is valid"),
            ),
        )
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();
}

/// Cached hotkey mode to avoid loading config from disk on every keypress.
/// Updated whenever config is saved.
struct HotkeyModeCache(Arc<Mutex<String>>);

/// Cached hotkey binding string so custom Windows hooks can follow changes.
struct HotkeyBindingCache(Arc<Mutex<String>>);

#[derive(Debug, Clone, Default)]
struct ShortcutBindings {
    record: String,
    translate: String,
    prompt: String,
    ask: String,
    screenshot: String,
    stop: String,
}

struct ShortcutBindingsCache(Arc<Mutex<ShortcutBindings>>);

#[derive(Debug, Clone)]
struct ActiveRecordingSession {
    action: ShortcutAction,
    start_binding: Option<String>,
}

struct ActiveRecordingSessionCache(Arc<Mutex<Option<ActiveRecordingSession>>>);

/// Whether hotkey handling is temporarily paused while recording settings shortcuts.
struct HotkeyPausedCache(Arc<AtomicBool>);

/// Suppress duplicate press events when multiple Windows hotkey paths fire at once.
struct HotkeyPressGuard(Arc<Mutex<Option<(String, Instant)>>>);

// 只处理同一次按下的首个事件，松开后立刻允许下一次。
#[cfg(target_os = "windows")]
static RIGHT_ALT_DOWN: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "windows")]
static LEFT_ALT_DOWN: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "windows")]
fn alt_edge(down: &AtomicBool, pressed: bool) -> bool {
    down.swap(pressed, Ordering::SeqCst) != pressed
}

#[cfg(target_os = "windows")]
static WINDOWS_ALT_HOOK_APP: LazyLock<Mutex<Option<tauri::AppHandle>>> =
    LazyLock::new(|| Mutex::new(None));

/// Cached close_to_tray setting to avoid blocking I/O in the window close handler.
struct CloseToTrayCache(Arc<Mutex<bool>>);

/// Session token for cloud providers. Set by the frontend after Better Auth login.
/// The Rust pipeline reads this when creating cloud STT/LLM providers.
pub struct SessionTokenStore(pub Arc<Mutex<String>>);

/// Managed tray icon handle for dynamic menu/tooltip updates.
pub struct TrayHandle {
    pub tray: Mutex<tauri::tray::TrayIcon>,
}

/// Persisted window position and size.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct WindowState {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// Build (or rebuild) the system tray menu based on current state.
fn build_tray_menu(
    app: &tauri::AppHandle,
    is_recording: bool,
    window_visible: bool,
) -> Result<Menu<tauri::Wry>, Box<dyn std::error::Error>> {
    let show_hide = MenuItem::with_id(
        app,
        "show_hide",
        if window_visible {
            "Hide Window"
        } else {
            "Show Window"
        },
        true,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let record = MenuItem::with_id(
        app,
        "record",
        if is_recording {
            "Stop Recording"
        } else {
            "Start Recording"
        },
        true,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let history = MenuItem::with_id(app, "history", "History", true, None::<&str>)?;
    let account = MenuItem::with_id(app, "account", "Account", true, None::<&str>)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let about = MenuItem::with_id(app, "about", "About VoiceSlate", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_hide, &sep1, &record, &sep2, &settings, &history, &account, &sep3, &about, &quit,
        ],
    )?;
    Ok(menu)
}

/// Rebuild the tray menu and update tooltip based on pipeline state.
pub fn refresh_tray(app: &tauri::AppHandle) {
    let is_recording = app
        .try_state::<pipeline::PipelineHandle>()
        .map(|p| p.current_state() == pipeline::PipelineState::Recording)
        .unwrap_or(false);
    let window_visible = app
        .get_webview_window("main")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);

    if let Some(tray_handle) = app.try_state::<TrayHandle>() {
        if let Ok(tray) = tray_handle.tray.lock() {
            if let Ok(menu) = build_tray_menu(app, is_recording, window_visible) {
                let _ = tray.set_menu(Some(menu));
            }
        }
    }
}

#[tauri::command]
async fn start_recording(
    app: tauri::AppHandle,
    state: tauri::State<'_, pipeline::PipelineHandle>,
) -> Result<(), String> {
    start_pipeline_session(&app, &state, ShortcutAction::Record, None).await
}

#[tauri::command]
fn cancel_growth_note(state: tauri::State<'_, pipeline::PipelineHandle>, key: String) {
    state.cancel_note(&key)
}

#[tauri::command]
fn growth_note_active(state: tauri::State<'_, pipeline::PipelineHandle>) -> bool {
    state.note_active()
}

#[tauri::command]
async fn start_growth_note(
    window: tauri::Window,
    state: tauri::State<'_, pipeline::PipelineHandle>,
    key: String,
) -> Result<(), String> {
    if window.label() != "main" || key.is_empty() {
        return Err("请从成长页面开始".into());
    }
    state.start_note(key).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn stop_recording(
    app: tauri::AppHandle,
    state: tauri::State<'_, pipeline::PipelineHandle>,
) -> Result<(), String> {
    stop_pipeline_session(&app, &state).await
}

#[tauri::command]
async fn run_text_command(
    text: String,
    state: tauri::State<'_, pipeline::PipelineHandle>,
) -> Result<(), String> {
    state
        .run_text_command(text)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn capture_screenshot(app: tauri::AppHandle) -> Result<(), String> {
    screenshot::begin_capture_session(app)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn complete_screenshot_capture(
    app: tauri::AppHandle,
    state: tauri::State<'_, storage::HistoryStore>,
    selection: screenshot::ScreenshotSelection,
) -> Result<screenshot::ScreenshotCapture, String> {
    let result = screenshot::complete_capture_session(app.clone(), selection)
        .await
        .map_err(|e| e.to_string());
    match &result {
        Ok(capture) => {
            let _ = state
                .record_screenshot_diagnostic("captured", Some(&capture.file_name))
                .await;
        }
        Err(error) => {
            let _ = state
                .record_screenshot_diagnostic("error", Some(error))
                .await;
        }
    }
    result
}

#[tauri::command]
async fn cancel_screenshot_capture(
    app: tauri::AppHandle,
    state: tauri::State<'_, storage::HistoryStore>,
) -> Result<(), String> {
    screenshot::cancel_capture_session(app)
        .await
        .map_err(|e| e.to_string())?;
    let _ = state
        .record_screenshot_diagnostic("cancelled", Some("selection_cancelled"))
        .await;
    Ok(())
}

#[tauri::command]
fn abort_recording(
    app: tauri::AppHandle,
    state: tauri::State<'_, pipeline::PipelineHandle>,
) -> Result<(), String> {
    tracing::warn!("abort_recording command invoked from frontend");
    state.abort();
    clear_active_recording_session(&app);
    Ok(())
}

#[tauri::command]
fn check_accessibility_permission() -> bool {
    pipeline::is_accessibility_trusted()
}

#[tauri::command]
fn request_accessibility_permission() -> bool {
    pipeline::request_accessibility_permission()
}

#[tauri::command]
async fn get_config(
    state: tauri::State<'_, storage::ConfigManager>,
) -> Result<storage::AppConfig, String> {
    state.load().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_config(
    app: tauri::AppHandle,
    state: tauri::State<'_, storage::ConfigManager>,
    cache: tauri::State<'_, HotkeyModeCache>,
    hotkey_cache: tauri::State<'_, HotkeyBindingCache>,
    bindings_cache: tauri::State<'_, ShortcutBindingsCache>,
    close_tray_cache: tauri::State<'_, CloseToTrayCache>,
    config: storage::AppConfig,
) -> Result<(), String> {
    let current = state.load().await.map_err(|e| e.to_string())?;
    let config = merge_config_update(&current, &config);
    validate_shortcut_uniqueness(&config)?;
    *cache.0.lock().unwrap_or_else(|e| e.into_inner()) = config.hotkey_mode.clone();
    *hotkey_cache.0.lock().unwrap_or_else(|e| e.into_inner()) = config.hotkey.clone();
    *bindings_cache.0.lock().unwrap_or_else(|e| e.into_inner()) =
        shortcut_bindings_from_config(&config);
    *close_tray_cache.0.lock().unwrap_or_else(|e| e.into_inner()) = config.close_to_tray;
    register_configured_shortcuts(&app, &config)?;
    state.save(&config).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn list_audio_input_devices() -> Result<Vec<String>, String> {
    use cpal::traits::{DeviceTrait, HostTrait};

    let host = cpal::default_host();
    let devices = host.input_devices().map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    for device in devices {
        if let Ok(name) = device.name() {
            if !name.trim().is_empty() && !names.iter().any(|item| item == &name) {
                names.push(name);
            }
        }
    }
    names.sort();
    Ok(names)
}

#[tauri::command]
async fn measure_audio_input_health(
    audio_input_device: Option<String>,
    duration_ms: Option<u64>,
) -> Result<crate::audio::AudioInputHealthReport, String> {
    let duration_ms = duration_ms.unwrap_or(5_000);
    tokio::task::spawn_blocking(move || {
        crate::audio::capture::measure_input_health(audio_input_device, duration_ms)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, PartialEq, Eq)]
enum SttProbeClassification {
    Reachable,
    ReachableButSampleRejected,
    AuthFailure,
    RequestFailure,
}

fn stt_probe_allows_sample_rejection(provider: &str) -> bool {
    matches!(
        provider,
        "volcengine-flash"
            | "volcengine-standard"
            | "glm-asr"
            | "openai-whisper"
            | "groq-whisper"
            | "siliconflow"
    )
}

fn stt_probe_contains_auth_error(details: &str) -> bool {
    let details = details.to_ascii_lowercase();
    [
        "unauthorized",
        "forbidden",
        "invalid api key",
        "incorrect api key",
        "authentication",
        "auth failed",
        "permission denied",
        "access denied",
        "token is invalid",
        "api key is invalid",
        "invalid app key",
        "invalid access key",
        "access key is invalid",
        "app key is invalid",
        "appkey",
        "accesskey",
        "signature mismatch",
    ]
    .iter()
    .any(|needle| details.contains(needle))
}

fn stt_probe_contains_sample_error(details: &str) -> bool {
    let details = details.to_ascii_lowercase();
    [
        "no valid speech",
        "normal silence audio",
        "audio too short",
        "empty audio",
        "empty file",
        "invalid audio",
        "invalid file",
        "unsupported audio",
        "unsupported file",
        "failed to decode audio",
        "could not parse audio",
        "wav",
        "sample rate",
        "duration",
        "file size",
        "too short",
        "silence",
    ]
    .iter()
    .any(|needle| details.contains(needle))
}

fn classify_stt_probe_response(
    provider: &str,
    status: u16,
    header_status: &str,
    header_message: &str,
    body: &str,
) -> SttProbeClassification {
    let details = format!("{header_status}\n{header_message}\n{body}");
    if status == 401 || status == 403 || stt_probe_contains_auth_error(&details) {
        return SttProbeClassification::AuthFailure;
    }

    if stt_probe_allows_sample_rejection(provider)
        && (matches!(header_status.trim(), "20000003" | "45000002")
            || stt_probe_contains_sample_error(&details))
    {
        return SttProbeClassification::ReachableButSampleRejected;
    }

    if !header_status.trim().is_empty() {
        if matches!(header_status.trim(), "20000000" | "20000001" | "20000002") {
            return SttProbeClassification::Reachable;
        }
        return SttProbeClassification::RequestFailure;
    }

    if (200..300).contains(&status) {
        return SttProbeClassification::Reachable;
    }

    SttProbeClassification::RequestFailure
}

fn format_probe_failure(
    status: u16,
    header_status: &str,
    header_message: &str,
    body: &str,
) -> String {
    let mut parts: Vec<String> = vec![format!("HTTP {status}")];
    if !header_status.trim().is_empty() {
        parts.push(format!("api_status={}", header_status.trim()));
    }
    if !header_message.trim().is_empty() {
        parts.push(header_message.trim().to_string());
    }
    let body = body.trim();
    if !body.is_empty() {
        let snippet: String = body.chars().take(160).collect();
        parts.push(snippet);
    }
    parts.join(" | ")
}

async fn ensure_stt_probe_success(provider: &str, resp: reqwest::Response) -> Result<(), String> {
    let status = resp.status().as_u16();
    let header_status = resp
        .headers()
        .get("X-Api-Status-Code")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let header_message = resp
        .headers()
        .get("X-Api-Message")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = resp.text().await.unwrap_or_default();

    match classify_stt_probe_response(provider, status, &header_status, &header_message, &body) {
        SttProbeClassification::Reachable | SttProbeClassification::ReachableButSampleRejected => {
            Ok(())
        }
        SttProbeClassification::AuthFailure | SttProbeClassification::RequestFailure => Err(
            format_probe_failure(status, &header_status, &header_message, &body),
        ),
    }
}

fn format_http_request_error(error: reqwest::Error) -> String {
    use std::error::Error as _;

    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_message = cause.to_string();
        if !message.contains(&cause_message) {
            message.push_str(": ");
            message.push_str(&cause_message);
        }
        source = cause.source();
    }
    message
}

async fn bench_volcengine_standard_probe(
    api_key: &str,
    body: &serde_json::Value,
) -> Result<u32, String> {
    let credentials =
        stt::volcengine::VolcengineCredentials::parse(api_key).map_err(|e| e.to_string())?;
    let client = reqwest::Client::new();
    let mut last_error = "Volcengine Standard probe failed".to_string();

    for resource_id in stt::volcengine::VOLCENGINE_STANDARD_RESOURCE_IDS {
        let t0 = std::time::Instant::now();
        let request = client
            .post("https://openspeech.bytedance.com/api/v3/auc/bigmodel/submit")
            .header("Content-Type", "application/json");
        let resp = credentials
            .apply_headers(request)
            .header("X-Api-Resource-Id", resource_id)
            .header("X-Api-Request-Id", uuid::Uuid::new_v4().to_string())
            .header("X-Api-Sequence", "-1")
            .json(body)
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await
            .map_err(format_http_request_error)?;
        let elapsed = t0.elapsed().as_millis() as u32;

        match ensure_stt_probe_success("volcengine-standard", resp).await {
            Ok(()) => return Ok(elapsed),
            Err(err) => {
                tracing::warn!(
                    "Volcengine Standard probe failed with resource {}: {}",
                    resource_id,
                    err
                );
                last_error = err;
            }
        }
    }

    Err(last_error)
}

#[tauri::command]
async fn test_stt_connection(
    api_key: String,
    provider: String,
    config_state: tauri::State<'_, storage::ConfigManager>,
    token_store: tauri::State<'_, SessionTokenStore>,
) -> Result<bool, String> {
    if provider.is_empty() {
        return Ok(false);
    }

    // Cloud provider: verify session token + Pro status via API
    if provider == "cloud" {
        let token = token_store
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if token.is_empty() {
            return Ok(false);
        }
        let api_base = api_base_url();
        let client = reqwest::Client::new();
        let resp = client
            .get(format!("{}/api/subscription/status", api_base))
            .header("Authorization", format!("Bearer {}", token))
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Ok(false);
        }
        let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        return Ok(body["plan"].as_str() == Some("pro")
            || body["sttTrialAvailable"].as_bool().unwrap_or(false));
    }

    let api_key = config_state
        .resolve_stt_api_key(&provider, &api_key)
        .await
        .unwrap_or(api_key);

    if api_key.is_empty() && provider != "local-whisper" && provider != "cloud-opus" {
        return Ok(false);
    }

    match provider.as_str() {
        "cloud-opus" => {
            let client = reqwest::Client::builder()
                .no_proxy()
                .build()
                .map_err(|e| e.to_string())?;
            let resp = client
                .get("http://127.0.0.1:8788/api/stt/providers?provider=cloud-opus")
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Ok(false);
            }
            let info: serde_json::Value = resp.json().await.map_err(|err| err.to_string())?;
            Ok(info["upstream_provider"] == "volcengine-flash"
                && (info["configured"] == true || !api_key.trim().is_empty()))
        }
        "local-whisper" => {
            let client = reqwest::Client::new();
            let resp = client
                .get("http://127.0.0.1:8178/health")
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(ensure_stt_probe_success(&provider, resp).await.is_ok())
        }
        "deepgram" => {
            let client = reqwest::Client::new();
            let resp = client
                .get("https://api.deepgram.com/v1/projects")
                .header("Authorization", format!("Token {}", api_key))
                .timeout(std::time::Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(ensure_stt_probe_success(&provider, resp).await.is_ok())
        }
        "assemblyai" => {
            let client = reqwest::Client::new();
            let resp = client
                .get("https://api.assemblyai.com/v2/transcript?limit=1")
                .header("Authorization", api_key)
                .timeout(std::time::Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(ensure_stt_probe_success(&provider, resp).await.is_ok())
        }
        "volcengine-flash" => {
            let credentials = stt::volcengine::VolcengineCredentials::parse(&api_key)
                .map_err(|e| e.to_string())?;
            let wav =
                stt::whisper_compat::WhisperCompatProvider::build_wav(&vec![0u8; 3200], 16000);
            let body = serde_json::json!({
                "user": { "uid": "voiceslate-local" },
                "audio": { "data": STANDARD.encode(wav), "format": "wav" },
                "request": {
                    "model_name": "bigmodel",
                    "enable_itn": true,
                    "enable_punc": true,
                    "enable_ddc": true
                }
            });
            let client = reqwest::Client::new();
            let request = client
                .post("https://openspeech.bytedance.com/api/v3/auc/bigmodel/recognize/flash")
                .header("Content-Type", "application/json");
            let resp = credentials
                .apply_headers(request)
                .header("X-Api-Resource-Id", "volc.bigasr.auc_turbo")
                .header("X-Api-Request-Id", uuid::Uuid::new_v4().to_string())
                .header("X-Api-Sequence", "-1")
                .json(&body)
                .timeout(std::time::Duration::from_secs(15))
                .send()
                .await
                .map_err(format_http_request_error)?;
            ensure_stt_probe_success(&provider, resp).await?;
            Ok(true)
        }
        "volcengine-standard" => {
            let wav =
                stt::whisper_compat::WhisperCompatProvider::build_wav(&vec![0u8; 3200], 16000);
            let body = serde_json::json!({
                "user": { "uid": "voiceslate-local" },
                "audio": { "data": STANDARD.encode(wav), "format": "wav" },
                "request": {
                    "model_name": "bigmodel",
                    "enable_itn": true,
                    "enable_punc": true,
                    "enable_ddc": true,
                    "enable_speaker_info": false,
                    "enable_channel_split": false,
                    "show_utterances": false,
                    "vad_segment": false,
                    "sensitive_words_filter": ""
                }
            });
            bench_volcengine_standard_probe(&api_key, &body).await?;
            Ok(true)
        }
        "glm-asr" | "openai-whisper" | "groq-whisper" | "siliconflow" => {
            // These providers use a Whisper-compatible file upload API.
            let (endpoint, model, extra_fields): (&str, &str, &[(&str, &str)]) =
                match provider.as_str() {
                    "glm-asr" => (
                        "https://open.bigmodel.cn/api/paas/v4/audio/transcriptions",
                        "glm-asr-2512",
                        &[("stream", "false")][..],
                    ),
                    "openai-whisper" => (
                        "https://api.openai.com/v1/audio/transcriptions",
                        "whisper-1",
                        &[][..],
                    ),
                    "groq-whisper" => (
                        "https://api.groq.com/openai/v1/audio/transcriptions",
                        "whisper-large-v3-turbo",
                        &[][..],
                    ),
                    _ => (
                        "https://api.siliconflow.cn/v1/audio/transcriptions",
                        "FunAudioLLM/SenseVoiceSmall",
                        &[][..],
                    ),
                };

            let silent_pcm = vec![0u8; 3200]; // 0.1s at 16kHz 16-bit mono
            let wav = stt::whisper_compat::WhisperCompatProvider::build_wav(&silent_pcm, 16000);

            let file_part = reqwest::multipart::Part::bytes(wav)
                .file_name("test.wav")
                .mime_str("audio/wav")
                .map_err(|e| e.to_string())?;
            let mut form = reqwest::multipart::Form::new()
                .text("model", model.to_string())
                .part("file", file_part);
            for &(key, value) in extra_fields {
                form = form.text(key.to_string(), value.to_string());
            }

            let client = reqwest::Client::new();
            let resp = client
                .post(endpoint)
                .header("Authorization", format!("Bearer {}", api_key))
                .multipart(form)
                .timeout(std::time::Duration::from_secs(15))
                .send()
                .await
                .map_err(format_http_request_error)?;
            Ok(ensure_stt_probe_success(&provider, resp).await.is_ok())
        }
        _ => Err(format!("Unknown STT provider: {}", provider)),
    }
}

#[tauri::command]
async fn test_llm_connection(
    api_key: String,
    provider: String,
    base_url: String,
    model: String,
    token_store: tauri::State<'_, SessionTokenStore>,
) -> Result<bool, String> {
    if provider.is_empty() {
        return Ok(false);
    }

    // Cloud provider: verify session token + Pro status via API
    if provider == "cloud" {
        let token = token_store
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if token.is_empty() {
            return Ok(false);
        }
        let api_base = api_base_url();
        let client = reqwest::Client::new();
        let resp = client
            .get(format!("{}/api/subscription/status", api_base))
            .header("Authorization", format!("Bearer {}", token))
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Ok(false);
        }
        let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        return Ok(body["plan"].as_str() == Some("pro"));
    }

    if api_key.is_empty() || base_url.is_empty() {
        return Ok(false);
    }

    // Validate base_url is a proper HTTP(S) URL
    let parsed = url::Url::parse(&base_url).map_err(|e| format!("Invalid base URL: {e}"))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err("Base URL must use http or https scheme".to_string());
    }

    let client = reqwest::Client::new();
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": model,
        "messages": [{"role": "user", "content": "hi"}],
        "max_tokens": 1
    });

    let resp = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .header("Content-Type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    Ok(resp.status().is_success())
}

#[tauri::command]
async fn fetch_llm_models(api_key: String, base_url: String) -> Result<Vec<String>, String> {
    if base_url.is_empty() {
        return Ok(vec![]);
    }

    // Validate base_url is a proper HTTP(S) URL
    let parsed = url::Url::parse(&base_url).map_err(|e| format!("Invalid base URL: {e}"))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err("Base URL must use http or https scheme".to_string());
    }

    let client = reqwest::Client::new();
    let url = format!("{}/models", base_url.trim_end_matches('/'));

    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        return Ok(vec![]);
    }

    let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;

    // OpenAI-compatible: { data: [{ id: "model-name" }] }
    // Ollama-compatible: { models: [{ name: "model-name" }] }
    let mut models: Vec<String> = Vec::new();

    if let Some(data) = body.get("data").and_then(|d| d.as_array()) {
        for item in data {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                models.push(id.to_string());
            }
        }
    } else if let Some(data) = body.get("models").and_then(|d| d.as_array()) {
        for item in data {
            if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                models.push(name.to_string());
            }
        }
    }

    models.sort();
    Ok(models)
}

#[tauri::command]
async fn recover_stt_api_key(
    provider: String,
    state: tauri::State<'_, storage::ConfigManager>,
) -> Result<Option<String>, String> {
    Ok(state.resolve_stt_api_key(&provider, "").await)
}

#[tauri::command]
async fn bench_stt_connection(
    api_key: String,
    provider: String,
    config_state: tauri::State<'_, storage::ConfigManager>,
    token_store: tauri::State<'_, SessionTokenStore>,
) -> Result<u32, String> {
    if provider.is_empty() {
        return Err("No provider specified".to_string());
    }

    if provider == "cloud" {
        let token = token_store
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if token.is_empty() {
            return Err("Not signed in".to_string());
        }
        let api_base = api_base_url();
        let client = reqwest::Client::new();
        let t0 = std::time::Instant::now();
        let resp = client
            .get(format!("{}/api/subscription/status", api_base))
            .header("Authorization", format!("Bearer {}", token))
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let elapsed = t0.elapsed().as_millis() as u32;
        if !resp.status().is_success() {
            return Err("Request failed".to_string());
        }
        let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        if body["plan"].as_str() != Some("pro")
            && !body["sttTrialAvailable"].as_bool().unwrap_or(false)
        {
            return Err("Free trial ended. Upgrade Pro or switch to BYOK mode.".to_string());
        }
        return Ok(elapsed);
    }

    let api_key = config_state
        .resolve_stt_api_key(&provider, &api_key)
        .await
        .unwrap_or(api_key);

    if api_key.is_empty() && provider != "local-whisper" && provider != "cloud-opus" {
        return Err("API key is empty".to_string());
    }

    match provider.as_str() {
        "cloud-opus" => {
            let client = reqwest::Client::builder()
                .no_proxy()
                .build()
                .map_err(|e| e.to_string())?;
            let t0 = std::time::Instant::now();
            let resp = client
                .get("http://127.0.0.1:8788/api/stt/providers?provider=cloud-opus")
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let elapsed = t0.elapsed().as_millis() as u32;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status()));
            }
            Ok(elapsed)
        }
        "local-whisper" => {
            let client = reqwest::Client::new();
            let t0 = std::time::Instant::now();
            let resp = client
                .get("http://127.0.0.1:8178/health")
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let elapsed = t0.elapsed().as_millis() as u32;
            ensure_stt_probe_success(&provider, resp).await?;
            Ok(elapsed)
        }
        "deepgram" => {
            let client = reqwest::Client::new();
            let t0 = std::time::Instant::now();
            let resp = client
                .get("https://api.deepgram.com/v1/projects")
                .header("Authorization", format!("Token {}", api_key))
                .timeout(std::time::Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let elapsed = t0.elapsed().as_millis() as u32;
            ensure_stt_probe_success(&provider, resp).await?;
            Ok(elapsed)
        }
        "assemblyai" => {
            let client = reqwest::Client::new();
            let t0 = std::time::Instant::now();
            let resp = client
                .get("https://api.assemblyai.com/v2/transcript?limit=1")
                .header("Authorization", api_key)
                .timeout(std::time::Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let elapsed = t0.elapsed().as_millis() as u32;
            ensure_stt_probe_success(&provider, resp).await?;
            Ok(elapsed)
        }
        "volcengine-flash" => {
            let credentials = stt::volcengine::VolcengineCredentials::parse(&api_key)
                .map_err(|e| e.to_string())?;
            let wav =
                stt::whisper_compat::WhisperCompatProvider::build_wav(&vec![0u8; 3200], 16000);
            let body = serde_json::json!({
                "user": { "uid": "voiceslate-local" },
                "audio": { "data": STANDARD.encode(wav), "format": "wav" },
                "request": {
                    "model_name": "bigmodel",
                    "enable_itn": true,
                    "enable_punc": true,
                    "enable_ddc": true
                }
            });
            let client = reqwest::Client::new();
            let t0 = std::time::Instant::now();
            let request = client
                .post("https://openspeech.bytedance.com/api/v3/auc/bigmodel/recognize/flash")
                .header("Content-Type", "application/json");
            let resp = credentials
                .apply_headers(request)
                .header("X-Api-Resource-Id", "volc.bigasr.auc_turbo")
                .header("X-Api-Request-Id", uuid::Uuid::new_v4().to_string())
                .header("X-Api-Sequence", "-1")
                .json(&body)
                .timeout(std::time::Duration::from_secs(15))
                .send()
                .await
                .map_err(format_http_request_error)?;
            let elapsed = t0.elapsed().as_millis() as u32;
            ensure_stt_probe_success(&provider, resp).await?;
            Ok(elapsed)
        }
        "volcengine-standard" => {
            let wav =
                stt::whisper_compat::WhisperCompatProvider::build_wav(&vec![0u8; 3200], 16000);
            let body = serde_json::json!({
                "user": { "uid": "voiceslate-local" },
                "audio": { "data": STANDARD.encode(wav), "format": "wav" },
                "request": {
                    "model_name": "bigmodel",
                    "enable_itn": true,
                    "enable_punc": true,
                    "enable_ddc": true,
                    "enable_speaker_info": false,
                    "enable_channel_split": false,
                    "show_utterances": false,
                    "vad_segment": false,
                    "sensitive_words_filter": ""
                }
            });
            bench_volcengine_standard_probe(&api_key, &body).await
        }
        "glm-asr" | "openai-whisper" | "groq-whisper" | "siliconflow" => {
            let (endpoint, model, extra_fields): (&str, &str, &[(&str, &str)]) =
                match provider.as_str() {
                    "glm-asr" => (
                        "https://open.bigmodel.cn/api/paas/v4/audio/transcriptions",
                        "glm-asr-2512",
                        &[("stream", "false")][..],
                    ),
                    "openai-whisper" => (
                        "https://api.openai.com/v1/audio/transcriptions",
                        "whisper-1",
                        &[][..],
                    ),
                    "groq-whisper" => (
                        "https://api.groq.com/openai/v1/audio/transcriptions",
                        "whisper-large-v3-turbo",
                        &[][..],
                    ),
                    _ => (
                        "https://api.siliconflow.cn/v1/audio/transcriptions",
                        "FunAudioLLM/SenseVoiceSmall",
                        &[][..],
                    ),
                };

            let silent_pcm = vec![0u8; 3200]; // 0.1s at 16kHz 16-bit mono
            let wav = stt::whisper_compat::WhisperCompatProvider::build_wav(&silent_pcm, 16000);

            let file_part = reqwest::multipart::Part::bytes(wav)
                .file_name("test.wav")
                .mime_str("audio/wav")
                .map_err(|e| e.to_string())?;
            let mut form = reqwest::multipart::Form::new()
                .text("model", model.to_string())
                .part("file", file_part);
            for &(key, value) in extra_fields {
                form = form.text(key.to_string(), value.to_string());
            }

            let client = reqwest::Client::new();
            let t0 = std::time::Instant::now();
            let resp = client
                .post(endpoint)
                .header("Authorization", format!("Bearer {}", api_key))
                .multipart(form)
                .timeout(std::time::Duration::from_secs(15))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let elapsed = t0.elapsed().as_millis() as u32;
            ensure_stt_probe_success(&provider, resp).await?;
            Ok(elapsed)
        }
        _ => Err(format!("Unknown STT provider: {}", provider)),
    }
}

#[tauri::command]
async fn bench_llm_connection(
    api_key: String,
    provider: String,
    base_url: String,
    model: String,
    token_store: tauri::State<'_, SessionTokenStore>,
) -> Result<u32, String> {
    if provider.is_empty() {
        return Err("No provider specified".to_string());
    }

    if provider == "cloud" {
        let token = token_store
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if token.is_empty() {
            return Err("Not signed in".to_string());
        }
        let api_base = api_base_url();
        let client = reqwest::Client::new();
        let body = serde_json::json!({
            "messages": [{"role": "user", "content": "hi"}],
            "stream": false
        });
        let t0 = std::time::Instant::now();
        let resp = client
            .post(format!("{}/api/proxy/llm", api_base))
            .header("Authorization", format!("Bearer {}", token))
            .header("Content-Type", "application/json")
            .json(&body)
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let elapsed = t0.elapsed().as_millis() as u32;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }
        return Ok(elapsed);
    }

    if api_key.is_empty() || base_url.is_empty() {
        return Err("API key or base URL is empty".to_string());
    }

    let parsed = url::Url::parse(&base_url).map_err(|e| format!("Invalid base URL: {e}"))?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err("Base URL must use http or https scheme".to_string());
    }

    let client = reqwest::Client::new();
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": model,
        "messages": [{"role": "user", "content": "hi"}],
        "max_tokens": 1
    });

    let t0 = std::time::Instant::now();
    let resp = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .header("Content-Type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let elapsed = t0.elapsed().as_millis() as u32;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    Ok(elapsed)
}

#[tauri::command]
async fn get_history(
    state: tauri::State<'_, storage::HistoryStore>,
    limit: u32,
    offset: u32,
    start_date: Option<String>,
    end_date: Option<String>,
) -> Result<Vec<storage::HistoryEntry>, String> {
    state
        .list_filtered(limit, offset, start_date.as_deref(), end_date.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_history(
    state: tauri::State<'_, storage::HistoryStore>,
    query: String,
    limit: Option<u32>,
    start_date: Option<String>,
    end_date: Option<String>,
) -> Result<Vec<storage::HistoryEntry>, String> {
    state
        .search(
            &query,
            limit.unwrap_or(200),
            start_date.as_deref(),
            end_date.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_history_correction(
    state: tauri::State<'_, storage::HistoryStore>,
    id: i64,
    corrected_text: Option<String>,
) -> Result<(), String> {
    state
        .update_correction(id, corrected_text.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_stt_correction_suggestions(
    state: tauri::State<'_, storage::HistoryStore>,
    min_count: Option<i64>,
    limit: Option<u32>,
) -> Result<Vec<storage::SttCorrectionSuggestion>, String> {
    state
        .list_stt_correction_suggestions(min_count.unwrap_or(1), limit.unwrap_or(20))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn mark_stt_correction_suggestion(
    state: tauri::State<'_, storage::HistoryStore>,
    id: i64,
    status: String,
) -> Result<(), String> {
    state
        .mark_stt_correction_suggestion(id, &status)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_history_stats(
    state: tauri::State<'_, storage::HistoryStore>,
) -> Result<storage::HistoryStats, String> {
    state.stats().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_history(state: tauri::State<'_, storage::HistoryStore>) -> Result<(), String> {
    state.clear().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_corpus_insights(
    state: tauri::State<'_, storage::HistoryStore>,
    rebuild: Option<bool>,
    start_date: Option<String>,
    end_date: Option<String>,
) -> Result<corpus::CorpusInsights, String> {
    state
        .get_corpus_insights(
            rebuild.unwrap_or(false),
            start_date.as_deref(),
            end_date.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_corpus_archives(
    state: tauri::State<'_, storage::HistoryStore>,
    query: String,
    start_date: Option<String>,
    end_date: Option<String>,
    limit_per_period: Option<u32>,
) -> Result<corpus::ArchiveSearchResults, String> {
    state
        .search_corpus_archives(
            &query,
            start_date.as_deref(),
            end_date.as_deref(),
            limit_per_period.unwrap_or(12) as usize,
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_memory_center(
    state: tauri::State<'_, storage::HistoryStore>,
    dictionary_state: tauri::State<'_, storage::DictionaryStore>,
    config_state: tauri::State<'_, storage::ConfigManager>,
    token_store: tauri::State<'_, SessionTokenStore>,
    account_state: tauri::State<'_, voice_identity::AccountContextStore>,
    rebuild: Option<bool>,
) -> Result<memory::MemoryCenter, String> {
    let config = config_state.load().await.map_err(|e| e.to_string())?;
    let dictionary_words = dictionary_state.words().await;
    let should_rebuild = rebuild.unwrap_or(false);
    let account = account_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();

    if should_rebuild || config.long_term_memory_enabled {
        state
            .rebuild_memories(
                &dictionary_words,
                config.project_memory_enabled,
                account.user_id.as_deref(),
            )
            .await
            .map_err(|e| e.to_string())?;
    }

    if should_rebuild && config.long_term_memory_enabled && config.ai_memory_summary_enabled {
        match build_ai_memory_summary(&state, &config, &token_store, account.user_id.as_deref())
            .await
        {
            Ok(Some(draft)) => {
                state
                    .upsert_ai_memory_summary(
                        &draft,
                        config.project_memory_enabled,
                        account.user_id.as_deref(),
                    )
                    .await
                    .map_err(|e| e.to_string())?;
            }
            Ok(None) => {}
            Err(error) => {
                let _ = state.record_ai_summary_failure(&error).await;
            }
        }
    }

    state
        .get_memory_center(
            false,
            &dictionary_words,
            config.project_memory_enabled,
            account.user_id.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_memory_entry(
    state: tauri::State<'_, storage::HistoryStore>,
    account_state: tauri::State<'_, voice_identity::AccountContextStore>,
    input: storage::UpsertMemoryInput,
) -> Result<(), String> {
    let account = account_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    state
        .add_manual_memory(input, account.user_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_memory_entry(
    state: tauri::State<'_, storage::HistoryStore>,
    account_state: tauri::State<'_, voice_identity::AccountContextStore>,
    id: i64,
) -> Result<(), String> {
    let account = account_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    state
        .delete_memory(id, account.user_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_memory_entry_enabled(
    state: tauri::State<'_, storage::HistoryStore>,
    account_state: tauri::State<'_, voice_identity::AccountContextStore>,
    id: i64,
    enabled: bool,
) -> Result<(), String> {
    let account = account_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    state
        .set_memory_enabled(id, enabled, account.user_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_dictionary(
    state: tauri::State<'_, storage::DictionaryStore>,
) -> Result<Vec<storage::DictionaryEntry>, String> {
    state.list().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_dictionary_entry(
    state: tauri::State<'_, storage::DictionaryStore>,
    word: String,
    pronunciation: Option<String>,
) -> Result<(), String> {
    let word = word.trim().to_string();
    if word.is_empty() {
        return Err("Word cannot be empty".to_string());
    }
    if word.len() > 100 {
        return Err("Word is too long (max 100 characters)".to_string());
    }
    if let Some(ref p) = pronunciation {
        if p.len() > 100 {
            return Err("Pronunciation is too long (max 100 characters)".to_string());
        }
    }
    state
        .add(&word, pronunciation.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn remove_dictionary_entry(
    state: tauri::State<'_, storage::DictionaryStore>,
    id: i64,
) -> Result<(), String> {
    state.remove(id).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_session_token(
    state: tauri::State<'_, SessionTokenStore>,
    token: String,
) -> Result<(), String> {
    *state.0.lock().unwrap_or_else(|e| e.into_inner()) = token;
    Ok(())
}

#[tauri::command]
async fn set_account_context(
    history: tauri::State<'_, storage::HistoryStore>,
    state: tauri::State<'_, voice_identity::AccountContextStore>,
    user_id: Option<String>,
    plan: String,
) -> Result<(), String> {
    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    let next = user_id.filter(|value| !value.trim().is_empty());
    history
        .change_owner(next.as_deref())
        .map_err(|e| e.to_string())?;
    guard.user_id = next;
    guard.plan = if plan.trim().is_empty() {
        "free".to_string()
    } else {
        plan
    };
    Ok(())
}

#[tauri::command]
async fn get_voice_identity_center(
    app: tauri::AppHandle,
    config_state: tauri::State<'_, storage::ConfigManager>,
    history_state: tauri::State<'_, storage::HistoryStore>,
    account_state: tauri::State<'_, voice_identity::AccountContextStore>,
) -> Result<voice_identity::VoiceIdentityCenter, String> {
    let config = config_state.load().await.map_err(|e| e.to_string())?;
    let account = account_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let _script_path = voice_identity::materialize_service_script(
        &app.path().app_data_dir().map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    history_state
        .get_voice_identity_center(
            account.user_id.as_deref(),
            config.voice_identity_enabled,
            &config.voice_sync_mode,
            account.plan == "pro",
        )
        .await
        .map_err(|e| e.to_string())
}

#[expect(clippy::too_many_arguments, reason = "保持现有界面命令的参数兼容")]
#[tauri::command]
async fn record_voice_profile_sample(
    app: tauri::AppHandle,
    history_state: tauri::State<'_, storage::HistoryStore>,
    account_state: tauri::State<'_, voice_identity::AccountContextStore>,
    profile_id: Option<String>,
    sample_index: u8,
    duration_ms: Option<u32>,
    display_name: Option<String>,
    sync_mode: Option<String>,
) -> Result<voice_identity::VoiceProfileCard, String> {
    let account = account_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let current_center = history_state
        .get_voice_identity_center(
            account.user_id.as_deref(),
            true,
            sync_mode.as_deref().unwrap_or("local_only"),
            account.plan == "pro",
        )
        .await
        .map_err(|e| e.to_string())?;
    let profile = match profile_id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        Some(profile_id) => current_center
            .profiles
            .into_iter()
            .find(|profile| profile.profile_id == profile_id)
            .ok_or_else(|| "Voice profile not found".to_string())?,
        None => history_state
            .create_or_get_voice_profile(
                account.user_id.as_deref(),
                &voice_identity::sanitize_display_name(
                    display_name.as_deref().unwrap_or("Voice profile"),
                    "Voice profile",
                ),
                sync_mode.as_deref().unwrap_or("local_only"),
            )
            .await
            .map_err(|e| e.to_string())?,
    };

    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let capture = voice_identity::record_fixed_voice_sample(
        &voice_identity::sample_path(&data_dir, &profile.profile_id, sample_index),
        duration_ms.unwrap_or_else(voice_identity::default_sample_duration_ms),
    )
    .await
    .map_err(|e| e.to_string())?;
    history_state
        .save_voice_profile_sample(&profile.profile_id, &capture)
        .await
        .map_err(|e| e.to_string())?;
    history_state
        .get_voice_identity_center(
            account.user_id.as_deref(),
            true,
            sync_mode.as_deref().unwrap_or(&profile.sync_mode),
            account.plan == "pro",
        )
        .await
        .map_err(|e| e.to_string())?
        .profiles
        .into_iter()
        .find(|candidate| candidate.profile_id == profile.profile_id)
        .ok_or_else(|| "Updated voice profile not found".to_string())
}

#[tauri::command]
async fn finalize_voice_profile_enrollment(
    app: tauri::AppHandle,
    history_state: tauri::State<'_, storage::HistoryStore>,
    account_state: tauri::State<'_, voice_identity::AccountContextStore>,
    profile_id: String,
) -> Result<voice_identity::VoiceProfileCard, String> {
    let account = account_state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let existing = history_state
        .get_voice_identity_center(
            account.user_id.as_deref(),
            true,
            "local_only",
            account.plan == "pro",
        )
        .await
        .map_err(|e| e.to_string())?
        .profiles
        .into_iter()
        .find(|candidate| candidate.profile_id == profile_id)
        .ok_or_else(|| "Voice profile not found".to_string())?;
    if existing.samples.len() < 3 {
        return Err("At least 3 samples are required before enrollment.".to_string());
    }

    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let script_path =
        voice_identity::materialize_service_script(&data_dir).map_err(|e| e.to_string())?;
    let sample_paths = existing
        .samples
        .iter()
        .map(|sample| {
            voice_identity::sample_path(&data_dir, &profile_id, sample.sample_index as u8)
        })
        .collect::<Vec<_>>();
    let embedding_path = voice_identity::embedding_path(&data_dir, &profile_id);
    let client = reqwest::Client::new();
    voice_identity::enroll_profile(
        &client,
        &script_path,
        &profile_id,
        &sample_paths,
        &embedding_path,
    )
    .await
    .map_err(|e| e.to_string())?;
    history_state
        .finalize_voice_profile(
            &profile_id,
            &embedding_path.to_string_lossy(),
            voice_identity::VoiceEnrollmentStatus::Ready,
        )
        .await
        .map_err(|e| e.to_string())?;
    history_state
        .get_voice_identity_center(
            account.user_id.as_deref(),
            true,
            &existing.sync_mode,
            account.plan == "pro",
        )
        .await
        .map_err(|e| e.to_string())?
        .profiles
        .into_iter()
        .find(|candidate| candidate.profile_id == profile_id)
        .ok_or_else(|| "Updated voice profile not found".to_string())
}

#[tauri::command]
async fn set_voice_profile_enabled(
    history_state: tauri::State<'_, storage::HistoryStore>,
    account_state: tauri::State<'_, voice_identity::AccountContextStore>,
    profile_id: String,
    enabled: bool,
) -> Result<(), String> {
    history_state
        .set_voice_profile_enabled(&profile_id, enabled)
        .await
        .map_err(|e| e.to_string())?;
    let _ = account_state;
    Ok(())
}

#[tauri::command]
async fn set_voice_profile_sync_mode(
    history_state: tauri::State<'_, storage::HistoryStore>,
    profile_id: String,
    sync_mode: String,
) -> Result<(), String> {
    history_state
        .set_voice_profile_sync_mode(&profile_id, &sync_mode)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_voice_profile(
    history_state: tauri::State<'_, storage::HistoryStore>,
    profile_id: String,
) -> Result<(), String> {
    history_state
        .delete_voice_profile(&profile_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_auto_start(
    app: tauri::AppHandle,
    config_state: tauri::State<'_, storage::ConfigManager>,
    enabled: bool,
) -> Result<(), String> {
    set_platform_autostart(&app, enabled)?;
    let mut config = config_state.load().await.map_err(|e| e.to_string())?;
    config.auto_start = enabled;
    config_state
        .save(&config)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn update_hotkey(
    app: tauri::AppHandle,
    config_state: tauri::State<'_, storage::ConfigManager>,
    hotkey_cache: tauri::State<'_, HotkeyBindingCache>,
    bindings_cache: tauri::State<'_, ShortcutBindingsCache>,
    hotkey_paused: tauri::State<'_, HotkeyPausedCache>,
    hotkey: String,
) -> Result<(), String> {
    let mut config = config_state.load().await.map_err(|e| e.to_string())?;
    config.hotkey = hotkey;
    validate_shortcut_uniqueness(&config)?;
    register_configured_shortcuts(&app, &config)?;
    *hotkey_cache.0.lock().unwrap_or_else(|e| e.into_inner()) = config.hotkey.clone();
    *bindings_cache.0.lock().unwrap_or_else(|e| e.into_inner()) =
        shortcut_bindings_from_config(&config);
    hotkey_paused.0.store(false, Ordering::SeqCst);
    config_state
        .save(&config)
        .await
        .map_err(|e| e.to_string())?;

    Ok(())
}

/// Temporarily unregister all global shortcuts so the webview can capture key events.
#[tauri::command]
fn pause_hotkey(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(paused) = app.try_state::<HotkeyPausedCache>() {
        paused.0.store(true, Ordering::SeqCst);
    }
    app.global_shortcut()
        .unregister_all()
        .map_err(|e| e.to_string())
}

/// Re-register the current hotkey from config after recording is done.
#[tauri::command]
async fn resume_hotkey(
    app: tauri::AppHandle,
    config_state: tauri::State<'_, storage::ConfigManager>,
) -> Result<(), String> {
    let config = config_state.load().await.map_err(|e| e.to_string())?;
    if let Some(paused) = app.try_state::<HotkeyPausedCache>() {
        paused.0.store(false, Ordering::SeqCst);
    }
    register_configured_shortcuts(&app, &config)
}

// ─── Hotkey parsing ───

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShortcutAction {
    Record,
    Translate,
    Prompt,
    Ask,
    Screenshot,
}

#[derive(Debug, Clone)]
struct ShortcutTrigger {
    start_action: Option<ShortcutAction>,
    binding: String,
    is_stop: bool,
}

fn shortcut_bindings_from_config(config: &storage::AppConfig) -> ShortcutBindings {
    ShortcutBindings {
        record: config.hotkey.clone(),
        translate: config.translate_hotkey.clone(),
        prompt: config.prompt_hotkey.clone(),
        ask: config.ask_hotkey.clone(),
        screenshot: config.screenshot_hotkey.clone(),
        stop: config.stop_hotkey.clone(),
    }
}

fn has_real_cloud_stt(config: &storage::AppConfig) -> bool {
    let provider = config.stt_provider.trim();
    let key = config.stt_api_key.trim();
    provider != "local-whisper" && provider != "cloud" && !key.is_empty() && key != "local-whisper"
}

fn merge_config_update(
    current: &storage::AppConfig,
    incoming: &storage::AppConfig,
) -> storage::AppConfig {
    let mut merged = incoming.clone();
    let defaults = storage::AppConfig::default();

    let incoming_drops_audio_device = !current.audio_input_device.trim().is_empty()
        && incoming.audio_input_device.trim().is_empty();
    let incoming_drops_llm_key =
        !current.llm_api_key.trim().is_empty() && incoming.llm_api_key.trim().is_empty();
    let incoming_reverts_hotkey = !current.hotkey.eq_ignore_ascii_case(&defaults.hotkey)
        && incoming.hotkey.eq_ignore_ascii_case(&defaults.hotkey);
    let incoming_looks_stale = incoming_drops_audio_device || incoming_drops_llm_key;

    if incoming_drops_audio_device {
        merged.audio_input_device = current.audio_input_device.clone();
    }

    if incoming_drops_llm_key {
        merged.llm_provider = current.llm_provider.clone();
        merged.llm_api_key = current.llm_api_key.clone();
        merged.llm_model = current.llm_model.clone();
        merged.llm_base_url = current.llm_base_url.clone();
    }

    if incoming_reverts_hotkey && incoming_looks_stale {
        merged.hotkey = current.hotkey.clone();
    }

    let incoming_has_placeholder_stt_key = {
        let key = incoming.stt_api_key.trim();
        key.is_empty() || key == "local-whisper"
    };
    if has_real_cloud_stt(current)
        && ((incoming_has_placeholder_stt_key && incoming.stt_provider != "cloud-opus")
            || (incoming_looks_stale && incoming.stt_provider != current.stt_provider))
    {
        merged.stt_provider = current.stt_provider.clone();
        merged.stt_api_key = current.stt_api_key.clone();
        merged.stt_language = current.stt_language.clone();
    }

    merged
}

fn validate_shortcut_uniqueness(config: &storage::AppConfig) -> Result<(), String> {
    let start_bindings = [
        ("record", config.hotkey.trim()),
        ("translate", config.translate_hotkey.trim()),
        ("prompt", config.prompt_hotkey.trim()),
        ("ask", config.ask_hotkey.trim()),
        ("screenshot", config.screenshot_hotkey.trim()),
    ];

    for (index, (name, value)) in start_bindings.iter().enumerate() {
        if value.is_empty() {
            return Err(format!("Shortcut for {name} cannot be empty."));
        }
        if parse_hotkey(value).is_none() {
            return Err(format!("Invalid shortcut for {name}: {value}"));
        }
        for (other_name, other_value) in start_bindings.iter().skip(index + 1) {
            if value.eq_ignore_ascii_case(other_value) {
                return Err(format!(
                    "Shortcut conflict: {name} and {other_name} both use {value}."
                ));
            }
        }
    }

    let stop_binding = config.stop_hotkey.trim();
    if stop_binding.is_empty() {
        return Err("Shortcut for stop cannot be empty.".to_string());
    }
    if parse_hotkey(stop_binding).is_none() {
        return Err(format!("Invalid shortcut for stop: {stop_binding}"));
    }

    #[cfg(target_os = "windows")]
    if is_windows_custom_alt_hotkey(&config.hotkey)
        && (config.translate_hotkey.eq_ignore_ascii_case("F8")
            || config.prompt_hotkey.eq_ignore_ascii_case("F8")
            || config.ask_hotkey.eq_ignore_ascii_case("F8")
            || config.screenshot_hotkey.eq_ignore_ascii_case("F8")
            || config.stop_hotkey.eq_ignore_ascii_case("F8"))
    {
        return Err(
            "F8 is reserved as the Windows backup recording hotkey when the main hotkey is Left Alt or Right Alt."
                .to_string(),
        );
    }

    Ok(())
}

fn resolve_shortcut_trigger(
    bindings: &ShortcutBindings,
    shortcut: &Shortcut,
) -> Option<ShortcutTrigger> {
    let is_stop = parse_hotkey(&bindings.stop).as_ref() == Some(shortcut);
    let mut start_action = None;
    let mut binding = String::new();

    if is_windows_custom_alt_hotkey(&bindings.record) && *shortcut == Shortcut::new(None, Code::F8)
    {
        start_action = Some(ShortcutAction::Record);
        binding = "F8".to_string();
    }

    for (action, candidate) in [
        (ShortcutAction::Record, bindings.record.as_str()),
        (ShortcutAction::Translate, bindings.translate.as_str()),
        (ShortcutAction::Prompt, bindings.prompt.as_str()),
        (ShortcutAction::Ask, bindings.ask.as_str()),
        (ShortcutAction::Screenshot, bindings.screenshot.as_str()),
    ] {
        if parse_hotkey(candidate).as_ref() == Some(shortcut) {
            start_action = Some(action);
            binding = candidate.trim().to_string();
            break;
        }
    }

    if start_action.is_none() && !is_stop {
        return None;
    }

    if binding.is_empty() {
        binding = bindings.stop.trim().to_string();
    }

    Some(ShortcutTrigger {
        start_action,
        binding,
        is_stop,
    })
}

fn register_configured_shortcuts(
    app: &tauri::AppHandle,
    config: &storage::AppConfig,
) -> Result<(), String> {
    app.global_shortcut()
        .unregister_all()
        .map_err(|e| e.to_string())?;

    let mut unique_bindings = Vec::new();
    for binding in [
        config.hotkey.as_str(),
        config.translate_hotkey.as_str(),
        config.prompt_hotkey.as_str(),
        config.ask_hotkey.as_str(),
        config.screenshot_hotkey.as_str(),
        config.stop_hotkey.as_str(),
    ] {
        if unique_bindings
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(binding))
        {
            continue;
        }
        unique_bindings.push(binding.to_string());
    }

    // 单独的左右 Alt 使用现有的 Windows 监听通道，不再重复注册。
    let mut failed = Vec::new();
    for binding in unique_bindings {
        if should_use_custom_alt_watcher(&binding) {
            continue;
        }
        let Some(shortcut) = parse_hotkey(&binding) else {
            failed.push(binding);
            continue;
        };
        if let Err(error) = app.global_shortcut().register(shortcut) {
            tracing::warn!("快捷键注册失败：{}，{}", binding, error);
            failed.push(binding);
        }
    }

    // 其他快捷键冲突也不影响备用录音键。
    register_windows_backup_shortcuts(app, &config.hotkey);
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("以下快捷键不可用：{}", failed.join("、")))
    }
}

fn should_use_custom_alt_watcher(hotkey: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        is_windows_custom_alt_hotkey(hotkey)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hotkey;
        false
    }
}

#[cfg(target_os = "windows")]
fn is_windows_custom_alt_hotkey(hotkey: &str) -> bool {
    matches!(
        hotkey.trim().to_ascii_lowercase().as_str(),
        "altright" | "rightalt" | "ralt" | "altleft" | "leftalt" | "lalt"
    )
}

#[cfg(not(target_os = "windows"))]
fn is_windows_custom_alt_hotkey(_hotkey: &str) -> bool {
    false
}

fn should_ignore_duplicate_press(app_handle: &tauri::AppHandle, binding: &str) -> bool {
    if is_windows_custom_alt_hotkey(binding) {
        return false;
    }
    if let Some(guard) = app_handle.try_state::<HotkeyPressGuard>() {
        let mut last_press = guard.0.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some((key, previous)) = last_press.as_ref() {
            if key.eq_ignore_ascii_case(binding)
                && now.duration_since(*previous) < Duration::from_millis(75)
            {
                return true;
            }
        }
        *last_press = Some((binding.to_owned(), now));
    }
    false
}

fn set_active_recording_session(
    app_handle: &tauri::AppHandle,
    session: Option<ActiveRecordingSession>,
) {
    if let Some(cache) = app_handle.try_state::<ActiveRecordingSessionCache>() {
        *cache.0.lock().unwrap_or_else(|e| e.into_inner()) = session;
    }
}

fn clear_active_recording_session(app_handle: &tauri::AppHandle) {
    set_active_recording_session(app_handle, None);
}

fn get_active_recording_session(app_handle: &tauri::AppHandle) -> Option<ActiveRecordingSession> {
    app_handle
        .try_state::<ActiveRecordingSessionCache>()
        .and_then(|cache| cache.0.lock().map(|session| session.clone()).ok().flatten())
}

fn session_binding_matches(session: &Option<ActiveRecordingSession>, binding: &str) -> bool {
    session
        .as_ref()
        .and_then(|active| active.start_binding.as_deref())
        .map(|active_binding| active_binding.eq_ignore_ascii_case(binding))
        .unwrap_or(false)
}

fn quick_action_for_shortcut(action: ShortcutAction) -> quick_actions::QuickActionSpec {
    match action {
        ShortcutAction::Translate => quick_actions::QuickActionSpec::translate(None),
        ShortcutAction::Prompt => quick_actions::QuickActionSpec::prompt(None),
        ShortcutAction::Ask => quick_actions::QuickActionSpec::ask(),
        ShortcutAction::Screenshot => quick_actions::QuickActionSpec::screenshot(),
        ShortcutAction::Record => quick_actions::QuickActionSpec::dictation(),
    }
}

async fn start_pipeline_session(
    app: &tauri::AppHandle,
    pipeline: &pipeline::PipelineHandle,
    action: ShortcutAction,
    start_binding: Option<String>,
) -> Result<(), String> {
    if action == ShortcutAction::Screenshot {
        return screenshot::begin_capture_session(app.clone())
            .await
            .map_err(|e| e.to_string());
    }

    set_active_recording_session(
        app,
        Some(ActiveRecordingSession {
            action,
            start_binding,
        }),
    );

    let result = match action {
        ShortcutAction::Record => pipeline.start().await,
        ShortcutAction::Translate
        | ShortcutAction::Prompt
        | ShortcutAction::Ask
        | ShortcutAction::Screenshot => {
            pipeline
                .start_with_action(quick_action_for_shortcut(action))
                .await
        }
    };

    if let Err(error) = result {
        clear_active_recording_session(app);
        return Err(error.to_string());
    }

    if pipeline.current_state() != pipeline::PipelineState::Recording {
        clear_active_recording_session(app);
    }

    Ok(())
}

async fn stop_pipeline_session(
    app: &tauri::AppHandle,
    pipeline: &pipeline::PipelineHandle,
) -> Result<(), String> {
    clear_active_recording_session(app);
    pipeline.stop().await.map_err(|e| e.to_string())
}

fn dispatch_hotkey_state(
    app_handle: tauri::AppHandle,
    trigger: ShortcutTrigger,
    event_state: ShortcutState,
) {
    match event_state {
        ShortcutState::Pressed => {
            if should_ignore_duplicate_press(&app_handle, &trigger.binding) {
                return;
            }
            let handle = app_handle.clone();
            let hotkey_mode = handle
                .state::<HotkeyModeCache>()
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            tauri::async_runtime::spawn(async move {
                let pipeline = handle.state::<pipeline::PipelineHandle>();
                match pipeline.current_state() {
                    pipeline::PipelineState::Idle => {
                        if let Some(action) = trigger.start_action {
                            if let Err(e) = start_pipeline_session(
                                &handle,
                                &pipeline,
                                action,
                                Some(trigger.binding.clone()),
                            )
                            .await
                            {
                                tracing::error!("Failed to start recording session: {}", e);
                                let _ = handle.emit("pipeline:error", e);
                            }
                        }
                    }
                    pipeline::PipelineState::Recording => {
                        let active_session = get_active_recording_session(&handle);
                        let should_stop = trigger.is_stop
                            || session_binding_matches(&active_session, &trigger.binding)
                            || (hotkey_mode == "toggle"
                                && trigger.start_action == Some(ShortcutAction::Record)
                                && matches!(
                                    active_session.as_ref().map(|session| session.action),
                                    Some(ShortcutAction::Record)
                                ));

                        if should_stop {
                            if let Err(e) = stop_pipeline_session(&handle, &pipeline).await {
                                tracing::error!("Failed to stop recording session: {}", e);
                                let _ = handle.emit("pipeline:error", e);
                            }
                        }
                    }
                    pipeline::PipelineState::Transcribing
                    | pipeline::PipelineState::Polishing
                    | pipeline::PipelineState::Outputting => {}
                }
            });
        }
        ShortcutState::Released => {
            let handle = app_handle.clone();
            let hotkey_mode = handle
                .state::<HotkeyModeCache>()
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if hotkey_mode != "toggle" {
                tauri::async_runtime::spawn(async move {
                    let pipeline = handle.state::<pipeline::PipelineHandle>();
                    if pipeline.current_state() != pipeline::PipelineState::Recording {
                        return;
                    }

                    let active_session = get_active_recording_session(&handle);
                    if !session_binding_matches(&active_session, &trigger.binding) {
                        return;
                    }

                    if let Err(e) = stop_pipeline_session(&handle, &pipeline).await {
                        tracing::error!("Failed to stop recording: {}", e);
                        let _ = handle.emit("pipeline:error", e);
                    }
                });
            }
        }
    }
}

fn build_shortcut_handler(
    app_handle: tauri::AppHandle,
) -> impl Fn(&tauri::AppHandle, &Shortcut, tauri_plugin_global_shortcut::ShortcutEvent)
       + Send
       + Sync
       + 'static {
    move |_app, shortcut, event| {
        let bindings = app_handle
            .try_state::<ShortcutBindingsCache>()
            .map(|state| state.0.lock().unwrap_or_else(|e| e.into_inner()).clone())
            .unwrap_or_default();
        if let Some(trigger) = resolve_shortcut_trigger(&bindings, shortcut) {
            dispatch_hotkey_state(app_handle.clone(), trigger, event.state);
        }
    }
}

#[cfg(target_os = "windows")]
fn register_windows_backup_shortcuts(app: &tauri::AppHandle, hotkey: &str) {
    if is_windows_custom_alt_hotkey(hotkey) {
        let backup = Shortcut::new(None, Code::F8);
        if let Err(e) = app.global_shortcut().register(backup) {
            tracing::warn!("Failed to register Windows backup shortcut F8: {}", e);
        } else {
            tracing::info!("Registered Windows backup shortcut F8");
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn register_windows_backup_shortcuts(_app: &tauri::AppHandle, _hotkey: &str) {}

#[cfg(target_os = "windows")]
unsafe extern "system" fn windows_alt_hook_proc(
    code: i32,
    w_param: usize,
    l_param: isize,
) -> isize {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LMENU, VK_RMENU};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, HC_ACTION, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN,
        WM_SYSKEYUP,
    };

    if code == HC_ACTION as i32 && l_param != 0 {
        let kb = &*(l_param as *const KBDLLHOOKSTRUCT);
        let matched_shortcut = match kb.vkCode {
            value if value == VK_RMENU as u32 => Some(Shortcut::new(None, Code::AltRight)),
            value if value == VK_LMENU as u32 => Some(Shortcut::new(None, Code::AltLeft)),
            _ => None,
        };
        if let Some(shortcut) = matched_shortcut {
            let down = if kb.vkCode == VK_RMENU as u32 {
                &RIGHT_ALT_DOWN
            } else {
                &LEFT_ALT_DOWN
            };
            let pressed = matches!(w_param as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let released = matches!(w_param as u32, WM_KEYUP | WM_SYSKEYUP);
            if released && !alt_edge(down, false) {
                return CallNextHookEx(std::ptr::null_mut(), code, w_param, l_param);
            }
            if pressed && down.load(Ordering::SeqCst) {
                return 1;
            }
            let maybe_handle = WINDOWS_ALT_HOOK_APP
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if let Some(app_handle) = maybe_handle {
                let paused = app_handle
                    .try_state::<HotkeyPausedCache>()
                    .map(|state| state.0.load(Ordering::SeqCst))
                    .unwrap_or(false);
                let bindings = app_handle
                    .try_state::<ShortcutBindingsCache>()
                    .map(|state| state.0.lock().unwrap_or_else(|e| e.into_inner()).clone())
                    .unwrap_or_default();
                if paused {
                    return CallNextHookEx(std::ptr::null_mut(), code, w_param, l_param);
                }

                let Some(trigger) = resolve_shortcut_trigger(&bindings, &shortcut) else {
                    return CallNextHookEx(std::ptr::null_mut(), code, w_param, l_param);
                };

                let pipeline_state = app_handle
                    .try_state::<pipeline::PipelineHandle>()
                    .map(|pipeline| pipeline.current_state())
                    .unwrap_or(pipeline::PipelineState::Idle);
                let active_session = get_active_recording_session(&app_handle);
                let should_handle = match pipeline_state {
                    pipeline::PipelineState::Idle => trigger.start_action.is_some(),
                    pipeline::PipelineState::Recording => {
                        trigger.is_stop
                            || session_binding_matches(&active_session, &trigger.binding)
                            || (trigger.start_action == Some(ShortcutAction::Record)
                                && matches!(
                                    active_session.as_ref().map(|s| s.action),
                                    Some(ShortcutAction::Record)
                                )
                                && app_handle
                                    .state::<HotkeyModeCache>()
                                    .0
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .as_str()
                                    == "toggle")
                    }
                    pipeline::PipelineState::Transcribing
                    | pipeline::PipelineState::Polishing
                    | pipeline::PipelineState::Outputting => false,
                };
                if !should_handle {
                    if released {
                        return 1;
                    }
                    return CallNextHookEx(std::ptr::null_mut(), code, w_param, l_param);
                }

                match w_param as u32 {
                    WM_KEYDOWN | WM_SYSKEYDOWN => {
                        if alt_edge(down, true) {
                            dispatch_hotkey_state(
                                app_handle,
                                trigger.clone(),
                                ShortcutState::Pressed,
                            );
                        }
                        return 1;
                    }
                    WM_KEYUP | WM_SYSKEYUP => {
                        dispatch_hotkey_state(app_handle, trigger, ShortcutState::Released);
                        return 1;
                    }
                    _ => {}
                }
            }
        }
    }

    CallNextHookEx(std::ptr::null_mut(), code, w_param, l_param)
}

#[cfg(target_os = "windows")]
fn spawn_windows_alt_hook(app_handle: tauri::AppHandle) {
    *WINDOWS_ALT_HOOK_APP
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(app_handle);

    std::thread::spawn(move || {
        use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
            UnhookWindowsHookEx, HHOOK, MSG, WH_KEYBOARD_LL,
        };

        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let hook: HHOOK =
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(windows_alt_hook_proc), module, 0);

            if hook.is_null() {
                tracing::error!("无法启用左右 Alt 快捷键");
                if let Some(app) = WINDOWS_ALT_HOOK_APP
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                {
                    let _ = app.emit("pipeline:error", "Alt 不可用，请点录音条");
                }
                return;
            }

            let mut msg = MSG {
                hwnd: std::ptr::null_mut(),
                message: 0,
                wParam: WPARAM::default(),
                lParam: LPARAM::default(),
                time: 0,
                pt: windows_sys::Win32::Foundation::POINT { x: 0, y: 0 },
            };

            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = UnhookWindowsHookEx(hook);
        }
    });
}

fn parse_hotkey(s: &str) -> Option<Shortcut> {
    let parts: Vec<&str> = s.split('+').map(|p| p.trim()).collect();
    if parts.is_empty() {
        return None;
    }

    let mut modifiers = Modifiers::empty();
    let key_str = parts.last()?;

    for &part in &parts[..parts.len() - 1] {
        match part.to_lowercase().as_str() {
            "alt" => modifiers |= Modifiers::ALT,
            "ctrl" | "control" => modifiers |= Modifiers::CONTROL,
            "shift" => modifiers |= Modifiers::SHIFT,
            "meta" | "super" | "win" | "cmd" => modifiers |= Modifiers::META,
            _ => return None,
        }
    }

    let code = match key_str.to_lowercase().as_str() {
        "space" => Code::Space,
        "tab" => Code::Tab,
        "enter" | "return" => Code::Enter,
        "backspace" => Code::Backspace,
        "escape" | "esc" => Code::Escape,
        "delete" => Code::Delete,
        "insert" => Code::Insert,
        "home" => Code::Home,
        "end" => Code::End,
        "pageup" => Code::PageUp,
        "pagedown" => Code::PageDown,
        "arrowup" | "up" => Code::ArrowUp,
        "arrowdown" | "down" => Code::ArrowDown,
        "arrowleft" | "left" => Code::ArrowLeft,
        "arrowright" | "right" => Code::ArrowRight,
        "f1" => Code::F1,
        "f2" => Code::F2,
        "f3" => Code::F3,
        "f4" => Code::F4,
        "f5" => Code::F5,
        "f6" => Code::F6,
        "f7" => Code::F7,
        "f8" => Code::F8,
        "f9" => Code::F9,
        "f10" => Code::F10,
        "f11" => Code::F11,
        "f12" => Code::F12,
        "altright" | "rightalt" | "ralt" => Code::AltRight,
        "altleft" | "leftalt" | "lalt" => Code::AltLeft,
        "controlright" | "ctrlright" | "rightctrl" | "rightcontrol" => Code::ControlRight,
        "controlleft" | "ctrlleft" | "leftctrl" | "leftcontrol" => Code::ControlLeft,
        "shiftright" | "rightshift" => Code::ShiftRight,
        "shiftleft" | "leftshift" => Code::ShiftLeft,
        "metaright" | "winright" | "rightwin" => Code::MetaRight,
        "metaleft" | "winleft" | "leftwin" => Code::MetaLeft,
        "a" => Code::KeyA,
        "b" => Code::KeyB,
        "c" => Code::KeyC,
        "d" => Code::KeyD,
        "e" => Code::KeyE,
        "f" => Code::KeyF,
        "g" => Code::KeyG,
        "h" => Code::KeyH,
        "i" => Code::KeyI,
        "j" => Code::KeyJ,
        "k" => Code::KeyK,
        "l" => Code::KeyL,
        "m" => Code::KeyM,
        "n" => Code::KeyN,
        "o" => Code::KeyO,
        "p" => Code::KeyP,
        "q" => Code::KeyQ,
        "r" => Code::KeyR,
        "s" => Code::KeyS,
        "t" => Code::KeyT,
        "u" => Code::KeyU,
        "v" => Code::KeyV,
        "w" => Code::KeyW,
        "x" => Code::KeyX,
        "y" => Code::KeyY,
        "z" => Code::KeyZ,
        "0" => Code::Digit0,
        "1" => Code::Digit1,
        "2" => Code::Digit2,
        "3" => Code::Digit3,
        "4" => Code::Digit4,
        "5" => Code::Digit5,
        "6" => Code::Digit6,
        "7" => Code::Digit7,
        "8" => Code::Digit8,
        "9" => Code::Digit9,
        "/" | "slash" => Code::Slash,
        "\\" | "backslash" => Code::Backslash,
        "." | "period" => Code::Period,
        "," | "comma" => Code::Comma,
        ";" | "semicolon" => Code::Semicolon,
        "'" | "quote" => Code::Quote,
        "`" | "backquote" => Code::Backquote,
        "-" | "minus" => Code::Minus,
        "=" | "equal" => Code::Equal,
        "[" | "bracketleft" => Code::BracketLeft,
        "]" | "bracketright" => Code::BracketRight,
        _ => return None,
    };

    let mods = if modifiers.is_empty() {
        None
    } else {
        Some(modifiers)
    };
    Some(Shortcut::new(mods, code))
}

async fn build_ai_memory_summary(
    history_store: &storage::HistoryStore,
    config: &storage::AppConfig,
    token_store: &tauri::State<'_, SessionTokenStore>,
    account_user_id: Option<&str>,
) -> Result<Option<memory::AiSummaryDraft>, String> {
    if config.llm_provider == "cloud" {
        let cloud_token = token_store
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if cloud_token.trim().is_empty() {
            return Ok(None);
        }
        return Ok(None);
    }

    if config.llm_api_key.trim().is_empty() || config.llm_base_url.trim().is_empty() {
        return Ok(None);
    }

    let entries = history_store
        .list_memory_history_entries(account_user_id)
        .await
        .map_err(|e| e.to_string())?;
    let prompt = match memory::build_ai_summary_prompt(&entries) {
        Some(prompt) => prompt,
        None => return Ok(None),
    };

    let body = serde_json::json!({
        "model": config.llm_model,
        "messages": [
            {
                "role": "system",
                "content": "You extract compact long-term memories for a desktop voice product. Output strict JSON only."
            },
            {
                "role": "user",
                "content": prompt
            }
        ],
        "max_tokens": 1200,
        "temperature": 0.2,
        "stream": false
    });

    let client = reqwest::Client::new();
    let response = client
        .post(format!(
            "{}/chat/completions",
            config.llm_base_url.trim_end_matches('/')
        ))
        .header("Authorization", format!("Bearer {}", config.llm_api_key))
        .header("Content-Type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(45))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        return Err(format!(
            "AI summary request failed with {}: {}",
            status, text
        ));
    }

    let payload: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    let content = payload["choices"][0]["message"]["content"]
        .as_str()
        .or_else(|| payload["choices"][0]["message"]["reasoning_content"].as_str())
        .unwrap_or_default();

    Ok(memory::parse_ai_summary_response(content))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hotkey_ctrl_slash() {
        let s = parse_hotkey("Ctrl+/");
        assert!(s.is_some());
        let s = s.unwrap();
        assert_eq!(s.mods, Modifiers::CONTROL);
        assert_eq!(s.key, Code::Slash);
    }

    #[test]
    fn test_parse_hotkey_ctrl_shift_a() {
        let s = parse_hotkey("Ctrl+Shift+A");
        assert!(s.is_some());
        let s = s.unwrap();
        assert_eq!(s.mods, Modifiers::CONTROL | Modifiers::SHIFT);
        assert_eq!(s.key, Code::KeyA);
    }

    #[test]
    fn test_parse_hotkey_case_insensitive() {
        let s = parse_hotkey("cTrL+/");
        assert!(s.is_some());
        let s = s.unwrap();
        assert_eq!(s.mods, Modifiers::CONTROL);
        assert_eq!(s.key, Code::Slash);
    }

    #[test]
    fn test_parse_hotkey_f_keys() {
        for (key, expected) in [("F1", Code::F1), ("F12", Code::F12)] {
            let s = parse_hotkey(&format!("Ctrl+{}", key));
            assert!(s.is_some(), "Failed to parse Ctrl+{}", key);
            assert_eq!(s.unwrap().key, expected);
        }
    }

    #[test]
    fn test_parse_hotkey_meta_modifier() {
        for name in ["Meta", "Super", "Win", "Cmd"] {
            let s = parse_hotkey(&format!("{}+A", name));
            assert!(s.is_some(), "Failed to parse {}+A", name);
            assert_eq!(s.unwrap().mods, Modifiers::SUPER);
        }
    }

    #[test]
    fn test_parse_hotkey_no_modifier() {
        let s = parse_hotkey("A");
        assert!(s.is_some());
        assert_eq!(s.unwrap().mods, Modifiers::empty());
    }

    #[test]
    fn test_parse_hotkey_invalid_key() {
        let s = parse_hotkey("Alt+InvalidKey");
        assert!(s.is_none());
    }

    #[test]
    fn test_parse_hotkey_empty_string() {
        let s = parse_hotkey("");
        assert!(s.is_none());
    }

    #[test]
    fn test_parse_hotkey_digits() {
        let s = parse_hotkey("Ctrl+0");
        assert!(s.is_some());
        assert_eq!(s.unwrap().key, Code::Digit0);

        let s = parse_hotkey("Ctrl+9");
        assert!(s.is_some());
        assert_eq!(s.unwrap().key, Code::Digit9);
    }

    #[test]
    fn test_parse_hotkey_navigation_keys() {
        for (key, expected) in [
            ("Enter", Code::Enter),
            ("Tab", Code::Tab),
            ("Escape", Code::Escape),
            ("Backspace", Code::Backspace),
            ("Delete", Code::Delete),
            ("Up", Code::ArrowUp),
            ("Down", Code::ArrowDown),
        ] {
            let s = parse_hotkey(&format!("Alt+{}", key));
            assert!(s.is_some(), "Failed to parse Alt+{}", key);
            assert_eq!(s.unwrap().key, expected);
        }
    }

    #[test]
    fn classify_stt_probe_accepts_volcengine_silence_rejections() {
        let result = classify_stt_probe_response(
            "volcengine-flash",
            400,
            "40000001",
            "Normal silence audio",
            r#"{"message":"no valid speech in audio"}"#,
        );
        assert_eq!(result, SttProbeClassification::ReachableButSampleRejected);
    }

    #[test]
    fn classify_stt_probe_rejects_auth_failures() {
        let result = classify_stt_probe_response(
            "volcengine-flash",
            401,
            "",
            "",
            r#"{"message":"invalid api key"}"#,
        );
        assert_eq!(result, SttProbeClassification::AuthFailure);
    }

    #[test]
    fn classify_stt_probe_keeps_real_endpoint_failures_as_errors() {
        let result = classify_stt_probe_response("volcengine-flash", 404, "", "", "not found");
        assert_eq!(result, SttProbeClassification::RequestFailure);
    }

    #[test]
    fn classify_stt_probe_accepts_header_only_silence_rejections() {
        let result =
            classify_stt_probe_response("volcengine-standard", 200, "20000003", "OK", "{}");
        assert_eq!(result, SttProbeClassification::ReachableButSampleRejected);
    }

    #[test]
    fn classify_stt_probe_accepts_volcengine_empty_audio_status() {
        let result =
            classify_stt_probe_response("volcengine-flash", 200, "45000002", "empty audio", "{}");
        assert_eq!(result, SttProbeClassification::ReachableButSampleRejected);
    }

    #[test]
    fn classify_stt_probe_uses_api_header_status_for_http_200_failures() {
        let result = classify_stt_probe_response(
            "volcengine-standard",
            200,
            "45000001",
            "invalid request",
            "{}",
        );
        assert_eq!(result, SttProbeClassification::RequestFailure);
    }

    #[test]
    fn merge_config_update_preserves_current_audio_and_credentials_from_stale_defaults() {
        let mut current = storage::AppConfig::default();
        current.stt_provider = "volcengine-standard".to_string();
        current.stt_api_key = "real-stt-key".to_string();
        current.llm_api_key = "real-llm-key".to_string();
        current.audio_input_device = "麦克风 (Blue Snowball)".to_string();
        current.hotkey = "AltRight".to_string();

        let incoming = storage::AppConfig::default();
        let merged = merge_config_update(&current, &incoming);

        assert_eq!(merged.stt_provider, "volcengine-standard");
        assert_eq!(merged.stt_api_key, "real-stt-key");
        assert_eq!(merged.llm_api_key, "real-llm-key");
        assert_eq!(merged.audio_input_device, "麦克风 (Blue Snowball)");
        assert_eq!(merged.hotkey, "AltRight");
    }

    #[test]
    fn explicit_switch_to_cloud_opus_is_allowed() {
        let mut current = storage::AppConfig::default();
        current.stt_provider = "volcengine-standard".into();
        current.stt_api_key = "example".into();
        let mut incoming = current.clone();
        incoming.stt_provider = "cloud-opus".into();
        incoming.stt_api_key.clear();
        assert_eq!(
            merge_config_update(&current, &incoming).stt_provider,
            "cloud-opus"
        );
    }

    #[test]
    fn merge_config_update_preserves_standard_stt_when_stale_save_switches_to_flash() {
        let mut current = storage::AppConfig::default();
        current.stt_provider = "volcengine-standard".to_string();
        current.stt_api_key = "real-stt-key".to_string();
        current.llm_api_key = "real-llm-key".to_string();
        current.audio_input_device = "麦克风 (Blue Snowball)".to_string();

        let mut incoming = current.clone();
        incoming.stt_provider = "volcengine-flash".to_string();
        incoming.audio_input_device.clear();
        incoming.llm_api_key.clear();

        let merged = merge_config_update(&current, &incoming);

        assert_eq!(merged.stt_provider, "volcengine-standard");
        assert_eq!(merged.stt_api_key, "real-stt-key");
        assert_eq!(merged.llm_api_key, "real-llm-key");
        assert_eq!(merged.audio_input_device, "麦克风 (Blue Snowball)");
    }
}
pub fn run() {
    init_diagnostic_logging();
    tracing::info!("VoiceSlate starting with diagnostic file logging enabled");

    tauri::Builder::default()
        .plugin(tauri_plugin_sql::Builder::default().build())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Deep-link URL forwarding is handled automatically by the
            // "deep-link" feature of single-instance plugin.
            // Prefer the child pet window in the child lab build so users see
            // the lightweight entry first.
            if let Some(window) = app.get_webview_window("child_pet") {
                let _ = window.show();
                let _ = window.set_focus();
            } else if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .setup(|app| {
            // Open devtools only when the "devtools" feature is explicitly enabled
            #[cfg(feature = "devtools")]
            {
                if let Some(window) = app.get_webview_window("main") {
                    window.open_devtools();
                }
                if let Some(window) = app.get_webview_window("child_pet") {
                    window.open_devtools();
                }
                if let Some(window) = app.get_webview_window("capsule") {
                    window.open_devtools();
                }
                if let Some(window) = app.get_webview_window("capture") {
                    window.open_devtools();
                }
            }

            let app_handle = app.handle().clone();

            // Initialize data directory and database
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db_path = storage::growth::prepare(&data_dir)?;
            ensure_local_backend_service(app_handle.clone(), data_dir.clone());

            // Initialize stores
            let config_manager = storage::ConfigManager::new(app_handle.clone());
            let history_store = storage::HistoryStore::new(db_path.clone())
                .map_err(|e| anyhow::anyhow!("Failed to init history store: {}", e))?;
            let dictionary_store = storage::DictionaryStore::new(db_path)
                .map_err(|e| anyhow::anyhow!("Failed to init dictionary store: {}", e))?;
            let pipeline_handle = pipeline::PipelineHandle::new(app_handle.clone());

            // Load initial config to get hotkey
            let initial_config =
                tauri::async_runtime::block_on(config_manager.load()).unwrap_or_default();

            app.manage(config_manager);
            app.manage(history_store);
            storage::growth::start_maintenance(app.handle().clone());
            app.manage(dictionary_store);
            app.manage(pipeline_handle);
            app.manage(HotkeyModeCache(Arc::new(Mutex::new(
                initial_config.hotkey_mode.clone(),
            ))));
            app.manage(HotkeyBindingCache(Arc::new(Mutex::new(
                initial_config.hotkey.clone(),
            ))));
            app.manage(ShortcutBindingsCache(Arc::new(Mutex::new(
                shortcut_bindings_from_config(&initial_config),
            ))));
            app.manage(ActiveRecordingSessionCache(Arc::new(Mutex::new(None))));
            app.manage(HotkeyPausedCache(Arc::new(AtomicBool::new(false))));
            app.manage(HotkeyPressGuard(Arc::new(Mutex::new(None))));
            app.manage(CloseToTrayCache(Arc::new(Mutex::new(
                initial_config.close_to_tray,
            ))));
            app.manage(SessionTokenStore(Arc::new(Mutex::new(String::new()))));
            app.manage(voice_identity::AccountContextStore(Arc::new(Mutex::new(
                voice_identity::AccountContext {
                    user_id: None,
                    plan: "free".to_string(),
                },
            ))));

            if initial_config.auto_start {
                if let Err(err) = set_platform_autostart(app.handle(), true) {
                    tracing::warn!("未能设置开机启动：{}", err);
                }
            }

            // Register global shortcut from config
            let handler = build_shortcut_handler(app_handle.clone());
            app.handle().plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(handler)
                    .build(),
            )?;
            if let Err(e) = register_configured_shortcuts(&app_handle, &initial_config) {
                tracing::warn!(
                    "Failed to register shortcut '{}' (fallbacks may still work): {e}",
                    initial_config.hotkey
                );
            }

            #[cfg(target_os = "windows")]
            spawn_windows_alt_hook(app_handle.clone());

            let has_child_pet_window = app.get_webview_window("child_pet").is_some();

            if let Some(child_pet) = app.get_webview_window("child_pet") {
                let _ = child_pet.show();
            }

            if !has_child_pet_window {
                let guard_app = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        let Ok(config) = guard_app.state::<storage::ConfigManager>().load().await
                        else {
                            continue;
                        };
                        if !config.capsule_auto_hide {
                            if let Some(win) = guard_app.get_webview_window("capsule") {
                                if !win.is_visible().unwrap_or(true) {
                                    let _ = win.set_always_on_top(true);
                                    let _ = win.show();
                                }
                            }
                        }
                    }
                });
                if let Some(capsule) = app.get_webview_window("capsule") {
                    let _ = capsule.set_always_on_top(true);
                    let _ = capsule.show();
                }
            }

            // System tray
            let tray_menu = build_tray_menu(&app_handle, false, true)
                .map_err(|e| anyhow::anyhow!("Failed to build tray menu: {}", e))?;

            let tray = TrayIconBuilder::new()
                .icon(
                    app.default_window_icon()
                        .expect("default window icon missing")
                        .clone(),
                )
                .menu(&tray_menu)
                .tooltip("VoiceSlate")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "quit" => {
                        app.exit(0);
                    }
                    "show_hide" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let visible = window.is_visible().unwrap_or(false);
                            if visible {
                                let _ = window.hide();
                            } else {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                            refresh_tray(app);
                        }
                    }
                    "record" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let pipeline = handle.state::<pipeline::PipelineHandle>();
                            if pipeline.current_state() == pipeline::PipelineState::Idle {
                                if let Err(e) = start_pipeline_session(
                                    &handle,
                                    &pipeline,
                                    ShortcutAction::Record,
                                    None,
                                )
                                .await
                                {
                                    tracing::error!("Tray start recording failed: {}", e);
                                }
                            } else if pipeline.current_state() == pipeline::PipelineState::Recording
                            {
                                if let Err(e) = stop_pipeline_session(&handle, &pipeline).await {
                                    tracing::error!("Tray stop recording failed: {}", e);
                                }
                            }
                        });
                    }
                    "settings" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.emit("tray:settings", ());
                            let _ = window.show();
                            let _ = window.set_focus();
                            refresh_tray(app);
                        }
                    }
                    "history" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.emit("tray:history", ());
                            let _ = window.show();
                            let _ = window.set_focus();
                            refresh_tray(app);
                        }
                    }
                    "account" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.emit("navigate", "#/account");
                            let _ = window.show();
                            let _ = window.set_focus();
                            refresh_tray(app);
                        }
                    }
                    "about" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.emit("tray:about", ());
                            let _ = window.show();
                            let _ = window.set_focus();
                            refresh_tray(app);
                        }
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    let should_show = matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } | TrayIconEvent::DoubleClick {
                            button: MouseButton::Left,
                            ..
                        }
                    );
                    if should_show {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                            refresh_tray(app);
                        }
                    }
                })
                .build(app)?;

            app.manage(TrayHandle {
                tray: Mutex::new(tray),
            });

            // Windows 主窗口关闭时退出所有辅助窗口。录音和转写进行中保护未完成的内容。
            if let Some(main_window) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                main_window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        let close_to_tray = *handle
                            .state::<CloseToTrayCache>()
                            .0
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        let desktop_exit = cfg!(target_os = "windows") && !has_child_pet_window;
                        if desktop_exit
                            && handle.state::<pipeline::PipelineHandle>().current_state()
                                != pipeline::PipelineState::Idle
                        {
                            api.prevent_close();
                            let _ = handle.emit("pipeline:error", "请先完成或取消录音");
                            return;
                        }
                        if desktop_exit || close_to_tray {
                            api.prevent_close();
                            // Save window state before hiding (skip if minimized)
                            if let Some(w) = handle.get_webview_window("main") {
                                if let (Ok(pos), Ok(size)) = (w.outer_position(), w.outer_size()) {
                                    if pos.x > -1000
                                        && pos.y > -1000
                                        && size.width >= 720
                                        && size.height >= 480
                                    {
                                        let ws = WindowState {
                                            x: pos.x,
                                            y: pos.y,
                                            width: size.width,
                                            height: size.height,
                                        };
                                        if let Ok(store) = handle.store("settings.json") {
                                            if let Ok(val) = serde_json::to_value(&ws) {
                                                store.set("window_state", val);
                                                let _ = store.save();
                                            }
                                        }
                                    }
                                }
                                if !desktop_exit {
                                    let _ = w.hide();
                                }
                            }
                            if desktop_exit {
                                handle.exit(0);
                            } else {
                                refresh_tray(&handle);
                            }
                        }
                    }
                });
            }

            // Restore window state from previous session
            if let Ok(store) = app.handle().store("settings.json") {
                if let Some(val) = store.get("window_state") {
                    if let Ok(ws) = serde_json::from_value::<WindowState>(val.clone()) {
                        // Validate: skip if coordinates are off-screen (e.g. -32000 from minimized state)
                        if ws.x > -1000 && ws.y > -1000 && ws.width >= 720 && ws.height >= 480 {
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.set_position(tauri::Position::Physical(
                                    tauri::PhysicalPosition::new(ws.x, ws.y),
                                ));
                                let _ = window.set_size(tauri::Size::Physical(
                                    tauri::PhysicalSize::new(ws.width, ws.height),
                                ));
                            }
                        }
                    }
                }
            }

            // Start minimized: only show window if not configured to start minimized
            if !initial_config.start_minimized {
                if let Some(window) = app.get_webview_window("child_pet") {
                    let _ = window.show();
                    let _ = window.set_focus();
                } else if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }

            tracing::info!("VoiceSlate started");

            #[cfg(target_os = "windows")]
            {
                tauri::async_runtime::spawn(async move {
                    loop {
                        crate::app_detector::refresh_last_external_app();
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                    }
                });
            }

            // P1-2: Pre-warm HTTP connection pool in background
            let warm_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let pipeline = warm_handle.state::<pipeline::PipelineHandle>();
                pipeline.pre_warm().await;
            });

            let memory_warm_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                let dictionary = memory_warm_handle
                    .state::<storage::DictionaryStore>()
                    .words()
                    .await;
                let config = memory_warm_handle
                    .state::<storage::ConfigManager>()
                    .load()
                    .await
                    .unwrap_or_default();
                let history = memory_warm_handle.state::<storage::HistoryStore>();
                let _ = history
                    .rebuild_memories(&dictionary, config.project_memory_enabled, None)
                    .await;
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_recording,
            stop_recording,
            storage::growth::growth_action,
            start_growth_note,
            growth_note_active,
            cancel_growth_note,
            run_text_command,
            capture_screenshot,
            complete_screenshot_capture,
            cancel_screenshot_capture,
            abort_recording,
            check_accessibility_permission,
            request_accessibility_permission,
            get_config,
            update_config,
            list_audio_input_devices,
            measure_audio_input_health,
            test_stt_connection,
            test_llm_connection,
            recover_stt_api_key,
            bench_stt_connection,
            bench_llm_connection,
            fetch_llm_models,
            get_history,
            search_history,
            update_history_correction,
            get_stt_correction_suggestions,
            mark_stt_correction_suggestion,
            get_history_stats,
            clear_history,
            get_corpus_insights,
            search_corpus_archives,
            get_memory_center,
            add_memory_entry,
            delete_memory_entry,
            set_memory_entry_enabled,
            get_voice_identity_center,
            record_voice_profile_sample,
            finalize_voice_profile_enrollment,
            set_voice_profile_enabled,
            set_voice_profile_sync_mode,
            delete_voice_profile,
            get_dictionary,
            add_dictionary_entry,
            remove_dictionary_entry,
            update_hotkey,
            pause_hotkey,
            resume_hotkey,
            set_auto_start,
            set_session_token,
            set_account_context,
            crate::experiments::child_slot::child_pipeline::process_child_voice_text,
            crate::experiments::child_slot::child_pipeline::process_child_voice_audio,
            crate::experiments::child_slot::child_pipeline::synthesize_child_tts,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
