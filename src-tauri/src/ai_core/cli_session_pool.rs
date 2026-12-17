//! Persistent local CLI session pool for Claude Code (`stream-json`) and Codex (`app-server` / `exec resume`).
//! Keeps a warm child process per `{namespace}:{sessionId}` + config signature so multi-turn chats
//! do not cold-start on every message, automatically resumes after unexpected crashes, and reaps
//! idle processes after 15 minutes.

use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Mutex as AsyncMutex,
    time::timeout,
};

pub const DEFAULT_IDLE_TTL: Duration = Duration::from_secs(15 * 60);
const MAX_LINE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliSessionSignature {
    pub provider_id: Option<i64>,
    pub provider_type: String,
    pub executable: PathBuf,
    pub model_name: String,
    pub working_dir: String,
    pub workspace_dirs: Vec<String>,
    pub permission_mode: String,
    pub allow_workspace_write: bool,
    pub read_only_tools: bool,
    pub cli_args: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliSessionSummary {
    pub session_key: String,
    pub provider_type: String,
    pub model_name: String,
    pub pid: Option<u32>,
    pub remote_session_id: Option<String>,
    pub idle_seconds: u64,
}

#[derive(Debug, Clone)]
pub struct CliTurnResult {
    pub text: String,
    pub pid: Option<u32>,
    pub remote_session_id: Option<String>,
    pub reused_process: bool,
    pub resumed_after_crash: bool,
}

struct ClaudePersistentProc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    pid: Option<u32>,
}

struct CodexAppServerProc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    pid: Option<u32>,
    thread_id: String,
    next_request_id: u64,
}

enum PersistentBackend {
    None,
    Claude(ClaudePersistentProc),
    CodexAppServer(CodexAppServerProc),
}

struct CliSessionEntry {
    signature: CliSessionSignature,
    backend: PersistentBackend,
    remote_session_id: Option<String>,
    codex_app_server_unsupported: bool,
    last_used: Instant,
}

impl CliSessionEntry {
    fn new(signature: CliSessionSignature) -> Self {
        Self {
            signature,
            backend: PersistentBackend::None,
            remote_session_id: None,
            codex_app_server_unsupported: false,
            last_used: Instant::now(),
        }
    }

    async fn shutdown_backend(&mut self) {
        match std::mem::replace(&mut self.backend, PersistentBackend::None) {
            PersistentBackend::None => {}
            PersistentBackend::Claude(mut proc) => {
                let _ = proc.child.start_kill();
                let _ = timeout(Duration::from_millis(500), proc.child.wait()).await;
            }
            PersistentBackend::CodexAppServer(mut proc) => {
                let _ = proc.child.start_kill();
                let _ = timeout(Duration::from_millis(500), proc.child.wait()).await;
            }
        }
    }

    fn current_pid(&self) -> Option<u32> {
        match &self.backend {
            PersistentBackend::None => None,
            PersistentBackend::Claude(p) => p.pid,
            PersistentBackend::CodexAppServer(p) => p.pid,
        }
    }
}

pub struct CliSessionPool {
    sessions: Mutex<HashMap<String, Arc<AsyncMutex<CliSessionEntry>>>>,
}

