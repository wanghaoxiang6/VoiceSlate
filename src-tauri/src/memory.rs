use crate::storage::HistoryEntry;
use chrono::{Local, NaiveDateTime};
use jieba_rs::Jieba;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const DEFAULT_MEM0_SERVICE_URL: &str = "http://127.0.0.1:8787";
const DEFAULT_MEM0_USER_ID: &str = "shared-default-user";
const DEFAULT_MEM0_TOP_K: usize = 3;
const MEM0_SEARCH_TIMEOUT_MS: u64 = 800;
const MEM0_REMEMBER_TIMEOUT_MS: u64 = 1_200;

static JIEBA: LazyLock<Jieba> = LazyLock::new(Jieba::new);

static ZH_STOP_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    HashSet::from([
        "我们",
        "你们",
        "他们",
        "这个",
        "那个",
        "这里",
        "那里",
        "现在",
        "今天",
        "昨天",
        "明天",
        "就是",
        "还是",
        "然后",
        "因为",
        "所以",
        "如果",
        "但是",
        "可以",
        "需要",
        "已经",
        "没有",
        "不是",
        "一个",
        "一些",
        "这样",
        "怎么",
        "什么",
        "一下",
        "内容",
        "问题",
        "情况",
        "进行",
        "还有",
        "以后",
        "直接",
        "以及",
        "的话",
        "一下子",
    ])
});

static EN_STOP_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    HashSet::from([
        "the", "and", "for", "with", "this", "that", "from", "have", "has", "had", "will", "would",
        "should", "could", "into", "about", "your", "their", "there", "then", "than", "them",
        "they", "what", "when", "where", "which", "while", "been", "were", "was", "are", "our",
        "you", "not", "but", "can", "just", "like", "also", "need", "want", "some", "more", "less",
        "very", "still", "only", "make", "keep",
    ])
});

static PROJECT_DECISION_MARKERS: &[&str] = &[
    "优先",
    "先做",
    "不要",
    "保持",
    "默认",
    "上线",
    "售卖",
    "官网",
    "定价",
    "产品经理",
    "不要漂移",
    "稳定交付",
    "项目",
    "决策",
    "方案",
    "限制",
    "不要暴露",
    "截图",
    "长期记忆",
    "学习档案",
    "prefer",
    "default",
    "pricing",
    "website",
    "launch",
    "product",
];

static EXPRESSION_MARKERS: &[(&str, &str)] = &[
    ("产品经理视角", "偏好产品经理视角"),
    ("不要漂移", "强调执行不要漂移"),
    ("直接开始", "偏好直接执行"),
    ("优先 github", "优先使用 GitHub 开源方案"),
    ("先做", "偏好分阶段推进"),
    ("稳定交付", "重视稳定交付"),
    ("不要暴露", "重视密钥与隐私保护"),
];

static PRODUCT_THEME_MARKERS: &[(&str, &str)] = &[
    ("prompt", "Prompt 工作流"),
    ("codex", "Codex 协作"),
    ("claude", "Claude 适配"),
    ("翻译", "翻译与语言切换"),
    ("语音", "语音输入产品"),
    ("热键", "全局快捷键"),
    ("截图", "截图与多模态入口"),
    ("网站", "官网与售卖页面"),
    ("儿童", "儿童教育产品"),
    ("作业", "作业批改场景"),
];

