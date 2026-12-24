use anyhow::Result;
use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::Client;

use super::{prompt, ChunkCallback, LlmConfig, LlmProvider, PolishRequest, PolishResponse};

// 普通听写保留数字、混合语言中的英文专名和否定词。允许增加标点与列表序号。
fn loses_dictation_detail(raw: &str, polished: &str) -> bool {
    fn numbers(s: &str) -> Vec<String> {
        let mut nums = Vec::new();
        let mut current = String::new();
        let mut chars = s.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch.is_ascii_digit() {
                current.push(ch);
            } else if matches!(ch, '.' | '．' | ':' | '：')
                && !current.is_empty()
                && chars.peek().is_some_and(|c| c.is_ascii_digit())
            {
                current.push(if matches!(ch, ':' | '：') { ':' } else { '.' });
            } else {
                if !current.is_empty() {
                    nums.push(std::mem::take(&mut current));
                }
                if matches!(ch, '-' | '−') && chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                    current.push('-');
                }
            }
        }
        if !current.is_empty() {
            nums.push(current);
        }
        nums
    }
    let mut result = numbers(polished).into_iter();
    if numbers(raw).iter().any(|n| !result.any(|x| x == *n)) {
        return true;
    }
    if raw.chars().any(|c| ('一'..='鿿').contains(&c)) {
        let words = polished.to_ascii_lowercase();
        for name in raw
            .split(|c: char| !c.is_ascii_alphabetic())
            .filter(|w| w.len() >= 2)
        {
            if !words
                .split(|c: char| !c.is_ascii_alphabetic())
                .any(|w| w.eq_ignore_ascii_case(name))
            {
                return true;
            }
        }
    }
    ["不要", "不允许", "禁止", "不能", "没有", "不可以"]
        .iter()
        .any(|word| raw.matches(*word).count() > polished.matches(*word).count())
}

pub struct OpenAiProvider {
    client: Client,
}

impl Default for OpenAiProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl OpenAiProvider {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }

    pub fn with_client(client: Client) -> Self {
        Self { client }
    }
}

#[async_trait]
impl LlmProvider for OpenAiProvider {
    async fn polish(
        &self,
        config: &LlmConfig,
        req: &PolishRequest,
        on_chunk: Option<&ChunkCallback>,
    ) -> Result<PolishResponse> {
        let has_selected_text = req
            .selected_text
            .as_ref()
            .is_some_and(|s| !s.trim().is_empty());

        let mut system_prompt = prompt::build_system_prompt(
            req.app_type,
            &req.dictionary,
            &req.prompt_mode,
            &req.prompt_role,
            req.translate_enabled,
            &req.target_lang,
            has_selected_text,
            req.memory_context.as_deref(),
        );

        let plain = req.prompt_mode == "direct" && !req.translate_enabled && !has_selected_text;
        if plain {
            system_prompt.push_str("\n听写只校正标点、分段和明显口头重复。保留原句顺序、否定、数字、单位和专名。不要猜测同音词，不补写或回答问题。");
        }
        let mut messages = vec![serde_json::json!({ "role": "system", "content": system_prompt })];
        if let Some(memory_context) = req
            .memory_context
            .as_ref()
            .filter(|value| !value.trim().is_empty())
        {
            messages.push(serde_json::json!({
                "role": "system",
                "content": memory_context
            }));
        }
        if has_selected_text {
            messages.push(serde_json::json!({
                "role": "user",
                "content": format!("<selected_text>\n{}\n</selected_text>", req.selected_text.as_ref().unwrap())
            }));
        }
        messages.push(serde_json::json!({
            "role": "user",
            "content": format!("<transcription>\n{}\n</transcription>", req.raw_text)
        }));

        let mut body = serde_json::json!({
            "model": config.model,
            "messages": messages,
            "max_tokens": config.max_tokens,
            "temperature": config.temperature,
            "stream": on_chunk.is_some()
        });

        // 仅普通听写省去额外思考，保留原有的润色、词典和上下文。
        if req.prompt_mode == "direct"
            && !req.translate_enabled
            && !has_selected_text
            && config.model == "deepseek-v4-flash"
            && matches!(
                config.base_url.trim_end_matches('/'),
                "https://api.deepseek.com" | "https://api.deepseek.com/v1"
            )
        {
            body["thinking"] = serde_json::json!({"type": "disabled"});
        }

        // GLM-4.7/4.5/5 default to thinking mode, but without explicitly enabling it
        // the API may return content in reasoning_content only, leaving content empty.
        // Explicitly enable thinking so both fields are properly populated.
        // Thinking mode also requires temperature >= 0.6 (recommended 1.0).
        if config.model.starts_with("glm-") {
            if let Some(obj) = body.as_object_mut() {
                obj.insert(
                    "thinking".to_string(),
                    serde_json::json!({"type": "enabled"}),
                );
                obj.insert("temperature".to_string(), serde_json::json!(1.0));
                obj.insert("top_p".to_string(), serde_json::json!(0.95));
            }
        }

        let response = self
            .client
            .post(format!("{}/chat/completions", config.base_url))
            .header("Authorization", format!("Bearer {}", config.api_key))
            .header("Content-Type", "application/json")
            .json(&body)
            .timeout(std::time::Duration::from_secs(60))
            .send()
            .await?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            // Truncate at a valid UTF-8 char boundary to avoid panic on multi-byte chars
            let truncate_at = text
                .char_indices()
                .take_while(|&(i, _)| i < 200)
                .last()
                .map(|(i, c)| i + c.len_utf8())
                .unwrap_or(text.len());
            let sanitized = &text[..truncate_at];
            anyhow::bail!("LLM API error {}: {}", status, sanitized);
        }

