//! Extracted SSE stream parsing helpers shared across OpenAI-compatible and Anthropic-compatible gateways.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SseUsageDelta {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    pub cache_read_tokens: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedSseDelta {
    pub text: Option<String>,
    pub finish_reason: Option<String>,
    pub usage: Option<SseUsageDelta>,
    pub done: bool,
}

/// Extracts `data:` payload lines from a raw SSE chunk.
pub fn extract_sse_data_lines(raw_chunk: &str) -> Vec<String> {
    raw_chunk
        .lines()
        .map(str::trim)
        .filter_map(|line| line.strip_prefix("data:").map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect()
}

/// Parses a single SSE `data:` line from OpenAI Chat Completions or Anthropic Messages streaming.
pub fn parse_sse_delta(data_payload: &str) -> Option<ParsedSseDelta> {
    let trimmed = data_payload.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "[DONE]" {
        return Some(ParsedSseDelta {
            done: true,
            ..Default::default()
        });
    }
    let val: Value = serde_json::from_str(trimmed).ok()?;
    let mut out = ParsedSseDelta::default();

    // OpenAI Chat Completions format
    if let Some(choice) = val.get("choices").and_then(|c| c.get(0)) {
        if let Some(delta_text) = choice
            .pointer("/delta/content")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            out.text = Some(delta_text.to_string());
        }
        if let Some(fr) = choice
            .get("finish_reason")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            out.finish_reason = Some(fr.to_string());
        }
    }

    // Anthropic Messages SSE format
    if out.text.is_none() {
        if let Some(delta_text) = val
            .pointer("/delta/text")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            out.text = Some(delta_text.to_string());
        }
    }

    if let Some(usage) = val.get("usage").and_then(|u| u.as_object()) {
        let prompt = usage
            .get("prompt_tokens")
            .or_else(|| usage.get("input_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let completion = usage
            .get("completion_tokens")
            .or_else(|| usage.get("output_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let total = usage
            .get("total_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(prompt + completion);
        let cache_read = usage
            .get("cache_read_input_tokens")
            .or_else(|| {
                usage
                    .get("prompt_tokens_details")
                    .and_then(|v| v.get("cached_tokens"))
            })
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        if prompt > 0 || completion > 0 || total > 0 || cache_read > 0 {
            out.usage = Some(SseUsageDelta {
                prompt_tokens: prompt,
                completion_tokens: completion,
                total_tokens: total,
                cache_read_tokens: cache_read,
            });
        }
    }

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openai_and_anthropic_sse_deltas_with_cache_usage() {
        let openai = parse_sse_delta(
            r#"{"choices":[{"delta":{"content":"hello"},"finish_reason":null}],"usage":{"prompt_tokens":100,"completion_tokens":10,"total_tokens":110,"prompt_tokens_details":{"cached_tokens":80}}}"#,
        )
        .unwrap();
        assert_eq!(openai.text.as_deref(), Some("hello"));
        assert_eq!(openai.usage.unwrap().cache_read_tokens, 80);

        let done = parse_sse_delta("[DONE]").unwrap();
        assert!(done.done);
    }
}
