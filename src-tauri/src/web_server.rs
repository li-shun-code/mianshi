use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Listener, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, oneshot};

use crate::ai_core::approval::ToolApprovalState;
use crate::commands::{self, ActiveStreamsState, CryptoState};
use crate::db::{DbPathState, DbState};

const STREAM_EVENTS: &[&str] = &[
    "project-chat-stream",
    "project-chat-activity",
    "tool-approval-request",
    "resume-chat-stream",
    "resume-chat-activity",
    "project-analysis-stream",
    "resume-generate-stream",
    "project-ai-scan-stream",
    "project-ai-scan-activity",
    "project-item-scan-stream",
    "quiz-explain-stream",
    "knowledge-import-progress",
    "update-download-progress",
    "interview-stream",
    "interview-stage",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebServerStatus {
    pub running: bool,
    pub host: String,
    pub port: u16,
    pub allow_lan: bool,
    pub local_url: String,
    pub lan_url: Option<String>,
    pub access_token: String,
}

struct RunningServer {
    host: String,
    port: u16,
    allow_lan: bool,
    access_token: String,
    shutdown_tx: oneshot::Sender<()>,
}

fn generate_access_token() -> String {
    let mut buf = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut buf);
    let mut hex = String::with_capacity(48);
    for b in buf {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{:02x}", b);
    }
    hex
}

fn extract_request_token(path: &str, headers: &HashMap<String, String>) -> Option<String> {
    if let Some(tok) = headers.get("x-devnote-token") {
        let trimmed = tok.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(auth) = headers.get("authorization") {
        let trimmed = auth.trim();
        if trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("bearer ") {
            let tok = trimmed[7..].trim();
            if !tok.is_empty() {
                return Some(tok.to_string());
            }
        }
    }
    if let Some(query) = path.split('?').nth(1) {
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "token" {
                    let trimmed = v.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }
    }
    None
}

fn is_token_authorized(expected: &str, provided: Option<&str>) -> bool {
    if expected.is_empty() {
        return false;
    }
    let Some(cand) = provided else {
        return false;
    };
    let a = expected.as_bytes();
    let b = cand.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn is_private_lan_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    octets[0] == 10
        || (octets[0] == 172 && (16..=31).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 168)
}

fn resolve_allowed_cors_origin(origin: Option<&str>, allow_lan: bool) -> Option<String> {
    let raw = origin?.trim();
    if raw.is_empty() {
        return None;
    }
    let (scheme, rest) = raw.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return None;
    }
    let host = if authority.starts_with('[') {
        authority.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or("").to_ascii_lowercase()
    };
    let is_loopback = host == "127.0.0.1" || host == "localhost" || host == "[::1]" || host == "tauri.localhost";
    if is_loopback {
        return Some(raw.to_string());
    }
    if allow_lan {
        if let Ok(ip) = host.parse::<Ipv4Addr>() {
            if is_private_lan_ipv4(ip) {
                return Some(raw.to_string());
            }
        }
    }
    None
}

pub struct WebServerState {
    inner: Mutex<Option<RunningServer>>,
    sse_tx: broadcast::Sender<(String, String)>,
    listeners_bound: Mutex<bool>,
    kv_path: PathBuf,
    kv_lock: Mutex<()>,
}

impl WebServerState {
    pub fn new(data_dir: &std::path::Path) -> Self {
        let (sse_tx, _) = broadcast::channel(256);
        Self {
            inner: Mutex::new(None),
            sse_tx,
            listeners_bound: Mutex::new(false),
            kv_path: data_dir.join("web_workspace_kv.json"),
            kv_lock: Mutex::new(()),
        }
    }

    pub fn ensure_event_bridge(&self, app: &AppHandle) {
        let mut bound = self.listeners_bound.lock().unwrap();
        if *bound {
            return;
        }
        *bound = true;
        for &ev_name in STREAM_EVENTS {
            let tx = self.sse_tx.clone();
            let name = ev_name.to_string();
            app.listen(ev_name, move |ev| {
                let _ = tx.send((name.clone(), ev.payload().to_string()));
            });
        }
    }

    pub fn read_kv_map(&self) -> HashMap<String, String> {
        let _g = self.kv_lock.lock().unwrap();
        std::fs::read_to_string(&self.kv_path)
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
            .unwrap_or_default()
    }

    pub fn merge_kv_map(&self, incoming: HashMap<String, String>) -> Result<(), String> {
        let _g = self.kv_lock.lock().unwrap();
        let mut cur = std::fs::read_to_string(&self.kv_path)
            .ok()
            .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
            .unwrap_or_default();
        for (k, v) in incoming {
            cur.insert(k, v);
        }
        if let Some(parent) = self.kv_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = serde_json::to_string(&cur).map_err(|e| e.to_string())?;
        std::fs::write(&self.kv_path, body).map_err(|e| e.to_string())
    }

    pub fn active_auth_context(&self) -> (String, bool) {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(ref srv) = *guard {
            (srv.access_token.clone(), srv.allow_lan)
        } else {
            (String::new(), false)
        }
    }

    pub fn status(&self) -> WebServerStatus {
        let guard = self.inner.lock().unwrap();
        if let Some(ref srv) = *guard {
            let lan_url = if srv.allow_lan {
                detect_lan_ipv4().map(|ip| format!("http://{ip}:{}", srv.port))
            } else {
                None
            };
            WebServerStatus {
                running: true,
                host: srv.host.clone(),
                port: srv.port,
                allow_lan: srv.allow_lan,
                local_url: format!("http://127.0.0.1:{}", srv.port),
                lan_url,
                access_token: srv.access_token.clone(),
            }
        } else {
            WebServerStatus {
                running: false,
                host: "127.0.0.1".to_string(),
                port: 19420,
                allow_lan: false,
                local_url: "http://127.0.0.1:19420".to_string(),
                lan_url: None,
                access_token: String::new(),
            }
        }
    }
}

fn detect_lan_ipv4() -> Option<Ipv4Addr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() => Some(v4),
        _ => None,
    }
}

pub async fn start_server(
    app: AppHandle,
    port: u16,
    allow_lan: bool,
) -> Result<WebServerStatus, String> {
    let state = app.state::<WebServerState>();
    state.ensure_event_bridge(&app);

    // 若已在运行则先停掉旧实例再按新配置启动
    stop_server(&app);

    let host = if allow_lan { "0.0.0.0" } else { "127.0.0.1" };
    let bind_addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .map_err(|e| format!("无效端口或地址: {e}"))?;

    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| format!("无法监听端口 {port}（可能已被占用）: {e}"))?;

    let access_token = generate_access_token();
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    {
        let mut guard = state.inner.lock().unwrap();
        *guard = Some(RunningServer {
            host: host.to_string(),
            port,
            allow_lan,
            access_token,
            shutdown_tx,
        });
    }

    let app_arc = Arc::new(app.clone());
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    break;
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, _addr)) => {
                            let app_for_conn = app_arc.clone();
                            tokio::spawn(async move {
                                let _ = handle_connection(stream, app_for_conn).await;
                            });
                        }
                        Err(_) => break,
                    }
                }
            }
        }
    });

    Ok(state.status())
}

pub fn stop_server(app: &AppHandle) -> WebServerStatus {
    let state = app.state::<WebServerState>();
    let existing = state.inner.lock().unwrap().take();
    if let Some(srv) = existing {
        let _ = srv.shutdown_tx.send(());
    }
    state.status()
}

