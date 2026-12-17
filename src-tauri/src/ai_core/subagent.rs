//! Role-based, Concurrent Read-Only & Writable Git-Worktree Subagent Profiles.
//!
//! Supports built-in specialized roles (`explorer`, `reviewer`, `auditor`, `implementer`),
//! custom project-level agent definitions under `<project>/.agents/agents/<role>.md`,
//! and isolated Git Worktree creation (`agent/sub-<short_id>`) for writable subagents.

use crate::ai_core::approval::is_sensitive_file;
use serde::Serialize;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

/// Hard cap on concurrent subagent executions in a single tool round.
pub const MAX_CONCURRENT_SUBAGENTS: usize = 4;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentWorktreeInfo {
    pub repo_root: PathBuf,
    pub worktree_path: PathBuf,
    pub branch: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentWorktreeSummary {
    pub branch: String,
    pub worktree_path: String,
    pub changed_files: Vec<String>,
    pub diff_stat: String,
}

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

/// Resolves the system prompt for a writable subagent operating inside an isolated worktree or workspace.
pub fn resolve_writable_subagent_prompt(
    project_dir: Option<&Path>,
    role: Option<&str>,
    worktree_branch: Option<&str>,
) -> (String, String) {
    let normalized = role
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "implementer".to_string());
    let branch_note = worktree_branch
        .map(|b| format!("你当前运行在独立隔离的 Git Worktree 分支 `{b}` 中，修改不会污染主工作树。"))
        .unwrap_or_else(|| "你当前已获得授权工作区写权限。".to_string());

    let custom_extra = project_dir
        .and_then(|d| load_custom_agent_profile(d, &normalized))
        .map(|c| format!("\n\n补充角色规范：\n{c}"))
        .unwrap_or_default();

    let prompt = format!(
        "你是隔离上下文的可写代码实现子 Agent (`{normalized}`)。{branch_note}\n\
         请严格遵守安全红线：禁止修改敏感密钥/环境变量文件，禁止执行破坏性命令，禁止尝试嵌套调用子 Agent，禁止自动执行 git merge 或 git push。\n\
         请使用读写与命令工具完成委派任务，并输出包含修改文件清单、验证结果与关键说明的精炼总结（控制在 3500 字以内）。{custom_extra}"
    );
    (normalized, prompt)
}

async fn run_subagent_git(cwd: &Path, args: &[&str], timeout_secs: u64) -> Result<std::process::Output, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(cwd)
        .kill_on_drop(true)
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["--no-pager", "-c", "core.quotePath=false", "-c", "core.fsmonitor=false"])
        .args(args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| format!("git 命令执行超时（{timeout_secs}秒）"))?
        .map_err(|e| format!("启动 git 失败: {e}"))
}

/// Creates an isolated Git Worktree branch (`agent/sub-<short_id>`) for a writable subagent.
/// Fails clearly if `primary_root` is not a Git repository (never silently mutates main dir).
pub async fn prepare_subagent_worktree(primary_root: &Path) -> Result<SubagentWorktreeInfo, String> {
    let check = run_subagent_git(primary_root, &["rev-parse", "--show-toplevel"], 10).await?;
    if !check.status.success() {
        return Err(
            "delegate_subagent(writable=true, worktree=true) 失败：当前目录不是 Git 仓库，无法创建隔离 Git Worktree（为保护主目录，拒绝静默回退直接修改）。"
                .to_string(),
        );
    }
    let repo_root_str = String::from_utf8_lossy(&check.stdout).trim().to_string();
    let repo_root = PathBuf::from(&repo_root_str);
    let parent = repo_root
        .parent()
        .ok_or_else(|| "无法解析 Git 仓库父目录，无法创建 Worktree".to_string())?;
    let repo_name = repo_root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repo");

    let short_id = format!("{:08x}", rand::random::<u32>());
    let branch = format!("agent/sub-{short_id}");
    let safe_folder = format!("agent-sub-{short_id}");
    let worktree_path = parent.join(format!("{repo_name}-worktrees")).join(&safe_folder);
    if let Some(wt_parent) = worktree_path.parent() {
        fs::create_dir_all(wt_parent)
            .map_err(|e| format!("创建 Worktree 父目录失败: {e}"))?;
    }
    let wt_str = worktree_path.to_string_lossy().to_string();

    let add_out = run_subagent_git(&repo_root, &["worktree", "add", "-b", &branch, &wt_str], 30).await?;
    if !add_out.status.success() {
        return Err(format!(
            "创建子 Agent 隔离 Worktree 失败: {}",
            String::from_utf8_lossy(&add_out.stderr).trim()
        ));
    }

    Ok(SubagentWorktreeInfo {
        repo_root,
        worktree_path,
        branch,
    })
}

/// Collects `git status --short` and `git diff --stat` inside the subagent's isolated worktree.
pub async fn collect_worktree_summary(info: &SubagentWorktreeInfo) -> SubagentWorktreeSummary {
    let status_out = run_subagent_git(&info.worktree_path, &["status", "--short"], 15).await;
    let changed_files: Vec<String> = match status_out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        _ => Vec::new(),
    };

    let diff_out = run_subagent_git(&info.worktree_path, &["diff", "--stat"], 15).await;
    let diff_stat = match diff_out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => String::new(),
    };

    SubagentWorktreeSummary {
        branch: info.branch.clone(),
        worktree_path: info.worktree_path.to_string_lossy().to_string(),
        changed_files,
        diff_stat,
    }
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

        let (r4, p4) = resolve_writable_subagent_prompt(None, None, Some("agent/sub-1234abcd"));
        assert_eq!(r4, "implementer");
        assert!(p4.contains("agent/sub-1234abcd"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn worktree_rejects_non_git_and_isolates_edits_in_git_repo() {
        let base = std::env::temp_dir().join(format!("ls_agent_wt_test_{}", rand::random::<u64>()));
        let non_git = base.join("plain");
        let repo = base.join("repo");
        fs::create_dir_all(&non_git).unwrap();
        fs::create_dir_all(&repo).unwrap();

        let err = prepare_subagent_worktree(&non_git).await.unwrap_err();
        assert!(err.contains("不是 Git 仓库"));

        let git_ok = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .current_dir(&repo)
                .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgSign=false"])
                .args(args)
                .output()
                .expect("run git");
            assert!(out.status.success(), "git {args:?} failed");
        };
        git_ok(&["init", "-q"]);
        fs::write(repo.join("hello.txt"), "v1\n").unwrap();
        git_ok(&["add", "hello.txt"]);
        git_ok(&["commit", "-qm", "init"]);

        let wt = prepare_subagent_worktree(&repo).await.expect("create worktree");
        assert!(wt.branch.starts_with("agent/sub-"));
        assert!(wt.worktree_path.is_dir());

        // Edit inside isolated worktree and verify main working tree is untouched.
        fs::write(wt.worktree_path.join("hello.txt"), "v2_isolated\n").unwrap();
        assert_eq!(fs::read_to_string(repo.join("hello.txt")).unwrap(), "v1\n");

        let summary = collect_worktree_summary(&wt).await;
        assert_eq!(summary.branch, wt.branch);
        assert!(summary.changed_files.iter().any(|l| l.contains("hello.txt")));
        assert!(summary.diff_stat.contains("hello.txt"));

        let _ = std::process::Command::new("git")
            .current_dir(&repo)
            .args(["worktree", "remove", "--force", &wt.worktree_path.to_string_lossy()])
            .output();
        let _ = fs::remove_dir_all(&base);
    }
}
