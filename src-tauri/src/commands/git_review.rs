//! Read-only desktop changes. A preview references a bounded server-side snapshot,
//! never a caller-supplied file path, shell command, or chat context.
use super::{build_platform_command, Mutex, Serialize, State};
use crate::ai_core::approval::{is_sensitive_file, sanitized_child_env};
use std::{
    collections::VecDeque,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::io::AsyncReadExt;

const REVIEW_LIMIT: usize = 256 * 1024;
const MAX_REVIEW_REPOS: usize = 32;
const MAX_REVIEW_FILES: usize = 1200;
const EXPIRED: &str = "变更列表已过期，请刷新";
const BLOCKED: &str = "敏感文件、链接或路径越界，不能预览";

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewEntry {
    path: String,
    previous: Option<String>,
    side: &'static str,
    status: char,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRepo {
    root: String,
    branch: String,
    files: Vec<ReviewEntry>,
    hidden: usize,
    ticket: String,
    issue: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ReviewIndex {
    repos: Vec<ReviewRepo>,
    limited: bool,
}

#[derive(Debug, Serialize)]
pub struct ReviewPatch {
    text: String,
    hint: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReviewHead {
    reference: Option<String>,
    oid: Option<String>,
}

impl ReviewHead {
    fn label(&self) -> String {
        if let Some(reference) = &self.reference {
            return reference
                .strip_prefix("refs/heads/")
                .unwrap_or(reference)
                .to_owned();
        }
        self.oid
            .as_deref()
            .unwrap_or_default()
            .chars()
            .take(7)
            .collect()
    }
}

struct ReviewSnapshot {
    ticket: String,
    root: PathBuf,
    head: ReviewHead,
    entries: Vec<ReviewEntry>,
    at: Instant,
}

#[derive(Default)]
pub struct ReviewRegistry(Mutex<VecDeque<ReviewSnapshot>>);

impl ReviewRegistry {
    fn remember(
        &self,
        root: &Path,
        head: ReviewHead,
        entries: &[ReviewEntry],
    ) -> Result<String, String> {
        let ticket = format!("{:032x}", rand::random::<u128>());
        let mut registry = self.0.lock().map_err(|_| EXPIRED)?;
        while registry.len() >= MAX_REVIEW_REPOS * 3 {
            registry.pop_front();
        }
        registry.push_back(ReviewSnapshot {
            ticket: ticket.clone(),
            root: root.to_owned(),
            head,
            entries: entries.to_vec(),
            at: Instant::now(),
        });
        Ok(ticket)
    }

    fn lookup(
        &self,
        ticket: &str,
        row: usize,
    ) -> Result<(PathBuf, ReviewHead, ReviewEntry), String> {
        let records = self.0.lock().map_err(|_| EXPIRED)?;
        let snapshot = records
            .iter()
            .find(|s| s.ticket == ticket && s.at.elapsed().as_secs() < 900)
            .ok_or(EXPIRED)?;
        Ok((
            snapshot.root.clone(),
            snapshot.head.clone(),
            snapshot.entries.get(row).ok_or(EXPIRED)?.clone(),
        ))
    }
}

fn review_component_ok(part: &str) -> bool {
    !part.is_empty()
        && !part.chars().any(char::is_control)
        && !is_sensitive_file(Path::new(part))
        && !matches!(
            part.to_ascii_lowercase().as_str(),
            "." | ".."
                | ".git"
                | ".ssh"
                | ".gnupg"
                | ".npmrc"
                | ".netrc"
                | ".pypirc"
                | ".aws"
                | ".kube"
                | "id_dsa"
                | "id_ecdsa"
                | "authorized_keys"
        )
        && !part.to_ascii_lowercase().ends_with(".keystore")
}

fn review_path_ok(root: &Path, rel: &str) -> bool {
    if rel.is_empty() || rel.len() > 4096 || rel.contains(['\\', ':']) {
        return false;
    }
    let mut target = root.to_owned();
    for part in rel.split('/') {
        if !review_component_ok(part) {
            return false;
        }
        target.push(part);
        match target.symlink_metadata() {
            Ok(md) => {
                if md.is_symlink() || (!md.is_file() && !md.is_dir()) {
                    return false;
                }
                #[cfg(unix)]
                if md.is_file() && std::os::unix::fs::MetadataExt::nlink(&md) > 1 {
                    return false;
                }
                #[cfg(windows)]
                if std::os::windows::fs::MetadataExt::file_attributes(&md) & 0x400 != 0 {
                    return false;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (), // deleted files
            Err(_) => return false,
        }
    }
    true
}

// Stay inside the picker/project directory. Never walk up to a parent repository.
pub(super) fn scoped_git_roots(input: &str, include_children: bool) -> Result<(Vec<PathBuf>, bool), String> {
    let picked = Path::new(input);
    if !picked.is_absolute() || !picked.is_dir() || picked.is_symlink() {
        return Err("目录不可用，请重新选择本地仓库".into());
    }
    let base = picked.canonicalize().map_err(|_| "无法打开该目录")?;
    if base.parent().is_none() {
        return Err("请选择项目目录，而不是磁盘根目录".into());
    }
    let mut roots = Vec::new();
    let mut limited = false;
    if base.join(".git").exists() {
        roots.push(base.clone());
    }
    if include_children {
        for (idx, entry) in fs::read_dir(&base)
            .map_err(|_| "无法读取项目目录")?
            .enumerate()
        {
            if idx >= 2048 || roots.len() >= MAX_REVIEW_REPOS {
                limited = true;
                break;
            }
            let Ok(entry) = entry else {
                limited = true;
                continue;
            };
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.starts_with('.')
                || !review_component_ok(name)
                || matches!(
                    name,
                    "target" | "dist" | "node_modules" | "build" | "vendor"
                )
                || !entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                continue;
            }
            let path = entry.path();
            if path.join(".git").exists()
                && path.canonicalize().is_ok_and(|p| p.parent() == Some(&base))
            {
                roots.push(path);
            }
        }
    }
    roots.sort();
    roots.dedup();
    Ok((roots, limited))
}

fn review_candidates(input: &str, include_children: bool) -> Result<(Vec<PathBuf>, bool), String> {
    let (roots, limited) = scoped_git_roots(input, include_children)?;
    if roots.is_empty() {
        return Err(if include_children {
            "本目录及其直属子目录没有可审阅的 Git 仓库，请添加仓库根目录"
        } else {
            "所选目录不是 Git 仓库根目录"
        }
        .into());
    }
    Ok((roots, limited))
}

async fn review_git(root: &Path, args: &[&str], allow_missing: bool) -> Result<String, String> {
    review_git_with(root, args, allow_missing, "git").await
}

async fn review_git_with(root: &Path, args: &[&str], allow_missing: bool, executable: &str) -> Result<String, String> {
    let mut cmd = build_platform_command(executable);
    cmd.current_dir(root)
        .env_clear()
        .envs(sanitized_child_env().into_iter().filter(|(k, _)| {
            matches!(
                k.to_ascii_uppercase().as_str(),
                "PATH" | "HOME" | "SYSTEMROOT" | "TEMP" | "TMP" | "TMPDIR" | "USERPROFILE"
            )
        }))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("LC_ALL", "C")
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.quotePath=false",
            "-c",
            "color.ui=false",
            "-c",
            "diff.ignoreSubmodules=all",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true);
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut child = cmd.spawn().map_err(|_| "无法启动本机 Git")?;
        let mut bytes = Vec::new();
        child
            .stdout
            .take()
            .ok_or("无法读取 Git 结果")?
            .take(REVIEW_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| "无法读取 Git 结果")?;
        if bytes.len() > REVIEW_LIMIT {
            return Err("内容超过 256 KiB，请在本地 Git 查看".into());
        }
        let status = child.wait().await.map_err(|_| "读取 Git 状态失败")?;
        if !status.success() && !(allow_missing && status.code() == Some(1)) {
            return Err("Git 检查失败，请确认仓库仍可访问".into());
        }
        String::from_utf8(bytes).map_err(|_| "非 UTF-8 内容，无法显示文本差异".to_owned())
    })
    .await
    .map_err(|_| "Git 检查超时，请稍后重试")?
}

pub(super) async fn check_review_repo(root: &Path) -> Result<(), String> {
    check_review_repo_with(root, "git").await
}

pub(super) async fn check_review_repo_with(root: &Path, executable: &str) -> Result<(), String> {
    if root.canonicalize().ok().as_deref() != Some(root) || root.join(".git").is_symlink() {
        return Err("仓库路径已更改或为链接".into());
    }
    let base = review_git_with(root, &["rev-parse", "--show-toplevel"], false, executable).await?;
    if Path::new(base.trim_end_matches(['\r', '\n']))
        .canonicalize()
        .ok()
        .as_deref()
        != Some(root)
    {
        return Err("只能审阅已选择的仓库根目录".into());
    }
    // Even read-only status/diff may invoke a repository-defined clean filter.
    if !review_git_with(
        root,
        &[
            "config",
            "--name-only",
            "--get-regexp",
            r"^filter\..*\.(clean|process)$",
        ],
        true,
        executable,
    )
    .await?
    .is_empty()
    {
        return Err("仓库配置了本地 Git 过滤器，未自动运行".into());
    }
    Ok(())
}

async fn review_entries(root: &Path) -> Result<(Vec<ReviewEntry>, usize), String> {
    let raw = review_git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=all",
            "--renames",
        ],
        false,
    )
    .await?;
    let mut items = raw.split_terminator('\0');
    let mut result = Vec::new();
    let mut hidden = 0;
    while let Some(entry) = items.next() {
        let code = entry.get(..2).ok_or("Git 状态不完整")?;
        let path = entry.get(3..).ok_or("Git 路径不完整")?;
        let old = if code.contains(['R', 'C']) {
            Some(items.next().ok_or("重命名路径不完整")?)
        } else {
            None
        };
        if !review_path_ok(root, path) || old.is_some_and(|s| !review_path_ok(root, s)) {
            hidden += 1;
            continue;
        }
        let mut push = |side, status| {
            result.push(ReviewEntry {
                path: path.to_owned(),
                previous: old
                    .filter(|_| matches!(status, 'R' | 'C'))
                    .map(String::from),
                side,
                status,
            })
        };
        match code {
            "??" => push("untracked", '?'),
            "UU" | "AA" | "DD" | "AU" | "UA" | "DU" | "UD" => push("conflict", 'U'),
            _ => {
                let [x, y] = [code.as_bytes()[0] as char, code.as_bytes()[1] as char];
                if x != ' ' {
                    push("staged", x);
                }
                if y != ' ' {
                    push("unstaged", y);
                }
            }
        }
        if result.len() > MAX_REVIEW_FILES {
            return Err("改动超过 1200 项，请用本地 Git 分批查看".into());
        }
    }
    Ok((result, hidden))
}

