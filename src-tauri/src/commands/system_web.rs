use super::*;

// ============================================================
// 6. GitHub Releases 自动检查与下载更新
// ============================================================

#[tauri::command]
pub fn get_app_version() -> String {
    updater::current_app_version()
}

#[tauri::command]
pub async fn check_github_update(
    proxy_mode: Option<String>,
    custom_proxy: Option<String>,
) -> Result<UpdateCheckResult, String> {
    updater::check_latest_release(proxy_mode, custom_proxy).await
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    download_url: String,
    asset_name: String,
    proxy_mode: Option<String>,
    custom_proxy: Option<String>,
) -> Result<String, String> {
    updater::download_and_install(app, download_url, asset_name, proxy_mode, custom_proxy).await
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    updater::open_external_url(&url)
}

#[tauri::command]
pub async fn start_web_server(
    app: AppHandle,
    port: Option<u16>,
    allow_lan: Option<bool>,
) -> Result<crate::web_server::WebServerStatus, String> {
    crate::web_server::start_server(app, port.unwrap_or(19420), allow_lan.unwrap_or(false)).await
}

#[tauri::command]
pub fn stop_web_server(app: AppHandle) -> crate::web_server::WebServerStatus {
    crate::web_server::stop_server(&app)
}

#[tauri::command]
pub fn get_web_server_status(
    state: State<'_, crate::web_server::WebServerState>,
) -> crate::web_server::WebServerStatus {
    state.status()
}

#[tauri::command]
pub fn sync_web_kv_get(
    state: State<'_, crate::web_server::WebServerState>,
) -> std::collections::HashMap<String, String> {
    state.read_kv_map()
}

#[tauri::command]
pub fn sync_web_kv_set(
    state: State<'_, crate::web_server::WebServerState>,
    entries: std::collections::HashMap<String, String>,
) -> Result<(), String> {
    state.merge_kv_map(entries)
}


#[tauri::command]
pub fn cancel_ai_stream(
    streams: State<'_, ActiveStreamsState>,
    stream_key: String,
) -> Result<bool, String> {
    streams.cancel(&stream_key)
}

#[tauri::command]
pub fn respond_tool_approval(
    approvals: State<'_, ToolApprovalState>,
    approval_id: String,
    session_id: String,
    decision: String,
) -> Result<bool, String> {
    let parsed = ToolApprovalDecision::parse(&decision)?;
    approvals.respond(approval_id.trim(), session_id.trim(), parsed)
}

