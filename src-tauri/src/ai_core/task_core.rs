//! A desktop task contract. Runners own execution; this layer owns identity, approval and receipts.
use crate::db::DbState;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const ENGINE: &str = "native";
const APPROVAL_TTL: Duration = Duration::from_secs(180);

fn new_id() -> String {
    format!("{:032x}", rand::random::<u128>())
}

pub(crate) fn fingerprint(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn workspace_key(path: &Path) -> String {
    fingerprint(path.to_string_lossy().as_bytes())
}

fn db_error(error: rusqlite::Error) -> String {
    format!("工作台任务记录不可用：{error}")
}

pub fn init_task_store(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS workspace_task_v1 (
            id TEXT PRIMARY KEY,
            owner_instance TEXT NOT NULL,
            request_id TEXT NOT NULL,
            engine TEXT NOT NULL,
            workspace_key TEXT NOT NULL,
            preset TEXT NOT NULL,
            status TEXT NOT NULL,
            started_ms INTEGER NOT NULL,
            finished_ms INTEGER,
            exit_code INTEGER
        );
        CREATE INDEX IF NOT EXISTS workspace_task_request_v1
            ON workspace_task_v1(engine, request_id, workspace_key);
        CREATE TABLE IF NOT EXISTS workspace_task_turn_v1 (
            run_id TEXT PRIMARY KEY REFERENCES workspace_task_v1(id),
            thread_id TEXT NOT NULL,
            turn_id TEXT NOT NULL,
            tool_call_id TEXT NOT NULL,
            UNIQUE(thread_id, turn_id)
        );
        -- Keep the original turn table intact; existing rows retain their no-replay lock.
        CREATE TABLE IF NOT EXISTS workspace_task_agent_phase_v2 (
            run_id TEXT PRIMARY KEY REFERENCES workspace_task_v1(id),
            thread_id TEXT NOT NULL,
            turn_id TEXT NOT NULL,
            tool_call_id TEXT NOT NULL,
            phase TEXT NOT NULL CHECK(phase IN ('baseline', 'after_edit')),
            baseline_run_id TEXT REFERENCES workspace_task_v1(id),
            action_digest TEXT NOT NULL,
            CHECK((phase='baseline' AND baseline_run_id IS NULL) OR
                  (phase='after_edit' AND baseline_run_id IS NOT NULL)),
            UNIQUE(thread_id, turn_id, phase),
            UNIQUE(thread_id, turn_id, tool_call_id)
        );",
    )
    .map_err(db_error)
}

#[derive(Clone)]
pub struct TaskRuntime {
    instance: String,
}

impl Default for TaskRuntime {
    fn default() -> Self {
        Self { instance: new_id() }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskOwner {
    pub thread_id: String,
    pub turn_id: String,
    pub tool_call_id: String,
}

/// Proof lives only this turn. It is created by the actual authorized patch tool,
/// never accepted from a model or desktop IPC argument.
#[derive(Clone, Default)]
pub(crate) struct SourceEditProof {
    // Keep the original pre-edit hash even when later approved patches undo a file.
    // The workspace may already have uncommitted edits when its first test failed.
    files: std::collections::BTreeMap<PathBuf, SourceRevision>,
    discontinuous: bool,
}

#[derive(Clone)]
struct SourceRevision {
    initial: String,
    current: String,
}

// Only evidence for a follow-up approval uses this check. It cannot authorize an edit
// or a test, nor change which directories the user has granted to the current turn.
fn git_proof_matches(root: &Path, args: &[&str], expected: &[u8]) -> bool {
    use std::io::Read;
    use std::process::{Command, Stdio};
    #[cfg(unix)]
    let git = ["/usr/bin/git", "/opt/homebrew/bin/git", "/usr/local/bin/git"]
        .iter().map(PathBuf::from).find(|path| path.is_file());
    #[cfg(windows)]
    let git = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Git/cmd/git.exe"));
    #[cfg(not(any(windows, unix)))]
    let git: Option<PathBuf> = None;
    let Some(git) = git.and_then(|p| p.canonicalize().ok())
        .filter(|p| p.is_absolute() && p.is_file() && !p.starts_with(root)) else { return false };
    let mut command = Command::new(git);
    command.current_dir(root).env_clear()
        .envs(super::approval::sanitized_child_env().into_iter().filter(|(k, _)| {
            matches!(k.to_ascii_uppercase().as_str(), "HOME" | "SYSTEMROOT" | "USERPROFILE" | "TEMP" | "TMP" | "TMPDIR")
        }))
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "").env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_CEILING_DIRECTORIES", root.parent().unwrap_or(root))
        .args(["--no-pager", "--literal-pathspecs", "-c", "core.fsmonitor=false",
               "-c", "core.hooksPath=/dev/null", "-c", "core.untrackedCache=false"])
        .args(args)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let Ok(mut child) = command.spawn() else { return false };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return false,
            Ok(None) if start.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(4));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
    let (Some(stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else { return false };
    let mut bytes = Vec::new();
    // A warning (e.g. an unreadable ignore file), no row, extra bytes, or
    // multiple index entries are not sufficient evidence for another run.
    matches!(stderr.read(&mut [0; 1]), Ok(0))
        && stdout.take(expected.len() as u64 + 1).read_to_end(&mut bytes).is_ok()
        && bytes == expected
}

fn source_scope(root: &Path, target: &Path) -> Option<&'static str> {
    let relative = target.strip_prefix(root).ok()?;
    let mut dir = root.to_owned();
    for part in relative.parent()?.components() {
        let name = part.as_os_str().to_str()?.to_ascii_lowercase();
        if name.starts_with('.') || matches!(name.as_str(),
            "node_modules" | "vendor" | "venv" | "__pycache__" | "target" | "dist" |
            "build" | "out" | "bin" | "obj" | "coverage" | "generated" | "generated-sources" |
            "generated-test-sources" | "classes" | "test-classes" | "fixtures" | "__fixtures__") {
            return None;
        }
        dir.push(part.as_os_str());
        match std::fs::symlink_metadata(dir.join(".git")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return None,
        }
    }

    match std::fs::symlink_metadata(root.join(".git")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Preserve standalone, non-Git source projects. A subfolder of a Git
            // repository is different: do not walk up or inherit another index.
            for parent in root.ancestors().skip(1) {
                if parent.join(".git").try_exists().ok()? { return None; }
            }
            return Some("standalone");
        }
        Ok(meta) if meta.is_file() || meta.is_dir() => {}
        _ => return None,
    }
    let file = relative.to_str()?.replace(std::path::MAIN_SEPARATOR, "/");
    if file.is_empty() || file.len() > 4096 || file.contains(['\\', '\r', '\n', ':']) { return None; }
    // ls-files lists a tracked file OR a new, non-ignored source under this
    // specific worktree. No glob expansion, commands from the model or shell.
    if !git_proof_matches(root, &["rev-parse", "--is-inside-work-tree", "--show-prefix"], b"true\n\n")
        || !git_proof_matches(root, &["ls-files", "--cached", "--others", "--exclude-standard",
            "--full-name", "-z", "--", &file], format!("{file}\0").as_bytes()) {
        return None;
    }
    Some("git")
}

