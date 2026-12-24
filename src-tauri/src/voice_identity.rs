use crate::audio::{AudioCaptureHandle, AudioConfig};
use crate::stt::whisper_compat::WhisperCompatProvider;
use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const VOICEPRINT_SAMPLE_RATE: u32 = 16_000;
const VOICEPRINT_CHANNELS: u16 = 1;
const DEFAULT_SAMPLE_DURATION_MS: u32 = 4500;
const DEFAULT_MATCH_THRESHOLD: f64 = 0.72;
const SERVICE_BOOT_TIMEOUT_MS: u64 = 6_000;
const SERVICE_REQUEST_TIMEOUT_MS: u64 = 3_000;
const SERVICE_PORT: u16 = 8798;
const EMBEDDED_SERVICE_SCRIPT: &str = include_str!("../../scripts/voiceprint_service.py");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSyncMode {
    LocalOnly,
    CloudBackup,
}

impl Default for VoiceSyncMode {
    fn default() -> Self {
        Self::LocalOnly
    }
}

impl VoiceSyncMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LocalOnly => "local_only",
            Self::CloudBackup => "cloud_backup",
        }
    }

    pub fn from_config(value: &str) -> Self {
        match value.trim() {
            "cloud_backup" => Self::CloudBackup,
            _ => Self::LocalOnly,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VoiceEnrollmentStatus {
    Draft,
    Ready,
    Error,
}

impl Default for VoiceEnrollmentStatus {
    fn default() -> Self {
        Self::Draft
    }
}

impl VoiceEnrollmentStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Ready => "ready",
            Self::Error => "error",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value.trim() {
            "ready" => Self::Ready,
            "error" => Self::Error,
            _ => Self::Draft,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VoiceSampleCard {
    pub id: i64,
    pub sample_index: i64,
    pub duration_ms: i64,
    pub quality_score: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VoiceProfileCard {
    pub profile_id: String,
    pub account_user_id: Option<String>,
    pub display_name: String,
    pub is_primary: bool,
    pub enabled: bool,
    pub sync_mode: String,
    pub sample_count: usize,
    pub enrollment_status: String,
    pub threshold: f64,
    pub created_at: String,
    pub updated_at: String,
    pub last_verified_at: Option<String>,
    pub last_verification_score: Option<f64>,
    pub samples: Vec<VoiceSampleCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VoiceIdentityDiagnostics {
    pub engine: String,
    pub service_status: String,
    pub service_message: Option<String>,
    pub last_verification_status: String,
    pub last_verification_score: Option<f64>,
    pub last_verification_at: Option<String>,
    pub active_profile_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VoiceIdentityCenter {
    pub enabled: bool,
    pub sync_mode: String,
    pub free_profile_limit: usize,
    pub can_use_cloud_sync: bool,
    pub profiles: Vec<VoiceProfileCard>,
    pub diagnostics: VoiceIdentityDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VoiceSampleCapture {
    pub sample_index: u8,
    pub duration_ms: u32,
    pub quality_score: f64,
    pub file_path: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VoiceVerificationResult {
    pub status: String,
    pub score: Option<f64>,
    pub matched: bool,
    pub message: Option<String>,
    pub profile_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AccountContext {
    pub user_id: Option<String>,
    pub plan: String,
}

pub struct AccountContextStore(pub Arc<Mutex<AccountContext>>);

#[derive(Debug, Serialize)]
struct ServiceEnrollRequest<'a> {
    profile_id: &'a str,
    sample_paths: Vec<&'a str>,
    embedding_path: &'a str,
}

#[derive(Debug, Serialize)]
struct ServiceVerifyRequest<'a> {
    profile_id: &'a str,
    embedding_path: &'a str,
    audio_path: &'a str,
    threshold: f64,
}

#[derive(Debug, Deserialize)]
struct ServiceVerifyResponse {
    score: Option<f64>,
    matched: bool,
    message: Option<String>,
}

pub fn normalize_sync_mode(value: &str) -> String {
    VoiceSyncMode::from_config(value).as_str().to_string()
}

pub fn default_sample_duration_ms() -> u32 {
    DEFAULT_SAMPLE_DURATION_MS
}

pub fn default_match_threshold() -> f64 {
    DEFAULT_MATCH_THRESHOLD
}

pub fn profile_root(data_dir: &Path) -> PathBuf {
    data_dir.join("voice_profiles")
}

pub fn profile_dir(data_dir: &Path, profile_id: &str) -> PathBuf {
    profile_root(data_dir).join(profile_id)
}

pub fn sample_path(data_dir: &Path, profile_id: &str, sample_index: u8) -> PathBuf {
    profile_dir(data_dir, profile_id).join(format!("sample-{}.wav", sample_index))
}

pub fn embedding_path(data_dir: &Path, profile_id: &str) -> PathBuf {
    profile_dir(data_dir, profile_id).join("embedding.json")
}

pub fn verification_clip_path(data_dir: &Path) -> PathBuf {
    data_dir
        .join("voice_profiles")
        .join("runtime")
        .join(format!("verify-{}.wav", uuid::Uuid::new_v4()))
}

pub fn materialize_service_script(data_dir: &Path) -> Result<PathBuf> {
    let path = data_dir
        .join("voice_profiles")
        .join("voiceprint_service.py");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if !path.exists() {
        std::fs::write(&path, EMBEDDED_SERVICE_SCRIPT)?;
    }
    Ok(path)
}

pub fn new_profile_id() -> String {
    format!("voice-{}", uuid::Uuid::new_v4())
}

pub fn sanitize_display_name(name: &str, fallback: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

pub fn sample_quality_score_from_pcm(pcm_bytes: &[u8]) -> f64 {
    if pcm_bytes.len() < 4 {
        return 0.0;
    }
    let mut sum_sq = 0.0f64;
    let mut peak = 0.0f64;
    let mut samples = 0usize;
    for chunk in pcm_bytes.chunks_exact(2) {
        let value = i16::from_le_bytes([chunk[0], chunk[1]]) as f64 / 32768.0;
        sum_sq += value * value;
        peak = peak.max(value.abs());
        samples += 1;
    }
    if samples == 0 {
        return 0.0;
    }
    let rms = (sum_sq / samples as f64).sqrt();
    (rms * 0.7 + peak * 0.3).clamp(0.0, 1.0)
}

pub async fn record_fixed_voice_sample(
    output_path: &Path,
    duration_ms: u32,
) -> Result<VoiceSampleCapture> {
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let (mut handle, mut audio_rx) = AudioCaptureHandle::start(AudioConfig {
        sample_rate: VOICEPRINT_SAMPLE_RATE,
        channels: VOICEPRINT_CHANNELS,
        chunk_duration_ms: 20,
        input_device_name: None,
    })?;

    let started_at = std::time::Instant::now();
    let deadline = started_at + Duration::from_millis(duration_ms as u64);
    let mut pcm_bytes = Vec::new();

    while std::time::Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        match tokio::time::timeout(remaining.min(Duration::from_millis(120)), audio_rx.recv()).await
        {
            Ok(Some(chunk)) => pcm_bytes.extend_from_slice(&chunk),
            Ok(None) => break,
            Err(_) => {}
        }
    }

    handle.stop();
    drop(audio_rx);

    let wav = WhisperCompatProvider::build_wav(&pcm_bytes, VOICEPRINT_SAMPLE_RATE);
    std::fs::write(output_path, wav)?;

    let sample_index = output_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|name| name.rsplit('-').next())
        .and_then(|value| value.parse::<u8>().ok())
        .unwrap_or(0);

    Ok(VoiceSampleCapture {
        sample_index,
        duration_ms: started_at.elapsed().as_millis() as u32,
        quality_score: sample_quality_score_from_pcm(&pcm_bytes),
        file_path: output_path.to_string_lossy().to_string(),
        created_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
    })
}

pub async fn write_runtime_verification_clip(data_dir: &Path, pcm_bytes: &[u8]) -> Result<PathBuf> {
    let path = verification_clip_path(data_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let wav = WhisperCompatProvider::build_wav(pcm_bytes, VOICEPRINT_SAMPLE_RATE);
    tokio::fs::write(&path, wav).await?;
    Ok(path)
}

pub async fn enroll_profile(
    client: &Client,
    script_path: &Path,
    profile_id: &str,
    sample_paths: &[PathBuf],
    output_embedding_path: &Path,
) -> Result<()> {
    ensure_service_ready(client, script_path).await?;
    let sample_strings = sample_paths
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect::<Vec<_>>();
    let embedding_path_string = output_embedding_path.to_string_lossy().to_string();
    let body = ServiceEnrollRequest {
        profile_id,
        sample_paths: sample_strings.iter().map(|value| value.as_str()).collect(),
        embedding_path: &embedding_path_string,
    };
    let response = client
        .post(service_url("/v1/enroll"))
        .json(&body)
        .timeout(Duration::from_millis(SERVICE_REQUEST_TIMEOUT_MS))
        .send()
        .await
        .context("voiceprint enroll request failed")?;
    if !response.status().is_success() {
        anyhow::bail!("voiceprint enroll failed with {}", response.status());
    }
    Ok(())
}

pub async fn verify_profile_audio(
    client: &Client,
    script_path: &Path,
    profile_id: &str,
    embedding_path: &Path,
    audio_path: &Path,
    threshold: f64,
) -> Result<VoiceVerificationResult> {
    ensure_service_ready(client, script_path).await?;
    let embedding_path_string = embedding_path.to_string_lossy().to_string();
    let audio_path_string = audio_path.to_string_lossy().to_string();
    let body = ServiceVerifyRequest {
        profile_id,
        embedding_path: &embedding_path_string,
        audio_path: &audio_path_string,
        threshold,
    };
    let response = client
        .post(service_url("/v1/verify"))
        .json(&body)
        .timeout(Duration::from_millis(SERVICE_REQUEST_TIMEOUT_MS))
        .send()
        .await
        .context("voiceprint verify request failed")?;
    if !response.status().is_success() {
        anyhow::bail!("voiceprint verify failed with {}", response.status());
    }
    let payload: ServiceVerifyResponse = response.json().await?;
    Ok(VoiceVerificationResult {
        status: if payload.matched {
            "matched".to_string()
        } else {
            "mismatch".to_string()
        },
        score: payload.score,
        matched: payload.matched,
        message: payload.message,
        profile_id: Some(profile_id.to_string()),
    })
}

pub async fn check_service_health(client: &Client) -> Result<()> {
    let response = client
        .get(service_url("/health"))
        .timeout(Duration::from_millis(900))
        .send()
        .await
        .context("voiceprint health request failed")?;
    if response.status().is_success() {
        Ok(())
    } else {
        anyhow::bail!("voiceprint service returned {}", response.status())
    }
}

async fn ensure_service_ready(client: &Client, script_path: &Path) -> Result<()> {
    if check_service_health(client).await.is_ok() {
        return Ok(());
    }

    spawn_service_process(script_path)?;
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(SERVICE_BOOT_TIMEOUT_MS) {
        if check_service_health(client).await.is_ok() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(240)).await;
    }
    anyhow::bail!("voiceprint service did not become ready in time")
}

fn spawn_service_process(script_path: &Path) -> Result<()> {
    let python = std::env::var("VOICEPRINT_PYTHON").unwrap_or_else(|_| "python".to_string());
    let mut command = Command::new(python);
    command
        .arg(script_path)
        .arg("--serve")
        .arg("--port")
        .arg(SERVICE_PORT.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    command
        .spawn()
        .context("failed to spawn voiceprint service")?;
    Ok(())
}

fn service_url(path: &str) -> String {
    format!("http://127.0.0.1:{}{}", SERVICE_PORT, path)
}
