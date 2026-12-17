//! Project rule-file discovery & safe injection + built-in SDD+TDD workspace state.
//!
//! Default-enabled rule files:
//! - `AGENTS.md`
//! - `CLAUDE.md`
//! - `.sdd/constitution.md`
//!
//! Optional compatibility rule files (default disabled unless opted in by the user):
//! - `.cursorrules`

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const RULE_FILE_MAX_CHARS: usize = 6_000;
pub const RULE_FILES_TOTAL_MAX_CHARS: usize = 12_000;
const RULE_PREVIEW_MAX_CHARS: usize = 600;
const MAX_RULE_FILE_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRuleFileInfo {
    pub file_name: String,
    pub relative_path: String,
    pub byte_size: usize,
    pub default_enabled: bool,
    pub truncated: bool,
    pub preview: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSddState {
    pub initialized: bool,
    pub has_constitution: bool,
    pub constitution_preview: String,
    pub active_feature: Option<String>,
    pub phase: String,
    pub spec_approved: bool,
    pub plan_approved: bool,
    pub tasks_completed: usize,
    pub tasks_total: usize,
    pub updated_at: String,
}

const RULE_CANDIDATES: &[(&str, bool)] = &[
    (".hermes.md", true),
    ("HERMES.md", true),
    ("AGENTS.md", true),
    ("CLAUDE.md", true),
    (".sdd/constitution.md", true),
    (".cursorrules", false),
];

fn is_sensitive_rel_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower.contains(".env")
        || lower.ends_with(".key")
        || lower.ends_with(".pem")
        || lower.ends_with(".p12")
        || lower.contains("secret")
        || lower.contains("credential")
}

fn validate_safe_relative(rel: &str) -> Result<PathBuf, String> {
    if is_sensitive_rel_path(rel) {
        return Err(format!("拒绝访问敏感文件: {rel}"));
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err(format!("非法绝对路径: {rel}"));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
            return Err(format!("禁止路径穿越: {rel}"));
        }
    }
    Ok(path.to_path_buf())
}

fn canonicalize_root(project_dir: &str) -> Result<PathBuf, String> {
    let trimmed = project_dir.trim();
    if trimmed.is_empty() {
        return Err("项目目录不能为空".to_string());
    }
    let root = PathBuf::from(trimmed);
    if !root.exists() || !root.is_dir() {
        return Err(format!("项目目录不存在或不可访问: {trimmed}"));
    }
    fs::canonicalize(&root).map_err(|e| format!("解析项目根目录失败: {e}"))
}

fn resolve_inside_root(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let safe_rel = validate_safe_relative(rel)?;
    let candidate = root.join(safe_rel);
    if candidate.exists() {
        let canon = fs::canonicalize(&candidate)
            .map_err(|e| format!("解析目标路径失败: {e}"))?;
        if !canon.starts_with(root) {
            return Err(format!("路径越界，已拒绝访问: {rel}"));
        }
        return Ok(canon);
    }
    Ok(candidate)
}

fn truncate_chars(text: &str, max_chars: usize) -> (String, bool) {
    let total = text.chars().count();
    if total <= max_chars {
        return (text.to_string(), false);
    }
    let clipped: String = text.chars().take(max_chars).collect();
    (clipped, true)
}

pub fn read_project_rule_files(project_dir: &str) -> Result<Vec<ProjectRuleFileInfo>, String> {
    let root = canonicalize_root(project_dir)?;
    let mut results = Vec::new();

    for (rel, default_enabled) in RULE_CANDIDATES {
        let Ok(target) = resolve_inside_root(&root, rel) else {
            continue;
        };
        if !target.exists() || !target.is_file() {
            continue;
        }
        let Ok(meta) = fs::metadata(&target) else {
            continue;
        };
        if meta.len() == 0 || meta.len() > MAX_RULE_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = fs::read(&target) else {
            continue;
        };
        // Skip binary files (NUL byte check) or invalid UTF-8
        if bytes.iter().take(4096).any(|b| *b == 0) {
            continue;
        }
        let Ok(raw_text) = String::from_utf8(bytes) else {
            continue;
        };
        let trimmed = raw_text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (mut content, truncated) = truncate_chars(trimmed, RULE_FILE_MAX_CHARS);
        if truncated {
            content.push_str("\n...[已按单文件 6,000 字符上限截断]");
        }
        let (preview, _) = truncate_chars(trimmed, RULE_PREVIEW_MAX_CHARS);

        results.push(ProjectRuleFileInfo {
            file_name: (*rel).to_string(),
            relative_path: (*rel).to_string(),
            byte_size: meta.len() as usize,
            default_enabled: *default_enabled,
            truncated,
            preview,
            content,
        });
    }

    Ok(results)
}