pub(super) async fn review_head(root: &Path) -> Result<ReviewHead, String> {
    review_head_with(root, "git").await
}

pub(super) async fn review_head_with(root: &Path, executable: &str) -> Result<ReviewHead, String> {
    let reference = review_git_with(root, &["symbolic-ref", "--quiet", "HEAD"], true, executable).await?;
    let oid = review_git_with(
        root,
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
        true,
        executable,
    )
    .await?;
    let line = |s: String| {
        let s = s.trim_end_matches(['\r', '\n']);
        (!s.is_empty()).then(|| s.to_owned())
    };
    let head = ReviewHead {
        reference: line(reference),
        oid: line(oid),
    };
    // Unborn branches still have a symbolic reference; detached HEAD needs an object.
    if head.reference.is_none() && head.oid.is_none() {
        return Err("无法读取当前分支或提交".into());
    }
    Ok(head)
}

async fn check_review_head(root: &Path, expected: &ReviewHead) -> Result<(), String> {
    if review_head(root).await.as_ref() == Ok(expected) {
        Ok(())
    } else {
        Err(EXPIRED.into())
    }
}

async fn review_one(root: &Path, store: &ReviewRegistry) -> Result<ReviewRepo, String> {
    check_review_repo(root).await?;
    let head = review_head(root).await?;
    let (files, hidden) = review_entries(root).await?;
    check_review_head(root, &head).await?;
    let branch = head.label();
    let ticket = store.remember(root, head, &files)?;
    Ok(ReviewRepo {
        root: root.display().to_string(),
        branch,
        files,
        hidden,
        ticket,
        issue: None,
    })
}

