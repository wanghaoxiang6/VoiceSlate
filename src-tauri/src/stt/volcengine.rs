use anyhow::{anyhow, Result};
use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use super::{whisper_compat::WhisperCompatProvider, SttConfig, SttProvider, TranscriptEvent};

const VOLCENGINE_FLASH_ENDPOINT: &str =
    "https://openspeech.bytedance.com/api/v3/auc/bigmodel/recognize/flash";
const VOLCENGINE_RESOURCE_ID: &str = "volc.bigasr.auc_turbo";
const VOLCENGINE_STANDARD_SUBMIT_ENDPOINT: &str =
    "https://openspeech.bytedance.com/api/v3/auc/bigmodel/submit";
const VOLCENGINE_STANDARD_QUERY_ENDPOINT: &str =
    "https://openspeech.bytedance.com/api/v3/auc/bigmodel/query";
pub const VOLCENGINE_STANDARD_RESOURCE_IDS: [&str; 2] = ["volc.seedasr.auc", "volc.bigasr.auc"];
const MAX_AUDIO_BYTES: usize = 24 * 1024 * 1024;
const MIN_DURATION_FOR_STANDARD_FALLBACK_SECS: f64 = 0.25;
const FLASH_RECOGNIZE_TIMEOUT_SECS: u64 = 25;
const STANDARD_SUBMIT_TIMEOUT_SECS: u64 = 20;
const STANDARD_QUERY_TIMEOUT_SECS: u64 = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolcengineCredentials {
    raw_api_key: Option<String>,
    app_key: Option<String>,
    access_key: Option<String>,
}

impl VolcengineCredentials {
    pub fn parse(value: &str) -> Result<Self> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            anyhow::bail!("Volcengine ASR key is empty");
        }

        let split = trimmed.split_once(':').or_else(|| trimmed.split_once('|'));

        if let Some((app_key, access_key)) = split {
            let app_key = app_key.trim();
            let access_key = access_key.trim();
            if app_key.is_empty() || access_key.is_empty() {
                anyhow::bail!("Volcengine ASR old-console credentials must be app_key:access_key");
            }
            return Ok(Self {
                raw_api_key: None,
                app_key: Some(app_key.to_string()),
                access_key: Some(access_key.to_string()),
            });
        }

        Ok(Self {
            raw_api_key: Some(trimmed.to_string()),
            app_key: None,
            access_key: None,
        })
    }

    pub fn apply_headers(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match (&self.app_key, &self.access_key, &self.raw_api_key) {
            (Some(app_key), Some(access_key), _) => request
                .header("X-Api-App-Key", app_key)
                .header("X-Api-Access-Key", access_key),
            (_, _, Some(api_key)) => request.header("X-Api-Key", api_key),
            _ => request,
        }
    }
}

