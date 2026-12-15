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

use crate::commands::{self, ActiveStreamsState, CryptoState};
use crate::db::{DbPathState, DbState};

const STREAM_EVENTS: &[&str] = &[
    "project-chat-stream",
    "project-chat-activity",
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
}

struct RunningServer {
    host: String,
    port: u16,
    allow_lan: bool,
    shutdown_tx: oneshot::Sender<()>,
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
            }
        } else {
            WebServerStatus {
                running: false,
                host: "127.0.0.1".to_string(),
                port: 19420,
                allow_lan: false,
                local_url: "http://127.0.0.1:19420".to_string(),
                lan_url: None,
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

    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    {
        let mut guard = state.inner.lock().unwrap();
        *guard = Some(RunningServer {
            host: host.to_string(),
            port,
            allow_lan,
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

async fn read_http_request(stream: &mut TcpStream) -> Result<(String, String, Vec<u8>), String> {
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

    let mut content_len: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().unwrap_or(0);
            }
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

    Ok((method, path, body))
}

async fn write_response(
    stream: &mut TcpStream,
    status: u16,
    status_text: &str,
    content_type: &str,
    body: &[u8],
) -> Result<(), String> {
    let header = format!(
        "HTTP/1.1 {status} {status_text}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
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

async fn handle_sse(mut stream: TcpStream, app: Arc<AppHandle>) -> Result<(), String> {
    let header = "HTTP/1.1 200 OK\r\n\
        Content-Type: text/event-stream; charset=utf-8\r\n\
        Cache-Control: no-cache\r\n\
        Access-Control-Allow-Origin: *\r\n\
        Connection: keep-alive\r\n\r\n\
        : connected\n\n";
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
    let (method, path, body) = read_http_request(&mut stream).await?;

    if method == "OPTIONS" {
        return write_response(&mut stream, 204, "No Content", "text/plain", b"").await;
    }

    if method == "GET" && path.starts_with("/api/events") {
        return handle_sse(stream, app).await;
    }

    if path == "/api/kv" {
        let ws = app.state::<WebServerState>();
        if method == "GET" {
            let map = ws.read_kv_map();
            let bytes = serde_json::to_vec(&map).unwrap_or_else(|_| b"{}".to_vec());
            return write_response(&mut stream, 200, "OK", "application/json; charset=utf-8", &bytes).await;
        }
        if method == "POST" {
            let incoming: HashMap<String, String> = serde_json::from_slice(&body).unwrap_or_default();
            match ws.merge_kv_map(incoming) {
                Ok(_) => return write_response(&mut stream, 200, "OK", "application/json; charset=utf-8", b"{\"ok\":true}").await,
                Err(e) => {
                    let err_json = serde_json::to_vec(&json!({ "error": e })).unwrap_or_default();
                    return write_response(&mut stream, 500, "Internal Server Error", "application/json; charset=utf-8", &err_json).await;
                }
            }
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
                return write_response(&mut stream, 200, "OK", "application/json; charset=utf-8", &bytes).await;
            }
            Err(err) => {
                let bytes = serde_json::to_vec(&json!({ "ok": false, "error": err }))
                    .unwrap_or_else(|_| b"{\"ok\":false,\"error\":\"internal error\"}".to_vec());
                return write_response(&mut stream, 400, "Bad Request", "application/json; charset=utf-8", &bytes).await;
            }
        }
    }

    if method == "GET" {
        if let Some((bytes, mime)) = load_static_asset(&app, &path) {
            return write_response(&mut stream, 200, "OK", mime, &bytes).await;
        }
    }

    write_response(&mut stream, 404, "Not Found", "text/plain; charset=utf-8", b"Not Found").await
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

    match cmd {
        "get_app_version" => Ok(json!(commands::get_app_version())),
        "get_web_server_status" => Ok(serde_json::to_value(app.state::<WebServerState>().status()).unwrap_or(Value::Null)),
        "cancel_ai_stream" => to_val(commands::cancel_ai_stream(streams, arg_str(&args, "streamKey"))),
        "detect_local_ai_clis" => Ok(serde_json::to_value(commands::detect_local_ai_clis()).unwrap_or(Value::Null)),
        "list_ai_providers" => to_val(commands::list_ai_providers(db, crypto)),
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
            let docs_snapshot = serde_json::from_value(args.get("docsSnapshot").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            let history = serde_json::from_value(args.get("history").cloned().unwrap_or(json!([])))
                .map_err(|e| e.to_string())?;
            let project_paths = serde_json::from_value(args.get("projectPaths").cloned().unwrap_or(Value::Null)).ok();
            let attachments = serde_json::from_value(args.get("attachments").cloned().unwrap_or(Value::Null)).ok();
            to_val(
                commands::project_chat_workspace(
                    app.clone(),
                    db,
                    crypto,
                    streams,
                    arg_str(&args, "projectId"),
                    arg_str(&args, "projectName"),
                    arg_str(&args, "projectRole"),
                    arg_str(&args, "directoryTree"),
                    arg_str(&args, "activeDocPath"),
                    arg_str(&args, "activeDocContent"),
                    docs_snapshot,
                    arg_opt_str(&args, "contextSummary"),
                    history,
                    arg_str(&args, "userMessage"),
                    project_paths,
                    attachments,
                )
                .await,
            )
        }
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
        _ => Err(format!("Web 模式暂未开放该桌面命令：{cmd}")),
    }
}