pub fn build_enabled_project_rules_prompt(
    code_dirs: &[String],
    enabled_rule_files: Option<&[String]>,
) -> Option<String> {
    let first_root = code_dirs
        .iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty() && Path::new(s).is_dir())?;
    let all_rules = read_project_rule_files(first_root).ok()?;
    if all_rules.is_empty() {
        return None;
    }

    let enabled_set: Option<HashSet<String>> = enabled_rule_files.map(|list| {
        list.iter()
            .map(|s| s.trim().replace('\\', "/"))
            .filter(|s| !s.is_empty())
            .collect()
    });

    let mut sections = Vec::new();
    let mut used_chars = 0usize;

    for rule in all_rules {
        let should_include = match &enabled_set {
            Some(set) => set.contains(&rule.relative_path),
            None => rule.default_enabled,
        };
        if !should_include {
            continue;
        }
        if used_chars >= RULE_FILES_TOTAL_MAX_CHARS {
            break;
        }
        let remaining = RULE_FILES_TOTAL_MAX_CHARS.saturating_sub(used_chars);
        let (chunk, clipped_total) = truncate_chars(&rule.content, remaining);
        used_chars += chunk.chars().count();
        let suffix = if clipped_total {
            "\n...[已达项目规则总注入上限 12,000 字符]"
        } else {
            ""
        };
        sections.push(format!("### {}\n{}{}", rule.relative_path, chunk, suffix));
    }

    if sections.is_empty() {
        None
    } else {
        Some(sections.join("\n\n"))
    }
}

fn count_markdown_tasks(content: &str) -> (usize, usize) {
    let mut completed = 0usize;
    let mut total = 0usize;
    for line in content.lines() {
        let t = line.trim_start();
        if t.starts_with("- [x]") || t.starts_with("- [X]") {
            completed += 1;
            total += 1;
        } else if t.starts_with("- [ ]") {
            total += 1;
        }
    }
    (completed, total)
}

pub fn read_project_sdd_state(project_dir: &str) -> Result<ProjectSddState, String> {
    let root = canonicalize_root(project_dir)?;
    let sdd_dir = resolve_inside_root(&root, ".sdd")?;
    let constitution_path = resolve_inside_root(&root, ".sdd/constitution.md")?;
    let state_path = resolve_inside_root(&root, ".sdd/state.json")?;

    let (has_constitution, constitution_preview) = if constitution_path.is_file() {
        match fs::read_to_string(&constitution_path) {
            Ok(text) => {
                let (preview, _) = truncate_chars(text.trim(), 1200);
                (!text.trim().is_empty(), preview)
            }
            Err(_) => (false, String::new()),
        }
    } else {
        (false, String::new())
    };

    if !sdd_dir.exists() && !has_constitution {
        return Ok(ProjectSddState {
            initialized: false,
            has_constitution: false,
            constitution_preview: String::new(),
            active_feature: None,
            phase: "UNINITIALIZED".to_string(),
            spec_approved: false,
            plan_approved: false,
            tasks_completed: 0,
            tasks_total: 0,
            updated_at: String::new(),
        });
    }

    let mut active_feature: Option<String> = None;
    let mut phase = if has_constitution {
        "IDLE".to_string()
    } else {
        "UNINITIALIZED".to_string()
    };
    let mut spec_approved = false;
    let mut plan_approved = false;
    let mut updated_at = String::new();

    if state_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&state_path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                active_feature = val
                    .get("active_feature")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                if let Some(p) = val.get("phase").and_then(|v| v.as_str()).map(str::trim) {
                    if !p.is_empty() {
                        phase = p.to_string();
                    }
                }
                spec_approved = val
                    .get("spec_approved")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                plan_approved = val
                    .get("plan_approved")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                updated_at = val
                    .get("updated_at")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            }
        }
    }

    let mut tasks_completed = 0usize;
    let mut tasks_total = 0usize;
    if let Some(ref feat) = active_feature {
        if !feat.contains("..") && !feat.contains('/') && !feat.contains('\\') {
            let tasks_rel = format!(".sdd/{feat}/tasks.md");
            if let Ok(tasks_path) = resolve_inside_root(&root, &tasks_rel) {
                if tasks_path.is_file() {
                    if let Ok(tasks_md) = fs::read_to_string(&tasks_path) {
                        let (c, t) = count_markdown_tasks(&tasks_md);
                        tasks_completed = c;
                        tasks_total = t;
                    }
                }
            }
        }
    }

    Ok(ProjectSddState {
        initialized: has_constitution || state_path.is_file(),
        has_constitution,
        constitution_preview,
        active_feature,
        phase,
        spec_approved,
        plan_approved,
        tasks_completed,
        tasks_total,
        updated_at,
    })
}