impl CliSessionPool {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn global() -> &'static Self {
        static POOL: OnceLock<CliSessionPool> = OnceLock::new();
        POOL.get_or_init(CliSessionPool::new)
    }

    /// Reaps sessions that have been idle longer than `max_idle`.
    pub async fn reap_idle_sessions(&self, max_idle: Duration) -> usize {
        let candidates: Vec<(String, Arc<AsyncMutex<CliSessionEntry>>)> = {
            let map = match self.sessions.lock() {
                Ok(m) => m,
                Err(_) => return 0,
            };
            map.iter().map(|(k, v)| (k.clone(), Arc::clone(v))).collect()
        };

        let mut reaped = 0usize;
        let now = Instant::now();
        for (key, entry_arc) in candidates {
            if let Ok(mut entry) = entry_arc.try_lock() {
                if now.duration_since(entry.last_used) >= max_idle {
                    entry.shutdown_backend().await;
                    if let Ok(mut map) = self.sessions.lock() {
                        if map.remove(&key).is_some() {
                            reaped += 1;
                        }
                    }
                }
            }
        }
        reaped
    }

    /// Resets (kills and removes) a specific session key or all sessions if `session_key` is empty.
    pub async fn reset_session(&self, session_key: &str) -> usize {
        let trimmed = session_key.trim();
        let removed: Vec<Arc<AsyncMutex<CliSessionEntry>>> = {
            let mut map = match self.sessions.lock() {
                Ok(m) => m,
                Err(_) => return 0,
            };
            if trimmed.is_empty() {
                map.drain().map(|(_, v)| v).collect()
            } else {
                let keys: Vec<String> = map
                    .keys()
                    .filter(|k| k.as_str() == trimmed || k.ends_with(&format!(":{trimmed}")))
                    .cloned()
                    .collect();
                keys.into_iter().filter_map(|k| map.remove(&k)).collect()
            }
        };
        let count = removed.len();
        for entry_arc in removed {
            let mut entry = entry_arc.lock().await;
            entry.shutdown_backend().await;
        }
        count
    }

    /// Resets all persistent CLI sessions belonging to a provider ID or provider type.
    pub async fn reset_for_provider(
        &self,
        provider_id: Option<i64>,
        provider_type: Option<&str>,
    ) -> usize {
        let entries: Vec<(String, Arc<AsyncMutex<CliSessionEntry>>)> = {
            let map = match self.sessions.lock() {
                Ok(m) => m,
                Err(_) => return 0,
            };
            map.iter().map(|(k, v)| (k.clone(), Arc::clone(v))).collect()
        };

        let mut removed = 0usize;
        for (key, entry_arc) in entries {
            let mut entry = entry_arc.lock().await;
            let matches_id = provider_id.is_some() && entry.signature.provider_id == provider_id;
            let matches_type = provider_type
                .map(|pt| entry.signature.provider_type == pt)
                .unwrap_or(false);
            if matches_id || matches_type {
                entry.shutdown_backend().await;
                if let Ok(mut map) = self.sessions.lock() {
                    if map.remove(&key).is_some() {
                        removed += 1;
                    }
                }
            }
        }
        removed
    }

    pub async fn list_sessions(&self) -> Vec<CliSessionSummary> {
        let entries: Vec<(String, Arc<AsyncMutex<CliSessionEntry>>)> = {
            let map = match self.sessions.lock() {
                Ok(m) => m,
                Err(_) => return Vec::new(),
            };
            map.iter().map(|(k, v)| (k.clone(), Arc::clone(v))).collect()
        };
        let now = Instant::now();
        let mut out = Vec::new();
        for (key, entry_arc) in entries {
            if let Ok(entry) = entry_arc.try_lock() {
                out.push(CliSessionSummary {
                    session_key: key,
                    provider_type: entry.signature.provider_type.clone(),
                    model_name: entry.signature.model_name.clone(),
                    pid: entry.current_pid(),
                    remote_session_id: entry.remote_session_id.clone(),
                    idle_seconds: now.duration_since(entry.last_used).as_secs(),
                });
            }
        }
        out
    }

    fn get_or_insert_entry(
        &self,
        session_key: &str,
        signature: &CliSessionSignature,
    ) -> Arc<AsyncMutex<CliSessionEntry>> {
        let mut map = self
            .sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        map.entry(session_key.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(CliSessionEntry::new(signature.clone()))))
            .clone()
    }

    /// Runs a Claude Code turn on a persistent `stream-json` child process, automatically
    /// reusing the live process across turns and falling back to `--resume <session_id>` on crash.
    pub async fn run_claude_turn<F, A>(
        &self,
        session_key: &str,
        signature: CliSessionSignature,
        prompt: &str,
        extra_args: &[String],
        timeout_secs: u64,
        mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
        on_delta: &mut F,
        on_activity: &mut A,
    ) -> Result<CliTurnResult, String>
    where
        F: FnMut(&str),
        A: FnMut(&str),
    {
        let _ = self.reap_idle_sessions(DEFAULT_IDLE_TTL).await;
        let entry_arc = self.get_or_insert_entry(session_key, &signature);
        let mut entry = entry_arc.lock().await;

        if entry.signature != signature {
            on_activity("status: 检测到模型/目录/权限变更，正在重建 Claude Code 常驻会话...");
            entry.shutdown_backend().await;
            entry.signature = signature.clone();
            entry.remote_session_id = None;
        }

        let mut resumed_after_crash = false;
        let mut attempt = 0u8;

        loop {
            attempt += 1;
            let mut reused_process = false;

            // Check if existing process is still alive
            if let PersistentBackend::Claude(ref mut proc) = entry.backend {
                match proc.child.try_wait() {
                    Ok(None) => {
                        reused_process = true;
                    }
                    _ => {
                        entry.shutdown_backend().await;
                    }
                }
            }

            if !reused_process {
                let resume_id = entry.remote_session_id.clone();
                if resume_id.is_some() {
                    resumed_after_crash = true;
                    on_activity("status: Claude Code 进程已退出，正在携带 session_id 自动 --resume 续接...");
                } else {
                    on_activity("status: 正在启动 Claude Code 常驻会话...");
                }
                let proc = spawn_claude_persistent(
                    &signature,
                    extra_args,
                    resume_id.as_deref(),
                )?;
                entry.backend = PersistentBackend::Claude(proc);
            } else {
                on_activity("status: 复用 Claude Code 常驻会话...");
            }

            let turn_res = {
                let PersistentBackend::Claude(ref mut proc) = entry.backend else {
                    unreachable!();
                };
                execute_claude_persistent_turn(
                    proc,
                    prompt,
                    timeout_secs,
                    &mut cancel_rx,
                    on_delta,
                    on_activity,
                )
                .await
            };

            entry.last_used = Instant::now();

            match turn_res {
                Ok((text, captured_sid)) => {
                    if let Some(sid) = captured_sid {
                        entry.remote_session_id = Some(sid);
                    }
                    let pid = entry.current_pid();
                    return Ok(CliTurnResult {
                        text,
                        pid,
                        remote_session_id: entry.remote_session_id.clone(),
                        reused_process,
                        resumed_after_crash,
                    });
                }
                Err(ClaudeTurnError::Cancelled) => {
                    entry.shutdown_backend().await;
                    return Err("已手动停止生成".to_string());
                }
                Err(ClaudeTurnError::ProcessExited {
                    captured_sid,
                    reason,
                }) => {
                    if let Some(sid) = captured_sid {
                        entry.remote_session_id = Some(sid);
                    }
                    entry.shutdown_backend().await;
                    if attempt == 1 && entry.remote_session_id.is_some() {
                        resumed_after_crash = true;
                        continue;
                    }
                    return Err(reason);
                }
                Err(ClaudeTurnError::Fatal(msg)) => {
                    entry.shutdown_backend().await;
                    return Err(msg);
                }
            }
        }
    }

    /// Runs a Codex turn on a persistent `codex app-server --listen stdio://` child process,
    /// supporting `turn/interrupt` on cancel, and smoothly falling back to `codex exec resume <thread_id>`
    /// if the local Codex binary does not support `app-server`.
    pub async fn run_codex_turn<F, A>(
        &self,
        session_key: &str,
        signature: CliSessionSignature,
        prompt: &str,
        extra_args: &[String],
        timeout_secs: u64,
        mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
        on_delta: &mut F,
        on_activity: &mut A,
    ) -> Result<CliTurnResult, String>
    where
        F: FnMut(&str),
        A: FnMut(&str),
    {
        let _ = self.reap_idle_sessions(DEFAULT_IDLE_TTL).await;
        let entry_arc = self.get_or_insert_entry(session_key, &signature);
        let mut entry = entry_arc.lock().await;

        if entry.signature != signature {
            on_activity("status: 检测到模型/目录/权限变更，正在重建 Codex 常驻会话...");
            entry.shutdown_backend().await;
            entry.signature = signature.clone();
            entry.remote_session_id = None;
            entry.codex_app_server_unsupported = false;
        }

        if !entry.codex_app_server_unsupported {
            let mut reused_process = false;
            if let PersistentBackend::CodexAppServer(ref mut proc) = entry.backend {
                match proc.child.try_wait() {
                    Ok(None) => reused_process = true,
                    _ => entry.shutdown_backend().await,
                }
            }

            if !reused_process {
                on_activity("status: 正在启动 Codex App Server 常驻会话...");
                match spawn_codex_app_server(&signature).await {
                    Ok(proc) => {
                        entry.remote_session_id = Some(proc.thread_id.clone());
                        entry.backend = PersistentBackend::CodexAppServer(proc);
                    }
                    Err(err) => {
                        on_activity(&format!(
                            "status: 本机 Codex 暂不支持 app-server（{err}），已平滑降级为 codex exec resume"
                        ));
                        entry.codex_app_server_unsupported = true;
                    }
                }
            } else {
                on_activity("status: 复用 Codex App Server 常驻线程...");
            }

            if let PersistentBackend::CodexAppServer(ref mut proc) = entry.backend {
                let res = execute_codex_app_server_turn(
                    proc,
                    &signature,
                    prompt,
                    timeout_secs,
                    &mut cancel_rx,
                    on_delta,
                    on_activity,
                )
                .await;
                entry.last_used = Instant::now();
                match res {
                    Ok(text) => {
                        let pid = entry.current_pid();
                        return Ok(CliTurnResult {
                            text,
                            pid,
                            remote_session_id: entry.remote_session_id.clone(),
                            reused_process,
                            resumed_after_crash: false,
                        });
                    }
                    Err(CodexTurnError::Cancelled) => {
                        return Err("已手动停止生成".to_string());
                    }
                    Err(CodexTurnError::ProtocolFallback(reason)) => {
                        on_activity(&format!(
                            "status: Codex App Server 协议降级（{reason}），切换 codex exec resume"
                        ));
                        entry.shutdown_backend().await;
                        entry.codex_app_server_unsupported = true;
                    }
                    Err(CodexTurnError::Fatal(msg)) => {
                        entry.shutdown_backend().await;
                        return Err(msg);
                    }
                }
            }
        }

        // Fallback path: `codex exec --json --skip-git-repo-check [resume <thread_id>]`
        let prev_thread_id = entry.remote_session_id.clone();
        let (text, new_thread_id) = execute_codex_exec_resume_turn(
            &signature,
            prev_thread_id.as_deref(),
            prompt,
            extra_args,
            timeout_secs,
            &mut cancel_rx,
            on_delta,
            on_activity,
        )
        .await?;
        if let Some(tid) = new_thread_id {
            entry.remote_session_id = Some(tid);
        }
        entry.last_used = Instant::now();
        Ok(CliTurnResult {
            text,
            pid: None,
            remote_session_id: entry.remote_session_id.clone(),
            reused_process: false,
            resumed_after_crash: prev_thread_id.is_some(),
        })
    }
}

