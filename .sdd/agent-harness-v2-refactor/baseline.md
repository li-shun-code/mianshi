# Legacy Quantitative Baseline — agent-harness-v2-refactor

> Generated on `2026-12-16` from `/Users/ls/code/mianshi` (`main` branch).
> **Parity Rule**: Every existing item below is `KEEP` (1:1 functional parity mandatory unless explicitly changed via `DEC-*`).

## 1. Repository Scale Baseline
| Dimension | Baseline Count | Status |
| --- | --- | --- |
| Frontend `.ts` / `.vue` files (`src/`) | 71 files (32,530 lines) | KEEP |
| Rust `.rs` files (`src-tauri/src/`) | 16 files (16,241 lines) | KEEP |
| Tauri `#[tauri::command]` endpoints | 97 commands | KEEP (100% preserved) |
| Web Access HTTP routes (`web_server.rs`) | 93 routes | KEEP (100% preserved + new commands added) |
| Existing SDD test files (`tests/sdd-*.test.mjs`) | 30 files (129 passing Node tests, excl. Seatbelt-blocked homepage smoke) | KEEP (0 regressions) |

## 2. Five Target Monoliths to Modularize (All `KEEP` 1:1 Parity)
| File | Baseline Lines | Internal Inventory | Refactor Target |
| --- | --- | --- | --- |
| `src-tauri/src/commands.rs` | 6,701 | 97 `#[tauri::command]` functions across 8 domains (AI providers, Knowledge/RAG, Interview, Resume/Office, Workspace Chat/Rules/SDD, Quiz, Git/Mention, SSH/MCP/Browser/IM) | `src-tauri/src/commands/` folder (`mod.rs` facade + domain submodules), preserving every public `commands::<fn>` symbol |
| `src-tauri/src/ai_engine.rs` | 3,689 | SSE accumulator & streaming, OpenAI/Anthropic/Gemini providers, tool schema, read-only/write/web_search tools, subagent loop, loop breaker | Extract `ai_core/{sse,web_search,hooks,skills_runtime,memory_fs,subagent,settings_policy}.rs`; `ai_engine.rs` reduced to clean loop orchestrator |
| `src/views/AssistantWorkspaceView.vue` | 3,447 | Top header bar (mode/SDD/rules/tools), message list (Markdown/PlanModeCard/office blueprints/pending actions/checkpoint actions), composer (mode/perm/thinking/token meter/slash/mentions/images), right doc canvas (tree/editor/learning outline), 10+ drawers/modals | Extract `src/components/workspace/{WorkspaceHeaderBar,WorkspaceMessageList,WorkspaceComposer,WorkspaceRightCanvas}.vue` + `src/composables/useWorkspaceAgentFeatures.ts` |
| `src/views/ResumeView.vue` | 2,611 | 56 functions, 5 dialogs (`写一条项目亮点`, `新建简历`, `预览简历`, `历史对话`, `从项目库导入项目经历`), version history, AI refine chat, Markdown/PDF export | Extract `src/components/resume/{ResumePreviewDialog,ResumeImportModal,ResumeAiChatPanel}.vue` + composable helpers |
| `src/components/SshManagerModal.vue` | 1,618 | 31 functions, 2 dialogs (main modal + add/edit host form), host list & `~/.ssh/config` scan, interactive terminal with cwd/history, remote file browser & upload, 1-click deploy | Extract `src/components/ssh/{SshHostFormDialog,SshTerminalPane,SshFileBrowserPane}.vue` |

## 3. Complete 97 `#[tauri::command]` Parity Checklist (All `KEEP`)
1. **Streams / Approvals / Providers (10)**: `cancel_ai_stream`, `respond_tool_approval`, `detect_local_ai_clis`, `list_ai_providers`, `save_ai_provider`, `activate_ai_provider`, `delete_ai_provider`, `test_ai_provider`, `fetch_ai_provider_models`, `switch_active_provider_model`
2. **Interviewers & Interviews (12)**: `list_interviewers`, `save_interviewer`, `delete_interviewer`, `start_interview`, `generate_interview_opening`, `get_interview_session`, `send_interview_message`, `retry_last_interview_reply`, `delete_interview_session`, `finish_interview`, `list_interview_history`, `get_interview_report`
3. **Knowledge Base & RAG (12)**: `list_knowledge_folders`, `list_knowledge_docs`, `get_knowledge_overview`, `create_knowledge_folder`, `sync_project_doc_to_knowledge`, `delete_knowledge_folder`, `clear_knowledge_base`, `import_knowledge_files`, `import_knowledge_directory`, `delete_knowledge_doc`, `get_doc_chunks`, `search_knowledge_rag`
4. **Resumes, Office & Files (12)**: `list_resumes`, `create_resume`, `save_resume_version`, `rollback_resume_version`, `delete_resume`, `ai_generate_resume`, `ai_optimize_resume`, `read_local_text_file`, `save_text_file`, `save_binary_file`, `extract_resume_attachment_text`, `parse_office_document`
5. **App / Updater / Web Server (9)**: `get_app_version`, `check_github_update`, `download_and_install_update`, `open_external_url`, `start_web_server`, `stop_web_server`, `get_web_server_status`, `sync_web_kv_get`, `sync_web_kv_set`
6. **Project Scan, Workspace Chat, Rules & SDD (10)**: `scan_local_project`, `ai_scan_project_directory`, `analyze_project_architecture`, `ai_scan_project_item`, `resume_chat_refine`, `read_project_rule_files`, `read_project_sdd_state`, `init_project_sdd_constitution`, `project_chat_workspace`, `compact_project_chat`
7. **Quiz Coaching (6)**: `generate_quiz_questions`, `evaluate_quiz_answer`, `explain_quiz_followup`, `list_quiz_sessions`, `save_quiz_session`, `delete_quiz_session`
8. **Git, Worktree & Mentions (11)**: `git_workspace_status`, `git_file_diff`, `git_create_checkpoint`, `git_restore_checkpoint`, `git_list_worktrees`, `git_create_worktree`, `git_remove_worktree`, `git_commit_all`, `git_discard_file`, `list_workspace_files_for_mention`, `read_workspace_file_for_mention`
9. **MCP, Skills, SSH, Browser & IM (15)**: `scan_local_mcp_servers`, `scan_local_skills`, `probe_mcp_server`, `call_mcp_tool`, `scan_local_ssh_hosts`, `test_ssh_host`, `run_ssh_command`, `deploy_project_via_ssh`, `list_ssh_dir`, `read_ssh_file`, `upload_file_via_ssh`, `browser_fetch_page`, `browser_run_automation`, `im_send_message`, `im_test_connection`
