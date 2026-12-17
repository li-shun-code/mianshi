use crate::ai_core::approval::{ToolApprovalDecision, ToolApprovalRequest, ToolApprovalState};
use crate::ai_core::prompts::{build_workspace_system_prompt, WorkspacePromptParams};
use crate::ai_engine::{
    self, ChatMessage, LocalCliStatus, ProviderTestResult, RuntimeProvider, ToolApprovalCallback,
};
use crate::crypto::CryptoService;
use crate::db::{DbPathState, DbState};
use crate::project_scanner::{self, ProjectScanSummary};
use crate::rag::{self, RagHit};
use crate::updater::{self, UpdateCheckResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::watch;

pub struct CryptoState(pub CryptoService);

#[derive(Default)]
struct StreamRegistry {
    running: HashMap<String, watch::Sender<bool>>,
    // Only unique task keys may be stopped before their invoke reaches the backend.
    pending_cancels: HashMap<String, std::time::Instant>,
}

#[derive(Clone, Default)]
pub struct ActiveStreamsState(Arc<Mutex<StreamRegistry>>);

pub(crate) struct StreamSlotGuard {
    map: Arc<Mutex<StreamRegistry>>,
    key: String,
    owner: watch::Sender<bool>,
}

impl Drop for StreamSlotGuard {
    fn drop(&mut self) {
        if let Ok(mut state) = self.map.lock() {
            if state.running.get(&self.key).is_some_and(|tx| tx.same_channel(&self.owner)) {
                state.running.remove(&self.key);
            }
        }
    }
}

impl ActiveStreamsState {
    pub(crate) fn cancel(&self, key: &str) -> Result<bool, String> {
        let mut state = self.0.lock().map_err(|_| "流任务锁异常".to_string())?;
        if let Some(tx) = state.running.get(key) {
            return Ok(tx.send(true).is_ok());
        }
        if key.len() <= 512 && (key.starts_with("local-check:") ||
            (key.starts_with("project-chat:") && key.contains(":run:"))) {
            state.pending_cancels.retain(|_, t| t.elapsed().as_secs() < 30);
            if state.pending_cancels.len() < 256 {
                state.pending_cancels.insert(key.to_owned(), std::time::Instant::now());
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub(crate) fn register_stream(
    streams: &ActiveStreamsState,
    key: impl Into<String>,
) -> (StreamSlotGuard, watch::Receiver<bool>) {
    let key = key.into();
    let (tx, rx) = watch::channel(false);
    if let Ok(mut state) = streams.0.lock() {
        if let Some(prev) = state.running.insert(key.clone(), tx.clone()) {
            let _ = prev.send(true);
        }
        if state.pending_cancels.remove(&key).is_some_and(|t| t.elapsed().as_secs() < 30) {
            let _ = tx.send(true);
        }
    } else {
        let _ = tx.send(true);
    }
    (StreamSlotGuard { map: Arc::clone(&streams.0), key, owner: tx }, rx)
}

pub(crate) fn register_local_check(
    streams: &ActiveStreamsState,
    key: String,
) -> Result<(StreamSlotGuard, watch::Receiver<bool>), String> {
    let (tx, rx) = watch::channel(false);
    let mut state = streams.0.lock().map_err(|_| "流任务锁异常".to_string())?;
    if state.running.contains_key(&key) {
        return Err("该任务正在执行，未重复启动".to_string());
    }
    if state.pending_cancels.remove(&key).is_some_and(|t| t.elapsed().as_secs() < 30) {
        let _ = tx.send(true);
    }
    state.running.insert(key.clone(), tx.clone());
    Ok((StreamSlotGuard { map: Arc::clone(&streams.0), key, owner: tx }, rx))
}

#[cfg(test)]
mod stream_tests {
    use super::*;
    #[test]
    fn checks_never_replace_an_active_task_with_same_id() {
        let streams = ActiveStreamsState::default();
        let key = "local-check:repeated";
        let (_guard, read) = register_local_check(&streams, key.into()).unwrap();
        assert!(register_local_check(&streams, key.into()).is_err());
        assert!(!*read.borrow());
        assert!(streams.cancel(key).unwrap());
        assert!(*read.borrow());
    }
    #[test]
    fn cancellation_is_scoped_survives_slot_replacement_and_never_poisons_next_turn() {
        let state = ActiveStreamsState::default();
        let key = "project-chat:A:run:1";
        assert!(state.cancel(key).unwrap());
        let (old, old_rx) = register_stream(&state, key);
        assert!(*old_rx.borrow());
        let (_current, rx) = register_stream(&state, key);
        let (_other, other_rx) = register_stream(&state, "project-chat:B:run:2");
        drop(old);
        assert!(!*rx.borrow());
        assert!(state.cancel(key).unwrap());
        assert!(*rx.borrow());
        assert!(!*other_rx.borrow());
        assert!(!state.cancel("resume-chat").unwrap());
    }
}

pub(crate) fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}


pub mod browser_im;
pub mod git_review;
pub mod git_workspace;
pub mod harness_v2;
pub mod harness_v3;
pub mod hermes_chat;
pub mod interview;
pub mod interviewers;
pub mod knowledge;
pub mod mcp_skills;
pub mod project_check;
pub mod project_targets;
pub mod providers;
pub mod resume;
pub mod ssh;
pub mod system_web;
pub mod workspace_chat;

pub use browser_im::*;
pub use git_review::*;
pub use git_workspace::*;
pub use harness_v2::*;
pub use harness_v3::*;
pub use hermes_chat::*;
pub use interview::*;
pub use interviewers::*;
pub use knowledge::*;
pub use mcp_skills::*;
pub use project_check::*;
pub use project_targets::*;
pub use providers::*;
pub use resume::*;
pub use ssh::*;
pub use system_web::*;
pub use workspace_chat::*;
