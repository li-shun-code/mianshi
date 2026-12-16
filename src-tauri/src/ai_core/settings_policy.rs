//! Layered Project Settings & Glob Permission Rules Engine.
//!
//! Merges 3 configuration layers in ascending precedence:
//!   1. `~/.devnote/settings.json` (User global)
//!   2. `<project>/.devnote/settings.json` (Shared project)
//!   3. `<project>/.devnote/settings.local.json` (Local unshared override)
//!
//! Supports `permissions.allow` and `permissions.deny` rules in `Tool(glob)` format
//! (e.g., `Bash(npm test*)`, `Edit(src/**)`, `Write(*.md)`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayeredPermissionRules {
    pub allow: Vec<String>,
    pub deny: Vec<String>,
    pub default_mode: Option<String>,
    pub verify_command: Option<String>,
    pub loaded_files: Vec<String>,
    pub raw_merged_json: String,
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn merge_json_value(base: &mut Value, overlay: Value) {
    match (base, overlay) {
        (Value::Object(base_map), Value::Object(overlay_map)) => {
            for (k, v) in overlay_map {
                if let Some(existing) = base_map.get_mut(&k) {
                    if existing.is_object() && v.is_object() {
                        merge_json_value(existing, v);
                    } else if let (Some(base_arr), Some(over_arr)) =
                        (existing.as_array_mut(), v.as_array())
                    {
                        if k == "allow" || k == "deny" {
                            for item in over_arr {
                                if !base_arr.contains(item) {
                                    base_arr.push(item.clone());
                                }
                            }
                        } else {
                            *existing = v;
                        }
                    } else {
                        *existing = v;
                    }
                } else {
                    base_map.insert(k, v);
                }
            }
        }
        (base_slot, new_val) => {
            *base_slot = new_val;
        }
    }
}

