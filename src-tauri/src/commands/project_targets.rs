//! Explicit, desktop-only test picks. Review-only extra folders and chat tools
//! never feed this list. This snapshot detects stale choices, not authorization:
//! the fixed command still needs its own one-use native approval.
use super::git_review::{
    check_review_repo, check_review_repo_with, review_head, review_head_with, scoped_git_roots,
};
use crate::ai_core::task_core::{fingerprint, WorkspaceBinding};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub(super) const STALE: &str = "测试目录、分支或项目清单已变化，请刷新后重新选择";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TestTarget {
    root: String,
    primary: bool,
    revision: String,
}

#[derive(Serialize)]
pub struct TestTargets {
    targets: Vec<TestTarget>,
    limited: bool,
    skipped: usize,
}

fn target_manifest(preset: &str) -> Result<&'static str, String> {
    match preset {
        "maven-test" => Ok("pom.xml"),
        "npm-test" => Ok("package.json"),
        "cargo-test" => Ok("Cargo.toml"),
        _ => Err("只允许选择本地测试预设".into()),
    }
}

fn base_dir(path: &str) -> Result<PathBuf, String> {
    let path = Path::new(path);
    if path.is_symlink() || path.to_string_lossy().chars().any(char::is_control) {
        return Err("请直接选择本地项目目录，不使用链接".into());
    }
    WorkspaceBinding::selected(path)?.cwd(path)
}

