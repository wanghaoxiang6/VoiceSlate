use chrono::{Datelike, Local, NaiveDate};
use jieba_rs::{Jieba, KeywordExtract, TextRank, TfIdf};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;
use whatlang::{detect, Lang};

static JIEBA: LazyLock<Jieba> = LazyLock::new(Jieba::new);
static TFIDF: LazyLock<TfIdf> = LazyLock::new(TfIdf::default);
static TEXTRANK: LazyLock<TextRank> = LazyLock::new(TextRank::default);

static ZH_STOP_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    HashSet::from([
        "我们",
        "你们",
        "他们",
        "自己",
        "这个",
        "那个",
        "这里",
        "那里",
        "一个",
        "一些",
        "已经",
        "还是",
        "然后",
        "因为",
        "所以",
        "如果",
        "但是",
        "就是",
        "这个",
        "那个",
        "可以",
        "需要",
        "一下",
        "现在",
        "今天",
        "昨天",
        "明天",
        "时候",
        "东西",
        "内容",
        "问题",
        "情况",
        "这样",
        "那个",
        "这里",
        "那里",
        "进行",
        "以及",
        "或者",
        "还有",
        "已经",
        "不会",
        "不能",
        "不是",
        "没有",
        "什么",
        "怎么",
        "一下子",
        "一下",
        "的话",
        "的话呢",
        "一个个",
        "一下下",
        "就是要",
    ])
});

static EN_STOP_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    HashSet::from([
        "the",
        "and",
        "for",
        "with",
        "this",
        "that",
        "from",
        "have",
        "has",
        "had",
        "will",
        "would",
        "should",
        "could",
        "into",
        "about",
        "your",
        "their",
        "there",
        "then",
        "than",
        "them",
        "they",
        "what",
        "when",
        "where",
        "which",
        "while",
        "been",
        "were",
        "was",
        "are",
        "our",
        "you",
        "not",
        "but",
        "can",
        "just",
        "like",
        "also",
        "need",
        "want",
        "today",
        "yesterday",
        "tomorrow",
        "some",
        "more",
        "less",
        "very",
    ])
});

static TODO_MARKERS: &[&str] = &[
    "todo",
    "to do",
    "follow up",
    "next step",
    "需要",
    "待办",
    "记得",
    "稍后",
    "之后要",
    "下一步",
    "安排",
    "修复",
    "排查",
];

static INSPIRATION_MARKERS: &[&str] = &[
    "灵感",
    "想法",
    "也许",
    "可以做",
    "我想",
    "我觉得",
    "可以考虑",
    "试试",
    "或许",
    "maybe",
    "idea",
    "what if",
];

static ENGINEERING_MARKERS: &[&str] = &[
    "bug", "api", "sdk", "prompt", "codex", "claude", "接口", "代码", "调试", "修复", "热键",
    "窗口", "日志", "构建", "测试", "语音",
];

static PRODUCT_MARKERS: &[&str] = &[
    "用户",
    "需求",
    "产品",
    "场景",
    "体验",
    "功能",
    "流程",
    "家长",
    "老师",
    "孩子",
    "mvp",
    "roadmap",
    "onboarding",
];

static QA_MARKERS: &[&str] = &[
    "复现",
    "预期",
    "实际",
    "回归",
    "边界",
    "稳定",
    "错误率",
    "准确率",
    "bug",
    "缺陷",
    "验证",
    "测试",
];