fn extract_string_array(val: &Value, pointer: &str) -> Vec<String> {
    val.pointer(pointer)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Loads and merges user global, project, and project-local `settings.json` layers.
pub fn load_layered_settings(project_dir: Option<&Path>) -> LayeredPermissionRules {
    let mut candidate_paths: Vec<PathBuf> = Vec::new();
    if let Some(home) = user_home_dir() {
        candidate_paths.push(home.join(".devnote").join("settings.json"));
    }
    if let Some(proj) = project_dir {
        candidate_paths.push(proj.join(".devnote").join("settings.json"));
        candidate_paths.push(proj.join(".devnote").join("settings.local.json"));
    }

    let mut merged = serde_json::json!({});
    let mut loaded_files = Vec::new();
    for path in candidate_paths {
        if !path.is_file() {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
                merge_json_value(&mut merged, parsed);
                loaded_files.push(path.to_string_lossy().to_string());
            }
        }
    }

    let allow = extract_string_array(&merged, "/permissions/allow");
    let deny = extract_string_array(&merged, "/permissions/deny");
    let default_mode = merged
        .pointer("/permissions/defaultMode")
        .or_else(|| merged.get("defaultMode"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let verify_command = merged
        .get("verifyCommand")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let raw_merged_json =
        serde_json::to_string_pretty(&merged).unwrap_or_else(|_| "{}".to_string());

    LayeredPermissionRules {
        allow,
        deny,
        default_mode,
        verify_command,
        loaded_files,
        raw_merged_json,
    }
}

/// Saves `<project>/.devnote/settings.json` after validating JSON syntax.
pub fn save_project_settings(project_dir: &Path, settings_json: &str) -> Result<String, String> {
    let trimmed = settings_json.trim();
    let normalized = if trimmed.is_empty() { "{}" } else { trimmed };
    let parsed: Value =
        serde_json::from_str(normalized).map_err(|e| format!("settings.json 格式无效: {e}"))?;
    let pretty =
        serde_json::to_string_pretty(&parsed).map_err(|e| format!("序列化 settings.json 失败: {e}"))?;
    let dir = project_dir.join(".devnote");
    fs::create_dir_all(&dir).map_err(|e| format!("创建 .devnote 目录失败: {e}"))?;
    let path = dir.join("settings.json");
    fs::write(&path, format!("{pretty}\n")).map_err(|e| format!("写入 settings.json 失败: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

/// Simple wildcard glob matcher supporting `*`, `**`, and `?`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            // Collapse consecutive `*` (including `**`)
            while pi < p.len() && p[pi] == '*' {
                pi += 1;
            }
            star_pi = Some(pi);
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            star_ti += 1;
            ti = star_ti;
            pi = sp;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn tool_matches_rule_prefix(rule_tool: &str, actual_tool: &str) -> bool {
    let rt = rule_tool.trim().to_ascii_lowercase();
    let at = actual_tool.trim().to_ascii_lowercase();
    if rt == "*" || rt == at {
        return true;
    }
    match rt.as_str() {
        "bash" | "command" | "shell" | "exec" => at == "run_workspace_command" || at == "bash",
        "edit" | "patch" => at == "patch_file" || at == "edit",
        "write" => at == "write_file" || at == "write",
        "read" => at == "read_file" || at == "read",
        "mcp" => at.starts_with("mcp_"),
        _ => false,
    }
}

fn rule_matches(rule: &str, tool_name: &str, target: &str) -> bool {
    let trimmed = rule.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let (Some(open), Some(close)) = (trimmed.find('('), trimmed.rfind(')')) {
        if close > open {
            let rule_tool = &trimmed[..open];
            let pattern = trimmed[open + 1..close].trim();
            return tool_matches_rule_prefix(rule_tool, tool_name) && glob_match(pattern, target);
        }
    }
    tool_matches_rule_prefix(trimmed, tool_name)
}

/// Evaluates `permissions.deny` (highest) and `permissions.allow` against `(tool_name, target)`.
/// Returns `Some(false)` if explicitly denied, `Some(true)` if explicitly allowed, or `None` if unmatched.
pub fn evaluate_glob_permission(
    rules: &LayeredPermissionRules,
    tool_name: &str,
    target: &str,
) -> Option<bool> {
    let clean_target = target.trim();
    if rules
        .deny
        .iter()
        .any(|r| rule_matches(r, tool_name, clean_target))
    {
        return Some(false);
    }
    if rules
        .allow
        .iter()
        .any(|r| rule_matches(r, tool_name, clean_target))
    {
        return Some(true);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("devnote_settings_{label}_{ts}"));
        fs::create_dir_all(dir.join(".devnote")).unwrap();
        dir
    }

    #[test]
    fn glob_match_supports_wildcards() {
        assert!(glob_match("npm test*", "npm test -- --watch"));
        assert!(glob_match("src/**/*.rs", "src/ai_core/hooks.rs"));
        assert!(glob_match("*.md", "README.md"));
        assert!(!glob_match("src/*.ts", "tests/a.mjs"));
    }

    #[test]
    fn merges_project_and_local_settings_and_deny_beats_allow() {
        let dir = make_temp_dir("merge");
        fs::write(
            dir.join(".devnote").join("settings.json"),
            r#"{"permissions":{"allow":["Bash(npm test*)","Edit(src/**)"],"deny":["Bash(git push*)"]}}"#,
        )
        .unwrap();
        fs::write(
            dir.join(".devnote").join("settings.local.json"),
            r#"{"permissions":{"deny":["Edit(src/secret/**)"]}}"#,
        )
        .unwrap();

        let rules = load_layered_settings(Some(&dir));
        assert_eq!(
            evaluate_glob_permission(&rules, "run_workspace_command", "npm test"),
            Some(true)
        );
        assert_eq!(
            evaluate_glob_permission(&rules, "run_workspace_command", "git push origin main"),
            Some(false)
        );
        assert_eq!(
            evaluate_glob_permission(&rules, "patch_file", "src/secret/key.rs"),
            Some(false)
        );
        assert_eq!(
            evaluate_glob_permission(&rules, "patch_file", "src/main.rs"),
            Some(true)
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