async fn list_review(
    source: &str,
    children: bool,
    store: &ReviewRegistry,
) -> Result<ReviewIndex, String> {
    let (roots, limited) = review_candidates(source, children)?;
    let mut repos = Vec::new();
    for root in roots {
        match review_one(&root, store).await {
            Ok(repo) => repos.push(repo),
            Err(e) => repos.push(ReviewRepo {
                root: root.display().to_string(),
                branch: String::new(),
                files: Vec::new(),
                hidden: 0,
                ticket: String::new(),
                issue: Some(e),
            }),
        }
    }
    Ok(ReviewIndex { repos, limited })
}

#[tauri::command]
pub async fn git_review_index(
    source: String,
    children: bool,
    store: State<'_, ReviewRegistry>,
) -> Result<ReviewIndex, String> {
    list_review(&source, children, &store).await
}

fn preview_new_file(root: &Path, rel: &str) -> Result<String, String> {
    let p = root.join(rel);
    if !p.is_file() || p.canonicalize().ok().as_ref() != Some(&p) {
        return Err(BLOCKED.into());
    }
    let mut raw = Vec::new();
    fs::File::open(&p)
        .map_err(|_| EXPIRED)?
        .take(REVIEW_LIMIT as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| EXPIRED)?;
    if raw.len() > REVIEW_LIMIT {
        return Err("新文件超过 256 KiB，请在编辑器中打开".into());
    }
    if raw.contains(&0) {
        return Err("二进制文件，不提供文本预览".into());
    }
    let text = String::from_utf8(raw).map_err(|_| "非 UTF-8 文件，不提供文本预览")?;
    if text.is_empty() {
        return Ok(String::new());
    }
    let mut patch = format!("@@ -0,0 +1,{} @@\n", text.lines().count());
    for line in text.lines() {
        patch.push('+');
        patch.push_str(line);
        patch.push('\n');
    }
    if !text.ends_with('\n') {
        patch.push_str("\\ No newline at end of file\n");
    }
    Ok(patch)
}

