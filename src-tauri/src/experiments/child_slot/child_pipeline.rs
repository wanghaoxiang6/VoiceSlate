use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use uuid::Uuid;

use super::skill_registry::{get_skill, skill_id_for_route};
use crate::stt::{self, SttConfig};

const MAX_FOLLOW_UP_TURNS: u32 = 2;
const MIN_AUDIO_DURATION_MS: u32 = 450;
const VOLCENGINE_TTS_SSE_ENDPOINT: &str =
    "https://openspeech.bytedance.com/api/v3/tts/unidirectional/sse";
const VOLCENGINE_TTS_RESOURCE_1: &str = "seed-tts-1.0";
const VOLCENGINE_TTS_RESOURCE_2: &str = "seed-tts-2.0";
const DEFAULT_CHILD_TTS_VOICE: &str = "zh_female_vv_uranus_bigtts";

static CHILD_SLOT_SESSIONS: LazyLock<Mutex<HashMap<String, ChildSlotSession>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Deserialize)]
pub struct ChildSlotInput {
    pub session_id: String,
    pub input_type: String,
    pub raw_text: String,
    pub audio_ref: Option<String>,
    pub locale: String,
    pub child_age_range: Option<String>,
    pub project_context: Option<String>,
    pub prompt_language: Option<String>,
    pub experiment_flags: HashMap<String, bool>,
    pub continue_session: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChildSlotAudioInput {
    pub session_id: String,
    pub audio_pcm_base64: String,
    pub locale: String,
    pub child_age_range: Option<String>,
    pub project_context: Option<String>,
    pub prompt_language: Option<String>,
    pub experiment_flags: HashMap<String, bool>,
    pub continue_session: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChildTtsInput {
    pub text: String,
    pub voice_type: Option<String>,
    pub auto_play: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChildTtsOutput {
    pub provider: String,
    pub voice_type: String,
    pub mime_type: String,
    pub audio_base64: String,
}

#[derive(Debug, Clone)]
struct ChildSlotRequest {
    session_id: String,
    input_type: String,
    raw_text: String,
    transcribed_text: Option<String>,
    locale: String,
    child_age_range: Option<String>,
    project_context: Option<String>,
    prompt_language: Option<String>,
    experiment_flags: HashMap<String, bool>,
    continue_session: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ChildSlotSession {
    aggregated_text: String,
    turn_index: u32,
    route_kind: String,
    selected_skill: String,
    goal_summary: String,
    confirmed_slots: HashMap<String, String>,
    missing_slots: Vec<String>,
    last_question: Option<String>,
    latest_child_utterance: String,
    generated_prompt: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChildRouteKind {
    GameIdea,
    GameRule,
    CodeExplain,
    WebUi,
    AiFeature,
    Generic,
}

impl Default for ChildRouteKind {
    fn default() -> Self {
        Self::Generic
    }
}

impl ChildRouteKind {
    fn as_str(&self) -> &'static str {
        match self {
            Self::GameIdea => "game_idea",
            Self::GameRule => "game_rule",
            Self::CodeExplain => "code_explain",
            Self::WebUi => "web_ui",
            Self::AiFeature => "ai_feature",
            Self::Generic => "generic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TechHintCategory {
    Animation3d,
    ColorChange,
    ButtonInteraction,
    BackendData,
    AiMiniFeature,
    CodeExplain,
    GameDesign,
    Generic,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct ExplicitFromChild {
    pub main_subject: String,
    pub actions: Vec<String>,
    pub action_sequence: Option<String>,
    pub repetitions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct InferredFromContext {
    pub action_sequence: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct UncertainOrMissing {
    pub missing_information: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Understanding {
    pub explicit_from_child: ExplicitFromChild,
    pub inferred_from_context: InferredFromContext,
    pub uncertain_or_missing: UncertainOrMissing,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct Uncertainty {
    pub confidence_score: f64,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct LlmExtraction {
    pub route_kind: ChildRouteKind,
    pub goal_summary: String,
    pub confirmed_slots: HashMap<String, String>,
    pub missing_slots: Vec<String>,
    pub cleaned_fragments: Vec<String>,
    pub understanding: Understanding,
    pub structured_prompt: String,
    pub child_voice_version: String,
    pub uncertainty: Uncertainty,
    pub follow_up_questions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ModelTrace {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChildSlotSessionState {
    pub session_id: String,
    pub turn_index: u32,
    pub max_follow_up_turns: u32,
    pub should_continue: bool,
    pub next_action: String,
    pub route_kind: String,
    pub prompt_ready: bool,
    pub completion_score: f64,
    pub selected_skill: String,
    pub generated_prompt: Option<String>,
    pub goal_summary: String,
    pub confirmed_slots: HashMap<String, String>,
    pub missing_slots: Vec<String>,
    pub last_question: Option<String>,
    pub latest_child_utterance: Option<String>,
    pub latest_follow_up_question: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChildProductLayer {
    pub route_kind: String,
    pub short_reply: String,
    pub next_step: String,
    pub gentle_tech_hint: Option<String>,
    pub spoken_reply: String,
    pub final_reply: Option<String>,
    pub prompt_title: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ChildSlotOutput {
    pub input_type: String,
    pub original_text: String,
    pub transcribed_text: Option<String>,
    #[serde(flatten)]
    pub extraction: Option<LlmExtraction>,
    pub session: Option<ChildSlotSessionState>,
    pub child_response: Option<ChildProductLayer>,
    pub model_trace: Option<ModelTrace>,
    pub error_code: Option<String>,
}

const RUNTIME_PROMPT_V2: &str = r#"
你是“儿童语音编程助手”的结构化整理模块。
任务：
1. 只根据“孩子刚刚说的话”和“已有会话状态”更新理解。
2. 输出适合儿童编程需求澄清的结构化状态，不要长篇解释。
3. follow_up_questions 只保留 0 到 1 个问题；如果信息足够，就返回空数组。

严格规则：
1. 不要凭空补剧情，不要把孩子没说过的核心玩法写进去。
2. goal_summary 用一句短中文总结当前要做的东西。
3. route_kind 只能是：game_idea、game_rule、code_explain、web_ui、ai_feature、generic。
4. confirmed_slots 使用简短 key，例如：main_character、game_goal、control_method、win_condition、core_gameplay、weapon、enemy、scene、level_goal、feedback、difficulty、trigger、target、visual_change、code_goal、important_part、input_type、output_type、child_audience。
5. missing_slots 只写还缺什么，不要写解释句。
6. follow_up_questions 必须自然、简短、只问一个缺口。
7. 如果这是第 2 轮追问，尽量不要重复上一轮的大意。
8. 尽量挖掘孩子表达里的深层需求：目标、角色、操作、规则、反馈、难度、孩子看到的文案和最终成品形态。
9. structured_prompt 只保留当前已经明确的信息，最终可执行 prompt 会由产品层生成。
10. 永远输出合法 JSON，不要输出 markdown。

输出必须严格遵守下面的 JSON Schema：
{schema}
"#;

#[tauri::command]
pub async fn process_child_voice_text(
    input: ChildSlotInput,
    config_state: tauri::State<'_, crate::storage::ConfigManager>,
    token_store: tauri::State<'_, crate::SessionTokenStore>,
) -> Result<ChildSlotOutput, String> {
    let request = ChildSlotRequest {
        session_id: input.session_id,
        input_type: input.input_type,
        raw_text: input.raw_text,
        transcribed_text: None,
        locale: input.locale,
        child_age_range: input.child_age_range,
        project_context: input.project_context,
        prompt_language: input.prompt_language,
        experiment_flags: input.experiment_flags,
        continue_session: input.continue_session.unwrap_or(false),
    };

    process_child_slot_request(request, config_state, token_store).await
}

#[tauri::command]
pub async fn process_child_voice_audio(
    input: ChildSlotAudioInput,
    config_state: tauri::State<'_, crate::storage::ConfigManager>,
    token_store: tauri::State<'_, crate::SessionTokenStore>,
) -> Result<ChildSlotOutput, String> {
    let pcm_bytes = match STANDARD.decode(input.audio_pcm_base64.as_bytes()) {
        Ok(bytes) => bytes,
        Err(_) => {
            return Ok(build_error_output(
                "audio",
                String::new(),
                None,
                input.session_id,
                "ASR_FAILED",
            ))
        }
    };

    let duration_ms = pcm_duration_ms(&pcm_bytes, 16_000);
    if duration_ms < MIN_AUDIO_DURATION_MS {
        return Ok(build_error_output(
            "audio",
            String::new(),
            None,
            input.session_id,
            "INPUT_TOO_SHORT",
        ));
    }

    if pcm_signal_too_low(&pcm_bytes) {
        return Ok(build_error_output(
            "audio",
            String::new(),
            None,
            input.session_id,
            "INPUT_TOO_NOISY",
        ));
    }

    let transcript =
        match transcribe_child_audio(&pcm_bytes, &input, &config_state, &token_store).await {
            Ok(text) if !text.trim().is_empty() => text,
            Ok(_) => {
                return Ok(build_error_output(
                    "audio",
                    String::new(),
                    None,
                    input.session_id,
                    "INPUT_TOO_NOISY",
                ))
            }
            Err(code) => {
                return Ok(build_error_output(
                    "audio",
                    String::new(),
                    None,
                    input.session_id,
                    &code,
                ))
            }
        };

    let request = ChildSlotRequest {
        session_id: input.session_id,
        input_type: "audio".to_string(),
        raw_text: transcript.clone(),
        transcribed_text: Some(transcript),
        locale: input.locale,
        child_age_range: input.child_age_range,
        project_context: input.project_context,
        prompt_language: input.prompt_language,
        experiment_flags: input.experiment_flags,
        continue_session: input.continue_session.unwrap_or(false),
    };

    process_child_slot_request(request, config_state, token_store).await
}

#[tauri::command]
pub async fn synthesize_child_tts(
    input: ChildTtsInput,
    config_state: tauri::State<'_, crate::storage::ConfigManager>,
) -> Result<ChildTtsOutput, String> {
    let text = input.text.trim();
    if text.is_empty() {
        return Err("TTS_EMPTY".to_string());
    }

    let config = config_state.load().await.map_err(|e| e.to_string())?;
    if !config.tts_enabled {
        return Err("TTS_DISABLED".to_string());
    }

    let api_key = resolve_tts_api_key(&config);
    if api_key.is_empty() {
        return Err("TTS_NOT_CONFIGURED".to_string());
    }

    let requested_voice = input
        .voice_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(config.tts_voice_type.trim());
    let voice_type = normalize_child_tts_voice(requested_voice);
    let resource_id = select_child_tts_resource_id(&voice_type);
    let request_id = Uuid::new_v4().to_string();
    let request_body = serde_json::json!({
        "user": {
            "uid": format!("child-lab-{}", Uuid::new_v4()),
        },
        "req_params": {
            "text": text,
            "speaker": voice_type,
            "audio_params": {
                "format": "mp3",
                "sample_rate": 24000,
                "speech_rate": 0,
                "loudness_rate": 0,
            }
        }
    });

    let response = reqwest::Client::new()
        .post(VOLCENGINE_TTS_SSE_ENDPOINT)
        .header("Content-Type", "application/json")
        .header("X-Api-Key", api_key)
        .header("X-Api-Resource-Id", resource_id)
        .header("X-Api-Request-Id", request_id)
        .json(&request_body)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "TTS_REQUEST_FAILED".to_string())?;

    if !response.status().is_success() {
        return Err("TTS_REQUEST_FAILED".to_string());
    }

    let sse_text = response
        .text()
        .await
        .map_err(|_| "TTS_REQUEST_FAILED".to_string())?;
    let audio_base64 = parse_volcengine_sse_audio(&sse_text)?;

    Ok(ChildTtsOutput {
        provider: "volcengine".to_string(),
        voice_type: voice_type.to_string(),
        mime_type: "audio/mpeg".to_string(),
        audio_base64,
    })
}

fn normalize_child_tts_voice(requested_voice: &str) -> String {
    let trimmed = requested_voice.trim();
    if trimmed.is_empty() {
        return DEFAULT_CHILD_TTS_VOICE.to_string();
    }

    if trimmed.eq_ignore_ascii_case("BV001_streaming") {
        return DEFAULT_CHILD_TTS_VOICE.to_string();
    }

    trimmed.to_string()
}

fn select_child_tts_resource_id(voice_type: &str) -> &'static str {
    if voice_type.contains("_bigtts") {
        VOLCENGINE_TTS_RESOURCE_2
    } else {
        VOLCENGINE_TTS_RESOURCE_1
    }
}

fn parse_volcengine_sse_audio(sse_text: &str) -> Result<String, String> {
    let mut merged_audio = Vec::new();
    let mut last_error = None::<String>;

    for line in sse_text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("data:") {
            continue;
        }

        let payload = trimmed.trim_start_matches("data:").trim();
        if payload.is_empty() {
            continue;
        }

        let value: serde_json::Value =
            serde_json::from_str(payload).map_err(|_| "TTS_REQUEST_FAILED".to_string())?;
        let code = value["code"].as_i64().unwrap_or(-1);

        if code == 0 {
            if let Some(chunk) = value["data"].as_str() {
                let chunk = chunk.trim();
                if !chunk.is_empty() {
                    let decoded = STANDARD
                        .decode(chunk)
                        .map_err(|_| "TTS_REQUEST_FAILED".to_string())?;
                    merged_audio.extend_from_slice(&decoded);
                }
            }
            continue;
        }

        if code == 20000000 {
            continue;
        }

        last_error = value["message"]
            .as_str()
            .map(|msg| msg.to_string())
            .or_else(|| value["msg"].as_str().map(|msg| msg.to_string()));
    }

    if !merged_audio.is_empty() {
        return Ok(STANDARD.encode(merged_audio));
    }

    if let Some(message) = last_error {
        tracing::warn!("Volcengine TTS SSE failed: {}", message);
        return Err("TTS_REQUEST_FAILED".to_string());
    }

    tracing::warn!("Volcengine TTS SSE returned no audio chunks");
    Err("TTS_PROVIDER_EMPTY".to_string())
}

async fn process_child_slot_request(
    request: ChildSlotRequest,
    config_state: tauri::State<'_, crate::storage::ConfigManager>,
    token_store: tauri::State<'_, crate::SessionTokenStore>,
) -> Result<ChildSlotOutput, String> {
    let trimmed = normalize_child_reply_text(request.raw_text.trim());
    if trimmed.is_empty() {
        return Ok(build_error_output(
            &request.input_type,
            request.raw_text,
            request.transcribed_text,
            request.session_id,
            "INPUT_TOO_SHORT",
        ));
    }

    if is_child_casual_chat(&trimmed) {
        return Ok(build_casual_chat_output(&request, &trimmed));
    }

    let (previous_session, mut session) =
        prepare_child_session(&request.session_id, &trimmed, request.continue_session);

    let config = config_state.load().await.map_err(|e| e.to_string())?;
    let mut api_key = config.llm_api_key.clone();
    let model = config.llm_model.clone();
    let mut base_url = config.llm_base_url.clone();

    if config.llm_provider == "cloud" {
        let token = token_store
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        if token.is_empty() {
            return Ok(build_error_output(
                &request.input_type,
                request.raw_text,
                request.transcribed_text,
                request.session_id,
                "MODEL_API_FAILED",
            ));
        }

        api_key = token;
        base_url = format!("{}/api/llm", crate::api_base_url());
    }

    let schema_obj = schemars::schema_for!(LlmExtraction);
    let schema_str = serde_json::to_string_pretty(&schema_obj).unwrap_or_default();
    let system_prompt = RUNTIME_PROMPT_V2.replace("{schema}", &schema_str);
    let previous_state = serde_json::json!({
        "route_kind": previous_session.route_kind,
        "selected_skill": previous_session.selected_skill,
        "goal_summary": previous_session.goal_summary,
        "confirmed_slots": previous_session.confirmed_slots,
        "missing_slots": previous_session.missing_slots,
        "last_question": previous_session.last_question,
        "latest_child_utterance": previous_session.latest_child_utterance,
        "generated_prompt": previous_session.generated_prompt,
    });

    let user_prompt = format!(
        "Locale: {}\nAge Range: {}\nPrompt Language: {}\nProject Context: {}\nStrict Preserve: {}\nTurn Index: {}\nPrevious State JSON: {}\nLatest Child Utterance: {}",
        request.locale,
        request.child_age_range.as_deref().unwrap_or("unknown"),
        request.prompt_language.as_deref().unwrap_or("en"),
        request.project_context.as_deref().unwrap_or("general"),
        request
            .experiment_flags
            .get("use_strict_preserve")
            .copied()
            .unwrap_or(false),
        session.turn_index,
        previous_state,
        trimmed
    );

    let client = reqwest::Client::new();
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt}
        ],
        "response_format": { "type": "json_object" },
        "temperature": 0.1
    });

    let resp = match client
        .post(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .header("Content-Type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
    {
        Ok(response) => response,
        Err(_) => {
            return Ok(build_error_output(
                &request.input_type,
                request.raw_text,
                request.transcribed_text,
                request.session_id,
                "MODEL_API_FAILED",
            ))
        }
    };

    if !resp.status().is_success() {
        return Ok(build_error_output(
            &request.input_type,
            request.raw_text,
            request.transcribed_text,
            request.session_id,
            "MODEL_API_FAILED",
        ));
    }

    let json_resp: serde_json::Value = match resp.json().await {
        Ok(json) => json,
        Err(_) => {
            return Ok(build_error_output(
                &request.input_type,
                request.raw_text,
                request.transcribed_text,
                request.session_id,
                "MODEL_API_FAILED",
            ))
        }
    };

    let content = json_resp["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("");
    let prompt_tokens = json_resp["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as u32;
    let completion_tokens = json_resp["usage"]["completion_tokens"]
        .as_u64()
        .unwrap_or(0) as u32;

    let extraction: LlmExtraction = match serde_json::from_str(content) {
        Ok(parsed) => parsed,
        Err(_) => {
            return Ok(ChildSlotOutput {
                input_type: request.input_type,
                original_text: request.raw_text,
                transcribed_text: request.transcribed_text,
                extraction: None,
                session: Some(build_session_state(
                    &request.session_id,
                    &session,
                    None,
                    Some("retry"),
                )),
                child_response: None,
                model_trace: Some(ModelTrace {
                    prompt_tokens,
                    completion_tokens,
                }),
                error_code: Some("SLOT_INTERNAL_ERROR".to_string()),
            })
        }
    };

    session.route_kind = extraction.route_kind.as_str().to_string();
    session.selected_skill = selected_skill_for_route(extraction.route_kind).to_string();
    session.goal_summary = sanitize_text(&extraction.goal_summary);
    session.confirmed_slots = sanitize_slot_map(&extraction.confirmed_slots);
    enhance_confirmed_slots(&mut session);
    session.missing_slots = required_missing_slots(&session.selected_skill, &session);

    let latest_follow_up_question =
        select_follow_up_question(extraction.route_kind, &extraction, &session);
    session.last_question = latest_follow_up_question.clone();

    let completion_score = completion_score(&session.selected_skill, &session);
    let prompt_ready = should_generate_prompt(&session, completion_score);
    if prompt_ready {
        session.generated_prompt = Some(build_generated_prompt(
            &session.selected_skill,
            &session,
            &extraction,
        ));
        session.last_question = None;
    }

    persist_child_session(&request.session_id, session.clone());

    let session_state = build_session_state(
        &request.session_id,
        &session,
        if prompt_ready {
            None
        } else {
            latest_follow_up_question.clone()
        },
        None,
    );
    let child_response = build_child_product_layer(
        &previous_session,
        &session,
        &request,
        &extraction,
        &session_state,
    );

    Ok(ChildSlotOutput {
        input_type: request.input_type,
        original_text: request.raw_text,
        transcribed_text: request.transcribed_text,
        extraction: Some(extraction),
        session: Some(session_state),
        child_response: Some(child_response),
        model_trace: Some(ModelTrace {
            prompt_tokens,
            completion_tokens,
        }),
        error_code: None,
    })
}

async fn transcribe_child_audio(
    pcm_bytes: &[u8],
    input: &ChildSlotAudioInput,
    config_state: &tauri::State<'_, crate::storage::ConfigManager>,
    token_store: &tauri::State<'_, crate::SessionTokenStore>,
) -> Result<String, String> {
    let config = config_state
        .load()
        .await
        .map_err(|_| "ASR_FAILED".to_string())?;

    let stt_api_key = if config.stt_provider == "cloud" {
        token_store
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    } else if config.stt_provider == "local-whisper" {
        config.stt_api_key.clone()
    } else {
        config_state
            .resolve_stt_api_key(&config.stt_provider, &config.stt_api_key)
            .await
            .unwrap_or_else(|| config.stt_api_key.clone())
    };

    if stt_api_key.trim().is_empty()
        && config.stt_provider != "cloud"
        && config.stt_provider != "local-whisper"
    {
        return Err("ASR_FAILED".to_string());
    }

    let mut provider = stt::create_provider(&config.stt_provider, None);
    let stt_config = SttConfig {
        api_key: stt_api_key,
        language: resolve_stt_language(&config.stt_language, &input.locale),
        smart_format: true,
        sample_rate: 16_000,
    };

    provider
        .connect(&stt_config)
        .await
        .map_err(|_| "ASR_FAILED".to_string())?;

    for chunk in pcm_bytes.chunks(4_096) {
        provider
            .send_audio(chunk)
            .await
            .map_err(|_| "ASR_FAILED".to_string())?;
    }

    let transcript = provider
        .disconnect()
        .await
        .map_err(|_| "ASR_FAILED".to_string())?
        .unwrap_or_default();

    Ok(normalize_child_reply_text(transcript.trim()))
}

fn resolve_stt_language(stored_language: &str, locale: &str) -> Option<String> {
    if stored_language != "multi" {
        return Some(stored_language.to_string());
    }

    let locale = locale.to_ascii_lowercase();
    if locale.starts_with("zh") {
        Some("zh".to_string())
    } else if locale.starts_with("en") {
        Some("en".to_string())
    } else {
        None
    }
}

fn prepare_child_session(
    session_id: &str,
    incoming_text: &str,
    continue_session: bool,
) -> (ChildSlotSession, ChildSlotSession) {
    let sessions = CHILD_SLOT_SESSIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let previous = sessions.get(session_id).cloned().unwrap_or_default();
    drop(sessions);

    let mut working = if continue_session {
        previous.clone()
    } else {
        ChildSlotSession::default()
    };

    working.aggregated_text = if continue_session && !previous.aggregated_text.trim().is_empty() {
        format!(
            "{}\n{}",
            previous.aggregated_text.trim(),
            incoming_text.trim()
        )
    } else {
        incoming_text.trim().to_string()
    };
    working.turn_index = if continue_session {
        previous.turn_index.saturating_add(1)
    } else {
        0
    };
    working.latest_child_utterance = incoming_text.trim().to_string();

    (previous, working)
}

fn persist_child_session(session_id: &str, session: ChildSlotSession) {
    CHILD_SLOT_SESSIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(session_id.to_string(), session);
}

fn is_child_casual_chat(text: &str) -> bool {
    let normalized = text
        .trim()
        .trim_matches(|ch: char| ch.is_ascii_punctuation() || "，。！？、 ".contains(ch));

    if normalized.chars().count() <= 1 {
        return true;
    }

    let ask_identity = contains_any(
        normalized,
        &[
            "你是谁",
            "你是做",
            "你是干嘛",
            "你能做什么",
            "你会做什么",
            "你可以做什么",
            "你有什么用",
            "你叫什么",
        ],
    );
    let greeting = matches!(
        normalized,
        "你好" | "嗨" | "哈喽" | "hello" | "Hello" | "喂" | "在吗"
    );
    let has_project_intent = contains_any(
        normalized,
        &[
            "我想做",
            "我要做",
            "帮我做",
            "做一个",
            "做个",
            "游戏",
            "动画",
            "网页",
            "按钮",
            "代码",
            "AI",
            "ai",
            "小程序",
            "功能",
        ],
    );

    (ask_identity || greeting) && !has_project_intent
}

fn build_casual_chat_output(request: &ChildSlotRequest, trimmed: &str) -> ChildSlotOutput {
    let mut session = ChildSlotSession {
        aggregated_text: trimmed.to_string(),
        route_kind: "generic".to_string(),
        selected_skill: "generic".to_string(),
        goal_summary: "和编程宠物打招呼".to_string(),
        latest_child_utterance: trimmed.to_string(),
        ..ChildSlotSession::default()
    };
    session.missing_slots = vec!["goal".to_string()];
    persist_child_session(&request.session_id, session.clone());

    let session_state = ChildSlotSessionState {
        session_id: request.session_id.clone(),
        turn_index: 0,
        max_follow_up_turns: MAX_FOLLOW_UP_TURNS,
        should_continue: false,
        next_action: "done".to_string(),
        route_kind: "generic".to_string(),
        prompt_ready: false,
        completion_score: 0.0,
        selected_skill: "generic".to_string(),
        generated_prompt: None,
        goal_summary: session.goal_summary,
        confirmed_slots: HashMap::new(),
        missing_slots: vec!["goal".to_string()],
        last_question: None,
        latest_child_utterance: Some(trimmed.to_string()),
        latest_follow_up_question: None,
    };

    let (short_reply, next_step, hint, spoken_reply) = casual_reply_for(trimmed);

    ChildSlotOutput {
        input_type: request.input_type.clone(),
        original_text: request.raw_text.clone(),
        transcribed_text: request.transcribed_text.clone(),
        extraction: None,
        session: Some(session_state),
        child_response: Some(ChildProductLayer {
            route_kind: "generic".to_string(),
            short_reply,
            next_step,
            gentle_tech_hint: hint,
            spoken_reply,
            final_reply: None,
            prompt_title: None,
        }),
        model_trace: None,
        error_code: None,
    }
}

fn casual_reply_for(text: &str) -> (String, String, Option<String>, String) {
    if contains_any(
        text,
        &[
            "你是谁",
            "你是做",
            "你是干嘛",
            "你能做什么",
            "你会做什么",
            "你可以做什么",
            "你有什么用",
        ],
    ) {
        return (
            "我是你的编程小宠物，不是普通聊天机器人。".to_string(),
            "你说一个想做的小东西，我帮你问清楚，再整理成给 AI 的任务。".to_string(),
            Some("比如：我想做一个会跳的小猫游戏。".to_string()),
            "我是你的编程小宠物。你说一个想做的小东西，我帮你问清楚。".to_string(),
        );
    }

    if contains_any(text, &["你叫什么"]) {
        return (
            "你可以叫我小码宠。".to_string(),
            "你想先做小游戏、动画，还是让我解释一段代码？".to_string(),
            None,
            "你可以叫我小码宠。你想先做小游戏、动画，还是让我解释一段代码？".to_string(),
        );
    }

    (
        "我在这儿。".to_string(),
        "你可以直接说：我想做一个什么东西。".to_string(),
        Some("我会帮你把想法变成更清楚的编程任务。".to_string()),
        "我在这儿。你可以直接说，我想做一个什么东西。".to_string(),
    )
}

fn peek_child_session(session_id: &str) -> Option<ChildSlotSession> {
    CHILD_SLOT_SESSIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(session_id)
        .cloned()
}

fn build_session_state(
    session_id: &str,
    session: &ChildSlotSession,
    latest_follow_up_question: Option<String>,
    forced_action: Option<&str>,
) -> ChildSlotSessionState {
    let completion_score = completion_score(&session.selected_skill, session);
    let prompt_ready =
        session.generated_prompt.is_some() || should_generate_prompt(session, completion_score);
    let should_continue = forced_action.is_none()
        && !prompt_ready
        && session.turn_index < MAX_FOLLOW_UP_TURNS
        && !session.missing_slots.is_empty()
        && latest_follow_up_question.is_some();

    let next_action = forced_action.map(str::to_string).unwrap_or_else(|| {
        if prompt_ready {
            "ready_prompt".to_string()
        } else if should_continue {
            "follow_up".to_string()
        } else {
            "done".to_string()
        }
    });

    ChildSlotSessionState {
        session_id: session_id.to_string(),
        turn_index: session.turn_index,
        max_follow_up_turns: MAX_FOLLOW_UP_TURNS,
        should_continue,
        next_action,
        route_kind: session.route_kind.clone(),
        prompt_ready,
        completion_score,
        selected_skill: session.selected_skill.clone(),
        generated_prompt: session.generated_prompt.clone(),
        goal_summary: session.goal_summary.clone(),
        confirmed_slots: session.confirmed_slots.clone(),
        missing_slots: session.missing_slots.clone(),
        last_question: session.last_question.clone(),
        latest_child_utterance: if session.latest_child_utterance.is_empty() {
            None
        } else {
            Some(session.latest_child_utterance.clone())
        },
        latest_follow_up_question,
    }
}

fn build_child_product_layer(
    previous_session: &ChildSlotSession,
    session: &ChildSlotSession,
    request: &ChildSlotRequest,
    extraction: &LlmExtraction,
    session_state: &ChildSlotSessionState,
) -> ChildProductLayer {
    if session_state.prompt_ready {
        return ChildProductLayer {
            route_kind: session.route_kind.clone(),
            short_reply: "准备好了，我整理成了一个可以给 AI 的任务。".to_string(),
            next_step: "你可以复制 prompt 发给 Codex 或 Claude。".to_string(),
            gentle_tech_hint: None,
            spoken_reply: "准备好了，我整理成了一个可以给 AI 的任务。".to_string(),
            final_reply: Some("准备好了，我整理成了一个可以给 AI 的任务。".to_string()),
            prompt_title: Some(prompt_title_for_skill(&session.selected_skill, session)),
        };
    }

    let category = detect_tech_hint_category(
        extraction.route_kind,
        &session.goal_summary,
        &session.aggregated_text,
        request.project_context.as_deref(),
    );
    let short_reply = normalize_child_reply_text(&build_short_reply(
        previous_session,
        session,
        extraction,
        session_state,
    ));
    let next_step =
        normalize_child_reply_text(&build_next_step(category, extraction, session_state));
    let gentle_tech_hint = build_clarifying_learning_hint(session_state)
        .or_else(|| build_gentle_tech_hint(category, session_state, extraction))
        .map(|value| normalize_child_reply_text(&value));
    let mut spoken_parts = vec![short_reply.clone()];

    if !next_step.trim().is_empty() {
        spoken_parts.push(format!("下一步：{}", next_step));
    }

    if let Some(hint) = gentle_tech_hint.as_ref() {
        spoken_parts.push(hint.clone());
    }

    ChildProductLayer {
        route_kind: session.route_kind.clone(),
        short_reply,
        next_step,
        gentle_tech_hint,
        spoken_reply: spoken_parts.join(" "),
        final_reply: None,
        prompt_title: None,
    }
}

fn build_clarifying_learning_hint(session_state: &ChildSlotSessionState) -> Option<String> {
    if !session_state.should_continue {
        return None;
    }

    let slot = session_state.missing_slots.first()?;
    get_skill(&session_state.selected_skill)
        .learning_hint_for_slot(slot)
        .map(|hint| hint.to_string())
}

fn detect_tech_hint_category(
    route_kind: ChildRouteKind,
    goal_summary: &str,
    aggregated_text: &str,
    project_context: Option<&str>,
) -> TechHintCategory {
    match route_kind {
        ChildRouteKind::GameIdea | ChildRouteKind::GameRule => TechHintCategory::GameDesign,
        ChildRouteKind::CodeExplain => TechHintCategory::CodeExplain,
        ChildRouteKind::WebUi => {
            if contains_any(goal_summary, &["颜色", "变色", "红色", "蓝色", "绿色"]) {
                TechHintCategory::ColorChange
            } else {
                TechHintCategory::ButtonInteraction
            }
        }
        ChildRouteKind::AiFeature => TechHintCategory::AiMiniFeature,
        ChildRouteKind::Generic => {
            let combined = format!(
                "{}\n{}\n{}",
                goal_summary,
                aggregated_text,
                project_context.unwrap_or_default()
            );

            if contains_any(&combined, &["动画", "旋转", "星球", "3d"]) {
                TechHintCategory::Animation3d
            } else if contains_any(&combined, &["按钮", "点击", "输入框", "页面", "网页"])
            {
                TechHintCategory::ButtonInteraction
            } else if contains_any(&combined, &["颜色", "变色", "红色", "蓝色", "绿色"]) {
                TechHintCategory::ColorChange
            } else if contains_any(&combined, &["语音", "识图", "训练", "模型", "AI", "ai"])
            {
                TechHintCategory::AiMiniFeature
            } else if contains_any(&combined, &["保存", "数据", "接口", "后台", "Node"]) {
                TechHintCategory::BackendData
            } else {
                TechHintCategory::Generic
            }
        }
    }
}

fn build_short_reply(
    previous_session: &ChildSlotSession,
    session: &ChildSlotSession,
    extraction: &LlmExtraction,
    session_state: &ChildSlotSessionState,
) -> String {
    if session_state.turn_index == 0 {
        return match extraction.route_kind {
            ChildRouteKind::GameIdea | ChildRouteKind::GameRule => {
                if !session.goal_summary.is_empty() {
                    format!(
                        "这个想法有点酷，我们先抓住它：{}",
                        ensure_trailing_period(&session.goal_summary)
                    )
                } else {
                    "听起来像个小游戏，我们先把最有趣的地方找出来。".to_string()
                }
            }
            ChildRouteKind::CodeExplain => "可以，我先把它讲成小朋友也能听懂的话。".to_string(),
            ChildRouteKind::WebUi => "明白，我们先做一个看得见、点得动的小效果。".to_string(),
            ChildRouteKind::AiFeature => {
                "可以，我们先让它有一个会听、会看或会判断的小本领。".to_string()
            }
            ChildRouteKind::Generic => {
                if !session.goal_summary.is_empty() {
                    format!(
                        "我大概懂了，你想做的是：{}",
                        ensure_trailing_period(&session.goal_summary)
                    )
                } else {
                    "我听到一个小想法了，我们先把它变清楚。".to_string()
                }
            }
        };
    }

    if let Some((slot_key, slot_value)) =
        find_first_new_slot(&previous_session.confirmed_slots, &session.confirmed_slots)
    {
        let label = display_slot_label(&slot_key);
        if !label.is_empty() {
            return format!("收到，{}就按{}来。", label, slot_value);
        }
    }

    if let Some(question) = previous_session.last_question.as_deref() {
        if question.contains("主角") {
            return "嗯，主角我记住了。".to_string();
        }
        if question.contains("怎么") || question.contains("如何") {
            return "懂了，这样玩起来就有动作了。".to_string();
        }
        if question.contains("颜色") {
            return "可以，这个颜色会很醒目。".to_string();
        }
    }

    if !session.latest_child_utterance.trim().is_empty() {
        "嗯，这个细节我收下了。".to_string()
    } else {
        "我们继续把它拼完整。".to_string()
    }
}

fn build_next_step(
    category: TechHintCategory,
    extraction: &LlmExtraction,
    session_state: &ChildSlotSessionState,
) -> String {
    if session_state.should_continue {
        if let Some(question) = session_state.latest_follow_up_question.as_ref() {
            return ensure_sentence(question);
        }
    }

    if let Some(question) = extraction.follow_up_questions.first() {
        return ensure_sentence(question);
    }

    match category {
        TechHintCategory::GameDesign => "接下来告诉我：玩家最常做的那个动作是什么？".to_string(),
        TechHintCategory::Animation3d => "要它自己动，还是点一下才动？".to_string(),
        TechHintCategory::ColorChange => "你想先定颜色，还是先定什么时候变色？".to_string(),
        TechHintCategory::ButtonInteraction => "点一下以后，你想让它发生什么？".to_string(),
        TechHintCategory::BackendData => "你想先把结果存起来，还是先显示出来？".to_string(),
        TechHintCategory::AiMiniFeature => "你想先让它会听，还是先让它会看？".to_string(),
        TechHintCategory::CodeExplain => "你想先听整体意思，还是先听最卡住的一行？".to_string(),
        TechHintCategory::Generic => "它最重要的动作或功能是什么？".to_string(),
    }
}

fn build_gentle_tech_hint(
    category: TechHintCategory,
    session_state: &ChildSlotSessionState,
    extraction: &LlmExtraction,
) -> Option<String> {
    if session_state.turn_index >= 1 && session_state.should_continue {
        return None;
    }

    if extraction.uncertainty.confidence_score < 0.45 {
        return None;
    }

    let hint = match category {
        TechHintCategory::Animation3d => "这种会动的画面，常会用像 three.js 这样的画面工具来做。",
        TechHintCategory::ColorChange => "改颜色这件事，常会交给网页里的样式代码来管。",
        TechHintCategory::ButtonInteraction => {
            "点一下就有反应，通常会用 JavaScript 这类交互代码连起来。"
        }
        TechHintCategory::BackendData => "把内容记住或存起来，常会用像 Node.js 这样的后台工具。",
        TechHintCategory::AiMiniFeature => "做 AI 小功能时，通常会先准备例子，再让模型学会判断。",
        TechHintCategory::CodeExplain => "看代码时，可以先分清它在管画面、交互，还是数据。",
        TechHintCategory::GameDesign => "做小游戏时，常会先定主角、规则，再定怎么过关。",
        TechHintCategory::Generic => "做小项目时，通常先定目标，再一小步一小步做。",
    };

    Some(hint.to_string())
}

fn normalize_child_reply_text(text: &str) -> String {
    let mut normalized = text.trim().to_string();

    for (from, to) in [
        ("做一个做一个", "做一个"),
        ("做一款做一款", "做一款"),
        ("一个一个类似", "一个类似"),
        ("一个一个", "一个"),
        ("想让想让", "想让"),
        ("你想你想", "你想"),
        ("我们我们", "我们"),
        ("我我", "我"),
        ("好，好，", "好，"),
        ("下一步：下一步：", "下一步："),
        ("？？", "？"),
        ("。。", "。"),
        ("，，", "，"),
    ] {
        while normalized.contains(from) {
            normalized = normalized.replace(from, to);
        }
    }

    normalized
}

fn selected_skill_for_route(route_kind: ChildRouteKind) -> &'static str {
    skill_id_for_route(route_kind.as_str())
}

fn enhance_confirmed_slots(session: &mut ChildSlotSession) {
    let text = session.aggregated_text.clone();
    if !session.goal_summary.trim().is_empty() {
        session
            .confirmed_slots
            .entry("goal".to_string())
            .or_insert_with(|| session.goal_summary.clone());
    }

    if session.selected_skill == "game_design" {
        infer_slot(
            &mut session.confirmed_slots,
            "main_character",
            &text,
            &["战士", "猫", "小猫", "主角", "皮特", "史蒂夫"],
        );
        infer_slot(
            &mut session.confirmed_slots,
            "weapon",
            &text,
            &["枪", "子弹", "剑", "拳头", "武器"],
        );
        infer_slot(
            &mut session.confirmed_slots,
            "enemy",
            &text,
            &["怪兽", "敌人", "boss", "Boss", "怪物"],
        );
        infer_slot(
            &mut session.confirmed_slots,
            "win_condition",
            &text,
            &["过关", "获胜", "胜利", "消灭所有", "打败"],
        );
        infer_slot(
            &mut session.confirmed_slots,
            "core_gameplay",
            &text,
            &["打", "攻击", "收集", "金币", "躲", "跳", "升级"],
        );
    }

    if session.selected_skill == "web_ui" {
        infer_slot(
            &mut session.confirmed_slots,
            "trigger",
            &text,
            &["点击", "点一下", "按按钮", "输入"],
        );
        infer_slot(
            &mut session.confirmed_slots,
            "visual_change",
            &text,
            &["变色", "红色", "蓝色", "绿色", "跳起来", "旋转"],
        );
        infer_slot(
            &mut session.confirmed_slots,
            "target",
            &text,
            &["按钮", "小球", "页面", "输入框", "卡片"],
        );
    }

    if session.selected_skill == "ai_feature" {
        infer_slot(
            &mut session.confirmed_slots,
            "input_type",
            &text,
            &["语音", "声音", "图片", "文字", "数据"],
        );
        infer_slot(
            &mut session.confirmed_slots,
            "output_type",
            &text,
            &["回答", "判断", "识别", "分类", "提示"],
        );
    }

    if session.selected_skill == "code_explain" {
        infer_slot(
            &mut session.confirmed_slots,
            "code_goal",
            &text,
            &["代码", "报错", "函数", "意思"],
        );
    }
}

fn infer_slot(slots: &mut HashMap<String, String>, key: &str, text: &str, patterns: &[&str]) {
    if slots.contains_key(key) {
        return;
    }

    if let Some(pattern) = patterns.iter().find(|pattern| text.contains(**pattern)) {
        slots.insert(key.to_string(), (*pattern).to_string());
    }
}

fn required_slots_for_skill(skill: &str) -> &'static [&'static str] {
    get_skill(skill).required_slots
}

fn required_missing_slots(skill: &str, session: &ChildSlotSession) -> Vec<String> {
    required_slots_for_skill(skill)
        .iter()
        .filter(|slot| !session.confirmed_slots.contains_key(**slot))
        .map(|slot| (*slot).to_string())
        .collect()
}

fn completion_score(skill: &str, session: &ChildSlotSession) -> f64 {
    let required = required_slots_for_skill(skill);
    if required.is_empty() {
        return 1.0;
    }

    let filled = required
        .iter()
        .filter(|slot| session.confirmed_slots.contains_key(**slot))
        .count();
    filled as f64 / required.len() as f64
}

fn should_generate_prompt(session: &ChildSlotSession, completion_score: f64) -> bool {
    if session.selected_skill == "game_design" {
        let has_playable_core = session.confirmed_slots.contains_key("main_character")
            && (session.confirmed_slots.contains_key("core_gameplay")
                || session.confirmed_slots.contains_key("weapon")
                || session.confirmed_slots.contains_key("enemy"))
            && (session.confirmed_slots.contains_key("win_condition")
                || session.confirmed_slots.contains_key("game_goal"));

        return has_playable_core
            || completion_score >= 0.8
            || session.turn_index >= MAX_FOLLOW_UP_TURNS;
    }

    completion_score >= 0.75 || session.turn_index >= MAX_FOLLOW_UP_TURNS
}

fn prompt_title_for_skill(skill: &str, session: &ChildSlotSession) -> String {
    let base = if session.goal_summary.trim().is_empty() {
        "AI 编程任务".to_string()
    } else {
        session.goal_summary.clone()
    };

    format!("{}：{}", get_skill(skill).title_prefix, base)
}

fn build_generated_prompt(
    skill: &str,
    session: &ChildSlotSession,
    extraction: &LlmExtraction,
) -> String {
    let title = prompt_title_for_skill(skill, session);
    let confirmed = format_slot_lines(&session.confirmed_slots);
    let assumptions = format_assumptions(skill, &session.missing_slots);
    let technical = technical_suggestion(skill);
    let steps = implementation_steps(skill);
    let acceptance = acceptance_criteria(skill);
    let child_output = child_output_guidelines(skill);
    let depth = prompt_depth_guidance(skill);
    let source_prompt = extraction.structured_prompt.trim();

    format!(
        "角色：\n你是一个资深产品工程师和儿童编程导师。请把下面的儿童需求做成一个可运行、可体验、适合孩子理解的作品。\n\n目标：\n{}\n\n已确认需求：\n{}\n\n需求深化要求：\n{}\n\n技术建议：\n{}\n\n儿童体验要求：\n{}\n\n实现步骤：\n{}\n\n验收标准：\n{}\n\n不要做：\n- 不要加入孩子没有明确提出的核心玩法；缺失部分只能写成默认假设。\n- 不要用大段术语教育孩子；面向孩子的提示要短、具体、像老师轻轻提醒。\n- 不要只做静态页面；必须让孩子能看到一个可操作或可验证的结果。\n- 不要改动主产品无关链路。\n\n默认假设：\n{}\n\n参考整理：\n{}\n\n输出要求：\n- 先完成可运行版本，再简短说明怎么使用。\n- 如果需要解释技术，只用 1 到 2 句孩子能听懂的话。\n- 代码结构要清晰，关键行为要有简单注释。\n- 如果实现范围过大，先交付最小可玩/可用版本，并列出下一步可扩展点。",
        title,
        confirmed,
        depth,
        technical,
        child_output,
        steps,
        acceptance,
        assumptions,
        if source_prompt.is_empty() { "无" } else { source_prompt }
    )
}

fn format_slot_lines(slots: &HashMap<String, String>) -> String {
    if slots.is_empty() {
        return "- 孩子已经表达了一个想做的编程目标。".to_string();
    }

    let mut entries = slots
        .iter()
        .map(|(key, value)| format!("- {}：{}", display_slot_label_cn(key), value))
        .collect::<Vec<_>>();
    entries.sort();
    entries.join("\n")
}

fn format_assumptions(skill: &str, missing_slots: &[String]) -> String {
    if missing_slots.is_empty() {
        return get_skill(skill).default_assumptions.to_string();
    }

    missing_slots
        .iter()
        .map(|slot| {
            format!(
                "- {} 未明确，先采用低风险、儿童易懂、可运行的默认方案。",
                display_slot_label_cn(slot)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn technical_suggestion(skill: &str) -> &'static str {
    get_skill(skill).technical_suggestion
}

fn implementation_steps(skill: &str) -> &'static str {
    get_skill(skill).implementation_steps
}

fn acceptance_criteria(skill: &str) -> &'static str {
    get_skill(skill).acceptance_criteria
}

fn prompt_depth_guidance(skill: &str) -> &'static str {
    get_skill(skill).depth_guidance
}

fn child_output_guidelines(skill: &str) -> &'static str {
    get_skill(skill).child_output_guidelines
}

fn display_slot_label_cn(key: &str) -> &'static str {
    match key {
        "goal" => "目标",
        "game_goal" => "游戏目标",
        "main_character" => "主角",
        "control_method" => "操作方式",
        "win_condition" => "胜利条件",
        "core_gameplay" => "核心玩法",
        "weapon" => "武器",
        "enemy" => "敌人",
        "scene" => "场景",
        "level_goal" => "关卡目标",
        "feedback" => "反馈方式",
        "difficulty" => "难度",
        "child_audience" => "儿童表达方式",
        "trigger" => "触发方式",
        "target" => "目标元素",
        "visual_change" => "视觉变化",
        "code_goal" => "代码解释目标",
        "important_part" => "重点部分",
        "input_type" => "输入",
        "output_type" => "输出",
        "core_behavior" => "核心功能",
        _ => "信息",
    }
}

fn build_error_output(
    input_type: &str,
    original_text: String,
    transcribed_text: Option<String>,
    session_id: String,
    error_code: &str,
) -> ChildSlotOutput {
    let session = peek_child_session(&session_id).map(|value| {
        let latest_follow_up_question = value.last_question.clone();
        build_session_state(
            &session_id,
            &value,
            latest_follow_up_question,
            Some("retry"),
        )
    });

    ChildSlotOutput {
        input_type: input_type.to_string(),
        original_text,
        transcribed_text,
        extraction: None,
        session,
        child_response: None,
        model_trace: None,
        error_code: Some(error_code.to_string()),
    }
}

fn select_follow_up_question(
    route_kind: ChildRouteKind,
    extraction: &LlmExtraction,
    session: &ChildSlotSession,
) -> Option<String> {
    session
        .missing_slots
        .first()
        .map(|slot| fallback_follow_up_question_v2(route_kind, slot))
        .or_else(|| {
            extraction.follow_up_questions.iter().find_map(|question| {
                let trimmed = sanitize_text(question);
                if trimmed.is_empty() {
                    None
                } else {
                    Some(ensure_sentence(&trimmed))
                }
            })
        })
}

fn fallback_follow_up_question_v2(route_kind: ChildRouteKind, missing_slot: &str) -> String {
    let normalized = missing_slot.trim();
    let skill = get_skill(selected_skill_for_route(route_kind));
    if let Some(question) = skill.follow_up_for_slot(normalized) {
        return question.to_string();
    }

    match route_kind {
        ChildRouteKind::GameIdea | ChildRouteKind::GameRule => {
            format!("还差一点信息：{}。", display_slot_label_cn(normalized))
        }
        ChildRouteKind::CodeExplain => "你想先听它在做什么，还是先听最重要的一行？".to_string(),
        ChildRouteKind::WebUi => {
            format!("这个页面还差一点：{}。", display_slot_label_cn(normalized))
        }
        ChildRouteKind::AiFeature => {
            format!(
                "这个 AI 小功能还差一点：{}。",
                display_slot_label_cn(normalized)
            )
        }
        ChildRouteKind::Generic => {
            format!("我还差一点信息：{}。", display_slot_label_cn(normalized))
        }
    }
}

fn find_first_new_slot(
    previous: &HashMap<String, String>,
    current: &HashMap<String, String>,
) -> Option<(String, String)> {
    current
        .iter()
        .find_map(|(key, value)| match previous.get(key) {
            Some(previous_value) if previous_value.trim() == value.trim() => None,
            _ if value.trim().is_empty() => None,
            _ => Some((key.clone(), value.clone())),
        })
}

fn display_slot_label(key: &str) -> &'static str {
    match key {
        "main_character" => "主角",
        "gain_coins_method" => "拿金币的方法",
        "clear_condition" => "过关办法",
        "attack_style" => "攻击方式",
        "trigger" => "触发方式",
        "target" => "目标",
        "visual_change" => "变化效果",
        "target_color" => "颜色",
        "code_goal" => "代码目标",
        "important_part" => "重点部分",
        "input_type" => "输入方式",
        "output_type" => "回应方式",
        _ => "",
    }
}

fn resolve_tts_api_key(config: &crate::storage::AppConfig) -> String {
    if has_real_secret(&config.tts_api_key) {
        return config.tts_api_key.trim().to_string();
    }

    if config.stt_provider.starts_with("volcengine-") && has_real_secret(&config.stt_api_key) {
        return config.stt_api_key.trim().to_string();
    }

    String::new()
}

fn has_real_secret(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed != "local-whisper"
}

fn sanitize_slot_map(input: &HashMap<String, String>) -> HashMap<String, String> {
    input
        .iter()
        .filter_map(|(key, value)| {
            let key = key.trim();
            let value = value.trim();
            if key.is_empty() || value.is_empty() {
                None
            } else {
                Some((key.to_string(), value.to_string()))
            }
        })
        .collect()
}

fn sanitize_text(value: &str) -> String {
    value.trim().replace('\n', " ")
}

fn ensure_sentence(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    if trimmed.ends_with('？')
        || trimmed.ends_with('。')
        || trimmed.ends_with('！')
        || trimmed.ends_with('?')
        || trimmed.ends_with('!')
        || trimmed.ends_with('.')
    {
        trimmed.to_string()
    } else {
        format!("{}？", trimmed)
    }
}

fn ensure_trailing_period(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    if trimmed.ends_with('。') || trimmed.ends_with('.') {
        trimmed
            .trim_end_matches('。')
            .trim_end_matches('.')
            .to_string()
    } else {
        trimmed.to_string()
    }
}

fn contains_any(text: &str, patterns: &[&str]) -> bool {
    let lowered_text = text.to_ascii_lowercase();
    patterns.iter().any(|pattern| {
        text.contains(pattern) || lowered_text.contains(&pattern.to_ascii_lowercase())
    })
}

fn pcm_duration_ms(pcm_bytes: &[u8], sample_rate: u32) -> u32 {
    if sample_rate == 0 {
        return 0;
    }

    let samples = (pcm_bytes.len() / 2) as u64;
    ((samples * 1_000) / sample_rate as u64) as u32
}

fn pcm_signal_too_low(pcm_bytes: &[u8]) -> bool {
    if pcm_bytes.len() < 8 {
        return true;
    }

    let mut peak = 0i32;
    let mut energy = 0f64;
    let mut count = 0f64;

    for chunk in pcm_bytes.chunks_exact(2) {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
        let abs = sample.abs();
        peak = peak.max(abs);
        energy += (sample as f64) * (sample as f64);
        count += 1.0;
    }

    if count == 0.0 {
        return true;
    }

    let rms = (energy / count).sqrt();
    peak < 900 && rms < 250.0
}
