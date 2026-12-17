//! Agent Harness v3 Tauri & Web commands:
//! - Persistent stdio MCP session pool inspection & reset (`mcp_pool_status`, `mcp_pool_reset`)
//! - MCP JSON-RPC 2.0 `resources` and `prompts` protocol (`mcp_list_resources`, `mcp_read_resource`, `mcp_list_prompts`, `mcp_get_prompt`)
//! - Bounded background process inspection & termination (`bg_process_list`, `bg_process_status`, `bg_process_kill`)

use crate::ai_core::bg_process::{
    global_bg_manager, BgProcessStatusView, BgProcessSummary,
};
use crate::ai_core::mcp_pool::{
    global_mcp_pool, mcp_get_prompt_rpc, mcp_list_prompts_rpc, mcp_list_resources_rpc,
    mcp_read_resource_rpc, McpPoolSessionInfo, McpPromptDef, McpPromptGetResult, McpResourceDef,
    McpResourceReadResult,
};
use std::collections::HashMap;
use std::path::Path;

#[tauri::command]
pub async fn mcp_pool_status() -> Result<Vec<McpPoolSessionInfo>, String> {
    Ok(global_mcp_pool().list_sessions().await)
}

#[tauri::command]
pub async fn mcp_pool_reset(session_key: Option<String>) -> Result<usize, String> {
    if let Some(key) = session_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Ok(usize::from(global_mcp_pool().reset_session(key).await))
    } else {
        Ok(global_mcp_pool().reset_all().await)
    }
}

#[tauri::command]
pub async fn mcp_list_resources(
    transport: String,
    server_id: Option<String>,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    env: Option<HashMap<String, String>>,
) -> Result<Vec<McpResourceDef>, String> {
    mcp_list_resources_rpc(
        &transport,
        server_id.as_deref(),
        command.as_deref(),
        &args.unwrap_or_default(),
        url.as_deref(),
        &env.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
pub async fn mcp_read_resource(
    transport: String,
    server_id: Option<String>,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    env: Option<HashMap<String, String>>,
    uri: String,
) -> Result<McpResourceReadResult, String> {
    mcp_read_resource_rpc(
        &transport,
        server_id.as_deref(),
        command.as_deref(),
        &args.unwrap_or_default(),
        url.as_deref(),
        &env.unwrap_or_default(),
        &uri,
    )
    .await
}

#[tauri::command]
pub async fn mcp_list_prompts(
    transport: String,
    server_id: Option<String>,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    env: Option<HashMap<String, String>>,
) -> Result<Vec<McpPromptDef>, String> {
    mcp_list_prompts_rpc(
        &transport,
        server_id.as_deref(),
        command.as_deref(),
        &args.unwrap_or_default(),
        url.as_deref(),
        &env.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
pub async fn mcp_get_prompt(
    transport: String,
    server_id: Option<String>,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    env: Option<HashMap<String, String>>,
    name: String,
    arguments_json: Option<String>,
) -> Result<McpPromptGetResult, String> {
    mcp_get_prompt_rpc(
        &transport,
        server_id.as_deref(),
        command.as_deref(),
        &args.unwrap_or_default(),
        url.as_deref(),
        &env.unwrap_or_default(),
        &name,
        arguments_json.as_deref(),
    )
    .await
}

#[tauri::command]
pub fn bg_process_list() -> Result<Vec<BgProcessSummary>, String> {
    Ok(global_bg_manager().list_processes())
}

#[tauri::command]
pub async fn bg_process_status(
    task_id: String,
    tail_lines: Option<usize>,
    project_dir: Option<String>,
) -> Result<BgProcessStatusView, String> {
    let root_opt = project_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new);
    global_bg_manager()
        .bg_status(&task_id, tail_lines, root_opt)
        .await
}

#[tauri::command]
pub async fn bg_process_kill(task_id: String) -> Result<BgProcessSummary, String> {
    global_bg_manager().bg_kill(&task_id).await
}