async fn load_review_patch(
    store: &ReviewRegistry,
    ticket: &str,
    row: usize,
) -> Result<ReviewPatch, String> {
    let (root, head, file) = store.lookup(ticket, row)?;
    check_review_repo(&root).await?;
    check_review_head(&root, &head).await?;
    if !review_path_ok(&root, &file.path)
        || file
            .previous
            .as_ref()
            .is_some_and(|p| !review_path_ok(&root, p))
    {
        return Err(BLOCKED.into());
    }
    if !review_entries(&root).await?.0.contains(&file) {
        return Err(EXPIRED.into());
    }
    let text = match file.side {
        "conflict" => return Err("合并冲突尚未解决，请在编辑器中对照三方版本".into()),
        "untracked" => preview_new_file(&root, &file.path)?,
        _ => {
            let mut args = vec![
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--ignore-submodules=all",
                "--find-renames",
                "--unified=3",
                "--no-relative",
            ];
            if file.side == "staged" {
                args.push("--cached");
            }
            args.push("--");
            if let Some(ref old) = file.previous {
                args.push(old);
            }
            args.push(&file.path);
            review_git(&root, &args, false).await?
        }
    };
    // Git runs against the working repository, not a byte copy. Never return a
    // preview that completed after the repository moved to a different HEAD.
    check_review_head(&root, &head).await?;
    if text.contains('\0')
        || text
            .lines()
            .any(|s| s.starts_with("Binary files ") || s.starts_with("GIT binary patch"))
    {
        return Err("二进制文件，不提供文本预览".into());
    }
    if text.lines().count() > 3000 {
        return Err("差异超过 3000 行，请在本地 Git 查看".into());
    }
    let hint = if text.lines().any(|s| s.starts_with("@@ ")) {
        None
    } else if file.previous.is_some() {
        Some("仅路径变更，无文本差异".to_owned())
    } else if matches!(file.status, '?' | 'A' | 'D') {
        Some("空文件，无文本差异".to_owned())
    } else {
        Some("文件属性已变更，或当前没有文本差异".to_owned())
    };
    Ok(ReviewPatch { text, hint })
}

