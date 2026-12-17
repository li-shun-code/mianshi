use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const DEFAULT_MAX_ITERATIONS: u32 = 90;
const MIN_ITERATIONS: u32 = 32;
const MAX_ITERATIONS: u32 = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HermesConfigView {
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub api_key_masked: String,
    pub approvals_mode: String,
    pub max_iterations: u32,
    pub redact_secrets: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HermesConfigPatch {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub approvals_mode: Option<String>,
    pub max_iterations: Option<u32>,
    pub redact_secrets: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HermesExtensionsOverview {
    pub skills: Vec<String>,
    pub memories: Vec<String>,
    pub mcp_servers: Vec<String>,
}

pub fn mask_secret(secret: &str) -> String {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "***".to_string();
    }
    let prefix: String = chars[..4].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}***{suffix}")
}

fn read_env_map(path: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(content) = fs::read_to_string(path) else {
        return map;
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
            if !key.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

fn write_env_map(path: &Path, map: &BTreeMap<String, String>) -> Result<(), String> {
    let mut lines = Vec::with_capacity(map.len() + 1);
    lines.push("# Managed by ls-agent (isolated HERMES_HOME)".to_string());
    for (k, v) in map {
        let escaped = v.replace('"', "\\\"");
        lines.push(format!("{k}=\"{escaped}\""));
    }
    fs::write(path, format!("{}\n", lines.join("\n")))
        .map_err(|e| format!("failed to write .env: {e}"))
}

fn api_key_env_var(provider: &str) -> &'static str {
    match provider.trim().to_ascii_lowercase().as_str() {
        "anthropic" => "ANTHROPIC_API_KEY",
        "openrouter" => "OPENROUTER_API_KEY",
        "google" | "gemini" => "GEMINI_API_KEY",
        _ => "OPENAI_API_KEY",
    }
}

fn parse_simple_yaml(content: &str) -> BTreeMap<String, String> {
    let mut flat = BTreeMap::new();
    let mut current_section = String::new();
    for raw_line in content.lines() {
        let line_no_comment = raw_line.split('#').next().unwrap_or("");
        let trimmed = line_no_comment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = raw_line.chars().take_while(|c| *c == ' ').count();
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            if indent == 0 && val.is_empty() {
                current_section = key.to_string();
            } else if indent == 0 {
                current_section.clear();
                flat.insert(key.to_string(), val.to_string());
            } else if !current_section.is_empty() {
                flat.insert(format!("{current_section}.{key}"), val.to_string());
            }
        }
    }
    flat
}

fn render_config_yaml(cfg: &HermesConfigView) -> String {
    format!(
        "# Managed by ls-agent (isolated HERMES_HOME)\n\
model:\n  provider: \"{}\"\n  default: \"{}\"\n  base_url: \"{}\"\n\
agent:\n  max_iterations: {}\n\
approvals:\n  mode: \"{}\"\n\
security:\n  redact_secrets: {}\n",
        cfg.provider.replace('"', "\\\""),
        cfg.model.replace('"', "\\\""),
        cfg.base_url.replace('"', "\\\""),
        cfg.max_iterations,
        cfg.approvals_mode.replace('"', "\\\""),
        if cfg.redact_secrets { "true" } else { "false" }
    )
}

pub fn load_hermes_config(hermes_home: &Path) -> Result<HermesConfigView, String> {
    fs::create_dir_all(hermes_home)
        .map_err(|e| format!("failed to ensure HERMES_HOME: {e}"))?;
    let yaml_path = hermes_home.join("config.yaml");
    let env_path = hermes_home.join(".env");

    let yaml_map = fs::read_to_string(&yaml_path)
        .map(|raw| parse_simple_yaml(&raw))
        .unwrap_or_default();
    let env_map = read_env_map(&env_path);

    let provider = yaml_map
        .get("model.provider")
        .cloned()
        .unwrap_or_else(|| "openai".to_string());
    let model = yaml_map
        .get("model.default")
        .cloned()
        .unwrap_or_else(|| "deepseek-v4.1-flash".to_string());
    let base_url = yaml_map
        .get("model.base_url")
        .cloned()
        .or_else(|| env_map.get("OPENAI_BASE_URL").cloned())
        .unwrap_or_default();
    let approvals_mode = yaml_map
        .get("approvals.mode")
        .cloned()
        .unwrap_or_else(|| "manual".to_string());
    let max_iterations = yaml_map
        .get("agent.max_iterations")
        .and_then(|v| v.parse::<u32>().ok())
        .map(|n| n.clamp(MIN_ITERATIONS, MAX_ITERATIONS))
        .unwrap_or(DEFAULT_MAX_ITERATIONS);
    let redact_secrets = yaml_map
        .get("security.redact_secrets")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(true);

    let key_var = api_key_env_var(&provider);
    let raw_key = env_map
        .get(key_var)
        .or_else(|| env_map.get("OPENAI_API_KEY"))
        .map(|s| s.as_str())
        .unwrap_or("");

    Ok(HermesConfigView {
        provider,
        model,
        base_url,
        api_key_masked: mask_secret(raw_key),
        approvals_mode,
        max_iterations,
        redact_secrets,
    })
}