#[derive(Debug, Clone)]
struct MemorySettings {
    service_url: String,
    user_id: String,
    app_id: String,
    top_k: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemorySearchRequest<'a> {
    query: &'a str,
    user_id: &'a str,
    app_id: &'a str,
    top_k: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MemorySearchResponse {
    memory_prompt: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RememberRequest<'a> {
    user_id: &'a str,
    app_id: &'a str,
    messages: Vec<MemoryMessage<'a>>,
}

#[derive(Debug, Serialize)]
struct MemoryMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryType {
    Personal,
    Project,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryOrigin {
    Local,
    Ai,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WeightedMemoryLabel {
    pub label: String,
    pub score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TermMemory {
    pub term: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LearningProfile {
    pub total_entries: usize,
    pub average_chars_per_minute: f64,
    pub recent_chars_per_minute: f64,
    pub focus_themes: Vec<WeightedMemoryLabel>,
    pub expression_preferences: Vec<WeightedMemoryLabel>,
    pub domain_terms: Vec<TermMemory>,
    pub suggested_dictionary_terms: Vec<TermMemory>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntryCard {
    pub id: i64,
    pub stable_key: String,
    pub memory_type: MemoryType,
    pub source: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub confidence: f64,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub enabled: bool,
    pub origin: MemoryOrigin,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryDiagnostics {
    pub backend: String,
    pub total_items: usize,
    pub last_processed_history_id: i64,
    pub last_updated_at: String,
    pub last_ai_summary_status: String,
    pub last_ai_summary_at: Option<String>,
    pub last_ai_summary_error: Option<String>,
    pub last_screenshot_status: String,
    pub last_screenshot_at: Option<String>,
    pub last_screenshot_message: Option<String>,
    pub last_voice_verification_status: String,
    pub last_voice_verification_at: Option<String>,
    pub last_voice_verification_score: Option<f64>,
    pub last_voice_verification_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryCenter {
    pub last_updated_at: String,
    pub profile: LearningProfile,
    pub recent_memories: Vec<MemoryEntryCard>,
    pub project_memories: Vec<MemoryEntryCard>,
    pub diagnostics: MemoryDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuntimeMemoryContext {
    pub snippets: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryState {
    pub last_processed_history_id: i64,
    pub last_updated_at: String,
    pub last_ai_summary_status: String,
    pub last_ai_summary_at: Option<String>,
    pub last_ai_summary_error: Option<String>,
    pub last_screenshot_status: String,
    pub last_screenshot_at: Option<String>,
    pub last_screenshot_message: Option<String>,
    pub last_voice_verification_status: String,
    pub last_voice_verification_at: Option<String>,
    pub last_voice_verification_score: Option<f64>,
    pub last_voice_verification_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MemorySeed {
    pub stable_key: String,
    pub memory_type: MemoryType,
    pub source: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub confidence: f64,
    pub origin: MemoryOrigin,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiSummaryDraft {
    pub personal: Vec<AiMemoryCard>,
    pub project: Vec<AiMemoryCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiMemoryCard {
    pub summary: String,
    pub tags: Vec<String>,
    pub confidence: f64,
}

impl MemorySettings {
    fn from_env(app_id: &str) -> Option<Self> {
        if is_disabled() {
            return None;
        }

        let enabled = std::env::var("MEM0_ENABLED")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let configured_service_url = non_empty_env_var("MEM0_SERVICE_URL");
        let explicit_opt_in = matches!(enabled.as_str(), "1" | "true" | "yes" | "on");

        if !explicit_opt_in && configured_service_url.is_none() {
            return None;
        }

        let service_url =
            configured_service_url.unwrap_or_else(|| DEFAULT_MEM0_SERVICE_URL.to_string());
        if service_url.trim().is_empty() {
            tracing::warn!("mem0 is enabled but MEM0_SERVICE_URL resolved to an empty value; disabling mem0 for this session");
            return None;
        }
        let user_id =
            std::env::var("MEM0_USER_ID").unwrap_or_else(|_| DEFAULT_MEM0_USER_ID.to_string());
        let top_k = std::env::var("MEM0_TOP_K")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .map(|value| value.clamp(1, 10))
            .unwrap_or(DEFAULT_MEM0_TOP_K);

        Some(Self {
            service_url,
            user_id,
            app_id: app_id.to_string(),
            top_k,
        })
    }
}

pub async fn fetch_memory_context(client: &Client, query: &str, app_id: &str) -> Option<String> {
    let settings = MemorySettings::from_env(app_id)?;
    let trimmed_query = query.trim();
    if trimmed_query.is_empty() {
        return None;
    }

    let response = match client
        .post(format!(
            "{}/v1/search",
            settings.service_url.trim_end_matches('/')
        ))
        .json(&MemorySearchRequest {
            query: trimmed_query,
            user_id: &settings.user_id,
            app_id: &settings.app_id,
            top_k: settings.top_k,
        })
        .timeout(std::time::Duration::from_millis(MEM0_SEARCH_TIMEOUT_MS))
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => {
            tracing::debug!("mem0 search failed: {}", error);
            return None;
        }
    };

    if !response.status().is_success() {
        tracing::debug!(
            "mem0 search returned non-success status: {}",
            response.status()
        );
        return None;
    }

    let payload: MemorySearchResponse = match response.json().await {
        Ok(payload) => payload,
        Err(error) => {
            tracing::debug!("mem0 search returned unreadable JSON: {}", error);
            return None;
        }
    };
    payload
        .memory_prompt
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub async fn remember_exchange(
    client: &Client,
    app_id: &str,
    user_input: &str,
    assistant_output: &str,
) {
    let Some(settings) = MemorySettings::from_env(app_id) else {
        return;
    };

    if user_input.trim().is_empty() || assistant_output.trim().is_empty() {
        return;
    }

    let response = client
        .post(format!(
            "{}/v1/remember",
            settings.service_url.trim_end_matches('/')
        ))
        .json(&RememberRequest {
            user_id: &settings.user_id,
            app_id: &settings.app_id,
            messages: vec![
                MemoryMessage {
                    role: "user",
                    content: user_input,
                },
                MemoryMessage {
                    role: "assistant",
                    content: assistant_output,
                },
            ],
        })
        .timeout(std::time::Duration::from_millis(MEM0_REMEMBER_TIMEOUT_MS))
        .send()
        .await;

    match response {
        Ok(response) if !response.status().is_success() => {
            tracing::debug!(
                "mem0 remember returned non-success status: {}",
                response.status()
            );
        }
        Ok(_) => {}
        Err(error) => {
            tracing::debug!("mem0 remember failed: {}", error);
        }
    }
}

pub fn source_text(entry: &HistoryEntry) -> String {
    entry
        .corrected_text
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            let polished = entry.polished_text.trim();
            if polished.is_empty() {
                entry.raw_text.trim()
            } else {
                polished
            }
        })
        .to_string()
}

pub fn build_learning_profile(
    entries: &[HistoryEntry],
    dictionary_words: &[String],
) -> LearningProfile {
    let mut domain_terms = count_terms(entries, 20);
    let mut suggested_terms = domain_terms
        .iter()
        .filter(|term| {
            !dictionary_words
                .iter()
                .any(|word| word.eq_ignore_ascii_case(&term.term))
        })
        .filter(|term| term.count >= 2)
        .take(8)
        .cloned()
        .collect::<Vec<_>>();

    if suggested_terms.is_empty() {
        suggested_terms = domain_terms.iter().take(5).cloned().collect();
    }

    let mut focus_theme_map = HashMap::<String, u32>::new();
    let mut expression_map = HashMap::<String, u32>::new();
    let mut total_chars = 0usize;
    let mut total_duration_ms = 0i64;
    let mut recent_chars = 0usize;
    let mut recent_duration_ms = 0i64;
    let latest_cutoff = entries
        .iter()
        .filter_map(|entry| parse_dt(&entry.created_at))
        .max()
        .map(|dt| dt - chrono::Duration::days(7));

    for entry in entries {
        let text = source_text(entry);
        let lowered = text.to_lowercase();
        let char_count = text.chars().filter(|ch| !ch.is_whitespace()).count();
        total_chars += char_count;
        total_duration_ms += entry.duration_ms.unwrap_or(0);

        if let Some(cutoff) = latest_cutoff {
            if parse_dt(&entry.created_at).is_some_and(|dt| dt >= cutoff) {
                recent_chars += char_count;
                recent_duration_ms += entry.duration_ms.unwrap_or(0);
            }
        }

        for (marker, label) in PRODUCT_THEME_MARKERS {
            if lowered.contains(marker) {
                *focus_theme_map.entry((*label).to_string()).or_default() += 1;
            }
        }

        for (marker, label) in EXPRESSION_MARKERS {
            if lowered.contains(marker) {
                *expression_map.entry((*label).to_string()).or_default() += 1;
            }
        }
    }

    domain_terms.truncate(12);
    suggested_terms.truncate(8);

    LearningProfile {
        total_entries: entries.len(),
        average_chars_per_minute: pace_from_duration(total_chars, total_duration_ms),
        recent_chars_per_minute: pace_from_duration(recent_chars, recent_duration_ms),
        focus_themes: weighted_labels_from_map(focus_theme_map, 8),
        expression_preferences: weighted_labels_from_map(expression_map, 8),
        domain_terms,
        suggested_dictionary_terms: suggested_terms,
    }
}

pub fn build_memory_seeds(
    entries: &[HistoryEntry],
    profile: &LearningProfile,
    include_project_memory: bool,
) -> Vec<MemorySeed> {
    let mut seeds = Vec::new();
    let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();

    if !profile.domain_terms.is_empty() {
        let terms = profile
            .domain_terms
            .iter()
            .take(6)
            .map(|term| term.term.clone())
            .collect::<Vec<_>>();
        seeds.push(MemorySeed {
            stable_key: stable_key("personal", "domain_terms", &terms.join("|")),
            memory_type: MemoryType::Personal,
            source: "local_profile".to_string(),
            summary: format!("常见工作术语集中在：{}。", terms.join("、")),
            tags: terms,
            confidence: 0.83,
            origin: MemoryOrigin::Local,
        });
    }

    if !profile.expression_preferences.is_empty() {
        let prefs = profile
            .expression_preferences
            .iter()
            .take(4)
            .map(|item| item.label.clone())
            .collect::<Vec<_>>();
        seeds.push(MemorySeed {
            stable_key: stable_key("personal", "expression_preferences", &prefs.join("|")),
            memory_type: MemoryType::Personal,
            source: "local_profile".to_string(),
            summary: format!("表达偏好侧重：{}。", prefs.join("、")),
            tags: prefs,
            confidence: 0.78,
            origin: MemoryOrigin::Local,
        });
    }

    if !profile.focus_themes.is_empty() {
        let themes = profile
            .focus_themes
            .iter()
            .take(5)
            .map(|item| item.label.clone())
            .collect::<Vec<_>>();
        seeds.push(MemorySeed {
            stable_key: stable_key("personal", "focus_themes", &themes.join("|")),
            memory_type: MemoryType::Personal,
            source: "local_profile".to_string(),
            summary: format!("最近工作主题更偏向：{}。", themes.join("、")),
            tags: themes,
            confidence: 0.8,
            origin: MemoryOrigin::Local,
        });
    }

    if profile.average_chars_per_minute > 0.0 {
        let summary = if profile.recent_chars_per_minute > 0.0 {
            format!(
                "平均口述速度约 {:.0} 字/分钟，最近一周约 {:.0} 字/分钟。",
                profile.average_chars_per_minute, profile.recent_chars_per_minute
            )
        } else {
            format!(
                "平均口述速度约 {:.0} 字/分钟。",
                profile.average_chars_per_minute
            )
        };
        seeds.push(MemorySeed {
            stable_key: stable_key("personal", "pace", &summary),
            memory_type: MemoryType::Personal,
            source: "local_profile".to_string(),
            summary,
            tags: vec!["语速".to_string(), "口述习惯".to_string()],
            confidence: 0.72,
            origin: MemoryOrigin::Local,
        });
    }

    if include_project_memory {
        let decisions = collect_project_decisions(entries);
        for decision in decisions.into_iter().take(10) {
            seeds.push(MemorySeed {
                stable_key: stable_key("project", "decision", &decision.summary),
                memory_type: MemoryType::Project,
                source: decision.source,
                summary: decision.summary,
                tags: decision.tags,
                confidence: decision.confidence,
                origin: MemoryOrigin::Local,
            });
        }
    }

    if seeds.is_empty() {
        seeds.push(MemorySeed {
            stable_key: stable_key("personal", "empty", &now),
            memory_type: MemoryType::Personal,
            source: "local_profile".to_string(),
            summary: "语料还不够丰富，继续使用后会形成更稳定的学习档案。".to_string(),
            tags: vec!["学习中".to_string()],
            confidence: 0.35,
            origin: MemoryOrigin::Local,
        });
    }

    seeds
}

pub fn merge_ai_memory_seeds(draft: &AiSummaryDraft) -> Vec<MemorySeed> {
    let mut seeds = Vec::new();
    for card in &draft.personal {
        if card.summary.trim().is_empty() {
            continue;
        }
        seeds.push(MemorySeed {
            stable_key: stable_key("personal", "ai", &card.summary),
            memory_type: MemoryType::Personal,
            source: "ai_summary".to_string(),
            summary: card.summary.trim().to_string(),
            tags: sanitize_tags(&card.tags),
            confidence: normalize_confidence(card.confidence, 0.84),
            origin: MemoryOrigin::Ai,
        });
    }
    for card in &draft.project {
        if card.summary.trim().is_empty() {
            continue;
        }
        seeds.push(MemorySeed {
            stable_key: stable_key("project", "ai", &card.summary),
            memory_type: MemoryType::Project,
            source: "ai_summary".to_string(),
            summary: card.summary.trim().to_string(),
            tags: sanitize_tags(&card.tags),
            confidence: normalize_confidence(card.confidence, 0.88),
            origin: MemoryOrigin::Ai,
        });
    }
    seeds
}

pub fn build_runtime_context(
    query: &str,
    prompt_mode: &str,
    cards: &[MemoryEntryCard],
    include_project_memory: bool,
    limit: usize,
) -> RuntimeMemoryContext {
    let tokens = normalized_tokens(query);
    if tokens.is_empty() && cards.is_empty() {
        return RuntimeMemoryContext::default();
    }

    let lowered_mode = prompt_mode.trim().to_ascii_lowercase();
    let mut scored = cards
        .iter()
        .filter(|card| card.enabled)
        .filter(|card| include_project_memory || card.memory_type == MemoryType::Personal)
        .map(|card| {
            let mut score = card.confidence;
            let haystack = format!(
                "{} {}",
                card.summary.to_lowercase(),
                card.tags.join(" ").to_lowercase()
            );
            for token in &tokens {
                if haystack.contains(token) {
                    score += 1.0;
                }
            }
            if lowered_mode == "ask" && matches!(card.memory_type, MemoryType::Project) {
                score += 0.4;
            }
            if lowered_mode == "codex"
                && card
                    .tags
                    .iter()
                    .any(|tag| tag.contains("Prompt") || tag.contains("Codex"))
            {
                score += 0.5;
            }
            (score, card)
        })
        .collect::<Vec<_>>();

    scored.sort_by(|left, right| {
        right
            .0
            .partial_cmp(&left.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let selected = scored
        .into_iter()
        .take(limit.max(1))
        .map(|(_, card)| card)
        .collect::<Vec<_>>();
    RuntimeMemoryContext {
        snippets: selected.iter().map(|card| card.summary.clone()).collect(),
        tags: selected
            .iter()
            .flat_map(|card| card.tags.iter().take(3).cloned())
            .collect(),
    }
}

pub fn build_ai_summary_prompt(entries: &[HistoryEntry]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }

    let sample = entries
        .iter()
        .rev()
        .take(12)
        .map(|entry| {
            format!(
                "- [{}] {} / {}: {}",
                entry.created_at,
                entry.app_name,
                entry
                    .prompt_mode
                    .clone()
                    .unwrap_or_else(|| "direct".to_string()),
                source_text(entry)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    Some(format!(
        "请根据下面这些 VoiceSlate 历史记录，提炼少量高价值长期记忆，输出 JSON。\
\n要求：\
\n1. 只提炼对后续 Prompt / 问答 / 翻译有帮助的长期偏好和项目决策。\
\n2. personal 表示个人偏好、工作主题、表达方式；project 表示明确项目取舍、约束、上线决策。\
\n3. 每类最多 4 条。\
\n4. 不要复述流水账，不要编造。\
\n5. 输出格式严格为：{{\"personal\":[{{\"summary\":\"...\",\"tags\":[\"...\"],\"confidence\":0.0}}],\"project\":[...]}}\
\n6. confidence 取 0 到 1。\
\n历史记录：\
\n{}",
        sample
    ))
}

pub fn parse_ai_summary_response(text: &str) -> Option<AiSummaryDraft> {
    let trimmed = text.trim();
    let json_slice = if trimmed.starts_with('{') {
        trimmed
    } else {
        let start = trimmed.find('{')?;
        let end = trimmed.rfind('}')?;
        &trimmed[start..=end]
    };
    serde_json::from_str::<AiSummaryDraft>(json_slice).ok()
}

fn collect_project_decisions(entries: &[HistoryEntry]) -> Vec<ProjectDecisionSeed> {
    let mut dedup = HashMap::<String, ProjectDecisionSeed>::new();
    for entry in entries.iter().rev() {
        let text = source_text(entry);
        for sentence in split_sentences(&text) {
            let lowered = sentence.to_lowercase();
            if !PROJECT_DECISION_MARKERS
                .iter()
                .any(|marker| lowered.contains(marker))
            {
                continue;
            }

            let tags = PRODUCT_THEME_MARKERS
                .iter()
                .filter_map(|(marker, label)| {
                    lowered.contains(marker).then_some((*label).to_string())
                })
                .collect::<Vec<_>>();

            let summary = sentence.trim().to_string();
            if summary.chars().count() < 8 {
                continue;
            }

            let stable = stable_key("project", "decision_sentence", &summary);
            dedup.entry(stable).or_insert(ProjectDecisionSeed {
                source: entry.app_name.clone(),
                summary,
                tags: if tags.is_empty() {
                    vec!["项目决策".to_string()]
                } else {
                    tags
                },
                confidence: 0.82,
            });
        }
    }

    dedup.into_values().collect()
}

fn count_terms(entries: &[HistoryEntry], limit: usize) -> Vec<TermMemory> {
    let mut counts = HashMap::<String, u32>::new();
    for entry in entries {
        let mut corpus_parts = vec![source_text(entry)];
        let app_name = entry
            .app_name
            .trim()
            .trim_end_matches(".exe")
            .trim_end_matches(".app");
        if !app_name.is_empty() {
            corpus_parts.push(app_name.to_string());
        }
        if let Some(prompt_mode) = &entry.prompt_mode {
            if !prompt_mode.trim().is_empty() {
                corpus_parts.push(prompt_mode.clone());
            }
        }

        for token in normalized_tokens(&corpus_parts.join(" ")) {
            *counts.entry(token).or_default() += 1;
        }
    }

    let mut terms = counts
        .into_iter()
        .filter(|(term, count)| *count >= 2 && !is_stop_word(term))
        .map(|(term, count)| TermMemory { term, count })
        .collect::<Vec<_>>();
    terms.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then_with(|| left.term.cmp(&right.term))
    });
    terms.truncate(limit);
    terms
}

fn weighted_labels_from_map(map: HashMap<String, u32>, limit: usize) -> Vec<WeightedMemoryLabel> {
    let mut labels = map
        .into_iter()
        .map(|(label, score)| WeightedMemoryLabel { label, score })
        .collect::<Vec<_>>();
    labels.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.label.cmp(&right.label))
    });
    labels.truncate(limit);
    labels
}

fn split_sentences(text: &str) -> Vec<String> {
    text.split(['。', '！', '？', '.', '\n'])
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn pace_from_duration(chars: usize, duration_ms: i64) -> f64 {
    if chars == 0 || duration_ms <= 0 {
        return 0.0;
    }
    chars as f64 / (duration_ms as f64 / 60_000.0)
}

fn parse_dt(value: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .or_else(|| NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").ok())
}

fn normalized_tokens(text: &str) -> Vec<String> {
    let lowered = text.to_lowercase();
    let mut tokens = Vec::new();

    for word in lowered.split(|ch: char| !ch.is_alphanumeric() && !is_cjk(ch)) {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_cjk_string(trimmed) {
            for part in JIEBA.cut(trimmed, false) {
                let part = part.trim();
                if part.chars().count() >= 2 && !is_stop_word(part) {
                    tokens.push(part.to_string());
                }
            }
        } else if trimmed.len() >= 3 && !is_stop_word(trimmed) {
            tokens.push(trimmed.to_string());
        }
    }

    tokens
}

fn is_stop_word(term: &str) -> bool {
    let lowered = term.trim().to_lowercase();
    if lowered.is_empty() {
        return true;
    }
    ZH_STOP_WORDS.contains(lowered.as_str()) || EN_STOP_WORDS.contains(lowered.as_str())
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

fn is_cjk_string(value: &str) -> bool {
    value.chars().any(is_cjk)
}

fn sanitize_tags(tags: &[String]) -> Vec<String> {
    let mut dedup = HashSet::new();
    let mut sanitized = Vec::new();
    for tag in tags {
        let cleaned = tag.trim().replace('\n', " ").replace('\r', " ");
        if cleaned.is_empty() {
            continue;
        }
        if dedup.insert(cleaned.to_lowercase()) {
            sanitized.push(cleaned);
        }
    }
    sanitized.truncate(6);
    sanitized
}

fn normalize_confidence(value: f64, default_value: f64) -> f64 {
    if (0.0..=1.0).contains(&value) && value > 0.0 {
        value
    } else {
        default_value
    }
}

fn stable_key(prefix: &str, kind: &str, value: &str) -> String {
    let digest = value
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .map(|ch| ch.to_ascii_lowercase())
        .collect::<String>();
    format!("{prefix}:{kind}:{}", simple_hash(&digest))
}

fn simple_hash(value: &str) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in value.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn is_disabled() -> bool {
    matches!(
        std::env::var("MEM0_DISABLED")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes"
    )
}

fn non_empty_env_var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[derive(Debug, Clone)]
struct ProjectDecisionSeed {
    source: String,
    summary: String,
    tags: Vec<String>,
    confidence: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entries() -> Vec<HistoryEntry> {
        vec![
            HistoryEntry {
                id: 1,
                created_at: "2026-05-09T09:00:00".into(),
                app_name: "Codex.exe".into(),
                app_type: "code".into(),
                raw_text: "优先 GitHub 开源方案，不要自己先从零写。".into(),
                polished_text: "优先 GitHub 开源方案，不要自己先从零写。".into(),
                corrected_text: None,
                corrected_at: None,
                language: Some("zh".into()),
                duration_ms: Some(45_000),
                stt_provider: None,
                llm_provider: None,
                prompt_mode: Some("codex".into()),
            },
            HistoryEntry {
                id: 2,
                created_at: "2026-05-09T10:00:00".into(),
                app_name: "VoiceSlate".into(),
                app_type: "general".into(),
                raw_text: "这个产品要保持稳定交付，截图功能要直接进剪贴板。".into(),
                polished_text: "这个产品要保持稳定交付，截图功能要直接进剪贴板。".into(),
                corrected_text: None,
                corrected_at: None,
                language: Some("zh".into()),
                duration_ms: Some(30_000),
                stt_provider: None,
                llm_provider: None,
                prompt_mode: Some("structured".into()),
            },
            HistoryEntry {
                id: 3,
                created_at: "2026-05-10T11:00:00".into(),
                app_name: "Weixin.exe".into(),
                app_type: "chat".into(),
                raw_text: "帮我生成一个 Codex prompt，产品经理视角，不要漂移。".into(),
                polished_text: "帮我生成一个 Codex prompt，产品经理视角，不要漂移。".into(),
                corrected_text: None,
                corrected_at: None,
                language: Some("zh".into()),
                duration_ms: Some(35_000),
                stt_provider: None,
                llm_provider: None,
                prompt_mode: Some("codex".into()),
            },
        ]
    }

    #[test]
    fn learning_profile_extracts_preferences_and_terms() {
        let profile = build_learning_profile(&sample_entries(), &[]);
        assert!(profile.total_entries >= 3);
        assert!(profile.average_chars_per_minute > 0.0);
        assert!(profile
            .domain_terms
            .iter()
            .any(|item| item.term.contains("codex")));
        assert!(profile
            .expression_preferences
            .iter()
            .any(|item| item.label.contains("产品经理视角")));
    }

    #[test]
    fn project_memory_seeds_capture_decisions() {
        let profile = build_learning_profile(&sample_entries(), &[]);
        let seeds = build_memory_seeds(&sample_entries(), &profile, true);
        assert!(seeds
            .iter()
            .any(|seed| seed.memory_type == MemoryType::Project));
        assert!(seeds
            .iter()
            .any(|seed| seed.summary.contains("优先 GitHub")));
    }

    #[test]
    fn runtime_context_prefers_relevant_entries() {
        let cards = vec![
            MemoryEntryCard {
                id: 1,
                stable_key: "a".into(),
                memory_type: MemoryType::Project,
                source: "local".into(),
                summary: "截图功能默认进剪贴板。".into(),
                tags: vec!["截图".into(), "剪贴板".into()],
                confidence: 0.9,
                created_at: "2026-05-10T10:00:00".into(),
                last_used_at: None,
                enabled: true,
                origin: MemoryOrigin::Local,
            },
            MemoryEntryCard {
                id: 2,
                stable_key: "b".into(),
                memory_type: MemoryType::Personal,
                source: "local".into(),
                summary: "偏好产品经理视角。".into(),
                tags: vec!["产品经理".into()],
                confidence: 0.8,
                created_at: "2026-05-10T10:00:00".into(),
                last_used_at: None,
                enabled: true,
                origin: MemoryOrigin::Local,
            },
        ];

        let context = build_runtime_context("帮我做截图功能", "codex", &cards, true, 3);
        assert!(!context.snippets.is_empty());
        assert!(context.snippets[0].contains("截图"));
    }

    #[test]
    fn parses_ai_summary_json_wrapped_in_text() {
        let parsed = parse_ai_summary_response(
            "```json\n{\"personal\":[{\"summary\":\"偏好结构化 prompt\",\"tags\":[\"prompt\"],\"confidence\":0.9}],\"project\":[]}\n```",
        )
        .expect("should parse");
        assert_eq!(parsed.personal.len(), 1);
        assert_eq!(parsed.personal[0].summary, "偏好结构化 prompt");
    }
}
