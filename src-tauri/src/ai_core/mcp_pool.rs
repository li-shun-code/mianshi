//! Persistent stdio MCP session pool + JSON-RPC 2.0 `resources` / `prompts` protocol client.
//!
//! Keeps stdio MCP child processes alive across consecutive `tools/list`, `tools/call`,
//! `resources/list`, `resources/read`, `prompts/list`, and `prompts/get` invocations with
//! bounded concurrency (max 16 sessions), 10-minute idle TTL eviction, 1-shot crash reconnect,
//! `kill_on_drop(true)`, and Windows `CREATE_NO_WINDOW`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

pub const MAX_POOLED_MCP_SESSIONS: usize = 16;
pub const DEFAULT_MCP_IDLE_TTL_SECS: u64 = 600;
const MCP_REQUEST_TIMEOUT_SECS: u64 = 20;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPoolSessionInfo {
    pub session_key: String,
    pub server_id: String,
    pub command: String,
    pub args: Vec<String>,
    pub pid: Option<u32>,
    pub request_count: u64,
    pub idle_seconds: u64,
    pub alive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceDef {
    pub uri: String,
    pub name: String,
    pub description: String,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptArgDef {
    pub name: String,
    pub description: String,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptDef {
    pub name: String,
    pub description: String,
    pub arguments: Vec<McpPromptArgDef>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceReadResult {
    pub success: bool,
    pub uri: String,
    pub mime_type: Option<String>,
    pub content: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptGetResult {
    pub success: bool,
    pub name: String,
    pub description: String,
    pub content: String,
    pub elapsed_ms: u64,
}

struct PooledStdioSession {
    session_key: String,
    server_id: String,
    command: String,
    args: Vec<String>,
    child: Child,
    stdin: ChildStdin,
    stdout_lines: Lines<BufReader<ChildStdout>>,
    pid: Option<u32>,
    last_used: Instant,
    request_count: u64,
    next_id: i64,
}

impl PooledStdioSession {
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    async fn send_rpc(
        &mut self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        if !self.is_alive() {
            return Err("MCP stdio 子进程已退出".to_string());
        }
        let req_id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": method,
            "params": params
        });
        let mut line_payload = req.to_string();
        line_payload.push('\n');

        self.stdin
            .write_all(line_payload.as_bytes())
            .await
            .map_err(|e| format!("写入 MCP stdio 管道失败: {e}"))?;
        self.stdin
            .flush()
            .await
            .map_err(|e| format!("刷新 MCP stdio 管道失败: {e}"))?;

        let response = tokio::time::timeout(
            Duration::from_secs(MCP_REQUEST_TIMEOUT_SECS),
            async {
                while let Some(line) = self
                    .stdout_lines
                    .next_line()
                    .await
                    .map_err(|e| format!("读取 MCP stdout 失败: {e}"))?
                {
                    let trimmed = line.trim();
                    if !trimmed.starts_with('{') {
                        continue;
                    }
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        if val.get("id").and_then(|v| v.as_i64()) == Some(req_id) {
                            return Ok(val);
                        }
                    }
                }
                Err("MCP 进程已关闭 stdout，未收到目标 JSON-RPC 响应".to_string())
            },
        )
        .await
        .map_err(|_| format!("MCP `{method}` 调用超时（{MCP_REQUEST_TIMEOUT_SECS}秒）"))??;

        self.last_used = Instant::now();
        self.request_count = self.request_count.saturating_add(1);
        Ok(response)
    }

    async fn shutdown(&mut self) {
        let _ = self.child.kill().await;
    }
}

pub struct McpSessionPool {
    sessions: Mutex<HashMap<String, Arc<Mutex<PooledStdioSession>>>>,
    idle_ttl: Duration,
    max_sessions: usize,
}

impl McpSessionPool {
    pub fn new(idle_ttl_secs: u64, max_sessions: usize) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            idle_ttl: Duration::from_secs(idle_ttl_secs.max(1)),
            max_sessions: max_sessions.max(1),
        }
    }

    pub fn build_session_key(
        server_id: Option<&str>,
        command: &str,
        args: &[String],
        env_map: &HashMap<String, String>,
    ) -> String {
        let sid = server_id.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("adhoc");
        let sorted_env: BTreeMap<&String, &String> = env_map.iter().collect();
        let raw = format!("{sid}|{}|{:?}|{:?}", command.trim(), args, sorted_env);
        // Simple deterministic FNV-1a 64-bit hash so keys stay compact and never leak env values.
        let mut hash: u64 = 0xcbf29ce484222325;
        for b in raw.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!("{sid}:{hash:016x}")
    }

    async fn spawn_and_initialize(
        session_key: String,
        server_id: String,
        command: &str,
        args: &[String],
        env_map: &HashMap<String, String>,
    ) -> Result<PooledStdioSession, String> {
        let clean_cmd = command.trim();
        if clean_cmd.is_empty() {
            return Err("MCP stdio 启动命令不能为空".to_string());
        }

        let mut cmd = build_mcp_command(clean_cmd);
        for a in args {
            cmd.arg(a);
        }
        for (k, v) in env_map {
            cmd.env(k, v);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 MCP 服务进程 `{clean_cmd}` 失败: {e}"))?;
        let pid = child.id();
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法打开 MCP stdio stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法打开 MCP stdio stdout".to_string())?;

        let init_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "ls-agent", "version": "1.6.0" }
            }
        });
        let notify_req = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        let handshake = format!("{init_req}\n{notify_req}\n");
        stdin
            .write_all(handshake.as_bytes())
            .await
            .map_err(|e| format!("发送 MCP initialize 握手失败: {e}"))?;
        stdin
            .flush()
            .await
            .map_err(|e| format!("刷新 MCP initialize 握手失败: {e}"))?;

        let mut stdout_lines = BufReader::new(stdout).lines();
        let init_ok = tokio::time::timeout(Duration::from_secs(15), async {
            while let Some(line) = stdout_lines
                .next_line()
                .await
                .map_err(|e| format!("读取 MCP 握手响应失败: {e}"))?
            {
                let trimmed = line.trim();
                if !trimmed.starts_with('{') {
                    continue;
                }
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    if val.get("id").and_then(|v| v.as_i64()) == Some(1) {
                        if let Some(err) = val.get("error") {
                            return Err(format!("MCP initialize 返回错误: {err}"));
                        }
                        return Ok(());
                    }
                }
            }
            Err("MCP 进程在 initialize 握手期间提前退出".to_string())
        })
        .await
        .map_err(|_| "MCP initialize 握手超时（15秒）".to_string())?;

        if let Err(err) = init_ok {
            let _ = child.kill().await;
            return Err(err);
        }

        Ok(PooledStdioSession {
            session_key,
            server_id,
            command: clean_cmd.to_string(),
            args: args.to_vec(),
            child,
            stdin,
            stdout_lines,
            pid,
            last_used: Instant::now(),
            request_count: 0,
            next_id: 2,
        })
    }

    async fn evict_idle_and_enforce_cap(&self) {
        let mut stale_sessions = Vec::new();
        {
            let mut map = self.sessions.lock().await;
            let keys: Vec<String> = map.keys().cloned().collect();
            let mut active_ages: Vec<(String, Duration)> = Vec::new();

            for key in keys {
                if let Some(entry) = map.get(&key).cloned() {
                    if let Ok(mut guard) = entry.try_lock() {
                        let idle = guard.last_used.elapsed();
                        if idle >= self.idle_ttl || !guard.is_alive() {
                            if let Some(removed) = map.remove(&key) {
                                stale_sessions.push(removed);
                            }
                        } else {
                            active_ages.push((key, idle));
                        }
                    }
                }
            }

            if map.len() >= self.max_sessions && !active_ages.is_empty() {
                active_ages.sort_by(|a, b| b.1.cmp(&a.1));
                while map.len() >= self.max_sessions {
                    if let Some((oldest_key, _)) = active_ages.pop() {
                        if let Some(removed) = map.remove(&oldest_key) {
                            stale_sessions.push(removed);
                        }
                    } else {
                        break;
                    }
                }
            }
        }

        for entry in stale_sessions {
            let mut guard = entry.lock().await;
            guard.shutdown().await;
        }
    }

    async fn get_or_create(
        &self,
        server_id: Option<&str>,
        command: &str,
        args: &[String],
        env_map: &HashMap<String, String>,
    ) -> Result<(String, Arc<Mutex<PooledStdioSession>>), String> {
        let key = Self::build_session_key(server_id, command, args, env_map);
        {
            let map = self.sessions.lock().await;
            if let Some(existing) = map.get(&key) {
                return Ok((key, Arc::clone(existing)));
            }
        }

        self.evict_idle_and_enforce_cap().await;

        let sid_label = server_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(command.trim())
            .to_string();
        let spawned = Self::spawn_and_initialize(key.clone(), sid_label, command, args, env_map).await?;
        let arc = Arc::new(Mutex::new(spawned));
        let mut map = self.sessions.lock().await;
        let entry = map.entry(key.clone()).or_insert_with(|| Arc::clone(&arc));
        Ok((key, Arc::clone(entry)))
    }

    /// Sends a JSON-RPC 2.0 request over a pooled stdio MCP session, with 1-shot crash reconnect.
    pub async fn request_stdio(
        &self,
        server_id: Option<&str>,
        command: &str,
        args: &[String],
        env_map: &HashMap<String, String>,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let (key, session_arc) = self.get_or_create(server_id, command, args, env_map).await?;
        let first_attempt = {
            let mut guard = session_arc.lock().await;
            guard.send_rpc(method, params.clone()).await
        };

        match first_attempt {
            Ok(val) => Ok(val),
            Err(_first_err) => {
                // Evict dead session and retry once with a fresh child process.
                self.reset_session(&key).await;
                let (_new_key, fresh_arc) = self.get_or_create(server_id, command, args, env_map).await?;
                let mut guard = fresh_arc.lock().await;
                guard.send_rpc(method, params).await
            }
        }
    }

    pub async fn list_sessions(&self) -> Vec<McpPoolSessionInfo> {
        let entries: Vec<Arc<Mutex<PooledStdioSession>>> = {
            let map = self.sessions.lock().await;
            map.values().cloned().collect()
        };
        let mut out = Vec::with_capacity(entries.len());
        for entry in entries {
            let mut guard = entry.lock().await;
            let alive = guard.is_alive();
            out.push(McpPoolSessionInfo {
                session_key: guard.session_key.clone(),
                server_id: guard.server_id.clone(),
                command: guard.command.clone(),
                args: guard.args.clone(),
                pid: guard.pid,
                request_count: guard.request_count,
                idle_seconds: guard.last_used.elapsed().as_secs(),
                alive,
            });
        }
        out.sort_by(|a, b| a.server_id.cmp(&b.server_id));
        out
    }

    pub async fn reset_session(&self, session_key: &str) -> bool {
        let removed = {
            let mut map = self.sessions.lock().await;
            map.remove(session_key)
        };
        if let Some(entry) = removed {
            let mut guard = entry.lock().await;
            guard.shutdown().await;
            true
        } else {
            false
        }
    }

    pub async fn reset_all(&self) -> usize {
        let removed: Vec<Arc<Mutex<PooledStdioSession>>> = {
            let mut map = self.sessions.lock().await;
            map.drain().map(|(_, v)| v).collect()
        };
        let count = removed.len();
        for entry in removed {
            let mut guard = entry.lock().await;
            guard.shutdown().await;
        }
        count
    }
}