impl SourceEditProof {
    pub(crate) fn read(root: &Path, file: &str) -> Option<(PathBuf, String)> {
        let root = root.canonicalize().ok()?;
        let target = super::workspace_tools::resolve_writable_path(&[root.clone()], file).ok()?;
        let name = target.file_name()?.to_str()?.to_ascii_lowercase();
        let extension = target.extension()?.to_str()?.to_ascii_lowercase();
        let test_name = |s: &str| matches!(s, "test" | "tests" | "__tests__" | "spec" | "specs");
        if target.strip_prefix(&root).ok()?.parent().is_some_and(|parent| parent.components()
            .any(|c| test_name(&c.as_os_str().to_string_lossy().to_ascii_lowercase())))
            || test_name(&target.file_stem()?.to_str()?.to_ascii_lowercase())
            || !matches!(extension.as_str(), "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "vue" | "java" | "kt" | "py" | "go" | "cs" | "c" | "cpp" | "h")
            || name.contains(".config.") || name.contains(".test.") || name.contains(".spec.")
            || name.starts_with('.') || name.starts_with("test_") || name.contains("_test.")
            || name.contains("_spec.") || name == "build.rs"
            || name.ends_with(".d.ts") || name.contains(".min.") || name.contains(".bundle.")
            || (matches!(extension.as_str(), "java" | "kt") && target.file_stem()?.to_str()?
                .ends_with("Test"))
        {
            return None;
        }
        use std::io::Read;
        let meta = std::fs::symlink_metadata(&target).ok()?;
        if !meta.file_type().is_file() || meta.len() > 2 * 1024 * 1024 { return None; }
        let scope = source_scope(&root, &target)?;
        let mut bytes = Vec::new();
        let mut input = std::fs::File::open(&target).ok()?.take(2 * 1024 * 1024 + 1);
        input.read_to_end(&mut bytes).ok()?;
        if bytes.len() > 2 * 1024 * 1024 { return None; }
        let real = target.canonicalize().ok()?;
        if !real.starts_with(&root) { return None; }
        Some((real, format!("{scope}:{}", fingerprint(&bytes))))
    }

    pub(crate) fn record(&mut self, before: (PathBuf, String), after: Option<(PathBuf, String)>) {
        let (path, initial) = before;
        let Some((end, current)) = after.filter(|(end, _)| *end == path) else {
            self.discontinuous = true;
            return;
        };
        if initial.split_once(':').map(|p| p.0) != current.split_once(':').map(|p| p.0) {
            self.discontinuous = true;
            return;
        }
        if let Some(revision) = self.files.get_mut(&end) {
            // A change outside our sequence of authorized patches cannot be attributed
            // to this turn. Do not silently adopt the new bytes as our baseline.
            if revision.current != initial {
                self.discontinuous = true;
            }
            revision.current = current;
        } else {
            self.files.insert(end, SourceRevision { initial, current });
        }
    }

    pub(crate) fn has_net_change(&self) -> bool {
        !self.discontinuous && self.files.values().any(|r| r.initial != r.current)
    }

    #[cfg(test)]
    pub(crate) fn checked(before: (PathBuf, String), after: (PathBuf, String)) -> Option<Self> {
        let mut proof = Self::default();
        proof.record(before, Some(after));
        proof.has_net_change().then_some(proof)
    }

    fn is_current(&self, root: &Path) -> bool {
        self.has_net_change() && self.files.iter().all(|(target, revision)| {
            target.to_str().and_then(|path| Self::read(root, path))
                .is_some_and(|(real, hash)| real == *target && hash == revision.current)
        })
    }
}

#[derive(Clone)]
pub(crate) enum AgentTestPhase {
    Baseline,
    AfterEdit { baseline_run_id: String, proof: SourceEditProof },
}

impl AgentTestPhase {
    fn key(&self) -> &'static str {
        match self { Self::Baseline => "baseline", Self::AfterEdit { .. } => "after_edit" }
    }