fn configure_no_window(_cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        _cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn build_spawn_command(program: &Path, args: &[String]) -> Command {
    #[cfg(target_os = "windows")]
    {
        let ext = program
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "cmd" || ext == "bat" {
            let mut cmd = Command::new("cmd");
            cmd.arg("/C").arg(program);
            for a in args {
                cmd.arg(a);
            }
            configure_no_window(&mut cmd);
            cmd.kill_on_drop(true);
            return cmd;
        }
    }
    let mut cmd = Command::new(program);
    for a in args {
        cmd.arg(a);
    }
    configure_no_window(&mut cmd);
    cmd.kill_on_drop(true);
    cmd
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter()
        .any(|a| a == flag || a.starts_with(&format!("{flag}=")))
}

fn apply_common_cli_env(cmd: &mut Command, signature: &CliSessionSignature) {
    if !signature.working_dir.trim().is_empty() {
        let wd = Path::new(signature.working_dir.trim());
        if wd.is_dir() {
            cmd.current_dir(wd);
        }
    } else if let Some(first_dir) = signature.workspace_dirs.first() {
        let wd = Path::new(first_dir);
        if wd.is_dir() {
            cmd.current_dir(wd);
        }
    }
    cmd.env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .env("LANG", "C.UTF-8");
}

fn spawn_claude_persistent(
    signature: &CliSessionSignature,
    extra: &[String],
    resume_session_id: Option<&str>,
) -> Result<ClaudePersistentProc, String> {
    let mut args: Vec<String> = Vec::new();
    if !has_flag(extra, "-p") && !has_flag(extra, "--print") {
        args.push("-p".to_string());
    }
    if !has_flag(extra, "--input-format") {
        args.push("--input-format".to_string());
        args.push("stream-json".to_string());
    }
    if !has_flag(extra, "--output-format") {
        args.push("--output-format".to_string());
        args.push("stream-json".to_string());
    }
    if !has_flag(extra, "--verbose") {
        args.push("--verbose".to_string());
    }
    if !has_flag(extra, "--include-partial-messages") {
        args.push("--include-partial-messages".to_string());
    }
    if let Some(sid) = resume_session_id.filter(|s| !s.trim().is_empty()) {
        if !has_flag(extra, "--resume") {
            args.push("--resume".to_string());
            args.push(sid.to_string());
        }
    }

    let valid_dirs: Vec<String> = signature
        .workspace_dirs
        .iter()
        .filter(|d| !d.is_empty() && Path::new(d).is_dir())
        .cloned()
        .collect();

    if signature.allow_workspace_write && !valid_dirs.is_empty() {
        if !has_flag(extra, "--tools") {
            args.push("--tools".to_string());
            args.push("Read,Glob,Grep,Edit,Write,Bash".to_string());
        }
        if !has_flag(extra, "--permission-mode") {
            match signature.permission_mode.as_str() {
                "bypass" => {
                    args.push("--permission-mode".to_string());
                    args.push("bypassPermissions".to_string());
                }
                "ask" | "accept_edits" => {
                    args.push("--permission-mode".to_string());
                    args.push("acceptEdits".to_string());
                }
                _ => {}
            }
        }
        if !has_flag(extra, "--add-dir") {
            for d in &valid_dirs {
                args.push("--add-dir".to_string());
                args.push(d.clone());
            }
        }
    } else if signature.read_only_tools && !valid_dirs.is_empty() {
        if !has_flag(extra, "--tools") {
            args.push("--tools".to_string());
            args.push("Read,Glob,Grep".to_string());
        }
        if !has_flag(extra, "--allowedTools") && !has_flag(extra, "--allowed-tools") {
            args.push("--allowedTools".to_string());
            args.push("Read,Glob,Grep".to_string());
        }
        if !has_flag(extra, "--add-dir") {
            for d in &valid_dirs {
                args.push("--add-dir".to_string());
                args.push(d.clone());
            }
        }
    } else if !has_flag(extra, "--tools")
        && !has_flag(extra, "--allowedTools")
        && !has_flag(extra, "--allowed-tools")
        && !has_flag(extra, "--permission-mode")
    {
        args.push("--tools".to_string());
        args.push(String::new());
    }

    if !signature.model_name.trim().is_empty() && !has_flag(extra, "--model") {
        args.push("--model".to_string());
        args.push(signature.model_name.trim().to_string());
    }
    args.extend(extra.iter().cloned());

    let mut cmd = build_spawn_command(&signature.executable, &args);
    apply_common_cli_env(&mut cmd, signature);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 Claude Code 常驻进程失败: {e}"))?;
    let pid = child.id();
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法打开 Claude Code stdin".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法打开 Claude Code stdout".to_string())?;

    Ok(ClaudePersistentProc {
        child,
        stdin,
        stdout: BufReader::new(stdout),
        pid,
    })
}