#[tauri::command]
pub async fn git_review_patch(
    ticket: String,
    row: usize,
    store: State<'_, ReviewRegistry>,
) -> Result<ReviewPatch, String> {
    load_review_patch(&store, &ticket, row).await
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn local_git(root: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            ok.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&ok.stderr)
        );
    }

    #[tokio::test]
    async fn review_ticket_expires_when_branch_or_head_changes_but_not_when_dirty_content_changes()
    {
        let root =
            std::env::temp_dir().join(format!("ls-review-head-{:x}", rand::random::<u128>()));
        let _cleanup = Fixture(root.clone());
        fs::create_dir_all(&root).unwrap();
        local_git(&root, &["init", "-q", "-b", "main"]);
        let root = root.canonicalize().unwrap();
        let file = root.join("work.txt");
        fs::write(&file, "base\n").unwrap();
        local_git(&root, &["add", "--", "work.txt"]);
        local_git(&root, &["commit", "-qm", "base"]);
        fs::write(&file, "work first\n").unwrap();
        let store = ReviewRegistry::default();
        let index_path = root.join(".git/index");
        let before = fs::read(&index_path).unwrap();
        let main = review_one(&root, &store).await.unwrap();
        assert_eq!(main.branch, "main");
        assert_eq!(main.files.len(), 1);
        assert_eq!(main.files[0].side, "unstaged");

        // Do not freeze dirty bytes: an unchanged HEAD may show updated local edits.
        fs::write(&file, "work unchanged branch\n").unwrap();
        assert!(load_review_patch(&store, &main.ticket, 0)
            .await
            .unwrap()
            .text
            .contains("+work unchanged branch"));
        assert_eq!(fs::read(&index_path).unwrap(), before);
        let original_oid = review_head(&root).await.unwrap().oid;

        local_git(&root, &["switch", "-qc", "feature"]);
        assert_eq!(review_head(&root).await.unwrap().oid, original_oid);
        assert_eq!(
            load_review_patch(&store, &main.ticket, 0)
                .await
                .unwrap_err(),
            EXPIRED
        );
        let feature = review_one(&root, &store).await.unwrap();
        assert_eq!(feature.branch, "feature");
        assert_eq!(feature.files, main.files);
        assert!(load_review_patch(&store, &feature.ticket, 0).await.is_ok());

        // Advancing a branch with an empty commit leaves the dirty row unchanged.
        local_git(&root, &["commit", "-qm", "advance", "--allow-empty"]);
        assert_eq!(
            load_review_patch(&store, &feature.ticket, 0)
                .await
                .unwrap_err(),
            EXPIRED
        );
        let advanced = review_one(&root, &store).await.unwrap();
        assert_eq!(advanced.files, main.files);
        local_git(&root, &["switch", "-q", "--detach", "HEAD"]);
        let detached_head = review_head(&root).await.unwrap();
        assert_eq!(detached_head.reference, None);
        assert_eq!(
            load_review_patch(&store, &advanced.ticket, 0)
                .await
                .unwrap_err(),
            EXPIRED
        );
        let detached = review_one(&root, &store).await.unwrap();
        assert_eq!(detached.branch, detached_head.label());
        let before = fs::read(&index_path).unwrap();
        assert!(load_review_patch(&store, &detached.ticket, 0)
            .await
            .unwrap()
            .text
            .contains("+work unchanged branch"));
        assert_eq!(fs::read(&file).unwrap(), b"work unchanged branch\n");
        assert_eq!(fs::read(&index_path).unwrap(), before);
    }

    #[tokio::test]
    async fn unborn_tickets_invalidate_on_branch_rename_and_first_commit() {
        let root =
            std::env::temp_dir().join(format!("ls-review-unborn-{:x}", rand::random::<u128>()));
        let _cleanup = Fixture(root.clone());
        fs::create_dir_all(&root).unwrap();
        local_git(&root, &["init", "-q", "-b", "main"]);
        let root = root.canonicalize().unwrap();
        fs::write(root.join("work.txt"), "untracked\n").unwrap();
        let store = ReviewRegistry::default();
        let main = review_one(&root, &store).await.unwrap();
        assert_eq!(main.branch, "main");
        assert_eq!(review_head(&root).await.unwrap().oid, None);
        assert!(load_review_patch(&store, &main.ticket, 0)
            .await
            .unwrap()
            .text
            .contains("+untracked"));
        assert!(!root.join(".git/index").exists());

        local_git(&root, &["symbolic-ref", "HEAD", "refs/heads/first"]);
        let first = review_one(&root, &store).await.unwrap();
        assert_eq!(first.branch, "first");
        assert_eq!(first.files, main.files);
        assert_eq!(
            load_review_patch(&store, &main.ticket, 0)
                .await
                .unwrap_err(),
            EXPIRED
        );
        local_git(&root, &["commit", "-qm", "first", "--allow-empty"]);
        let committed = review_one(&root, &store).await.unwrap();
        assert_eq!(committed.branch, first.branch);
        assert_eq!(committed.files, first.files);
        assert_eq!(
            load_review_patch(&store, &first.ticket, 0)
                .await
                .unwrap_err(),
            EXPIRED
        );
        assert!(load_review_patch(&store, &committed.ticket, 0)
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn real_repos_keep_stages_distinct_and_do_not_mutate_index() {
        let root = std::env::temp_dir().join(format!("ls-review-{:x}", rand::random::<u128>()));
        let _cleanup = Fixture(root.clone());
        let file = "src/同名 example.ts";
        let mut before = Vec::new();
        for repo in ["app", "core", "empty"] {
            let path = root.join(repo);
            fs::create_dir_all(path.join("src")).unwrap();
            local_git(&path, &["init", "-q"]);
            if repo == "empty" {
                continue;
            }
            let write = |state: &str| {
                fs::write(
                    path.join(file),
                    format!("{repo}-{state}\n1\n2\n3\n4\n5\n6\n7\n8\n9\n{state}\n"),
                )
                .unwrap()
            };
            write("head");
            local_git(&path, &["add", "--", file]);
            local_git(&path, &["commit", "-qm", "base"]);
            write("staged");
            local_git(&path, &["add", "--", file]);
            write("work");
            fs::write(path.join(".env"), "private test fixture").unwrap();
            fs::write(path.join("new.txt"), "<b>new</b>\n").unwrap();
            fs::write(path.join("image.bin"), [0, 1, 2]).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(path.join(".env"), path.join("alias.txt")).unwrap();
            before.push(fs::read(path.join(".git/index")).unwrap());
        }
        fs::create_dir_all(root.join("broken/.git")).unwrap();
        let store = ReviewRegistry::default();
        let snap = list_review(root.to_str().unwrap(), true, &store)
            .await
            .unwrap();
        assert_eq!(snap.repos.len(), 4);
        assert!(!snap.limited);
        for (id, repo) in ["app", "core"].iter().enumerate() {
            let item = snap
                .repos
                .iter()
                .find(|r| Path::new(&r.root).ends_with(repo))
                .unwrap();
            assert!(item.issue.is_none(), "{:?}", item.issue);
            assert!(item.hidden >= 1);
            assert!(item
                .files
                .iter()
                .all(|f| !matches!(f.path.as_str(), ".env" | "alias.txt")));
            let row = |name: &str, side: &str| {
                item.files
                    .iter()
                    .position(|x| x.path == name && x.side == side)
                    .unwrap()
            };
            let staged = load_review_patch(&store, &item.ticket, row(file, "staged"))
                .await
                .unwrap();
            let work = load_review_patch(&store, &item.ticket, row(file, "unstaged"))
                .await
                .unwrap();
            assert!(
                staged.text.contains(&format!("-{repo}-head"))
                    && staged.text.contains(&format!("+{repo}-staged"))
                    && !staged.text.contains("-work")
            );
            assert!(
                work.text.contains(&format!("-{repo}-staged"))
                    && work.text.contains(&format!("+{repo}-work"))
            );
            assert_eq!(
                work.text.lines().filter(|s| s.starts_with("@@ ")).count(),
                2
            );
            assert!(
                load_review_patch(&store, &item.ticket, row("image.bin", "untracked"))
                    .await
                    .is_err()
            );
            assert!(
                load_review_patch(&store, &item.ticket, row("new.txt", "untracked"))
                    .await
                    .unwrap()
                    .text
                    .contains("+<b>new</b>")
            );
            assert!(load_review_patch(&store, &item.ticket, usize::MAX)
                .await
                .is_err());
            assert_eq!(
                fs::read(root.join(repo).join(".git/index")).unwrap(),
                before[id]
            );
            fs::remove_file(root.join(repo).join("new.txt")).unwrap();
            assert!(
                load_review_patch(&store, &item.ticket, row("new.txt", "untracked"))
                    .await
                    .is_err()
            );
        }
        assert!(snap
            .repos
            .iter()
            .any(|r| r.root.ends_with("empty") && r.issue.is_none() && r.files.is_empty()));
        assert!(snap
            .repos
            .iter()
            .any(|r| r.root.ends_with("broken") && r.issue.is_some()));
        assert!(
            list_review(root.join("app/src").to_str().unwrap(), false, &store)
                .await
                .is_err()
        );
        assert!(
            list_review(root.join("missing").to_str().unwrap(), true, &store)
                .await
                .is_err()
        );
        assert!(load_review_patch(&store, "not-a-ticket", 0).await.is_err());
        for p in [
            "../file",
            "/file",
            ".git/index",
            "a/.env.local",
            "secret/f",
            "abc.key",
            "a\\file",
            "C:/abs",
        ] {
            assert!(!review_path_ok(&root, p), "{p}");
        }
    }
}