fn extract_text_from_utterances(value: &serde_json::Value) -> Option<String> {
    let utterances = value["result"]["utterances"].as_array()?;
    let joined = utterances
        .iter()
        .filter_map(|utterance| utterance["text"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    let normalized = joined.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.trim().is_empty() {
        None
    } else {
        Some(normalized)
    }
}

pub struct VolcengineFlashProvider {
    stt_config: Option<SttConfig>,
    audio_buffer: Vec<u8>,
    client: reqwest::Client,
}

impl VolcengineFlashProvider {
    // 只复用网络连接，每次录音仍有独立的音频和设置。
    pub fn with_client(client: reqwest::Client) -> Self {
        Self {
            stt_config: None,
            audio_buffer: Vec::new(),
            client,
        }
    }
}

pub struct VolcengineStandardProvider {
    stt_config: Option<SttConfig>,
    audio_buffer: Vec<u8>,
    client: reqwest::Client,
}

impl Default for VolcengineStandardProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl VolcengineStandardProvider {
    pub fn new() -> Self {
        Self {
            stt_config: None,
            audio_buffer: Vec::new(),
            client: reqwest::Client::new(),
        }
    }
}

// 没连上服务时重连一次。查询只读取现有任务，可以使用同一编号再查一次。
async fn send_recognition_request(
    request: reqwest::RequestBuilder,
    query: bool,
) -> Result<reqwest::Response> {
    let retry = request.try_clone();
    let response = match request.send().await {
        Err(error) if error.is_connect() || (query && !error.is_builder()) => {
            let Some(retry) = retry else {
                return Err(error.into());
            };
            tracing::warn!("识别连接中断，稍后重试一次");
            tokio::time::sleep(std::time::Duration::from_millis(900)).await;
            retry.send().await?
        }
        other => other?,
    };
    let status = response.status();
    if status.is_server_error() || matches!(status.as_u16(), 408 | 429) {
        response.error_for_status_ref()?;
    }
    Ok(response)
}

pub(crate) fn can_retry(error: &anyhow::Error) -> bool {
    error.downcast_ref::<reqwest::Error>().is_some_and(|e| {
        e.status().map_or_else(
            || !e.is_builder() && !e.is_redirect(),
            |s| s.is_server_error() || matches!(s.as_u16(), 408 | 429),
        )
    })
}

async fn submit_standard_task(
    client: &reqwest::Client,
    config: &SttConfig,
    wav_data: &[u8],
) -> Result<(&'static str, String, String, usize, f64)> {
    let credentials = VolcengineCredentials::parse(&config.api_key)?;
    let audio_len_secs =
        wav_data.len().saturating_sub(44) as f64 / (config.sample_rate as f64 * 2.0);
    let max_query_polls = ((audio_len_secs.ceil() as usize) * 3).clamp(20, 90);

    let submit_body = serde_json::json!({
        "user": { "uid": "voiceslate-local" },
        "audio": {
            "data": STANDARD.encode(wav_data),
            "format": "wav"
        },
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

    let mut last_submit_error: Option<anyhow::Error> = None;
    for resource_id in VOLCENGINE_STANDARD_RESOURCE_IDS {
        let request_id = uuid::Uuid::new_v4().to_string();
        let submit_request = client
            .post(VOLCENGINE_STANDARD_SUBMIT_ENDPOINT)
            .header("Content-Type", "application/json");
        let submit_builder = credentials
            .apply_headers(submit_request)
            .header("X-Api-Resource-Id", resource_id)
            .header("X-Api-Request-Id", &request_id)
            .header("X-Api-Sequence", "-1")
            .json(&submit_body)
            .timeout(std::time::Duration::from_secs(STANDARD_SUBMIT_TIMEOUT_SECS));
        let submit_resp = send_recognition_request(submit_builder, false).await?;

        let submit_status = submit_resp.status();
        let submit_api_status = submit_resp
            .headers()
            .get("X-Api-Status-Code")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let submit_api_message = submit_resp
            .headers()
            .get("X-Api-Message")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let submit_text = submit_resp.text().await?;
        tracing::info!(
            "Volcengine Standard ASR submitted: resource={}, audio={:.1}s, polls={}, submit_status={}, api_status={}, api_message={}",
            resource_id,
            audio_len_secs,
            max_query_polls,
            submit_status,
            submit_api_status,
            submit_api_message
        );
        if !submit_status.is_success() {
            let err = anyhow!(
                "Volcengine Standard ASR submit error [{}] ({} / {}): {}",
                resource_id,
                submit_status,
                submit_api_status,
                submit_api_message
            );
            tracing::warn!("{}", err);
            last_submit_error = Some(err);
            continue;
        }

        let submit_value: serde_json::Value = serde_json::from_str(&submit_text)?;
        let task_id = submit_value["id"]
            .as_str()
            .or_else(|| submit_value["task_id"].as_str())
            .unwrap_or(&request_id)
            .to_string();

        return Ok((
            resource_id,
            request_id,
            task_id,
            max_query_polls,
            audio_len_secs,
        ));
    }

    Err(last_submit_error
        .unwrap_or_else(|| anyhow!("Volcengine Standard ASR submit failed for all resource ids")))
}

async fn query_standard_task(
    client: &reqwest::Client,
    config: &SttConfig,
    resource_id: &str,
    request_id: &str,
    task_id: &str,
    max_query_polls: usize,
    audio_len_secs: f64,
) -> Result<Option<String>> {
    let credentials = VolcengineCredentials::parse(&config.api_key)?;
    let mut last_query_status = String::new();
    let mut last_query_message = String::new();
    for poll_index in 0..max_query_polls {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;

        let query_body = serde_json::json!({ "id": task_id });
        let query_request = client
            .post(VOLCENGINE_STANDARD_QUERY_ENDPOINT)
            .header("Content-Type", "application/json");
        let query_builder = credentials
            .apply_headers(query_request)
            .header("X-Api-Resource-Id", resource_id)
            // Volcengine Standard identifies the async task by the submit request id.
            // Using a fresh id here intermittently returns "cannot find task".
            .header("X-Api-Request-Id", request_id)
            .header("X-Api-Sequence", "-1")
            .json(&query_body)
            .timeout(std::time::Duration::from_secs(STANDARD_QUERY_TIMEOUT_SECS));
        let query_resp = send_recognition_request(query_builder, true).await?;

        let query_status = query_resp.status();
        let query_api_status = query_resp
            .headers()
            .get("X-Api-Status-Code")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let query_api_message = query_resp
            .headers()
            .get("X-Api-Message")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        if !query_status.is_success() {
            last_query_status = query_status.to_string();
            last_query_message = query_api_message;
            tracing::debug!(
                "Volcengine Standard ASR query HTTP not ready: resource={}, poll={}, status={}, api_status={}",
                resource_id,
                poll_index + 1,
                last_query_status,
                query_api_status
            );
            continue;
        }
        if !query_api_status.is_empty() && query_api_status != "20000000" {
            last_query_status = query_api_status.clone();
            last_query_message = query_api_message.clone();
            tracing::debug!(
                "Volcengine Standard ASR query pending/failed: resource={}, poll={} ({}) {}",
                resource_id,
                poll_index + 1,
                query_api_status,
                query_api_message
            );
            continue;
        }

        let query_text = query_resp.text().await?;
        let query_value: serde_json::Value = match serde_json::from_str(&query_text) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let mut text = query_value["result"]["text"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();

        if text.is_empty() {
            text = extract_text_from_utterances(&query_value).unwrap_or_default();
        }

        if !text.trim().is_empty() {
            tracing::info!(
                "Volcengine Standard ASR transcription: resource={}, {} chars after {} polls",
                resource_id,
                text.len(),
                poll_index + 1
            );
            return Ok(Some(text));
        }

        last_query_status = "20000000-empty".to_string();
        last_query_message = "success status but empty result text".to_string();
    }

    tracing::warn!(
        "Volcengine Standard ASR returned empty: resource={}, polls={}, audio={:.1}s, last_status={}, last_message={}",
        resource_id,
        max_query_polls,
        audio_len_secs,
        last_query_status,
        last_query_message
    );
    Ok(None)
}

async fn transcribe_with_standard_api(
    client: &reqwest::Client,
    config: &SttConfig,
    wav_data: &[u8],
) -> Result<Option<String>> {
    let (resource_id, request_id, task_id, max_query_polls, audio_len_secs) =
        submit_standard_task(client, config, wav_data).await?;
    query_standard_task(
        client,
        config,
        resource_id,
        &request_id,
        &task_id,
        max_query_polls,
        audio_len_secs,
    )
    .await
}

async fn try_standard_fallback(
    client: &reqwest::Client,
    config: &SttConfig,
    wav_data: &[u8],
    reason: &str,
) -> Result<Option<String>> {
    tracing::warn!("Volcengine Flash ASR fallback to Standard: {}", reason);
    match transcribe_with_standard_api(client, config, wav_data).await {
        Ok(Some(fallback_text)) if !fallback_text.trim().is_empty() => {
            tracing::info!(
                "Volcengine Standard fallback recovered {} chars",
                fallback_text.len()
            );
            Ok(Some(fallback_text))
        }
        Ok(_) => {
            tracing::warn!("Volcengine Standard fallback also returned empty text");
            Ok(None)
        }
        Err(err) => {
            tracing::warn!("Volcengine Standard fallback failed: {}", err);
            Err(err)
        }
    }
}

#[async_trait]
impl SttProvider for VolcengineFlashProvider {
    async fn connect(&mut self, config: &SttConfig) -> Result<()> {
        VolcengineCredentials::parse(&config.api_key)?;
        self.stt_config = Some(config.clone());
        self.audio_buffer.clear();
        tracing::info!("Volcengine Flash ASR provider ready (buffering mode)");
        Ok(())
    }

    async fn send_audio(&mut self, chunk: &[u8]) -> Result<()> {
        if self.audio_buffer.len() + chunk.len() > MAX_AUDIO_BYTES {
            anyhow::bail!("Volcengine Flash ASR: audio exceeds maximum length");
        }
        self.audio_buffer.extend_from_slice(chunk);
        Ok(())
    }

    async fn recv_transcript(&mut self) -> Result<Option<TranscriptEvent>> {
        std::future::pending::<()>().await;
        Ok(None)
    }

    async fn disconnect(&mut self) -> Result<Option<String>> {
        let config = match &self.stt_config {
            Some(c) => c.clone(),
            None => return Ok(None),
        };

        if self.audio_buffer.is_empty() {
            tracing::info!("Volcengine Flash ASR: no audio buffered, skipping");
            return Ok(None);
        }

        let audio_len_secs = self.audio_buffer.len() as f64 / (config.sample_rate as f64 * 2.0);
        let wav_data = WhisperCompatProvider::build_wav(&self.audio_buffer, config.sample_rate);
        self.audio_buffer.clear();

        let body = serde_json::json!({
            "user": { "uid": "voiceslate-local" },
            "audio": {
                "data": STANDARD.encode(&wav_data),
                "format": "wav"
            },
            "request": {
                "model_name": "bigmodel",
                "enable_itn": true,
                "enable_punc": true,
                "enable_ddc": true
            }
        });

        tracing::info!(
            "Volcengine Flash ASR: sending {:.1}s of audio for transcription",
            audio_len_secs
        );

        let credentials = VolcengineCredentials::parse(&config.api_key)?;
        let request = self
            .client
            .post(VOLCENGINE_FLASH_ENDPOINT)
            .header("Content-Type", "application/json");
        let flash_request = credentials
            .apply_headers(request)
            .header("X-Api-Resource-Id", VOLCENGINE_RESOURCE_ID)
            .header("X-Api-Request-Id", uuid::Uuid::new_v4().to_string())
            .header("X-Api-Sequence", "-1")
            .json(&body)
            .timeout(std::time::Duration::from_secs(FLASH_RECOGNIZE_TIMEOUT_SECS));
        // 请求已发出但未收到答复时，先征求确认，避免自动重复提交整段录音。
        let resp = send_recognition_request(flash_request, false).await?;

        let status = resp.status();
        let api_status = resp
            .headers()
            .get("X-Api-Status-Code")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let api_message = resp
            .headers()
            .get("X-Api-Message")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body_text = resp.text().await?;

        if !status.is_success() {
            if audio_len_secs >= MIN_DURATION_FOR_STANDARD_FALLBACK_SECS {
                if let Ok(Some(text)) = try_standard_fallback(
                    &self.client,
                    &config,
                    &wav_data,
                    &format!("Flash HTTP error ({status} / {api_status}): {api_message}"),
                )
                .await
                {
                    return Ok(Some(text));
                }
            }
            anyhow::bail!(
                "Volcengine Flash ASR error ({} / {}): {}",
                status,
                api_status,
                api_message
            );
        }

        if !api_status.is_empty() && api_status != "20000000" {
            if api_status == "20000003" || api_status == "45000002" {
                tracing::warn!(
                    "Volcengine Flash ASR returned silence/empty audio (status={}, message={})",
                    api_status,
                    api_message
                );
                if audio_len_secs < MIN_DURATION_FOR_STANDARD_FALLBACK_SECS {
                    return Ok(None);
                }
            } else {
                anyhow::bail!(
                    "Volcengine Flash ASR returned non-success status ({}): {}",
                    api_status,
                    api_message
                );
            }
        }

        let value: serde_json::Value = serde_json::from_str(&body_text)?;
        let mut text = value["result"]["text"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();

        if text.is_empty() {
            if let Some(recovered) = extract_text_from_utterances(&value) {
                tracing::info!(
                    "Volcengine Flash ASR recovered {} chars from utterances",
                    recovered.len()
                );
                text = recovered;
            }
        }

        tracing::info!(
            "Volcengine Flash ASR transcription: {} chars, api_status={}, message={}",
            text.len(),
            api_status,
            api_message
        );

        if !text.is_empty() {
            return Ok(Some(text));
        }

        if audio_len_secs >= MIN_DURATION_FOR_STANDARD_FALLBACK_SECS {
            tracing::warn!(
                "Volcengine Flash ASR returned empty text for {:.1}s audio, retrying with standard mode",
                audio_len_secs
            );
            if let Ok(Some(fallback_text)) = try_standard_fallback(
                &self.client,
                &config,
                &wav_data,
                "Flash returned empty text",
            )
            .await
            {
                return Ok(Some(fallback_text));
            }
        }

        Ok(None)
    }

    fn name(&self) -> &str {
        "Volcengine Flash ASR"
    }
}

#[async_trait]
impl SttProvider for VolcengineStandardProvider {
    async fn connect(&mut self, config: &SttConfig) -> Result<()> {
        VolcengineCredentials::parse(&config.api_key)?;
        self.stt_config = Some(config.clone());
        self.audio_buffer.clear();
        tracing::info!("Volcengine Standard ASR provider ready (buffering mode)");
        Ok(())
    }

    async fn send_audio(&mut self, chunk: &[u8]) -> Result<()> {
        if self.audio_buffer.len() + chunk.len() > MAX_AUDIO_BYTES {
            anyhow::bail!("Volcengine Standard ASR: audio exceeds maximum length");
        }
        self.audio_buffer.extend_from_slice(chunk);
        Ok(())
    }

    async fn recv_transcript(&mut self) -> Result<Option<TranscriptEvent>> {
        std::future::pending::<()>().await;
        Ok(None)
    }

    async fn disconnect(&mut self) -> Result<Option<String>> {
        let config = match &self.stt_config {
            Some(c) => c.clone(),
            None => return Ok(None),
        };

        if self.audio_buffer.is_empty() {
            tracing::info!("Volcengine Standard ASR: no audio buffered, skipping");
            return Ok(None);
        }

        let audio_len_secs = self.audio_buffer.len() as f64 / (config.sample_rate as f64 * 2.0);
        tracing::info!(
            "Volcengine Standard ASR: sending {:.1}s of audio for transcription",
            audio_len_secs
        );
        let wav_data = WhisperCompatProvider::build_wav(&self.audio_buffer, config.sample_rate);
        self.audio_buffer.clear();
        transcribe_with_standard_api(&self.client, &config, &wav_data).await
    }

    fn name(&self) -> &str {
        "Volcengine Standard ASR"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_text_from_standard_utterances_when_result_text_is_empty() {
        let value = serde_json::json!({
            "result": {
                "text": "",
                "utterances": [
                    { "text": "第一句。" },
                    { "text": " 第二句。 " },
                    { "text": "" }
                ]
            }
        });

        assert_eq!(
            extract_text_from_utterances(&value).as_deref(),
            Some("第一句。 第二句。")
        );
    }

    #[test]
    fn ignores_empty_utterances() {
        let value = serde_json::json!({
            "result": {
                "utterances": [
                    { "text": " " },
                    { "text": "" }
                ]
            }
        });

        assert!(extract_text_from_utterances(&value).is_none());
    }

    #[test]
    fn standard_resource_ids_keep_v2_then_v1_fallback_order() {
        assert_eq!(
            VOLCENGINE_STANDARD_RESOURCE_IDS,
            ["volc.seedasr.auc", "volc.bigasr.auc"]
        );
    }

    #[test]
    fn parses_old_console_app_key_and_access_key_pair() {
        let credentials = VolcengineCredentials::parse(" app-123 : access-456 ").unwrap();

        assert_eq!(
            credentials,
            VolcengineCredentials {
                raw_api_key: None,
                app_key: Some("app-123".to_string()),
                access_key: Some("access-456".to_string()),
            }
        );
    }

    #[test]
    fn applies_old_console_auth_headers_when_pair_is_supplied() {
        let credentials = VolcengineCredentials::parse("app-123:access-456").unwrap();
        let request = credentials
            .apply_headers(reqwest::Client::new().post("https://example.test"))
            .build()
            .unwrap();

        assert_eq!(request.headers().get("X-Api-App-Key").unwrap(), "app-123");
        assert_eq!(
            request.headers().get("X-Api-Access-Key").unwrap(),
            "access-456"
        );
        assert!(request.headers().get("X-Api-Key").is_none());
    }

    #[test]
    fn applies_new_console_single_api_key_header() {
        let credentials = VolcengineCredentials::parse("api-key-123").unwrap();
        let request = credentials
            .apply_headers(reqwest::Client::new().post("https://example.test"))
            .build()
            .unwrap();

        assert_eq!(request.headers().get("X-Api-Key").unwrap(), "api-key-123");
        assert!(request.headers().get("X-Api-App-Key").is_none());
        assert!(request.headers().get("X-Api-Access-Key").is_none());
    }

    #[test]
    fn rejects_incomplete_old_console_pair() {
        assert!(VolcengineCredentials::parse("app-key: ").is_err());
        assert!(VolcengineCredentials::parse(" :access-key").is_err());
    }
}
