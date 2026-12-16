//! Desktop-local Git and approved project test presets. No caller supplied commands or flags.
use super::*;
use crate::ai_core::{
    runner::{run_streaming, RunResult},
    task_core::{
        fingerprint, AgentTestPhase, ApprovalTicket, LocalAction, LocalActionRequest, TaskEvent, TaskOwner,
        TaskReceipt, TaskRuntime, WorkspaceBinding, WorkspaceTask,
    },
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

fn check_args(preset: &str) -> Result<&'static [&'static str], String> {
    match preset {
        "status" => Ok(&[
            "status",
            "--short",
            "--branch",
            "--ignore-submodules=all",
            "--",
            ".",
        ]),
        "history" => Ok(&["log", "-8", "--oneline", "--no-show-signature", "--", "."]),
        "changes" => Ok(&[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--stat",
            "HEAD",
            "--",
            ".",
        ]),
        "check" => Ok(&[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--check",
            "HEAD",
            "--",
            ".",
        ]),
        _ => Err("只允许执行面板列出的 Git 检查".into()),
    }
}

async fn inspect_project_action(
    action: &LocalAction,
    stop: watch::Receiver<bool>,
    on_chunk: impl Fn(bool, &[u8]) + Sync,
) -> Result<RunResult, String> {
    let mut cmd = tokio::process::Command::new(&action.executable);
    cmd.env_clear()
        .envs(
            crate::ai_core::approval::sanitized_child_env()
                .into_iter()
                .filter(|(k, _)| {
                    matches!(
                        k.to_ascii_uppercase().as_str(),
                        "PATH"
                            | "HOME"
                            | "SYSTEMROOT"
                            | "TEMP"
                            | "TMP"
                            | "TMPDIR"
                            | "LANG"
                            | "USERPROFILE"
                    )
                }),
        )
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .args([
            "--no-pager",
            "-c",
            "color.ui=false",
            "-c",
            "core.quotePath=false",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "diff.ignoreSubmodules=all",
            "-c",
            "log.showSignature=false",
        ])
        .args(&action.argv);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    run_streaming(
        cmd,
        &action.cwd,
        Duration::from_secs(30),
        Some(stop),
        on_chunk,
    )
    .await
}

struct ProjectTest {
    cwd: PathBuf,
    program: PathBuf,
    args: &'static [&'static str],
    manifest: &'static str,
}

fn test_plan(root: &Path, preset: &str) -> Result<ProjectTest, String> {
    let (tool, manifest, args): (&str, &str, &[&str]) = match preset {
        "npm-test" => ("npm", "package.json", &["--offline", "test"]),
        "cargo-test" => ("cargo", "Cargo.toml", &["test", "--offline", "--locked"]),
        "maven-test" => ("mvn", "pom.xml", &["-o", "test"]),
        _ => return Err("不支持的测试类型".into()),
    };
    if !root.is_absolute() || !root.is_dir() {
        return Err("请先选择项目目录".into());
    }
    let cwd = root
        .canonicalize()
        .map_err(|e| format!("打开目录失败：{e}"))?;
    if cwd.parent().is_none() || !cwd.join(manifest).is_file() {
        return Err(format!("所选目录未找到 {manifest}，没有运行测试"));
    }
    let program = crate::ai_engine::resolve_executable(tool)
        .filter(|p| p.is_absolute() && !p.starts_with(&cwd))
        .ok_or_else(|| format!("未找到已安装的 {tool}，没有运行测试"))?;
    Ok(ProjectTest {
        cwd,
        program,
        args,
        manifest,
    })
}

