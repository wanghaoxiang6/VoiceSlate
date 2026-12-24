use anyhow::Result;
use enigo::{Direction, Enigo, Key, Keyboard, Settings as EnigoSettings};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use tauri::Emitter;
use tauri::Manager;
use tokio::sync::Notify;

use crate::app_detector;
use crate::audio::{AudioCaptureHandle, AudioConfig};
use crate::llm::{self, LlmConfig, PolishRequest};
use crate::memory;
use crate::output::{self, OutputMode};
use crate::quick_actions::{parse_text_command, QuickActionKind, QuickActionSpec};
use crate::storage;
use crate::stt::{self, SttConfig, TranscriptEvent};
use crate::voice_identity;
use crate::SessionTokenStore;

// ─── Timing constants ───

/// On macOS, verify whether the process has been granted Accessibility (Assistive Access)
/// permission. enigo uses CGEventPost under the hood, which requires this permission;
/// without it all synthesised key events are silently dropped by the OS.
/// Returns true on all non-macOS platforms (no permission needed).
pub fn is_accessibility_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        #[link(name = "ApplicationServices", kind = "framework")]
        extern "C" {
            fn AXIsProcessTrusted() -> u8;
        }
        unsafe { AXIsProcessTrusted() != 0 }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// On macOS, request Accessibility permission by showing the system authorization dialog.
