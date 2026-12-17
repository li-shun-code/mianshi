use crate::hermes_bridge::protocol::{
    build_initialize_request, build_permission_response, build_session_cancel_request,
    build_session_new_request, build_session_prompt_request, parse_inbound_line, parse_stop_reason,
    InboundAcpMessage, PermissionDecision, PromptStopReason,
};
use crate::hermes_bridge::runtime::HermesRuntimeSpec;
use crate::process_util::apply_no_window_tokio;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{broadcast, mpsc, oneshot, Mutex, RwLock};

const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(15);
const SESSION_NEW_TIMEOUT: Duration = Duration::from_secs(45);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HermesEventEnvelope {
    pub session_id: String,
    pub run_id: String,
    pub seq: u64,
    pub kind: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HermesSessionSummary {
    pub session_id: String,
    pub acp_session_id: String,
    pub cwd: String,
    pub running: bool,
    pub pending_permissions: usize,
}

struct AcpSessionHandle {
    session_id: String,
    acp_session_id: String,
    cwd: String,
    child: Mutex<Child>,
    stdin_tx: mpsc::UnboundedSender<String>,
    next_rpc_id: AtomicU64,
    pending_rpc: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>,
    pending_permissions: Arc<Mutex<HashMap<String, Value>>>,
    running: Arc<AtomicBool>,
    active_run_id: Arc<Mutex<String>>,
    seq: Arc<AtomicU64>,
}

impl AcpSessionHandle {
    fn next_id(&self) -> u64 {
        self.next_rpc_id.fetch_add(1, Ordering::SeqCst)
    }

    async fn send_rpc(&self, req: Value, timeout: Duration) -> Result<Value, String> {
        let id = req
            .get("id")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| "missing numeric rpc id".to_string())?;
        let line = serde_json::to_string(&req).map_err(|e| format!("serialize rpc failed: {e}"))?;
        let (tx, rx) = oneshot::channel();
        {
            let mut map = self.pending_rpc.lock().await;
            map.insert(id, tx);
        }
        if self.stdin_tx.send(line).is_err() {
            let mut map = self.pending_rpc.lock().await;
            map.remove(&id);
            return Err("ACP process stdin closed".to_string());
        }
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err("ACP response channel dropped".to_string()),
            Err(_) => {
                let mut map = self.pending_rpc.lock().await;
                map.remove(&id);
                Err(format!("ACP request {id} timed out after {}s", timeout.as_secs()))
            }
        }
    }

    async fn send_raw_json(&self, value: Value) -> Result<(), String> {
        let line = serde_json::to_string(&value).map_err(|e| format!("serialize failed: {e}"))?;
        self.stdin_tx
            .send(line)
            .map_err(|_| "ACP process stdin closed".to_string())
    }
}

pub struct HermesAcpManager {
    sessions: Arc<RwLock<HashMap<String, Arc<AcpSessionHandle>>>>,
    event_tx: broadcast::Sender<HermesEventEnvelope>,
    session_counter: AtomicU64,
    run_counter: AtomicU64,
}

impl Default for HermesAcpManager {
    fn default() -> Self {
        Self::new()
    }
}