async fn read_http_request(
    stream: &mut TcpStream,
) -> Result<(String, String, HashMap<String, String>, Vec<u8>), String> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("empty connection".to_string());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return Err("headers too large".to_string());
        }
    }

    let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = header_str.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut headers = HashMap::new();
    let mut content_len: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_len = val.parse::<usize>().unwrap_or(0);
            }
            headers.insert(key, val);
        }
    }

    let mut body = buf[header_end..].to_vec();
    while body.len() < content_len && body.len() < 16 * 1024 * 1024 {
        let n = stream.read(&mut tmp).await.map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len.min(body.len()));

    Ok((method, path, headers, body))
}

async fn write_response(
    stream: &mut TcpStream,
    status: u16,
    status_text: &str,
    content_type: &str,
    body: &[u8],
    allowed_origin: Option<&str>,
) -> Result<(), String> {
    let cors_line = match allowed_origin {
        Some(origin) => format!("Access-Control-Allow-Origin: {origin}\r\nVary: Origin\r\n"),
        None => String::new(),
    };
    let header = format!(
        "HTTP/1.1 {status} {status_text}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         {cors_line}\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Authorization, X-DevNote-Token\r\n\
         Cache-Control: no-cache\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await.map_err(|e| e.to_string())?;
    stream.write_all(body).await.map_err(|e| e.to_string())?;
    let _ = stream.flush().await;
    Ok(())
}

fn guess_mime(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else if lower.ends_with(".woff") {
        "font/woff"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

fn load_static_asset(app: &AppHandle, req_path: &str) -> Option<(Vec<u8>, &'static str)> {
    let clean = req_path.split('?').next().unwrap_or("/");
    let rel = if clean == "/" || clean.is_empty() {
        "index.html"
    } else {
        clean.trim_start_matches('/')
    };

    // 1. 优先从 Tauri 打包内置资源读取（安装后的桌面端开箱即用）
    if let Some(asset) = app.asset_resolver().get(rel.to_string()) {
        return Some((asset.bytes.to_vec(), guess_mime(rel)));
    }
    // 2. 开发模式兜底读取本地 dist/
    let dev_dist = PathBuf::from("dist").join(rel);
    if dev_dist.is_file() {
        if let Ok(bytes) = std::fs::read(&dev_dist) {
            return Some((bytes, guess_mime(rel)));
        }
    }
    // 3. SPA 路由回退到 index.html
    if !rel.contains('.') {
        if let Some(asset) = app.asset_resolver().get("index.html".to_string()) {
            return Some((asset.bytes.to_vec(), "text/html; charset=utf-8"));
        }
        let dev_idx = PathBuf::from("dist").join("index.html");
        if let Ok(bytes) = std::fs::read(&dev_idx) {
            return Some((bytes, "text/html; charset=utf-8"));
        }
    }
    None
}

async fn handle_sse(
    mut stream: TcpStream,
    app: Arc<AppHandle>,
    allowed_origin: Option<&str>,
) -> Result<(), String> {
    let cors_line = match allowed_origin {
        Some(origin) => format!("Access-Control-Allow-Origin: {origin}\r\nVary: Origin\r\n"),
        None => String::new(),
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\n\
        Content-Type: text/event-stream; charset=utf-8\r\n\
        Cache-Control: no-cache\r\n\
        {cors_line}\
        Connection: keep-alive\r\n\r\n\
        : connected\n\n"
    );
    stream.write_all(header.as_bytes()).await.map_err(|e| e.to_string())?;
    let _ = stream.flush().await;

    let mut rx = app.state::<WebServerState>().sse_tx.subscribe();
    loop {
        tokio::select! {
            msg = rx.recv() => {
                match msg {
                    Ok((event_name, payload_json)) => {
                        let frame = format!("event: {event_name}\ndata: {payload_json}\n\n");
                        if stream.write_all(frame.as_bytes()).await.is_err() {
                            break;
                        }
                        let _ = stream.flush().await;
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_secs(20)) => {
                if stream.write_all(b": ping\n\n").await.is_err() {
                    break;
                }
                let _ = stream.flush().await;
            }
        }
    }
    Ok(())
}

async fn handle_connection(mut stream: TcpStream, app: Arc<AppHandle>) -> Result<(), String> {
    let (method, path, headers, body) = read_http_request(&mut stream).await?;
    let (expected_token, allow_lan) = app.state::<WebServerState>().active_auth_context();
    let allowed_origin = resolve_allowed_cors_origin(
        headers.get("origin").map(|s| s.as_str()),
        allow_lan,
    );
    let cors_ref = allowed_origin.as_deref();

    if method == "OPTIONS" {
        return write_response(&mut stream, 204, "No Content", "text/plain", b"", cors_ref).await;
    }

    let clean_path = path.split('?').next().unwrap_or("/");
    let requires_auth = clean_path == "/api/kv"
        || clean_path.starts_with("/api/invoke/")
        || clean_path.starts_with("/api/events");
    if requires_auth {
        let provided = extract_request_token(&path, &headers);
        if !is_token_authorized(&expected_token, provided.as_deref()) {
            let body = b"{\"ok\":false,\"error\":\"Unauthorized: missing or invalid access token\"}";
            return write_response(
                &mut stream,
                401,
                "Unauthorized",
                "application/json; charset=utf-8",
                body,
                cors_ref,
            )
            .await;
        }
    }

    if method == "GET" && clean_path.starts_with("/api/events") {
        return handle_sse(stream, app, cors_ref).await;
    }

    if clean_path == "/api/kv" {
        let ws = app.state::<WebServerState>();
        if method == "GET" {
            let map = ws.read_kv_map();
            let bytes = serde_json::to_vec(&map).unwrap_or_else(|_| b"{}".to_vec());
            return write_response(&mut stream, 200, "OK", "application/json; charset=utf-8", &bytes, cors_ref).await;
        }
        if method == "POST" {
            let incoming: HashMap<String, String> = serde_json::from_slice(&body).unwrap_or_default();
            match ws.merge_kv_map(incoming) {
                Ok(_) => return write_response(&mut stream, 200, "OK", "application/json; charset=utf-8", b"{\"ok\":true}", cors_ref).await,
                Err(e) => {
                    let err_json = serde_json::to_vec(&json!({ "error": e })).unwrap_or_default();
                    return write_response(&mut stream, 500, "Internal Server Error", "application/json; charset=utf-8", &err_json, cors_ref).await;
                }
            }
        }
    }

    if path.starts_with("/api/im/webhook/") {
        let channel = path
            .trim_start_matches("/api/im/webhook/")
            .split('?')
            .next()
            .unwrap_or("wechat")
            .to_ascii_lowercase();
        if method == "GET" {
            let query = path.split('?').nth(1).unwrap_or("");
            for pair in query.split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    if k == "echostr" {
                        return write_response(&mut stream, 200, "OK", "text/plain; charset=utf-8", v.as_bytes(), cors_ref).await;
                    }
                }
            }
            let ok_body = serde_json::to_vec(&json!({ "ok": true, "channel": channel, "status": "ready" })).unwrap_or_default();
            return write_response(&mut stream, 200, "OK", "application/json; charset=utf-8", &ok_body, cors_ref).await;
        }
        if method == "POST" {
            let payload: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
            let sender_id = payload
                .get("user_id")
                .or_else(|| payload.get("senderId"))
                .or_else(|| payload.get("FromUserName"))
                .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
                .unwrap_or_else(|| "im_user".to_string());
            let text = payload
                .get("raw_message")
                .or_else(|| payload.get("message"))
                .or_else(|| payload.get("text"))
                .or_else(|| payload.get("Content"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();

            let ws = app.state::<WebServerState>();
            let cur_kv = ws.read_kv_map();

            let mut projects: Vec<Value> = cur_kv
                .get("mianshi.projects.v1")
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            let mut bindings: serde_json::Map<String, Value> = cur_kv
                .get("mianshi.im.bridge.bindings.v1")
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            let channels_cfg: Vec<Value> = cur_kv
                .get("mianshi.im.bridge.config.v1")
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            let mut logs: Vec<Value> = cur_kv
                .get("mianshi.im.bridge.logs.v1")
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();

            let matched_cfg = channels_cfg.iter().find(|c| {
                let plat = c.get("platform").and_then(|v| v.as_str()).unwrap_or("");
                let ctype = c.get("channelType").and_then(|v| v.as_str()).unwrap_or("");
                plat.eq_ignore_ascii_case(&channel) || ctype.to_ascii_lowercase().starts_with(&channel)
            });

            let sender_key = format!("{channel}:{sender_id}");
            let mut bound_project_id: Option<String> = bindings
                .get(&sender_key)
                .and_then(|b| b.get("projectId"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .or_else(|| {
                    matched_cfg
                        .and_then(|c| c.get("defaultProjectId"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                });
            let mut bound_session_id: Option<String> = bindings
                .get(&sender_key)
                .and_then(|b| b.get("sessionId"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());

            let now_iso = chrono::Utc::now().to_rfc3339();
            logs.push(json!({
                "id": format!("im-in-{}", chrono::Utc::now().timestamp_millis()),
                "channel": channel,
                "direction": "inbound",
                "senderId": sender_id,
                "projectId": bound_project_id,
                "sessionId": bound_session_id,
                "text": text,
                "createdAt": now_iso,
            }));

            let mut projects_dirty = false;
            let mut bindings_dirty = false;
            let lower_cmd = text.to_ascii_lowercase();

            let reply: String = if text.is_empty() {
                "收到空消息。可发送 /projects 查看项目、/project <序号或名称> 切换项目、/sessions 查看会话、/status 查看当前状态。".to_string()
            } else if lower_cmd == "/projects" || lower_cmd == "/list" {
                if projects.is_empty() {
                    "当前暂无项目，请先在 ls-agent 桌面端创建项目，或发送 /general 进入自由对话。".to_string()
                } else {
                    let lines: Vec<String> = projects
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let pid = p.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            let pname = p.get("name").and_then(|v| v.as_str()).unwrap_or("未命名项目");
                            let mark = if bound_project_id.as_deref() == Some(pid) { " [当前]" } else { "" };
                            format!("{}. {}{}", i + 1, pname, mark)
                        })
                        .collect();
                    format!("可用项目列表：\n{}\n\n发送 /project <序号或名称> 切换项目。", lines.join("\n"))
                }
            } else if lower_cmd == "/general" {
                bound_project_id = None;
                bound_session_id = None;
                bindings_dirty = true;
                "已切换为「自由对话」模式（不再绑定特定项目）。".to_string()
            } else if let Some(rest) = text.strip_prefix("/project ").or_else(|| text.strip_prefix("/PROJECT ")) {
                let arg = rest.trim();
                let found = if let Ok(idx) = arg.parse::<usize>() {
                    if idx >= 1 && idx <= projects.len() {
                        Some(&projects[idx - 1])
                    } else {
                        None
                    }
                } else {
                    let arg_low = arg.to_ascii_lowercase();
                    projects.iter().find(|p| {
                        let pid = p.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let pname = p.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        pid == arg || pname.to_ascii_lowercase().contains(&arg_low)
                    })
                };
                if let Some(proj) = found {
                    let pid = proj.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let pname = proj.get("name").and_then(|v| v.as_str()).unwrap_or("未命名项目");
                    let first_sess = proj
                        .get("sessions")
                        .and_then(|v| v.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|s| s.get("id"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    bound_project_id = Some(pid);
                    bound_session_id = first_sess;
                    bindings_dirty = true;
                    format!("已切换至项目「{pname}」。可继续提问或发送 /sessions 查看该项目会话。")
                } else {
                    format!("未找到匹配「{arg}」的项目，请先发送 /projects 查看可用序号。")
                }
            } else if lower_cmd == "/sessions" {
                let cur_proj = bound_project_id.as_deref().and_then(|pid| {
                    projects.iter().find(|p| p.get("id").and_then(|v| v.as_str()) == Some(pid))
                });
                let sessions = cur_proj
                    .and_then(|p| p.get("sessions"))
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                if sessions.is_empty() {
                    "当前项目暂无会话，发送 /new [标题] 可新建会话。".to_string()
                } else {
                    let lines: Vec<String> = sessions
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let sid = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            let title = s.get("title").and_then(|v| v.as_str()).unwrap_or("未命名会话");
                            let mark = if bound_session_id.as_deref() == Some(sid) { " [当前]" } else { "" };
                            format!("{}. {}{}", i + 1, title, mark)
                        })
                        .collect();
                    format!("当前项目会话列表：\n{}\n\n发送 /session <序号或名称> 切换，或 /new 新建。", lines.join("\n"))
                }
            } else if let Some(rest) = text.strip_prefix("/session ").or_else(|| text.strip_prefix("/SESSION ")) {
                let arg = rest.trim();
                let cur_proj = bound_project_id.as_deref().and_then(|pid| {
                    projects.iter().find(|p| p.get("id").and_then(|v| v.as_str()) == Some(pid))
                });
                let sessions = cur_proj
                    .and_then(|p| p.get("sessions"))
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                let found = if let Ok(idx) = arg.parse::<usize>() {
                    if idx >= 1 && idx <= sessions.len() {
                        Some(&sessions[idx - 1])
                    } else {
                        None
                    }
                } else {
                    let arg_low = arg.to_ascii_lowercase();
                    sessions.iter().find(|s| {
                        let sid = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let title = s.get("title").and_then(|v| v.as_str()).unwrap_or("");
                        sid == arg || title.to_ascii_lowercase().contains(&arg_low)
                    })
                };
                if let Some(sess) = found {
                    let sid = sess.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let title = sess.get("title").and_then(|v| v.as_str()).unwrap_or("未命名会话");
                    bound_session_id = Some(sid);
                    bindings_dirty = true;
                    format!("已切换至会话「{title}」。")
                } else {
                    format!("未找到匹配「{arg}」的会话，请先发送 /sessions 查看。")
                }
            } else if lower_cmd == "/new" || lower_cmd.starts_with("/new ") {
                let title_raw = text.get(4..).unwrap_or("").trim();
                let new_title = if title_raw.is_empty() {
                    format!("IM 会话 {}", chrono::Local::now().format("%m-%d %H:%M"))
                } else {
                    title_raw.to_string()
                };
                let new_sid = format!("im-sess-{}", chrono::Utc::now().timestamp_millis());
                if let Some(pid) = bound_project_id.as_deref() {
                    if let Some(proj) = projects.iter_mut().find(|p| p.get("id").and_then(|v| v.as_str()) == Some(pid)) {
                        if let Some(arr) = proj.get_mut("sessions").and_then(|v| v.as_array_mut()) {
                            arr.insert(
                                0,
                                json!({
                                    "id": new_sid,
                                    "title": new_title,
                                    "messages": [],
                                    "updatedAt": chrono::Utc::now().to_rfc3339(),
                                }),
                            );
                            projects_dirty = true;
                        }
                    }
                }
                bound_session_id = Some(new_sid);
                bindings_dirty = true;
                format!("已新建并切换至会话「{new_title}」。")
            } else if lower_cmd == "/status" {
                let proj_name = bound_project_id
                    .as_deref()
                    .and_then(|pid| projects.iter().find(|p| p.get("id").and_then(|v| v.as_str()) == Some(pid)))
                    .and_then(|p| p.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("自由对话（未绑定项目）");
                let sess_label = bound_session_id.as_deref().unwrap_or("默认会话");
                format!("当前状态：\n- 通道：{channel}\n- 绑定项目：{proj_name}\n- 当前会话：{sess_label}\n- 可用命令：/projects /project <序号> /general /sessions /session <序号> /new [标题]")
            } else {
                // 普通消息：调用真实 AI 引擎生成回复
                let proj_obj = bound_project_id
                    .as_deref()
                    .and_then(|pid| projects.iter().find(|p| p.get("id").and_then(|v| v.as_str()) == Some(pid)));
                let proj_name = proj_obj
                    .and_then(|p| p.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("自由对话");
                let proj_role = proj_obj
                    .and_then(|p| p.get("role"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("技术助手");
                let doc_titles: Vec<String> = proj_obj
                    .and_then(|p| p.get("docs"))
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .take(12)
                            .filter_map(|d| d.get("title").and_then(|t| t.as_str()).map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();

                let sys_prompt = format!(
                    "你是 ls-agent 的 IM 智能助手，当前正在通过 {channel} 响应用户消息。\n\
                    绑定项目：{proj_name}（角色：{proj_role}）\n\
                    项目文档目录：{}\n\
                    请用简洁、准确的中文直接回答用户问题。",
                    if doc_titles.is_empty() { "（无）".to_string() } else { doc_titles.join("、") }
                );

                let db = app.state::<DbState>();
                let crypto = app.state::<CryptoState>();
                match commands::load_active_runtime_provider(&db, &crypto) {
                    Ok(provider) => {
                        let msgs = vec![
                            crate::ai_engine::ChatMessage {
                                role: "system".to_string(),
                                content: sys_prompt,
                            },
                            crate::ai_engine::ChatMessage {
                                role: "user".to_string(),
                                content: text.clone(),
                            },
                        ];
                        match crate::ai_engine::chat_complete(&provider, &msgs, 0.4).await {
                            Ok(ai_reply) if !ai_reply.trim().is_empty() => ai_reply.trim().to_string(),
                            Ok(_) => "AI 引擎返回了空内容，请稍后重试。".to_string(),
                            Err(err) => format!("AI 调用失败：{err}"),
                        }
                    }
                    Err(_) => "尚未启用任何 AI 引擎，请先在桌面端「AI 引擎配置」中启用模型。".to_string(),
                }
            };

            if bindings_dirty {
                bindings.insert(
                    sender_key.clone(),
                    json!({
                        "senderKey": sender_key,
                        "platform": channel,
                        "projectId": bound_project_id,
                        "sessionId": bound_session_id,
                        "updatedAt": chrono::Utc::now().to_rfc3339(),
                    }),
                );
            }

            // 若通道已启用且配置了出站 webhookUrl，自动回发真实消息
            let mut dispatched = false;
            if let Some(cfg) = matched_cfg {
                let enabled = cfg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                let webhook_url = cfg.get("webhookUrl").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if enabled && !webhook_url.is_empty() {
                    let ch_type = cfg
                        .get("channelType")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&channel)
                        .to_string();
                    let target_id = cfg
                        .get("targetId")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .or_else(|| Some(sender_id.clone()));
                    let access_token = cfg
                        .get("accessToken")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    if let Ok(send_res) = commands::im_send_message(
                        ch_type,
                        webhook_url,
                        target_id,
                        reply.clone(),
                        access_token,
                    )
                    .await
                    {
                        dispatched = send_res.ok;
                    }
                }
            }

            logs.push(json!({
                "id": format!("im-out-{}", chrono::Utc::now().timestamp_millis()),
                "channel": channel,
                "direction": "outbound",
                "senderId": "ls-agent",
                "projectId": bound_project_id,
                "sessionId": bound_session_id,
                "text": reply,
                "createdAt": chrono::Utc::now().to_rfc3339(),
            }));
            if logs.len() > 200 {
                let drain_n = logs.len() - 200;
                logs.drain(0..drain_n);
            }

            let mut patch = HashMap::new();
            if let Ok(serialized) = serde_json::to_string(&logs) {
                patch.insert("mianshi.im.bridge.logs.v1".to_string(), serialized);
            }
            if bindings_dirty {
                if let Ok(serialized) = serde_json::to_string(&bindings) {
                    patch.insert("mianshi.im.bridge.bindings.v1".to_string(), serialized);
                }
            }
            if projects_dirty {
                if let Ok(serialized) = serde_json::to_string(&projects) {
                    patch.insert("mianshi.projects.v1".to_string(), serialized);
                }
            }
            if !patch.is_empty() {
                let _ = ws.merge_kv_map(patch);
            }

            let ack = serde_json::to_vec(&json!({
                "ok": true,
                "channel": channel,
                "senderId": sender_id,
                "received": text,
                "reply": reply,
                "dispatched": dispatched
            }))
            .unwrap_or_else(|_| b"{\"ok\":true}".to_vec());
            return write_response(&mut stream, 200, "OK", "application/json; charset=utf-8", &ack, cors_ref).await;
        }
    }

    if method == "POST" && path.starts_with("/api/invoke/") {
        let cmd = path.trim_start_matches("/api/invoke/").split('?').next().unwrap_or("");
        let args: Value = if body.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(&body).unwrap_or_else(|_| json!({}))
        };
        match dispatch_command(&app, cmd, args).await {
            Ok(val) => {
                let bytes = serde_json::to_vec(&json!({ "ok": true, "data": val }))
                    .unwrap_or_else(|_| b"{\"ok\":true,\"data\":null}".to_vec());
                return write_response(&mut stream, 200, "OK", "application/json; charset=utf-8", &bytes, cors_ref).await;
            }
            Err(err) => {
                let bytes = serde_json::to_vec(&json!({ "ok": false, "error": err }))
                    .unwrap_or_else(|_| b"{\"ok\":false,\"error\":\"internal error\"}".to_vec());
                return write_response(&mut stream, 400, "Bad Request", "application/json; charset=utf-8", &bytes, cors_ref).await;
            }
        }
    }

    if method == "GET" {
        if let Some((bytes, mime)) = load_static_asset(&app, &path) {
            return write_response(&mut stream, 200, "OK", mime, &bytes, cors_ref).await;
        }
    }

    write_response(&mut stream, 404, "Not Found", "text/plain; charset=utf-8", b"Not Found", cors_ref).await
}

fn arg_str(args: &Value, key: &str) -> String {
    args.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn arg_opt_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn arg_i64(args: &Value, key: &str) -> i64 {
    args.get(key).and_then(|v| v.as_i64()).unwrap_or(0)
}

fn arg_opt_i64(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(|v| v.as_i64())
}

fn to_val<T: Serialize>(res: Result<T, String>) -> Result<Value, String> {
    res.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

async fn dispatch_command(app: &AppHandle, cmd: &str, args: Value) -> Result<Value, String> {
    let db = app.state::<DbState>();
    let db_path = app.state::<DbPathState>();
    let crypto = app.state::<CryptoState>();
    let streams = app.state::<ActiveStreamsState>();
    let approvals = app.state::<ToolApprovalState>();

    match cmd {
        "get_app_version" => Ok(json!(commands::get_app_version())),
        "get_web_server_status" => Ok(serde_json::to_value(app.state::<WebServerState>().status()).unwrap_or(Value::Null)),
        "run_project_check" | "get_workspace_task_receipt" => Err("本地项目检查仅可从桌面应用发起".into()),
        "cancel_ai_stream" => {
            let key = arg_str(&args, "streamKey");
            if key.starts_with("local-check:") {
                Err("项目任务仅可从桌面应用停止".into())
            } else {
                to_val(commands::cancel_ai_stream(streams, key))
            }
        },
        "respond_tool_approval" => to_val(commands::respond_tool_approval(
            approvals,
            arg_str(&args, "approvalId"),
            arg_str(&args, "sessionId"),
            arg_str(&args, "decision"),
        )),
        "detect_local_ai_clis" => to_val(commands::detect_local_ai_clis().await),
        "list_ai_providers" => to_val(commands::list_ai_providers(db)),
        "save_ai_provider" => {
            let req = serde_json::from_value(args.get("req").cloned().unwrap_or(Value::Null))
                .map_err(|e| e.to_string())?;
            to_val(commands::save_ai_provider(db, crypto, req))
        }
        "activate_ai_provider" => to_val(commands::activate_ai_provider(db, arg_i64(&args, "id"))),
        "switch_active_provider_model" => to_val(commands::switch_active_provider_model(
            db,
            arg_i64(&args, "id"),
            arg_opt_str(&args, "modelName"),
        ).await),
        "reset_cli_session" => to_val(commands::reset_cli_session(arg_opt_str(&args, "sessionKey")).await),
        "list_cli_sessions" => to_val(commands::list_cli_sessions().await),
        "synthesize_interview_tts" => to_val(commands::synthesize_interview_tts(
            arg_str(&args, "text"),
            arg_opt_str(&args, "voice"),
            arg_opt_str(&args, "rate"),
        ).await),
        "browser_detect_chrome" => to_val(commands::browser_detect_chrome()),
        "ssh_pty_open" => to_val(commands::ssh_pty_open(
            app.clone(),
            app.state::<crate::ai_core::pty_ssh::SshPtyState>(),
            arg_str(&args, "host"),
            args.get("port").and_then(|v| v.as_u64()).map(|n| n as u16),
            arg_str(&args, "username"),
            arg_opt_str(&args, "identityFile"),
            arg_opt_str(&args, "password"),
            args.get("cols").and_then(|v| v.as_u64()).map(|n| n as u16),
            args.get("rows").and_then(|v| v.as_u64()).map(|n| n as u16),
        )),
        "ssh_pty_write" => to_val(commands::ssh_pty_write(
            app.state::<crate::ai_core::pty_ssh::SshPtyState>(),
            arg_str(&args, "sessionId"),
            arg_str(&args, "data"),
        )),
        "ssh_pty_resize" => to_val(commands::ssh_pty_resize(
            app.state::<crate::ai_core::pty_ssh::SshPtyState>(),
            arg_str(&args, "sessionId"),
            args.get("cols").and_then(|v| v.as_u64()).unwrap_or(100) as u16,
            args.get("rows").and_then(|v| v.as_u64()).unwrap_or(28) as u16,
        )),
        "ssh_pty_close" => to_val(commands::ssh_pty_close(
            app.state::<crate::ai_core::pty_ssh::SshPtyState>(),
            arg_str(&args, "sessionId"),
        )),
        "delete_ai_provider" => to_val(commands::delete_ai_provider(db, arg_i64(&args, "id"))),
        "fetch_ai_provider_models" => {
            let req = serde_json::from_value(args.get("req").cloned().unwrap_or(Value::Null))
                .map_err(|e| e.to_string())?;
            to_val(commands::fetch_ai_provider_models(db, crypto, req).await)
        }
        "test_ai_provider" => {
            let req = serde_json::from_value(args.get("req").cloned().unwrap_or(Value::Null))
                .map_err(|e| e.to_string())?;
            to_val(commands::test_ai_provider(db, crypto, req).await)
        }
        "list_interviewers" => to_val(commands::list_interviewers(db)),
        "save_interviewer" => {
            let req = serde_json::from_value(args.get("req").cloned().unwrap_or(Value::Null))
                .map_err(|e| e.to_string())?;
            to_val(commands::save_interviewer(db, req))
        }
        "delete_interviewer" => to_val(commands::delete_interviewer(db, arg_i64(&args, "id"))),
        "get_knowledge_overview" => to_val(commands::get_knowledge_overview(db)),
        "list_knowledge_folders" => to_val(commands::list_knowledge_folders(db)),
        "list_knowledge_docs" => to_val(commands::list_knowledge_docs(
            db,
            arg_i64(&args, "folderId"),
            arg_opt_str(&args, "keyword"),
            arg_opt_i64(&args, "page"),
            arg_opt_i64(&args, "pageSize"),
        )),
        "create_knowledge_folder" => to_val(commands::create_knowledge_folder(db, arg_i64(&args, "parentId"), arg_str(&args, "name"))),
        "sync_project_doc_to_knowledge" => to_val(commands::sync_project_doc_to_knowledge(
            db,
            arg_str(&args, "projectName"),
            arg_str(&args, "docTitle"),
            arg_str(&args, "content"),
        )),
        "scan_local_mcp_servers" => to_val(commands::scan_local_mcp_servers(arg_opt_str(&args, "projectDir"))),
        "scan_local_skills" => to_val(commands::scan_local_skills(arg_opt_str(&args, "projectDir"))),
        "scan_local_ssh_hosts" => to_val(commands::scan_local_ssh_hosts()),
        "test_ssh_host" => to_val(
            commands::test_ssh_host(
                arg_str(&args, "host"),
                args.get("port").and_then(|v| v.as_u64()).map(|n| n as u16),
                arg_str(&args, "username"),
                arg_opt_str(&args, "identityFile"),
                arg_opt_str(&args, "password"),
            )
            .await,
        ),
        "run_ssh_command" => to_val(
            commands::run_ssh_command(
                arg_str(&args, "host"),
                args.get("port").and_then(|v| v.as_u64()).map(|n| n as u16),
                arg_str(&args, "username"),
                arg_opt_str(&args, "identityFile"),
                arg_opt_str(&args, "password"),
                arg_str(&args, "remoteCommand"),
                args.get("timeoutSeconds").and_then(|v| v.as_u64()),
            )
            .await,
        ),
        "deploy_project_via_ssh" => {
            let excludes = serde_json::from_value(args.get("excludePatterns").cloned().unwrap_or(Value::Null)).ok();
            to_val(
                commands::deploy_project_via_ssh(
                    arg_str(&args, "host"),
                    args.get("port").and_then(|v| v.as_u64()).map(|n| n as u16),
                    arg_str(&args, "username"),
                    arg_opt_str(&args, "identityFile"),
                    arg_opt_str(&args, "password"),
                    arg_str(&args, "localDir"),
                    arg_str(&args, "remoteDir"),
                    excludes,
                    arg_opt_str(&args, "postDeployCmd"),
                )
                .await,
            )
        }
        "delete_knowledge_folder" => to_val(commands::delete_knowledge_folder(db_path, arg_i64(&args, "folderId")).await),
        "clear_knowledge_base" => to_val(commands::clear_knowledge_base(db_path).await),
        "delete_knowledge_doc" => to_val(commands::delete_knowledge_doc(db, arg_i64(&args, "docId"))),
        "get_doc_chunks" => to_val(commands::get_doc_chunks(db, arg_i64(&args, "docId"))),
        "search_knowledge_rag" => to_val(commands::search_knowledge_rag(
            db,
            arg_str(&args, "query"),
            arg_opt_i64(&args, "folderId"),
            args.get("topK").and_then(|v| v.as_u64()).map(|n| n as usize),
        )),
        "list_resumes" => to_val(commands::list_resumes(db)),
        "create_resume" => to_val(commands::create_resume(
            db,
            arg_str(&args, "title"),
            arg_str(&args, "targetRole"),
            arg_opt_str(&args, "contentJson"),
            arg_opt_str(&args, "sourceType"),
        )),
        "save_resume_version" => to_val(commands::save_resume_version(
            db,
            arg_i64(&args, "resumeId"),
            arg_str(&args, "title"),
            arg_str(&args, "targetRole"),
            arg_str(&args, "targetJd"),
            arg_str(&args, "templateCode"),
            arg_str(&args, "themeColor"),
            arg_str(&args, "versionTag"),
            arg_str(&args, "changeSummary"),
            arg_str(&args, "sourceType"),
            arg_str(&args, "contentJson"),
            args.get("createNewVersion").and_then(|v| v.as_bool()).unwrap_or(false),
        )),
        "rollback_resume_version" => to_val(commands::rollback_resume_version(
            db,
            arg_i64(&args, "resumeId"),
            arg_i64(&args, "targetVersionId"),
        )),
        "delete_resume" => to_val(commands::delete_resume(db, arg_i64(&args, "resumeId"))),
        "list_interview_history" => to_val(commands::list_interview_history(db)),
        "get_interview_session" => to_val(commands::get_interview_session(db, arg_i64(&args, "sessionId"))),
        "get_interview_report" => to_val(commands::get_interview_report(db, arg_i64(&args, "sessionId"))),
        "delete_interview_session" => to_val(commands::delete_interview_session(db, arg_i64(&args, "sessionId"))),
        "list_quiz_sessions" => to_val(commands::list_quiz_sessions(db)),
        "save_quiz_session" => {
            let req = serde_json::from_value(args.get("req").cloned().unwrap_or(Value::Null))
                .map_err(|e| e.to_string())?;
            to_val(commands::save_quiz_session(db, req))
        }
        "delete_quiz_session" => to_val(commands::delete_quiz_session(db, arg_i64(&args, "id"))),
        "check_github_update" => to_val(
            commands::check_github_update(
                arg_opt_str(&args, "proxyMode"),
                arg_opt_str(&args, "customProxy"),
            )
            .await,
        ),
        "project_chat_workspace" => {
            if args.get("agentTarget").is_some_and(|v| !v.is_null()) {
                return Err("任务仓库只能在桌面主窗口选择".into());
            }
            let docs_snapshot = serde_json::from_value(args.get("docsSnapshot").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            let history = serde_json::from_value(args.get("history").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            let project_paths = serde_json::from_value(args.get("projectPaths").cloned().unwrap_or(Value::Null)).ok();
            let attachments = serde_json::from_value(args.get("attachments").cloned().unwrap_or(Value::Null)).ok();
            let thinking_level = arg_opt_str(&args, "thinkingLevel");
            let max_output_tokens = args.get("maxOutputTokens").and_then(|v| v.as_u64()).map(|n| n as u32);
            let images = serde_json::from_value(args.get("images").cloned().unwrap_or(Value::Null)).ok();
            let assistant_mode = arg_opt_str(&args, "assistantMode");
            let permission_mode = arg_opt_str(&args, "permissionMode");
            let enabled_rule_files = serde_json::from_value(
                args.get("enabledRuleFiles").cloned().unwrap_or(Value::Null),
            )
            .ok();
            let active_plan_context = arg_opt_str(&args, "activePlanContext");
            let sdd_phase_hint = arg_opt_str(&args, "sddPhaseHint");
            to_val(
                commands::workspace_chat::project_chat_workspace_inner(
                    app.clone(),
                    db,
                    crypto,
                    streams,
                    approvals,
                    arg_str(&args, "projectId"),
                    arg_opt_str(&args, "sessionId"),
                    arg_str(&args, "projectName"),
                    arg_str(&args, "projectRole"),
                    arg_str(&args, "directoryTree"),
                    arg_str(&args, "activeDocPath"),
                    arg_str(&args, "activeDocContent"),
                    docs_snapshot,
                    arg_opt_str(&args, "contextSummary"),
                    arg_opt_str(&args, "learningAnchor"),
                    history,
                    arg_str(&args, "userMessage"),
                    project_paths,
                    attachments,
                    thinking_level,
                    max_output_tokens,
                    images,
                    assistant_mode,
                    arg_opt_str(&args, "responseVisualIntent"),
                    permission_mode,
                    enabled_rule_files,
                    arg_opt_str(&args, "postEditHook"),
                    active_plan_context,
                    sdd_phase_hint,
                    None,
                    false, // raw HTTP does not gain a desktop local-task authority
                )
                .await,
            )
        }
        "read_project_rule_files" => to_val(commands::read_project_rule_files(arg_str(
            &args,
            "projectDir",
        ))),
        "read_project_sdd_state" => to_val(commands::read_project_sdd_state(arg_str(
            &args,
            "projectDir",
        ))),
        "init_project_sdd_constitution" => to_val(commands::init_project_sdd_constitution(
            arg_str(&args, "projectDir"),
            arg_str(&args, "content"),
        )),
        "compact_project_chat" => {
            let history = serde_json::from_value(args.get("history").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            to_val(
                commands::compact_project_chat(
                    db,
                    crypto,
                    arg_str(&args, "projectName"),
                    arg_opt_str(&args, "existingSummary"),
                    history,
                )
                .await,
            )
        }
        "resume_chat_refine" => {
            let history = serde_json::from_value(args.get("history").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            let project_paths = serde_json::from_value(args.get("projectPaths").cloned().unwrap_or(Value::Null)).ok();
            let attachments = serde_json::from_value(args.get("attachments").cloned().unwrap_or(Value::Null)).ok();
            to_val(
                commands::resume_chat_refine(
                    app.clone(),
                    db,
                    crypto,
                    streams,
                    arg_str(&args, "resumeJson"),
                    arg_str(&args, "targetRole"),
                    history,
                    arg_str(&args, "userMessage"),
                    arg_opt_str(&args, "projectContext"),
                    project_paths,
                    attachments,
                )
                .await,
            )
        }
        "start_interview" => to_val(
            commands::start_interview(
                db,
                crypto,
                arg_i64(&args, "interviewerId"),
                arg_str(&args, "candidateName"),
                arg_str(&args, "resumeText"),
            )
            .await,
        ),
        "generate_interview_opening" => to_val(
            commands::generate_interview_opening(app.clone(), db, crypto, streams, arg_i64(&args, "sessionId")).await,
        ),
        "send_interview_message" => to_val(
            commands::send_interview_message(
                app.clone(),
                db,
                crypto,
                streams,
                arg_i64(&args, "sessionId"),
                arg_str(&args, "userContent"),
            )
            .await,
        ),
        "finish_interview" => to_val(
            commands::finish_interview(db, crypto, arg_i64(&args, "sessionId")).await,
        ),
        "git_workspace_status" => to_val(commands::git_workspace_status(arg_str(&args, "repoDir")).await),
        "git_file_diff" => to_val(commands::git_file_diff(arg_str(&args, "repoDir"), arg_opt_str(&args, "filePath")).await),
        "git_create_checkpoint" => to_val(commands::git_create_checkpoint(arg_str(&args, "repoDir"), arg_opt_str(&args, "label")).await),
        "git_list_worktrees" => to_val(commands::git_list_worktrees(arg_str(&args, "repoDir")).await),
        "git_create_worktree" => to_val(commands::git_create_worktree(arg_str(&args, "repoDir"), arg_str(&args, "branchName")).await),
        "git_remove_worktree" => to_val(commands::git_remove_worktree(arg_str(&args, "repoDir"), arg_str(&args, "worktreePath"), args.get("force").and_then(|v| v.as_bool())).await),
        "git_commit_all" => to_val(commands::git_commit_all(arg_str(&args, "repoDir"), arg_str(&args, "message")).await),
        "git_discard_file" => to_val(commands::git_discard_file(arg_str(&args, "repoDir"), arg_str(&args, "filePath"), args.get("untracked").and_then(|v| v.as_bool())).await),
        "list_workspace_files_for_mention" => to_val(commands::list_workspace_files_for_mention(arg_str(&args, "projectDir"), args.get("maxFiles").and_then(|v| v.as_u64()).map(|n| n as usize))),
        "read_workspace_file_for_mention" => to_val(commands::read_workspace_file_for_mention(arg_str(&args, "projectDir"), arg_str(&args, "relPath"))),
        "probe_mcp_server" => {
            let cmd_args = serde_json::from_value(args.get("args").cloned().unwrap_or(Value::Null)).ok();
            let env_map = serde_json::from_value(args.get("env").cloned().unwrap_or(Value::Null)).ok();
            to_val(commands::probe_mcp_server(arg_str(&args, "transport"), arg_opt_str(&args, "command"), cmd_args, arg_opt_str(&args, "url"), env_map).await)
        }
        "call_mcp_tool" => {
            let cmd_args = serde_json::from_value(args.get("args").cloned().unwrap_or(Value::Null)).ok();
            let env_map = serde_json::from_value(args.get("env").cloned().unwrap_or(Value::Null)).ok();
            to_val(commands::call_mcp_tool(arg_str(&args, "transport"), arg_opt_str(&args, "command"), cmd_args, arg_opt_str(&args, "url"), env_map, arg_str(&args, "toolName"), arg_opt_str(&args, "argumentsJson")).await)
        }
        "list_ssh_dir" => to_val(commands::list_ssh_dir(arg_str(&args, "host"), args.get("port").and_then(|v| v.as_u64()).map(|n| n as u16), arg_str(&args, "username"), arg_opt_str(&args, "identityFile"), arg_opt_str(&args, "password"), arg_opt_str(&args, "remotePath")).await),
        "read_ssh_file" => to_val(commands::read_ssh_file(arg_str(&args, "host"), args.get("port").and_then(|v| v.as_u64()).map(|n| n as u16), arg_str(&args, "username"), arg_opt_str(&args, "identityFile"), arg_opt_str(&args, "password"), arg_str(&args, "remotePath")).await),
        "upload_file_via_ssh" => to_val(commands::upload_file_via_ssh(arg_str(&args, "host"), args.get("port").and_then(|v| v.as_u64()).map(|n| n as u16), arg_str(&args, "username"), arg_opt_str(&args, "identityFile"), arg_opt_str(&args, "password"), arg_str(&args, "localFile"), arg_str(&args, "remoteDir")).await),
        "browser_fetch_page" => {
            let headers = serde_json::from_value(args.get("headers").cloned().unwrap_or(Value::Null)).ok();
            to_val(commands::browser_fetch_page(arg_str(&args, "url"), arg_opt_str(&args, "method"), headers, arg_opt_str(&args, "body"), args.get("timeoutSeconds").and_then(|v| v.as_u64())).await)
        }
        "browser_run_automation" => {
            let actions = serde_json::from_value(args.get("actions").cloned().unwrap_or(json!([]))).unwrap_or_default();
            to_val(commands::browser_run_automation(arg_str(&args, "url"), actions, args.get("headless").and_then(|v| v.as_bool())).await)
        }
        "im_send_message" => to_val(commands::im_send_message(arg_str(&args, "channel"), arg_str(&args, "webhookUrl"), arg_opt_str(&args, "targetId"), arg_str(&args, "text"), arg_opt_str(&args, "accessToken")).await),
        "im_test_connection" => to_val(commands::im_test_connection(arg_str(&args, "channel"), arg_str(&args, "webhookUrl"), arg_opt_str(&args, "targetId"), arg_opt_str(&args, "accessToken")).await),
        "list_runtime_skills" => to_val(commands::list_runtime_skills(arg_opt_str(&args, "projectDir"))),
        "load_runtime_skill" => to_val(commands::load_runtime_skill(arg_opt_str(&args, "projectDir"), arg_str(&args, "slug"), arg_opt_str(&args, "resourcePath"))),
        "read_project_memory" => to_val(commands::read_project_memory(arg_str(&args, "projectDir"), arg_opt_str(&args, "topic"))),
        "write_project_memory" => to_val(commands::write_project_memory(arg_str(&args, "projectDir"), arg_str(&args, "topic"), arg_str(&args, "content"), arg_opt_str(&args, "summary"))),
        "read_project_settings_and_hooks" => to_val(commands::read_project_settings_and_hooks(arg_str(&args, "projectDir"))),
        "save_project_settings_and_hooks" => to_val(commands::save_project_settings_and_hooks(arg_str(&args, "projectDir"), arg_str(&args, "settingsJson"), arg_str(&args, "hooksJson"))),
        "mcp_pool_status" => to_val(commands::mcp_pool_status().await),
        "mcp_pool_reset" => to_val(commands::mcp_pool_reset(arg_opt_str(&args, "sessionKey")).await),
        "mcp_list_resources" => {
            let cmd_args = serde_json::from_value(args.get("args").cloned().unwrap_or(Value::Null)).ok();
            let env_map = serde_json::from_value(args.get("env").cloned().unwrap_or(Value::Null)).ok();
            to_val(commands::mcp_list_resources(arg_str(&args, "transport"), arg_opt_str(&args, "serverId"), arg_opt_str(&args, "command"), cmd_args, arg_opt_str(&args, "url"), env_map).await)
        }
        "mcp_read_resource" => {
            let cmd_args = serde_json::from_value(args.get("args").cloned().unwrap_or(Value::Null)).ok();
            let env_map = serde_json::from_value(args.get("env").cloned().unwrap_or(Value::Null)).ok();
            to_val(commands::mcp_read_resource(arg_str(&args, "transport"), arg_opt_str(&args, "serverId"), arg_opt_str(&args, "command"), cmd_args, arg_opt_str(&args, "url"), env_map, arg_str(&args, "uri")).await)
        }
        "mcp_list_prompts" => {
            let cmd_args = serde_json::from_value(args.get("args").cloned().unwrap_or(Value::Null)).ok();
            let env_map = serde_json::from_value(args.get("env").cloned().unwrap_or(Value::Null)).ok();
            to_val(commands::mcp_list_prompts(arg_str(&args, "transport"), arg_opt_str(&args, "serverId"), arg_opt_str(&args, "command"), cmd_args, arg_opt_str(&args, "url"), env_map).await)
        }
        "mcp_get_prompt" => {
            let cmd_args = serde_json::from_value(args.get("args").cloned().unwrap_or(Value::Null)).ok();
            let env_map = serde_json::from_value(args.get("env").cloned().unwrap_or(Value::Null)).ok();
            to_val(commands::mcp_get_prompt(arg_str(&args, "transport"), arg_opt_str(&args, "serverId"), arg_opt_str(&args, "command"), cmd_args, arg_opt_str(&args, "url"), env_map, arg_str(&args, "name"), arg_opt_str(&args, "argumentsJson")).await)
        }
        "bg_process_list" => to_val(commands::bg_process_list()),
        "bg_process_status" => to_val(commands::bg_process_status(arg_str(&args, "taskId"), args.get("tailLines").and_then(|v| v.as_u64()).map(|n| n as usize), arg_opt_str(&args, "projectDir")).await),
        "bg_process_kill" => to_val(commands::bg_process_kill(arg_str(&args, "taskId")).await),
        "parse_office_document" => to_val(commands::parse_office_document(arg_str(&args, "path")).await),
        "save_binary_file" => to_val(commands::save_binary_file(arg_str(&args, "path"), arg_str(&args, "base64Data")).await),
        "import_knowledge_files" => {
            let paths: Vec<String> = serde_json::from_value(args.get("paths").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            to_val(commands::import_knowledge_files(app.clone(), db_path, arg_i64(&args, "folderId"), paths).await)
        }
        "import_knowledge_directory" => to_val(
            commands::import_knowledge_directory(
                app.clone(),
                db_path,
                arg_i64(&args, "folderId"),
                arg_str(&args, "dirPath"),
            )
            .await,
        ),
        "retry_last_interview_reply" => to_val(
            commands::retry_last_interview_reply(
                app.clone(),
                db,
                crypto,
                streams,
                arg_i64(&args, "sessionId"),
            )
            .await,
        ),
        "ai_generate_resume" => to_val(
            commands::ai_generate_resume(
                app.clone(),
                db,
                crypto,
                streams,
                arg_str(&args, "title"),
                arg_str(&args, "targetRole"),
                arg_str(&args, "targetJd"),
                arg_str(&args, "rawBackground"),
            )
            .await,
        ),
        "ai_optimize_resume" => to_val(
            commands::ai_optimize_resume(
                db,
                crypto,
                arg_str(&args, "targetRole"),
                arg_str(&args, "targetJd"),
                arg_str(&args, "contentJson"),
            )
            .await,
        ),
        "scan_local_project" => to_val(commands::scan_local_project(arg_str(&args, "path")).await),
        "ai_scan_project_directory" => to_val(
            commands::ai_scan_project_directory(
                app.clone(),
                db,
                crypto,
                streams,
                arg_str(&args, "path"),
                arg_str(&args, "targetRole"),
            )
            .await,
        ),
        "ai_scan_project_item" => to_val(
            commands::ai_scan_project_item(
                app.clone(),
                db,
                crypto,
                streams,
                arg_str(&args, "path"),
                arg_str(&args, "targetRole"),
                arg_opt_str(&args, "currentProjectJson"),
                arg_opt_str(&args, "itemKey"),
            )
            .await,
        ),
        "extract_resume_attachment_text" => {
            to_val(commands::extract_resume_attachment_text(arg_str(&args, "path")).await)
        }
        "analyze_project_architecture" => to_val(
            commands::analyze_project_architecture(
                app.clone(),
                db,
                crypto,
                streams,
                arg_str(&args, "projectContext"),
                arg_str(&args, "targetRole"),
            )
            .await,
        ),
        "generate_quiz_questions" => to_val(
            commands::generate_quiz_questions(
                db,
                crypto,
                arg_str(&args, "resumeText"),
                arg_opt_i64(&args, "folderId"),
                args.get("count").and_then(|v| v.as_u64()).map(|n| n as usize),
                arg_opt_str(&args, "difficulty"),
                arg_opt_str(&args, "focusTopic"),
            )
            .await,
        ),
        "evaluate_quiz_answer" => {
            let key_points: Vec<String> = serde_json::from_value(args.get("keyPoints").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            to_val(
                commands::evaluate_quiz_answer(
                    db,
                    crypto,
                    arg_str(&args, "question"),
                    key_points,
                    arg_str(&args, "userAnswer"),
                    arg_opt_str(&args, "resumeText"),
                )
                .await,
            )
        }
        "explain_quiz_followup" => {
            let history = serde_json::from_value(args.get("history").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            to_val(
                commands::explain_quiz_followup(
                    app.clone(),
                    db,
                    crypto,
                    streams,
                    arg_str(&args, "question"),
                    arg_str(&args, "standardAnswer"),
                    history,
                    arg_str(&args, "userQuestion"),
                )
                .await,
            )
        }
        "read_local_text_file" => to_val(commands::read_local_text_file(arg_str(&args, "path"))),
        "save_text_file" => to_val(commands::save_text_file(
            arg_str(&args, "path"),
            arg_str(&args, "content"),
        )),
        "sync_web_kv_get" => Ok(serde_json::to_value(commands::sync_web_kv_get(app.state::<WebServerState>()))
            .unwrap_or(Value::Null)),
        "sync_web_kv_set" => {
            let entries: HashMap<String, String> =
                serde_json::from_value(args.get("entries").cloned().unwrap_or(json!({})))
                    .map_err(|e| e.to_string())?;
            to_val(commands::sync_web_kv_set(app.state::<WebServerState>(), entries))
        }
        _ => Err(format!("Web 模式暂未开放该桌面命令：{cmd}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_origin(scheme: &str, host: &str, port: u16) -> String {
        format!("{scheme}://{host}:{port}")
    }

    #[test]
    fn test_generate_and_verify_access_token() {
        let tok = generate_access_token();
        assert_eq!(tok.len(), 48);
        assert!(is_token_authorized(&tok, Some(&tok)));
        assert!(!is_token_authorized(&tok, Some("wrong-token")));
        assert!(!is_token_authorized(&tok, None));
        assert!(!is_token_authorized("", Some("")));
    }

    #[test]
    fn test_extract_request_token_sources() {
        let mut headers = HashMap::new();
        headers.insert("x-devnote-token".to_string(), "abc123".to_string());
        assert_eq!(extract_request_token("/api/kv", &headers).as_deref(), Some("abc123"));

        headers.clear();
        headers.insert("authorization".to_string(), "Bearer bearer_tok".to_string());
        assert_eq!(extract_request_token("/api/invoke/test", &headers).as_deref(), Some("bearer_tok"));

        headers.clear();
        assert_eq!(
            extract_request_token("/api/events?foo=1&token=sse_tok", &headers).as_deref(),
            Some("sse_tok")
        );
    }

    #[test]
    fn test_resolve_allowed_cors_origin() {
        let loop_ip = mk_origin("http", "127.0.0.1", 19420);
        let loop_host = mk_origin("http", "localhost", 1420);
        let lan_ip = mk_origin("http", "192.168.1.25", 19420);
        let untrusted = mk_origin("https", "untrusted.invalid", 443);

        assert_eq!(resolve_allowed_cors_origin(Some(&loop_ip), false).as_deref(), Some(loop_ip.as_str()));
        assert_eq!(resolve_allowed_cors_origin(Some(&loop_host), false).as_deref(), Some(loop_host.as_str()));
        assert_eq!(resolve_allowed_cors_origin(Some(&untrusted), true), None);
        assert_eq!(resolve_allowed_cors_origin(Some(&lan_ip), false), None);
        assert_eq!(resolve_allowed_cors_origin(Some(&lan_ip), true).as_deref(), Some(lan_ip.as_str()));
    }
}
