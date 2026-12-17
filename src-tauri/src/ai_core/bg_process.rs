//! Bounded persistent background process manager for long-running dev servers,
//! watchers, and interactive CLIs (`bg_start`, `bg_status`, `bg_send_input`, `bg_kill`).
//!
//! Enforces hard concurrency cap (8 running processes), `kill_on_drop(true)`,
//! Windows `CREATE_NO_WINDOW = 0x0800_0000`, hardline command blocking, sanitized env,
//! bounded ring-buffer output capture, and automatic >12KB disk offload.

use crate::ai_core::approval::{is_hardline_blocked_command, sanitized_child_env};
use crate::ai_core::output_offload::offload_large_output;
use crate::ai_core::workspace_tools::resolve_command_cwd;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex as AsyncMutex;

pub const MAX_CONCURRENT_BG_PROCESSES: usize = 8;
const MAX_RING_BUFFER_BYTES: usize = 256 * 1024;
const MAX_RETAINED_FINISHED: usize = 24;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static BG_TASK_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BgProcessSummary {
    pub task_id: String,
    pub label: String,
    pub command: String,
    pub cwd: String,
    pub status: String, // running | exited | killed
    pub exit_code: Option<i32>,
    pub pid: Option<u32>,
    pub started_at: String,
    pub elapsed_ms: u64,
    pub output_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BgStartResult {
    pub summary: BgProcessSummary,
    pub initial_output: String,
    pub offloaded_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BgProcessStatusView {
    pub summary: BgProcessSummary,
    pub output_tail: String,
    pub offloaded_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BgSendInputResult {
    pub task_id: String,
    pub bytes_written: usize,
    pub output_delta: String,
    pub offloaded_path: Option<String>,
}

struct BgProcessState {
    status: String,
    exit_code: Option<i32>,
    ring: VecDeque<u8>,
    total_output_bytes: usize,
}

impl BgProcessState {
    fn push_bytes(&mut self, data: &[u8]) {
        self.total_output_bytes = self.total_output_bytes.saturating_add(data.len());
        if data.len() >= MAX_RING_BUFFER_BYTES {
            self.ring.clear();
            let start = data.len() - MAX_RING_BUFFER_BYTES;
            self.ring.extend(&data[start..]);
            return;
        }
        let overflow = (self.ring.len() + data.len()).saturating_sub(MAX_RING_BUFFER_BYTES);
        if overflow > 0 {
            self.ring.drain(..overflow);
        }
        self.ring.extend(data);
    }

    fn snapshot_text(&self) -> String {
        let bytes: Vec<u8> = self.ring.iter().copied().collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

struct BgProcessEntry {
    task_id: String,
    label: String,
    command: String,
    cwd: String,
    pid: Option<u32>,
    started_at: String,
    started_instant: Instant,
    state: Arc<Mutex<BgProcessState>>,
    stdin: Arc<AsyncMutex<Option<ChildStdin>>>,
    child: Arc<AsyncMutex<Option<Child>>>,
}

impl BgProcessEntry {
    fn summary(&self) -> BgProcessSummary {
        let guard = self.state.lock().ok();
        let (status, exit_code, output_bytes) = match guard {
            Some(s) => (s.status.clone(), s.exit_code, s.total_output_bytes),
            None => ("unknown".to_string(), None, 0),
        };
        BgProcessSummary {
            task_id: self.task_id.clone(),
            label: self.label.clone(),
            command: self.command.clone(),
            cwd: self.cwd.clone(),
            status,
            exit_code,
            pid: self.pid,
            started_at: self.started_at.clone(),
            elapsed_ms: self.started_instant.elapsed().as_millis() as u64,
            output_bytes,
        }
    }
}

async fn drain_into_ring(mut stream: impl AsyncRead + Unpin, state: Arc<Mutex<BgProcessState>>) {
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if let Ok(mut guard) = state.lock() {
                    guard.push_bytes(&buf[..n]);
                }
            }
        }
    }
}

fn tail_by_lines(text: &str, tail_lines: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= tail_lines {
        return text.to_string();
    }
    lines[lines.len() - tail_lines..].join("\n")
}

pub struct BgProcessManager {
    entries: Mutex<HashMap<String, Arc<BgProcessEntry>>>,
    max_concurrent: usize,
}

impl BgProcessManager {
    pub fn new(max_concurrent: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            max_concurrent: max_concurrent.max(1),
        }
    }

    fn prune_finished_locked(map: &mut HashMap<String, Arc<BgProcessEntry>>) {
        let mut finished: Vec<(String, Instant)> = map
            .iter()
            .filter_map(|(k, v)| {
                let is_running = v
                    .state
                    .lock()
                    .map(|s| s.status == "running")
                    .unwrap_or(false);
                if is_running {
                    None
                } else {
                    Some((k.clone(), v.started_instant))
                }
            })
            .collect();
        if finished.len() <= MAX_RETAINED_FINISHED {
            return;
        }
        finished.sort_by_key(|(_, t)| *t);
        let to_remove = finished.len() - MAX_RETAINED_FINISHED;
        for (k, _) in finished.into_iter().take(to_remove) {
            map.remove(&k);
        }
    }

    pub async fn bg_start(
        &self,
        writable_roots: &[PathBuf],
        command: &str,
        cwd_arg: Option<&str>,
        label: Option<&str>,
    ) -> Result<BgStartResult, String> {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return Err("bg_start 失败：command 参数不能为空".to_string());
        }
        if let Some(reason) = is_hardline_blocked_command(trimmed) {
            return Err(format!("安全红线拦截：{reason}"));
        }
        let cwd = resolve_command_cwd(writable_roots, cwd_arg)?;

        {
            let mut map = self
                .entries
                .lock()
                .map_err(|_| "后台进程注册表锁异常".to_string())?;
            Self::prune_finished_locked(&mut map);
            let running_count = map
                .values()
                .filter(|e| {
                    e.state
                        .lock()
                        .map(|s| s.status == "running")
                        .unwrap_or(false)
                })
                .count();
            if running_count >= self.max_concurrent {
                return Err(format!(
                    "已达到后台进程并发上限（{} 个），请先使用 bg_kill 停止不需要的进程",
                    self.max_concurrent
                ));
            }
        }

        #[cfg(target_os = "windows")]
        let mut cmd = {
            use std::os::windows::process::CommandExt;
            let mut c = Command::new("cmd");
            c.args(["/D", "/S", "/C", trimmed]);
            c.creation_flags(CREATE_NO_WINDOW);
            c
        };

        #[cfg(not(target_os = "windows"))]
        let mut cmd = {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", trimmed]);
            c.process_group(0);
            c
        };

        cmd.current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .env_clear()
            .envs(sanitized_child_env())
            .env("NO_COLOR", "1")
            .env("GIT_TERMINAL_PROMPT", "0");

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动后台进程失败: {e}"))?;
        let pid = child.id();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let seq = BG_TASK_SEQ.fetch_add(1, Ordering::Relaxed);
        let task_id = format!("bg_{seq:04}");
        let clean_label = label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| trimmed.chars().take(48).collect());

        let state = Arc::new(Mutex::new(BgProcessState {
            status: "running".to_string(),
            exit_code: None,
            ring: VecDeque::new(),
            total_output_bytes: 0,
        }));

        if let Some(out) = stdout {
            tokio::spawn(drain_into_ring(out, Arc::clone(&state)));
        }
        if let Some(err) = stderr {
            tokio::spawn(drain_into_ring(err, Arc::clone(&state)));
        }

        let child_arc = Arc::new(AsyncMutex::new(Some(child)));
        let watch_child = Arc::clone(&child_arc);
        let watch_state = Arc::clone(&state);
        tokio::spawn(async move {
            loop {
                let done = {
                    let mut guard = watch_child.lock().await;
                    match guard.as_mut() {
                        Some(ch) => match ch.try_wait() {
                            Ok(Some(status)) => {
                                *guard = None;
                                Some(status.code())
                            }
                            Ok(None) => None,
                            Err(_) => {
                                *guard = None;
                                Some(None)
                            }
                        },
                        None => return,
                    }
                };
                if let Some(code) = done {
                    if let Ok(mut s) = watch_state.lock() {
                        if s.status == "running" {
                            s.status = "exited".to_string();
                            s.exit_code = code;
                        }
                    }
                    return;
                }
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        });

        let entry = Arc::new(BgProcessEntry {
            task_id: task_id.clone(),
            label: clean_label,
            command: trimmed.to_string(),
            cwd: cwd.display().to_string(),
            pid,
            started_at: chrono::Utc::now().to_rfc3339(),
            started_instant: Instant::now(),
            state: Arc::clone(&state),
            stdin: Arc::new(AsyncMutex::new(stdin)),
            child: child_arc,
        });

        {
            let mut map = self
                .entries
                .lock()
                .map_err(|_| "后台进程注册表锁异常".to_string())?;
            map.insert(task_id.clone(), Arc::clone(&entry));
        }

        // Briefly wait up to 200ms to capture immediate startup banner / early exit output.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let raw_initial = state
            .lock()
            .map(|s| s.snapshot_text())
            .unwrap_or_default();
        let offload = offload_large_output(
            writable_roots.first().map(|p| p.as_path()),
            "bg_start",
            &raw_initial,
            None,
        );

        Ok(BgStartResult {
            summary: entry.summary(),
            initial_output: offload.content,
            offloaded_path: offload.saved_path,
        })
    }

    pub async fn bg_status(
        &self,
        task_id: &str,
        tail_lines: Option<usize>,
        project_root: Option<&Path>,
    ) -> Result<BgProcessStatusView, String> {
        let entry = self.get_entry(task_id)?;
        let raw_text = entry
            .state
            .lock()
            .map(|s| s.snapshot_text())
            .unwrap_or_default();
        let clipped = match tail_lines {
            Some(n) if n > 0 => tail_by_lines(&raw_text, n.clamp(1, 2000)),
            _ => raw_text,
        };
        let offload = offload_large_output(project_root, "bg_status", &clipped, None);
        Ok(BgProcessStatusView {
            summary: entry.summary(),
            output_tail: offload.content,
            offloaded_path: offload.saved_path,
        })
    }

    pub async fn bg_send_input(
        &self,
        task_id: &str,
        input: &str,
        append_newline: bool,
        project_root: Option<&Path>,
    ) -> Result<BgSendInputResult, String> {
        let entry = self.get_entry(task_id)?;
        let before_len = entry
            .state
            .lock()
            .map(|s| s.snapshot_text().len())
            .unwrap_or(0);

        let mut payload = input.to_string();
        if append_newline && !payload.ends_with('\n') {
            payload.push('\n');
        }
        let bytes = payload.as_bytes();
        {
            let mut stdin_guard = entry.stdin.lock().await;
            let stdin = stdin_guard
                .as_mut()
                .ok_or_else(|| format!("后台进程 `{task_id}` 的 stdin 已关闭"))?;
            stdin
                .write_all(bytes)
                .await
                .map_err(|e| format!("向后台进程 `{task_id}` 写入 stdin 失败: {e}"))?;
            stdin
                .flush()
                .await
                .map_err(|e| format!("刷新后台进程 `{task_id}` stdin 失败: {e}"))?;
        }

        tokio::time::sleep(Duration::from_millis(220)).await;
        let after_text = entry
            .state
            .lock()
            .map(|s| s.snapshot_text())
            .unwrap_or_default();
        let delta = if after_text.len() > before_len {
            let mut idx = before_len;
            while idx > 0 && !after_text.is_char_boundary(idx) {
                idx -= 1;
            }
            after_text[idx..].to_string()
        } else {
            String::new()
        };
        let offload = offload_large_output(project_root, "bg_send_input", &delta, None);
        Ok(BgSendInputResult {
            task_id: task_id.to_string(),
            bytes_written: bytes.len(),
            output_delta: offload.content,
            offloaded_path: offload.saved_path,
        })
    }

    pub async fn bg_kill(&self, task_id: &str) -> Result<BgProcessSummary, String> {
        let entry = self.get_entry(task_id)?;
        {
            let mut stdin_guard = entry.stdin.lock().await;
            *stdin_guard = None;
        }
        #[cfg(unix)]
        if let Some(pid) = entry.pid.filter(|p| *p > 1 && *p <= i32::MAX as u32) {
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
        {
            let mut child_guard = entry.child.lock().await;
            if let Some(mut ch) = child_guard.take() {
                let _ = ch.kill().await;
                let _ = ch.wait().await;
            }
        }
        if let Ok(mut s) = entry.state.lock() {
            if s.status == "running" {
                s.status = "killed".to_string();
            }
        }
        Ok(entry.summary())
    }

    pub fn list_processes(&self) -> Vec<BgProcessSummary> {
        let Ok(map) = self.entries.lock() else {
            return Vec::new();
        };
        let mut list: Vec<BgProcessSummary> = map.values().map(|e| e.summary()).collect();
        list.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        list
    }

    fn get_entry(&self, task_id: &str) -> Result<Arc<BgProcessEntry>, String> {
        let clean = task_id.trim();
        let map = self
            .entries
            .lock()
            .map_err(|_| "后台进程注册表锁异常".to_string())?;
        map.get(clean)
            .cloned()
            .ok_or_else(|| format!("未找到后台进程 `{clean}`"))
    }
}

static GLOBAL_BG_MANAGER: OnceLock<BgProcessManager> = OnceLock::new();

pub fn global_bg_manager() -> &'static BgProcessManager {
    GLOBAL_BG_MANAGER.get_or_init(|| BgProcessManager::new(MAX_CONCURRENT_BG_PROCESSES))
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn tail_by_lines_and_ring_buffer_bound_output() {
        assert_eq!(tail_by_lines("a\nb\nc\nd", 2), "c\nd");
        assert_eq!(tail_by_lines("a\nb", 10), "a\nb");

        let mut st = BgProcessState {
            status: "running".to_string(),
            exit_code: None,
            ring: VecDeque::new(),
            total_output_bytes: 0,
        };
        let chunk = vec![b'x'; MAX_RING_BUFFER_BYTES + 128];
        st.push_bytes(&chunk);
        assert_eq!(st.ring.len(), MAX_RING_BUFFER_BYTES);
        assert_eq!(st.total_output_bytes, MAX_RING_BUFFER_BYTES + 128);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bg_lifecycle_start_stdin_status_kill_and_hardline_block() {
        let mgr = BgProcessManager::new(2);
        let root = std::env::temp_dir().canonicalize().expect("temp dir");
        let roots = vec![root.clone()];

        // Hardline command must be blocked before spawn
        let blocked = mgr.bg_start(&roots, "rm -rf /", None, None).await;
        assert!(blocked.is_err());

        // Interactive cat process
        let started = mgr
            .bg_start(&roots, "cat", None, Some("interactive-cat"))
            .await
            .expect("start cat");
        assert_eq!(started.summary.status, "running");
        let tid = started.summary.task_id.clone();

        let sent = mgr
            .bg_send_input(&tid, "hello_bg_pipe", true, Some(&root))
            .await
            .expect("send stdin");
        assert!(sent.output_delta.contains("hello_bg_pipe"));

        let status = mgr
            .bg_status(&tid, Some(20), Some(&root))
            .await
            .expect("bg_status");
        assert_eq!(status.summary.status, "running");
        assert!(status.output_tail.contains("hello_bg_pipe"));

        // Concurrency cap enforcement (cap=2)
        let p2 = mgr.bg_start(&roots, "sleep 30", None, Some("p2")).await.expect("p2");
        let p3 = mgr.bg_start(&roots, "sleep 30", None, Some("p3")).await;
        assert!(p3.is_err(), "third concurrent process must be rejected when cap is 2");

        let killed1 = mgr.bg_kill(&tid).await.expect("kill 1");
        assert_eq!(killed1.status, "killed");
        let killed2 = mgr.bg_kill(&p2.summary.task_id).await.expect("kill 2");
        assert_eq!(killed2.status, "killed");
    }

    #[tokio::test]
    async fn bg_status_offloads_output_exceeding_12kb() {
        let mgr = BgProcessManager::new(4);
        let tmp = std::env::temp_dir().join(format!("ls_agent_bg_offload_{}", rand::random::<u64>()));
        std::fs::create_dir_all(&tmp).expect("create tmp");
        let root = tmp.canonicalize().expect("canon");
        let roots = vec![root.clone()];

        let started = mgr
            .bg_start(&roots, "printf 'BG_HEAD\\n'; printf '%020000d\\n' 1; printf 'BG_TAIL\\n'", None, Some("big-out"))
            .await
            .expect("start big output");
        tokio::time::sleep(Duration::from_millis(250)).await;

        let status = mgr
            .bg_status(&started.summary.task_id, None, Some(&root))
            .await
            .expect("status");
        assert!(status.offloaded_path.is_some());
        assert!(status.output_tail.contains("BG_HEAD"));
        assert!(status.output_tail.contains("BG_TAIL"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