async fn run_confirmed_test(
    plan: ProjectTest,
    stop: watch::Receiver<bool>,
    on_chunk: impl Fn(bool, &[u8]) + Sync,
) -> Result<RunResult, String> {
    let mut cmd = tokio::process::Command::new(&plan.program);
    let mut path: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| {
            std::env::split_paths(&p)
                .filter(|s| s.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    if let Some(bin) = plan.program.parent() {
        path.insert(0, bin.to_path_buf());
    }
    cmd.args(plan.args)
        .env_clear()
        .envs(
            crate::ai_core::approval::sanitized_child_env()
                .into_iter()
                .filter(|(k, _)| {
                    matches!(
                        k.to_ascii_uppercase().as_str(),
                        "HOME"
                            | "USER"
                            | "USERPROFILE"
                            | "SYSTEMROOT"
                            | "TEMP"
                            | "TMP"
                            | "TMPDIR"
                            | "LANG"
                            | "JAVA_HOME"
                            | "CARGO_HOME"
                            | "RUSTUP_HOME"
                            | "APPDATA"
                            | "LOCALAPPDATA"
                            | "COMSPEC"
                            | "PATHEXT"
                    )
                }),
        )
        .env(
            "PATH",
            std::env::join_paths(path).map_err(|e| e.to_string())?,
        )
        .env("CI", "true")
        .env("npm_config_update_notifier", "false")
        .env("npm_config_audit", "false");
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    crate::ai_core::runner::run_streaming(
        cmd,
        &plan.cwd,
        Duration::from_secs(180),
        Some(stop),
        on_chunk,
    )
    .await
}

enum CheckKind {
    Git,
    Test(ProjectTest),
}

struct BoundCheck {
    action: LocalAction,
    kind: CheckKind,
}

fn prepare_bound_check(
    binding: &WorkspaceBinding,
    request: &LocalActionRequest,
) -> Result<BoundCheck, String> {
    let cwd = binding.cwd(&request.cwd)?;
    let root_meta = std::fs::metadata(&cwd).map_err(|e| format!("无法核对工作区：{e}"))?;
    #[cfg(unix)]
    let root_revision = {
        use std::os::unix::fs::MetadataExt;
        format!("{}:{}", root_meta.dev(), root_meta.ino())
    };
    #[cfg(not(unix))]
    let root_revision = format!("{:?}", root_meta.created().ok());
    if let Ok(args) = check_args(&request.preset) {
        if !cwd.join(".git").exists() {
            return Err("请选择含 .git 的仓库根目录，不会上溯到父目录".into());
        }
        let executable = crate::ai_engine::resolve_executable("git").ok_or("未找到 Git")?;
        let real = executable
            .canonicalize()
            .map_err(|e| format!("无法解析 Git：{e}"))?;
        if real.starts_with(&cwd) {
            return Err("不允许将项目内可执行文件用作 Git 检查工具".into());
        }
        return Ok(BoundCheck {
            action: LocalAction {
                preset: request.preset.clone(),
                cwd,
                executable,
                argv: args.iter().map(|s| (*s).to_string()).collect(),
                revision: format!("{root_revision}:{}", real.display()),
                approval_required: false,
            },
            kind: CheckKind::Git,
        });
    }
    let plan = test_plan(&cwd, &request.preset)?;
    let manifest = cwd.join(plan.manifest);
    let meta =
        std::fs::symlink_metadata(&manifest).map_err(|e| format!("无法核对项目清单：{e}"))?;
    if !meta.file_type().is_file() || meta.len() > 1024 * 1024 {
        return Err("项目清单不是普通文件或大于 1 MiB，未运行测试".into());
    }
    let mut source = Vec::new();
    std::fs::File::open(&manifest)
        .and_then(|file| {
            std::io::Read::read_to_end(&mut std::io::Read::take(file, 1024 * 1024 + 1), &mut source)
        })
        .map_err(|e| format!("无法读取项目清单：{e}"))?;
    if source.len() > 1024 * 1024 {
        return Err("项目清单大于 1 MiB，未运行测试".into());
    }
    let real = plan
        .program
        .canonicalize()
        .map_err(|e| format!("无法解析测试工具：{e}"))?;
    if real.starts_with(&cwd) {
        return Err("不允许将项目内可执行文件用作测试工具".into());
    }
    let revision = format!(
        "{root_revision}:{}:{}",
        real.display(),
        fingerprint(&source)
    );
    Ok(BoundCheck {
        action: LocalAction {
            preset: request.preset.clone(),
            cwd,
            executable: plan.program.clone(),
            argv: plan.args.iter().map(|s| (*s).to_string()).collect(),
            revision,
            approval_required: true,
        },
        kind: CheckKind::Test(plan),
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCheckOutcome {
    run_id: String,
    #[serde(flatten)]
    result: RunResult,
}

fn cancelled_check() -> RunResult {
    RunResult {
        status: "cancelled",
        exit_code: None,
        stdout: String::new(),
        stderr: String::new(),
        elapsed_ms: 0,
        truncated: false,
    }
}

async fn run_workspace_action<F>(
    runtime: &TaskRuntime,
    db: &DbState,
    request_id: String,
    agent: Option<(TaskOwner, AgentTestPhase)>,
    binding: &WorkspaceBinding,
    request: LocalActionRequest,
    stop: watch::Receiver<bool>,
    sink: &(dyn Fn(TaskEvent) + Sync),
    approve: impl FnOnce(ApprovalTicket, LocalAction) -> F,
    legacy_chunk: impl Fn(bool, &[u8]) + Sync,
) -> Result<ProjectCheckOutcome, String>
where
    F: std::future::Future<Output = bool>,
{
    let mut prepared = prepare_bound_check(binding, &request)?;
    let phase = agent.as_ref().map(|(_, phase)| phase.clone());
    let agent_owned = phase.is_some();
    let mut task = WorkspaceTask::open(runtime, db, request_id, &prepared.action, agent, sink)?;
    let needs_approval = prepared.action.approval_required;
    let run_id = task.run_id().to_string();
    if *stop.borrow() {
        task.finish("cancelled", None, false)?;
        return Ok(ProjectCheckOutcome {
            run_id,
            result: cancelled_check(),
        });
    }
    if needs_approval {
        let ticket = task.request_approval(&prepared.action)?;
        let mut cancel = Some(stop.clone());
        let allowed = tokio::select! {
            biased;
            _ = crate::ai_engine::wait_cancelled(&mut cancel) => false,
            result = tokio::time::timeout(WorkspaceTask::approval_ttl(), approve(ticket.clone(), prepared.action.clone())) => result.unwrap_or(false),
        };
        if let Err(reason) = task.decide(ticket, allowed) {
            task.finish(
                if *stop.borrow() {
                    "cancelled"
                } else {
                    "denied"
                },
                None,
                false,
            )?;
            return Err(reason);
        }
        // The modal authorized the exact directory, argv and manifest snapshot shown for this run.
        // This is not a sandbox, and cannot freeze every file a test may read after launch.
        prepared = match prepare_bound_check(binding, &request) {
            Ok(prepared) => prepared,
            Err(reason) => {
                task.finish("rejected", None, false)?;
                return Err(reason);
            }
        };
    }
    if *stop.borrow() {
        task.finish("cancelled", None, false)?;
        return Ok(ProjectCheckOutcome {
            run_id,
            result: cancelled_check(),
        });
    }
    if agent_owned {
        let checked = check_agent_workspace_test_policy(&prepared.action)
            .and_then(|()| phase.as_ref().map_or(Ok(()), |phase| phase.validate_edit(&prepared.action)));
        if let Err(reason) = checked {
            task.finish("rejected", None, false)?;
            return Err(reason);
        }
    }
    let process_id = match task.begin_process(&prepared.action) {
        Ok(id) => id,
        Err(reason) => {
            task.finish("rejected", None, false)?;
            return Err(reason);
        }
    };
    let chunk = |stderr, bytes: &[u8]| {
        task.output(&process_id, stderr, bytes);
        if needs_approval {
            legacy_chunk(stderr, bytes);
        }
    };
    let result = match prepared.kind {
        CheckKind::Git => inspect_project_action(&prepared.action, stop, chunk).await,
        CheckKind::Test(plan) => run_confirmed_test(plan, stop, chunk).await,
    };
    match result {
        Ok(out) => {
            task.finish(out.status, out.exit_code, out.truncated)?;
            Ok(ProjectCheckOutcome {
                run_id,
                result: out,
            })
        }
        Err(reason) => {
            task.finish("failed", None, false)?;
            Err(reason)
        }
    }
}

fn check_agent_workspace_test_policy(action: &LocalAction) -> Result<(), String> {
    use crate::ai_core::approval::{
        evaluate_tool_policy_with_rules, ApprovalPolicyResult, ToolActionKind,
    };
    let argv = action.argv.join(" ");
    let rules = crate::ai_core::settings_policy::load_layered_settings(Some(&action.cwd));
    let targets = [
        format!("{} {argv}", action.executable.display()),
        format!(
            "{} {argv}",
            action
                .executable
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
        ),
    ];
    for name in ["run_workspace_command", "run_workspace_test"] {
        for target in &targets {
            if let ApprovalPolicyResult::HardBlock(reason) = evaluate_tool_policy_with_rules(
                "ask",
                ToolActionKind::Command,
                name,
                target,
                false,
                Some(&rules),
            ) {
                return Err(format!("安全策略拦截：{reason}"));
            }
        }
    }
    Ok(())
}

// Deliberately unable to hold logs: an assistant answer can be copied to web-synced history.
#[derive(Debug, Serialize)]
pub(crate) struct AgentTestReceipt {
    pub run_id: String,
    pub status: &'static str,
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    has_stdout: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    has_stderr: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    truncated: Option<bool>,
}

fn replayed_test_result(receipt: TaskReceipt) -> AgentTestReceipt {
    let status = match receipt.status.as_str() {
        "succeeded" => "succeeded", "failed" => "failed", "cancelled" => "cancelled",
        "denied" => "denied", "rejected" => "rejected", "timeout" => "timeout",
        // Never interpret in-flight or pre-crash history as an outcome.
        _ => "unconfirmed",
    };
    AgentTestReceipt { run_id: receipt.run_id, status, exit_code: receipt.exit_code,
        has_stdout: None, has_stderr: None, truncated: None }
}

pub(crate) async fn run_agent_workspace_test<F>(
    runtime: &TaskRuntime,
    db: &DbState,
    root: &Path,
    owner: TaskOwner,
    phase: AgentTestPhase,
    preset: String,
    stop: watch::Receiver<bool>,
    sink: &(dyn Fn(TaskEvent) + Sync),
    approve: impl FnOnce(LocalAction) -> F,
) -> Result<AgentTestReceipt, String>
where
    F: std::future::Future<Output = bool>,
{
    if !matches!(preset.as_str(), "npm-test" | "cargo-test" | "maven-test") {
        return Err("只允许已挂载项目的 npm / Cargo / Maven 测试预设".into());
    }
    let binding = WorkspaceBinding::selected(root)?;
    let request = LocalActionRequest {
        preset,
        cwd: root.to_path_buf(),
    };
    let prepared = prepare_bound_check(&binding, &request)?;
    check_agent_workspace_test_policy(&prepared.action)?;
    if *stop.borrow() { return Err("测试已取消".into()); }
    if let Some(receipt) = runtime.exact_agent_replay(db, &owner, &phase, &prepared.action)? {
        return Ok(replayed_test_result(receipt));
    }
    let run = run_workspace_action(
        runtime,
        db,
        format!("turn-tool:{}", owner.tool_call_id),
        Some((owner.clone(), phase.clone())),
        &binding,
        request,
        stop.clone(),
        sink,
        |_, action| approve(action),
        |_, _| {},
    )
    .await;
    let outcome = match run {
        Ok(outcome) => outcome,
        Err(reason) => {
            // A concurrent request might have claimed the same phase. Reuse its
            // ledger receipt rather than granting another approval or spawning.
            if !*stop.borrow() {
                if let Some(receipt) = runtime.exact_agent_replay(db, &owner, &phase, &prepared.action)? {
                    return Ok(replayed_test_result(receipt));
                }
            }
            return Err(reason);
        }
    };
    Ok(AgentTestReceipt {
        run_id: outcome.run_id,
        status: outcome.result.status,
        exit_code: outcome.result.exit_code,
        has_stdout: Some(!outcome.result.stdout.is_empty()),
        has_stderr: Some(!outcome.result.stderr.is_empty()),
        truncated: Some(outcome.result.truncated),
    })
}

pub(crate) async fn confirm_test<R: tauri::Runtime>(
    app: AppHandle<R>,
    action: LocalAction,
    is_agent_test: bool,
    is_after_edit: bool,
) -> bool {
    let (reply, answer) = tokio::sync::oneshot::channel();
    let prompt = format!(
        "目录：{}\n命令：{} {}\n\n会执行该项目的代码和脚本，可能修改文件、访问项目外目录或联网。离线参数只限制包管理器，不是系统沙箱。仅运行你信任的项目。",
        action.cwd.display(), action.executable.display(), action.argv.join(" ")
    );
    let prompt = if is_agent_test {
        format!("{prompt}\n模型只接收任务编号、测试状态、退出码及有无输出；结论可能进入会话历史。原始输出仅在当前桌面的「本地检查」中临时显示，不进入聊天、网页或任务记录。")
    } else {
        prompt
    };
    app.dialog()
        .message(prompt)
        .title(if is_after_edit { "允许在本机复测修改？" } else { "允许在本机运行测试？" })
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "仅运行一次".into(),
            "取消".into(),
        ))
        .show(move |ok| {
            let _ = reply.send(ok);
        });
    answer.await.unwrap_or(false)
}

fn is_local_task_id(task_id: &str) -> bool {
    (12..=80).contains(&task_id.len())
        && task_id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

#[tauri::command]
pub async fn run_project_check<R: tauri::Runtime>(
    app: AppHandle<R>,
    window: tauri::WebviewWindow<R>,
    streams: State<'_, ActiveStreamsState>,
    runtime: State<'_, TaskRuntime>,
    db: State<'_, DbState>,
    project_dir: String,
    task_id: String,
    preset: String,
    test_target: Option<TestTarget>,
) -> Result<ProjectCheckOutcome, String> {
    if window.label() != "main" {
        return Err("项目任务只能由工作台主窗口运行".into());
    }
    if !is_local_task_id(&task_id) {
        return Err("无效的任务编号".into());
    }
    let (binding, cwd) = match &test_target {
        Some(target) => target.resolve(&project_dir, &preset).await?,
        None => (WorkspaceBinding::selected(Path::new(&project_dir))?, PathBuf::from(&project_dir)),
    };
    let request = LocalActionRequest { preset: preset.clone(), cwd };
    let (_guard, stop) = register_local_check(&streams, format!("local-check:{task_id}"))?;
    let sink = |event: TaskEvent| {
        let _ = app.emit_to("main", "workspace-task-event", event);
    };
    let mut stale = false;
    let outcome = run_workspace_action(
        &runtime,
        &db,
        task_id.clone(),
        None,
        &binding,
        request,
        stop,
        &sink,
        |_, action| async {
            if !confirm_test(app.clone(), action, false, false).await {
                return false;
            }
            if let Some(target) = &test_target {
                stale = target.resolve(&project_dir, &preset).await.is_err();
            }
            !stale
        },
        |stderr, bytes| {
            let _ = app.emit_to(
                "main",
                "project-check-output",
                serde_json::json!({"taskId":task_id,"stderr":stderr,"bytes":bytes}),
            );
        },
    )
    .await;
    if stale { Err(project_targets::STALE.into()) } else { outcome }
}

#[tauri::command]
pub fn get_workspace_task_receipt<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    runtime: State<'_, TaskRuntime>,
    db: State<'_, DbState>,
    run_id: Option<String>,
    task_id: Option<String>,
    project_dir: Option<String>,
) -> Result<Option<TaskReceipt>, String> {
    if window.label() != "main" {
        return Err("无效的本地任务编号".into());
    }
    match (run_id, task_id, project_dir) {
        (Some(id), None, None) if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) => {
            runtime.receipt(&db, &id)
        }
        (None, Some(id), Some(dir)) if is_local_task_id(&id) => {
            let binding = WorkspaceBinding::selected(Path::new(&dir))?;
            runtime.receipt_for_local_request(&db, &binding, &id)
        }
        _ => Err("无效的本地任务编号".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn inspect_project(
        root: &Path,
        preset: &str,
        stop: watch::Receiver<bool>,
    ) -> Result<RunResult, String> {
        let binding = WorkspaceBinding::selected(root)?;
        let check = prepare_bound_check(
            &binding,
            &LocalActionRequest {
                preset: preset.into(),
                cwd: root.to_path_buf(),
            },
        )?;
        inspect_project_action(&check.action, stop, |_, _| {}).await
    }

    #[tokio::test]
    async fn refuses_unknown_tests_and_runs_an_offline_fixture_only() {
        let tmp = std::env::temp_dir().join(format!("devnote-npm-{}", rand::random::<u64>()));
        std::fs::create_dir(&tmp).unwrap();
        assert!(test_plan(&tmp, "npm-test").is_err());
        assert!(test_plan(&tmp, "other").is_err());
        std::fs::write(tmp.join("package.json"),r#"{"name":"devnote-check","private":true,"scripts":{"test":"node -e \"console.log('fixture check passed')\""} }"#).unwrap();
        if let Some(_bin) = crate::ai_engine::resolve_executable("npm") {
            let plan = test_plan(&tmp, "npm-test").unwrap();
            let (_tx, rx) = watch::channel(false);
            let chunks = std::sync::Mutex::new(Vec::new());
            let output =
                run_confirmed_test(plan, rx, |_, b| chunks.lock().unwrap().extend_from_slice(b))
                    .await
                    .unwrap();
            assert_eq!(output.exit_code, Some(0), "{}", output.stderr);
            assert!(String::from_utf8_lossy(&chunks.into_inner().unwrap())
                .contains("fixture check passed"));
        }
        std::fs::remove_dir_all(tmp).unwrap();
    }

    #[tokio::test]
    async fn check_is_real_local_scoped_and_not_a_shell() {
        let tmp = std::env::temp_dir().join(format!("devnote-check-{}", rand::random::<u64>()));
        std::fs::create_dir(&tmp).unwrap();
        let (_tx, rx) = watch::channel(false);
        assert!(inspect_project(&tmp, "status", rx.clone()).await.is_err());
        assert!(std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::write(tmp.join("项目.txt"), "foo").unwrap();
        let run = inspect_project(&tmp, "status", rx.clone()).await.unwrap();
        assert_eq!(run.exit_code, Some(0));
        assert!(run.stdout.contains("项目.txt"));
        let failed = inspect_project(&tmp, "history", rx.clone()).await.unwrap();
        assert_eq!(failed.status, "failed");
        assert!(!failed.stderr.is_empty());
        assert!(inspect_project(&tmp, "status ; echo no", rx).await.is_err());
        std::fs::remove_dir_all(tmp).unwrap();
    }
    fn fixture_root() -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("devnote-task-host-{}", rand::random::<u64>()));
        std::fs::create_dir(&root).unwrap();
        root
    }

    fn fixture_db() -> DbState {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::ai_core::task_core::init_task_store(&c).unwrap();
        DbState(Mutex::new(c))
    }

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn fake_model_proposal_runs_real_test_via_host_gate_and_persists_receipt() {
        // The fake model only produces typed text. It has no direct access to the runner.
        let root = Fixture(fixture_root());
        std::fs::write(root.0.join("package.json"),
            r#"{"name":"devnote-trial","private":true,"scripts":{"test":"node -e \"console.log('host-out'); console.error('host-error'); require('fs').writeFileSync('a-ran', 'once');\""} }"#).unwrap();
        assert!(
            crate::ai_engine::resolve_executable("npm").is_some(),
            "Mac gate requires installed npm"
        );
        let binding = WorkspaceBinding::selected(&root.0).unwrap();
        let fake_reply = serde_json::json!({"preset":"npm-test","cwd":root.0}).to_string();
        let proposal = || serde_json::from_str::<LocalActionRequest>(&fake_reply).unwrap();
        let db = fixture_db();
        let runtime = TaskRuntime::default();
        let events = Mutex::new(Vec::new());
        let sink = |event: TaskEvent| {
            events
                .lock()
                .unwrap()
                .push(serde_json::to_value(event).unwrap())
        };
        let (_tx, rx) = watch::channel(false);
        let denied = run_workspace_action(
            &runtime,
            &db,
            "deny-fixture-A".into(),
            None,
            &binding,
            proposal(),
            rx.clone(),
            &sink,
            |ticket, action| async move {
                assert_eq!(ticket.action_digest, action.digest().unwrap());
                false
            },
            |_, _| {},
        )
        .await;
        assert!(denied.is_err() && !root.0.join("a-ran").exists());
        {
            let e = events.lock().unwrap();
            assert_eq!(e.last().unwrap()["status"], "denied");
            assert!(e.iter().all(|item| item["kind"] != "process_starting"));
        }
        let outcome = run_workspace_action(
            &runtime,
            &db,
            "allow-fixture-A".into(),
            None,
            &binding,
            proposal(),
            rx,
            &sink,
            |ticket, action| async move {
                assert_eq!(ticket.action_digest, action.digest().unwrap());
                assert_eq!(action.argv, ["--offline", "test"]);
                true
            },
            |_, _| {},
        )
        .await
        .unwrap();
        assert_eq!(
            outcome.result.exit_code,
            Some(0),
            "{}",
            outcome.result.stderr
        );
        assert!(!outcome.result.truncated);
        assert!(
            outcome.result.stdout.contains("host-out")
                && outcome.result.stderr.contains("host-error")
        );
        assert_eq!(
            std::fs::read_to_string(root.0.join("a-ran")).unwrap(),
            "once"
        );
        let e = events.lock().unwrap();
        let passed: Vec<_> = e
            .iter()
            .filter(|row| row["requestId"] == "allow-fixture-A")
            .collect();
        assert_eq!(passed[0]["kind"], "started");
        assert_eq!(passed[1]["kind"], "approval_requested");
        let run_id = passed[0]["runId"].as_str().unwrap();
        assert!(passed
            .iter()
            .enumerate()
            .all(|(n, v)| v["seq"] == n + 1 && v["runId"] == run_id));
        let output: Vec<_> = passed
            .iter()
            .filter(|v| v["kind"] == "process_output")
            .collect();
        assert!(output.iter().any(|v| v["stderr"] == true));
        assert!(output.iter().any(|v| v["stderr"] == false));
        assert_eq!(passed.last().unwrap()["exitCode"], 0);
        assert_ne!(e[0]["runId"], run_id);
        let r = serde_json::to_value(runtime.receipt(&db, run_id).unwrap().unwrap()).unwrap();
        assert_eq!(r["status"], "succeeded");
        assert_eq!(r["exitCode"], 0);
        assert!(r.get("cwd").is_none() && r.get("stdout").is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reconnect_after_interruption_does_not_repeat_a_real_test() {
        const CHILD: &str = "MIANSHI_TASK_CRASH_FIXTURE";
        const PATH_PREFIX: &str = "MIANSHI_TASK_CRASH_ROOT=";
        const EXIT_AFTER_SIDE_EFFECT: i32 = 79;
        const REQUEST_ID: &str = "desktop-task-crash-fixture";

        let open_db = |root: &Path| {
            let conn = rusqlite::Connection::open(root.join("receipt.sqlite")).unwrap();
            crate::ai_core::task_core::init_task_store(&conn).unwrap();
            DbState(Mutex::new(conn))
        };
        let request = |cwd: &Path| LocalActionRequest {
            preset: "npm-test".into(),
            cwd: cwd.to_path_buf(),
        };
        let (_stop_tx, stop) = watch::channel(false);

        if std::env::var_os(CHILD).is_some() {
            // A fresh temp workspace, never any project supplied to the test process.
            let root = fixture_root();
            eprintln!("{PATH_PREFIX}{}", root.display());
            std::fs::write(root.join("package.json"),
                r#"{"name":"crash-fixture","private":true,"scripts":{"test":"node -e \"require('fs').appendFileSync('counter', 'x'); console.log('PRIVATE_CRASH_FIXTURE')\""} }"#).unwrap();
            let sink = |event: TaskEvent| {
                if serde_json::to_value(event).unwrap()["kind"] == "process_output"
                    && root.join("counter").is_file()
                {
                    // Kill only this isolated test host before it can write the final receipt.
                    std::process::exit(EXIT_AFTER_SIDE_EFFECT);
                }
            };
            let binding = WorkspaceBinding::selected(&root).unwrap();
            let db = open_db(&root);
            let result = run_workspace_action(
                &TaskRuntime::default(),
                &db,
                REQUEST_ID.into(),
                None,
                &binding,
                request(&root),
                stop,
                &sink,
                |_, _| async { true },
                |_, _| {},
            )
            .await;
            panic!("Fixture did not reach the interruption: {result:?}");
        }

        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "commands::project_check::tests::reconnect_after_interruption_does_not_repeat_a_real_test", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&child.stderr);
        let root = Fixture(PathBuf::from(
            stderr
                .lines()
                .find_map(|line| line.strip_prefix(PATH_PREFIX))
                .unwrap(),
        ));
        assert_eq!(
            child.status.code(),
            Some(EXIT_AFTER_SIDE_EFFECT),
            "{stderr}"
        );
        assert_eq!(std::fs::read(root.0.join("counter")).unwrap(), b"x");
        let binding = WorkspaceBinding::selected(&root.0).unwrap();
        let db = open_db(&root.0);
        let runtime = TaskRuntime::default();
        let receipt = serde_json::to_value(
            runtime
                .receipt_for_local_request(&db, &binding, REQUEST_ID)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(receipt["status"], "unconfirmed");
        assert!(receipt["exitCode"].is_null());
        assert!(receipt["finishedMs"].is_null());
        assert!(receipt.get("stdout").is_none() && receipt.get("stderr").is_none());
        let repeated = run_workspace_action(
            &runtime,
            &db,
            REQUEST_ID.into(),
            None,
            &binding,
            request(&root.0),
            stop,
            &|_| panic!("Retry must not start"),
            |_, _| async { panic!("Retry must not ask to reauthorize") },
            |_, _| {},
        )
        .await;
        assert!(repeated.unwrap_err().contains("未重复执行"));
        assert_eq!(std::fs::read(root.0.join("counter")).unwrap(), b"x");
    }


    #[tokio::test]
    async fn changed_after_edit_proof_during_approval_never_executes_and_replays_terminal_receipt() {
        use crate::ai_core::task_core::SourceEditProof;
        assert!(crate::ai_engine::resolve_executable("npm").is_some());
        let root = Fixture(fixture_root());
        let source = root.0.join("code.mjs");
        std::fs::write(&source,"export const good = false;").unwrap();
        std::fs::write(root.0.join("package.json"),r#"{"name":"retest-proof","private":true,"type":"module","scripts":{"test":"node check.mjs"}}"#).unwrap();
        std::fs::write(root.0.join("check.mjs"),r#"
import fs from 'node:fs';
import {good} from './code.mjs';
fs.appendFileSync('executions','x');
process.exit(good ? 0 : 2);
"#).unwrap();
        let db = fixture_db();
        let runtime = TaskRuntime::default();
        let (_tx, stop) = watch::channel(false);
        let owner = |call: &str| TaskOwner {thread_id:"thread-proof".into(),turn_id:"turn-proof".into(),tool_call_id:call.into()};
        let events = Mutex::new(Vec::new());
        let sink = |event: TaskEvent| events.lock().unwrap().push(serde_json::to_value(event).unwrap());
        let first = run_agent_workspace_test(&runtime,&db,&root.0,owner("first"),AgentTestPhase::Baseline,
            "npm-test".into(),stop.clone(),&sink,|_|async{true}).await.unwrap();
        assert_eq!(first.exit_code,Some(2));
        let before = SourceEditProof::read(&root.0,"code.mjs").unwrap();
        std::fs::write(&source,"export const good = true;").unwrap();
        let proof = SourceEditProof::checked(before,SourceEditProof::read(&root.0,"code.mjs").unwrap()).unwrap();
        let phase = AgentTestPhase::AfterEdit { baseline_run_id:first.run_id, proof };
        let blocked = run_agent_workspace_test(&runtime,&db,&root.0,owner("after"),phase.clone(),
            "npm-test".into(),stop.clone(),&sink,|_|async {
                std::fs::write(&source,"export const good = false;").unwrap();
                true
            }).await.unwrap();
        assert_eq!(blocked.status,"rejected");
        assert!(blocked.exit_code.is_none() && blocked.has_stdout.is_none());
        let replay = run_agent_workspace_test(&TaskRuntime::default(),&db,&root.0,owner("after"),phase.clone(),
            "npm-test".into(),stop.clone(),&|_|panic!("existing run must not emit duplicate events"),
            |_|async {panic!("existing run must not re-open approval")}).await.unwrap();
        assert_eq!((replay.status,replay.run_id),("rejected",blocked.run_id));
        std::fs::write(&source,"export const good = true;").unwrap();
        assert!(run_agent_workspace_test(&runtime,&db,&root.0,owner("third"),phase,"npm-test".into(),stop,
            &|_|panic!("third run must not emit events"),|_|async{panic!("third run must not prompt")}).await.is_err());
        assert_eq!(std::fs::read_to_string(root.0.join("executions")).unwrap(),"x");
        let events=events.lock().unwrap();
        assert_eq!(events.iter().filter(|e|e["kind"]=="approval_requested").count(),2);
        assert_eq!(events.iter().filter(|e|e["kind"]=="process_starting").count(),1);
    }

    #[tokio::test]
    async fn switched_directory_changed_manifest_and_stopped_wait_do_not_launch() {
        let root = Fixture(fixture_root());
        let other = Fixture(fixture_root());
        let manifest = root.0.join("package.json");
        let content = r#"{"name":"devnote-changed","private":true,"scripts":{"test":"node -e \"require('fs').writeFileSync('unexpected', 'no')\""} }"#;
        std::fs::write(&manifest, content).unwrap();
        let binding = WorkspaceBinding::selected(&root.0).unwrap();
        let db = fixture_db();
        let runtime = TaskRuntime::default();
        let events = Mutex::new(Vec::new());
        let sink = |event: TaskEvent| {
            events
                .lock()
                .unwrap()
                .push(serde_json::to_value(event).unwrap())
        };
        let (tx, rx) = watch::channel(false);
        assert!(run_workspace_action(
            &runtime,
            &db,
            "switched-A".into(),
            None,
            &binding,
            LocalActionRequest {
                preset: "status".into(),
                cwd: other.0.clone()
            },
            rx.clone(),
            &sink,
            |_, _| async { panic!("outer path must never prompt") },
            |_, _| {}
        )
        .await
        .is_err());
        assert!(events.lock().unwrap().is_empty());
        if crate::ai_engine::resolve_executable("npm").is_none() {
            return;
        }
        let req = || LocalActionRequest {
            preset: "npm-test".into(),
            cwd: root.0.clone(),
        };
        let changed = run_workspace_action(
            &runtime,
            &db,
            "edited-while-awaiting".into(),
            None,
            &binding,
            req(),
            rx.clone(),
            &sink,
            |_, _| async {
                std::fs::write(&manifest, format!("{content}\n")).unwrap();
                true
            },
            |_, _| {},
        )
        .await;
        assert!(changed.unwrap_err().contains("动作已变化"));
        assert_eq!(events.lock().unwrap().last().unwrap()["status"], "rejected");
        let stopped = run_workspace_action(
            &runtime,
            &db,
            "stopped-fixture-A".into(),
            None,
            &binding,
            req(),
            rx,
            &sink,
            |_, _| async {
                tx.send(true).unwrap();
                std::future::pending::<bool>().await
            },
            |_, _| {},
        )
        .await;
        assert!(stopped.is_err());
        assert!(events
            .lock()
            .unwrap()
            .iter()
            .all(|v| v["kind"] != "process_starting"));
        assert_eq!(
            events.lock().unwrap().last().unwrap()["status"],
            "cancelled"
        );
        assert!(!root.0.join("unexpected").exists());
    }
}

#[cfg(test)]
mod ipc_tests {
    use super::*;
    use serde_json::json;
    use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};

    #[test]
    fn native_output_targets_only_main_and_never_app_relay_or_other_window() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tauri::Listener;

        let app = mock_builder().build(mock_context(noop_assets())).unwrap();
        let main = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let other = tauri::WebviewWindowBuilder::new(&app, "other", Default::default())
            .build()
            .unwrap();
        let private = Arc::new(AtomicUsize::new(0));
        let seen = private.clone();
        main.listen("workspace-task-event", move |event| {
            assert!(event.payload().contains("PRIVATE_WINDOW_FIXTURE_713"));
            seen.fetch_add(1, Ordering::SeqCst);
        });
        let leaked = Arc::new(AtomicUsize::new(0));
        let other_seen = leaked.clone();
        other.listen("workspace-task-event", move |_| {
            other_seen.fetch_add(1, Ordering::SeqCst);
        });
        let app_seen = leaked.clone();
        // The Web SSE relay uses this same App-level listener target, not a main window.
        app.listen("workspace-task-event", move |_| {
            app_seen.fetch_add(1, Ordering::SeqCst);
        });
        app.emit_to("main", "workspace-task-event", "PRIVATE_WINDOW_FIXTURE_713")
            .unwrap();
        assert_eq!(private.load(Ordering::SeqCst), 1);
        assert_eq!(leaked.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn real_command_via_tauri_ipc_validates_args_and_uses_the_selected_repo() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::ai_core::task_core::init_task_store(&conn).unwrap();
        let app = mock_builder()
            .manage(TaskRuntime::default())
            .manage(DbState(Mutex::new(conn)))
            .manage(ActiveStreamsState::default())
            .invoke_handler(tauri::generate_handler![
                run_project_check,
                get_workspace_task_receipt,
                crate::commands::cancel_ai_stream
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let tmp = std::env::temp_dir().join(format!("devnote-ipc-{}", rand::random::<u64>()));
        std::fs::create_dir(&tmp).unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&tmp)
            .status()
            .unwrap()
            .success());
        std::fs::write(tmp.join("main.rs"), "fn main() {}").unwrap();
        let invoke = |cmd: &str, body| {
            get_ipc_response(
                &window,
                tauri::webview::InvokeRequest {
                    cmd: cmd.into(),
                    callback: tauri::ipc::CallbackFn(0),
                    error: tauri::ipc::CallbackFn(1),
                    url: "tauri://localhost".parse().unwrap(),
                    body: tauri::ipc::InvokeBody::Json(body),
                    headers: Default::default(),
                    invoke_key: INVOKE_KEY.into(),
                },
            )
            .map(|b| b.deserialize::<serde_json::Value>().unwrap())
        };
        let id = "test-run-abcdef";
        let params = json!({"taskId":id,"projectDir":tmp,"preset":"status"});
        let value = invoke("run_project_check", params.clone()).unwrap();
        assert_eq!(value["exitCode"], 0);
        assert!(value["stdout"].as_str().unwrap().contains("main.rs"));
        let receipt = invoke(
            "get_workspace_task_receipt",
            json!({"runId":value["runId"]}),
        )
        .unwrap();
        assert_eq!(receipt["runId"], value["runId"]);
        assert_eq!(receipt["requestId"], id);
        assert_eq!(receipt["engine"], "native");
        assert_eq!(receipt["status"], "succeeded");
        assert_eq!(receipt["exitCode"], 0);
        assert!(receipt.get("stdout").is_none());
        assert!(invoke(
            "run_project_check",
            json!({"taskId":id,"projectDir":tmp,"preset":"shell"})
        )
        .is_err());
        assert!(invoke("run_project_check", params.clone())
            .unwrap_err()
            .as_str()
            .unwrap()
            .contains("未重复执行"));
        let recovered = invoke(
            "get_workspace_task_receipt",
            json!({"taskId":id,"projectDir":tmp}),
        )
        .unwrap();
        assert_eq!(recovered, receipt);
        let other = std::env::temp_dir();
        assert!(invoke(
            "get_workspace_task_receipt",
            json!({"taskId":id,"projectDir":other}),
        )
        .unwrap()
        .is_null());

        let cancelled_id = "test-run-before-start";
        assert_eq!(
            invoke(
                "cancel_ai_stream",
                json!({"streamKey":format!("local-check:{cancelled_id}")})
            )
            .unwrap(),
            true
        );
        assert_eq!(
            invoke(
                "run_project_check",
                json!({"taskId":cancelled_id,"projectDir":tmp,"preset":"status"})
            )
            .unwrap()["status"],
            "cancelled"
        );
        std::fs::remove_dir_all(tmp).unwrap();
    }
}