        // 只给普通听写设置长度保护。翻译、问答和选文改写允许较长的正文。
        let limit = req
            .raw_text
            .chars()
            .count()
            .saturating_mul(3)
            .saturating_add(100);
        let mut text = if let Some(callback) = on_chunk {
            let mut full_text = String::new();
            let mut stream = response.bytes_stream();
            let mut count = 0usize;

            // 先收齐一行再读取文字，避免把分两次传来的汉字拆坏。
            let mut buffer = Vec::<u8>::new();
            'chunks: while let Some(chunk) = stream.next().await {
                let chunk = chunk?;
                buffer.extend_from_slice(&chunk);

                while let Some(line_end) = buffer.iter().position(|&b| b == b'\n') {
                    let line = String::from_utf8(buffer.drain(..=line_end).collect())?;
                    let line = line.trim();
                    let Some(data) = line.strip_prefix("data:").map(str::trim_start) else {
                        continue;
                    };
                    if data == "[DONE]" {
                        break 'chunks;
                    }
                    // 只读取正文，忽略模型的分析过程。
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(content) = v["choices"][0]["delta"]["content"].as_str() {
                            if content.is_empty() {
                                continue;
                            }
                            full_text.push_str(content);
                            if plain {
                                count = count.saturating_add(content.chars().count());
                                if count > limit {
                                    break 'chunks;
                                }
                            } else {
                                callback(content);
                            }
                        }
                    }
                }
            }
            full_text
        } else {
            let v: serde_json::Value = response.json().await?;
            v["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };

        if plain {
            // 先检查整段，再交给预览、回填和历史记录，避免错误内容提前显示。
            if text.trim().is_empty()
                || text.chars().count() > limit
                || loses_dictation_detail(&req.raw_text, &text)
            {
                tracing::warn!("润色结果异常或遗漏关键信息，使用识别原文");
                text = req.raw_text.clone();
            }
            if let Some(callback) = on_chunk {
                callback(&text);
            }
        } else if text.trim().is_empty() {
            anyhow::bail!("未收到有效的回复正文");
        }
        Ok(PolishResponse {
            polished_text: text,
        })
    }

    fn name(&self) -> &str {
        "OpenAI"
    }
}