enum ClaudeTurnError {
    Cancelled,
    ProcessExited {
        captured_sid: Option<String>,
        reason: String,
    },
    Fatal(String),
}

async fn wait_cancel(cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>) {
    if let Some(rx) = cancel_rx.as_mut() {
        if *rx.borrow() {
            return;
        }
        loop {
            match rx.changed().await {
                Ok(()) if *rx.borrow() => return,
                Ok(()) => continue,
                Err(_) => {
                    if *rx.borrow() {
                        return;
                    }
                    std::future::pending::<()>().await;
                }
            }
        }
    } else {
        std::future::pending::<()>().await;
    }
}

async fn execute_claude_persistent_turn<F, A>(
    proc: &mut ClaudePersistentProc,
    prompt: &str,
    timeout_secs: u64,
    cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
    on_activity: &mut A,
) -> Result<(String, Option<String>), ClaudeTurnError>
where
    F: FnMut(&str),
    A: FnMut(&str),
{
    let payload = json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": prompt
        }
    });
    let mut line_bytes =
        serde_json::to_vec(&payload).map_err(|e| ClaudeTurnError::Fatal(e.to_string()))?;
    line_bytes.push(b'\n');

    if let Err(e) = proc.stdin.write_all(&line_bytes).await {
        return Err(ClaudeTurnError::ProcessExited {
            captured_sid: None,
            reason: format!("写入 Claude Code stdin 失败: {e}"),
        });
    }
    if let Err(e) = proc.stdin.flush().await {
        return Err(ClaudeTurnError::ProcessExited {
            captured_sid: None,
            reason: format!("刷新 Claude Code stdin 失败: {e}"),
        });
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs.max(15));
    let mut line = String::new();
    let mut full = String::new();
    let mut saw_stream_delta = false;
    let mut captured_sid: Option<String> = None;

    loop {
        line.clear();
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(ClaudeTurnError::Fatal(format!(
                "Claude Code 响应超时（{timeout_secs}秒）"
            )));
        }

        let read_res = tokio::select! {
            biased;
            _ = wait_cancel(cancel_rx) => {
                return Err(ClaudeTurnError::Cancelled);
            }
            res = timeout(remaining, proc.stdout.read_line(&mut line)) => res,
        };

        let n = match read_res {
            Err(_) => {
                return Err(ClaudeTurnError::Fatal(format!(
                    "Claude Code 响应超时（{timeout_secs}秒）"
                )));
            }
            Ok(Err(e)) => {
                return Err(ClaudeTurnError::ProcessExited {
                    captured_sid,
                    reason: format!("读取 Claude Code 输出失败: {e}"),
                });
            }
            Ok(Ok(0)) => {
                if !full.is_empty() {
                    return Ok((full, captured_sid));
                }
                return Err(ClaudeTurnError::ProcessExited {
                    captured_sid,
                    reason: "Claude Code 进程意外退出".to_string(),
                });
            }
            Ok(Ok(n)) => n,
        };

        if n > MAX_LINE_BYTES {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        if let Some(sid) = val
            .get("session_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            captured_sid = Some(sid.to_string());
        }

        let event_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        match event_type {
            "stream_event" => {
                if let Some(ev) = val.get("event") {
                    if ev.get("type").and_then(Value::as_str) == Some("content_block_delta") {
                        if let Some(delta) = ev.get("delta") {
                            if delta.get("type").and_then(Value::as_str) == Some("text_delta") {
                                if let Some(t) = delta.get("text").and_then(Value::as_str) {
                                    if !t.is_empty() {
                                        saw_stream_delta = true;
                                        full.push_str(t);
                                        on_delta(t);
                                    }
                                }
                            } else if delta.get("type").and_then(Value::as_str)
                                == Some("thinking_delta")
                            {
                                on_activity("status: Claude 正在深度思考...");
                            }
                        }
                    }
                }
            }
            "assistant" => {
                if let Some(blocks) = val
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                {
                    let mut assembled = String::new();
                    for b in blocks {
                        match b.get("type").and_then(Value::as_str) {
                            Some("text") => {
                                if let Some(t) = b.get("text").and_then(Value::as_str) {
                                    assembled.push_str(t);
                                }
                            }
                            Some("tool_use") => {
                                let name = b
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("tool");
                                on_activity(&format!("tool: {name}"));
                            }
                            _ => {}
                        }
                    }
                    if !saw_stream_delta && !assembled.is_empty() {
                        if let Some(suffix) = assembled.strip_prefix(&full) {
                            if !suffix.is_empty() {
                                full.push_str(suffix);
                                on_delta(suffix);
                            }
                        } else if full.is_empty() {
                            full.push_str(&assembled);
                            on_delta(&assembled);
                        }
                    }
                }
            }
            "result" => {
                let is_err = val
                    .get("is_error")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if let Some(res_text) = val
                    .get("result")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    if is_err && full.is_empty() {
                        return Err(ClaudeTurnError::Fatal(res_text.to_string()));
                    }
                    if full.is_empty() {
                        full.push_str(res_text);
                        on_delta(res_text);
                    }
                }
                return Ok((full, captured_sid));
            }
            _ => {}
        }
    }
}