    fn baseline_run_id(&self) -> Option<&str> {
        match self { Self::Baseline => None, Self::AfterEdit { baseline_run_id, .. } => Some(baseline_run_id) }
    }

    pub(crate) fn validate_edit(&self, action: &LocalAction) -> Result<(), String> {
        if let Self::AfterEdit { proof, .. } = self {
            if !proof.is_current(&action.cwd) {
                return Err("源文件变更已不匹配，未复测。请确认后新开一轮".into());
            }
        }
        Ok(())
    }

    pub(crate) fn is_after_edit(&self) -> bool {
        matches!(self, Self::AfterEdit { .. })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskReceipt {
    pub(crate) run_id: String,
    request_id: String,
    engine: String,
    workspace_key: String,
    preset: String,
    pub(crate) status: String,
    started_ms: i64,
    finished_ms: Option<i64>,
    pub(crate) exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<TaskOwner>,
}

impl TaskRuntime {
    pub fn receipt(&self, db: &DbState, id: &str) -> Result<Option<TaskReceipt>, String> {
        self.find_receipt(db, "t.id=?1", params![id])
    }

    pub fn receipt_for_local_request(
        &self,
        db: &DbState,
        binding: &WorkspaceBinding,
        request_id: &str,
    ) -> Result<Option<TaskReceipt>, String> {
        // Use the original receipt if an older build accepted duplicate request IDs.
        self.find_receipt(
            db,
            "t.engine=?1 AND t.request_id=?2 AND t.workspace_key=?3 AND o.run_id IS NULL AND p.run_id IS NULL
             ORDER BY t.rowid LIMIT 1",
            params![ENGINE, request_id, workspace_key(&binding.0)],
        )
    }

    // Only an exact database-backed replay may reuse the receipt (never the child process).
    pub(crate) fn exact_agent_replay(
        &self, db: &DbState, owner: &TaskOwner, phase: &AgentTestPhase, action: &LocalAction,
    ) -> Result<Option<TaskReceipt>, String> {
        self.find_receipt(db,
            "p.thread_id=?1 AND p.turn_id=?2 AND p.tool_call_id=?3 AND p.phase=?4
             AND p.baseline_run_id IS ?5 AND p.action_digest=?6",
            params![owner.thread_id, owner.turn_id, owner.tool_call_id, phase.key(),
                phase.baseline_run_id(), action.digest()?],
        )
    }

    fn find_receipt(
        &self,
        db: &DbState,
        filter: &'static str,
        arguments: impl rusqlite::Params,
    ) -> Result<Option<TaskReceipt>, String> {
        let conn = db.0.lock().map_err(|_| "任务数据库暂不可用")?;
        conn.query_row(
            &format!(
                "SELECT t.id, t.request_id, t.engine, t.workspace_key, t.preset, t.status, t.started_ms,
                 t.finished_ms, t.exit_code, t.owner_instance,
                 COALESCE(p.thread_id,o.thread_id), COALESCE(p.turn_id,o.turn_id), COALESCE(p.tool_call_id,o.tool_call_id)
                 FROM workspace_task_v1 AS t LEFT JOIN workspace_task_turn_v1 AS o ON o.run_id=t.id
                 LEFT JOIN workspace_task_agent_phase_v2 AS p ON p.run_id=t.id
                 WHERE {filter}"
            ),
            arguments,
            |row| {
                let owner: String = row.get(9)?;
                let finished_ms: Option<i64> = row.get(7)?;
                let status = if owner != self.instance && finished_ms.is_none() {
                    // Do not assume a prior worker has stopped or re-run what it attempted.
                    "unconfirmed".into()
                } else {
                    row.get(5)?
                };
                let parent: Option<String> = row.get(10)?;
                let task_owner = if let Some(thread_id) = parent {
                    Some(TaskOwner { thread_id, turn_id: row.get(11)?, tool_call_id: row.get(12)? })
                } else {
                    None
                };
                Ok(TaskReceipt {
                    run_id: row.get(0)?,
                    request_id: row.get(1)?,
                    engine: row.get(2)?,
                    workspace_key: row.get(3)?,
                    preset: row.get(4)?,
                    status,
                    started_ms: row.get(6)?,
                    finished_ms,
                    exit_code: row.get(8)?,
                    owner: task_owner,
                })
            },
        )
        .optional()
        .map_err(db_error)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAction {
    pub preset: String,
    pub cwd: PathBuf,
    pub executable: PathBuf,
    pub argv: Vec<String>,
    pub revision: String,
    pub approval_required: bool,
}

impl LocalAction {
    pub fn digest(&self) -> Result<String, String> {
        serde_json::to_vec(self)
            .map(|b| fingerprint(&b))
            .map_err(|_| "无法生成审批指纹".into())
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LocalActionRequest {
    pub preset: String,
    pub cwd: PathBuf,
}

pub struct WorkspaceBinding(PathBuf);

impl WorkspaceBinding {
    pub fn selected(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() || !path.is_dir() {
            return Err("请重新选择已存在的本地项目目录".into());
        }
        let root = path
            .canonicalize()
            .map_err(|e| format!("无法打开项目目录：{e}"))?;
        if root.parent().is_none() || root.to_str().is_none() {
            return Err("不允许将文件系统根目录或无法识别的路径设为工作区".into());
        }
        Ok(Self(root))
    }

    pub fn cwd(&self, requested: &Path) -> Result<PathBuf, String> {
        if !requested.is_absolute() {
            return Err("任务目录必须为已选择的绝对路径".into());
        }
        let actual = requested
            .canonicalize()
            .map_err(|e| format!("无法打开任务目录：{e}"))?;
        if actual == self.0 {
            Ok(actual)
        } else {
            Err("任务目录不属于当前已确认的项目根目录".into())
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalTicket {
    pub request_id: String,
    pub run_id: String,
    pub action_digest: String,
}

/// Local-only display identity derived from the action actually claimed in the task store.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunScope {
    phase: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    baseline_run_id: Option<String>,
    workspace_key: String,
    workspace_root: PathBuf,
    preset: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum TaskEventKind {
    Started {
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_scope: Option<AgentRunScope>,
    },
    ApprovalRequested {
        ticket: ApprovalTicket,
        action: LocalAction,
    },
    ApprovalClosed {
        accepted: bool,
    },
    ProcessStarting {
        process_id: String,
    },
    ProcessOutput {
        process_id: String,
        stderr: bool,
        bytes: Vec<u8>,
    },
    Finished {
        status: &'static str,
        exit_code: Option<i32>,
        truncated: bool,
    },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskEvent {
    run_id: String,
    request_id: String,
    engine: &'static str,
    seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    owner: Option<TaskOwner>,
    #[serde(flatten)]
    payload: TaskEventKind,
}

pub struct WorkspaceTask<'a> {
    db: &'a DbState,
    run_id: String,
    request_id: String,
    action_digest: String,
    owner: Option<TaskOwner>,
    approval: Option<(ApprovalTicket, Instant)>,
    authorized: bool,
    terminal: bool,
    process_started: bool,
    sequence: AtomicU64,
    sink: &'a (dyn Fn(TaskEvent) + Sync),
}

impl<'a> WorkspaceTask<'a> {
    pub(crate) fn open(
        runtime: &TaskRuntime,
        db: &'a DbState,
        request_id: String,
        action: &LocalAction,
        agent: Option<(TaskOwner, AgentTestPhase)>,
        sink: &'a (dyn Fn(TaskEvent) + Sync),
    ) -> Result<Self, String> {
        let run_id = new_id();
        let action_digest = action.digest()?;
        let (owner, phase) = agent.map_or((None, None), |(owner, phase)| (Some(owner), Some(phase)));
        if let Some(phase) = &phase { phase.validate_edit(action)?; }
        {
            let mut conn = db.0.lock().map_err(|_| "任务数据库暂不可用")?;
            let transaction = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(db_error)?;
            // Check and claim a manual request in the same SQLite write. Agent requests
            // use the distinct phase constraints; legacy baselines continue to reserve the turn.
            let inserted = transaction
                .execute(
                    "INSERT INTO workspace_task_v1
                     (id,owner_instance,request_id,engine,workspace_key,preset,status,started_ms)
                     SELECT ?1,?2,?3,?4,?5,?6,'accepted',?7
                     WHERE ?8 OR NOT EXISTS (
                         SELECT 1 FROM workspace_task_v1 WHERE engine=?4 AND request_id=?3
                     )",
                    params![
                        run_id,
                        runtime.instance,
                        request_id,
                        ENGINE,
                        workspace_key(&action.cwd),
                        action.preset,
                        chrono::Utc::now().timestamp_millis(),
                        owner.is_some(),
                    ],
                )
                .map_err(db_error)?;
            if inserted != 1 {
                return Err("该本地任务已有运行记录，未重复执行".into());
            }
            if let (Some(parent), Some(phase)) = (&owner, &phase) {
                if let Some(prior) = phase.baseline_run_id() {
                    let eligible: bool = transaction.query_row(
                        "SELECT EXISTS(SELECT 1 FROM workspace_task_v1 t
                         JOIN workspace_task_agent_phase_v2 p ON p.run_id=t.id
                         WHERE p.run_id=?1 AND p.thread_id=?2 AND p.turn_id=?3 AND p.phase='baseline'
                           AND p.action_digest=?4 AND t.status='failed' AND t.finished_ms IS NOT NULL
                           AND t.exit_code IS NOT NULL AND t.exit_code<>0)",
                        params![prior, parent.thread_id, parent.turn_id, action_digest],
                        |row| row.get(0),
                    ).map_err(db_error)?;
                    if !eligible {
                        return Err("复测必须对应本回合已确认的失败及同一个未变化的测试预设".into());
                    }
                } else if transaction.execute(
                    "INSERT INTO workspace_task_turn_v1(run_id, thread_id, turn_id, tool_call_id) VALUES(?1,?2,?3,?4)
                     ON CONFLICT(thread_id,turn_id) DO NOTHING",
                    params![run_id, parent.thread_id, parent.turn_id, parent.tool_call_id],
                ).map_err(db_error)? != 1 {
                    return Err("该回合已经尝试过本地测试，未重复执行".into());
                }
                if transaction.execute(
                    "INSERT INTO workspace_task_agent_phase_v2(run_id,thread_id,turn_id,tool_call_id,phase,baseline_run_id,action_digest)
                     VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT DO NOTHING",
                    params![run_id, parent.thread_id, parent.turn_id, parent.tool_call_id,
                        phase.key(), phase.baseline_run_id(), action_digest],
                ).map_err(db_error)? != 1 {
                    return Err("此测试阶段已经受理，未重复执行".into());
                }
            }
            transaction.commit().map_err(db_error)?;
        }
        let task = Self {
            db,
            run_id,
            request_id,
            action_digest,
            owner,
            approval: None,
            authorized: false,
            terminal: false,
            process_started: false,
            sequence: AtomicU64::new(0),
            sink,
        };
        task.emit(TaskEventKind::Started {
            agent_scope: phase.as_ref().map(|phase| AgentRunScope {
                phase: phase.key(),
                baseline_run_id: phase.baseline_run_id().map(str::to_owned),
                workspace_key: workspace_key(&action.cwd),
                workspace_root: action.cwd.clone(),
                preset: action.preset.clone(),
            }),
        });
        Ok(task)
    }

    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    fn status(&self, s: &str) -> Result<(), String> {
        self.db
            .0
            .lock()
            .map_err(|_| "任务数据库暂不可用")?
            .execute(
                "UPDATE workspace_task_v1 SET status=?1 WHERE id=?2",
                params![s, self.run_id],
            )
            .map_err(db_error)?;
        Ok(())
    }

    fn emit(&self, payload: TaskEventKind) {
        (self.sink)(TaskEvent {
            run_id: self.run_id.clone(),
            request_id: self.request_id.clone(),
            engine: ENGINE,
            seq: self.sequence.fetch_add(1, Ordering::Relaxed) + 1,
            owner: self.owner.clone(),
            payload,
        });
    }

    pub fn request_approval(&mut self, action: &LocalAction) -> Result<ApprovalTicket, String> {
        if !action.approval_required
            || self.approval.is_some()
            || self.authorized
            || self.terminal
            || action.digest()? != self.action_digest
        {
            return Err("审批动作不匹配或已使用".into());
        }
        let ticket = ApprovalTicket {
            request_id: new_id(),
            run_id: self.run_id.clone(),
            action_digest: self.action_digest.clone(),
        };
        self.status("awaiting_approval")?;
        self.approval = Some((ticket.clone(), Instant::now()));
        self.emit(TaskEventKind::ApprovalRequested {
            ticket: ticket.clone(),
            action: action.clone(),
        });
        Ok(ticket)
    }

    pub fn decide(&mut self, submitted: ApprovalTicket, allow: bool) -> Result<(), String> {
        let Some((ticket, issued)) = self.approval.as_ref() else {
            return Err("审批不存在或已处理".into());
        };
        if submitted.request_id != ticket.request_id
            || submitted.run_id != ticket.run_id
            || submitted.action_digest != ticket.action_digest
        {
            return Err("审批不属于本次动作".into());
        }
        self.authorized = allow && issued.elapsed() < APPROVAL_TTL;
        self.approval = None;
        self.emit(TaskEventKind::ApprovalClosed {
            accepted: self.authorized,
        });
        if !self.authorized {
            return Err("已取消或审批超时，测试未启动".into());
        }
        Ok(())
    }

    pub const fn approval_ttl() -> Duration {
        APPROVAL_TTL
    }

    pub fn begin_process(&mut self, current: &LocalAction) -> Result<String, String> {
        if current.digest()? != self.action_digest
            || (current.approval_required && !self.authorized)
            || self.terminal
            || self.process_started
        {
            return Err("动作已变化或未授权，请重新发起任务".into());
        }
        self.authorized = false;
        self.status("running")?;
        self.process_started = true;
        let process_id = new_id();
        self.emit(TaskEventKind::ProcessStarting {
            process_id: process_id.clone(),
        });
        Ok(process_id)
    }

    pub fn output(&self, process_id: &str, stderr: bool, bytes: &[u8]) {
        self.emit(TaskEventKind::ProcessOutput {
            process_id: process_id.to_string(),
            stderr,
            bytes: bytes.to_vec(),
        });
    }

    pub fn finish(
        &mut self,
        status: &'static str,
        exit_code: Option<i32>,
        truncated: bool,
    ) -> Result<(), String> {
        if self.terminal {
            return Err("任务已有结束结果".to_string());
        }
        self.db
            .0
            .lock()
            .map_err(|_| "任务数据库暂不可用")?
            .execute(
                "UPDATE workspace_task_v1 SET status=?1,finished_ms=?2,exit_code=?3 WHERE id=?4",
                params![
                    status,
                    chrono::Utc::now().timestamp_millis(),
                    exit_code,
                    self.run_id
                ],
            )
            .map_err(db_error)?;
        self.terminal = true;
        self.emit(TaskEventKind::Finished {
            status,
            exit_code,
            truncated,
        });
        Ok(())
    }
}

impl Drop for WorkspaceTask<'_> {
    fn drop(&mut self) {
        if !self.terminal {
            let _ = self.finish("unconfirmed", None, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn approval_is_one_shot_and_bound_to_run_action_and_directory() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        init_task_store(&conn).unwrap();
        let db = DbState(Mutex::new(conn));
        let runtime = TaskRuntime::default();
        let a = LocalAction {
            preset: "npm-test".into(),
            cwd: std::env::temp_dir(),
            executable: PathBuf::from("npm"),
            argv: vec!["test".into()],
            revision: "1".into(),
            approval_required: true,
        };
        let sink = |_: TaskEvent| {};
        let mut first =
            WorkspaceTask::open(&runtime, &db, "fixture-first".into(), &a, None, &sink).unwrap();
        let mut sibling =
            WorkspaceTask::open(&runtime, &db, "fixture-sibling".into(), &a, None, &sink).unwrap();
        let ticket = first.request_approval(&a).unwrap();
        let sibling_ticket = sibling.request_approval(&a).unwrap();
        assert!(first.decide(sibling_ticket, true).is_err());
        let mut wrong_digest = ticket.clone();
        wrong_digest.action_digest.push('0');
        assert!(first.decide(wrong_digest, true).is_err());
        let resumed = serde_json::to_value(
            TaskRuntime::default()
                .receipt(&db, &ticket.run_id)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(resumed["status"], "unconfirmed");
        assert!(first.begin_process(&a).is_err());
        first.decide(ticket.clone(), true).unwrap();
        assert!(first.decide(ticket, true).is_err());
        let mut moved = a.clone();
        moved.cwd.push("different-repo");
        assert!(first.begin_process(&moved).is_err());
        first.begin_process(&a).unwrap();
        assert!(first.begin_process(&a).is_err());
        first.finish("failed", Some(17), false).unwrap();
        assert!(first.finish("succeeded", Some(0), false).is_err());
        assert!(sibling.begin_process(&a).is_err());
    }
}

#[cfg(test)]
mod agent_phase_tests {
    use super::*;
    use std::sync::{Barrier, Mutex};

    struct Repo(PathBuf);
    impl Repo {
        fn new() -> Self {
            let d = std::env::temp_dir().join(format!("ls-retest-phase-{}", rand::random::<u64>()));
            std::fs::create_dir(&d).unwrap();
            Self(d.canonicalize().unwrap())
        }
        fn action(&self) -> LocalAction {
            LocalAction {preset:"npm-test".into(), cwd:self.0.clone(), executable:PathBuf::from("npm"),
                argv:vec!["--offline".into(),"test".into()], revision:"manifest-1".into(),approval_required:true}
        }
        fn patch(&self) -> SourceEditProof {
            let file=self.0.join("src.js");
            std::fs::write(&file,"old").unwrap();
            let old=SourceEditProof::read(&self.0,"src.js").unwrap();
            assert!(SourceEditProof::checked(old.clone(),old.clone()).is_none());
            std::fs::write(file,"new").unwrap();
            SourceEditProof::checked(old,SourceEditProof::read(&self.0,"src.js").unwrap()).unwrap()
        }
    }
    impl Drop for Repo { fn drop(&mut self) { let _=std::fs::remove_dir_all(&self.0); } }
    fn db() -> DbState {
        let conn=rusqlite::Connection::open_in_memory().unwrap();
        init_task_store(&conn).unwrap();
        DbState(Mutex::new(conn))
    }
    fn owner(turn: &str, call: &str) -> TaskOwner {
        TaskOwner{thread_id:"thread".into(),turn_id:turn.into(),tool_call_id:call.into()}
    }
    fn sink(_: TaskEvent) {}

    #[test]
    fn upgrades_old_ledger_without_unlocking_legacy_turns_or_losing_their_receipts() {
        let db=db();
        {
            let conn=db.0.lock().unwrap();
            conn.execute_batch("DROP TABLE workspace_task_agent_phase_v2;
              INSERT INTO workspace_task_v1(id,owner_instance,request_id,engine,workspace_key,preset,status,
                started_ms,finished_ms,exit_code) VALUES('old','legacy','req','native','old-root','npm-test','failed',1,2,1);
              INSERT INTO workspace_task_turn_v1(run_id,thread_id,turn_id,tool_call_id)
                VALUES('old','thread','old-turn','legacy-call');").unwrap();
            init_task_store(&conn).unwrap();
            init_task_store(&conn).unwrap();
        }
        let repo=Repo::new();
        let action=repo.action();
        let runtime=TaskRuntime::default();
        let old=runtime.receipt(&db,"old").unwrap().unwrap();
        assert_eq!(old.owner.unwrap().tool_call_id,"legacy-call");
        assert_eq!(old.exit_code,Some(1));
        assert!(WorkspaceTask::open(&runtime,&db,"new".into(),&action,
            Some((owner("old-turn","wrong-call"),AgentTestPhase::Baseline)),&sink).is_err());
        assert!(WorkspaceTask::open(&runtime,&db,"new".into(),&action,Some((owner("old-turn","late"),
            AgentTestPhase::AfterEdit{baseline_run_id:"old".into(),proof:repo.patch()})),&sink).is_err());
    }

    #[test]
    fn native_agent_started_reports_claimed_phase_workspace_and_original_run() {
        let db = db();
        let repo = Repo::new();
        let action = repo.action();
        let runtime = TaskRuntime::default();
        let events = Mutex::new(Vec::new());
        let collect = |event: TaskEvent| events.lock().unwrap().push(serde_json::to_value(event).unwrap());
        let mut manual = WorkspaceTask::open(&runtime, &db, "manual".into(), &action, None, &collect).unwrap();
        manual.finish("cancelled", None, false).unwrap();
        let mut first = WorkspaceTask::open(&runtime, &db, "before".into(), &action,
            Some((owner("turn", "before"), AgentTestPhase::Baseline)), &collect).unwrap();
        let prior = first.run_id().to_owned();
        first.finish("failed", Some(1), false).unwrap();
        let mut after = WorkspaceTask::open(&runtime, &db, "after".into(), &action,
            Some((owner("turn", "after"), AgentTestPhase::AfterEdit {
                baseline_run_id: prior.clone(), proof: repo.patch(),
            })), &collect).unwrap();
        after.finish("cancelled", None, false).unwrap();

        let events = events.lock().unwrap();
        assert!(events[0].get("agentScope").is_none());
        assert_eq!(events[2]["agentScope"], serde_json::json!({
            "phase": "baseline", "workspaceKey": workspace_key(&action.cwd),
            "workspaceRoot": action.cwd, "preset": action.preset,
        }));
        assert_eq!(events[4]["agentScope"], serde_json::json!({
            "phase": "after_edit", "baselineRunId": prior, "workspaceKey": workspace_key(&action.cwd),
            "workspaceRoot": action.cwd, "preset": action.preset,
        }));
        assert!(events[5].get("agentScope").is_none(), "scope belongs only on the start event");
        let receipt = serde_json::to_value(runtime.receipt(&db, after.run_id()).unwrap().unwrap()).unwrap();
        assert_eq!(receipt["status"], "cancelled");
        assert!(receipt.get("workspaceRoot").is_none());
    }

    #[test]
    fn denies_retest_after_nonfailure_and_after_unconfirmed_or_unknown_exit() {
        let db=db();
        let repo=Repo::new();
        let action=repo.action();
        let proof=repo.patch();
        let runtime=TaskRuntime::default();
        for (i,(status,exit)) in [
            ("succeeded",Some(0)),("denied",None),("cancelled",None),("timeout",None),
            ("failed",None),("rejected",None),("unconfirmed",None),("failed",Some(0))
        ].into_iter().enumerate() {
            let turn=format!("not-failed-{i}");
            let mut before=WorkspaceTask::open(&runtime,&db,"first".into(),&action,
                Some((owner(&turn,"first"),AgentTestPhase::Baseline)),&sink).unwrap();
            let first_id=before.run_id().to_string();
            before.finish(status,exit,false).unwrap();
            let phase=AgentTestPhase::AfterEdit{baseline_run_id:first_id,proof:proof.clone()};
            assert!(WorkspaceTask::open(&runtime,&db,"second".into(),&action,
                Some((owner(&turn,"second"),phase)),&sink).is_err(),"{status}, {exit:?}");
        }
        let pending=WorkspaceTask::open(&runtime,&db,"pending".into(),&action,
            Some((owner("pending","first"),AgentTestPhase::Baseline)),&sink).unwrap();
        assert!(WorkspaceTask::open(&TaskRuntime::default(),&db,"as-if-restarted".into(),&action,
            Some((owner("pending","second"),AgentTestPhase::AfterEdit{baseline_run_id:pending.run_id().into(),proof})),&sink).is_err());
    }

    #[test]
    fn after_edit_is_bound_to_original_turn_runner_revision_and_still_present_patch() {
        let db=db();
        let repo=Repo::new();
        let action=repo.action();
        let runtime=TaskRuntime::default();
        let mut first=WorkspaceTask::open(&runtime,&db,"first".into(),&action,
            Some((owner("turn","first"),AgentTestPhase::Baseline)),&sink).unwrap();
        let prior=first.run_id().to_string();
        first.finish("failed",Some(1),false).unwrap();
        let phase=AgentTestPhase::AfterEdit{baseline_run_id:prior,proof:repo.patch()};
        let mut wrong=action.clone();
        wrong.revision.push_str("-changed");
        assert!(WorkspaceTask::open(&runtime,&db,"wrong-manifest".into(),&wrong,Some((owner("turn","second"),phase.clone())),&sink).is_err());
        wrong.revision=action.revision.clone();
        wrong.executable=PathBuf::from("other-npm");
        assert!(WorkspaceTask::open(&runtime,&db,"wrong-executable".into(),&wrong,Some((owner("turn","second"),phase.clone())),&sink).is_err());
        assert!(WorkspaceTask::open(&runtime,&db,"wrong-turn".into(),&action,Some((owner("other","second"),phase.clone())),&sink).is_err());
        let other=Repo::new();
        assert!(WorkspaceTask::open(&runtime,&db,"different-project".into(),&other.action(),Some((owner("turn","second"),phase.clone())),&sink).is_err());
        std::fs::write(repo.0.join("src.js"),"old").unwrap();
        assert!(WorkspaceTask::open(&runtime,&db,"reverted-patch".into(),&action,Some((owner("turn","second"),phase)),&sink).is_err());
    }

    fn change(proof: &mut SourceEditProof, root: &Path, name: &str, text: &str) {
        let before = SourceEditProof::read(root, name).unwrap();
        std::fs::write(root.join(name), text).unwrap();
        proof.record(before, SourceEditProof::read(root, name));
    }

    #[test]
    fn retest_proof_tracks_net_changes_across_files_and_rechecks_all_of_them() {
        let repo = Repo::new();
        let root = &repo.0;
        let other = Repo::new();
        let mut proof = SourceEditProof::default();
        std::fs::write(root.join("a.js"), "already dirty").unwrap();
        std::fs::write(root.join("b.js"), "original").unwrap();
        change(&mut proof, root, "a.js", "first");
        change(&mut proof, root, "a.js", "second");
        change(&mut proof, root, "a.js", "already dirty");
        assert!(!proof.has_net_change() && !proof.is_current(root));
        change(&mut proof, root, "a.js", "fixed");
        change(&mut proof, root, "b.js", "partial");
        change(&mut proof, root, "b.js", "original");
        assert!(proof.has_net_change() && proof.is_current(root));
        assert!(!proof.is_current(&other.0));
        // Changing even a non-final file during approval invalidates the snapshot.
        std::fs::write(root.join("a.js"), "external").unwrap();
        assert!(!proof.is_current(root));
        change(&mut proof, root, "a.js", "fixed again");
        assert!(!proof.has_net_change() && !proof.is_current(root));
    }

    #[test]
    fn test_entry_points_and_non_source_files_cannot_supply_edit_proof() {
        let repo = Repo::new();
        std::fs::create_dir(repo.0.join("Tests")).unwrap();
        for name in ["test.mjs", "spec.ts", "Tests/suite.js", "a.test.ts", "build.rs", "package.json"] {
            std::fs::write(repo.0.join(name), "example").unwrap();
            assert!(SourceEditProof::read(&repo.0, name).is_none(), "{name}");
        }
    }


    #[test]
    fn source_proof_requires_a_real_nonignored_file_inside_the_selected_worktree() {
        let repo = Repo::new();
        let root = &repo.0;
        let git = |args: &[&str]| {
            let output = std::process::Command::new("git")
                .env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", if cfg!(windows) {"NUL"} else {"/dev/null"})
                .args(args).current_dir(root).output().unwrap();
            assert!(output.status.success(), "{args:?}");
        };
        git(&["init", "-q"]);
        let file = |name: &str| {
            let p = root.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "class A {}").unwrap();
        };
        let tracked = "src/main/java/订单/PriceWire.java";
        let untracked = "src/main/java/Ex[1].java";
        file(tracked);
        file(untracked);
        git(&["add", "--", tracked]);
        let index = std::fs::read(root.join(".git/index")).unwrap();
        let lookup = |name: &str| SourceEditProof::read(root, name);
        assert!(lookup(tracked).is_some());
        let mut pending = SourceEditProof::default();
        change(&mut pending, root, untracked, "class B {}");
        assert!(pending.is_current(root));
        std::fs::write(root.join(".gitignore"), "autogen/\nsrc/main/java/Ex*\n").unwrap();
        for name in ["autogen/temp.ts", "dist/out.js", "node_modules/pkg/index.js", "target/Foo.java",
            "src/Generated-Sources/Dto.java", "src/test/java/TestOne.java", "src/PriceWireTest.java",
            "src/pkg.d.ts", "src/entry.min.js", ".cache/file.rs", "vendor/app.go"] {
            file(name);
            assert!(lookup(name).is_none(), "{name}");
        }
        assert!(lookup(untracked).is_none());
        assert!(!pending.is_current(root));
        assert!(lookup(tracked).is_some());
        assert!(SourceEditProof::read(&root.join("src"), "main/java/订单/PriceWire.java").is_none());
        git(&["init", "-q", "nested"]);
        file("nested/Member.java");
        assert!(lookup("nested/Member.java").is_none());
        assert!(SourceEditProof::read(&root.join("nested"), "Member.java").is_some());
        assert_eq!(std::fs::read(root.join(".git/index")).unwrap(), index);
        // A broken worktree cannot be treated as an unversioned source directory.
        let broken = Repo::new();
        std::fs::write(broken.0.join(".git"), "bad metadata").unwrap();
        std::fs::write(broken.0.join("code.java"), "class A {}").unwrap();
        assert!(SourceEditProof::read(&broken.0, "code.java").is_none());
    }

    #[test]
    fn concurrent_requests_cannot_claim_more_than_two_slots_and_exact_replay_is_scoped() {
        let db=db();
        let repo=Repo::new();
        let action=repo.action();
        let runtime=TaskRuntime::default();
        let mut first=WorkspaceTask::open(&runtime,&db,"first".into(),&action,
            Some((owner("turn","first"),AgentTestPhase::Baseline)),&sink).unwrap();
        let prior=first.run_id().to_string();
        first.finish("failed",Some(1),false).unwrap();
        let phase=AgentTestPhase::AfterEdit{baseline_run_id:prior,proof:repo.patch()};
        assert!(WorkspaceTask::open(&runtime,&db,"reused-baseline-key".into(),&action,
            Some((owner("turn","first"),phase.clone())),&sink).is_err());
        let barrier=Barrier::new(3);
        let winner=std::thread::scope(|scope| {
            let launch=|call: &'static str| scope.spawn(|| {
                barrier.wait();
                let parent=owner("turn",call);
                let mut task=WorkspaceTask::open(&runtime,&db,call.into(),&action,Some((parent.clone(),phase.clone())),&sink).ok()?;
                task.finish("succeeded",Some(0),false).unwrap();
                Some((parent,task.run_id().to_string()))
            });
            let left=launch("left");
            let right=launch("right");
            barrier.wait();
            let (left,right)=(left.join().unwrap(),right.join().unwrap());
            assert_ne!(left.is_some(),right.is_some());
            left.or(right).unwrap()
        });
        let replay=TaskRuntime::default().exact_agent_replay(&db,&winner.0,&phase,&action).unwrap().unwrap();
        assert_eq!((replay.run_id,replay.exit_code),(winner.1,Some(0)));
        assert!(runtime.exact_agent_replay(&db,&owner("spoof","left"),&phase,&action).unwrap().is_none());
        assert!(runtime.exact_agent_replay(&db,&winner.0,&AgentTestPhase::Baseline,&action).unwrap().is_none());
        let count:i32=db.0.lock().unwrap().query_row("SELECT COUNT(*) FROM workspace_task_v1",[],|row|row.get(0)).unwrap();
        assert_eq!(count,2);
    }
}