/// Uses AXIsProcessTrustedWithOptions with kAXTrustedCheckOptionPrompt = true.
/// Returns true if permission is already granted or on non-macOS platforms.
pub fn request_accessibility_permission() -> bool {
    #[cfg(target_os = "macos")]
    {
        #[link(name = "ApplicationServices", kind = "framework")]
        extern "C" {
            fn AXIsProcessTrustedWithOptions(options: *mut std::ffi::c_void) -> u8;
        }
        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            fn CFDictionaryCreate(
                allocator: *mut std::ffi::c_void,
                keys: *const *mut std::ffi::c_void,
                values: *const *mut std::ffi::c_void,
                num_values: isize,
                key_callbacks: *const std::ffi::c_void,
                value_callbacks: *const std::ffi::c_void,
            ) -> *mut std::ffi::c_void;
            fn CFStringCreateWithCString(
                allocator: *mut std::ffi::c_void,
                c_str: *const i8,
                encoding: u32,
            ) -> *mut std::ffi::c_void;
            static kCFTypeDictionaryKeyCallBacks: std::ffi::c_void;
            static kCFTypeDictionaryValueCallBacks: std::ffi::c_void;
        }
        // kCFBooleanTrue — we link CoreFoundation and use the known address pattern
        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            static kCFBooleanTrue: *mut std::ffi::c_void;
        }
        // kCFStringEncodingUTF8 = 0x08000100
        const K_CF_STRING_ENCODING_UTF8: u32 = 0x08000100;

        unsafe {
            let key = CFStringCreateWithCString(
                std::ptr::null_mut(),
                b"kAXTrustedCheckOptionPrompt\0".as_ptr() as *const i8,
                K_CF_STRING_ENCODING_UTF8,
            );
            let value = kCFBooleanTrue;

            let options = CFDictionaryCreate(
                std::ptr::null_mut(),
                &[key] as *const *mut std::ffi::c_void,
                &[value] as *const *mut std::ffi::c_void,
                1,
                &kCFTypeDictionaryKeyCallBacks as *const std::ffi::c_void,
                &kCFTypeDictionaryValueCallBacks as *const std::ffi::c_void,
            );

            let trusted = AXIsProcessTrustedWithOptions(options);
            // options is leaked (trivial — called at most a few times)
            trusted != 0
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Delay before capturing selected text to ensure hotkey modifiers are released.
const SELECTED_TEXT_CAPTURE_DELAY_MS: u64 = 60;
/// Delay after simulating Ctrl+C to let the clipboard update.
const CLIPBOARD_COPY_SETTLE_MS: u64 = 100;
/// Interval for polling audio volume during recording.
const VOLUME_POLL_INTERVAL_MS: u64 = 50;
/// Timeout for STT finalization after recording stops.
const STT_FINALIZE_TIMEOUT_SECS: u64 = 120;

fn apply_stt_corrections(text: &str, config: &storage::AppConfig) -> String {
    if !config.stt_correction_enabled {
        return text.to_string();
    }

    config
        .stt_corrections
        .iter()
        .filter(|item| item.enabled && !item.from.trim().is_empty())
        .fold(text.to_string(), |current, item| {
            current.replace(&item.from, &item.to)
        })
}

fn choose_output_text(polished_text: String, fallback_stt_text: &str) -> String {
    if polished_text.trim().is_empty() {
        fallback_stt_text.to_string()
    } else {
        polished_text
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct AudioStats {
    sample_count: usize,
    duration_ms: i64,
    peak: f32,
    rms: f32,
    non_silent_ratio: f32,
}

impl AudioStats {
    fn likely_silent(self) -> bool {
        self.sample_count == 0
            || self.peak < 0.015
            || self.rms < 0.003
            || self.non_silent_ratio < 0.01
    }
}

fn empty_transcript_message(
    config: &storage::AppConfig,
    duration_ms: Option<i64>,
    audio_stats: Option<AudioStats>,
) -> String {
    if audio_stats.is_some_and(AudioStats::likely_silent) {
        let device = config.audio_input_device.trim();
        let device = if device.is_empty() {
            "the current Windows default microphone"
        } else {
            device
        };

        return format!(
            "Recording finished, but VoiceSlate captured silence from {device}. This is a microphone input issue, not a VoiceSlate backend port issue. If you are using WO Mic, reopen/reconnect the WO Mic client and confirm its phone port; otherwise choose a working microphone in Settings > Speech Recognition."
        );
    }

    match duration_ms {
        Some(ms) if ms > 900 => {
            "Speech was recorded, but transcription came back empty. Please try again, or switch to Volcengine Standard in Settings.".to_string()
        }
        Some(ms) if ms > 0 => {
            "Recording was too short or too quiet. Please hold the hotkey a little longer and speak clearly.".to_string()
        }
        _ => "No speech detected. Please try again.".to_string(),
    }
}

fn calculate_pcm16_mono_stats(audio: &[u8], sample_rate: u32) -> AudioStats {
    if audio.len() < 2 || sample_rate == 0 {
        return AudioStats::default();
    }

    let mut sample_count = 0usize;
    let mut sum_squares = 0.0f64;
    let mut peak = 0.0f32;
    let mut non_silent = 0usize;

    for chunk in audio.chunks_exact(2) {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / i16::MAX as f32;
        let abs = sample.abs();
        peak = peak.max(abs);
        sum_squares += (sample as f64) * (sample as f64);
        if abs >= 0.01 {
            non_silent += 1;
        }
        sample_count += 1;
    }

    if sample_count == 0 {
        return AudioStats::default();
    }

    AudioStats {
        sample_count,
        duration_ms: ((sample_count as f64 / sample_rate as f64) * 1000.0).round() as i64,
        peak,
        rms: (sum_squares / sample_count as f64).sqrt() as f32,
        non_silent_ratio: non_silent as f32 / sample_count as f32,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineState {
    Idle,
    Recording,
    Transcribing,
    Polishing,
    Outputting,
}

#[derive(Debug, Clone, serde::Serialize)]
struct QuickAnswerPayload {
    question: String,
    answer: String,
}

impl PipelineState {
    fn as_u8(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Recording => 1,
            Self::Transcribing => 2,
            Self::Polishing => 3,
            Self::Outputting => 4,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Recording,
            2 => Self::Transcribing,
            3 => Self::Polishing,
            4 => Self::Outputting,
            _ => Self::Idle,
        }
    }
}

#[derive(Default)]
struct SessionEnd {
    note_key: Mutex<Option<String>>,
    private: AtomicBool,
    owner: Mutex<String>,
    done: Notify,
    // 每轮录音单独保存音频、文字和取消标记。下一轮不会重置上一轮的标记。
    aborted: AtomicBool,
    closed: AtomicBool,
    recorded_audio: Mutex<Vec<u8>>,
    accumulated_text: Mutex<String>,
    // 仅本轮识别失败时暂存，取出后不在此处保留凭据。
    retry: Mutex<Option<Box<dyn stt::SttProvider>>>,
}

#[derive(Clone, Default)]
struct SessionSignal {
    current: Arc<Mutex<Arc<SessionEnd>>>,
}

impl SessionSignal {
    fn new() -> Self {
        Self::default()
    }

    fn begin_new_session(&self) -> Arc<SessionEnd> {
        let signal = Arc::new(SessionEnd::default());
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = signal.clone();
        signal
    }

    fn current(&self) -> Arc<SessionEnd> {
        self.current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn active(&self, id: &Arc<SessionEnd>) -> bool {
        !id.aborted.load(Ordering::SeqCst) && Arc::ptr_eq(id, &self.current())
    }

    fn notify_current(&self) {
        self.current().done.notify_one();
    }
}

#[cfg(target_os = "windows")]
async fn confirm_recognition_retry() -> bool {
    tokio::task::spawn_blocking(|| {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, IDRETRY, MB_ICONWARNING, MB_RETRYCANCEL, MB_TOPMOST,
        };
        let title: Vec<u16> = "VoiceSlate · 转写未完成"
            .encode_utf16()
            .chain([0])
            .collect();
        let message: Vec<u16> = concat!(
            "未收到识别结果，录音仍在本次会话中。\n\n",
            "请确认网络已恢复，再点“重试”，无需重新录音。\n",
            "若服务端已收到上次请求，重试可能重复计费。\n\n",
            "点“取消”或退出程序将放弃这段录音。"
        )
        .encode_utf16()
        .chain([0])
        .collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_RETRYCANCEL | MB_ICONWARNING | MB_TOPMOST,
            ) == IDRETRY
        }
    })
    .await
    .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
async fn confirm_recognition_retry() -> bool {
    false
}

pub struct PipelineHandle {
    app_handle: tauri::AppHandle,
    state: Arc<AtomicU8>,
    audio_handle: Arc<Mutex<Option<AudioCaptureHandle>>>,
    audio_volume: Arc<Mutex<f32>>,
    stt_done: SessionSignal,
    preloaded_config: Arc<Mutex<Option<storage::AppConfig>>>,
    preloaded_app_ctx: Arc<Mutex<Option<app_detector::AppContext>>>,
    preloaded_dictionary: Arc<Mutex<Option<Vec<String>>>>,
    preloaded_selected_text: Arc<Mutex<Option<String>>>,
    pending_quick_action: Arc<Mutex<Option<QuickActionSpec>>>,
    recording_start: Arc<Mutex<Option<std::time::Instant>>>,
    shared_client: reqwest::Client,
    /// Serializes start()/stop() so that stop() waits for start() to finish
    /// its setup before reading shared state (preloaded_config, audio_handle, etc.).
    /// Without this, a quick press-release in hold mode causes stop() to run
    /// while start() is still connecting to STT, finding empty fields.
    pipeline_lock: tokio::sync::Mutex<()>,
}

// 确认收到第一段录音数据，再允许界面显示录音中。静音数据也算设备已就绪。
async fn open_microphone(
    config: AudioConfig,
) -> Result<(
    AudioCaptureHandle,
    tokio::sync::mpsc::Receiver<Vec<u8>>,
    Vec<u8>,
)> {
    let (handle, mut receiver) = AudioCaptureHandle::start(config).map_err(|error| {
        tracing::error!("启动麦克风失败：{}", error);
        anyhow::anyhow!("麦克风不可用，请重连")
    })?;
    let first = match tokio::time::timeout(std::time::Duration::from_secs(3), receiver.recv()).await
    {
        Ok(Some(data)) if !data.is_empty() => data,
        Ok(_) => anyhow::bail!("麦克风不可用，请重连"),
        Err(_) => anyhow::bail!("麦克风无响应，请重试"),
    };
    Ok((handle, receiver, first))
}

impl PipelineHandle {
    pub fn new(app_handle: tauri::AppHandle) -> Self {
        Self {
            app_handle,
            state: Arc::new(AtomicU8::new(PipelineState::Idle.as_u8())),
            audio_handle: Arc::new(Mutex::new(None)),
            audio_volume: Arc::new(Mutex::new(0.0)),
            stt_done: SessionSignal::new(),
            preloaded_config: Arc::new(Mutex::new(None)),
            preloaded_app_ctx: Arc::new(Mutex::new(None)),
            preloaded_dictionary: Arc::new(Mutex::new(None)),
            preloaded_selected_text: Arc::new(Mutex::new(None)),
            pending_quick_action: Arc::new(Mutex::new(None)),
            recording_start: Arc::new(Mutex::new(None)),
            shared_client: reqwest::Client::new(),
            pipeline_lock: tokio::sync::Mutex::new(()),
        }
    }

    fn set_state(&self, new_state: PipelineState) {
        self.state.store(new_state.as_u8(), Ordering::SeqCst);
        let _ = self.app_handle.emit("pipeline:state", new_state);

        // Update tray tooltip + menu to reflect pipeline state
        if let Some(tray_handle) = self.app_handle.try_state::<crate::TrayHandle>() {
            let tooltip = match new_state {
                PipelineState::Recording => "VoiceSlate - Recording...",
                PipelineState::Transcribing => "VoiceSlate - Transcribing...",
                PipelineState::Polishing => "VoiceSlate - Polishing...",
                PipelineState::Outputting => "VoiceSlate - Outputting...",
                PipelineState::Idle => "VoiceSlate",
            };
            if let Ok(t) = tray_handle.tray.lock() {
                let _ = t.set_tooltip(Some(tooltip));
            }
        }
        crate::refresh_tray(&self.app_handle);
    }

    pub fn current_state(&self) -> PipelineState {
        PipelineState::from_u8(self.state.load(Ordering::SeqCst))
    }

    /// Immediately abort the pipeline regardless of current state.
    /// Stops audio capture, forces state to Idle, and signals any
    /// ongoing stop() to exit early via abort_flag.
    pub fn abort(&self) {
        tracing::info!(
            "Pipeline abort requested (current state: {:?})",
            self.current_state()
        );

        let session = self.stt_done.current();
        session.aborted.store(true, Ordering::SeqCst);
        session.closed.store(true, Ordering::SeqCst);

        // Stop audio capture (closes channel → STT task terminates naturally)
        {
            let mut handle = self.audio_handle.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref mut h) = *handle {
                h.stop();
            }
            *handle = None;
        }

        // Unblock stop() if it's waiting on the active session's STT completion signal.
        self.stt_done.notify_current();

        session
            .accumulated_text
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        session
            .recorded_audio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *self
            .pending_quick_action
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;

        // Force state to Idle — emits pipeline:state event to sync frontend
        self.set_state(PipelineState::Idle);
    }

    /// Capture selected text from the foreground app by simulating Ctrl+C / Cmd+C.
    /// Must be called when no hotkey modifier keys are physically held down.
    /// Called from async context via block_in_place, so std::thread::sleep is acceptable.
    fn capture_selected_text(&self) -> Option<String> {
        let mut clipboard = arboard::Clipboard::new().ok()?;
        let backup = clipboard.get_text().ok();

        if let Ok(mut enigo) = Enigo::new(&EnigoSettings::default()) {
            #[cfg(target_os = "macos")]
            let modifier = Key::Meta;
            #[cfg(not(target_os = "macos"))]
            let modifier = Key::Control;

            let pressed = enigo.key(modifier, Direction::Press).is_ok();
            if pressed {
                let _ = enigo.key(Key::Unicode('c'), Direction::Click);
                let _ = enigo.key(modifier, Direction::Release);
            }
        }

        std::thread::sleep(std::time::Duration::from_millis(CLIPBOARD_COPY_SETTLE_MS));

        let selected = clipboard.get_text().ok();

        // Always restore clipboard
        if let Some(ref b) = backup {
            let _ = clipboard.set_text(b);
        }

        tracing::info!(
            "Selected text capture: backup_len={}, selected_len={}",
            backup.as_deref().map(|s| s.len()).unwrap_or(0),
            selected.as_deref().map(|s| s.len()).unwrap_or(0)
        );

        // On macOS, if Cmd+C had no effect (e.g., no Accessibility permission),
        // the clipboard is unchanged, so selected == backup — return None to avoid
        // passing stale clipboard content to the LLM as if it were selected text.
        match &selected {
            Some(s) if !s.trim().is_empty() => {
                if backup.as_deref() == Some(s.as_str()) {
                    tracing::debug!(
                        "Selected text equals clipboard backup — Cmd+C had no effect, ignoring"
                    );
                    None
                } else {
                    Some(s.clone())
                }
            }
            _ => None,
        }
    }

    async fn load_config(&self) -> storage::AppConfig {
        self.app_handle
            .state::<storage::ConfigManager>()
            .load()
            .await
            .unwrap_or_default()
    }

    async fn verify_recorded_voice(
        &self,
        session: &SessionEnd,
        config: &storage::AppConfig,
    ) -> Option<voice_identity::VoiceVerificationResult> {
        if !config.voice_identity_enabled {
            return None;
        }

        let account = self
            .app_handle
            .state::<voice_identity::AccountContextStore>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let history = self.app_handle.state::<storage::HistoryStore>();
        let profile = match history
            .enabled_voice_profile(account.user_id.as_deref())
            .await
        {
            Ok(Some(profile)) => profile,
            Ok(None) => {
                return Some(voice_identity::VoiceVerificationResult {
                    status: "skipped_no_profile".to_string(),
                    score: None,
                    matched: true,
                    message: Some("No enrolled voice profile.".to_string()),
                    profile_id: None,
                });
            }
            Err(error) => {
                tracing::warn!("Failed to load enabled voice profile: {}", error);
                return Some(voice_identity::VoiceVerificationResult {
                    status: "service_error_fallback_open".to_string(),
                    score: None,
                    matched: true,
                    message: Some(format!("Profile lookup failed: {error}")),
                    profile_id: None,
                });
            }
        };

        let recorded_audio = session
            .recorded_audio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if recorded_audio.len() < 16_000 {
            return Some(voice_identity::VoiceVerificationResult {
                status: "too_short".to_string(),
                score: None,
                matched: true,
                message: Some("Audio clip was too short for voice verification.".to_string()),
                profile_id: Some(profile.profile_id),
            });
        }

        let data_dir = match self.app_handle.path().app_data_dir() {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!(
                    "Failed to resolve app_data_dir for voice verification: {}",
                    error
                );
                return Some(voice_identity::VoiceVerificationResult {
                    status: "service_error_fallback_open".to_string(),
                    score: None,
                    matched: true,
                    message: Some(format!("app_data_dir unavailable: {error}")),
                    profile_id: Some(profile.profile_id),
                });
            }
        };

        let runtime_clip =
            match voice_identity::write_runtime_verification_clip(&data_dir, &recorded_audio).await
            {
                Ok(path) => path,
                Err(error) => {
                    tracing::warn!("Failed to write runtime verification clip: {}", error);
                    return Some(voice_identity::VoiceVerificationResult {
                        status: "service_error_fallback_open".to_string(),
                        score: None,
                        matched: true,
                        message: Some(format!("Failed to prepare clip: {error}")),
                        profile_id: Some(profile.profile_id),
                    });
                }
            };

        let script_path = match voice_identity::materialize_service_script(&data_dir) {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!("Failed to materialize voiceprint service script: {}", error);
                return Some(voice_identity::VoiceVerificationResult {
                    status: "service_error_fallback_open".to_string(),
                    score: None,
                    matched: true,
                    message: Some(format!("Failed to materialize service script: {error}")),
                    profile_id: Some(profile.profile_id),
                });
            }
        };

        let client = reqwest::Client::new();
        let result = match voice_identity::verify_profile_audio(
            &client,
            &script_path,
            &profile.profile_id,
            &voice_identity::embedding_path(&data_dir, &profile.profile_id),
            &runtime_clip,
            profile.threshold,
        )
        .await
        {
            Ok(result) => result,
            Err(error) => {
                tracing::warn!("Voice verification failed, falling back open: {}", error);
                voice_identity::VoiceVerificationResult {
                    status: "service_error_fallback_open".to_string(),
                    score: None,
                    matched: true,
                    message: Some(error.to_string()),
                    profile_id: Some(profile.profile_id),
                }
            }
        };

        let _ = history.record_voice_verification(&result).await;
        let _ = tokio::fs::remove_file(runtime_clip).await;
        Some(result)
    }

    pub async fn start_with_action(&self, action: QuickActionSpec) -> Result<()> {
        self.start_session(Some(action), None).await
    }

    pub async fn run_text_command(&self, text: String) -> Result<()> {
        let guard = self.pipeline_lock.lock().await;
        if self
            .state
            .compare_exchange(
                PipelineState::Idle.as_u8(),
                PipelineState::Transcribing.as_u8(),
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_err()
        {
            anyhow::bail!("请等当前录音处理完成");
        }
        let session = self.stt_done.begin_new_session();
        *session.owner.lock().unwrap() = self
            .app_handle
            .state::<storage::HistoryStore>()
            .current_scope();
        drop(guard);
        let config = self.load_config().await;
        let app_ctx = app_detector::detect_current_app();
        let dictionary_words = self
            .app_handle
            .state::<storage::DictionaryStore>()
            .words()
            .await;

        let selected_text = if config.selected_text_enabled {
            tokio::task::block_in_place(|| self.capture_selected_text())
        } else {
            None
        };

        if !self.stt_done.active(&session) {
            return Ok(());
        }
        let result = self
            .process_transcription(text, None, config, app_ctx, dictionary_words, selected_text)
            .await;
        if self.stt_done.active(&session) {
            self.set_state(PipelineState::Idle);
        }
        result
    }

    pub async fn start(&self) -> Result<()> {
        self.start_session(None, None).await
    }

    pub fn cancel_note(&self, key: &str) {
        let session = self.stt_done.current();
        if session.note_key.lock().unwrap().as_deref() == Some(key)
            && self.stt_done.active(&session)
        {
            self.abort();
        }
    }
    pub fn note_active(&self) -> bool {
        self.stt_done.current().note_key.lock().unwrap().is_some()
            && self.current_state() == PipelineState::Recording
    }
    pub async fn start_note(&self, key: String) -> Result<()> {
        self.start_session(None, Some(key)).await
    }

    async fn start_session(
        &self,
        action: Option<QuickActionSpec>,
        note_key: Option<String>,
    ) -> Result<()> {
        // Hold pipeline_lock for the entire setup so stop() cannot read
        // partially-initialised state (preloaded_config, audio_handle, etc.).
        let _guard = self.pipeline_lock.lock().await;
        if note_key.is_some() && self.current_state() != PipelineState::Idle {
            anyhow::bail!("请先完成当前录音");
        }

        // Atomic CAS: only one caller can transition Idle → Recording
        if self
            .state
            .compare_exchange(
                PipelineState::Idle.as_u8(),
                PipelineState::Recording.as_u8(),
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_err()
        {
            return Ok(());
        }
        // 先保留本次启动，供停止快捷键识别，暂不通知界面。
        let session_stt_done = self.stt_done.begin_new_session();
        let history = self.app_handle.state::<storage::HistoryStore>();
        *session_stt_done.owner.lock().unwrap() = history.current_scope();
        let preview = note_key.is_some();
        *session_stt_done.note_key.lock().unwrap() = note_key;
        let _ = self.app_handle.emit("growth:mode", preview);
        tracing::debug!("Created fresh STT completion signal for recording session");

        *self
            .pending_quick_action
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = action;
        let _ = self.app_handle.emit("stt:partial", "");
        let _ = self.app_handle.emit("stt:final", "");

        // P0-2: Load config BEFORE starting audio capture — fail fast on missing API key
        let config_data = self.load_config().await;
        *self
            .preloaded_config
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(config_data.clone());
        let target = app_detector::detect_current_app();
        session_stt_done.private.store(
            preview || history.private_for(&target.app_name),
            Ordering::SeqCst,
        );
        *self
            .preloaded_app_ctx
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(target);
        let dict_words = self
            .app_handle
            .state::<storage::DictionaryStore>()
            .words()
            .await;
        *self
            .preloaded_dictionary
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(dict_words);

        tracing::debug!(
            "Pipeline using config: stt_provider={}, stt_key_len={}, stt_lang={}",
            config_data.stt_provider,
            config_data.stt_api_key.len(),
            config_data.stt_language
        );

        // Resolve STT credentials through ConfigManager so recording, settings
        // tests, and recovery logic all call the same source of truth.
        let stt_api_key = if config_data.stt_provider == "cloud" {
            self.app_handle
                .state::<SessionTokenStore>()
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        } else if matches!(
            config_data.stt_provider.as_str(),
            "local-whisper" | "cloud-opus"
        ) {
            config_data.stt_api_key.clone()
        } else {
            self.app_handle
                .state::<storage::ConfigManager>()
                .resolve_stt_api_key(&config_data.stt_provider, &config_data.stt_api_key)
                .await
                .unwrap_or_else(|| config_data.stt_api_key.clone())
        };

        tracing::debug!(
            "Pipeline resolved STT credentials: provider={}, key_len={}",
            config_data.stt_provider,
            stt_api_key.len()
        );

        // Guard: empty API key — bail before starting audio (skip for cloud/local provider)
        if stt_api_key.trim().is_empty()
            && config_data.stt_provider != "cloud"
            && !matches!(
                config_data.stt_provider.as_str(),
                "local-whisper" | "cloud-opus"
            )
        {
            let _ = self.app_handle.emit(
                "pipeline:error",
                "STT API key is not configured. Please set it in Settings → Speech Recognition.",
            );
            *self
                .preloaded_config
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            *self
                .preloaded_app_ctx
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            *self
                .preloaded_dictionary
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            self.set_state(PipelineState::Idle);
            return Ok(());
        }

        // 先拿到第一段音频，再连接识别服务，连接期间到达的数据留在通道中。
        // Start audio capture on dedicated thread. If the user selected a
        // microphone in settings, use it instead of blindly trusting the
        // Windows default recording device.
        let configured_audio_device = config_data.audio_input_device.trim().to_string();
        let audio_config = AudioConfig {
            input_device_name: if configured_audio_device.is_empty() {
                None
            } else {
                Some(configured_audio_device)
            },
            ..AudioConfig::default()
        };
        let (handle, mut audio_rx, first_chunk) = match open_microphone(audio_config).await {
            Ok(result) => result,
            Err(e) => {
                tracing::error!("未开始录音：{}", e);
                *self
                    .pending_quick_action
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                if self.stt_done.active(&session_stt_done) {
                    let _ = self.app_handle.emit("pipeline:error", e.to_string());
                }
                *self
                    .preloaded_config
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                *self
                    .preloaded_app_ctx
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                *self
                    .preloaded_dictionary
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                self.set_state(PipelineState::Idle);
                return Ok(());
            }
        };

        if !self.stt_done.active(&session_stt_done) {
            return Ok(());
        }

        let stt_config = SttConfig {
            api_key: stt_api_key,
            language: if config_data.stt_language == "multi" {
                None
            } else {
                Some(config_data.stt_language.clone())
            },
            smart_format: true,
            sample_rate: 16000,
        };

        let mut provider =
            stt::create_provider(&config_data.stt_provider, Some(self.shared_client.clone()));
        if let Err(e) = provider.connect(&stt_config).await {
            tracing::error!("STT connect failed: {}", e);
            let _ = self
                .app_handle
                .emit("pipeline:error", format!("STT connection failed: {e}"));
            *self
                .preloaded_config
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            *self
                .preloaded_app_ctx
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            *self
                .preloaded_dictionary
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            self.set_state(PipelineState::Idle);
            return Ok(());
        }

        // Store the audio handle's volume reference.
        // Check abort_flag first — if abort() was called while we were connecting
        // to STT, don't store the handle (it would be orphaned with nobody to stop it).
        if !self.stt_done.active(&session_stt_done) {
            tracing::info!("Pipeline aborted during setup, discarding audio capture");
            // handle drops here, stopping the capture thread
            self.set_state(PipelineState::Idle);
            return Ok(());
        }
        let audio_vol = handle.get_volume();
        *self.audio_volume.lock().unwrap_or_else(|e| e.into_inner()) = audio_vol;
        *self.audio_handle.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);

        *self
            .recording_start
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());

        let _ = self
            .app_handle
            .emit("pipeline:state", PipelineState::Recording);
        // 麦克风就绪后才更新托盘。
        if let Some(tray_handle) = self.app_handle.try_state::<crate::TrayHandle>() {
            if let Ok(t) = tray_handle.tray.lock() {
                let _ = t.set_tooltip(Some("VoiceSlate - Recording..."));
            }
        }
        crate::refresh_tray(&self.app_handle);

        // Volume monitoring task
        let app_handle = self.app_handle.clone();
        let audio_handle_ref = self.audio_handle.clone();
        let volume_session = session_stt_done.clone();
        let volume_sessions = self.stt_done.clone();
        let state_ref = self.state.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(VOLUME_POLL_INTERVAL_MS)).await;
                let current = PipelineState::from_u8(state_ref.load(Ordering::SeqCst));
                if current != PipelineState::Recording || !volume_sessions.active(&volume_session) {
                    break;
                }
                let vol = audio_handle_ref
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .map(|h| h.get_volume())
                    .unwrap_or(0.0);
                let _ = app_handle.emit("audio:volume", vol);
            }
        });

        // Selected text will be captured in stop() after hotkey is released,
        // so Ctrl+C simulation won't conflict with held keys.
        *self
            .preloaded_selected_text
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;

        // STT streaming task — provider is already connected
        let app_handle = self.app_handle.clone();
        let stt_done = session_stt_done.clone();
        let recoverable = cfg!(target_os = "windows")
            && matches!(
                config_data.stt_provider.as_str(),
                "cloud-opus" | "volcengine-standard" | "volcengine-flash"
            );
        let session = self.stt_done.clone();

        tokio::spawn(async move {
            // 把用于确认启动的第一段数据按原顺序交给识别服务，避免丢掉开头。
            let accepting = || session.active(&stt_done) && !stt_done.closed.load(Ordering::SeqCst);
            let mut first = Some(first_chunk);
            loop {
                tokio::select! {
                    chunk = async {
                        match first.take() {
                            Some(data) => Some(data),
                            None => audio_rx.recv().await,
                        }
                    } => {
                        if !accepting() { break; }
                        match chunk {
                            Some(data) => {
                                stt_done.recorded_audio
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .extend_from_slice(&data);
                                let _ = provider.send_audio(&data).await;
                            }
                            None => {
                                // Audio channel closed — disconnect and capture final transcript
                                if !accepting() {
                                    break;
                                }
                                let result = provider.disconnect().await;
                                if !accepting() {
                                    break;
                                }
                                match result {
                                    Ok(Some(text)) => {
                                        tracing::info!(
                                            "STT disconnect returned final transcript: {} chars",
                                            text.trim().len()
                                        );
                                        let mut acc = stt_done.accumulated_text.lock().unwrap_or_else(|e| e.into_inner());
                                        acc.push_str(&text);
                                        let current = acc.clone();
                                        drop(acc);
                                        let _ = app_handle.emit("stt:final", &current);
                                    }
                                    Ok(None) => {
                                        tracing::warn!("STT disconnect completed with empty transcript");
                                    }
                                    Err(e) if recoverable && stt::volcengine::can_retry(&e) => {
                                        tracing::warn!("语音识别请求未完成，保留本次录音等待重试");
                                        *stt_done.retry.lock().unwrap_or_else(|e| e.into_inner()) = Some(provider);
                                    }
                                    Err(e) => {
                                        tracing::error!("STT disconnect error: {}", e);
                                        let _ = app_handle.emit("pipeline:error", format!("STT error: {e}"));
                                    }
                                }
                                break;
                            }
                        }
                    }
                    transcript = provider.recv_transcript() => {
                        if !accepting() { break; }
                        match transcript {
                            Ok(Some(TranscriptEvent::Partial { text })) => {
                                let _ = app_handle.emit("stt:partial", &text);
                            }
                            Ok(Some(TranscriptEvent::Final { text, .. })) => {
                                let mut acc = stt_done.accumulated_text.lock().unwrap_or_else(|e| e.into_inner());
                                acc.push_str(&text);
                                acc.push(' ');
                                let current = acc.clone();
                                drop(acc);
                                let _ = app_handle.emit("stt:final", &current);
                            }
                            Ok(Some(TranscriptEvent::Error { message })) => {
                                tracing::error!("STT error: {}", message);
                                let _ = app_handle.emit("pipeline:error", format!("STT error: {message}"));
                                // Break out of the loop — STT has failed, no point
                                // continuing. Without break, the loop keeps running
                                // and the pipeline stays stuck in Recording forever.
                                break;
                            }
                            Err(e) => {
                                tracing::error!("STT recv error: {}", e);
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }

            // Signal that STT processing is complete
            stt_done.done.notify_one();
        });

        Ok(())
    }

    pub async fn stop(&self) -> Result<()> {
        // Acquire pipeline_lock so we wait for start() to finish its setup
        // (load_config, connect STT, start audio) before reading shared state.
        // Released before the long stt_done wait so start() isn't blocked 120s.
        let guard = self.pipeline_lock.lock().await;

        // Atomic CAS: only one caller can transition Recording → Transcribing
        if self
            .state
            .compare_exchange(
                PipelineState::Recording.as_u8(),
                PipelineState::Transcribing.as_u8(),
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_err()
        {
            return Ok(());
        }
        let _ = self
            .app_handle
            .emit("pipeline:state", PipelineState::Transcribing);
        // Update tray for transcribing state
        if let Some(tray_handle) = self.app_handle.try_state::<crate::TrayHandle>() {
            if let Ok(t) = tray_handle.tray.lock() {
                let _ = t.set_tooltip(Some("VoiceSlate - Transcribing..."));
            }
        }
        crate::refresh_tray(&self.app_handle);

        let stop_start = std::time::Instant::now();

        // Capture selected text now — hotkey is released so Ctrl+C won't conflict.
        // Small delay to ensure hotkey modifiers are fully released (especially in toggle mode).
        let config_data = self
            .preloaded_config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_default();
        let selected_text = if config_data.selected_text_enabled
            && self.stt_done.current().note_key.lock().unwrap().is_none()
        {
            tokio::time::sleep(std::time::Duration::from_millis(
                SELECTED_TEXT_CAPTURE_DELAY_MS,
            ))
            .await;
            tokio::task::block_in_place(|| self.capture_selected_text())
        } else {
            None
        };
        tracing::info!(
            "Selected text result: len={}",
            selected_text.as_deref().map(|s| s.len()).unwrap_or(0)
        );
        *self
            .preloaded_selected_text
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = selected_text;

        // Stop audio capture (this drops the channel, signaling STT task to stop)
        {
            let mut handle = self.audio_handle.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref mut h) = *handle {
                h.stop();
            }
            *handle = None;
        }

        // P2-1: Pre-build LLM resources while waiting for STT
        let preloaded_config = self
            .preloaded_config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let config = match preloaded_config {
            Some(c) => c,
            None => self.load_config().await,
        };
        let app_ctx = self
            .preloaded_app_ctx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_else(app_detector::detect_current_app);
        let dictionary_words = self
            .preloaded_dictionary
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_default();
        let selected_text = self
            .preloaded_selected_text
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let pending_action = self
            .pending_quick_action
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();

        let stt_done = self.stt_done.current();

        // All shared state has been taken — release the lock so a new start()
        // isn't blocked by the long stt_done wait that follows.
        drop(guard);

        // Always use batch output: keyboard mode uses output_text() after full LLM
        // response arrives. Streaming chunk-by-chunk clipboard paste was unreliable
        // on Windows — each Ctrl+V is async and the next set_text() could overwrite
        // the clipboard before the target app processed the previous paste, producing
        // garbled output that differed from what History recorded.

        // Pre-build LLM provider and Enigo while STT is still processing
        let needs_llm = config.polish_enabled
            || config.translate_enabled
            || config.prompt_mode != "direct"
            || config.auto_intent_enabled
            || pending_action
                .as_ref()
                .map(|action| action.kind != QuickActionKind::Dictation)
                .unwrap_or(false);

        let pre_llm =
            if needs_llm && (!config.llm_api_key.is_empty() || config.llm_provider == "cloud") {
                let llm_api_key = if config.llm_provider == "cloud" {
                    self.app_handle
                        .state::<SessionTokenStore>()
                        .0
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone()
                } else {
                    config.llm_api_key.clone()
                };

                let llm_config = LlmConfig {
                    api_key: llm_api_key,
                    model: config.llm_model.clone(),
                    base_url: config.llm_base_url.clone(),
                    max_tokens: 4096,
                    temperature: 0.3,
                };
                let provider =
                    llm::create_provider(&config.llm_provider, Some(self.shared_client.clone()));
                Some((llm_config, provider))
            } else {
                None
            };

        // Wait for STT task to finish (handles both streaming and file-based providers)
        // Timeout after 120s to support long recordings
        let mut stt_timed_out = false;
        tokio::select! {
            _ = stt_done.done.notified() => {
                tracing::debug!("STT task completed");
            }
            _ = tokio::time::sleep(std::time::Duration::from_secs(STT_FINALIZE_TIMEOUT_SECS)) => {
                tracing::warn!("STT task timed out after {}s, using accumulated text so far", STT_FINALIZE_TIMEOUT_SECS);
                stt_timed_out = true;
            }
        }

        // 超时或结束后不再接受该轮迟到的识别结果。
        stt_done.closed.store(true, Ordering::SeqCst);
        let active = || self.stt_done.active(&stt_done);
        if !active() {
            return Ok(());
        }
        let retry = stt_done
            .retry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(mut provider) = retry {
            // 识别服务已清空内部缓存。使用本轮保留的完整音频，不再次打开麦克风。
            let audio = stt_done
                .recorded_audio
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            loop {
                if !active() {
                    return Ok(());
                }
                let confirmed = confirm_recognition_retry().await;
                if !active() {
                    return Ok(());
                }
                if !confirmed {
                    stt_done
                        .recorded_audio
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clear();
                    self.set_state(PipelineState::Idle);
                    return Ok(());
                }
                let attempt = async {
                    provider.send_audio(&audio).await?;
                    provider.disconnect().await
                };
                let result = tokio::select! {
                    _ = stt_done.done.notified() => return Ok(()),
                    result = tokio::time::timeout(
                        std::time::Duration::from_secs(STT_FINALIZE_TIMEOUT_SECS), attempt
                    ) => result,
                };
                if !active() {
                    return Ok(());
                }
                match result {
                    Ok(Ok(Some(text))) if !text.trim().is_empty() => {
                        *stt_done
                            .accumulated_text
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) = text.clone();
                        let _ = self.app_handle.emit("stt:final", &text);
                        break;
                    }
                    Ok(Err(e)) if stt::volcengine::can_retry(&e) => continue,
                    Err(_) => continue,
                    Ok(Err(_)) => {
                        let _ = self.app_handle.emit("pipeline:error", "识别服务拒绝了请求");
                        self.set_state(PipelineState::Idle);
                        return Ok(());
                    }
                    _ => break,
                }
            }
        }

        let stt_elapsed = stop_start.elapsed();
        tracing::info!(
            "[Pipeline Timing] STT finalize: {}ms",
            stt_elapsed.as_millis()
        );

        // Check if pipeline was aborted while waiting for STT
        if !active() {
            tracing::info!("Pipeline aborted after STT wait, skipping LLM and output");
            return Ok(());
        }

        let duration_ms = self
            .recording_start
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .map(|start| start.elapsed().as_millis() as i64);

        let raw_text = stt_done
            .accumulated_text
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .trim()
            .to_string();

        let audio_stats = {
            let recorded_audio = stt_done
                .recorded_audio
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            calculate_pcm16_mono_stats(&recorded_audio, 16_000)
        };
        tracing::info!(
            "Recorded audio stats: samples={}, duration_ms={}, peak={:.5}, rms={:.5}, non_silent_ratio={:.4}, text_chars={}",
            audio_stats.sample_count,
            audio_stats.duration_ms,
            audio_stats.peak,
            audio_stats.rms,
            audio_stats.non_silent_ratio,
            raw_text.chars().count()
        );

        if stt_timed_out && raw_text.is_empty() {
            let _ = self.app_handle.emit(
                "pipeline:error",
                "Speech recognition timed out. The API key is connected, but the STT request did not return in time. Please try again, or switch Speech Recognition to Volcengine Standard.",
            );
            self.set_state(PipelineState::Idle);
            return Ok(());
        }

        let history = self.app_handle.state::<storage::HistoryStore>();
        if history.current_scope() != *stt_done.owner.lock().unwrap() {
            self.set_state(PipelineState::Idle);
            return Ok(());
        }
        let note = stt_done.note_key.lock().unwrap().clone();
        if let Some(key) = note {
            if active() {
                let _ = self.app_handle.emit_to(
                    "main",
                    "growth:preview",
                    serde_json::json!({"key":key,"text":raw_text}),
                );
            }
            self.set_state(PipelineState::Idle);
            return Ok(());
        }
        let private =
            stt_done.private.load(Ordering::SeqCst) || history.private_for(&app_ctx.app_name);
        let Some((effective_raw_text, selected_text, action)) = self.resolve_quick_action(
            apply_stt_corrections(&raw_text, &config),
            selected_text,
            &config,
            pending_action,
            duration_ms,
            Some(audio_stats),
        ) else {
            self.set_state(PipelineState::Idle);
            return Ok(());
        };

        if action.kind == QuickActionKind::Screenshot {
            return self.run_screenshot_action().await;
        }

        let prompt_mode = match action.kind {
            QuickActionKind::Ask => "ask".to_string(),
            QuickActionKind::Prompt => action
                .prompt_mode
                .clone()
                .unwrap_or_else(|| fallback_prompt_mode(&config.prompt_mode)),
            _ => config.prompt_mode.clone(),
        };
        let translate_enabled = matches!(action.kind, QuickActionKind::Translate)
            || (action.kind == QuickActionKind::Dictation && config.translate_enabled);
        let target_lang = action
            .target_lang
            .clone()
            .unwrap_or_else(|| config.target_lang.clone());

        let should_show_answer_popup = action.kind == QuickActionKind::Ask;
        let action_requires_llm = matches!(
            action.kind,
            QuickActionKind::Translate | QuickActionKind::Prompt | QuickActionKind::Ask
        ) || config.polish_enabled
            || config.translate_enabled
            || config.prompt_mode != "direct";

        if action_requires_llm
            && pre_llm.is_none()
            && (action.kind != QuickActionKind::Dictation
                || translate_enabled
                || prompt_mode != "direct")
        {
            let _ = self
                .app_handle
                .emit("pipeline:error", "LLM API key is not configured.");
            self.set_state(PipelineState::Idle);
            return Ok(());
        }

        let final_text;
        let llm_elapsed;
        let mut should_remember_exchange = false;
        let voice_result = self.verify_recorded_voice(&stt_done, &config).await;
        let account_user_id = self
            .app_handle
            .state::<voice_identity::AccountContextStore>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .user_id
            .clone();
        let voice_allows_memory = !matches!(
            voice_result.as_ref().map(|result| result.status.as_str()),
            Some("mismatch")
        );
        let voice_allows_learning = matches!(
            voice_result.as_ref().map(|result| result.status.as_str()),
            None | Some("matched")
                | Some("skipped_no_profile")
                | Some("service_error_fallback_open")
        );

        // Polish with LLM (resources already pre-built)
        // Check abort before entering LLM polish and output
        if !active() {
            tracing::info!("Pipeline aborted before LLM/output");
            return Ok(());
        }

        if let Some((llm_config, provider)) = pre_llm {
            self.set_state(PipelineState::Polishing);
            let llm_start = std::time::Instant::now();

            // on_chunk only drives the UI transcript display; actual output happens
            // in batch after the full response arrives (see output_text below).
            let app_handle = self.app_handle.clone();
            let emit_chunks = !should_show_answer_popup;
            let callback_session = stt_done.clone();
            let sessions = self.stt_done.clone();
            let on_chunk: llm::ChunkCallback = Box::new(move |chunk: &str| {
                if emit_chunks && sessions.active(&callback_session) {
                    let _ = app_handle.emit("llm:chunk", chunk);
                }
            });
            let memory_context = if private {
                None
            } else {
                let remote = memory::fetch_memory_context(
                    &self.shared_client,
                    &effective_raw_text,
                    "opentypeless",
                )
                .await;
                let local = if config.long_term_memory_enabled && voice_allows_memory {
                    self.app_handle
                        .state::<storage::HistoryStore>()
                        .runtime_memory_context(
                            &effective_raw_text,
                            &prompt_mode,
                            config.project_memory_enabled,
                            4,
                            account_user_id.as_deref(),
                        )
                        .await
                        .ok()
                        .filter(|context| !context.snippets.is_empty())
                        .map(|context| context.snippets.join("\n- "))
                        .map(|joined| format!("- {}", joined))
                } else {
                    None
                };
                match (local, remote) {
                    (Some(local), Some(remote)) => Some(format!("{local}\n- {remote}")),
                    (Some(local), None) => Some(local),
                    (None, Some(remote)) => Some(remote),
                    (None, None) => None,
                }
            };

            let req = PolishRequest {
                raw_text: effective_raw_text.clone(),
                app_type: app_ctx.app_type,
                dictionary: dictionary_words,
                prompt_mode: prompt_mode.clone(),
                prompt_role: config.prompt_role.clone(),
                translate_enabled,
                target_lang: target_lang.clone(),
                selected_text: selected_text.clone(),
                memory_context,
            };

            if !active() {
                return Ok(());
            }
            match provider.polish(&llm_config, &req, Some(&on_chunk)).await {
                Ok(response) => {
                    // Check abort after LLM returns — skip output if cancelled during polish
                    if !active() {
                        tracing::info!("Pipeline aborted after LLM polish, skipping output");
                        return Ok(());
                    }
                    final_text = choose_output_text(response.polished_text, &effective_raw_text);
                    llm_elapsed = llm_start.elapsed();
                    should_remember_exchange = voice_allows_learning;

                    if should_show_answer_popup {
                        let _ = self.emit_quick_answer(&effective_raw_text, &final_text);
                    } else if let Err(e) = self
                        .output_text(&final_text, &app_ctx, &config, &stt_done)
                        .await
                    {
                        tracing::error!("Output failed: {}", e);
                        let _ = self
                            .app_handle
                            .emit("pipeline:error", format!("Output failed: {e}"));
                    }
                }
                Err(e) => {
                    // Check abort after LLM error — skip fallback output if cancelled
                    if !active() {
                        tracing::info!("Pipeline aborted after LLM error, skipping output");
                        return Ok(());
                    }
                    tracing::error!("LLM polish failed: {}, outputting raw text", e);
                    final_text = effective_raw_text.clone();
                    llm_elapsed = llm_start.elapsed();

                    let _ = self
                        .app_handle
                        .emit("pipeline:error", format!("LLM polishing failed: {e}"));
                    if should_show_answer_popup {
                        let _ = self.emit_quick_answer(&effective_raw_text, &final_text);
                    } else if let Err(e) = self
                        .output_text(&final_text, &app_ctx, &config, &stt_done)
                        .await
                    {
                        tracing::error!("Output failed: {}", e);
                        let _ = self
                            .app_handle
                            .emit("pipeline:error", format!("Output failed: {e}"));
                    }
                }
            }

            tracing::info!(
                "[Pipeline Timing] LLM polish: {}ms",
                llm_elapsed.as_millis()
            );
        } else {
            llm_elapsed = std::time::Duration::ZERO;
            final_text = effective_raw_text.clone();
            if should_show_answer_popup {
                let _ = self.emit_quick_answer(&effective_raw_text, &final_text);
            } else if let Err(e) = self
                .output_text(&final_text, &app_ctx, &config, &stt_done)
                .await
            {
                tracing::error!("Output failed: {}", e);
                let _ = self
                    .app_handle
                    .emit("pipeline:error", format!("Output failed: {e}"));
            }
        }

        if !active() {
            return Ok(());
        }
        let total_elapsed = stop_start.elapsed();

        tracing::info!(
            "[Pipeline Timing] Total stop(): {}ms (STT: {}ms, LLM: {}ms, Output+Save: {}ms)",
            total_elapsed.as_millis(),
            stt_elapsed.as_millis(),
            llm_elapsed.as_millis(),
            total_elapsed.as_millis() - stt_elapsed.as_millis() - llm_elapsed.as_millis(),
        );

        // Emit timing to frontend
        let _ = self.app_handle.emit(
            "pipeline:timing",
            serde_json::json!({
                "stt_ms": stt_elapsed.as_millis() as u64,
                "llm_ms": llm_elapsed.as_millis() as u64,
                "total_ms": total_elapsed.as_millis() as u64,
                "recording_ms": duration_ms,
            }),
        );

        // 仅输入模式不写历史，也不进入本地和远程记忆。
        if private || history.private_for(&app_ctx.app_name) {
            if active() {
                self.set_state(PipelineState::Idle);
            }
            return Ok(());
        }
        // 只有主动开启的普通听写才投递样本。私密输入和进展预览已提前返回。
        if config.voice_profile_enabled
            && active()
            && history.current_scope() == *stt_done.owner.lock().unwrap()
        {
            let pcm = std::mem::take(
                &mut *stt_done
                    .recorded_audio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()),
            );
            let candidate = crate::voice_profile::VoiceProfileCandidate {
                pcm,
                raw_text: raw_text.clone(),
                final_text: final_text.clone(),
                duration_ms: Some(audio_stats.duration_ms),
                stt_provider: config.stt_provider.clone(),
                llm_provider: config.llm_provider.clone(),
                app_name: app_ctx.app_name.clone(),
                app_type: format!("{:?}", app_ctx.app_type),
            };
            let voice_config = config.clone();
            tokio::task::spawn_blocking(move || {
                if let Err(error) =
                    crate::voice_profile::enqueue_candidate(&voice_config, candidate)
                {
                    tracing::warn!("未能保存可选声纹样本：{}", error);
                }
            });
        }
        // Save to history
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        let entry = storage::HistoryEntry {
            id: 0, // 自动编号
            created_at: now,
            app_name: app_ctx.app_name,
            app_type: format!("{:?}", app_ctx.app_type),
            raw_text: raw_text.clone(),
            polished_text: final_text.clone(),
            corrected_text: None,
            corrected_at: None,
            language: None,
            duration_ms,
            stt_provider: Some(config.stt_provider.clone()),
            llm_provider: Some(config.llm_provider.clone()),
            prompt_mode: Some(prompt_mode.clone()),
        };
        if let Err(e) = self
            .app_handle
            .state::<storage::HistoryStore>()
            .add_with_learning_metadata(
                entry,
                account_user_id.as_deref(),
                voice_allows_learning,
                voice_result.as_ref().map(|result| result.status.as_str()),
            )
            .await
        {
            tracing::error!("历史记录写入失败: {}", e);
            let _ = self
                .app_handle
                .emit("pipeline:error", "文字已输出，历史保存失败，请检查磁盘空间");
        } else if config.long_term_memory_enabled && voice_allows_learning {
            let dictionary = self
                .app_handle
                .state::<storage::DictionaryStore>()
                .words()
                .await;
            let _ = self
                .app_handle
                .state::<storage::HistoryStore>()
                .rebuild_memories(
                    &dictionary,
                    config.project_memory_enabled,
                    account_user_id.as_deref(),
                )
                .await;
        }

        if should_remember_exchange && !private && config.long_term_memory_enabled {
            memory::remember_exchange(
                &self.shared_client,
                "opentypeless",
                &effective_raw_text,
                &final_text,
            )
            .await;
        }

        if active() {
            self.set_state(PipelineState::Idle);
        }
        Ok(())
    }

    async fn process_transcription(
        &self,
        raw_text: String,
        duration_ms: Option<i64>,
        config: storage::AppConfig,
        app_ctx: app_detector::AppContext,
        dictionary_words: Vec<String>,
        selected_text: Option<String>,
    ) -> Result<()> {
        let auto_intent_needs_llm =
            config.auto_intent_enabled && parse_text_command(&raw_text).is_some();
        let needs_llm = config.polish_enabled
            || config.translate_enabled
            || config.prompt_mode != "direct"
            || auto_intent_needs_llm;
        let pre_llm =
            if needs_llm && (!config.llm_api_key.is_empty() || config.llm_provider == "cloud") {
                let llm_api_key = if config.llm_provider == "cloud" {
                    self.app_handle
                        .state::<SessionTokenStore>()
                        .0
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone()
                } else {
                    config.llm_api_key.clone()
                };
                Some((
                    LlmConfig {
                        api_key: llm_api_key,
                        model: config.llm_model.clone(),
                        base_url: config.llm_base_url.clone(),
                        max_tokens: 4096,
                        temperature: 0.3,
                    },
                    llm::create_provider(&config.llm_provider, Some(self.shared_client.clone())),
                ))
            } else {
                None
            };

        let result = self
            .process_transcription_with_prebuilt(
                raw_text,
                duration_ms,
                config,
                app_ctx,
                dictionary_words,
                selected_text,
                None,
                pre_llm,
                std::time::Instant::now(),
                std::time::Duration::ZERO,
            )
            .await;
        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn process_transcription_with_prebuilt(
        &self,
        raw_text: String,
        duration_ms: Option<i64>,
        config: storage::AppConfig,
        app_ctx: app_detector::AppContext,
        dictionary_words: Vec<String>,
        selected_text: Option<String>,
        action_override: Option<QuickActionSpec>,
        pre_llm: Option<(LlmConfig, Box<dyn llm::LlmProvider>)>,
        stop_start: std::time::Instant,
        stt_elapsed: std::time::Duration,
    ) -> Result<()> {
        let session = self.stt_done.current();
        let Some((effective_raw_text, selected_text, action)) = self.resolve_quick_action(
            raw_text,
            selected_text,
            &config,
            action_override,
            duration_ms,
            None,
        ) else {
            return Ok(());
        };

        if action.kind == QuickActionKind::Screenshot {
            return self.run_screenshot_action().await;
        }

        let prompt_mode = match action.kind {
            QuickActionKind::Ask => "ask".to_string(),
            QuickActionKind::Prompt => action
                .prompt_mode
                .clone()
                .unwrap_or_else(|| fallback_prompt_mode(&config.prompt_mode)),
            _ => config.prompt_mode.clone(),
        };
        let translate_enabled = matches!(action.kind, QuickActionKind::Translate)
            || (action.kind == QuickActionKind::Dictation && config.translate_enabled);
        let target_lang = action
            .target_lang
            .clone()
            .unwrap_or_else(|| config.target_lang.clone());
        let should_show_answer_popup = action.kind == QuickActionKind::Ask;
        let action_requires_llm = matches!(
            action.kind,
            QuickActionKind::Translate | QuickActionKind::Prompt | QuickActionKind::Ask
        ) || config.polish_enabled
            || config.translate_enabled
            || config.prompt_mode != "direct";

        if action_requires_llm
            && pre_llm.is_none()
            && (action.kind != QuickActionKind::Dictation
                || translate_enabled
                || prompt_mode != "direct")
        {
            let _ = self
                .app_handle
                .emit("pipeline:error", "LLM API key is not configured.");
            return Ok(());
        }

        let final_text;
        let llm_elapsed;
        let private = self
            .app_handle
            .state::<storage::HistoryStore>()
            .private_for(&app_ctx.app_name);
        let mut should_remember_exchange = false;
        let account_user_id = self
            .app_handle
            .state::<voice_identity::AccountContextStore>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .user_id
            .clone();

        if !self.stt_done.active(&session) {
            tracing::info!("Pipeline aborted before LLM/output");
            return Ok(());
        }

        if let Some((llm_config, provider)) = pre_llm {
            self.set_state(PipelineState::Polishing);
            let llm_start = std::time::Instant::now();
            let app_handle = self.app_handle.clone();
            let emit_chunks = !should_show_answer_popup;
            let callback_session = session.clone();
            let sessions = self.stt_done.clone();
            let on_chunk: llm::ChunkCallback = Box::new(move |chunk: &str| {
                if emit_chunks && sessions.active(&callback_session) {
                    let _ = app_handle.emit("llm:chunk", chunk);
                }
            });
            let memory_context = if private {
                None
            } else {
                let remote = memory::fetch_memory_context(
                    &self.shared_client,
                    &effective_raw_text,
                    "opentypeless",
                )
                .await;
                let local = if config.long_term_memory_enabled {
                    self.app_handle
                        .state::<storage::HistoryStore>()
                        .runtime_memory_context(
                            &effective_raw_text,
                            &prompt_mode,
                            config.project_memory_enabled,
                            4,
                            account_user_id.as_deref(),
                        )
                        .await
                        .ok()
                        .filter(|context| !context.snippets.is_empty())
                        .map(|context| context.snippets.join("\n- "))
                        .map(|joined| format!("- {}", joined))
                } else {
                    None
                };
                match (local, remote) {
                    (Some(local), Some(remote)) => Some(format!("{local}\n- {remote}")),
                    (Some(local), None) => Some(local),
                    (None, Some(remote)) => Some(remote),
                    (None, None) => None,
                }
            };

            let req = PolishRequest {
                raw_text: effective_raw_text.clone(),
                app_type: app_ctx.app_type,
                dictionary: dictionary_words,
                prompt_mode: prompt_mode.clone(),
                prompt_role: config.prompt_role.clone(),
                translate_enabled,
                target_lang: target_lang.clone(),
                selected_text: selected_text.clone(),
                memory_context,
            };

            match provider.polish(&llm_config, &req, Some(&on_chunk)).await {
                Ok(response) => {
                    if !self.stt_done.active(&session) {
                        tracing::info!("Pipeline aborted after LLM polish, skipping output");
                        return Ok(());
                    }
                    final_text = choose_output_text(response.polished_text, &effective_raw_text);
                    llm_elapsed = llm_start.elapsed();
                    should_remember_exchange = true;
                }
                Err(error) => {
                    if !self.stt_done.active(&session) {
                        tracing::info!("Pipeline aborted after LLM error, skipping output");
                        return Ok(());
                    }
                    tracing::error!("LLM polish failed: {}, outputting raw text", error);
                    let _ = self
                        .app_handle
                        .emit("pipeline:error", format!("LLM polishing failed: {error}"));
                    final_text = effective_raw_text.clone();
                    llm_elapsed = llm_start.elapsed();
                }
            }
        } else {
            llm_elapsed = std::time::Duration::ZERO;
            final_text = effective_raw_text.clone();
        }

        if should_show_answer_popup {
            let _ = self.emit_quick_answer(&effective_raw_text, &final_text);
        } else if let Err(error) = self
            .output_text(&final_text, &app_ctx, &config, &session)
            .await
        {
            tracing::error!("Output failed: {}", error);
            let _ = self
                .app_handle
                .emit("pipeline:error", format!("Output failed: {error}"));
        }

        if !self.stt_done.active(&session) {
            return Ok(());
        }
        let total_elapsed = stop_start.elapsed();
        tracing::info!(
            "[Pipeline Timing] Total stop(): {}ms (STT: {}ms, LLM: {}ms, Output+Save: {}ms)",
            total_elapsed.as_millis(),
            stt_elapsed.as_millis(),
            llm_elapsed.as_millis(),
            total_elapsed
                .as_millis()
                .saturating_sub(stt_elapsed.as_millis() + llm_elapsed.as_millis()),
        );

        let _ = self.app_handle.emit(
            "pipeline:timing",
            serde_json::json!({
                "stt_ms": stt_elapsed.as_millis() as u64,
                "llm_ms": llm_elapsed.as_millis() as u64,
                "total_ms": total_elapsed.as_millis() as u64,
                "recording_ms": duration_ms,
            }),
        );

        if private
            || self
                .app_handle
                .state::<storage::HistoryStore>()
                .private_for(&app_ctx.app_name)
        {
            if self.stt_done.active(&session) {
                self.set_state(PipelineState::Idle);
            }
            return Ok(());
        }
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        let entry = storage::HistoryEntry {
            id: 0,
            created_at: now,
            app_name: app_ctx.app_name,
            app_type: format!("{:?}", app_ctx.app_type),
            raw_text: effective_raw_text.clone(),
            polished_text: final_text.clone(),
            corrected_text: None,
            corrected_at: None,
            language: None,
            duration_ms,
            stt_provider: Some(config.stt_provider.clone()),
            llm_provider: Some(config.llm_provider.clone()),
            prompt_mode: Some(prompt_mode),
        };
        if let Err(error) = self
            .app_handle
            .state::<storage::HistoryStore>()
            .add_with_learning_metadata(
                entry,
                account_user_id.as_deref(),
                true,
                Some("not_applicable"),
            )
            .await
        {
            tracing::error!("历史写入失败: {}", error);
            let _ = self
                .app_handle
                .emit("pipeline:error", "历史保存失败，请检查磁盘空间");
        } else if config.long_term_memory_enabled {
            let dictionary = self
                .app_handle
                .state::<storage::DictionaryStore>()
                .words()
                .await;
            let _ = self
                .app_handle
                .state::<storage::HistoryStore>()
                .rebuild_memories(
                    &dictionary,
                    config.project_memory_enabled,
                    account_user_id.as_deref(),
                )
                .await;
        }

        if should_remember_exchange && !private && config.long_term_memory_enabled {
            memory::remember_exchange(
                &self.shared_client,
                "opentypeless",
                &effective_raw_text,
                &final_text,
            )
            .await;
        }

        Ok(())
    }

    fn resolve_quick_action(
        &self,
        raw_text: String,
        selected_text: Option<String>,
        config: &storage::AppConfig,
        action_override: Option<QuickActionSpec>,
        duration_ms: Option<i64>,
        audio_stats: Option<AudioStats>,
    ) -> Option<(String, Option<String>, QuickActionSpec)> {
        let trimmed = raw_text.trim().to_string();
        tracing::info!(
            "Resolving quick action: raw_chars={}, selected_chars={}, duration_ms={:?}, provider={}, auto_intent={}, override={:?}, audio_stats={:?}",
            trimmed.len(),
            selected_text.as_ref().map(|text| text.trim().len()).unwrap_or(0),
            duration_ms,
            config.stt_provider,
            config.auto_intent_enabled,
            action_override.as_ref().map(|action| action.kind),
            audio_stats,
        );
        let fallback_message = empty_transcript_message(config, duration_ms, audio_stats);

        let selected_text = selected_text
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty());

        if let Some(spec) = action_override {
            let effective_text = if trimmed.is_empty() {
                selected_text.clone().unwrap_or_default()
            } else {
                trimmed
            };
            if effective_text.is_empty() && spec.kind != QuickActionKind::Screenshot {
                tracing::warn!(
                    "Quick action override had no text; emitting fallback. duration_ms={:?}, provider={}",
                    duration_ms,
                    config.stt_provider
                );
                let _ = self.app_handle.emit("pipeline:error", fallback_message);
                return None;
            }
            return Some((effective_text, selected_text, spec));
        }

        if let Some(parsed) = parse_text_command(&trimmed)
            .filter(|parsed| parsed.spec.kind == QuickActionKind::Screenshot)
        {
            return Some((String::new(), selected_text, parsed.spec));
        }

        if config.auto_intent_enabled {
            if let Some(parsed) = parse_text_command(&trimmed) {
                let effective_text = if parsed.text.trim().is_empty() {
                    selected_text.clone().unwrap_or_default()
                } else {
                    parsed.text.trim().to_string()
                };
                if effective_text.is_empty() && parsed.spec.kind != QuickActionKind::Screenshot {
                    let _ = self.app_handle.emit(
                        "pipeline:error",
                        "Command detected, but no content was provided.",
                    );
                    return None;
                }
                return Some((effective_text, selected_text, parsed.spec));
            }
        }

        if trimmed.is_empty() {
            if let Some(text) = selected_text.clone() {
                if config.selected_text_enabled {
                    return Some((text, selected_text, QuickActionSpec::dictation()));
                }
            }
            tracing::warn!(
                "Empty transcript after STT. duration_ms={:?}, provider={}, selected_text_enabled={}, audio_stats={:?}",
                duration_ms,
                config.stt_provider,
                config.selected_text_enabled,
                audio_stats
            );
            let _ = self.app_handle.emit("pipeline:error", fallback_message);
            return None;
        }

        Some((trimmed, selected_text, QuickActionSpec::dictation()))
    }

    async fn run_screenshot_action(&self) -> Result<()> {
        self.set_state(PipelineState::Outputting);
        match crate::screenshot::begin_capture_session(self.app_handle.clone()).await {
            Ok(_) => {
                tracing::info!("Screenshot selection armed successfully");
                let _ = self
                    .app_handle
                    .state::<storage::HistoryStore>()
                    .record_screenshot_diagnostic("armed", Some("selection_started"))
                    .await;
            }
            Err(error) => {
                tracing::error!("Screenshot capture failed: {}", error);
                let _ = self
                    .app_handle
                    .emit("pipeline:error", format!("Screenshot failed: {error}"));
                let _ = self
                    .app_handle
                    .state::<storage::HistoryStore>()
                    .record_screenshot_diagnostic("error", Some(&error.to_string()))
                    .await;
            }
        }
        self.set_state(PipelineState::Idle);
        Ok(())
    }

    fn emit_quick_answer(&self, question: &str, answer: &str) -> Result<()> {
        if let Some(window) = self.app_handle.get_webview_window("main") {
            let payload = QuickAnswerPayload {
                question: question.to_string(),
                answer: answer.to_string(),
            };
            let _ = window.show();
            let _ = window.set_focus();
            let _ = window.emit("quick_action:answer", payload);
            crate::refresh_tray(&self.app_handle);
        }
        Ok(())
    }

    async fn output_text(
        &self,
        text: &str,
        app_ctx: &app_detector::AppContext,
        config: &storage::AppConfig,
        session: &Arc<SessionEnd>,
    ) -> Result<()> {
        if !self.stt_done.active(session) {
            return Ok(());
        }
        if app_detector::is_self_context(app_ctx) {
            anyhow::bail!("请先把光标放到需要输入的窗口，文字已保留在本次结果中");
        }
        self.set_state(PipelineState::Outputting);

        let mode = if config.output_mode == "keyboard" {
            OutputMode::Keyboard
        } else {
            OutputMode::Clipboard
        };

        // On macOS, keyboard output uses CGEventPost via enigo which requires
        // Accessibility permission. Clipboard mode uses osascript which does not.
        if mode == OutputMode::Keyboard && !is_accessibility_trusted() {
            anyhow::bail!("ACCESSIBILITY_REQUIRED");
        }

        #[cfg(target_os = "windows")]
        if app_ctx.window_handle != 0 || app_ctx.process_id != 0 || !app_ctx.app_name.is_empty() {
            // 同一窗口已在前台且快捷键已经松开时，无需重新切换窗口。
            let ready = mode == OutputMode::Keyboard
                && app_ctx.window_handle != 0
                && unsafe {
                    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
                    };
                    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
                    GetForegroundWindow() as isize == app_ctx.window_handle
                        && [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
                            .iter()
                            .all(|&key| GetAsyncKeyState(key as i32) >= 0)
                };
            if !ready {
                let focused = app_detector::focus_app_window(app_ctx);
                tracing::info!(
                    "Restoring target window before output: app='{}', hwnd={}, focused={}",
                    app_ctx.app_name,
                    app_ctx.window_handle,
                    focused
                );
                tokio::time::sleep(std::time::Duration::from_millis(220)).await;
            }
        }

        if !self.stt_done.active(session) {
            return Ok(());
        }
        let output = output::create_output(mode);
        output.type_text(text).await?;

        let _ = self
            .app_handle
            .emit("pipeline:target_app", app_ctx.app_name.clone());

        Ok(())
    }

    /// P1-2: Pre-warm HTTP connection pool by issuing a HEAD request to the STT endpoint.
    /// Call once after app startup to avoid cold-start TLS handshake on first recording.
    pub async fn pre_warm(&self) {
        let config = self.load_config().await;

        // Pre-warm STT endpoint
        let stt_endpoint = match config.stt_provider.as_str() {
            "cloud" => {
                let base = crate::api_base_url();
                format!("{}/api/proxy/stt", base)
            }
            "cloud-opus"
            | "local-whisper"
            | "volcengine-flash"
            | "volcengine-standard"
            | "glm-asr"
            | "openai-whisper"
            | "groq-whisper"
            | "siliconflow" => "http://127.0.0.1:8788/health".to_string(),
            "deepgram" => "https://api.deepgram.com/v1/listen".to_string(),
            "assemblyai" => "https://api.assemblyai.com/v2/transcript".to_string(),
            _ => {
                tracing::debug!(
                    "Unknown STT provider '{}', skipping pre-warm",
                    config.stt_provider
                );
                return;
            }
        };
        tracing::debug!("Pre-warming HTTP connection to {}", stt_endpoint);
        let _ = self
            .shared_client
            .head(&stt_endpoint)
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await;
        tracing::debug!("STT connection pre-warm complete");

        // Pre-warm LLM endpoint if polish is enabled
        if config.polish_enabled {
            let llm_url = if config.llm_provider == "cloud" {
                let base = crate::api_base_url();
                format!("{}/api/proxy/llm", base)
            } else {
                config.llm_base_url.clone()
            };
            tracing::debug!("Pre-warming LLM connection to {}", llm_url);
            let _ = self
                .shared_client
                .head(&llm_url)
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await;
            tracing::debug!("LLM connection pre-warm complete");
        }
    }
}