static GLOBAL_MCP_POOL: OnceLock<McpSessionPool> = OnceLock::new();

pub fn global_mcp_pool() -> &'static McpSessionPool {
    GLOBAL_MCP_POOL.get_or_init(|| {
        McpSessionPool::new(DEFAULT_MCP_IDLE_TTL_SECS, MAX_POOLED_MCP_SESSIONS)
    })
}

fn build_mcp_command(raw_cmd: &str) -> Command {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let resolved = crate::ai_engine::resolve_executable(raw_cmd)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| raw_cmd.to_string());
        let lower = resolved.to_ascii_lowercase();
        if lower.ends_with(".cmd") || lower.ends_with(".bat") {
            let mut cmd = Command::new("cmd");
            cmd.arg("/D").arg("/S").arg("/C").arg(resolved);
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd
        } else {
            let mut cmd = Command::new(resolved);
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let resolved = crate::ai_engine::resolve_executable(raw_cmd)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| raw_cmd.to_string());
        Command::new(resolved)
    }
}

pub async fn send_mcp_http_request(
    url: &str,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let endpoint = url.trim();
    if endpoint.is_empty() {
        return Err("HTTP/SSE MCP 服务地址不能为空".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(MCP_REQUEST_TIMEOUT_SECS))
        .build()
        .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
    let req_body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": method,
        "params": params
    });
    let resp = client
        .post(endpoint)
        .json(&req_body)
        .send()
        .await
        .map_err(|e| format!("请求远程 MCP `{method}` 失败: {e}"))?;
    let text = resp
        .text()
        .await
        .map_err(|e| format!("读取远程 MCP `{method}` 响应失败: {e}"))?;
    serde_json::from_str::<serde_json::Value>(&text)
        .map_err(|e| format!("解析远程 MCP JSON-RPC 响应失败: {e}"))
}