static RESEARCH_MARKERS: &[&str] = &[
    "分析", "调研", "研究", "对比", "比较", "趋势", "原因", "假设", "evidence", "compare",
    "tradeoff", "why",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorpusSourceEntry {
    pub id: i64,
    pub created_at: String,
    pub app_name: String,
    pub app_type: String,
    pub raw_text: String,
    pub polished_text: String,
    pub corrected_text: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CorpusInsights {
    pub last_updated_at: String,
    pub profile: CorpusProfile,
    pub recent_daily_summaries: Vec<DailyCorpusSummary>,
    pub recent_daily_archives: Vec<CorpusArchive>,
    pub recent_weekly_archives: Vec<CorpusArchive>,
    pub vocabulary_progress: Vec<VocabularyProgressPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ArchiveSearchResults {
    pub daily: Vec<CorpusArchive>,
    pub weekly: Vec<CorpusArchive>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CorpusProfile {
    pub total_entries: usize,
    pub processed_until_id: i64,
    pub frequent_terms: Vec<TermCount>,
    pub topic_clusters: Vec<TopicCluster>,
    pub thought_patterns: Vec<WeightedLabel>,
    pub semantic_preferences: Vec<WeightedLabel>,
    pub language_breakdown: Vec<LanguageCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DailyCorpusSummary {
    pub date: String,
    pub entry_count: usize,
    pub top_terms: Vec<TermCount>,
    pub top_topics: Vec<TopicCluster>,
    pub key_points: Vec<String>,
    pub todo_items: Vec<String>,
    pub inspiration_cards: Vec<String>,
    pub language_breakdown: Vec<LanguageCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TermCount {
    pub term: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TopicCluster {
    pub label: String,
    pub score: u32,
    pub keywords: Vec<String>,
    pub sample_texts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WeightedLabel {
    pub label: String,
    pub score: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LanguageCount {
    pub language: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CorpusArchive {
    pub key: String,
    pub label: String,
    pub period: String,
    pub entry_count: usize,
    pub total_characters: usize,
    pub language_breakdown: Vec<LanguageCount>,
    pub source_apps: Vec<String>,
    pub full_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VocabularyProgressPoint {
    pub label: String,
    pub entry_count: usize,
    pub total_tokens: usize,
    pub unique_terms: usize,
    pub lexical_diversity: f64,
    pub average_entry_characters: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CorpusLearningState {
    pub last_processed_id: i64,
    pub source_oldest_id: i64,
    pub source_latest_id: i64,
    pub source_entry_count: usize,
    pub source_last_correction_at: Option<String>,
    pub last_refreshed_at: String,
    pub total_entries: usize,
    pub term_counts: HashMap<String, u32>,
    pub cooccurrence_counts: HashMap<String, u32>,
    pub language_counts: HashMap<String, u32>,
    pub app_counts: HashMap<String, u32>,
    pub thought_pattern_counts: HashMap<String, u32>,
    pub day_buckets: BTreeMap<String, DailyAccumulator>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DailyAccumulator {
    pub entry_count: usize,
    pub term_counts: HashMap<String, u32>,
    pub cooccurrence_counts: HashMap<String, u32>,
    pub language_counts: HashMap<String, u32>,
    pub key_point_candidates: Vec<String>,
    pub todo_candidates: Vec<String>,
    pub inspiration_candidates: Vec<String>,
}

impl CorpusLearningState {
    pub fn ingest_entries(&mut self, entries: &[CorpusSourceEntry]) {
        for entry in entries {
            let text = display_text(entry);
            if text.trim().is_empty() {
                self.last_processed_id = self.last_processed_id.max(entry.id);
                continue;
            }

            let date = extract_date(&entry.created_at);
            let language = detect_language(entry.language.as_deref(), &text);
            let tokens = tokenize_text(&text, &language);
            let keywords = extract_keywords(&text);
            let boosted_terms = merge_terms(tokens.clone(), keywords);
            let sentence_candidates = split_sentences(&text);

            self.total_entries += 1;
            self.last_processed_id = self.last_processed_id.max(entry.id);
            increment_map(&mut self.language_counts, &language, 1);
            increment_map(&mut self.app_counts, &entry.app_type, 1);

            let day = self.day_buckets.entry(date).or_default();
            day.entry_count += 1;
            increment_map(&mut day.language_counts, &language, 1);

            for term in tokens.into_iter().collect::<HashSet<_>>().iter() {
                increment_map(&mut self.term_counts, term, 1);
                increment_map(&mut day.term_counts, term, 1);
            }

            let co_terms = top_terms_from_entry(&boosted_terms);
            for key in cooccurrence_pairs(&co_terms) {
                increment_map(&mut self.cooccurrence_counts, &key, 1);
                increment_map(&mut day.cooccurrence_counts, &key, 1);
            }

            append_candidates(&mut day.key_point_candidates, &sentence_candidates, 18);
            append_candidates(
                &mut day.todo_candidates,
                &extract_marked_sentences(&sentence_candidates, TODO_MARKERS),
                8,
            );
            append_candidates(
                &mut day.inspiration_candidates,
                &extract_marked_sentences(&sentence_candidates, INSPIRATION_MARKERS),
                8,
            );

            for label in classify_patterns(&text, &sentence_candidates) {
                increment_map(&mut self.thought_pattern_counts, label, 1);
            }
        }

        while self.day_buckets.len() > 45 {
            if let Some(oldest) = self.day_buckets.keys().next().cloned() {
                self.day_buckets.remove(&oldest);
            } else {
                break;
            }
        }
    }

    pub fn to_insights(&self) -> CorpusInsights {
        let daily_summaries = self
            .day_buckets
            .iter()
            .rev()
            .take(7)
            .map(|(date, day)| build_daily_summary(date, day))
            .collect::<Vec<_>>();

        CorpusInsights {
            last_updated_at: if self.last_refreshed_at.trim().is_empty() {
                Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
            } else {
                self.last_refreshed_at.clone()
            },
            profile: CorpusProfile {
                total_entries: self.total_entries,
                processed_until_id: self.last_processed_id,
                frequent_terms: top_term_counts(&self.term_counts, 16),
                topic_clusters: build_topic_clusters(
                    &self.term_counts,
                    &self.cooccurrence_counts,
                    &collect_recent_sentences(&self.day_buckets),
                    6,
                ),
                thought_patterns: build_thought_patterns(&self.thought_pattern_counts),
                semantic_preferences: build_semantic_preferences(
                    &self.language_counts,
                    &self.app_counts,
                    &self.thought_pattern_counts,
                ),
                language_breakdown: top_language_counts(&self.language_counts),
            },
            recent_daily_summaries: daily_summaries,
            recent_daily_archives: Vec::new(),
            recent_weekly_archives: Vec::new(),
            vocabulary_progress: Vec::new(),
        }
    }
}

pub fn enrich_insights_with_entries(
    mut insights: CorpusInsights,
    entries: &[CorpusSourceEntry],
) -> CorpusInsights {
    let archives = archives_for_entries(entries, 10, 8);
    insights.recent_daily_archives = archives.daily;
    insights.recent_weekly_archives = archives.weekly;
    insights.vocabulary_progress = build_vocabulary_progress(entries, 21);
    insights
}

pub fn filtered_entries(
    entries: &[CorpusSourceEntry],
    start_date: Option<&str>,
    end_date: Option<&str>,
) -> Vec<CorpusSourceEntry> {
    let start = normalize_filter_date(start_date);
    let end = normalize_filter_date(end_date);

    entries
        .iter()
        .filter(|entry| {
            let date = extract_date(&entry.created_at);
            if let Some(start) = start.as_deref() {
                if date.as_str() < start {
                    return false;
                }
            }
            if let Some(end) = end.as_deref() {
                if date.as_str() > end {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect()
}

pub fn insights_from_entries(entries: &[CorpusSourceEntry]) -> CorpusInsights {
    let mut state = CorpusLearningState::default();
    state.ingest_entries(entries);
    state.last_refreshed_at = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    enrich_insights_with_entries(state.to_insights(), entries)
}

pub fn archives_for_entries(
    entries: &[CorpusSourceEntry],
    daily_limit: usize,
    weekly_limit: usize,
) -> ArchiveSearchResults {
    ArchiveSearchResults {
        daily: build_archives(entries, ArchivePeriod::Day, daily_limit),
        weekly: build_archives(entries, ArchivePeriod::Week, weekly_limit),
    }
}

fn display_text(entry: &CorpusSourceEntry) -> String {
    entry
        .corrected_text
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or(entry.raw_text.trim())
        .to_string()
}

fn extract_date(timestamp: &str) -> String {
    timestamp
        .split('T')
        .next()
        .or_else(|| timestamp.split(' ').next())
        .unwrap_or(timestamp)
        .to_string()
}

fn normalize_filter_date(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(ToString::to_string)
}

fn detect_language(existing: Option<&str>, text: &str) -> String {
    if let Some(language) = existing.map(str::trim).filter(|value| !value.is_empty()) {
        return normalize_language_code(language);
    }

    match detect(text).map(|info| info.lang()) {
        Some(Lang::Eng) => "en".to_string(),
        Some(Lang::Cmn) => "zh".to_string(),
        Some(Lang::Jpn) => "ja".to_string(),
        Some(Lang::Kor) => "ko".to_string(),
        Some(_) if contains_cjk(text) => "zh".to_string(),
        Some(_) => "other".to_string(),
        None if contains_cjk(text) => "zh".to_string(),
        None => "other".to_string(),
    }
}

fn normalize_language_code(language: &str) -> String {
    let lowered = language.trim().to_ascii_lowercase();
    if lowered.starts_with("zh") {
        "zh".to_string()
    } else if lowered.starts_with("en") {
        "en".to_string()
    } else if lowered.starts_with("ja") {
        "ja".to_string()
    } else if lowered.starts_with("ko") {
        "ko".to_string()
    } else {
        lowered
    }
}

pub(crate) fn tokenize_text(text: &str, language: &str) -> Vec<String> {
    let raw_tokens = if language == "zh" || contains_cjk(text) {
        JIEBA.cut(text, false)
    } else {
        text.split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '-')
            .filter(|token| !token.is_empty())
            .collect()
    };

    raw_tokens.into_iter().filter_map(normalize_term).collect()
}

fn extract_keywords(text: &str) -> Vec<String> {
    let mut weighted = HashMap::<String, f64>::new();
    for keyword in TFIDF.extract_keywords(&JIEBA, text, 8, vec![]) {
        if let Some(term) = normalize_term(&keyword.keyword) {
            *weighted.entry(term).or_default() += keyword.weight.max(1.0);
        }
    }
    for keyword in TEXTRANK.extract_keywords(&JIEBA, text, 8, vec![]) {
        if let Some(term) = normalize_term(&keyword.keyword) {
            *weighted.entry(term).or_default() += keyword.weight.max(1.0);
        }
    }

    let mut ranked = weighted.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    ranked.into_iter().map(|(term, _)| term).take(8).collect()
}

fn merge_terms(tokens: Vec<String>, keywords: Vec<String>) -> Vec<String> {
    let mut merged = tokens;
    for keyword in keywords {
        merged.push(keyword.clone());
        merged.push(keyword);
    }
    merged
}

fn normalize_term(token: &str) -> Option<String> {
    let trimmed = token
        .trim()
        .trim_matches(|ch: char| {
            ch.is_ascii_punctuation() || "，。！？；：、“”‘’（）()【】《》<>·…—-".contains(ch)
        })
        .trim();

    if trimmed.is_empty() {
        return None;
    }

    let normalized = if trimmed.is_ascii() {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    };

    if normalized.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }

    let char_len = normalized.chars().count();
    if normalized.is_ascii() && char_len < 2 {
        return None;
    }
    if contains_cjk(&normalized) && char_len < 2 {
        return None;
    }

    if normalized.is_ascii() && EN_STOP_WORDS.contains(normalized.as_str()) {
        return None;
    }
    if contains_cjk(&normalized) && ZH_STOP_WORDS.contains(normalized.as_str()) {
        return None;
    }

    Some(normalized)
}

fn contains_cjk(text: &str) -> bool {
    text.chars().any(|ch| {
        ('\u{4E00}'..='\u{9FFF}').contains(&ch)
            || ('\u{3400}'..='\u{4DBF}').contains(&ch)
            || ('\u{3040}'..='\u{30FF}').contains(&ch)
            || ('\u{AC00}'..='\u{D7AF}').contains(&ch)
    })
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut current = String::new();

    for ch in text.chars() {
        current.push(ch);
        if matches!(ch, '。' | '！' | '？' | '.' | '!' | '?' | '\n' | ';' | '；') {
            let sentence = current.trim();
            if !sentence.is_empty() {
                sentences.push(sentence.to_string());
            }
            current.clear();
        }
    }

    let tail = current.trim();
    if !tail.is_empty() {
        sentences.push(tail.to_string());
    }

    sentences
        .into_iter()
        .filter(|sentence| sentence.chars().count() >= 4)
        .collect()
}

fn extract_marked_sentences(sentences: &[String], markers: &[&str]) -> Vec<String> {
    sentences
        .iter()
        .filter(|sentence| {
            let lowered = sentence.to_ascii_lowercase();
            markers
                .iter()
                .any(|marker| sentence.contains(marker) || lowered.contains(marker))
        })
        .cloned()
        .collect()
}

fn classify_patterns(text: &str, sentences: &[String]) -> Vec<&'static str> {
    let mut labels = Vec::new();
    if contains_marker(text, ENGINEERING_MARKERS) {
        labels.push("工程排查");
    }
    if contains_marker(text, PRODUCT_MARKERS) {
        labels.push("产品规划");
    }
    if contains_marker(text, QA_MARKERS) {
        labels.push("测试验证");
    }
    if contains_marker(text, RESEARCH_MARKERS) {
        labels.push("研究分析");
    }
    if !extract_marked_sentences(sentences, TODO_MARKERS).is_empty() {
        labels.push("行动导向");
    }
    if sentences
        .iter()
        .any(|sentence| sentence.contains('？') || sentence.contains('?'))
    {
        labels.push("问答探索");
    }
    if !extract_marked_sentences(sentences, INSPIRATION_MARKERS).is_empty() {
        labels.push("灵感发散");
    }

    if labels.is_empty() {
        labels.push("日常表达");
    }

    labels
}

fn contains_marker(text: &str, markers: &[&str]) -> bool {
    let lowered = text.to_ascii_lowercase();
    markers
        .iter()
        .any(|marker| text.contains(marker) || lowered.contains(marker))
}

fn top_terms_from_entry(terms: &[String]) -> Vec<String> {
    let mut counts = HashMap::<String, u32>::new();
    for term in terms {
        increment_map(&mut counts, term, 1);
    }
    let mut ranked = counts.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().map(|(term, _)| term).take(6).collect()
}

fn cooccurrence_pairs(terms: &[String]) -> Vec<String> {
    let mut unique = terms.to_vec();
    unique.sort();
    unique.dedup();
    let mut pairs = Vec::new();
    for idx in 0..unique.len() {
        for next in idx + 1..unique.len() {
            pairs.push(format!("{}||{}", unique[idx], unique[next]));
        }
    }
    pairs
}

fn increment_map(map: &mut HashMap<String, u32>, key: impl AsRef<str>, amount: u32) {
    *map.entry(key.as_ref().to_string()).or_default() += amount;
}

fn append_candidates(target: &mut Vec<String>, items: &[String], limit: usize) {
    for item in items {
        if target.len() >= limit {
            break;
        }
        if !target.iter().any(|existing| existing == item) {
            target.push(item.clone());
        }
    }
}

fn top_term_counts(map: &HashMap<String, u32>, limit: usize) -> Vec<TermCount> {
    let mut ranked = map
        .iter()
        .map(|(term, count)| TermCount {
            term: term.clone(),
            count: *count,
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.term.cmp(&b.term)));
    ranked.into_iter().take(limit).collect()
}

fn top_language_counts(map: &HashMap<String, u32>) -> Vec<LanguageCount> {
    let mut ranked = map
        .iter()
        .map(|(language, count)| LanguageCount {
            language: language.clone(),
            count: *count,
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.language.cmp(&b.language))
    });
    ranked
}

fn build_topic_clusters(
    term_counts: &HashMap<String, u32>,
    cooccurrence_counts: &HashMap<String, u32>,
    sample_sentences: &[String],
    limit: usize,
) -> Vec<TopicCluster> {
    let seed_terms = top_term_counts(term_counts, limit + 4);
    let mut clusters = Vec::new();

    for seed in seed_terms.into_iter().take(limit) {
        let mut related = cooccurrence_counts
            .iter()
            .filter_map(|(pair, score)| {
                let (left, right) = pair.split_once("||")?;
                if left == seed.term {
                    Some((right.to_string(), *score))
                } else if right == seed.term {
                    Some((left.to_string(), *score))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        related.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let mut keywords = vec![seed.term.clone()];
        keywords.extend(related.iter().take(3).map(|(term, _)| term.clone()));

        let label = keywords.join(" · ");
        let score = seed.count + related.iter().take(3).map(|(_, value)| *value).sum::<u32>();
        let examples = sample_sentences
            .iter()
            .filter(|sentence| keywords.iter().any(|term| sentence.contains(term)))
            .take(2)
            .cloned()
            .collect::<Vec<_>>();

        clusters.push(TopicCluster {
            label,
            score,
            keywords,
            sample_texts: examples,
        });
    }

    clusters
}

fn build_daily_summary(date: &str, day: &DailyAccumulator) -> DailyCorpusSummary {
    let term_counts = top_term_counts(&day.term_counts, 8);
    let topic_clusters = build_topic_clusters(
        &day.term_counts,
        &day.cooccurrence_counts,
        &day.key_point_candidates,
        3,
    );
    let key_points = rank_sentences(&day.key_point_candidates, &day.term_counts, 3);
    let todo_items = rank_sentences(&day.todo_candidates, &day.term_counts, 3);
    let inspiration_cards = rank_sentences(&day.inspiration_candidates, &day.term_counts, 3);

    DailyCorpusSummary {
        date: date.to_string(),
        entry_count: day.entry_count,
        top_terms: term_counts,
        top_topics: topic_clusters,
        key_points,
        todo_items,
        inspiration_cards,
        language_breakdown: top_language_counts(&day.language_counts),
    }
}

fn rank_sentences(
    sentences: &[String],
    term_counts: &HashMap<String, u32>,
    limit: usize,
) -> Vec<String> {
    let mut scored = sentences
        .iter()
        .map(|sentence| {
            let score = tokenize_text(sentence, "zh")
                .into_iter()
                .map(|term| term_counts.get(&term).copied().unwrap_or_default())
                .sum::<u32>()
                + if sentence.contains('？') || sentence.contains('?') {
                    2
                } else {
                    0
                };
            (sentence.clone(), score)
        })
        .collect::<Vec<_>>();

    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.len().cmp(&b.0.len())));
    scored
        .into_iter()
        .map(|(sentence, _)| sentence)
        .filter(|sentence| !sentence.trim().is_empty())
        .take(limit)
        .collect()
}

fn collect_recent_sentences(day_buckets: &BTreeMap<String, DailyAccumulator>) -> Vec<String> {
    day_buckets
        .iter()
        .rev()
        .take(7)
        .flat_map(|(_, bucket)| bucket.key_point_candidates.iter().take(8).cloned())
        .collect()
}

fn build_thought_patterns(map: &HashMap<String, u32>) -> Vec<WeightedLabel> {
    let mut ranked = map
        .iter()
        .map(|(label, score)| WeightedLabel {
            label: label.clone(),
            score: *score,
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    ranked.into_iter().take(5).collect()
}

fn build_semantic_preferences(
    language_counts: &HashMap<String, u32>,
    app_counts: &HashMap<String, u32>,
    thought_pattern_counts: &HashMap<String, u32>,
) -> Vec<WeightedLabel> {
    let mut preferences = Vec::new();

    if language_counts.get("zh").copied().unwrap_or_default() > 0
        && language_counts.get("en").copied().unwrap_or_default() > 0
    {
        preferences.push(WeightedLabel {
            label: "经常中英混合表达".to_string(),
            score: language_counts.get("en").copied().unwrap_or_default(),
        });
    }

    if let Some(code_count) = app_counts.get("code").copied() {
        preferences.push(WeightedLabel {
            label: "常在代码场景中口述需求".to_string(),
            score: code_count,
        });
    }
    if let Some(chat_count) = app_counts.get("chat").copied() {
        preferences.push(WeightedLabel {
            label: "常把语音当作即时沟通输入".to_string(),
            score: chat_count,
        });
    }
    if let Some(action_count) = thought_pattern_counts.get("行动导向").copied() {
        preferences.push(WeightedLabel {
            label: "偏好把语音整理为行动项".to_string(),
            score: action_count,
        });
    }
    if let Some(research_count) = thought_pattern_counts.get("研究分析").copied() {
        preferences.push(WeightedLabel {
            label: "经常使用分析 / 对比型表达".to_string(),
            score: research_count,
        });
    }

    preferences.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    preferences.into_iter().take(5).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchivePeriod {
    Day,
    Week,
}

#[derive(Debug, Default)]
struct ArchiveAccumulator {
    entry_count: usize,
    total_characters: usize,
    language_counts: HashMap<String, u32>,
    app_names: HashSet<String>,
    lines: Vec<String>,
}

fn build_archives(
    entries: &[CorpusSourceEntry],
    period: ArchivePeriod,
    limit: usize,
) -> Vec<CorpusArchive> {
    let mut buckets = BTreeMap::<String, ArchiveAccumulator>::new();

    for entry in entries {
        let text = entry.raw_text.trim().to_owned();
        if text.trim().is_empty() {
            continue;
        }

        let date = extract_date(&entry.created_at);
        let language = detect_language(entry.language.as_deref(), &text);
        let key = match period {
            ArchivePeriod::Day => date.clone(),
            ArchivePeriod::Week => week_key(&date),
        };

        let bucket = buckets.entry(key).or_default();
        bucket.entry_count += 1;
        bucket.total_characters += text.chars().filter(|ch| !ch.is_whitespace()).count();
        increment_map(&mut bucket.language_counts, &language, 1);
        if !entry.app_name.trim().is_empty() {
            bucket.app_names.insert(entry.app_name.trim().to_string());
        }
        bucket.lines.push(format_archive_line(entry, text.as_str()));
    }

    buckets
        .into_iter()
        .rev()
        .take(limit)
        .map(|(key, bucket)| CorpusArchive {
            label: key.clone(),
            key,
            period: match period {
                ArchivePeriod::Day => "day".to_string(),
                ArchivePeriod::Week => "week".to_string(),
            },
            entry_count: bucket.entry_count,
            total_characters: bucket.total_characters,
            language_breakdown: top_language_counts(&bucket.language_counts),
            source_apps: sorted_strings(bucket.app_names),
            full_text: bucket.lines.join("\n\n"),
        })
        .collect()
}

fn build_vocabulary_progress(
    entries: &[CorpusSourceEntry],
    limit: usize,
) -> Vec<VocabularyProgressPoint> {
    #[derive(Default)]
    struct ProgressAccumulator {
        entry_count: usize,
        total_tokens: usize,
        total_characters: usize,
        unique_terms: HashSet<String>,
    }

    let mut buckets = BTreeMap::<String, ProgressAccumulator>::new();

    for entry in entries {
        let text = entry.raw_text.trim().to_owned();
        if text.trim().is_empty() {
            continue;
        }

        let date = extract_date(&entry.created_at);
        let language = detect_language(entry.language.as_deref(), &text);
        let tokens = tokenize_text(&text, &language);
        let bucket = buckets.entry(date).or_default();
        bucket.entry_count += 1;
        bucket.total_tokens += tokens.len();
        bucket.total_characters += text.chars().filter(|ch| !ch.is_whitespace()).count();
        for token in tokens {
            bucket.unique_terms.insert(token);
        }
    }

    buckets
        .into_iter()
        .rev()
        .take(limit)
        .map(|(label, bucket)| {
            let unique_terms = bucket.unique_terms.len();
            let total_tokens = bucket.total_tokens;
            let lexical_diversity = if total_tokens == 0 {
                0.0
            } else {
                unique_terms as f64 / total_tokens as f64
            };
            let average_entry_characters = if bucket.entry_count == 0 {
                0.0
            } else {
                bucket.total_characters as f64 / bucket.entry_count as f64
            };
            VocabularyProgressPoint {
                label,
                entry_count: bucket.entry_count,
                total_tokens,
                unique_terms,
                lexical_diversity: (lexical_diversity * 1000.0).round() / 1000.0,
                average_entry_characters: (average_entry_characters * 10.0).round() / 10.0,
            }
        })
        .collect()
}

fn week_key(date: &str) -> String {
    if let Ok(parsed) = NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        let iso = parsed.iso_week();
        format!("{}-W{:02}", iso.year(), iso.week())
    } else {
        date.to_string()
    }
}

fn format_archive_line(entry: &CorpusSourceEntry, text: &str) -> String {
    let time = extract_time(&entry.created_at);
    let app = entry.app_name.trim();
    match (time.is_empty(), app.is_empty()) {
        (false, false) => format!("[{}] {}: {}", time, app, text),
        (false, true) => format!("[{}] {}", time, text),
        (true, false) => format!("{}: {}", app, text),
        (true, true) => text.to_string(),
    }
}

fn extract_time(timestamp: &str) -> String {
    let time_part = timestamp
        .split('T')
        .nth(1)
        .or_else(|| timestamp.split(' ').nth(1))
        .unwrap_or("");

    time_part.chars().take(5).collect()
}

fn sorted_strings(items: HashSet<String>) -> Vec<String> {
    let mut values = items.into_iter().collect::<Vec<_>>();
    values.sort();
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn sample_entries() -> Vec<CorpusSourceEntry> {
        vec![
            CorpusSourceEntry { id: 1, created_at: "2026-05-08T09:00:00".into(), app_name: "Codex".into(), app_type: "code".into(), raw_text: "帮我排查登录接口超时的问题，重点看看 token 刷新和重试策略。".into(), polished_text: "帮我排查登录接口超时的问题，重点看看 token 刷新和重试策略。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 2, created_at: "2026-05-08T10:00:00".into(), app_name: "Codex".into(), app_type: "code".into(), raw_text: "Please compare Volcengine Standard and Local Whisper for latency and stability.".into(), polished_text: "Please compare Volcengine Standard and Local Whisper for latency and stability.".into(), corrected_text: None, language: Some("en".into()) },
            CorpusSourceEntry { id: 3, created_at: "2026-05-08T11:00:00".into(), app_name: "Notepad".into(), app_type: "document".into(), raw_text: "今天有个灵感，可以把儿童作业批改软件拆成老师端和家长端。".into(), polished_text: "今天有个灵感，可以把儿童作业批改软件拆成老师端和家长端。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 4, created_at: "2026-05-08T13:00:00".into(), app_name: "Notepad".into(), app_type: "document".into(), raw_text: "记得补一份回归测试清单，覆盖右 Alt、弹窗问答和 Prompt 生成。".into(), polished_text: "记得补一份回归测试清单，覆盖右 Alt、弹窗问答和 Prompt 生成。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 5, created_at: "2026-05-08T15:00:00".into(), app_name: "Browser".into(), app_type: "general".into(), raw_text: "我想调研一下 prompt 评测库，看看 promptfoo 和 DSPy 哪个更适合。".into(), polished_text: "我想调研一下 prompt 评测库，看看 promptfoo 和 DSPy 哪个更适合。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 6, created_at: "2026-05-09T09:10:00".into(), app_name: "Codex".into(), app_type: "code".into(), raw_text: "弹窗回答我，这段需求还缺什么，最好列出范围和风险。".into(), polished_text: "弹窗回答我，这段需求还缺什么，最好列出范围和风险。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 7, created_at: "2026-05-09T10:30:00".into(), app_name: "Chat".into(), app_type: "chat".into(), raw_text: "明天要和团队确认 STT 方案，顺便讨论成本和准确率。".into(), polished_text: "明天要和团队确认 STT 方案，顺便讨论成本和准确率。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 8, created_at: "2026-05-09T11:10:00".into(), app_name: "Browser".into(), app_type: "general".into(), raw_text: "Could we cluster the user's daily notes into topics and keep everything local?".into(), polished_text: "Could we cluster the user's daily notes into topics and keep everything local?".into(), corrected_text: None, language: Some("en".into()) },
            CorpusSourceEntry { id: 9, created_at: "2026-05-09T12:00:00".into(), app_name: "Notepad".into(), app_type: "document".into(), raw_text: "下一步需要做每日汇总卡片，把要点、待办和灵感分开。".into(), polished_text: "下一步需要做每日汇总卡片，把要点、待办和灵感分开。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 10, created_at: "2026-05-09T13:00:00".into(), app_name: "Codex".into(), app_type: "code".into(), raw_text: "请帮我写一个用于回归测试的 prompt，重点检查自然语言命令误判。".into(), polished_text: "请帮我写一个用于回归测试的 prompt，重点检查自然语言命令误判。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 11, created_at: "2026-05-09T15:00:00".into(), app_name: "Browser".into(), app_type: "general".into(), raw_text: "我们也许可以做一个词云，展示用户最近最常说的主题。".into(), polished_text: "我们也许可以做一个词云，展示用户最近最常说的主题。".into(), corrected_text: None, language: Some("zh".into()) },
            CorpusSourceEntry { id: 12, created_at: "2026-05-09T16:00:00".into(), app_name: "Chat".into(), app_type: "chat".into(), raw_text: "为什么这个弹窗问答没有出现，是事件没触发还是窗口没显示？".into(), polished_text: "为什么这个弹窗问答没有出现，是事件没触发还是窗口没显示？".into(), corrected_text: None, language: Some("zh".into()) },
        ]
    }

    fn synthetic_entries(count: usize) -> Vec<CorpusSourceEntry> {
        (0..count)
            .map(|idx| {
                let day = (idx % 28) + 1;
                let hour = idx % 24;
                let minute = idx % 60;
                let app_name = if idx % 3 == 0 {
                    "Codex.exe"
                } else if idx % 3 == 1 {
                    "Weixin.exe"
                } else {
                    "Chrome.exe"
                };
                let app_type = if idx % 3 == 0 {
                    "code"
                } else if idx % 3 == 1 {
                    "chat"
                } else {
                    "general"
                };
                let language = if idx % 5 == 0 { "en" } else { "zh" };
                let text = if language == "en" {
                    format!(
                        "Need to review the speech history archive and prompt workflow for user {}.",
                        idx
                    )
                } else {
                    format!(
                        "这是第 {} 条测试语料，需要检查历史搜索、归档生成、Prompt 工作流和语音输入稳定性。",
                        idx
                    )
                };

                CorpusSourceEntry {
                    id: idx as i64 + 1,
                    created_at: format!("2026-05-{day:02}T{hour:02}:{minute:02}:00"),
                    app_name: app_name.to_string(),
                    app_type: app_type.to_string(),
                    raw_text: text.clone(),
                    polished_text: text,
                    corrected_text: None,
                    language: Some(language.to_string()),
                }
            })
            .collect()
    }

    #[test]
    fn corpus_insights_extracts_terms_and_daily_summary() {
        let mut state = CorpusLearningState::default();
        state.ingest_entries(&sample_entries());
        let insights = state.to_insights();

        assert!(insights.profile.total_entries >= 12);
        assert!(insights
            .profile
            .frequent_terms
            .iter()
            .any(|term| term.term.contains("prompt")));
        assert!(!insights.profile.topic_clusters.is_empty());
        assert!(!insights.recent_daily_summaries.is_empty());
        assert!(insights
            .recent_daily_summaries
            .iter()
            .any(|summary| !summary.todo_items.is_empty()));
        assert!(insights
            .recent_daily_summaries
            .iter()
            .any(|summary| !summary.inspiration_cards.is_empty()));
    }

    #[test]
    fn incremental_learning_keeps_new_topics_reasonable() {
        let entries = sample_entries();
        let mut state = CorpusLearningState::default();
        state.ingest_entries(&entries[..6]);
        state.last_refreshed_at = "2026-05-09T10:00:00".into();
        let first = state.to_insights();
        state.ingest_entries(&entries[6..]);
        state.last_refreshed_at = "2026-05-09T11:00:00".into();
        let second = state.to_insights();

        assert!(second.profile.total_entries > first.profile.total_entries);
        assert!(second
            .profile
            .thought_patterns
            .iter()
            .any(|pattern| pattern.label == "工程排查" || pattern.label == "研究分析"));
        assert!(second
            .profile
            .semantic_preferences
            .iter()
            .any(|pref| pref.label.contains("本地")
                || pref.label.contains("行动项")
                || pref.label.contains("中英")));
    }

    #[test]
    fn builds_daily_archives_and_vocabulary_progress() {
        let entries = sample_entries();
        let daily = build_archives(&entries, ArchivePeriod::Day, 4);
        let weekly = build_archives(&entries, ArchivePeriod::Week, 4);
        let progress = build_vocabulary_progress(&entries, 7);

        assert!(!daily.is_empty());
        assert!(daily[0].full_text.contains("弹窗回答我"));
        assert!(!weekly.is_empty());
        assert!(!progress.is_empty());
        assert!(progress.iter().any(|point| point.unique_terms > 0));
    }

    #[test]
    fn filters_entries_by_date_range() {
        let entries = sample_entries();
        let filtered = filtered_entries(&entries, Some("2026-05-09"), Some("2026-05-09"));
        assert!(filtered
            .iter()
            .all(|entry| entry.created_at.starts_with("2026-05-09")));
        assert!(filtered.len() < entries.len());
    }

    #[test]
    fn corpus_pipeline_handles_launch_scale_dataset_under_budget() {
        let entries = synthetic_entries(5_000);

        let started = Instant::now();
        let insights = insights_from_entries(&entries);
        let elapsed = started.elapsed();

        assert_eq!(insights.profile.total_entries, 5_000);
        assert!(!insights.recent_daily_archives.is_empty());
        assert!(!insights.recent_weekly_archives.is_empty());
        assert!(
            elapsed.as_secs_f64() < 8.0,
            "corpus analysis took too long: {:?}",
            elapsed
        );
    }
}
