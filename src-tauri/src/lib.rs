mod ai_engine;
mod commands;
mod crypto;
mod db;
mod project_scanner;
mod rag;
mod updater;
mod web_server;

use commands::{ActiveStreamsState, CryptoState};
use crypto::CryptoService;
use db::{DbPathState, DbState};
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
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

            app.manage(CryptoState(crypto));
            app.manage(ActiveStreamsState::default());
            app.manage(DbPathState(data_dir.join("zhimian.db")));
            app.manage(DbState(Mutex::new(conn)));
            app.manage(web_server::WebServerState::new(&data_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::cancel_ai_stream,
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
            commands::compact_project_chat,
            commands::generate_quiz_questions,
            commands::evaluate_quiz_answer,
            commands::explain_quiz_followup,
            commands::list_quiz_sessions,
            commands::save_quiz_session,
            commands::delete_quiz_session,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Zhimian AI Desktop application");
}
