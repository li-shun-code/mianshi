use super::*;

// =====================================================================
// Module A: Git Workspace (Diff / Checkpoint / Worktree) & @Mentions
// =====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitChangedFile {
    pub path: String,
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    pub untracked: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitWorkspaceStatus {
    pub is_git_repo: bool,
    pub repo_root: String,
    pub branch: String,
    pub files: Vec<GitChangedFile>,
    pub clean: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCheckpointInfo {
    pub id: String,
    pub label: String,
    pub ref_name: String,
    pub commit_hash: String,
    pub branch: String,
    pub file_count: usize,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitWorktreeItem {
    pub path: String,
    pub branch: String,
    pub head: String,
    pub is_main: bool,
}

fn is_sensitive_workspace_path(rel_path: &str) -> bool {
    let lower = rel_path.replace('\\', "/").to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.ends_with(".key")
        || file_name.ends_with(".pem")
        || file_name.ends_with(".p12")
        || file_name.ends_with(".pfx")
        || file_name == "id_rsa"
        || file_name == "id_ed25519"
        || file_name.contains("secret")
        || file_name.contains("credential")
}

fn validate_rel_repo_path(rel_path: &str) -> Result<String, String> {
    let clean = rel_path.trim().replace('\\', "/");
    if clean.is_empty()
        || clean.starts_with('/')
        || clean.starts_with('-')
        || clean.contains("..")
        || clean.chars().any(|c| matches!(c, '\0' | '\n' | '\r'))
    {
        return Err("文件路径格式非法或越界".to_string());
    }
    Ok(clean)
}

fn validate_git_branch_name(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty()
        || clean.starts_with('-')
        || clean.starts_with('.')
        || clean.ends_with('.')
        || clean.contains("..")
        || clean.contains("@{")
        || clean.chars().any(|c| {
            c.is_whitespace() || matches!(c, '\0' | '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
    {
        return Err("分支名称格式非法（不能含空格、.. 或特殊字符）".to_string());
    }
    Ok(clean.to_string())
}

async fn run_git_cmd(repo_dir: &str, args: &[&str], timeout_secs: u64) -> Result<std::process::Output, String> {
    let mut cmd = build_platform_command("git");
    cmd.current_dir(repo_dir).kill_on_drop(true)
        .env("GIT_LITERAL_PATHSPECS","1").env("GIT_TERMINAL_PROMPT","0")
        .args(["--no-pager","-c","core.quotePath=false","-c","core.fsmonitor=false"]);
    for a in args {
        cmd.arg(a);
    }
    tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| format!("git 命令执行超时（{timeout_secs}秒）"))?
        .map_err(|e| format!("启动 git 失败（请确认已安装 git）: {e}"))
}

#[tauri::command]
pub async fn git_workspace_status(repo_dir: String) -> Result<GitWorkspaceStatus, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let check = run_git_cmd(&clean_dir, &["rev-parse", "--show-toplevel"], 10).await?;
    if !check.status.success() {
        return Ok(GitWorkspaceStatus {
            is_git_repo: false,
            repo_root: clean_dir,
            branch: String::new(),
            files: Vec::new(),
            clean: true,
        });
    }
    let repo_root = String::from_utf8_lossy(&check.stdout).trim().to_string();
    let branch_out = run_git_cmd(&repo_root, &["rev-parse", "--abbrev-ref", "HEAD"], 10).await?;
    let branch = String::from_utf8_lossy(&branch_out.stdout).trim().to_string();

    let status_out = run_git_cmd(&repo_root, &["status", "--porcelain=v1", "-uall"], 15).await?;
    if !status_out.status.success() { return Err("无法获取 Git 状态，请检查仓库".into()); }
    let numstat_out = run_git_cmd(&repo_root, &["diff", "--numstat"], 15).await?;
    let mut stats_map: std::collections::HashMap<String, (u32, u32)> = std::collections::HashMap::new();
    for line in String::from_utf8_lossy(&numstat_out.stdout).lines() {
        let mut parts = line.split('\t');
        let add = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        let del = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        if let Some(p) = parts.next() {
            stats_map.insert(p.trim().to_string(), (add, del));
        }
    }

    let mut files = Vec::new();
    for line in String::from_utf8_lossy(&status_out.stdout).lines() {
        if line.len() < 4 {
            continue;
        }
        let code = &line[0..2];
        let raw_path = line[3..].trim();
        let file_path = raw_path
            .rsplit(" -> ")
            .next()
            .unwrap_or(raw_path)
            .trim_matches('"')
            .to_string();
        let untracked = code == "??";
        let status = if untracked {
            "U".to_string()
        } else if code.contains('D') {
            "D".to_string()
        } else if code.contains('A') {
            "A".to_string()
        } else if code.contains('R') {
            "R".to_string()
        } else {
            "M".to_string()
        };
        let (additions, deletions) = stats_map.get(&file_path).copied().unwrap_or((0, 0));
        files.push(GitChangedFile {
            path: file_path,
            status,
            additions,
            deletions,
            untracked,
        });
    }

    let clean = files.is_empty();
    Ok(GitWorkspaceStatus {
        is_git_repo: true,
        repo_root,
        branch,
        files,
        clean,
    })
}

#[tauri::command]
pub async fn git_file_diff(repo_dir: String, file_path: Option<String>) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    if let Some(fp) = file_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let rel = validate_rel_repo_path(fp)?;
        if is_sensitive_workspace_path(&rel) {
            return Err("出于安全策略，已拦截敏感文件的 Diff 预览".to_string());
        }
        let out = run_git_cmd(&clean_dir, &["diff", "--no-ext-diff", "--no-textconv", "HEAD", "--", &rel], 15).await?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        if !text.trim().is_empty() {
            return Ok(text.chars().take(65_536).collect());
        }
        let staged = run_git_cmd(&clean_dir, &["diff", "--no-ext-diff", "--no-textconv", "--cached", "--", &rel], 15).await?;
        let staged_text = String::from_utf8_lossy(&staged.stdout).to_string();
        if !staged_text.trim().is_empty() {
            return Ok(staged_text.chars().take(65_536).collect());
        }
        let full = crate::ai_core::workspace_tools::resolve_writable_path(&[std::path::PathBuf::from(&clean_dir)], &rel)?;
        if full.is_file() {
            let bytes = std::fs::read(&full).map_err(|e| format!("读取未跟踪文件失败: {e}"))?;
            let preview: String = String::from_utf8_lossy(&bytes).chars().take(32_000).collect();
            let diff_lines: Vec<String> = preview.lines().map(|l| format!("+{l}")).collect();
            return Ok(format!(
                "--- /dev/null\n+++ b/{rel}\n@@ -0,0 +1,{} @@\n{}",
                diff_lines.len(),
                diff_lines.join("\n")
            ));
        }
        return Ok(String::new());
    }

    let out = run_git_cmd(&clean_dir, &["diff", "--no-ext-diff", "--no-textconv", "HEAD"], 20).await?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    Ok(text.chars().take(65_536).collect())
}

#[tauri::command]
pub async fn git_create_checkpoint(repo_dir: String, label: Option<String>) -> Result<GitCheckpointInfo, String> {
    let status = git_workspace_status(repo_dir).await?;
    if !status.is_git_repo {
        return Err("当前目录不是 Git 仓库，无法创建 Checkpoint".to_string());
    }
    let id = format!("cp-{}", chrono::Utc::now().timestamp_millis());
    let ref_name = format!("refs/devnote/checkpoints/{id}");
    let clean_label = label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("编码前自动快照")
        .to_string();

    let stash_out = run_git_cmd(&status.repo_root, &["stash", "create", &clean_label], 20).await?;
    let mut commit_hash = String::from_utf8_lossy(&stash_out.stdout).trim().to_string();
    if commit_hash.is_empty() {
        let head_out = run_git_cmd(&status.repo_root, &["rev-parse", "HEAD"], 10).await?;
        if !head_out.status.success() {
            return Err("当前仓库尚无初始提交，无法创建 Checkpoint".to_string());
        }
        commit_hash = String::from_utf8_lossy(&head_out.stdout).trim().to_string();
    }

    let upd = run_git_cmd(&status.repo_root, &["update-ref", &ref_name, &commit_hash], 10).await?;
    if !upd.status.success() {
        return Err(format!("保存快照引用失败: {}", String::from_utf8_lossy(&upd.stderr)));
    }

    Ok(GitCheckpointInfo {
        id,
        label: clean_label,
        ref_name,
        commit_hash,
        branch: status.branch,
        file_count: status.files.len(),
        created_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[tauri::command]
pub async fn git_restore_checkpoint(repo_dir: String, ref_name: String) -> Result<String, String> {
    // Keep the legacy IPC signature, but never restore over files hidden by .gitignore.
    let _ = (repo_dir, ref_name);
    Err("已停用源码快照恢复，以免覆盖本地文件。可在工作台仅回滚对话。".into())
}

#[tauri::command]
pub async fn git_list_worktrees(repo_dir: String) -> Result<Vec<GitWorktreeItem>, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let out = run_git_cmd(&clean_dir, &["worktree", "list", "--porcelain"], 15).await?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let mut cur_path = String::new();
    let mut cur_head = String::new();
    let mut cur_branch = String::new();

    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            if !cur_path.is_empty() {
                items.push(GitWorktreeItem {
                    path: std::mem::take(&mut cur_path),
                    branch: if cur_branch.is_empty() { "(detached)".to_string() } else { std::mem::take(&mut cur_branch) },
                    head: std::mem::take(&mut cur_head),
                    is_main: items.is_empty(),
                });
            }
            cur_path = p.trim().to_string();
        } else if let Some(h) = line.strip_prefix("HEAD ") {
            cur_head = h.trim().chars().take(8).collect();
        } else if let Some(b) = line.strip_prefix("branch ") {
            cur_branch = b.trim().trim_start_matches("refs/heads/").to_string();
        }
    }
    if !cur_path.is_empty() {
        items.push(GitWorktreeItem {
            path: cur_path,
            branch: if cur_branch.is_empty() { "(detached)".to_string() } else { cur_branch },
            head: cur_head,
            is_main: items.is_empty(),
        });
    }
    Ok(items)
}

#[tauri::command]
pub async fn git_create_worktree(repo_dir: String, branch_name: String) -> Result<GitWorktreeItem, String> {
    let status = git_workspace_status(repo_dir).await?;
    if !status.is_git_repo {
        return Err("当前目录不是 Git 仓库".to_string());
    }
    let clean_branch = validate_git_branch_name(&branch_name)?;
    let root_path = std::path::Path::new(&status.repo_root);
    let parent = root_path
        .parent()
        .ok_or_else(|| "无法解析仓库父目录".to_string())?;
    let repo_name = root_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repo");
    let safe_folder = clean_branch.replace('/', "-");
    let wt_dir = parent.join(format!("{repo_name}-worktrees")).join(&safe_folder);
    if let Some(wt_parent) = wt_dir.parent() {
        std::fs::create_dir_all(wt_parent).map_err(|e| format!("创建 worktree 父目录失败: {e}"))?;
    }
    let wt_str = wt_dir.to_string_lossy().to_string();

    let branch_exists = run_git_cmd(
        &status.repo_root,
        &["show-ref", "--verify", "--quiet", &format!("refs/heads/{clean_branch}")],
        10,
    )
    .await
    .map(|o| o.status.success())
    .unwrap_or(false);

    let add_out = if branch_exists {
        run_git_cmd(&status.repo_root, &["worktree", "add", &wt_str, &clean_branch], 30).await?
    } else {
        run_git_cmd(&status.repo_root, &["worktree", "add", "-b", &clean_branch, &wt_str], 30).await?
    };
    if !add_out.status.success() {
        return Err(format!("创建 Worktree 失败: {}", String::from_utf8_lossy(&add_out.stderr).trim()));
    }

    Ok(GitWorktreeItem {
        path: wt_str,
        branch: clean_branch,
        head: "HEAD".to_string(),
        is_main: false,
    })
}

#[tauri::command]
pub async fn git_remove_worktree(repo_dir: String, worktree_path: String, force: Option<bool>) -> Result<String, String> {
    let status = git_workspace_status(repo_dir).await?;
    if !status.is_git_repo {
        return Err("当前目录不是 Git 仓库".to_string());
    }
    let clean_wt = normalize_local_dir(&worktree_path)?;
    if clean_wt == status.repo_root {
        return Err("不能删除主工作树目录".to_string());
    }
    let out = if force.unwrap_or(false) {
        run_git_cmd(&status.repo_root, &["worktree", "remove", "--force", &clean_wt], 20).await?
    } else {
        run_git_cmd(&status.repo_root, &["worktree", "remove", &clean_wt], 20).await?
    };
    if !out.status.success() {
        return Err(format!("删除 Worktree 失败: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok("已安全移除 Worktree".to_string())
}

#[tauri::command]
pub async fn git_commit_all(repo_dir: String, message: String) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let clean_msg = message.trim();
    if clean_msg.is_empty() {
        return Err("提交信息不能为空".to_string());
    }
    let add = run_git_cmd(&clean_dir, &["add", "-A"], 20).await?;
    if !add.status.success() {
        return Err(format!("git add 失败: {}", String::from_utf8_lossy(&add.stderr).trim()));
    }
    let commit = run_git_cmd(&clean_dir, &["commit", "-m", clean_msg], 20).await?;
    if !commit.status.success() {
        let err = String::from_utf8_lossy(&commit.stderr).trim().to_string();
        let out = String::from_utf8_lossy(&commit.stdout).trim().to_string();
        return Err(format!("git commit 失败: {}", if !err.is_empty() { err } else { out }));
    }
    Ok(String::from_utf8_lossy(&commit.stdout).trim().to_string())
}

#[tauri::command]
pub async fn git_discard_file(repo_dir: String, file_path: String, untracked: Option<bool>) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let rel = validate_rel_repo_path(&file_path)?;
    if untracked.unwrap_or(false) {
        let root_canon = std::fs::canonicalize(&clean_dir).map_err(|e| format!("解析仓库目录失败: {e}"))?;
        let target = root_canon.join(&rel);
        let target_canon = std::fs::canonicalize(&target).map_err(|e| format!("解析目标文件失败: {e}"))?;
        if target_canon != target || !target_canon.starts_with(&root_canon) {
            return Err("目标路径包含链接或越界，已拒绝删除".to_string());
        }
        let listed = run_git_cmd(&clean_dir, &["ls-files", "--others", "--exclude-standard", "-z", "--", &rel], 10).await?;
        if !listed.status.success() || listed.stdout != format!("{rel}\0").as_bytes() {
            return Err("文件不是未跟踪项或状态已变化，已拒绝删除".into());
        }
        std::fs::remove_file(&target).map_err(|e| format!("删除未跟踪文件失败: {e}"))?;
        return Ok(format!("已删除未跟踪文件 {rel}"));
    }
    let out = run_git_cmd(&clean_dir, &["checkout", "--", &rel], 15).await?;
    if !out.status.success() {
        return Err(format!("丢弃改动失败: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(format!("已恢复文件 {rel}"))
}

#[tauri::command]
pub fn list_workspace_files_for_mention(project_dir: String, max_files: Option<usize>) -> Result<Vec<String>, String> {
    let clean_dir = normalize_local_dir(&project_dir)?;
    let root = std::path::PathBuf::from(&clean_dir);
    let limit = max_files.unwrap_or(450).clamp(50, 1200);
    let ignore_dirs = [
        ".git", "node_modules", "target", "dist", "build", ".next", ".nuxt",
        ".venv", "venv", "__pycache__", ".idea", ".vscode", "out", "coverage",
    ];
    let mut results = Vec::new();
    let mut stack = vec![root.clone()];

    while let Some(dir) = stack.pop() {
        if results.len() >= limit {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if results.len() >= limit {
                break;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !ignore_dirs.iter().any(|ig| ig.eq_ignore_ascii_case(&name)) {
                    stack.push(path);
                }
            } else if path.is_file() {
                if let Ok(rel) = path.strip_prefix(&root) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if !is_sensitive_workspace_path(&rel_str) {
                        results.push(rel_str);
                    }
                }
            }
        }
    }
    results.sort();
    Ok(results)
}

#[tauri::command]
pub fn read_workspace_file_for_mention(project_dir: String, rel_path: String) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&project_dir)?;
    let rel = validate_rel_repo_path(&rel_path)?;
    if is_sensitive_workspace_path(&rel) {
        return Err("安全策略拦截：禁止将敏感文件（.env / 密钥 / 凭证）注入对话上下文".to_string());
    }
    let root_canon = std::fs::canonicalize(&clean_dir).map_err(|e| format!("解析项目目录失败: {e}"))?;
    let full = root_canon.join(&rel);
    let target_canon = std::fs::canonicalize(&full).map_err(|e| format!("读取引用文件失败: {e}"))?;
    if !target_canon.starts_with(&root_canon) || !target_canon.is_file() {
        return Err("目标文件不存在或超出项目根目录范围".to_string());
    }
    let bytes = std::fs::read(&target_canon).map_err(|e| format!("读取文件内容失败: {e}"))?;
    let max_bytes = 48 * 1024;
    if bytes.len() > max_bytes {
        let snippet = String::from_utf8_lossy(&bytes[..max_bytes]).to_string();
        Ok(format!("{snippet}\n\n... [文件过大，已安全截断至 48KB]"))
    } else {
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }
}


#[cfg(test)]
mod checkpoint_safety_tests {
    use super::*;
    use std::{fs, process::Command};

    #[tokio::test]
    async fn checkpoint_cannot_overwrite_a_now_ignored_file() {
        let root = std::env::temp_dir().join(format!("devnote-checkpoint-{}", rand::random::<u64>()));
        fs::create_dir(&root).unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(&root)
                .args(["-c", "core.hooksPath=/dev/null", "-c", "user.name=Fixture",
                       "-c", "user.email=demo@example.invalid", "-c", "commit.gpgSign=false"])
                .args(args)
                .output().unwrap();
            assert!(out.status.success(), "git {args:?} failed");
            out.stdout
        };
        git(&["init", "-q"]);
        let local = root.join("local.conf");
        fs::write(&local, "tracked before").unwrap();
        git(&["add", "local.conf"]);
        git(&["commit", "-qm", "old"]);
        let cp = "refs/devnote/checkpoints/cp-fixture";
        git(&["update-ref", cp, "HEAD"]);
        fs::write(root.join(".gitignore"), "local.conf\n").unwrap();
        git(&["rm", "--cached", "local.conf"]);
        git(&["add", ".gitignore"]);
        git(&["commit", "-qm", "ignore local settings"]);
        let bytes = b"local only\0\xff";
        fs::write(&local, bytes).unwrap();
        assert!(git(&["status", "--porcelain", "-uall"]).is_empty());
        let head = git(&["rev-parse", "HEAD"]);
        let dir = root.to_string_lossy().to_string();
        let err = git_restore_checkpoint(dir.clone(), cp.into()).await.unwrap_err();
        assert!(err.contains("已停用"));
        assert_eq!(fs::read(&local).unwrap(), bytes);
        assert_eq!(head, git(&["rev-parse", "HEAD"]));
        assert!(git_discard_file(dir.clone(), ".gitignore".into(), Some(true)).await.is_err());
        assert!(git_discard_file(dir.clone(), "local.conf".into(), Some(true)).await.is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(".gitignore", root.join("shortcut")).unwrap();
            assert!(git_discard_file(dir.clone(), "shortcut".into(), Some(true)).await.is_err());
            assert!(root.join(".gitignore").exists());
        }
        fs::write(root.join("discard.txt"), "fixture").unwrap();
        git_discard_file(dir, "discard.txt".into(), Some(true)).await.unwrap();
        assert!(!root.join("discard.txt").exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
