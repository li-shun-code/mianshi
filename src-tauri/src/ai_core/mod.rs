//! Unified AI Core sub-modules:
//! - `sampling`: Model-family x mode temperature routing and reasoning-model OMIT_TEMPERATURE guard.
//! - `prompts`: Mode-aware 3-tier system prompt assembly (stable -> context -> volatile).
//! - `approval`: Real-time tool approval state, permission policy matrix, hardline safety blocklist, env sanitization.
//! - `workspace_tools`: Hermes-style workspace exec/patch/write tools with strict directory sandbox and loop breaker.
//! - `cli_session_pool`: Persistent local CLI session pool for Claude Code (`stream-json`) and Codex (`app-server`/`exec resume`).
//! - `pty_ssh`: Zero-argv `SSH_ASKPASS` password auth and true POSIX PTY interactive terminal manager.

pub mod approval;
pub mod bg_process;
pub mod cli_session_pool;
pub mod codex_app_server;
pub mod hooks;
pub mod mcp_pool;
pub mod memory_fs;
pub mod output_offload;
pub mod project_rules;
pub mod prompts;
pub mod pty_ssh;
pub mod runner;
pub mod sampling;
pub mod settings_policy;
pub mod skills_runtime;
#[cfg(test)]
pub mod sse;
pub mod subagent;
pub mod web_search;
pub mod workspace_tools;

pub mod task_core;
