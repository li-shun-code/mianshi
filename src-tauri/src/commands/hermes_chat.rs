use crate::hermes_bridge::config::{
    list_hermes_extensions, load_hermes_config, save_hermes_config, HermesConfigPatch,
    HermesConfigView, HermesExtensionsOverview,
};
use crate::hermes_bridge::manager::{HermesAcpManager, HermesSessionSummary};
use crate::hermes_bridge::protocol::PermissionDecision;
use crate::hermes_bridge::runtime::{
    inspect_runtime_status, locate_hermes_runtime, resolve_hermes_home, HermesRuntimeStatus,
};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

pub struct HermesRuntimeState(pub Arc<HermesAcpManager>);

fn resolve_app_paths(app: &AppHandle) -> (Option<PathBuf>, Option<PathBuf>, PathBuf) {
    let resource_dir = app.path().resource_dir().ok();
    let dev_root = std::env::current_dir().ok();
    let app_data_dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("./data"));
    (resource_dir, dev_root, app_data_dir)
}

#[tauri::command]
pub async fn hermes_runtime_status(app: AppHandle) -> Result<HermesRuntimeStatus, String> {
    let (resource_dir, dev_root, app_data_dir) = resolve_app_paths(&app);
    Ok(inspect_runtime_status(
        resource_dir.as_deref(),
        dev_root.as_deref(),
        &app_data_dir,
    ))
}

#[tauri::command]
pub async fn hermes_session_create(
    app: AppHandle,
    state: State<'_, HermesRuntimeState>,
    cwd: String,
    session_id: Option<String>,
) -> Result<HermesSessionSummary, String> {
    let (resource_dir, dev_root, app_data_dir) = resolve_app_paths(&app);
    let runtime = locate_hermes_runtime(
        resource_dir.as_deref(),
        dev_root.as_deref(),
        &app_data_dir,
    )
    .ok_or_else(|| {
        "未找到内置 Hermes 运行时，请先运行 scripts/bundle-hermes-runtime.ps1 构建离线运行时"
            .to_string()
    })?;

    let target_cwd = if cwd.trim().is_empty() {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .to_string_lossy()
            .into_owned()
    } else {
        cwd
    };

    state
        .0
        .create_session(&runtime, &target_cwd, session_id)
        .await
}

#[tauri::command]
pub async fn hermes_session_send(
    state: State<'_, HermesRuntimeState>,
    session_id: String,
    text: String,
) -> Result<String, String> {
    state.0.send_prompt(&session_id, &text).await
}

#[tauri::command]
pub async fn hermes_session_cancel(
    state: State<'_, HermesRuntimeState>,
    session_id: String,
) -> Result<(), String> {
    state.0.cancel_session(&session_id).await
}

#[tauri::command]
pub async fn hermes_session_list(
    state: State<'_, HermesRuntimeState>,
) -> Result<Vec<HermesSessionSummary>, String> {
    Ok(state.0.list_sessions().await)
}

#[tauri::command]
pub async fn hermes_session_close(
    state: State<'_, HermesRuntimeState>,
    session_id: String,
) -> Result<(), String> {
    state.0.close_session(&session_id).await
}

#[tauri::command]
pub async fn hermes_permission_respond(
    state: State<'_, HermesRuntimeState>,
    session_id: String,
    request_id: String,
    decision: PermissionDecision,
) -> Result<(), String> {
    state
        .0
        .respond_permission(&session_id, &request_id, decision)
        .await
}

#[tauri::command]
pub async fn hermes_config_get(app: AppHandle) -> Result<HermesConfigView, String> {
    let (_, _, app_data_dir) = resolve_app_paths(&app);
    let hermes_home = resolve_hermes_home(&app_data_dir);
    load_hermes_config(&hermes_home)
}

#[tauri::command]
pub async fn hermes_config_save(
    app: AppHandle,
    patch: HermesConfigPatch,
) -> Result<HermesConfigView, String> {
    let (_, _, app_data_dir) = resolve_app_paths(&app);
    let hermes_home = resolve_hermes_home(&app_data_dir);
    save_hermes_config(&hermes_home, &patch)
}

#[tauri::command]
pub async fn hermes_extensions_list(app: AppHandle) -> Result<HermesExtensionsOverview, String> {
    let (_, _, app_data_dir) = resolve_app_paths(&app);
    let hermes_home = resolve_hermes_home(&app_data_dir);
    list_hermes_extensions(&hermes_home)
}