fn identity(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|_| STALE)?;
    if meta.file_type().is_symlink() {
        return Err(STALE.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(format!("{}:{}", meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        Ok(format!("{:?}", meta.created().map_err(|_| STALE)?))
    }
}

async fn target_snapshot(base: &Path, root: &Path, name: &str) -> Result<TestTarget, String> {
    if root.canonicalize().as_deref().ok() != Some(root)
        || (root != base && root.parent() != Some(base))
    {
        return Err(STALE.into());
    }
    let path = root.join(name);
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024) {
        return Err(STALE.into());
    }
    let meta = root.join(".git");
    let git = if root != base || meta.exists() || meta.is_symlink() {
        let marker = identity(&meta)?;
        check_review_repo(root).await?;
        format!("{marker}:{:?}", review_head(root).await?)
    } else {
        String::new()
    };
    let mut data = Vec::new();
    fs::File::open(&path)
        .and_then(|f| f.take(1024 * 1024 + 1).read_to_end(&mut data))
        .map_err(|_| STALE)?;
    if data.len() > 1024 * 1024 {
        return Err(STALE.into());
    }
    let revision = fingerprint(
        format!(
            "{}:{}:{}:{}:{}:{git}",
            identity(base)?,
            identity(root)?,
            name,
            identity(&path)?,
            fingerprint(&data)
        )
        .as_bytes(),
    );
    Ok(TestTarget {
        root: root.to_str().ok_or(STALE)?.into(),
        primary: root == base,
        revision,
    })
}

async fn choices(project: &str, preset: &str) -> Result<TestTargets, String> {
    let base = base_dir(project)?;
    let name = target_manifest(preset)?;
    // A non-Git project with a root manifest remains supported.
    let (mut roots, limited) = scoped_git_roots(project, true)?;
    if !roots.contains(&base) {
        roots.insert(0, base.clone());
    }
    let mut result = TestTargets {
        targets: Vec::new(),
        limited,
        skipped: 0,
    };
    for root in roots {
        let file = root.join(name);
        if !file.exists() && !file.is_symlink() {
            continue;
        }
        match target_snapshot(&base, &root, name).await {
            Ok(target) => result.targets.push(target),
            Err(_) => result.skipped += 1,
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn project_test_targets<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    project_dir: String,
    preset: String,
) -> Result<TestTargets, String> {
    if window.label() != "main" {
        return Err("请在主窗口选择测试目录".into());
    }
    choices(&project_dir, &preset).await
}

impl TestTarget {
    pub(super) async fn resolve(
        &self,
        project: &str,
        preset: &str,
    ) -> Result<(WorkspaceBinding, PathBuf), String> {
        let base = base_dir(project)?;
        let path = Path::new(&self.root);
        let name = target_manifest(preset)?;
        if path != base
            && !scoped_git_roots(project, true)?
                .0
                .iter()
                .any(|root| root == path)
        {
            return Err(STALE.into());
        }
        if target_snapshot(&base, path, name).await.as_ref() != Ok(self) {
            return Err(STALE.into());
        }
        let binding = WorkspaceBinding::selected(path)?;
        if binding.cwd(path)? != path {
            return Err(STALE.into());
        }
        Ok((binding, path.to_owned()))
    }
}

const STALE_TASK: &str = "任务仓库或分支已变化，请刷新并重新选仓，未切回整个项目";

/// Presentation data only; deliberately incompatible with a manual TestTarget.
/// The trusted main window supplies the existing project anchor separately.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AgentTarget {
    pub(crate) root: String,
    revision: String,
}

#[derive(Serialize)]
pub struct AgentTargets {
    targets: Vec<AgentTarget>,
    limited: bool,
    skipped: usize,
}

fn task_base(project: &str) -> Result<PathBuf, String> {
    let path = Path::new(project);
    // Compare ancestry without following aliases. Windows canonicalization adds a
    // verbatim drive prefix, so raw strings are not reliable identity checks.
    if !path.is_absolute() || project.trim() != project
        || path.components().any(|c| matches!(c, std::path::Component::ParentDir))
        || path.ancestors().take_while(|p| p.has_root()).any(|p| fs::symlink_metadata(p).map_or(true, |m| {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                const REPARSE_POINT: u32 = 0x0400;
                m.file_attributes() & REPARSE_POINT != 0
            }
            #[cfg(not(windows))]
            m.file_type().is_symlink()
        }))
    {
        return Err("请绑定项目的真实路径，不使用链接或相对路径".into());
    }
    base_dir(project)
}

const UNSUPPORTED_TASK_REPO: &str = "任务仓库只支持普通 Git 工作目录；暂不支持 worktree、链接或 packed refs";

fn task_marker_missing(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

fn plain_stamp(path: &Path, max: u64) -> Result<(String, Vec<u8>), String> {
    let meta = fs::symlink_metadata(path).map_err(|_| STALE_TASK)?;
    if !meta.is_file() || meta.len() > max { return Err(STALE_TASK.into()); }
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
        return Err(STALE_TASK.into());
    }
    let id = identity(path)?;
    let mut bytes = Vec::new();
    fs::File::open(path).and_then(|f| f.take(max + 1).read_to_end(&mut bytes)).map_err(|_| STALE_TASK)?;
    if bytes.len() as u64 > max || identity(path)? != id { return Err(STALE_TASK.into()); }
    Ok((id, bytes))
}

fn task_git_executable() -> Result<PathBuf, String> {
    #[cfg(unix)]
    let candidates = [PathBuf::from("/usr/bin/git")];
    #[cfg(windows)]
    let candidates: Vec<_> = ["ProgramW6432", "ProgramFiles"]
        .iter().filter_map(std::env::var_os).map(PathBuf::from).filter(|p| p.is_absolute())
        .map(|p| p.join("Git").join("cmd").join("git.exe")).collect();
    #[cfg(not(any(unix, windows)))]
    let candidates: [PathBuf;0] = [];
    candidates.into_iter().find(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
        .ok_or_else(|| "未找到系统 Git，单仓任务未启用".to_owned())
}

fn task_metadata_stamp(git: &Path) -> Result<String, String> {
    if ["commondir", "gitdir", "packed-refs", "config.worktree", "objects/info/alternates"]
        .iter().any(|p| !task_marker_missing(&git.join(p)))
    {
        return Err(UNSUPPORTED_TASK_REPO.into());
    }
    for dir in ["refs", "objects", "objects/info"] {
        if !fs::symlink_metadata(git.join(dir)).is_ok_and(|m| m.is_dir()) {
            return Err(UNSUPPORTED_TASK_REPO.into());
        }
    }
    let (head_identity, bytes) = plain_stamp(&git.join("HEAD"), 4096)?;
    let (config_identity, config) = plain_stamp(&git.join("config"), 128 * 1024)?;
    let head = std::str::from_utf8(&bytes).map_err(|_| STALE_TASK)?.trim_end_matches(['\r','\n']);
    let mut loose = String::new();
    if let Some(reference) = head.strip_prefix("ref: ") {
        if !reference.starts_with("refs/heads/") || reference.contains('\\') || reference.chars().any(char::is_control) {
            return Err(UNSUPPORTED_TASK_REPO.into());
        }
        let mut current = git.to_path_buf();
        let components: Vec<_> = Path::new(reference).components().collect();
        for (idx, part) in components.iter().enumerate() {
            let std::path::Component::Normal(name) = part else { return Err(UNSUPPORTED_TASK_REPO.into()); };
            current.push(name);
            let final_part = idx + 1 == components.len();
            if task_marker_missing(&current) { break; } // Unborn branch.
            if final_part {
                let (id, data) = plain_stamp(&current, 4096)?;
                let oid = std::str::from_utf8(&data).map_err(|_| STALE_TASK)?.trim_end_matches(['\r','\n']);
                if !matches!(oid.len(),40 | 64) || !oid.bytes().all(|b|b.is_ascii_hexdigit()) {
                    return Err(UNSUPPORTED_TASK_REPO.into());
                }
                loose = format!("{id}:{}", fingerprint(&data));
            } else if !fs::symlink_metadata(&current).is_ok_and(|m|m.is_dir()) {
                return Err(UNSUPPORTED_TASK_REPO.into());
            }
        }
    } else if !matches!(head.len(),40 | 64) || !head.bytes().all(|b|b.is_ascii_hexdigit()) {
        return Err(UNSUPPORTED_TASK_REPO.into());
    }
    Ok(format!("{head_identity}:{}:{config_identity}:{}:{loose}", fingerprint(&bytes), fingerprint(&config)))
}

async fn task_snapshot(base: &Path, root: &Path) -> Result<AgentTarget, String> {
    let git = root.join(".git");
    let path = root.to_str().ok_or(STALE_TASK)?;
    if (root != base && root.parent() != Some(base))
        || path.trim() != path || path.chars().any(char::is_control)
        || !fs::symlink_metadata(&git).is_ok_and(|m| m.is_dir())
        || [".devnote", ".devnote/settings.json",
            ".devnote/settings.local.json", ".devnote/hooks.json"]
            .iter().any(|name| root.join(name).is_symlink())
    {
        return Err(STALE_TASK.into());
    }
    let stamp = task_metadata_stamp(&git)?;
    let executable = task_git_executable()?;
    let executable = executable.to_str().ok_or(STALE_TASK)?;
    check_review_repo_with(root, executable).await?;
    let head = review_head_with(root, executable).await?;
    if task_metadata_stamp(&git)? != stamp { return Err(STALE_TASK.into()); }
    let revision = fingerprint(format!("task-v2:{:?}:{:?}:{}:{}:{}:{head:?}:{stamp}",
        base, root, identity(base)?, identity(root)?, identity(&git)?).as_bytes());
    Ok(AgentTarget { root: path.to_owned(), revision })
}

async fn task_choices(project: &str) -> Result<AgentTargets, String> {
    let base = task_base(project)?;
    let (roots, limited) = scoped_git_roots(project, true)?;
    let mut result = AgentTargets { targets: Vec::new(), limited, skipped: 0 };
    for root in roots {
        match task_snapshot(&base, &root).await {
            Ok(target) => result.targets.push(target),
            Err(_) => result.skipped += 1,
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn project_agent_targets<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    project_dir: String,
) -> Result<AgentTargets, String> {
    if window.label() != "main" {
        return Err("仅桌面主窗口可选择任务仓库".into());
    }
    task_choices(&project_dir).await
}

/// The model never receives a tool for choosing roots. Retain the immutable
/// pick for this call and verify again on dispatch and after each approval.
#[derive(Clone)]
pub(crate) struct TaskRepo {
    project: String,
    target: AgentTarget,
}

impl TaskRepo {
    pub(crate) async fn bind(
        paths: &[String], target: AgentTarget, desktop_main: bool,
        work_mode: bool, permission: &str, session: Option<&str>,
    ) -> Result<Self, String> {
        let [project] = paths else { return Err(STALE_TASK.into()) };
        if !desktop_main || !work_mode || !matches!(permission, "ask" | "plan")
            || !session.and_then(|s| s.rsplit_once(":run:"))
                .is_some_and(|(thread, turn)| !thread.trim().is_empty() && !turn.trim().is_empty())
        {
            return Err("任务仓库仅限桌面内置编码对话，权限须为逐次审批或只读".into());
        }
        let bound = Self { project: project.clone(), target };
        bound.verify().await?;
        Ok(bound)
    }

    pub(crate) fn root(&self) -> &str { &self.target.root }

    pub(crate) fn maven_snapshot(&self) -> Result<String, String> {
        let root = Path::new(self.root());
        // Maven launcher options and extensions change the reviewed command's
        // effective invocation. The narrow task mode does not use them.
        if root.ancestors().any(|p| !task_marker_missing(&p.join(".mvn"))) {
            return Err("单仓 Maven 测试暂不支持 .mvn 项目配置；没有运行测试".into());
        }
        let (id, bytes) = plain_stamp(&root.join("pom.xml"), 1024 * 1024)
            .map_err(|_| "仅接受所选仓库内的普通 pom.xml，未运行测试".to_owned())?;
        Ok(format!("{id}:{}", fingerprint(&bytes)))
    }

    pub(crate) async fn verify(&self) -> Result<(), String> {
        let base = task_base(&self.project).map_err(|_| STALE_TASK)?;
        let root = Path::new(self.root());
        let (roots, _) = scoped_git_roots(&self.project, true).map_err(|_| STALE_TASK)?;
        if !roots.iter().any(|r| r == root)
            || task_snapshot(&base, root).await.as_ref() != Ok(&self.target) {
            return Err(STALE_TASK.into());
        }
        Ok(())
    }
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
    fn init() -> Fixture {
        let folder = std::env::temp_dir().join(format!("ls-manual-{:x}", rand::random::<u128>()));
        fs::create_dir_all(&folder).unwrap();
        Fixture(folder.canonicalize().unwrap())
    }
    fn repo(path: &Path) {
        fs::create_dir_all(path).unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" }
            )
            .status()
            .unwrap()
            .success());
        fs::write(path.join("pom.xml"), "<project/>").unwrap();
    }

    #[tokio::test]
    async fn task_repo_proves_one_root_and_rechecks_head_and_topology() {
        let root = init();
        let project = root.0.to_str().unwrap().to_owned();
        let api = root.0.join("billing-api");
        let ui = root.0.join("checkout-ui");
        let packed = root.0.join("packed");
        let fake_worktree = root.0.join("worktree");
        let external = init();
        for dir in [&api, &ui, &packed, &external.0, &root.0.join("nested/repo"), &root.0.join("target")] {
            repo(dir);
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&external.0, root.0.join("redirect")).unwrap();
            assert!(task_base(root.0.join("redirect").to_str().unwrap()).is_err());
        }
        fs::write(packed.join(".git/packed-refs"), "# packed refs\n").unwrap();
        fs::create_dir_all(&fake_worktree).unwrap();
        fs::write(fake_worktree.join(".git"), "gitdir: elsewhere\n").unwrap();
        let found = task_choices(&project).await.unwrap();
        assert_eq!(found.targets.len(), 2);
        assert!(found.skipped >= 1);
        let pick = found.targets[1].clone();
        let paths = vec![project.clone()];
        let run = Some("chat:run:7");
        for (main, work, perm, sid) in [
            (false,true,"ask",run), (true,false,"ask",run), (true,true,"accept_edits",run),
            (true,true,"bypass",run), (true,true,"ask",None)
        ] {
            assert!(TaskRepo::bind(&paths,pick.clone(),main,work,perm,sid).await.is_err());
        }
        let other = external.0.to_str().unwrap().to_string();
        let foreign = task_choices(&other).await.unwrap().targets.remove(0);
        assert!(TaskRepo::bind(&paths,foreign,true,true,"ask",run).await.is_err());
        assert!(TaskRepo::bind(&[project.clone(),other],pick.clone(),true,true,"ask",run).await.is_err());
        let (legacy, loose) = super::super::workspace_chat::route_chat_roots(
            Some(paths.clone()), None, true, true, "ask", run,
        ).await.unwrap();
        assert_eq!(legacy, paths);
        assert!(loose.is_none());
        let (dirs, bound) = super::super::workspace_chat::route_chat_roots(
            Some(paths.clone()), Some(pick), true, true, "plan", run,
        ).await.unwrap();
        let bound = bound.unwrap();
        assert_eq!(dirs, vec![bound.root().to_string()]);
        assert_eq!(Path::new(bound.root()), ui);
        assert!(bound.maven_snapshot().is_ok());
        fs::create_dir(root.0.join(".mvn")).unwrap();
        assert!(bound.maven_snapshot().is_err());
        fs::remove_dir(root.0.join(".mvn")).unwrap();
        #[cfg(unix)]
        {
            fs::hard_link(ui.join("pom.xml"),root.0.join("second-pom")).unwrap();
            assert!(bound.maven_snapshot().is_err());
            fs::remove_file(root.0.join("second-pom")).unwrap();
            fs::create_dir_all(ui.join(".git/refs/heads")).unwrap();
            std::os::unix::fs::symlink(external.0.join("pom.xml"),ui.join(".git/refs/heads/main")).unwrap();
            assert!(bound.verify().await.is_err());
            fs::remove_file(ui.join(".git/refs/heads/main")).unwrap();
        }
        fs::write(ui.join(".git/HEAD"), "ref: refs/heads/other\n").unwrap();
        assert!(bound.verify().await.is_err());
        let bound = TaskRepo::bind(&paths,found.targets[0].clone(),true,true,"ask",run).await.unwrap();
        fs::rename(&api,root.0.join("was-api")).unwrap();
        repo(&api);
        assert!(bound.verify().await.is_err());
        repo(&root.0);
        let primary = task_choices(&project).await.unwrap().targets.into_iter().find(|t|t.root==project).unwrap();
        assert_eq!(TaskRepo::bind(&paths,primary,true,true,"ask",run).await.unwrap().root(),project);
    }

    #[tokio::test]
    async fn direct_repos_only_and_manifest_never_grants_other_presets() {
        let root = init();
        let project = root.0.to_str().unwrap();
        let api = root.0.join("billing-api");
        let ui = root.0.join("checkout-ui");
        let external = init();
        for dir in [
            &api,
            &ui,
            &external.0,
            &root.0.join("nested/repos"),
            &root.0.join(".private"),
            &root.0.join("target"),
        ] {
            repo(dir);
        }
        fs::create_dir(root.0.join("broken")).unwrap();
        fs::create_dir(root.0.join("broken/.git")).unwrap();
        fs::write(root.0.join("broken/pom.xml"), "not a repo").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&external.0, root.0.join("redirect")).unwrap();
        let found = choices(project, "maven-test").await.unwrap();
        assert_eq!(found.skipped, 1);
        assert_eq!(found.targets.len(), 2);
        let picked = &found.targets[0];
        assert_eq!(picked.resolve(project, "maven-test").await.unwrap().1, api);
        assert!(picked.resolve(project, "status").await.is_err());
        assert!(picked.resolve(project, "npm-test").await.is_err());
        assert!(picked
            .resolve(external.0.to_str().unwrap(), "maven-test")
            .await
            .is_err());
        let mut spoof = picked.clone();
        spoof.root = external.0.to_str().unwrap().into();
        assert!(spoof.resolve(project, "maven-test").await.is_err());
        assert!(choices(project, "cargo-test")
            .await
            .unwrap()
            .targets
            .is_empty());
        assert!(choices(project, "not-a-preset").await.is_err());
        fs::write(api.join("pom.xml"), "changed after picker").unwrap();
        assert!(picked.resolve(project, "maven-test").await.is_err());
        fs::write(ui.join(".git/HEAD"), "ref: refs/heads/other\n").unwrap();
        assert!(found.targets[1]
            .resolve(project, "maven-test")
            .await
            .is_err());
        let refreshed = choices(project, "maven-test").await.unwrap();
        fs::rename(ui.join(".git"), ui.join(".oldgit")).unwrap();
        assert!(refreshed.targets[1]
            .resolve(project, "maven-test")
            .await
            .is_err());
        #[cfg(unix)]
        {
            fs::rename(&api, root.0.join("old-api")).unwrap();
            std::os::unix::fs::symlink(&external.0, &api).unwrap();
            assert!(refreshed.targets[0]
                .resolve(project, "maven-test")
                .await
                .is_err());
        }
    }

    #[tokio::test]
    async fn standalone_project_remains_available_but_never_follows_manifest_links() {
        let root = init();
        let project = root.0.to_str().unwrap();
        assert!(choices(project, "maven-test")
            .await
            .unwrap()
            .targets
            .is_empty());
        fs::write(root.0.join("pom.xml"), "project").unwrap();
        let listed = choices(project, "maven-test").await.unwrap();
        assert_eq!(listed.targets.len(), 1);
        assert!(listed.targets[0].primary);
        assert_eq!(
            listed.targets[0]
                .resolve(project, "maven-test")
                .await
                .unwrap()
                .1,
            root.0
        );
        #[cfg(unix)]
        {
            fs::rename(root.0.join("pom.xml"), root.0.join("real.xml")).unwrap();
            std::os::unix::fs::symlink("real.xml", root.0.join("pom.xml")).unwrap();
            assert!(choices(project, "maven-test")
                .await
                .unwrap()
                .targets
                .is_empty());
            assert!(listed.targets[0]
                .resolve(project, "maven-test")
                .await
                .is_err());
        }
    }
}
