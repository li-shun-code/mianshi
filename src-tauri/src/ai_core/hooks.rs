//! Full Lifecycle Hooks Engine (`PreToolUse`, `PostToolUse`, `Stop`) & Bounded Verify-Fix Guard.
//!
//! Reads `<project>/.devnote/hooks.json` (backward-compatible with legacy `postEditHookCommand`),
//! enforces `is_hardline_blocked_command` and sanitized child environment, and caps each hook
//! command at 60 seconds.

use crate::ai_core::approval::{is_hardline_blocked_command, sanitized_child_env};
use crate::ai_core::settings_policy::glob_match;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::Duration;
use tokio::process::Command;

/// Maximum automatic verify-and-repair rounds triggered by failing `Stop` hooks.
pub const MAX_VERIFY_REPAIR_ROUNDS: usize = 2;
const HOOK_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookRule {
    pub matcher: Option<String>,
    pub command: String,
    pub blocking: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectHooksConfig {
    #[serde(rename = "PreToolUse", default)]
    pub pre_tool_use: Vec<HookRule>,
    #[serde(rename = "PostToolUse", default)]
    pub post_tool_use: Vec<HookRule>,
    #[serde(rename = "Stop", default)]
    pub stop: Vec<HookRule>,
    pub raw_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookOutcome {
    pub event: String,
    pub command: String,
    pub ok: bool,
    pub blocked: bool,
    pub exit_code: i32,
    pub output: String,
}

fn parse_hook_array(val: &Value, key: &str) -> Vec<HookRule> {
    val.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    if let Some(cmd) = item.as_str() {
                        let clean = cmd.trim();
                        if clean.is_empty() {
                            return None;
                        }
                        return Some(HookRule {
                            matcher: None,
                            command: clean.to_string(),
                            blocking: None,
                        });
                    }
                    let cmd = item.get("command").and_then(|v| v.as_str())?.trim();
                    if cmd.is_empty() {
                        return None;
                    }
                    let matcher = item
                        .get("matcher")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    let blocking = item.get("blocking").and_then(|v| v.as_bool());
                    Some(HookRule {
                        matcher,
                        command: cmd.to_string(),
                        blocking,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Loads `<project>/.devnote/hooks.json` safely, returning an empty config if missing or invalid.
pub fn load_project_hooks(project_dir: &Path) -> ProjectHooksConfig {
    let path = project_dir.join(".devnote").join("hooks.json");
    let Ok(raw) = fs::read_to_string(&path) else {
        return ProjectHooksConfig {
            raw_json: "{\n  \"PreToolUse\": [],\n  \"PostToolUse\": [],\n  \"Stop\": []\n}"
                .to_string(),
            ..Default::default()
        };
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
        return ProjectHooksConfig {
            raw_json: raw,
            ..Default::default()
        };
    };

    ProjectHooksConfig {
        pre_tool_use: parse_hook_array(&parsed, "PreToolUse"),
        post_tool_use: parse_hook_array(&parsed, "PostToolUse"),
        stop: parse_hook_array(&parsed, "Stop"),
        raw_json: raw,
    }
}

/// Validates and persists `<project>/.devnote/hooks.json`.
pub fn save_project_hooks(project_dir: &Path, hooks_json: &str) -> Result<String, String> {
    let trimmed = hooks_json.trim();
    let normalized = if trimmed.is_empty() {
        "{\"PreToolUse\":[],\"PostToolUse\":[],\"Stop\":[]}"
    } else {
        trimmed
    };
    let parsed: Value =
        serde_json::from_str(normalized).map_err(|e| format!("hooks.json 格式无效: {e}"))?;
    let pretty =
        serde_json::to_string_pretty(&parsed).map_err(|e| format!("序列化 hooks.json 失败: {e}"))?;
    let dir = project_dir.join(".devnote");
    fs::create_dir_all(&dir).map_err(|e| format!("创建 .devnote 目录失败: {e}"))?;
    let path = dir.join("hooks.json");
    fs::write(&path, format!("{pretty}\n")).map_err(|e| format!("写入 hooks.json 失败: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

fn matcher_applies(matcher: Option<&str>, tool_name: &str) -> bool {
    let Some(m) = matcher.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    m.split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .any(|part| {
            part == "*"
                || part.eq_ignore_ascii_case(tool_name)
                || glob_match(&part.to_ascii_lowercase(), &tool_name.to_ascii_lowercase())
        })
}

async fn execute_single_hook(
    project_dir: &Path,
    event: &str,
    tool_name: &str,
    target_path: Option<&str>,
    command_str: &str,
    default_blocking: bool,
) -> HookOutcome {
    if let Some(reason) = is_hardline_blocked_command(command_str) {
        return HookOutcome {
            event: event.to_string(),
            command: command_str.to_string(),
            ok: false,
            blocked: true,
            exit_code: -2,
            output: format!("安全红线拦截 Hook 命令: {reason}"),
        };
    }

    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", command_str]);
        c
    } else {
        let mut c = Command::new("/bin/sh");
        c.args(["-c", command_str]);
        c
    };

    cmd.kill_on_drop(true).current_dir(project_dir)
        .env_clear()
        .envs(sanitized_child_env())
        .env("DEVNOTE_HOOK_EVENT", event)
        .env("DEVNOTE_TOOL_NAME", tool_name);
    if let Some(tp) = target_path {
        cmd.env("DEVNOTE_TARGET_PATH", tp);
    }

    let result = super::runner::run_bounded(cmd, project_dir, Duration::from_secs(HOOK_TIMEOUT_SECS), None).await;
    let (ok, exit_code, output) = match result {
        Ok(out) => (out.status == "succeeded", out.exit_code.unwrap_or(-1), out.render(project_dir)),
        Err(err) => (false, -1, err),
    };
    HookOutcome {
        event: event.into(),
        command: command_str.into(),
        ok,
        blocked: !ok && default_blocking,
        exit_code,
        output: output.chars().take(4000).collect(),
    }
}

/// Runs matching lifecycle hooks (`PreToolUse`, `PostToolUse`, `Stop`) for the given project and tool.
pub async fn run_lifecycle_hooks(
    project_dir: &Path,
    event: &str,
    tool_name: &str,
    target_path: Option<&str>,
    legacy_post_edit_cmd: Option<&str>,
    opts: Option<&crate::ai_engine::StreamOptions>,
) -> Vec<HookOutcome> {
    let config = load_project_hooks(project_dir);
    let mut rules: Vec<HookRule> = match event {
        "PreToolUse" => config.pre_tool_use,
        "PostToolUse" => config.post_tool_use,
        "Stop" => config.stop,
        _ => Vec::new(),
    };

    // Backward compatibility with legacy `postEditHookCommand`
    if event == "PostToolUse" && (tool_name == "patch_file" || tool_name == "write_file") {
        if let Some(legacy) = legacy_post_edit_cmd.map(str::trim).filter(|s| !s.is_empty()) {
            if !rules.iter().any(|r| r.command == legacy) {
                rules.push(HookRule {
                    matcher: Some("patch_file|write_file".to_string()),
                    command: legacy.to_string(),
                    blocking: Some(false),
                });
            }
        }
    }

    let mut outcomes = Vec::new();
    for rule in rules {
        if !matcher_applies(rule.matcher.as_deref(), tool_name) {
            continue;
        }
        let default_blocking = rule.blocking.unwrap_or(event == "PreToolUse" || event == "Stop");
        let approval = crate::ai_engine::maybe_authorize_write_tool(
            opts, "hook", super::approval::ToolActionKind::Command, &rule.command,
            format!("运行项目 {event} 命令（可访问项目外文件和网络）"),
            rule.command.clone(), Some(project_dir.display().to_string()), &mut |_| {},
        ).await;
        if let Err(reason) = approval {
            outcomes.push(HookOutcome { event:event.into(),command:rule.command,ok:false,
                blocked:default_blocking,exit_code:-1,output:reason });
            break;
        }
        let outcome = execute_single_hook(
            project_dir,
            event,
            tool_name,
            target_path,
            &rule.command,
            default_blocking,
        )
        .await;
        let should_stop = outcome.blocked && event == "PreToolUse";
        outcomes.push(outcome);
        if should_stop {
            break;
        }
    }
    outcomes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> std::path::PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("devnote_hooks_{label}_{ts}"));
        fs::create_dir_all(dir.join(".devnote")).unwrap();
        dir
    }

    #[test]
    fn loads_hooks_json_and_matches_tool_patterns() {
        let dir = make_temp_dir("parse");
        fs::write(
            dir.join(".devnote").join("hooks.json"),
            r#"{"PreToolUse":[{"matcher":"patch_file|write_file","command":"echo pre"}],"PostToolUse":[],"Stop":[{"command":"echo stop"}]}"#,
        )
        .unwrap();

        let cfg = load_project_hooks(&dir);
        assert_eq!(cfg.pre_tool_use.len(), 1);
        assert_eq!(cfg.stop.len(), 1);
        assert!(matcher_applies(
            cfg.pre_tool_use[0].matcher.as_deref(),
            "patch_file"
        ));
        assert!(!matcher_applies(
            cfg.pre_tool_use[0].matcher.as_deref(),
            "read_file"
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