impl HermesAcpManager {
    pub fn new() -> Self {
        let (event_tx, _) = broadcast::channel(512);
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            event_tx,
            session_counter: AtomicU64::new(1),
            run_counter: AtomicU64::new(1),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<HermesEventEnvelope> {
        self.event_tx.subscribe()
    }

    fn emit(&self, session_id: &str, run_id: &str, seq: &AtomicU64, kind: &str, payload: Value) {
        let next_seq = seq.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.event_tx.send(HermesEventEnvelope {
            session_id: session_id.to_string(),
            run_id: run_id.to_string(),
            seq: next_seq,
            kind: kind.to_string(),
            payload,
        });
    }

    /// Spawn a dedicated `hermes-acp` process for a session, complete `initialize` + `session/new`,
    /// and register it in the concurrent session table.
    pub async fn create_session(
        &self,
        runtime: &HermesRuntimeSpec,
        cwd: &str,
        custom_session_id: Option<String>,
    ) -> Result<HermesSessionSummary, String> {
        let session_id = custom_session_id.unwrap_or_else(|| {
            let n = self.session_counter.fetch_add(1, Ordering::SeqCst);
            format!("hermes-session-{n}")
        });

        let mut cmd = Command::new(&runtime.program);
        cmd.args(&runtime.args)
            .current_dir(cwd)
            .env("HERMES_HOME", &runtime.hermes_home)
            .env("PYTHONUNBUFFERED", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        apply_no_window_tokio(&mut cmd);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to spawn hermes-acp ({:?}): {e}", runtime.program))?;

        let mut child_stdin = child
            .stdin
            .take()
            .ok_or_else(|| "failed to capture hermes-acp stdin".to_string())?;
        let child_stdout = child
            .stdout
            .take()
            .ok_or_else(|| "failed to capture hermes-acp stdout".to_string())?;

        let (stdin_tx, mut stdin_rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(line) = stdin_rx.recv().await {
                if child_stdin.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
                if child_stdin.write_all(b"\n").await.is_err() {
                    break;
                }
                if child_stdin.flush().await.is_err() {
                    break;
                }
            }
        });

        let pending_rpc: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let pending_permissions: Arc<Mutex<HashMap<String, Value>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let active_run_id = Arc::new(Mutex::new(String::new()));
        let seq = Arc::new(AtomicU64::new(0));

        // Reader task for newline-delimited JSON-RPC messages from ACP stdout.
        let reader_rpc = pending_rpc.clone();
        let reader_perms = pending_permissions.clone();
        let reader_run_id = active_run_id.clone();
        let reader_seq = seq.clone();
        let reader_session_id = session_id.clone();
        let reader_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(child_stdout).lines();
            let mut perm_seq: u64 = 0;
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(msg) = parse_inbound_line(&line) else {
                    continue;
                };
                match msg {
                    InboundAcpMessage::Response { id, result, error } => {
                        if let Some(num_id) = id.as_u64() {
                            let waiter = {
                                let mut map = reader_rpc.lock().await;
                                map.remove(&num_id)
                            };
                            if let Some(tx) = waiter {
                                if let Some(err) = error {
                                    let _ = tx.send(Err(err.to_string()));
                                } else {
                                    let _ = tx.send(Ok(result.unwrap_or(Value::Null)));
                                }
                            }
                        }
                    }
                    InboundAcpMessage::SessionUpdate {
                        update_kind,
                        payload,
                        ..
                    } => {
                        let run_id = reader_run_id.lock().await.clone();
                        let next_seq = reader_seq.fetch_add(1, Ordering::SeqCst) + 1;
                        let mapped_kind = match update_kind.as_str() {
                            "agent_message_chunk" => "message_chunk",
                            "agent_thought_chunk" => "thought_chunk",
                            "tool_call" => "tool_call",
                            "tool_call_update" => "tool_call_update",
                            "plan" => "plan_update",
                            other => other,
                        };
                        let _ = reader_tx.send(HermesEventEnvelope {
                            session_id: reader_session_id.clone(),
                            run_id,
                            seq: next_seq,
                            kind: mapped_kind.to_string(),
                            payload,
                        });
                    }
                    InboundAcpMessage::PermissionRequest(req) => {
                        perm_seq += 1;
                        let request_id = format!("perm-{}-{perm_seq}", reader_session_id);
                        {
                            let mut map = reader_perms.lock().await;
                            map.insert(request_id.clone(), req.rpc_id.clone());
                        }
                        let run_id = reader_run_id.lock().await.clone();
                        let next_seq = reader_seq.fetch_add(1, Ordering::SeqCst) + 1;
                        let _ = reader_tx.send(HermesEventEnvelope {
                            session_id: reader_session_id.clone(),
                            run_id,
                            seq: next_seq,
                            kind: "permission_request".to_string(),
                            payload: json!({
                                "request_id": request_id,
                                "tool_name": req.tool_name,
                                "command_or_path": req.command_or_path,
                                "risk_level": req.risk_level,
                                "options": req.options,
                            }),
                        });
                    }
                    InboundAcpMessage::Unknown(_) => {}
                }
            }
        });

        let temp_handle = AcpSessionHandle {
            session_id: session_id.clone(),
            acp_session_id: String::new(),
            cwd: cwd.to_string(),
            child: Mutex::new(child),
            stdin_tx,
            next_rpc_id: AtomicU64::new(1),
            pending_rpc,
            pending_permissions,
            running: Arc::new(AtomicBool::new(false)),
            active_run_id,
            seq,
        };

        // 1. ACP initialize (protocolVersion: 1)
        let init_id = temp_handle.next_id();
        temp_handle
            .send_rpc(build_initialize_request(init_id), INITIALIZE_TIMEOUT)
            .await
            .map_err(|e| format!("ACP initialize failed: {e}"))?;

        // 2. ACP session/new (cwd + mcpServers: [], >= 30s timeout)
        let new_id = temp_handle.next_id();
        let new_res = temp_handle
            .send_rpc(
                build_session_new_request(new_id, cwd, vec![]),
                SESSION_NEW_TIMEOUT,
            )
            .await
            .map_err(|e| format!("ACP session/new failed: {e}"))?;

        let acp_session_id = new_res
            .get("sessionId")
            .or_else(|| new_res.get("session_id"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("ACP session/new returned missing sessionId: {new_res}"))?
            .to_string();

        let handle = Arc::new(AcpSessionHandle {
            acp_session_id: acp_session_id.clone(),
            ..temp_handle
        });

        self.emit(
            &session_id,
            "",
            &handle.seq,
            "session_ready",
            json!({
                "acp_session_id": acp_session_id,
                "cwd": cwd,
                "models": new_res.get("models").cloned().unwrap_or(Value::Null),
            }),
        );

        {
            let mut map = self.sessions.write().await;
            map.insert(session_id.clone(), handle);
        }

        Ok(HermesSessionSummary {
            session_id,
            acp_session_id,
            cwd: cwd.to_string(),
            running: false,
            pending_permissions: 0,
        })
    }

    /// Dispatch a prompt on an existing session asynchronously.
    /// Returns immediately with `run_id`; streaming updates arrive on `subscribe()`.
    pub async fn send_prompt(&self, session_id: &str, text: &str) -> Result<String, String> {
        let handle = {
            let map = self.sessions.read().await;
            map.get(session_id)
                .cloned()
                .ok_or_else(|| format!("unknown session_id: {session_id}"))?
        };

        if handle
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(format!("session {session_id} is already running a turn"));
        }

        let run_num = self.run_counter.fetch_add(1, Ordering::SeqCst);
        let run_id = format!("run-{run_num}");
        {
            let mut cur = handle.active_run_id.lock().await;
            *cur = run_id.clone();
        }

        let rpc_id = handle.next_id();
        let req = build_session_prompt_request(rpc_id, &handle.acp_session_id, text);
        let event_tx = self.event_tx.clone();
        let run_id_bg = run_id.clone();
        let session_id_bg = session_id.to_string();

        tokio::spawn(async move {
            // Long-running agentic turns can span many tool rounds (90+); use 30m ceiling.
            let outcome = handle.send_rpc(req, Duration::from_secs(1800)).await;
            handle.running.store(false, Ordering::SeqCst);
            let next_seq = handle.seq.fetch_add(1, Ordering::SeqCst) + 1;

            match outcome {
                Ok(result) => {
                    let stop_reason = parse_stop_reason(&result);
                    if stop_reason == PromptStopReason::Refusal {
                        let _ = event_tx.send(HermesEventEnvelope {
                            session_id: session_id_bg,
                            run_id: run_id_bg,
                            seq: next_seq,
                            kind: "session_error".to_string(),
                            payload: json!({
                                "code": "refusal",
                                "message": "Hermes ACP refused the prompt (unknown or expired sessionId)",
                                "raw": result,
                            }),
                        });
                    } else {
                        let _ = event_tx.send(HermesEventEnvelope {
                            session_id: session_id_bg,
                            run_id: run_id_bg,
                            seq: next_seq,
                            kind: "turn_finished".to_string(),
                            payload: json!({
                                "stop_reason": stop_reason,
                                "raw": result,
                            }),
                        });
                    }
                }
                Err(err) => {
                    let _ = event_tx.send(HermesEventEnvelope {
                        session_id: session_id_bg,
                        run_id: run_id_bg,
                        seq: next_seq,
                        kind: "session_error".to_string(),
                        payload: json!({ "message": err }),
                    });
                }
            }
        });

        Ok(run_id)
    }

    /// Explicitly cancel ONLY the targeted session. Other concurrent sessions keep running.
    pub async fn cancel_session(&self, session_id: &str) -> Result<(), String> {
        let handle = {
            let map = self.sessions.read().await;
            map.get(session_id)
                .cloned()
                .ok_or_else(|| format!("unknown session_id: {session_id}"))?
        };
        let rpc_id = handle.next_id();
        let req = build_session_cancel_request(rpc_id, &handle.acp_session_id);
        let _ = handle.send_rpc(req, CANCEL_TIMEOUT).await;
        Ok(())
    }

    /// Answer a pending `session/request_permission` callback from Hermes ACP.
    pub async fn respond_permission(
        &self,
        session_id: &str,
        request_id: &str,
        decision: PermissionDecision,
    ) -> Result<(), String> {
        let handle = {
            let map = self.sessions.read().await;
            map.get(session_id)
                .cloned()
                .ok_or_else(|| format!("unknown session_id: {session_id}"))?
        };
        let rpc_id = {
            let mut perms = handle.pending_permissions.lock().await;
            perms
                .remove(request_id)
                .ok_or_else(|| format!("no pending permission {request_id} on {session_id}"))?
        };
        let resp = build_permission_response(rpc_id, &decision);
        handle.send_raw_json(resp).await
    }

    pub async fn list_sessions(&self) -> Vec<HermesSessionSummary> {
        let handles: Vec<Arc<AcpSessionHandle>> = {
            let map = self.sessions.read().await;
            map.values().cloned().collect()
        };
        let mut out = Vec::with_capacity(handles.len());
        for h in handles {
            let pending = h.pending_permissions.lock().await.len();
            out.push(HermesSessionSummary {
                session_id: h.session_id.clone(),
                acp_session_id: h.acp_session_id.clone(),
                cwd: h.cwd.clone(),
                running: h.running.load(Ordering::SeqCst),
                pending_permissions: pending,
            });
        }
        out.sort_by(|a, b| a.session_id.cmp(&b.session_id));
        out
    }

    pub async fn close_session(&self, session_id: &str) -> Result<(), String> {
        let removed = {
            let mut map = self.sessions.write().await;
            map.remove(session_id)
        };
        if let Some(handle) = removed {
            let mut child = handle.child.lock().await;
            let _ = child.kill().await;
        }
        Ok(())
    }

    pub async fn shutdown_all(&self) {
        let handles: Vec<Arc<AcpSessionHandle>> = {
            let mut map = self.sessions.write().await;
            map.drain().map(|(_, v)| v).collect()
        };
        for handle in handles {
            let mut child = handle.child.lock().await;
            let _ = child.kill().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hermes_bridge::runtime::HermesRuntimeSource;
    use crate::process_util::resolve_executable;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    const MOCK_ACP_JS: &str = r#"
const readline = require('readline');
const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
let sessCounter = 0;
let pendingPrompt = null;

function send(obj) {
  process.stdout.write(JSON.stringify(obj) + '\n');
}

rl.on('line', (line) => {
  if (!line.trim()) return;
  const msg = JSON.parse(line);
  if (msg.method === 'initialize') {
    if (!msg.params || msg.params.protocolVersion !== 1) {
      send({ jsonrpc: '2.0', id: msg.id, error: { code: -32602, message: 'protocolVersion required' } });
      return;
    }
    send({ jsonrpc: '2.0', id: msg.id, result: { protocolVersion: 1, serverInfo: { name: 'mock-hermes' } } });
    return;
  }
  if (msg.method === 'session/new') {
    if (!Array.isArray(msg.params?.mcpServers)) {
      send({ jsonrpc: '2.0', id: msg.id, error: { code: -32602, message: 'mcpServers must be list' } });
      return;
    }
    sessCounter += 1;
    send({ jsonrpc: '2.0', id: msg.id, result: { sessionId: 'acp-' + sessCounter } });
    return;
  }
  if (msg.method === 'session/prompt') {
    const text = msg.params?.prompt?.[0]?.text || '';
    const sid = msg.params?.sessionId;
    send({
      jsonrpc: '2.0',
      method: 'session/update',
      params: {
        sessionId: sid,
        update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: 'echo:' + text } }
      }
    });
    if (text.includes('NEED_PERM')) {
      pendingPrompt = { id: msg.id, sid };
      send({
        jsonrpc: '2.0',
        id: 777,
        method: 'session/request_permission',
        params: {
          sessionId: sid,
          toolCall: { title: 'terminal', rawInput: { command: 'echo ok' } },
          options: [{ optionId: 'allow_once' }, { optionId: 'deny' }]
        }
      });
    } else {
      setTimeout(() => {
        send({ jsonrpc: '2.0', id: msg.id, result: { stopReason: 'end_turn' } });
      }, 60);
    }
    return;
  }
  if (msg.id === 777 && pendingPrompt) {
    const decision = msg.result?.outcome?.optionId || 'deny';
    send({
      jsonrpc: '2.0',
      method: 'session/update',
      params: {
        sessionId: pendingPrompt.sid,
        update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: 'perm:' + decision } }
      }
    });
    send({ jsonrpc: '2.0', id: pendingPrompt.id, result: { stopReason: 'end_turn' } });
    pendingPrompt = null;
  }
});
"#;

    #[tokio::test]
    async fn concurrent_sessions_and_permission_callback_succeed_without_interference() {
        let Some(node_bin) = resolve_executable("node") else {
            return;
        };
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ls_agent_mock_acp_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock-acp.js");
        fs::write(&script, MOCK_ACP_JS).unwrap();

        let runtime = HermesRuntimeSpec {
            source: HermesRuntimeSource::DevRuntime,
            program: node_bin,
            args: vec![script.to_string_lossy().into_owned()],
            hermes_home: dir.join("hermes-home"),
        };

        let mgr = HermesAcpManager::new();
        let mut rx = mgr.subscribe();

        let s1 = mgr
            .create_session(&runtime, &dir.to_string_lossy(), Some("sess-A".into()))
            .await
            .expect("create sess-A");
        let s2 = mgr
            .create_session(&runtime, &dir.to_string_lossy(), Some("sess-B".into()))
            .await
            .expect("create sess-B");
        assert_eq!(s1.session_id, "sess-A");
        assert_eq!(s2.session_id, "sess-B");

        let _ = mgr.send_prompt("sess-A", "NEED_PERM").await.unwrap();
        let _ = mgr.send_prompt("sess-B", "HELLO_B").await.unwrap();

        let mut finished = Vec::new();
        let mut saw_perm_reply = false;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while finished.len() < 2 && tokio::time::Instant::now() < deadline {
            if let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
                if ev.kind == "permission_request" {
                    let req_id = ev.payload["request_id"].as_str().unwrap().to_string();
                    mgr.respond_permission(&ev.session_id, &req_id, PermissionDecision::AllowOnce)
                        .await
                        .unwrap();
                } else if ev.kind == "message_chunk" {
                    if ev.payload["content"]["text"].as_str() == Some("perm:allow_once") {
                        saw_perm_reply = true;
                    }
                } else if ev.kind == "turn_finished" {
                    finished.push(ev.session_id.clone());
                }
            }
        }

        assert!(finished.contains(&"sess-A".to_string()));
        assert!(finished.contains(&"sess-B".to_string()));
        assert!(saw_perm_reply);

        mgr.shutdown_all().await;
        let _ = fs::remove_dir_all(&dir);
    }
}
