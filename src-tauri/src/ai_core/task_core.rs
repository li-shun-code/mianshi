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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskReceipt {
    run_id: String,
    request_id: String,
    engine: String,
    workspace_key: String,
    preset: String,
    status: String,
    started_ms: i64,
    finished_ms: Option<i64>,
    exit_code: Option<i32>,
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
            "t.engine=?1 AND t.request_id=?2 AND t.workspace_key=?3 AND o.run_id IS NULL
             ORDER BY t.rowid LIMIT 1",
            params![ENGINE, request_id, workspace_key(&binding.0)],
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
                 t.finished_ms, t.exit_code, t.owner_instance, o.thread_id, o.turn_id, o.tool_call_id
                 FROM workspace_task_v1 AS t LEFT JOIN workspace_task_turn_v1 AS o ON o.run_id=t.id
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

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum TaskEventKind {
    Started,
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
    pub fn open(
        runtime: &TaskRuntime,
        db: &'a DbState,
        request_id: String,
        action: &LocalAction,
        owner: Option<TaskOwner>,
        sink: &'a (dyn Fn(TaskEvent) + Sync),
    ) -> Result<Self, String> {
        let run_id = new_id();
        let action_digest = action.digest()?;
        {
            let mut conn = db.0.lock().map_err(|_| "任务数据库暂不可用")?;
            let transaction = conn.transaction().map_err(db_error)?;
            // Check and claim a manual request in the same SQLite write. Agent requests
            // use the separate thread/turn uniqueness constraint below.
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
            if let Some(parent) = &owner {
                if transaction.execute(
                    "INSERT INTO workspace_task_turn_v1(run_id, thread_id, turn_id, tool_call_id) VALUES(?1,?2,?3,?4)
                     ON CONFLICT(thread_id,turn_id) DO NOTHING",
                    params![run_id, parent.thread_id, parent.turn_id, parent.tool_call_id],
                ).map_err(db_error)? != 1 {
                    return Err("该回合已经尝试过本地测试，未重复执行".into());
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
        task.emit(TaskEventKind::Started);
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
