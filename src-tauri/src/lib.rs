mod ai_core;
mod ai_engine;
mod commands;
mod crypto;
mod db;
mod hermes_bridge;
mod process_util;
mod project_scanner;
mod rag;
mod updater;
mod web_server;

use ai_core::approval::ToolApprovalState;
use ai_core::task_core::{init_task_store, TaskRuntime};
use commands::{ActiveStreamsState, CryptoState, HermesRuntimeState};
use crypto::CryptoService;
use db::{DbPathState, DbState};
use hermes_bridge::manager::HermesAcpManager;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(commands::ReviewRegistry::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("./data"));
            let crypto = CryptoService::init(&data_dir)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            let conn = db::init_db(&data_dir)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

            let hermes_mgr = Arc::new(HermesAcpManager::new());
            let mut hermes_rx = hermes_mgr.subscribe();
            let emit_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(envelope) = hermes_rx.recv().await {
                    let _ = emit_handle.emit("hermes://event", &envelope);
                }
            });

            init_task_store(&conn).map_err(std::io::Error::other)?;
            app.manage(HermesRuntimeState(hermes_mgr));
            app.manage(TaskRuntime::default());
            app.manage(CryptoState(crypto));
            app.manage(ActiveStreamsState::default());
            app.manage(ToolApprovalState::default());
            app.manage(ai_core::pty_ssh::SshPtyState::default());
            app.manage(DbPathState(data_dir.join("zhimian.db")));
            app.manage(DbState(Mutex::new(conn)));
            app.manage(web_server::WebServerState::new(&data_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::hermes_runtime_status,
            commands::hermes_session_create,
            commands::hermes_session_send,
            commands::hermes_session_cancel,
            commands::hermes_session_list,
            commands::hermes_session_close,
            commands::hermes_permission_respond,
            commands::hermes_config_get,
            commands::hermes_config_save,
            commands::hermes_extensions_list,
            commands::cancel_ai_stream,
            commands::run_project_check,
            commands::project_test_targets,
            commands::project_agent_targets,
            commands::get_workspace_task_receipt,
            commands::respond_tool_approval,
            commands::detect_local_ai_clis,
            commands::list_ai_providers,
            commands::save_ai_provider,
            commands::activate_ai_provider,
            commands::switch_active_provider_model,
            commands::fetch_ai_provider_models,
            commands::delete_ai_provider,
            commands::test_ai_provider,
            commands::list_interviewers,
            commands::save_interviewer,
            commands::delete_interviewer,
            commands::get_knowledge_overview,
            commands::list_knowledge_folders,
            commands::list_knowledge_docs,
            commands::create_knowledge_folder,
            commands::sync_project_doc_to_knowledge,
            commands::scan_local_mcp_servers,
            commands::scan_local_skills,
            commands::scan_local_ssh_hosts,
            commands::test_ssh_host,
            commands::run_ssh_command,
            commands::deploy_project_via_ssh,
            commands::git_review_index,
            commands::git_review_patch,
            commands::git_workspace_status,
            commands::git_file_diff,
            commands::git_create_checkpoint,
            commands::git_list_worktrees,
            commands::git_create_worktree,
            commands::git_remove_worktree,
            commands::git_commit_all,
            commands::git_discard_file,
            commands::list_workspace_files_for_mention,
            commands::read_workspace_file_for_mention,
            commands::probe_mcp_server,
            commands::call_mcp_tool,
            commands::list_ssh_dir,
            commands::read_ssh_file,
            commands::upload_file_via_ssh,
            commands::browser_fetch_page,
            commands::browser_run_automation,
            commands::im_send_message,
            commands::im_test_connection,
            commands::delete_knowledge_folder,
            commands::clear_knowledge_base,
            commands::import_knowledge_files,
            commands::import_knowledge_directory,
            commands::delete_knowledge_doc,
            commands::get_doc_chunks,
            commands::search_knowledge_rag,
            commands::start_interview,
            commands::generate_interview_opening,
            commands::get_interview_session,
            commands::send_interview_message,
            commands::retry_last_interview_reply,
            commands::finish_interview,
            commands::list_interview_history,
            commands::get_interview_report,
            commands::delete_interview_session,
            commands::list_resumes,
            commands::create_resume,
            commands::save_resume_version,
            commands::rollback_resume_version,
            commands::delete_resume,
            commands::ai_generate_resume,
            commands::ai_optimize_resume,
            commands::read_local_text_file,
            commands::save_text_file,
            commands::save_binary_file,
            commands::parse_office_document,
            commands::get_app_version,
            commands::check_github_update,
            commands::download_and_install_update,
            commands::open_external_url,
            commands::start_web_server,
            commands::stop_web_server,
            commands::get_web_server_status,
            commands::sync_web_kv_get,
            commands::sync_web_kv_set,
            commands::scan_local_project,
            commands::ai_scan_project_directory,
            commands::ai_scan_project_item,
            commands::extract_resume_attachment_text,
            commands::analyze_project_architecture,
            commands::resume_chat_refine,
            commands::project_chat_workspace,
            commands::read_project_rule_files,
            commands::read_project_sdd_state,
            commands::init_project_sdd_constitution,
            commands::compact_project_chat,
            commands::generate_quiz_questions,
            commands::evaluate_quiz_answer,
            commands::explain_quiz_followup,
            commands::list_quiz_sessions,
            commands::save_quiz_session,
            commands::delete_quiz_session,
            commands::list_runtime_skills,
            commands::load_runtime_skill,
            commands::read_project_memory,
            commands::write_project_memory,
            commands::read_project_settings_and_hooks,
            commands::save_project_settings_and_hooks,
            commands::mcp_pool_status,
            commands::mcp_pool_reset,
            commands::mcp_list_resources,
            commands::mcp_read_resource,
            commands::mcp_list_prompts,
            commands::mcp_get_prompt,
            commands::bg_process_list,
            commands::bg_process_status,
            commands::bg_process_kill,
            commands::reset_cli_session,
            commands::list_cli_sessions,
            commands::ssh_pty_open,
            commands::ssh_pty_write,
            commands::ssh_pty_resize,
            commands::ssh_pty_close,
            commands::synthesize_interview_tts,
            commands::browser_detect_chrome,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ls-agent");
}