async fn send_json_line(stdin: &mut ChildStdin, val: &Value) -> Result<(), String> {
    let mut bytes = serde_json::to_vec(val).map_err(|e| format!("序列化 JSON 失败: {e}"))?;
    bytes.push(b'\n');
    stdin
        .write_all(&bytes)
        .await
        .map_err(|e| format!("写入 Codex stdin 失败: {e}"))?;
    stdin
        .flush()
        .await
        .map_err(|e| format!("刷新 Codex stdin 失败: {e}"))
}

async fn read_json_line(stdout: &mut BufReader<ChildStdout>) -> Result<Value, String> {
    let mut line = String::new();
    let n = stdout
        .read_line(&mut line)
        .await
        .map_err(|e| format!("读取 Codex stdout 失败: {e}"))?;
    if n == 0 {
        return Err("Codex App Server 已退出".to_string());
    }
    serde_json::from_str::<Value>(line.trim())
        .map_err(|_| "Codex App Server 返回非 JSON 内容".to_string())
}

async fn spawn_codex_app_server(
    signature: &CliSessionSignature,
) -> Result<CodexAppServerProc, String> {
    let args = vec![
        "app-server".to_string(),
        "--listen".to_string(),
        "stdio://".to_string(),
    ];
    let mut cmd = build_spawn_command(&signature.executable, &args);
    apply_common_cli_env(&mut cmd, signature);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动 codex app-server: {e}"))?;
    let pid = child.id();
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法打开 codex stdin".to_string())?;
    let stdout_raw = child
        .stdout
        .take()
        .ok_or_else(|| "无法打开 codex stdout".to_string())?;
    let mut stdout = BufReader::new(stdout_raw);

    let handshake = timeout(Duration::from_secs(10), async {
        // 1. initialize
        send_json_line(
            &mut stdin,
            &json!({
                "id": 1,
                "method": "initialize",
                "params": {
                    "clientInfo": {
                        "name": "ls-agent",
                        "title": "ls-agent",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
        )
        .await?;

        loop {
            let msg = read_json_line(&mut stdout).await?;
            if msg.get("id").and_then(Value::as_u64) == Some(1) {
                if msg.get("error").is_some() {
                    return Err("initialize 被拒绝".to_string());
                }
                break;
            }
        }

        // 2. initialized notification
        send_json_line(&mut stdin, &json!({ "method": "initialized" })).await?;

        // 3. thread/start
        let cwd = if !signature.working_dir.trim().is_empty() {
            signature.working_dir.trim().to_string()
        } else if let Some(first) = signature.workspace_dirs.first() {
            first.clone()
        } else {
            std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| ".".to_string())
        };
        let sandbox = if signature.allow_workspace_write {
            if signature.permission_mode == "bypass" {
                "danger-full-access"
            } else {
                "workspace-write"
            }
        } else {
            "read-only"
        };
        let approval_policy = if signature.permission_mode == "bypass" {
            "never"
        } else {
            "on-request"
        };
        let mut thread_params = json!({
            "cwd": cwd,
            "sandbox": sandbox,
            "approvalPolicy": approval_policy
        });
        if !signature.model_name.trim().is_empty() {
            thread_params["model"] = json!(signature.model_name.trim());
        }
        send_json_line(
            &mut stdin,
            &json!({
                "id": 2,
                "method": "thread/start",
                "params": thread_params
            }),
        )
        .await?;

        let thread_id = loop {
            let msg = read_json_line(&mut stdout).await?;
            if msg.get("id").and_then(Value::as_u64) == Some(2) {
                if msg.get("error").is_some() {
                    return Err("thread/start 被拒绝".to_string());
                }
                let tid = msg
                    .pointer("/result/thread/id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if tid.is_empty() {
                    return Err("thread/start 未返回有效 threadId".to_string());
                }
                break tid;
            }
        };
        Ok::<String, String>(thread_id)
    })
    .await;

    match handshake {
        Ok(Ok(thread_id)) => Ok(CodexAppServerProc {
            child,
            stdin,
            stdout,
            pid,
            thread_id,
            next_request_id: 3,
        }),
        Ok(Err(e)) => {
            let _ = child.start_kill();
            Err(e)
        }
        Err(_) => {
            let _ = child.start_kill();
            Err("握手超时".to_string())
        }
    }
}

enum CodexTurnError {
    Cancelled,
    ProtocolFallback(String),
    Fatal(String),
}

async fn execute_codex_app_server_turn<F, A>(
    proc: &mut CodexAppServerProc,
    signature: &CliSessionSignature,
    prompt: &str,
    timeout_secs: u64,
    cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
    on_activity: &mut A,
) -> Result<String, CodexTurnError>
where
    F: FnMut(&str),
    A: FnMut(&str),
{
    let req_id = proc.next_request_id;
    proc.next_request_id += 1;

    let mut params = json!({
        "threadId": proc.thread_id,
        "input": [{ "type": "text", "text": prompt, "text_elements": [] }]
    });
    if !signature.model_name.trim().is_empty() {
        params["model"] = json!(signature.model_name.trim());
    }

    send_json_line(
        &mut proc.stdin,
        &json!({
            "id": req_id,
            "method": "turn/start",
            "params": params
        }),
    )
    .await
    .map_err(CodexTurnError::ProtocolFallback)?;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs.max(15));
    let mut full = String::new();
    let mut turn_id: Option<String> = None;

    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(CodexTurnError::Fatal(format!(
                "Codex 响应超时（{timeout_secs}秒）"
            )));
        }

        let msg = tokio::select! {
            biased;
            _ = wait_cancel(cancel_rx) => {
                if let Some(ref tid) = turn_id {
                    let int_id = proc.next_request_id;
                    proc.next_request_id += 1;
                    let _ = send_json_line(
                        &mut proc.stdin,
                        &json!({
                            "id": int_id,
                            "method": "turn/interrupt",
                            "params": {
                                "threadId": proc.thread_id,
                                "turnId": tid
                            }
                        }),
                    ).await;
                }
                return Err(CodexTurnError::Cancelled);
            }
            res = timeout(remaining, read_json_line(&mut proc.stdout)) => {
                match res {
                    Err(_) => return Err(CodexTurnError::Fatal(format!("Codex 响应超时（{timeout_secs}秒）"))),
                    Ok(Err(e)) => return Err(CodexTurnError::ProtocolFallback(e)),
                    Ok(Ok(v)) => v,
                }
            }
        };

        // Handle turn/start response
        if msg.get("id").and_then(Value::as_u64) == Some(req_id) {
            if msg.get("error").is_some() {
                return Err(CodexTurnError::ProtocolFallback("turn/start 返回错误".to_string()));
            }
            if let Some(tid) = msg.pointer("/result/turn/id").and_then(Value::as_str) {
                turn_id = Some(tid.to_string());
            }
            continue;
        }

        // Handle server-initiated approval requests
        if let (Some(srv_id), Some(method)) = (
            msg.get("id"),
            msg.get("method").and_then(Value::as_str),
        ) {
            let decision = if signature.allow_workspace_write
                || signature.permission_mode == "bypass"
            {
                "accept"
            } else {
                "decline"
            };
            let reply = match method {
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                    on_activity(&format!("tool: codex approval ({decision})"));
                    json!({ "id": srv_id, "result": { "decision": decision } })
                }
                _ => json!({
                    "id": srv_id,
                    "error": { "code": -32601, "message": "Unsupported server request" }
                }),
            };
            let _ = send_json_line(&mut proc.stdin, &reply).await;
            continue;
        }

        // Handle notifications
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").unwrap_or(&Value::Null);
        match method {
            "item/agentMessage/delta" => {
                if let Some(delta) = params.get("delta").and_then(Value::as_str) {
                    if !delta.is_empty() {
                        full.push_str(delta);
                        on_delta(delta);
                    }
                }
            }
            "item/started" => {
                if let Some(item_type) = params.pointer("/item/type").and_then(Value::as_str) {
                    on_activity(&format!("tool: codex {item_type}"));
                }
            }
            "turn/completed" => {
                let status = params
                    .pointer("/turn/status")
                    .and_then(Value::as_str)
                    .unwrap_or("completed");
                if status == "failed" && full.is_empty() {
                    let err_msg = params
                        .pointer("/turn/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or("Codex 执行失败");
                    return Err(CodexTurnError::Fatal(err_msg.to_string()));
                }
                return Ok(full);
            }
            _ => {}
        }
    }
}

