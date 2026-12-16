use serde_json::Value;

/// Returns true when the target model or active thinking/reasoning setting
/// rejects or breaks on an explicit `temperature` parameter (HTTP 400 guard).
pub fn should_omit_temperature(model_name: &str, thinking_level: Option<&str>) -> bool {
    let model = model_name.trim().to_ascii_lowercase();
    let thinking_active = thinking_level
        .map(|s| s.trim().to_ascii_lowercase())
        .map(|s| matches!(s.as_str(), "low" | "medium" | "high" | "max"))
        .unwrap_or(false);

    if thinking_active {
        return true;
    }

    // OpenAI reasoning & GPT-5/6 families
    let is_openai_reasoning = model.starts_with("o1")
        || model.starts_with("o3")
        || model.starts_with("o4")
        || model.contains("/o1")
        || model.contains("/o3")
        || model.contains("/o4")
        || model.contains("gpt-5")
        || model.contains("gpt-6");

    // DeepSeek R1 / reasoner
    let is_deepseek_reasoner =
        model.contains("deepseek-reasoner") || model.contains("deepseek-r1") || model.ends_with("-r1");

    // Kimi reasoning / K2.5 strict sampling models
    let is_kimi_restricted = model.contains("kimi-k2") || model.contains("kimi-thinking");

    // Claude 4.7+ / 5+ adaptive thinking models
    let is_claude_restricted = model.contains("claude-4-7")
        || model.contains("claude-4.7")
        || model.contains("claude-opus-4-7")
        || model.contains("claude-sonnet-4-7")
        || model.contains("claude-5");

    // Gemini 3 / 4 reasoning defaults
    let is_gemini_restricted = model.contains("gemini-3") || model.contains("gemini-4");

    is_openai_reasoning
        || is_deepseek_reasoner
        || is_kimi_restricted
        || is_claude_restricted
        || is_gemini_restricted
}

/// Unified sampling parameter resolver:
/// Returns `None` when `temperature` must be omitted to avoid HTTP 400 errors;
/// otherwise resolves the optimal `temperature` by `(model_family, assistant_mode, explicit_temp)`.
pub fn resolve_sampling_params(
    model_name: &str,
    assistant_mode: Option<&str>,
    explicit_temp: Option<f32>,
    thinking_level: Option<&str>,
) -> Option<f32> {
    if should_omit_temperature(model_name, thinking_level) {
        return None;
    }

    if let Some(temp) = explicit_temp {
        return Some(temp.clamp(0.0, 2.0));
    }

    let model = model_name.trim().to_ascii_lowercase();
    let is_deepseek = model.contains("deepseek");
    let mode = assistant_mode
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "chat".to_string());

    let resolved = match mode.as_str() {
        "work" | "code" => {
            if is_deepseek {
                0.0
            } else {
                0.15
            }
        }
        "study" => {
            if is_deepseek {
                1.2
            } else {
                0.8
            }
        }
        _ => {
            if is_deepseek {
                1.0
            } else {
                0.6
            }
        }
    };

    Some(resolved)
}

/// Applies unified sampling, reasoning_effort, and max_tokens onto an OpenAI-compatible JSON payload.
/// Never sends `top_p` alongside `temperature`.
pub fn apply_openai_sampling_params(
    payload: &mut Value,
    model_name: &str,
    assistant_mode: Option<&str>,
    explicit_temp: Option<f32>,
    thinking_level: Option<&str>,
    max_output_tokens: Option<u32>,
) {
    let Some(obj) = payload.as_object_mut() else {
        return;
    };

    obj.remove("top_p");
    if let Some(temp) = resolve_sampling_params(model_name, assistant_mode, explicit_temp, thinking_level) {
        if let Some(num) = serde_json::Number::from_f64(f64::from(temp)) {
            obj.insert("temperature".to_string(), Value::Number(num));
        }
    } else {
        obj.remove("temperature");
    }

    if let Some(level) = thinking_level.map(str::trim) {
        let low = level.to_ascii_lowercase();
        if matches!(low.as_str(), "low" | "medium" | "high") {
            obj.insert("reasoning_effort".to_string(), Value::String(low));
        }
    }

    if let Some(max_tok) = max_output_tokens {
        if max_tok > 0 {
            obj.insert(
                "max_tokens".to_string(),
                Value::Number(serde_json::Number::from(max_tok)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omits_temperature_for_reasoning_and_restricted_models() {
        assert!(should_omit_temperature("o3-mini", None));
        assert!(should_omit_temperature("gpt-5.2", None));
        assert!(should_omit_temperature("deepseek-reasoner", None));
        assert!(should_omit_temperature("claude-opus-4-7", None));
        assert!(should_omit_temperature("gemini-3-pro", None));
        assert!(should_omit_temperature("gpt-4o", Some("high")));
        assert_eq!(resolve_sampling_params("deepseek-reasoner", Some("code"), None, None), None);
    }

    #[test]
    fn resolves_mode_by_model_family_temperature() {
        assert_eq!(resolve_sampling_params("deepseek-chat", Some("code"), None, None), Some(0.0));
        assert_eq!(resolve_sampling_params("deepseek-chat", Some("chat"), None, None), Some(1.0));
        assert_eq!(resolve_sampling_params("deepseek-chat", Some("study"), None, None), Some(1.2));
        assert_eq!(resolve_sampling_params("gpt-4o", Some("code"), None, None), Some(0.15));
        assert_eq!(resolve_sampling_params("gpt-4o", Some("chat"), None, None), Some(0.6));
        assert_eq!(resolve_sampling_params("gpt-4o", Some("study"), None, None), Some(0.8));
        assert_eq!(resolve_sampling_params("gpt-4o", Some("code"), Some(0.3), None), Some(0.3));
    }

    #[test]
    fn payload_omits_temperature_and_top_p_when_needed() {
        let mut payload = serde_json::json!({
            "model": "gpt-5",
            "messages": [],
            "top_p": 0.9,
            "temperature": 0.7
        });
        apply_openai_sampling_params(&mut payload, "gpt-5", Some("code"), None, Some("medium"), Some(4096));
        assert!(payload.get("temperature").is_none());
        assert!(payload.get("top_p").is_none());
        assert_eq!(payload.get("reasoning_effort").and_then(|v| v.as_str()), Some("medium"));
        assert_eq!(payload.get("max_tokens").and_then(|v| v.as_u64()), Some(4096));
    }
}
