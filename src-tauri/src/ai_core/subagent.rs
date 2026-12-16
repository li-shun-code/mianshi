//! Role-based & Concurrent Read-Only Subagent Profiles.
//!
//! Supports built-in specialized roles (`explorer`, `reviewer`, `auditor`) and custom
//! project-level agent definitions under `<project>/.agents/agents/<role>.md`.

use crate::ai_core::approval::is_sensitive_file;
use std::fs;
use std::path::{Component, Path};

/// Hard cap on concurrent read-only subagent executions in a single tool round.
pub const MAX_CONCURRENT_SUBAGENTS: usize = 4;

fn builtin_role_prompt(role: &str) -> &'static str {
    match role {
        "reviewer" => {
            "你是隔离上下文的只读代码审查子 Agent (`reviewer`)。请对照需求规格与工程红线检查目标代码，重点识别逻辑缺陷、边界漏洞、安全隐患与未闭合的资源/状态，并输出带文件路径与行号证据的精炼审查意见（控制在 3500 字以内），严禁编造未读取到的内容。"
        }
        "auditor" => {
            "你是隔离上下文的独立验收审计子 Agent (`auditor`)。请以零信任视角核查目标模块是否存在 TODO/stub/空实现、遗漏基线功能、断言削弱或违背项目宪章的问题，直接给出客观核查结论与证据路径（控制在 3500 字以内）。"
        }
        _ => {
            "你是隔离上下文的只读代码探索子 Agent (`explorer`)。请使用提供的只读工具高效定位并阅读目标代码/文档，然后直接返回精炼、准确、带文件路径与关键符号的事实性摘要（控制在 3500 字以内），不要编造未读取到的内容。"
        }
    }
}

fn load_custom_agent_profile(project_dir: &Path, role: &str) -> Option<String> {
    let clean = role.trim().to_ascii_lowercase();
    if clean.is_empty() || clean.contains('/') || clean.contains('\\') || clean.contains("..") {
        return None;
    }
    let rel_name = format!("{clean}.md");
    for comp in Path::new(&rel_name).components() {
        if !matches!(comp, Component::Normal(_)) {
            return None;
        }
    }
    let candidate = project_dir.join(".agents").join("agents").join(&rel_name);
    if !candidate.is_file() || is_sensitive_file(&candidate) {
        return None;
    }
    let raw = fs::read_to_string(&candidate).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let capped: String = trimmed.chars().take(6000).collect();
    Some(format!(
        "你是隔离上下文的只读自定义角色子 Agent (`{clean}`)。请严格遵循以下角色规范，仅使用只读工具核实事实并给出精炼结论：\n\n{capped}"
    ))
}

/// Resolves the system prompt for a delegated read-only subagent by role name.
/// Precedence: `<project>/.agents/agents/<role>.md` > built-in (`explorer` | `reviewer` | `auditor`).
pub fn resolve_subagent_role_prompt(project_dir: Option<&Path>, role: Option<&str>) -> (String, String) {
    let normalized = role
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "explorer".to_string());

    if let Some(dir) = project_dir {
        if let Some(custom) = load_custom_agent_profile(dir, &normalized) {
            return (normalized, custom);
        }
    }

    let prompt = builtin_role_prompt(&normalized).to_string();
    (normalized, prompt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn resolves_builtin_and_custom_agent_roles() {
        let (r1, p1) = resolve_subagent_role_prompt(None, Some("reviewer"));
        assert_eq!(r1, "reviewer");
        assert!(p1.contains("代码审查"));

        let (r2, p2) = resolve_subagent_role_prompt(None, Some("auditor"));
        assert_eq!(r2, "auditor");
        assert!(p2.contains("验收审计"));

        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("devnote_subagent_{ts}"));
        let agents_dir = dir.join(".agents").join("agents");
        fs::create_dir_all(&agents_dir).unwrap();
        fs::write(agents_dir.join("security.md"), "Focus on OWASP Top 10").unwrap();

        let (r3, p3) = resolve_subagent_role_prompt(Some(&dir), Some("security"));
        assert_eq!(r3, "security");
        assert!(p3.contains("OWASP Top 10"));

        let _ = fs::remove_dir_all(&dir);
    }
}