pub fn init_project_sdd_constitution(
    project_dir: &str,
    content: &str,
) -> Result<ProjectSddState, String> {
    let root = canonicalize_root(project_dir)?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("项目宪章内容不能为空".to_string());
    }

    let sdd_dir = root.join(".sdd");
    fs::create_dir_all(&sdd_dir).map_err(|e| format!("创建 .sdd 目录失败: {e}"))?;
    let canon_sdd = fs::canonicalize(&sdd_dir).map_err(|e| format!("校验 .sdd 目录失败: {e}"))?;
    if !canon_sdd.starts_with(&root) {
        return Err("非法 .sdd 目录路径（检测到符号链接越界）".to_string());
    }

    let constitution_path = canon_sdd.join("constitution.md");
    fs::write(&constitution_path, format!("{trimmed}\n"))
        .map_err(|e| format!("写入 .sdd/constitution.md 失败: {e}"))?;

    let state_path = canon_sdd.join("state.json");
    if !state_path.exists() {
        let initial_state = serde_json::json!({
            "active_feature": serde_json::Value::Null,
            "phase": "IDLE",
            "spec_approved": false,
            "plan_approved": false,
            "red_verified": false,
            "green_verified": false,
            "current_task": serde_json::Value::Null,
            "current_tasks": [],
            "updated_at": chrono::Utc::now().to_rfc3339(),
        });
        let pretty = serde_json::to_string_pretty(&initial_state)
            .map_err(|e| format!("序列化初始 state.json 失败: {e}"))?;
        fs::write(&state_path, format!("{pretty}\n"))
            .map_err(|e| format!("写入 .sdd/state.json 失败: {e}"))?;
    }

    read_project_sdd_state(project_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_project_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("devnote_rules_{tag}_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn rule_files_default_policy_and_cursorrules_opt_in() {
        let dir = make_temp_project_dir("policy");
        fs::write(dir.join("AGENTS.md"), "Agent rules").unwrap();
        fs::write(dir.join(".cursorrules"), "Cursor rules").unwrap();
        fs::create_dir_all(dir.join(".sdd")).unwrap();
        fs::write(dir.join(".sdd/constitution.md"), "Constitution rules").unwrap();

        let files = read_project_rule_files(dir.to_str().unwrap()).unwrap();
        assert_eq!(files.len(), 3);
        let cursor = files.iter().find(|f| f.file_name == ".cursorrules").unwrap();
        assert!(!cursor.default_enabled);
        let agents = files.iter().find(|f| f.file_name == "AGENTS.md").unwrap();
        assert!(agents.default_enabled);

        let default_prompt =
            build_enabled_project_rules_prompt(&[dir.to_string_lossy().to_string()], None).unwrap();
        assert!(default_prompt.contains("Agent rules"));
        assert!(default_prompt.contains("Constitution rules"));
        assert!(!default_prompt.contains("Cursor rules"));

        let opt_in_prompt = build_enabled_project_rules_prompt(
            &[dir.to_string_lossy().to_string()],
            Some(&[".cursorrules".to_string()]),
        )
        .unwrap();
        assert!(opt_in_prompt.contains("Cursor rules"));
        assert!(!opt_in_prompt.contains("Agent rules"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sdd_init_and_task_counting() {
        let dir = make_temp_project_dir("sdd");
        let before = read_project_sdd_state(dir.to_str().unwrap()).unwrap();
        assert!(!before.initialized);

        let after = init_project_sdd_constitution(dir.to_str().unwrap(), "# My Constitution").unwrap();
        assert!(after.initialized);
        assert!(after.has_constitution);
        assert_eq!(after.phase, "IDLE");

        fs::create_dir_all(dir.join(".sdd/demo-feat")).unwrap();
        fs::write(
            dir.join(".sdd/demo-feat/tasks.md"),
            "- [x] T-001\n- [x] T-002\n- [ ] T-003\n",
        )
        .unwrap();
        fs::write(
            dir.join(".sdd/state.json"),
            r#"{"active_feature":"demo-feat","phase":"TDD_GREEN","spec_approved":true,"plan_approved":true}"#,
        )
        .unwrap();

        let state = read_project_sdd_state(dir.to_str().unwrap()).unwrap();
        assert_eq!(state.active_feature.as_deref(), Some("demo-feat"));
        assert_eq!(state.tasks_completed, 2);
        assert_eq!(state.tasks_total, 3);

        let _ = fs::remove_dir_all(&dir);
    }
}
