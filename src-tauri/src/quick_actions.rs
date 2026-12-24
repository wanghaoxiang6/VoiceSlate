use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickActionKind {
    Dictation,
    Translate,
    Prompt,
    Ask,
    Screenshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickActionSpec {
    pub kind: QuickActionKind,
    pub prompt_mode: Option<String>,
    pub target_lang: Option<String>,
}

impl QuickActionSpec {
    pub fn dictation() -> Self {
        Self {
            kind: QuickActionKind::Dictation,
            prompt_mode: None,
            target_lang: None,
        }
    }

    pub fn translate(target_lang: Option<String>) -> Self {
        Self {
            kind: QuickActionKind::Translate,
            prompt_mode: None,
            target_lang,
        }
    }

    pub fn prompt(prompt_mode: Option<String>) -> Self {
        Self {
            kind: QuickActionKind::Prompt,
            prompt_mode,
            target_lang: None,
        }
    }

    pub fn ask() -> Self {
        Self {
            kind: QuickActionKind::Ask,
            prompt_mode: Some("ask".to_string()),
            target_lang: None,
        }
    }

    pub fn screenshot() -> Self {
        Self {
            kind: QuickActionKind::Screenshot,
            prompt_mode: None,
            target_lang: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedQuickCommand {
    pub spec: QuickActionSpec,
    pub text: String,
}

pub fn parse_text_command(input: &str) -> Option<ParsedQuickCommand> {
    let normalized = input.trim();
    if normalized.is_empty() || looks_like_generated_request_block(normalized) {
        return None;
    }

    parse_translate_command(normalized)
        .or_else(|| parse_prompt_command(normalized))
        .or_else(|| parse_ask_command(normalized))
        .or_else(|| parse_screenshot_command(normalized))
}

fn parse_translate_command(input: &str) -> Option<ParsedQuickCommand> {
    let lowered = input.trim().to_lowercase();
    let command_like = starts_with_any(
        &lowered,
        &[
            "translate",
            "please translate",
            "把",
            "请把",
            "帮我把",
            "翻译",
            "请翻译",
            "帮我翻译",
            "将",
            "请将",
        ],
    ) && has_translate_verb(&lowered);

    if !command_like {
        return None;
    }

    let target_lang = detect_target_lang(input);
    let text = extract_payload_after_markers(
        input,
        &[
            "：",
            ":",
            "翻译成英文",
            "翻译成英语",
            "翻译为英文",
            "翻译为英语",
            "翻成英文",
            "翻成英语",
            "译成英文",
            "译成英语",
            "translate into english",
            "translate to english",
            "translate",
        ],
    );

    Some(ParsedQuickCommand {
        spec: QuickActionSpec::translate(target_lang),
        text,
    })
}

fn parse_prompt_command(input: &str) -> Option<ParsedQuickCommand> {
    let lowered = input.trim().to_lowercase();
    if contains_any(
        &lowered,
        &[
            "不需要生成 prompt",
            "不需要生成prompt",
            "不用生成 prompt",
            "不用生成prompt",
            "不要生成 prompt",
            "不要生成prompt",
            "不是要生成 prompt",
            "不是要生成prompt",
        ],
    ) {
        return None;
    }

    let command_like =
        contains_any(
            &lowered,
            &[
                "生成 prompt",
                "生成prompt",
                "生成一个 prompt",
                "生成一个prompt",
                "生成一段 prompt",
                "生成一段prompt",
                "写一个 prompt",
                "写个 prompt",
                "写一段 prompt",
                "写一个prompt",
                "写个prompt",
                "改写成 prompt",
                "改写成prompt",
                "整理成 prompt",
                "整理成prompt",
                "转换成 prompt",
                "转换成prompt",
                "prompt 生成",
                "prompt生成",
                "generate prompt",
                "write a prompt",
                "turn this into a prompt",
                "convert this into a prompt",
            ],
        ) || ((starts_with_any(
            &lowered,
            &["生成", "写", "改写", "整理", "转换", "帮我把", "请帮我把"],
        ) || contains_any(&lowered, &["帮我写", "请帮我写", "帮我生成", "请生成"]))
            && contains_any(&lowered, &["prompt", "提示词"]));

    if !command_like {
        return None;
    }

    let prompt_mode = if lowered.contains("claude") {
        Some("claude".to_string())
    } else if lowered.contains("codex") {
        Some("codex".to_string())
    } else if contains_any(&lowered, &["structured", "brief", "结构化"]) {
        Some("structured".to_string())
    } else {
        None
    };

    let text = extract_payload_after_markers(
        input,
        &[
            "：",
            ":",
            "请把下面这句话改写成适合直接输入给ai的prompt",
            "把下面这句话改写成适合直接输入给ai的prompt",
            "改写成适合直接输入给ai的prompt",
            "生成 prompt",
            "生成prompt",
            "生成一个 prompt",
            "生成一个prompt",
            "生成一段 prompt",
            "生成一段prompt",
            "写一个 prompt",
            "写个 prompt",
            "写一个prompt",
            "写个prompt",
            "generate prompt",
            "write a prompt",
        ],
    );

    Some(ParsedQuickCommand {
        spec: QuickActionSpec::prompt(prompt_mode),
        text,
    })
}

fn parse_ask_command(input: &str) -> Option<ParsedQuickCommand> {
    let lowered = input.trim().to_lowercase();
    let command_like = starts_with_any(
        &lowered,
        &[
            "弹窗问答",
            "弹窗回答",
            "弹窗回复",
            "弹窗告诉我",
            "用弹窗回答",
            "快速问答",
            "问一个",
            "帮我问",
            "直接问",
            "请回答",
            "回答一个",
            "ask ",
            "quick ask",
        ],
    );

    if !command_like {
        return None;
    }

    let text = extract_payload_after_markers(
        input,
        &[
            "：",
            ":",
            "弹窗问答",
            "弹窗回答",
            "弹窗回复",
            "弹窗告诉我",
            "用弹窗回答",
            "快速问答",
            "问一个",
            "帮我问",
            "直接问",
            "请回答",
            "回答一个",
            "quick ask",
            "ask",
        ],
    );

    Some(ParsedQuickCommand {
        spec: QuickActionSpec::ask(),
        text,
    })
}

fn parse_screenshot_command(input: &str) -> Option<ParsedQuickCommand> {
    let lowered = normalize_standalone_command(input);
    let compact: String = lowered.chars().filter(|ch| !ch.is_whitespace()).collect();

    let command_like = matches!(
        compact.as_str(),
        "帮我截个图"
            | "帮我截图"
            | "请帮我截个图"
            | "请帮我截图"
            | "请截个图"
            | "请截图"
            | "截个图"
            | "截图"
            | "截屏"
            | "截一张图"
            | "截图给我看"
            | "把当前页面截下来"
    ) || matches!(
        lowered.as_str(),
        "screenshot" | "take a screenshot" | "capture the screen" | "capture screen"
    );

    if !command_like {
        return None;
    }

    Some(ParsedQuickCommand {
        spec: QuickActionSpec::screenshot(),
        text: String::new(),
    })
}

fn extract_payload_after_markers(input: &str, markers: &[&str]) -> String {
    let trimmed = input.trim();

    if let Some(quoted) = extract_last_quoted(trimmed) {
        return quoted;
    }

    for marker in markers {
        if let Some((_, rest)) = split_once_case_insensitive(trimmed, marker) {
            let cleaned = clean_command_remainder(rest);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }

    clean_command_remainder(trimmed)
}

fn looks_like_generated_request_block(input: &str) -> bool {
    let lowered = input.trim_start().to_lowercase();
    lowered.starts_with("request type:")
        || (lowered.contains("request type:")
            && lowered.contains("task:")
            && (lowered.contains("context:") || lowered.contains("scope:")))
}

fn extract_last_quoted(input: &str) -> Option<String> {
    let quote_pairs = [
        ('“', '”'),
        ('「', '」'),
        ('『', '』'),
        ('"', '"'),
        ('\'', '\''),
    ];
    for (open, close) in quote_pairs {
        let start = input.rfind(open)?;
        let after_start = &input[start + open.len_utf8()..];
        let end = after_start.find(close)?;
        let quoted = after_start[..end].trim();
        if !quoted.is_empty() {
            return Some(quoted.to_string());
        }
    }
    None
}

fn split_once_case_insensitive<'a>(input: &'a str, marker: &str) -> Option<(&'a str, &'a str)> {
    let lowered = input.to_lowercase();
    let marker_lower = marker.to_lowercase();
    let index = lowered.find(&marker_lower)?;
    let rest_index = index + marker.len();
    Some((&input[..index], &input[rest_index..]))
}

fn clean_command_remainder(input: &str) -> String {
    input
        .trim()
        .trim_start_matches(|c: char| {
            ['：', ':', '，', ',', '。', '.', '；', ';', ' '].contains(&c)
        })
        .trim()
        .to_string()
}

fn detect_target_lang(input: &str) -> Option<String> {
    let lowered = input.to_lowercase();
    let mappings: &[(&[&str], &str)] = &[
        (&["英文", "英语", "english"], "en"),
        (&["中文", "简体中文", "汉语", "chinese"], "zh"),
        (&["日语", "日文", "japanese"], "ja"),
        (&["韩语", "韩文", "korean"], "ko"),
        (&["法语", "french"], "fr"),
        (&["德语", "german"], "de"),
        (&["西班牙语", "spanish"], "es"),
    ];

    for (keywords, code) in mappings {
        if keywords.iter().any(|keyword| lowered.contains(keyword)) {
            return Some(code.to_string());
        }
    }

    None
}

fn has_translate_verb(input: &str) -> bool {
    contains_any(input, &["翻译", "translate", "翻成", "译为"])
        || contains_standalone_translate_suffix(input, "译成")
        || contains_standalone_translate_suffix(input, "译为")
}

fn contains_standalone_translate_suffix(input: &str, suffix: &str) -> bool {
    let mut start = 0;
    while let Some(relative_index) = input[start..].find(suffix) {
        let index = start + relative_index;
        if !input[..index].ends_with('编') {
            return true;
        }
        start = index + suffix.len();
    }
    false
}

fn normalize_standalone_command(input: &str) -> String {
    input
        .trim()
        .to_lowercase()
        .trim_end_matches(|c: char| {
            matches!(
                c,
                '。' | '．'
                    | '.'
                    | '!'
                    | '！'
                    | '?'
                    | '？'
                    | ','
                    | '，'
                    | ';'
                    | '；'
                    | ':'
                    | '：'
                    | '、'
                    | '~'
                    | '～'
            )
        })
        .trim()
        .to_string()
}

fn starts_with_any(input: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| input.starts_with(prefix))
}

fn contains_any(input: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| input.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_translate_command() {
        let parsed = parse_text_command("把这句话翻译成英文：今天下午三点开会").unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Translate);
        assert_eq!(parsed.spec.target_lang.as_deref(), Some("en"));
        assert_eq!(parsed.text, "今天下午三点开会");
    }

    #[test]
    fn parses_translate_without_colon() {
        let parsed = parse_text_command("把下面这段话翻译成英文。明天的天气是什么样的？").unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Translate);
        assert_eq!(parsed.spec.target_lang.as_deref(), Some("en"));
        assert_eq!(parsed.text, "明天的天气是什么样的？");
    }

    #[test]
    fn does_not_treat_compile_into_prompt_as_translate() {
        let parsed =
            parse_text_command("帮我把这段话编译成 prompt：给 Codex 一份排查登录失败的提示词")
                .unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Prompt);
        assert_eq!(parsed.text, "给 Codex 一份排查登录失败的提示词");
    }

    #[test]
    fn still_parses_translate_when_prompt_is_payload() {
        let parsed =
            parse_text_command("帮我把这段 prompt 翻译成英文：修复设置页热键冲突").unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Translate);
        assert_eq!(parsed.spec.target_lang.as_deref(), Some("en"));
        assert_eq!(parsed.text, "修复设置页热键冲突");
    }

    #[test]
    fn parses_prompt_command() {
        let parsed = parse_text_command("生成 Codex prompt：修复登录接口超时问题").unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Prompt);
        assert_eq!(parsed.spec.prompt_mode.as_deref(), Some("codex"));
        assert_eq!(parsed.text, "修复登录接口超时问题");
    }

    #[test]
    fn parses_prompt_request_with_quoted_payload() {
        let parsed = parse_text_command(
            "请帮我写一个清晰的prompt，用于向AI提问如何设计儿童作业批改软件。请把下面这句话改写成适合直接输入给AI的prompt：“我想做一个专门批改儿童作业的软件，应该怎么样做？”",
        )
        .unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Prompt);
        assert_eq!(
            parsed.text,
            "我想做一个专门批改儿童作业的软件，应该怎么样做？"
        );
    }

    #[test]
    fn parses_prompt_request_for_next_dialogue_payload() {
        let parsed = parse_text_command(
            "帮我把接下来的对话生成一个 prompt。我想创建一个用于给小学生改作业的软件，应该怎么样做？",
        )
        .unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Prompt);
        assert_eq!(
            parsed.text,
            "我想创建一个用于给小学生改作业的软件，应该怎么样做？"
        );
    }

    #[test]
    fn ignores_generated_request_blocks() {
        assert!(parse_text_command(
            "Request Type: ask\n\nTask: 用户说“但是它还是没有理解到。” 请根据当前上下文分析可能指的是什么内容没有被理解。\nContext: 未提供具体上下文。\nScope: 分析用户指出的“不理解”的问题。"
        )
        .is_none());
    }

    #[test]
    fn does_not_trigger_when_prompt_is_only_discussed() {
        assert!(parse_text_command(
            "我觉得这个 prompt 应该这样生成，但这句话其实不需要生成 prompt"
        )
        .is_none());
    }

    #[test]
    fn parses_ask_command() {
        let parsed = parse_text_command("弹窗问答：为什么这个接口一直 401").unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Ask);
        assert_eq!(parsed.text, "为什么这个接口一直 401");
    }

    #[test]
    fn parses_popup_answer_command() {
        let parsed = parse_text_command("弹窗回答我：这段需求还缺什么").unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Ask);
        assert_eq!(parsed.text, "这段需求还缺什么");
    }

    #[test]
    fn parses_screenshot_command() {
        let parsed = parse_text_command("帮我截个图").unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Screenshot);
        assert!(parsed.text.is_empty());
    }

    #[test]
    fn parses_standalone_screenshot_with_trailing_punctuation() {
        let parsed = parse_text_command("截图。").unwrap();
        assert_eq!(parsed.spec.kind, QuickActionKind::Screenshot);
        assert!(parsed.text.is_empty());
    }

    #[test]
    fn does_not_trigger_screenshot_for_discussion() {
        assert!(parse_text_command("我刚才说的是截图这两个字").is_none());
        assert!(parse_text_command("这句话里包含 screenshot 这个词").is_none());
        assert!(parse_text_command("我刚才截图了，但现在不用再执行截图").is_none());
    }

    #[test]
    fn does_not_trigger_screenshot_for_bug_report() {
        assert!(parse_text_command("截图的位置也不对，比如说我选的是 B，结果出来的是 A").is_none());
    }
}