fn fallback_prompt_mode(current: &str) -> String {
    match current.trim().to_ascii_lowercase().as_str() {
        "codex" | "claude" | "structured" => current.to_string(),
        _ => "codex".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{AppConfig, SttCorrection};

    #[test]
    fn stt_corrections_are_explicit_and_ordered() {
        let config = AppConfig {
            stt_correction_enabled: true,
            stt_corrections: vec![SttCorrection {
                from: "字幕 by 索兰娅".to_string(),
                to: "非常多错误".to_string(),
                enabled: true,
            }],
            ..AppConfig::default()
        };

        assert_eq!(
            apply_stt_corrections("这里有字幕 by 索兰娅", &config),
            "这里有非常多错误"
        );
    }

    #[test]
    fn stt_corrections_do_not_run_when_disabled() {
        let config = AppConfig {
            stt_correction_enabled: false,
            stt_corrections: vec![SttCorrection {
                from: "错词".to_string(),
                to: "正词".to_string(),
                enabled: true,
            }],
            ..AppConfig::default()
        };

        assert_eq!(apply_stt_corrections("错词", &config), "错词");
    }

    #[test]
    fn output_text_falls_back_when_llm_returns_empty() {
        assert_eq!(
            choose_output_text(String::new(), "corrected stt"),
            "corrected stt"
        );
        assert_eq!(
            choose_output_text("   \n\t".to_string(), "corrected stt"),
            "corrected stt"
        );
    }

    #[test]
    fn output_text_keeps_non_empty_llm_result() {
        assert_eq!(
            choose_output_text("polished text".to_string(), "corrected stt"),
            "polished text"
        );
    }

    #[test]
    fn fallback_prompt_mode_defaults_to_codex_for_unknown_modes() {
        assert_eq!(fallback_prompt_mode("direct"), "codex");
        assert_eq!(fallback_prompt_mode(""), "codex");
    }

    #[test]
    fn fallback_prompt_mode_keeps_known_modes() {
        assert_eq!(fallback_prompt_mode("codex"), "codex");
        assert_eq!(fallback_prompt_mode("claude"), "claude");
        assert_eq!(fallback_prompt_mode("structured"), "structured");
    }

    #[test]
    fn session_signal_replaces_previous_recording_session() {
        let signal = SessionSignal::new();
        let first = signal.current();
        let second = signal.begin_new_session();
        assert!(!Arc::ptr_eq(&first, &second));
        assert!(Arc::ptr_eq(&signal.current(), &second));
    }

    #[test]
    fn notifying_current_session_does_not_wake_previous_session() {
        let signal = SessionSignal::new();
        let previous = signal.current();
        let current = signal.begin_new_session();
        signal.notify_current();

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("tokio runtime");

        runtime.block_on(async move {
            tokio::time::timeout(
                std::time::Duration::from_millis(20),
                current.done.notified(),
            )
            .await
            .expect("current session should be notified");
            assert!(
                tokio::time::timeout(
                    std::time::Duration::from_millis(20),
                    previous.done.notified()
                )
                .await
                .is_err(),
                "previous session should stay pending"
            );
        });
    }

    #[test]
    fn audio_stats_detect_silent_pcm() {
        let audio = vec![0u8; 16_000 * 2];
        let stats = calculate_pcm16_mono_stats(&audio, 16_000);

        assert_eq!(stats.sample_count, 16_000);
        assert_eq!(stats.duration_ms, 1000);
        assert!(stats.likely_silent());
    }

    #[test]
    fn audio_stats_detect_non_silent_pcm() {
        let mut audio = Vec::with_capacity(16_000 * 2);
        for index in 0..16_000 {
            let sample: i16 = if index % 2 == 0 { 6_000 } else { -6_000 };
            audio.extend_from_slice(&sample.to_le_bytes());
        }

        let stats = calculate_pcm16_mono_stats(&audio, 16_000);

        assert_eq!(stats.sample_count, 16_000);
        assert_eq!(stats.duration_ms, 1000);
        assert!(stats.peak > 0.15);
        assert!(!stats.likely_silent());
    }

    #[test]
    fn empty_transcript_message_calls_out_silent_microphone() {
        let mut config = storage::AppConfig::default();
        config.audio_input_device = "WO Mic Device".to_string();
        let stats = AudioStats {
            sample_count: 16_000,
            duration_ms: 1_000,
            peak: 0.0,
            rms: 0.0,
            non_silent_ratio: 0.0,
        };

        let message = empty_transcript_message(&config, Some(1_000), Some(stats));

        assert!(message.contains("WO Mic Device"));
        assert!(message.contains("microphone input issue"));
        assert!(message.contains("not a VoiceSlate backend port issue"));
    }
}