pub async fn mcp_dispatch_request(
    transport: &str,
    server_id: Option<&str>,
    command: Option<&str>,
    args: &[String],
    url: Option<&str>,
    env_map: &HashMap<String, String>,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    if transport.eq_ignore_ascii_case("stdio") {
        let cmd = command.unwrap_or("");
        global_mcp_pool()
            .request_stdio(server_id, cmd, args, env_map, method, params)
            .await
    } else {
        send_mcp_http_request(url.unwrap_or(""), method, params).await
    }
}

pub fn parse_mcp_resources(val: &serde_json::Value) -> Vec<McpResourceDef> {
    let Some(arr) = val
        .get("result")
        .and_then(|r| r.get("resources"))
        .and_then(|t| t.as_array())
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let uri = item.get("uri")?.as_str()?.trim().to_string();
            if uri.is_empty() {
                return None;
            }
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&uri)
                .to_string();
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mime_type = item
                .get("mimeType")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            Some(McpResourceDef {
                uri,
                name,
                description,
                mime_type,
            })
        })
        .collect()
}

pub fn parse_mcp_prompts(val: &serde_json::Value) -> Vec<McpPromptDef> {
    let Some(arr) = val
        .get("result")
        .and_then(|r| r.get("prompts"))
        .and_then(|t| t.as_array())
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let arguments = item
                .get("arguments")
                .and_then(|v| v.as_array())
                .map(|args| {
                    args.iter()
                        .filter_map(|a| {
                            let aname = a.get("name")?.as_str()?.trim().to_string();
                            if aname.is_empty() {
                                return None;
                            }
                            Some(McpPromptArgDef {
                                name: aname,
                                description: a
                                    .get("description")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                required: a.get("required").and_then(|v| v.as_bool()).unwrap_or(false),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(McpPromptDef {
                name,
                description,
                arguments,
            })
        })
        .collect()
}

pub async fn mcp_list_resources_rpc(
    transport: &str,
    server_id: Option<&str>,
    command: Option<&str>,
    args: &[String],
    url: Option<&str>,
    env_map: &HashMap<String, String>,
) -> Result<Vec<McpResourceDef>, String> {
    let resp = mcp_dispatch_request(
        transport,
        server_id,
        command,
        args,
        url,
        env_map,
        "resources/list",
        serde_json::json!({}),
    )
    .await?;
    if let Some(err) = resp.get("error") {
        return Err(format!("MCP resources/list 返回错误: {err}"));
    }
    Ok(parse_mcp_resources(&resp))
}

pub async fn mcp_read_resource_rpc(
    transport: &str,
    server_id: Option<&str>,
    command: Option<&str>,
    args: &[String],
    url: Option<&str>,
    env_map: &HashMap<String, String>,
    uri: &str,
) -> Result<McpResourceReadResult, String> {
    let clean_uri = uri.trim();
    if clean_uri.is_empty() {
        return Err("MCP resource uri 不能为空".to_string());
    }
    let started = Instant::now();
    let resp = mcp_dispatch_request(
        transport,
        server_id,
        command,
        args,
        url,
        env_map,
        "resources/read",
        serde_json::json!({ "uri": clean_uri }),
    )
    .await?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if let Some(err) = resp.get("error") {
        return Ok(McpResourceReadResult {
            success: false,
            uri: clean_uri.to_string(),
            mime_type: None,
            content: err.to_string(),
            elapsed_ms,
        });
    }
    let contents = resp
        .pointer("/result/contents")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mime_type = contents
        .first()
        .and_then(|c| c.get("mimeType"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let joined = if contents.is_empty() {
        resp.get("result")
            .map(|r| serde_json::to_string_pretty(r).unwrap_or_else(|_| r.to_string()))
            .unwrap_or_default()
    } else {
        contents
            .iter()
            .filter_map(|c| {
                c.get("text")
                    .and_then(|t| t.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| c.get("blob").and_then(|b| b.as_str()).map(|s| format!("[base64 blob: {} chars]", s.len())))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(McpResourceReadResult {
        success: true,
        uri: clean_uri.to_string(),
        mime_type,
        content: joined,
        elapsed_ms,
    })
}

pub async fn mcp_list_prompts_rpc(
    transport: &str,
    server_id: Option<&str>,
    command: Option<&str>,
    args: &[String],
    url: Option<&str>,
    env_map: &HashMap<String, String>,
) -> Result<Vec<McpPromptDef>, String> {
    let resp = mcp_dispatch_request(
        transport,
        server_id,
        command,
        args,
        url,
        env_map,
        "prompts/list",
        serde_json::json!({}),
    )
    .await?;
    if let Some(err) = resp.get("error") {
        return Err(format!("MCP prompts/list 返回错误: {err}"));
    }
    Ok(parse_mcp_prompts(&resp))
}

pub async fn mcp_get_prompt_rpc(
    transport: &str,
    server_id: Option<&str>,
    command: Option<&str>,
    args: &[String],
    url: Option<&str>,
    env_map: &HashMap<String, String>,
    name: &str,
    arguments_json: Option<&str>,
) -> Result<McpPromptGetResult, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("MCP prompt name 不能为空".to_string());
    }
    let parsed_args: serde_json::Value = match arguments_json.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => serde_json::from_str(raw).map_err(|e| format!("prompt 参数 JSON 非法: {e}"))?,
        None => serde_json::json!({}),
    };
    let started = Instant::now();
    let resp = mcp_dispatch_request(
        transport,
        server_id,
        command,
        args,
        url,
        env_map,
        "prompts/get",
        serde_json::json!({ "name": clean_name, "arguments": parsed_args }),
    )
    .await?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if let Some(err) = resp.get("error") {
        return Ok(McpPromptGetResult {
            success: false,
            name: clean_name.to_string(),
            description: String::new(),
            content: err.to_string(),
            elapsed_ms,
        });
    }
    let result = resp.get("result").cloned().unwrap_or(serde_json::Value::Null);
    let description = result
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let content = if let Some(msgs) = result.get("messages").and_then(|m| m.as_array()) {
        msgs.iter()
            .map(|m| {
                let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user");
                let text = m
                    .pointer("/content/text")
                    .and_then(|v| v.as_str())
                    .or_else(|| m.get("content").and_then(|v| v.as_str()))
                    .unwrap_or("");
                format!("[{role}]\n{text}")
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string())
    };
    Ok(McpPromptGetResult {
        success: true,
        name: clean_name.to_string(),
        description,
        content,
        elapsed_ms,
    })
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn session_key_is_deterministic_and_does_not_leak_env_secrets() {
        let mut env = HashMap::new();
        env.insert("API_TOKEN".to_string(), "super-secret-value".to_string());
        let args = vec!["server.js".to_string()];
        let k1 = McpSessionPool::build_session_key(Some("srv1"), "node", &args, &env);
        let k2 = McpSessionPool::build_session_key(Some("srv1"), "node", &args, &env);
        assert_eq!(k1, k2);
        assert!(!k1.contains("super-secret-value"));
    }

    #[test]
    fn parse_resources_and_prompts_handle_json_rpc_payloads() {
        let res_json = serde_json::json!({
            "result": {
                "resources": [
                    { "uri": "file:///a.md", "name": "A", "description": "Doc A", "mimeType": "text/markdown" }
                ]
            }
        });
        let resources = parse_mcp_resources(&res_json);
        assert_eq!(resources.len(), 1);
        assert_eq!(resources[0].uri, "file:///a.md");

        let prompt_json = serde_json::json!({
            "result": {
                "prompts": [
                    {
                        "name": "audit",
                        "description": "Audit code",
                        "arguments": [{ "name": "path", "description": "Target", "required": true }]
                    }
                ]
            }
        });
        let prompts = parse_mcp_prompts(&prompt_json);
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0].arguments.len(), 1);
        assert!(prompts[0].arguments[0].required);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    const MOCK_MCP_SERVER_SH: &str = r#"
while IFS= read -r line; do
  case "$line" in
    *'"method":"initialize"'*)
      echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{},"resources":{},"prompts":{}}}}'
      ;;
    *'"method":"tools/call"'*)
      id=$(echo "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
      if echo "$line" | grep -q '"crash"'; then
        exit 1
      fi
      echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"pid=$$\"}]}}"
      ;;
    *'"method":"resources/list"'*)
      id=$(echo "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
      echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"resources\":[{\"uri\":\"file:///readme.md\",\"name\":\"README\",\"description\":\"Doc\",\"mimeType\":\"text/markdown\"}]}}"
      ;;
    *'"method":"resources/read"'*)
      id=$(echo "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
      echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"contents\":[{\"uri\":\"file:///readme.md\",\"mimeType\":\"text/markdown\",\"text\":\"hello resource\"}]}}"
      ;;
    *'"method":"prompts/list"'*)
      id=$(echo "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
      echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"prompts\":[{\"name\":\"review\",\"description\":\"Code review\",\"arguments\":[{\"name\":\"file\",\"description\":\"target\",\"required\":true}]}]}}"
      ;;
    *'"method":"prompts/get"'*)
      id=$(echo "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
      echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"description\":\"Review\",\"messages\":[{\"role\":\"user\",\"content\":{\"type\":\"text\",\"text\":\"Review src/main.rs\"}}]}}"
      ;;
  esac
done
"#;

    #[tokio::test]
    async fn stdio_pool_reuses_pid_supports_resources_prompts_and_reconnects_after_crash() {
        let pool = McpSessionPool::new(60, 4);
        let args = vec!["-c".to_string(), MOCK_MCP_SERVER_SH.to_string()];
        let env = HashMap::new();

        let r1 = pool
            .request_stdio(Some("mock"), "/bin/sh", &args, &env, "tools/call", serde_json::json!({"name": "ping"}))
            .await
            .expect("first call");
        let r2 = pool
            .request_stdio(Some("mock"), "/bin/sh", &args, &env, "tools/call", serde_json::json!({"name": "ping"}))
            .await
            .expect("second call");

        let t1 = r1.pointer("/result/content/0/text").and_then(|v| v.as_str()).unwrap_or("");
        let t2 = r2.pointer("/result/content/0/text").and_then(|v| v.as_str()).unwrap_or("");
        assert!(t1.starts_with("pid="));
        assert_eq!(t1, t2, "consecutive calls must reuse the same live stdio process PID");

        let sessions = pool.list_sessions().await;
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].request_count, 2);
        assert!(sessions[0].alive);

        let res_list = pool
            .request_stdio(Some("mock"), "/bin/sh", &args, &env, "resources/list", serde_json::json!({}))
            .await
            .expect("resources/list");
        let resources = parse_mcp_resources(&res_list);
        assert_eq!(resources.len(), 1);
        assert_eq!(resources[0].uri, "file:///readme.md");

        let pr_list = pool
            .request_stdio(Some("mock"), "/bin/sh", &args, &env, "prompts/list", serde_json::json!({}))
            .await
            .expect("prompts/list");
        let prompts = parse_mcp_prompts(&pr_list);
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0].name, "review");

        // Trigger crash, then verify 1-shot automatic reconnect produces a new live PID.
        let _ = pool
            .request_stdio(Some("mock"), "/bin/sh", &args, &env, "tools/call", serde_json::json!({"name": "crash"}))
            .await;
        let r3 = pool
            .request_stdio(Some("mock"), "/bin/sh", &args, &env, "tools/call", serde_json::json!({"name": "ping"}))
            .await
            .expect("call after crash should auto-reconnect");
        let t3 = r3.pointer("/result/content/0/text").and_then(|v| v.as_str()).unwrap_or("");
        assert!(t3.starts_with("pid="));
        assert_ne!(t1, t3, "after crash reconnect must spawn a fresh process");

        assert_eq!(pool.reset_all().await, 1);
        assert!(pool.list_sessions().await.is_empty());
    }
}