async fn execute_codex_exec_resume_turn<F, A>(
    signature: &CliSessionSignature,
    prev_thread_id: Option<&str>,
    prompt: &str,
    extra: &[String],
    timeout_secs: u64,
    cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
    on_activity: &mut A,
) -> Result<(String, Option<String>), String>
where
    F: FnMut(&str),
    A: FnMut(&str),
{
    let mut args = vec!["exec".to_string()];
    if let Some(tid) = prev_thread_id.filter(|s| !s.trim().is_empty()) {
        args.push("resume".to_string());
        args.push(tid.to_string());
    }
    if !has_flag(extra, "--skip-git-repo-check") {
        args.push("--skip-git-repo-check".to_string());
    }
    if !has_flag(extra, "--json") && !has_flag(extra, "--experimental-json") {
        args.push("--json".to_string());
    }
    if !signature.model_name.trim().is_empty()
        && !has_flag(extra, "-m")
        && !has_flag(extra, "--model")
    {
        args.push("-m".to_string());
        args.push(signature.model_name.trim().to_string());
    }
    args.extend(extra.iter().cloned());
    args.push("-".to_string());

    let mut cmd = build_spawn_command(&signature.executable, &args);
    apply_common_cli_env(&mut cmd, signature);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 codex exec 失败: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let p = prompt.as_bytes().to_vec();
        tokio::spawn(async move {
            let _ = stdin.write_all(&p).await;
            let _ = stdin.shutdown().await;
        });
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法打开 codex exec stdout".to_string())?;
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let mut full = String::new();
    let mut thread_id: Option<String> = prev_thread_id.map(str::to_string);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs.max(15));

    loop {
        line.clear();
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            let _ = child.start_kill();
            return Err(format!("Codex 执行超时（{timeout_secs}秒）"));
        }
        let read_res = tokio::select! {
            biased;
            _ = wait_cancel(cancel_rx) => {
                let _ = child.start_kill();
                return Err("已手动停止生成".to_string());
            }
            res = timeout(remaining, reader.read_line(&mut line)) => res,
        };
        let n = match read_res {
            Err(_) => {
                let _ = child.start_kill();
                return Err(format!("Codex 执行超时（{timeout_secs}秒）"));
            }
            Ok(Err(e)) => return Err(format!("读取 codex exec 输出失败: {e}")),
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => n,
        };
        if n > MAX_LINE_BYTES {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        match val.get("type").and_then(Value::as_str).unwrap_or("") {
            "thread.started" => {
                if let Some(tid) = val.get("thread_id").and_then(Value::as_str) {
                    thread_id = Some(tid.to_string());
                }
            }
            "item.completed" => {
                if val.pointer("/item/type").and_then(Value::as_str) == Some("agent_message") {
                    if let Some(text) = val.pointer("/item/text").and_then(Value::as_str) {
                        if !text.is_empty() {
                            if !full.is_empty() {
                                full.push('\n');
                                on_delta("\n");
                            }
                            full.push_str(text);
                            on_delta(text);
                        }
                    }
                }
            }
            "item.started" => {
                if let Some(t) = val.pointer("/item/type").and_then(Value::as_str) {
                    on_activity(&format!("tool: codex {t}"));
                }
            }
            _ => {}
        }
    }

    let _ = child.wait().await;
    Ok((full, thread_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn find_python3() -> PathBuf {
        ["/usr/bin/python3", "/opt/homebrew/bin/python3", "/usr/local/bin/python3"]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
            .expect("python3 must exist for stdio CLI subprocess tests")
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn claude_persistent_session_reuses_same_pid_across_turns_and_resumes_after_crash() {
        let _python = find_python3();
        let tmp = std::env::temp_dir().join(format!("fake-claude-stream-{}.py", std::process::id()));
        let script = r#"#!/usr/bin/env python3
import json, os, sys
args = sys.argv[1:]
assert '--input-format' in args and 'stream-json' in args, f"missing stream-json: {args}"
assert '--output-format' in args, f"missing output-format: {args}"
resume_id = None
if '--resume' in args:
    idx = args.index('--resume')
    if idx + 1 < len(args):
        resume_id = args[idx + 1]
sid = resume_id or f"sess-{os.getpid()}"
print(json.dumps({"type": "system", "subtype": "init", "session_id": sid}), flush=True)
for raw in sys.stdin:
    raw = raw.strip()
    if not raw:
        continue
    msg = json.loads(raw)
    content = msg.get("message", {}).get("content", "")
    if "CRASH_NOW" in content and resume_id is None:
        sys.exit(1)
    reply = f"pid={os.getpid()}|sid={sid}|resumed={resume_id is not None}|echo={content}"
    print(json.dumps({
        "type": "stream_event",
        "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": reply}}
    }), flush=True)
    print(json.dumps({"type": "result", "session_id": sid, "result": reply}), flush=True)
"#;
        std::fs::write(&tmp, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).unwrap();

        let pool = CliSessionPool::new();
        let sig = CliSessionSignature {
            provider_id: Some(1),
            provider_type: "claude_code".to_string(),
            executable: tmp.clone(),
            model_name: "claude-sonnet-4-6".to_string(),
            working_dir: String::new(),
            workspace_dirs: vec![],
            permission_mode: "ask".to_string(),
            allow_workspace_write: false,
            read_only_tools: false,
            cli_args: String::new(),
        };
        let extra: Vec<String> = vec![];

        // Turn 1: cold start
        let mut d1 = String::new();
        let r1 = pool
            .run_claude_turn(
                "chat:test-claude",
                sig.clone(),
                "hello-1",
                &extra,
                15,
                None,
                &mut |s| d1.push_str(s),
                &mut |_| {},
            )
            .await
            .unwrap();
        assert!(!r1.reused_process);
        assert!(r1.pid.is_some());
        assert!(r1.remote_session_id.is_some());
        assert_eq!(d1, r1.text);

        // Turn 2: MUST reuse exact same child PID without respawning
        let mut d2 = String::new();
        let r2 = pool
            .run_claude_turn(
                "chat:test-claude",
                sig.clone(),
                "hello-2",
                &extra,
                15,
                None,
                &mut |s| d2.push_str(s),
                &mut |_| {},
            )
            .await
            .unwrap();
        assert!(r2.reused_process, "Turn 2 must reuse persistent process");
        assert_eq!(r1.pid, r2.pid, "Turn 2 must have identical PID as Turn 1");
        assert!(r2.text.contains("echo=hello-2"));

        // Turn 3: simulate crash -> pool MUST auto-resume with --resume <session_id>
        let mut d3 = String::new();
        let r3 = pool
            .run_claude_turn(
                "chat:test-claude",
                sig.clone(),
                "CRASH_NOW",
                &extra,
                15,
                None,
                &mut |s| d3.push_str(s),
                &mut |_| {},
            )
            .await
            .unwrap();
        assert!(r3.resumed_after_crash, "Turn 3 must auto-resume after crash");
        assert_ne!(r2.pid, r3.pid, "Respawned process has new PID");
        assert_eq!(r1.remote_session_id, r3.remote_session_id, "Session ID preserved via --resume");
        assert!(r3.text.contains("resumed=True"));

        pool.reset_session("chat:test-claude").await;
        let _ = std::fs::remove_file(&tmp);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn codex_app_server_persistent_session_reuses_same_pid_and_rebuilds_on_model_switch() {
        let python = find_python3();
        let tmp = std::env::temp_dir().join(format!("fake-codex-app-server-{}.py", std::process::id()));
        let script = r#"#!/usr/bin/env python3
import json, os, sys
if len(sys.argv) >= 2 and sys.argv[1] == "app-server":
    tid = f"thr-{os.getpid()}"
    for raw in sys.stdin:
        msg = json.loads(raw)
        method = msg.get("method")
        req_id = msg.get("id")
        if method == "initialize":
            print(json.dumps({"id": req_id, "result": {"userAgent": "codex/test"}}), flush=True)
        elif method == "initialized":
            continue
        elif method == "thread/start":
            print(json.dumps({"id": req_id, "result": {"thread": {"id": tid}}}), flush=True)
        elif method == "turn/start":
            prompt = msg["params"]["input"][0]["text"]
            model = msg["params"].get("model", "")
            print(json.dumps({"id": req_id, "result": {"turn": {"id": "turn-1", "status": "inProgress"}}}), flush=True)
            print(json.dumps({"method": "item/agentMessage/delta", "params": {"threadId": tid, "turnId": "turn-1", "delta": f"codex_pid={os.getpid()}|model={model}|q={prompt}"}}), flush=True)
            print(json.dumps({"method": "turn/completed", "params": {"threadId": tid, "turn": {"id": "turn-1", "status": "completed"}}}), flush=True)
"#;
        std::fs::write(&tmp, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).unwrap();

        // Wrap via python3 shim or direct executable
        let _ = python;
        let pool = CliSessionPool::new();
        let mut sig = CliSessionSignature {
            provider_id: Some(2),
            provider_type: "codex".to_string(),
            executable: tmp.clone(),
            model_name: "gpt-5.3-codex".to_string(),
            working_dir: String::new(),
            workspace_dirs: vec![],
            permission_mode: "ask".to_string(),
            allow_workspace_write: false,
            read_only_tools: false,
            cli_args: String::new(),
        };

        let r1 = pool
            .run_codex_turn("chat:test-codex", sig.clone(), "hi-1", &[], 15, None, &mut |_| {}, &mut |_| {})
            .await
            .unwrap();
        assert!(!r1.reused_process);
        assert!(r1.text.contains("model=gpt-5.3-codex"));

        let r2 = pool
            .run_codex_turn("chat:test-codex", sig.clone(), "hi-2", &[], 15, None, &mut |_| {}, &mut |_| {})
            .await
            .unwrap();
        assert!(r2.reused_process, "Turn 2 must reuse codex app-server PID");
        assert_eq!(r1.pid, r2.pid);

        // Switch model -> signature changes -> must rebuild with new PID
        sig.model_name = "o3".to_string();
        let r3 = pool
            .run_codex_turn("chat:test-codex", sig.clone(), "hi-3", &[], 15, None, &mut |_| {}, &mut |_| {})
            .await
            .unwrap();
        assert!(!r3.reused_process, "Model switch must rebuild persistent process");
        assert_ne!(r2.pid, r3.pid);
        assert!(r3.text.contains("model=o3"));

        // Idle reaper test
        let reaped = pool.reap_idle_sessions(Duration::from_nanos(1)).await;
        assert_eq!(reaped, 1);
        let _ = std::fs::remove_file(&tmp);
    }
}