pub fn save_hermes_config(
    hermes_home: &Path,
    patch: &HermesConfigPatch,
) -> Result<HermesConfigView, String> {
    let mut cfg = load_hermes_config(hermes_home)?;
    let env_path = hermes_home.join(".env");
    let mut env_map = read_env_map(&env_path);

    if let Some(provider) = &patch.provider {
        let p = provider.trim();
        if !p.is_empty() {
            cfg.provider = p.to_string();
        }
    }
    if let Some(model) = &patch.model {
        let m = model.trim();
        if !m.is_empty() {
            cfg.model = m.to_string();
        }
    }
    if let Some(base_url) = &patch.base_url {
        cfg.base_url = base_url.trim().to_string();
        if !cfg.base_url.is_empty() {
            env_map.insert("OPENAI_BASE_URL".to_string(), cfg.base_url.clone());
        }
    }
    if let Some(mode) = &patch.approvals_mode {
        let normalized = match mode.trim().to_ascii_lowercase().as_str() {
            "manual" => "manual",
            "smart" => "smart",
            "off" => "off",
            _ => return Err(format!("invalid approvals_mode: {mode}")),
        };
        cfg.approvals_mode = normalized.to_string();
    }
    if let Some(max_iter) = patch.max_iterations {
        cfg.max_iterations = max_iter.clamp(MIN_ITERATIONS, MAX_ITERATIONS);
    }
    if let Some(redact) = patch.redact_secrets {
        cfg.redact_secrets = redact;
    }
    if let Some(raw_key) = &patch.api_key {
        let trimmed = raw_key.trim();
        if !trimmed.is_empty() && !trimmed.contains("***") {
            let var_name = api_key_env_var(&cfg.provider);
            env_map.insert(var_name.to_string(), trimmed.to_string());
            cfg.api_key_masked = mask_secret(trimmed);
        }
    }

    fs::write(hermes_home.join("config.yaml"), render_config_yaml(&cfg))
        .map_err(|e| format!("failed to write config.yaml: {e}"))?;
    write_env_map(&env_path, &env_map)?;

    Ok(cfg)
}

pub fn list_hermes_extensions(hermes_home: &Path) -> Result<HermesExtensionsOverview, String> {
    let mut skills = Vec::new();
    let skills_dir = hermes_home.join("skills");
    if let Ok(entries) = fs::read_dir(&skills_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') {
                skills.push(name);
            }
        }
    }
    skills.sort();

    let mut memories = Vec::new();
    let memories_dir = hermes_home.join("memories");
    if let Ok(entries) = fs::read_dir(&memories_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') {
                memories.push(name);
            }
        }
    }
    memories.sort();

    let mut mcp_servers = Vec::new();
    let mcp_json_path = hermes_home.join("mcp.json");
    if let Ok(raw) = fs::read_to_string(&mcp_json_path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(obj) = val.get("mcpServers").and_then(|v| v.as_object()) {
                for key in obj.keys() {
                    mcp_servers.push(key.clone());
                }
            }
        }
    }
    mcp_servers.sort();

    Ok(HermesExtensionsOverview {
        skills,
        memories,
        mcp_servers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_home(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ls_agent_hermes_cfg_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn mask_secret_hides_middle_and_never_echoes_full_key() {
        let fake_key = "sk-test-1234567890abcdef";
        let masked = mask_secret(fake_key);
        assert!(masked.starts_with("sk-t"));
        assert!(masked.ends_with("cdef"));
        assert!(masked.contains("***"));
        assert_ne!(masked, fake_key);
        assert_eq!(mask_secret(""), "");
    }

    #[test]
    fn load_and_save_config_persists_yaml_and_env_safely() {
        let home = make_temp_home("roundtrip");
        let initial = load_hermes_config(&home).expect("default config should load");
        assert_eq!(initial.max_iterations, 90);
        assert_eq!(initial.approvals_mode, "manual");
        assert!(initial.redact_secrets);

        let updated = save_hermes_config(
            &home,
            &HermesConfigPatch {
                provider: Some("openai".into()),
                model: Some("deepseek-v4.1-flash".into()),
                base_url: Some("https://api.example.invalid/v1".into()),
                api_key: Some("sk-dummy-9999888877776666".into()),
                approvals_mode: Some("smart".into()),
                max_iterations: Some(120),
                redact_secrets: Some(true),
            },
        )
        .expect("save should succeed");

        assert_eq!(updated.provider, "openai");
        assert_eq!(updated.model, "deepseek-v4.1-flash");
        assert_eq!(updated.approvals_mode, "smart");
        assert_eq!(updated.max_iterations, 120);
        assert!(updated.api_key_masked.contains("***"));
        assert!(!updated.api_key_masked.contains("99998888"));

        let reloaded = load_hermes_config(&home).expect("reload should succeed");
        assert_eq!(reloaded.model, "deepseek-v4.1-flash");
        assert_eq!(reloaded.max_iterations, 120);
        assert_eq!(reloaded.approvals_mode, "smart");
        assert!(reloaded.api_key_masked.contains("***"));

        let yaml_raw = fs::read_to_string(home.join("config.yaml")).unwrap();
        assert!(
            !yaml_raw.contains("99998888"),
            "API key must never be written into config.yaml"
        );

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn list_extensions_scans_skills_and_memories_dirs() {
        let home = make_temp_home("ext");
        fs::create_dir_all(home.join("skills").join("code-review")).unwrap();
        fs::write(
            home.join("skills").join("code-review").join("SKILL.md"),
            "# skill",
        )
        .unwrap();
        fs::create_dir_all(home.join("memories")).unwrap();
        fs::write(home.join("memories").join("user_prefs.md"), "# mem").unwrap();

        let ext = list_hermes_extensions(&home).expect("list should succeed");
        assert!(ext.skills.contains(&"code-review".to_string()));
        assert!(ext.memories.contains(&"user_prefs.md".to_string()));

        let _ = fs::remove_dir_all(&home);
    }
}
