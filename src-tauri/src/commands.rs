use crate::ai_engine::{
    self, ChatMessage, LocalCliStatus, ProviderTestResult, RuntimeProvider,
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

#[derive(Clone, Default)]
pub struct ActiveStreamsState(pub Arc<Mutex<HashMap<String, watch::Sender<bool>>>>);

struct StreamSlotGuard {
    map: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
    key: String,
}

impl Drop for StreamSlotGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.map.lock() {
            guard.remove(&self.key);
        }
    }
}

fn register_stream(
    streams: &ActiveStreamsState,
    key: impl Into<String>,
) -> (StreamSlotGuard, watch::Receiver<bool>) {
    let key = key.into();
    let (tx, rx) = watch::channel(false);
    if let Ok(mut guard) = streams.0.lock() {
        if let Some(prev) = guard.insert(key.clone(), tx) {
            let _ = prev.send(true);
        }
    }
    (
        StreamSlotGuard {
            map: Arc::clone(&streams.0),
            key,
        },
        rx,
    )
}

#[tauri::command]
pub fn cancel_ai_stream(
    streams: State<'_, ActiveStreamsState>,
    stream_key: String,
) -> Result<bool, String> {
    let mut guard = streams.0.lock().map_err(|_| "流任务锁异常".to_string())?;
    if let Some(tx) = guard.remove(&stream_key) {
        let _ = tx.send(true);
        return Ok(true);
    }
    Ok(false)
}

fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

// ============================================================
// 1. AI 引擎配置与本地 CLI 探测（加密存储 + 热切换）
// ============================================================

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderView {
    pub id: i64,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    pub api_key_masked: String,
    pub model_name: String,
    pub cli_command: String,
    pub cli_args: String,
    pub working_dir: String,
    pub timeout_seconds: u64,
    pub active: bool,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAiProviderReq {
    pub id: Option<i64>,
    pub name: String,
    pub provider_type: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model_name: Option<String>,
    pub cli_command: Option<String>,
    pub cli_args: Option<String>,
    pub working_dir: Option<String>,
    pub timeout_seconds: Option<u64>,
    pub active: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestAiProviderReq {
    pub id: Option<i64>,
    pub provider_type: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub model_name: Option<String>,
    pub cli_command: Option<String>,
    pub cli_args: Option<String>,
    pub working_dir: Option<String>,
    pub timeout_seconds: Option<u64>,
}

pub(crate) fn load_active_runtime_provider(
    db: &DbState,
    crypto: &CryptoState,
) -> Result<RuntimeProvider, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let row = conn
        .query_row(
            "SELECT id, name, provider_type, base_url, api_key_encrypted, model_name, cli_command, cli_args, working_dir, timeout_seconds
             FROM ai_provider WHERE is_active = 1 ORDER BY id DESC LIMIT 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, i64>(9)?,
                ))
            },
        )
        .optional()
        .map_err(|e| format!("查询启用模型失败: {e}"))?;

    let Some(r) = row else {
        return Err("尚未启用任何 AI 引擎，请先前往「AI 引擎配置」接入自定义模型或 Claude Code / Codex / Pi 本地 AI。".to_string());
    };

    let decrypted_key = if r.4.is_empty() {
        String::new()
    } else {
        crypto.0.decrypt(&r.4)?
    };

    Ok(RuntimeProvider {
        id: Some(r.0),
        name: r.1,
        provider_type: r.2,
        base_url: r.3,
        api_key: decrypted_key,
        model_name: r.5,
        cli_command: r.6,
        cli_args: r.7,
        working_dir: r.8,
        timeout_seconds: r.9.max(15) as u64,
    })
}

#[tauri::command]
pub async fn detect_local_ai_clis() -> Result<Vec<LocalCliStatus>, String> {
    Ok(ai_engine::detect_local_clis().await)
}

#[tauri::command]
pub fn list_ai_providers(db: State<DbState>) -> Result<Vec<AiProviderView>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, provider_type, base_url, api_key_masked, model_name, cli_command, cli_args, working_dir, timeout_seconds, is_active, updated_at
             FROM ai_provider ORDER BY is_active DESC, id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(AiProviderView {
                id: r.get(0)?,
                name: r.get(1)?,
                provider_type: r.get(2)?,
                base_url: r.get(3)?,
                api_key_masked: r.get(4)?,
                model_name: r.get(5)?,
                cli_command: r.get(6)?,
                cli_args: r.get(7)?,
                working_dir: r.get(8)?,
                timeout_seconds: r.get::<_, i64>(9)?.max(15) as u64,
                active: r.get::<_, i64>(10)? == 1,
                updated_at: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

#[tauri::command]
pub fn save_ai_provider(
    db: State<DbState>,
    crypto: State<CryptoState>,
    req: SaveAiProviderReq,
) -> Result<AiProviderView, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let ptype = req.provider_type.trim().to_string();
    let name = if req.name.trim().is_empty() {
        ptype.clone()
    } else {
        req.name.trim().to_string()
    };
    let base_url = req.base_url.unwrap_or_default().trim().trim_end_matches('/').to_string();
    let model_name = req.model_name.unwrap_or_default().trim().to_string();
    let cli_command = req.cli_command.unwrap_or_default().trim().to_string();
    let cli_args = req.cli_args.unwrap_or_default().trim().to_string();
    let working_dir = req.working_dir.unwrap_or_default().trim().to_string();
    let timeout = req.timeout_seconds.unwrap_or(120).clamp(15, 600) as i64;
    let activate = req.active.unwrap_or(false);

    if ptype == "openai_api" && (base_url.is_empty() || model_name.is_empty()) {
        return Err("自定义 API 模式必须填写 Base URL 和模型名称".to_string());
    }
    if activate {
        conn.execute("UPDATE ai_provider SET is_active = 0", [])
            .map_err(|e| e.to_string())?;
    }

    let saved_id = if let Some(id) = req.id {
        let existing_keys: (String, String, i64) = conn
            .query_row(
                "SELECT api_key_encrypted, api_key_masked, is_active FROM ai_provider WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| format!("未找到配置 #{id}"))?;

        let raw_key = req.api_key.unwrap_or_default();
        let (enc_key, mask_key) = if !raw_key.trim().is_empty() {
            (
                crypto.0.encrypt(raw_key.trim())?,
                CryptoService::mask_secret(raw_key.trim()),
            )
        } else {
            (existing_keys.0, existing_keys.1)
        };
        let next_active = if activate { 1 } else { existing_keys.2 };

        conn.execute(
            "UPDATE ai_provider
             SET name=?1, provider_type=?2, base_url=?3, api_key_encrypted=?4, api_key_masked=?5,
                 model_name=?6, cli_command=?7, cli_args=?8, working_dir=?9, timeout_seconds=?10,
                 is_active=?11, updated_at=?12
             WHERE id=?13",
            params![
                name, ptype, base_url, enc_key, mask_key, model_name, cli_command, cli_args,
                working_dir, timeout, next_active, now, id
            ],
        )
        .map_err(|e| e.to_string())?;
        id
    } else {
        let raw_key = req.api_key.unwrap_or_default();
        if ptype == "openai_api" && raw_key.trim().is_empty() {
            return Err("新建自定义 API 配置必须填写 API Key".to_string());
        }
        let (enc_key, mask_key) = if raw_key.trim().is_empty() {
            (String::new(), "本地免密".to_string())
        } else {
            (
                crypto.0.encrypt(raw_key.trim())?,
                CryptoService::mask_secret(raw_key.trim()),
            )
        };
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM ai_provider", [], |r| r.get(0))
            .unwrap_or(0);
        let should_active = if activate || count == 0 { 1 } else { 0 };
        conn.execute(
            "INSERT INTO ai_provider (name, provider_type, base_url, api_key_encrypted, api_key_masked, model_name, cli_command, cli_args, working_dir, timeout_seconds, is_active, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                name, ptype, base_url, enc_key, mask_key, model_name, cli_command, cli_args,
                working_dir, timeout, should_active, now, now
            ],
        )
        .map_err(|e| e.to_string())?;
        conn.last_insert_rowid()
    };

    conn.query_row(
        "SELECT id, name, provider_type, base_url, api_key_masked, model_name, cli_command, cli_args, working_dir, timeout_seconds, is_active, updated_at
         FROM ai_provider WHERE id = ?1",
        params![saved_id],
        |r| {
            Ok(AiProviderView {
                id: r.get(0)?,
                name: r.get(1)?,
                provider_type: r.get(2)?,
                base_url: r.get(3)?,
                api_key_masked: r.get(4)?,
                model_name: r.get(5)?,
                cli_command: r.get(6)?,
                cli_args: r.get(7)?,
                working_dir: r.get(8)?,
                timeout_seconds: r.get::<_, i64>(9)?.max(15) as u64,
                active: r.get::<_, i64>(10)? == 1,
                updated_at: r.get(11)?,
            })
        },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn activate_ai_provider(db: State<DbState>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("UPDATE ai_provider SET is_active = 0", [])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE ai_provider SET is_active = 1, updated_at = ?1 WHERE id = ?2",
        params![now_str(), id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_ai_provider(db: State<DbState>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let was_active: i64 = conn
        .query_row(
            "SELECT is_active FROM ai_provider WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    conn.execute("DELETE FROM ai_provider WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if was_active == 1 {
        let _ = conn.execute(
            "UPDATE ai_provider SET is_active = 1 WHERE id = (SELECT id FROM ai_provider ORDER BY id DESC LIMIT 1)",
            [],
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn test_ai_provider(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    req: TestAiProviderReq,
) -> Result<ProviderTestResult, String> {
    let runtime = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let mut ptype = req.provider_type.unwrap_or_else(|| "openai_api".to_string());
        let mut base_url = req.base_url.unwrap_or_default();
        let mut api_key = req.api_key.unwrap_or_default();
        let mut model_name = req.model_name.unwrap_or_default();
        let mut cli_command = req.cli_command.unwrap_or_default();
        let mut cli_args = req.cli_args.unwrap_or_default();
        let mut working_dir = req.working_dir.unwrap_or_default();
        let mut timeout = req.timeout_seconds.unwrap_or(45);

        if let Some(id) = req.id {
            if let Ok(saved) = conn.query_row(
                "SELECT provider_type, base_url, api_key_encrypted, model_name, cli_command, cli_args, working_dir, timeout_seconds FROM ai_provider WHERE id = ?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)?,
                    ))
                },
            ) {
                if ptype.is_empty() { ptype = saved.0; }
                if base_url.is_empty() { base_url = saved.1; }
                if api_key.is_empty() && !saved.2.is_empty() {
                    api_key = crypto.0.decrypt(&saved.2)?;
                }
                if model_name.is_empty() { model_name = saved.3; }
                if cli_command.is_empty() { cli_command = saved.4; }
                if cli_args.is_empty() { cli_args = saved.5; }
                if working_dir.is_empty() { working_dir = saved.6; }
                timeout = saved.7.clamp(15, 90) as u64;
            }
        }

        RuntimeProvider {
            id: req.id,
            name: "测试连接".to_string(),
            provider_type: ptype,
            base_url,
            api_key,
            model_name,
            cli_command,
            cli_args,
            working_dir,
            timeout_seconds: timeout,
        }
    };

    Ok(ai_engine::test_provider(&runtime).await)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchAiModelsReq {
    pub id: Option<i64>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub timeout_seconds: Option<u64>,
}

#[tauri::command]
pub async fn fetch_ai_provider_models(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    req: FetchAiModelsReq,
) -> Result<Vec<String>, String> {
    let (base_url, api_key, timeout) = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let mut base_url = req.base_url.unwrap_or_default().trim().to_string();
        let mut api_key = req.api_key.unwrap_or_default().trim().to_string();
        let mut timeout = req.timeout_seconds.unwrap_or(20);

        if let Some(id) = req.id {
            if let Ok((saved_base, saved_enc, saved_timeout)) = conn.query_row(
                "SELECT base_url, api_key_encrypted, timeout_seconds FROM ai_provider WHERE id = ?1",
                params![id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
            ) {
                if base_url.is_empty() {
                    base_url = saved_base;
                }
                if api_key.is_empty() && !saved_enc.is_empty() {
                    api_key = crypto.0.decrypt(&saved_enc)?;
                }
                timeout = saved_timeout.clamp(10, 45) as u64;
            }
        }
        (base_url, api_key, timeout)
    };

    ai_engine::fetch_openai_models(&base_url, &api_key, timeout).await
}

#[tauri::command]
pub fn switch_active_provider_model(
    db: State<DbState>,
    id: i64,
    model_name: Option<String>,
) -> Result<AiProviderView, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    conn.execute("UPDATE ai_provider SET is_active = 0", [])
        .map_err(|e| e.to_string())?;

    if let Some(m) = model_name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        conn.execute(
            "UPDATE ai_provider SET is_active = 1, model_name = ?1, updated_at = ?2 WHERE id = ?3",
            params![m, now, id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE ai_provider SET is_active = 1, updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )
        .map_err(|e| e.to_string())?;
    }

    conn.query_row(
        "SELECT id, name, provider_type, base_url, api_key_masked, model_name, cli_command, cli_args, working_dir, timeout_seconds, is_active, updated_at
         FROM ai_provider WHERE id = ?1",
        params![id],
        |r| {
            Ok(AiProviderView {
                id: r.get(0)?,
                name: r.get(1)?,
                provider_type: r.get(2)?,
                base_url: r.get(3)?,
                api_key_masked: r.get(4)?,
                model_name: r.get(5)?,
                cli_command: r.get(6)?,
                cli_args: r.get(7)?,
                working_dir: r.get(8)?,
                timeout_seconds: r.get::<_, i64>(9)?.max(15) as u64,
                active: r.get::<_, i64>(10)? == 1,
                updated_at: r.get(11)?,
            })
        },
    )
    .map_err(|_| format!("未找到配置 #{id}"))
}

// ============================================================
// 2. 多面试官管理
// ============================================================

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterviewerView {
    pub id: i64,
    pub name: String,
    pub role_title: String,
    pub difficulty: String,
    pub avatar_emoji: String,
    pub system_prompt: String,
    pub dimensions: Vec<String>,
    pub max_rounds: i64,
    pub tts_voice: String,
    pub tts_rate: String,
    pub bound_folder_ids: Vec<i64>,
    pub bound_doc_ids: Vec<i64>,
    pub resolved_doc_count: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInterviewerReq {
    pub id: Option<i64>,
    pub name: String,
    pub role_title: String,
    pub difficulty: String,
    pub avatar_emoji: String,
    pub system_prompt: String,
    pub dimensions: Vec<String>,
    pub max_rounds: i64,
    pub tts_voice: String,
    pub tts_rate: String,
    pub bound_folder_ids: Vec<i64>,
    pub bound_doc_ids: Vec<i64>,
}

#[tauri::command]
pub fn list_interviewers(db: State<DbState>) -> Result<Vec<InterviewerView>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    query_interviewers(&conn)
}

fn query_interviewers(conn: &rusqlite::Connection) -> Result<Vec<InterviewerView>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, role_title, difficulty, avatar_emoji, system_prompt, dimensions_json, max_rounds, tts_voice, tts_rate
             FROM interviewer ORDER BY id ASC",
        )
        .map_err(|e| e.to_string())?;

    let raw_rows: Vec<(i64, String, String, String, String, String, String, i64, String, String)> =
        stmt.query_map([], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    let mut list = Vec::new();
    for r in raw_rows {
        let mut bound_folder_ids = Vec::new();
        let mut bound_doc_ids = Vec::new();
        if let Ok(mut rel_stmt) = conn.prepare(
            "SELECT target_type, target_id FROM interviewer_knowledge_rel WHERE interviewer_id = ?1",
        ) {
            if let Ok(rel_rows) = rel_stmt.query_map(params![r.0], |rr| {
                Ok((rr.get::<_, String>(0)?, rr.get::<_, i64>(1)?))
            }) {
                for (t, tid) in rel_rows.flatten() {
                    if t == "FOLDER" {
                        bound_folder_ids.push(tid);
                    } else if t == "DOC" {
                        bound_doc_ids.push(tid);
                    }
                }
            }
        }
        let resolved_doc_count = rag::resolve_interviewer_doc_ids(&conn, r.0).len();
        let dims: Vec<String> = serde_json::from_str(&r.6).unwrap_or_default();
        list.push(InterviewerView {
            id: r.0,
            name: r.1,
            role_title: r.2,
            difficulty: r.3,
            avatar_emoji: r.4,
            system_prompt: r.5,
            dimensions: dims,
            max_rounds: r.7,
            tts_voice: r.8,
            tts_rate: r.9,
            bound_folder_ids,
            bound_doc_ids,
            resolved_doc_count,
        });
    }
    Ok(list)
}

#[tauri::command]
pub fn save_interviewer(db: State<DbState>, req: SaveInterviewerReq) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let dims_json = serde_json::to_string(&req.dimensions).unwrap_or_else(|_| "[]".to_string());

    let id = if let Some(existing_id) = req.id {
        conn.execute(
            "UPDATE interviewer SET name=?1, role_title=?2, difficulty=?3, avatar_emoji=?4, system_prompt=?5, dimensions_json=?6, max_rounds=?7, tts_voice=?8, tts_rate=?9, updated_at=?10 WHERE id=?11",
            params![
                req.name.trim(), req.role_title.trim(), req.difficulty, req.avatar_emoji,
                req.system_prompt.trim(), dims_json, req.max_rounds.clamp(4, 20),
                req.tts_voice, req.tts_rate, now, existing_id
            ],
        )
        .map_err(|e| e.to_string())?;
        existing_id
    } else {
        conn.execute(
            "INSERT INTO interviewer (name, role_title, difficulty, avatar_emoji, system_prompt, dimensions_json, max_rounds, tts_voice, tts_rate, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                req.name.trim(), req.role_title.trim(), req.difficulty, req.avatar_emoji,
                req.system_prompt.trim(), dims_json, req.max_rounds.clamp(4, 20),
                req.tts_voice, req.tts_rate, now, now
            ],
        )
        .map_err(|e| e.to_string())?;
        conn.last_insert_rowid()
    };

    conn.execute(
        "DELETE FROM interviewer_knowledge_rel WHERE interviewer_id = ?1",
        params![id],
    )
    .map_err(|e| e.to_string())?;

    for fid in req.bound_folder_ids {
        conn.execute(
            "INSERT INTO interviewer_knowledge_rel (interviewer_id, target_type, target_id) VALUES (?1, 'FOLDER', ?2)",
            params![id, fid],
        )
        .map_err(|e| e.to_string())?;
    }
    for did in req.bound_doc_ids {
        conn.execute(
            "INSERT INTO interviewer_knowledge_rel (interviewer_id, target_type, target_id) VALUES (?1, 'DOC', ?2)",
            params![id, did],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(id)
}

#[tauri::command]
pub fn delete_interviewer(db: State<DbState>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("DELETE FROM interviewer WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ============================================================
// 3. 树形资料库与无向量 FTS5 RAG
// ============================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderItem {
    pub id: i64,
    pub parent_id: i64,
    pub name: String,
    pub full_path: String,
    pub doc_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocItem {
    pub id: i64,
    pub folder_id: i64,
    pub file_name: String,
    pub relative_path: String,
    pub file_type: String,
    pub file_size: i64,
    pub chunk_count: i64,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeOverview {
    pub folders: Vec<FolderItem>,
    pub docs: Vec<DocItem>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeFolderSummary {
    pub folders: Vec<FolderItem>,
    pub total_docs: i64,
    pub total_chunks: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedDocsResult {
    pub items: Vec<DocItem>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportProgressPayload {
    current: usize,
    total: usize,
    file_name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChunkItem {
    pub id: i64,
    pub chunk_index: i64,
    pub heading_path: String,
    pub content: String,
}

fn open_bg_connection(db_path: &std::path::Path) -> Result<Connection, String> {
    let conn = Connection::open(db_path).map_err(|e| format!("打开后台数据库连接失败: {e}"))?;
    let _ = conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA temp_store = MEMORY; PRAGMA busy_timeout = 10000; PRAGMA foreign_keys = ON;",
    );
    Ok(conn)
}

#[tauri::command]
pub fn list_knowledge_folders(db: State<DbState>) -> Result<KnowledgeFolderSummary, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut fstmt = conn
        .prepare(
            "SELECT f.id, f.parent_id, f.name, f.full_path, COUNT(d.id) AS doc_count
             FROM knowledge_folder f
             LEFT JOIN knowledge_doc d ON d.folder_id = f.id
             GROUP BY f.id
             ORDER BY f.full_path ASC",
        )
        .map_err(|e| e.to_string())?;
    let folders = fstmt
        .query_map([], |r| {
            Ok(FolderItem {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                name: r.get(2)?,
                full_path: r.get(3)?,
                doc_count: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    let (total_docs, total_chunks): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(chunk_count), 0) FROM knowledge_doc",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0));

    Ok(KnowledgeFolderSummary {
        folders,
        total_docs,
        total_chunks,
    })
}

#[tauri::command]
pub fn list_knowledge_docs(
    db: State<DbState>,
    folder_id: i64,
    keyword: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
) -> Result<PagedDocsResult, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let page_num = page.unwrap_or(1).max(1);
    let size = page_size.unwrap_or(30).clamp(1, 100);
    let offset = (page_num - 1) * size;
    let kw = keyword.unwrap_or_default().trim().to_string();
    let like_kw = format!("%{kw}%");

    let (total, items) = if folder_id > 0 && !kw.is_empty() {
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM knowledge_doc WHERE folder_id = ?1 AND (file_name LIKE ?2 OR relative_path LIKE ?2)",
                params![folder_id, like_kw],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut stmt = conn
            .prepare(
                "SELECT id, folder_id, file_name, relative_path, file_type, file_size, chunk_count, created_at
                 FROM knowledge_doc
                 WHERE folder_id = ?1 AND (file_name LIKE ?2 OR relative_path LIKE ?2)
                 ORDER BY id DESC LIMIT ?3 OFFSET ?4",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![folder_id, like_kw, size, offset], |r| {
                Ok(DocItem {
                    id: r.get(0)?, folder_id: r.get(1)?, file_name: r.get(2)?,
                    relative_path: r.get(3)?, file_type: r.get(4)?, file_size: r.get(5)?,
                    chunk_count: r.get(6)?, created_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        (total, rows)
    } else if folder_id > 0 {
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM knowledge_doc WHERE folder_id = ?1",
                params![folder_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut stmt = conn
            .prepare(
                "SELECT id, folder_id, file_name, relative_path, file_type, file_size, chunk_count, created_at
                 FROM knowledge_doc WHERE folder_id = ?1 ORDER BY id DESC LIMIT ?2 OFFSET ?3",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![folder_id, size, offset], |r| {
                Ok(DocItem {
                    id: r.get(0)?, folder_id: r.get(1)?, file_name: r.get(2)?,
                    relative_path: r.get(3)?, file_type: r.get(4)?, file_size: r.get(5)?,
                    chunk_count: r.get(6)?, created_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        (total, rows)
    } else if !kw.is_empty() {
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM knowledge_doc WHERE file_name LIKE ?1 OR relative_path LIKE ?1",
                params![like_kw],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut stmt = conn
            .prepare(
                "SELECT id, folder_id, file_name, relative_path, file_type, file_size, chunk_count, created_at
                 FROM knowledge_doc WHERE file_name LIKE ?1 OR relative_path LIKE ?1
                 ORDER BY id DESC LIMIT ?2 OFFSET ?3",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![like_kw, size, offset], |r| {
                Ok(DocItem {
                    id: r.get(0)?, folder_id: r.get(1)?, file_name: r.get(2)?,
                    relative_path: r.get(3)?, file_type: r.get(4)?, file_size: r.get(5)?,
                    chunk_count: r.get(6)?, created_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        (total, rows)
    } else {
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM knowledge_doc", [], |r| r.get(0))
            .unwrap_or(0);
        let mut stmt = conn
            .prepare(
                "SELECT id, folder_id, file_name, relative_path, file_type, file_size, chunk_count, created_at
                 FROM knowledge_doc ORDER BY id DESC LIMIT ?1 OFFSET ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![size, offset], |r| {
                Ok(DocItem {
                    id: r.get(0)?, folder_id: r.get(1)?, file_name: r.get(2)?,
                    relative_path: r.get(3)?, file_type: r.get(4)?, file_size: r.get(5)?,
                    chunk_count: r.get(6)?, created_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        (total, rows)
    };

    Ok(PagedDocsResult { items, total })
}

#[tauri::command]
pub fn get_knowledge_overview(db: State<DbState>) -> Result<KnowledgeOverview, String> {
    // 限制最多返回最近 100 篇文档，防止海量文档一次性序列化卡死前端
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut fstmt = conn
        .prepare(
            "SELECT f.id, f.parent_id, f.name, f.full_path, COUNT(d.id) AS doc_count
             FROM knowledge_folder f
             LEFT JOIN knowledge_doc d ON d.folder_id = f.id
             GROUP BY f.id
             ORDER BY f.full_path ASC",
        )
        .map_err(|e| e.to_string())?;
    let folders = fstmt
        .query_map([], |r| {
            Ok(FolderItem {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                name: r.get(2)?,
                full_path: r.get(3)?,
                doc_count: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    let mut dstmt = conn
        .prepare(
            "SELECT id, folder_id, file_name, relative_path, file_type, file_size, chunk_count, created_at
             FROM knowledge_doc ORDER BY id DESC LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let docs = dstmt
        .query_map([], |r| {
            Ok(DocItem {
                id: r.get(0)?,
                folder_id: r.get(1)?,
                file_name: r.get(2)?,
                relative_path: r.get(3)?,
                file_type: r.get(4)?,
                file_size: r.get(5)?,
                chunk_count: r.get(6)?,
                created_at: r.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    Ok(KnowledgeOverview { folders, docs })
}

#[tauri::command]
pub fn create_knowledge_folder(db: State<DbState>, parent_id: i64, name: String) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let clean = name.trim();
    if clean.is_empty() {
        return Err("文件夹名称不能为空".to_string());
    }
    rag::ensure_folder_path(&conn, parent_id, &[clean])
}

#[tauri::command]
pub fn sync_project_doc_to_knowledge(
    db: State<DbState>,
    project_name: String,
    doc_title: String,
    content: String,
) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let clean_project = project_name.trim();
    let clean_title = doc_title.trim();
    if clean_project.is_empty() || clean_title.is_empty() || content.trim().is_empty() {
        return Err("项目名称、文档标题与内容均不能为空".to_string());
    }

    let folder_id = rag::ensure_folder_path(&conn, 0, &["项目知识库", clean_project])?;
    let file_name = if clean_title.to_ascii_lowercase().ends_with(".md") {
        clean_title.to_string()
    } else {
        format!("{clean_title}.md")
    };
    let relative_path = format!("项目知识库/{clean_project}/{file_name}");

    // 同名文档幂等更新：先清理旧索引再重新入库
    let existing_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM knowledge_doc WHERE folder_id = ?1 AND file_name = ?2",
            params![folder_id, file_name],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(old_id) = existing_id {
        conn.execute("DELETE FROM knowledge_fts WHERE doc_id = ?1", params![old_id])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM knowledge_doc WHERE id = ?1", params![old_id])
            .map_err(|e| e.to_string())?;
    }

    rag::ingest_text_doc(&conn, folder_id, &file_name, &relative_path, "md", &content)
}

#[tauri::command]
pub async fn delete_knowledge_folder(
    db_path: State<'_, DbPathState>,
    folder_id: i64,
) -> Result<(), String> {
    let path = db_path.0.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = open_bg_connection(&path)?;
        let ids = rag::collect_descendant_folder_ids(&conn, folder_id);
        if ids.is_empty() {
            return Ok(());
        }
        let id_csv = ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute(
            &format!("DELETE FROM knowledge_fts WHERE doc_id IN (SELECT id FROM knowledge_doc WHERE folder_id IN ({id_csv}))"),
            [],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            &format!("DELETE FROM knowledge_doc WHERE folder_id IN ({id_csv})"),
            [],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            &format!("DELETE FROM knowledge_folder WHERE id IN ({id_csv})"),
            [],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| format!("后台删除目录任务异常: {e}"))?
}

#[tauri::command]
pub async fn clear_knowledge_base(db_path: State<'_, DbPathState>) -> Result<(), String> {
    let path = db_path.0.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = open_bg_connection(&path)?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM knowledge_fts", []).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM knowledge_chunk", []).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM knowledge_doc", []).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM knowledge_folder", []).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM interviewer_knowledge_rel", []).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| format!("后台清空资料库异常: {e}"))?
}

#[tauri::command]
pub async fn import_knowledge_files(
    app: AppHandle,
    db_path: State<'_, DbPathState>,
    folder_id: i64,
    paths: Vec<String>,
) -> Result<usize, String> {
    let path = db_path.0.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = open_bg_connection(&path)?;
        rag::import_local_files_batch(&mut conn, folder_id, &paths, |current, total, file_name| {
            let _ = app.emit(
                "knowledge-import-progress",
                ImportProgressPayload {
                    current,
                    total,
                    file_name: file_name.to_string(),
                },
            );
        })
    })
    .await
    .map_err(|e| format!("后台导入任务异常: {e}"))?
}

#[tauri::command]
pub async fn import_knowledge_directory(
    app: AppHandle,
    db_path: State<'_, DbPathState>,
    folder_id: i64,
    dir_path: String,
) -> Result<usize, String> {
    let path = db_path.0.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = open_bg_connection(&path)?;
        rag::import_local_directory(&mut conn, folder_id, &dir_path, |current, total, file_name| {
            let _ = app.emit(
                "knowledge-import-progress",
                ImportProgressPayload {
                    current,
                    total,
                    file_name: file_name.to_string(),
                },
            );
        })
    })
    .await
    .map_err(|e| format!("后台整目录导入任务异常: {e}"))?
}

#[tauri::command]
pub fn delete_knowledge_doc(db: State<DbState>, doc_id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("DELETE FROM knowledge_fts WHERE doc_id = ?1", params![doc_id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM knowledge_doc WHERE id = ?1", params![doc_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_doc_chunks(db: State<DbState>, doc_id: i64) -> Result<Vec<ChunkItem>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, chunk_index, heading_path, content FROM knowledge_chunk WHERE doc_id = ?1 ORDER BY chunk_index ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![doc_id], |r| {
            Ok(ChunkItem {
                id: r.get(0)?,
                chunk_index: r.get(1)?,
                heading_path: r.get(2)?,
                content: r.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

#[tauri::command]
pub fn search_knowledge_rag(
    db: State<DbState>,
    query: String,
    folder_id: Option<i64>,
    top_k: Option<usize>,
) -> Result<Vec<RagHit>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let allowed: Option<Vec<i64>> = if let Some(fid) = folder_id.filter(|&v| v > 0) {
        let fids = rag::collect_descendant_folder_ids(&conn, fid);
        let mut doc_ids = Vec::new();
        for f in fids {
            if let Ok(mut stmt) = conn.prepare("SELECT id FROM knowledge_doc WHERE folder_id = ?1") {
                if let Ok(rows) = stmt.query_map(params![f], |r| r.get::<_, i64>(0)) {
                    doc_ids.extend(rows.flatten());
                }
            }
        }
        Some(doc_ids)
    } else {
        None
    };

    rag::search_fts(&conn, &query, allowed.as_deref(), top_k.unwrap_or(5))
}

// ============================================================
// 4. 面试 Agent 状态机、流式对话与复盘报告
// ============================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub id: i64,
    pub role: String,
    pub stage: String,
    pub content: String,
    pub citations: Vec<RagHit>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InterviewSessionDetail {
    pub session_id: i64,
    pub interviewer: InterviewerView,
    pub candidate_name: String,
    pub resume_text: String,
    pub current_stage: String,
    pub round_count: i64,
    pub status: String,
    pub messages: Vec<MessageView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StreamEventPayload {
    session_id: i64,
    delta: String,
}

fn next_stage(round: i64, max_rounds: i64) -> &'static str {
    if round <= 1 {
        "PROJECT_DEEP_DIVE"
    } else if round <= (max_rounds / 2).max(3) {
        "TECH_FOUNDATION"
    } else if round < max_rounds - 1 {
        "SCENARIO_DESIGN"
    } else if round < max_rounds {
        "CANDIDATE_QA"
    } else {
        "FINISHED"
    }
}

#[tauri::command]
pub async fn start_interview(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    interviewer_id: i64,
    candidate_name: String,
    resume_text: String,
) -> Result<i64, String> {
    // 校验已配置并启用 AI 引擎，再毫秒级建档进入面试间，开场白改为页面内异步流式输出
    let _ = load_active_runtime_provider(&db, &crypto)?;
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM interviewer WHERE id = ?1",
            params![interviewer_id],
            |_| Ok(true),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .unwrap_or(false);
    if !exists {
        return Err("未找到指定面试官".to_string());
    }
    let cname = if candidate_name.trim().is_empty() {
        "候选人".to_string()
    } else {
        candidate_name.trim().to_string()
    };

    let now = now_str();
    conn.execute(
        "INSERT INTO interview_session (interviewer_id, candidate_name, resume_text, current_stage, round_count, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'OPENING', 0, 'IN_PROGRESS', ?4, ?5)",
        params![interviewer_id, cname, resume_text, now, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub async fn generate_interview_opening(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    session_id: i64,
) -> Result<String, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let (existing_opening, iname, irole, iprompt, candidate, resume_text) = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT content FROM interview_message WHERE session_id = ?1 ORDER BY id ASC LIMIT 1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let (interviewer_id, cname, rtext): (i64, String, String) = conn
            .query_row(
                "SELECT interviewer_id, candidate_name, resume_text FROM interview_session WHERE id = ?1",
                params![session_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| "未找到该面试会话".to_string())?;

        let (iname, irole, iprompt): (String, String, String) = conn
            .query_row(
                "SELECT name, role_title, system_prompt FROM interviewer WHERE id = ?1",
                params![interviewer_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| "未找到指定面试官".to_string())?;

        (existing, iname, irole, iprompt, cname, rtext)
    };

    if let Some(content) = existing_opening {
        return Ok(content);
    }

    let sys = format!(
        "{iprompt}\n你是 {iname}（{irole}）。现在面试刚开始（开场破冰阶段），请用自然专业的一句话向候选人「{candidate}」打招呼，并结合其简历背景提出第一个开场问题（不超过120字）。"
    );
    let user_ctx = if resume_text.trim().is_empty() {
        "候选人未提供简历，请直接请候选人做简短自我介绍并分享最拿手的一个项目。".to_string()
    } else {
        format!(
            "候选人简历摘要如下：\n{}",
            resume_text.chars().take(1800).collect::<String>()
        )
    };

    let (_guard, cancel_rx) = register_stream(&streams, format!("interview:{session_id}"));
    let sid = session_id;
    let app_clone = app.clone();
    let opening = ai_engine::stream_chat_with_cancel(
        &provider,
        &[
            ChatMessage { role: "system".to_string(), content: sys },
            ChatMessage { role: "user".to_string(), content: user_ctx },
        ],
        0.7,
        Some(cancel_rx),
        move |delta| {
            let _ = app_clone.emit(
                "interview-stream",
                StreamEventPayload {
                    session_id: sid,
                    delta: delta.to_string(),
                },
            );
        },
    )
    .await?;

    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    conn.execute(
        "INSERT INTO interview_message (session_id, role, stage, content, citations_json, created_at)
         VALUES (?1, 'ASSISTANT', 'OPENING', ?2, '[]', ?3)",
        params![session_id, opening.trim(), now],
    )
    .map_err(|e| e.to_string())?;

    Ok(opening.trim().to_string())
}

#[tauri::command]
pub fn get_interview_session(
    db: State<DbState>,
    session_id: i64,
) -> Result<InterviewSessionDetail, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let interviewers = query_interviewers(&conn)?;

    let (interviewer_id, candidate_name, resume_text, current_stage, round_count, status): (
        i64, String, String, String, i64, String,
    ) = conn
        .query_row(
            "SELECT interviewer_id, candidate_name, resume_text, current_stage, round_count, status FROM interview_session WHERE id = ?1",
            params![session_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .map_err(|_| "未找到该面试会话".to_string())?;

    let interviewer = interviewers
        .into_iter()
        .find(|i| i.id == interviewer_id)
        .ok_or_else(|| "对应面试官已被删除".to_string())?;

    let mut stmt = conn
        .prepare("SELECT id, role, stage, content, citations_json, created_at FROM interview_message WHERE session_id = ?1 ORDER BY id ASC")
        .map_err(|e| e.to_string())?;
    let messages = stmt
        .query_map(params![session_id], |r| {
            let cjson: String = r.get(4)?;
            let citations: Vec<RagHit> = serde_json::from_str(&cjson).unwrap_or_default();
            Ok(MessageView {
                id: r.get(0)?,
                role: r.get(1)?,
                stage: r.get(2)?,
                content: r.get(3)?,
                citations,
                created_at: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    Ok(InterviewSessionDetail {
        session_id,
        interviewer,
        candidate_name,
        resume_text,
        current_stage,
        round_count,
        status,
        messages,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurnResult {
    pub reply: String,
    pub stage: String,
    pub round_count: i64,
    pub finished: bool,
    pub citations: Vec<RagHit>,
}

async fn run_interview_turn_reply(
    app: &AppHandle,
    db: &State<'_, DbState>,
    streams: &State<'_, ActiveStreamsState>,
    provider: &RuntimeProvider,
    session_id: i64,
    new_user_content: Option<&str>,
) -> Result<ChatTurnResult, String> {
    let (stage, next_round, max_rounds, citations, messages_for_llm) = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let (interviewer_id, resume_text, round_count): (i64, String, i64) = conn
            .query_row(
                "SELECT interviewer_id, resume_text, round_count FROM interview_session WHERE id = ?1",
                params![session_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| "面试会话不存在".to_string())?;

        let (iname, irole, iprompt, max_rounds): (String, String, String, i64) = conn
            .query_row(
                "SELECT name, role_title, system_prompt, max_rounds FROM interviewer WHERE id = ?1",
                params![interviewer_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(|_| "面试官不存在".to_string())?;

        let (next_round, query_text) = if let Some(uc) = new_user_content {
            let nr = round_count + 1;
            let st = next_stage(nr, max_rounds).to_string();
            let now = now_str();
            conn.execute(
                "INSERT INTO interview_message (session_id, role, stage, content, citations_json, created_at)
                 VALUES (?1, 'USER', ?2, ?3, '[]', ?4)",
                params![session_id, st, uc.trim(), now],
            )
            .map_err(|e| e.to_string())?;
            (nr, uc.trim().to_string())
        } else {
            let last_user: String = conn
                .query_row(
                    "SELECT content FROM interview_message WHERE session_id = ?1 AND role = 'USER' ORDER BY id DESC LIMIT 1",
                    params![session_id],
                    |r| r.get(0),
                )
                .unwrap_or_default();
            let user_turns: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM interview_message WHERE session_id = ?1 AND role = 'USER'",
                    params![session_id],
                    |r| r.get(0),
                )
                .unwrap_or(round_count.max(1));
            (user_turns.max(1), last_user)
        };

        let stage = next_stage(next_round, max_rounds).to_string();
        let allowed_docs = rag::resolve_interviewer_doc_ids(&conn, interviewer_id);
        let citations = if allowed_docs.is_empty() || query_text.is_empty() {
            Vec::new()
        } else {
            rag::search_fts(&conn, &query_text, Some(&allowed_docs), 3).unwrap_or_default()
        };

        let mut rag_block = String::new();
        if !citations.is_empty() {
            rag_block.push_str("\n\n【参考资料库依据（请优先依据以下要点追问或验证，不要编造）】\n");
            for (i, hit) in citations.iter().enumerate() {
                rag_block.push_str(&format!(
                    "[{}] {}\n{}\n",
                    i + 1,
                    hit.heading_path,
                    hit.content.chars().take(450).collect::<String>()
                ));
            }
        }

        let sys_prompt = format!(
            "{iprompt}\n你是 {iname}（{irole}）。当前为第 {next_round}/{max_rounds} 轮，阶段：{stage}。\n规则：1) 先用1-2句话精准点评候选人刚才的回答；2) 提出下一个聚焦的技术追问或场景题（一次只问一个核心问题）；3) 严禁编造资料中不存在的结论。{rag_block}\n候选人简历参考：{}",
            resume_text.chars().take(1200).collect::<String>()
        );

        let mut msgs = vec![ChatMessage {
            role: "system".to_string(),
            content: sys_prompt,
        }];

        let mut mstmt = conn
            .prepare("SELECT role, content FROM interview_message WHERE session_id = ?1 ORDER BY id DESC LIMIT 12")
            .map_err(|e| e.to_string())?;
        let mut recent: Vec<(String, String)> = mstmt
            .query_map(params![session_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        recent.reverse();
        for (role, content) in recent {
            msgs.push(ChatMessage {
                role: if role == "USER" { "user" } else { "assistant" }.to_string(),
                content,
            });
        }

        (stage, next_round, max_rounds, citations, msgs)
    };

    let (_guard, cancel_rx) = register_stream(streams, format!("interview:{session_id}"));
    let sid = session_id;
    let app_clone = app.clone();
    let reply = ai_engine::stream_chat_with_cancel(
        provider,
        &messages_for_llm,
        0.7,
        Some(cancel_rx),
        move |delta| {
            let _ = app_clone.emit(
                "interview-stream",
                StreamEventPayload {
                    session_id: sid,
                    delta: delta.to_string(),
                },
            );
        },
    )
    .await?;

    let finished = next_round >= max_rounds || stage == "FINISHED";
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let citations_json = serde_json::to_string(&citations).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "INSERT INTO interview_message (session_id, role, stage, content, citations_json, created_at)
         VALUES (?1, 'ASSISTANT', ?2, ?3, ?4, ?5)",
        params![session_id, stage, reply.trim(), citations_json, now],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "UPDATE interview_session SET current_stage = ?1, round_count = ?2, updated_at = ?3 WHERE id = ?4",
        params![stage, next_round, now, session_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(ChatTurnResult {
        reply,
        stage,
        round_count: next_round,
        finished,
        citations,
    })
}

#[tauri::command]
pub async fn send_interview_message(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    session_id: i64,
    user_content: String,
) -> Result<ChatTurnResult, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    run_interview_turn_reply(&app, &db, &streams, &provider, session_id, Some(&user_content)).await
}

#[tauri::command]
pub async fn retry_last_interview_reply(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    session_id: i64,
) -> Result<ChatTurnResult, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let has_user_msg = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let last_msg: Option<(i64, String)> = conn
            .query_row(
                "SELECT id, role FROM interview_message WHERE session_id = ?1 ORDER BY id DESC LIMIT 1",
                params![session_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some((mid, role)) = last_msg {
            if role == "ASSISTANT" {
                conn.execute("DELETE FROM interview_message WHERE id = ?1", params![mid])
                    .map_err(|e| e.to_string())?;
            }
        }
        let user_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM interview_message WHERE session_id = ?1 AND role = 'USER'",
                params![session_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        user_cnt > 0
    };

    if !has_user_msg {
        let opening = generate_interview_opening(app, db, crypto, streams, session_id).await?;
        return Ok(ChatTurnResult {
            reply: opening,
            stage: "OPENING".to_string(),
            round_count: 0,
            finished: false,
            citations: Vec::new(),
        });
    }

    run_interview_turn_reply(&app, &db, &streams, &provider, session_id, None).await
}

#[tauri::command]
pub fn delete_interview_session(db: State<DbState>, session_id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("DELETE FROM interview_session WHERE id = ?1", params![session_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InterviewReportView {
    pub session_id: i64,
    pub overall_score: i64,
    pub recommendation: String,
    pub report_markdown: String,
    pub created_at: String,
}

#[tauri::command]
pub async fn finish_interview(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    session_id: i64,
) -> Result<InterviewReportView, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let transcript = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let mut stmt = conn
            .prepare("SELECT role, content FROM interview_message WHERE session_id = ?1 ORDER BY id ASC")
            .map_err(|e| e.to_string())?;
        let lines: Vec<String> = stmt
            .query_map(params![session_id], |r| {
                let role: String = r.get(0)?;
                let content: String = r.get(1)?;
                Ok(format!("{}: {}", if role == "USER" { "候选人" } else { "面试官" }, content))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();
        lines.join("\n\n")
    };

    let prompt = format!(
        "请根据以下模拟面试完整对话生成一份结构化复盘报告。请在第一行严格按格式输出：`SCORE: <0-100整数> | REC: <强烈推荐/建议录用/待定观察/暂不建议>`，从第二行开始输出详细的 Markdown 复盘报告（包含：综合评价、核心亮点、主要薄弱点、逐题复盘与提升建议）。\n\n面试记录：\n{}",
        transcript.chars().take(6000).collect::<String>()
    );

    let raw = ai_engine::chat_complete(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是一位严谨客观的资深技术面试评估官。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.3,
    )
    .await?;

    let mut score = 76i64;
    let mut rec = "建议进一步评估".to_string();
    let mut markdown = raw.trim().to_string();

    if let Some(first_line) = raw.lines().next() {
        if first_line.to_uppercase().contains("SCORE:") {
            for part in first_line.split('|') {
                let p = part.trim();
                if let Some(s) = p.strip_prefix("SCORE:").or_else(|| p.strip_prefix("score:")) {
                    if let Ok(v) = s.trim().parse::<i64>() {
                        score = v.clamp(0, 100);
                    }
                } else if let Some(r) = p.strip_prefix("REC:").or_else(|| p.strip_prefix("rec:")) {
                    if !r.trim().is_empty() {
                        rec = r.trim().to_string();
                    }
                }
            }
            markdown = raw.lines().skip(1).collect::<Vec<_>>().join("\n").trim().to_string();
        }
    }

    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    conn.execute(
        "UPDATE interview_session SET status = 'FINISHED', current_stage = 'FINISHED', updated_at = ?1 WHERE id = ?2",
        params![now, session_id],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT OR REPLACE INTO interview_report (session_id, overall_score, recommendation, dimension_scores_json, report_markdown, created_at)
         VALUES (?1, ?2, ?3, '[]', ?4, ?5)",
        params![session_id, score, rec, markdown, now],
    )
    .map_err(|e| e.to_string())?;

    Ok(InterviewReportView {
        session_id,
        overall_score: score,
        recommendation: rec,
        report_markdown: markdown,
        created_at: now,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub session_id: i64,
    pub interviewer_name: String,
    pub interviewer_emoji: String,
    pub candidate_name: String,
    pub status: String,
    pub current_stage: String,
    pub round_count: i64,
    pub overall_score: Option<i64>,
    pub recommendation: Option<String>,
    pub created_at: String,
}

#[tauri::command]
pub fn list_interview_history(db: State<DbState>) -> Result<Vec<HistoryItem>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT s.id, COALESCE(i.name, '已删除面试官'), COALESCE(i.avatar_emoji, '🤖'),
                    s.candidate_name, s.status, s.current_stage, s.round_count,
                    r.overall_score, r.recommendation, s.created_at
             FROM interview_session s
             LEFT JOIN interviewer i ON i.id = s.interviewer_id
             LEFT JOIN interview_report r ON r.session_id = s.id
             ORDER BY s.id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(HistoryItem {
                session_id: r.get(0)?,
                interviewer_name: r.get(1)?,
                interviewer_emoji: r.get(2)?,
                candidate_name: r.get(3)?,
                status: r.get(4)?,
                current_stage: r.get(5)?,
                round_count: r.get(6)?,
                overall_score: r.get(7)?,
                recommendation: r.get(8)?,
                created_at: r.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

#[tauri::command]
pub fn get_interview_report(
    db: State<DbState>,
    session_id: i64,
) -> Result<Option<InterviewReportView>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.query_row(
        "SELECT session_id, overall_score, recommendation, report_markdown, created_at FROM interview_report WHERE session_id = ?1",
        params![session_id],
        |r| {
            Ok(InterviewReportView {
                session_id: r.get(0)?,
                overall_score: r.get(1)?,
                recommendation: r.get(2)?,
                report_markdown: r.get(3)?,
                created_at: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}

// ============================================================
// 5. 简历工坊（结构化编辑、AI STAR 生成、AI 诊断、版本快照）
// ============================================================

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeVersionItem {
    pub id: i64,
    pub resume_id: i64,
    pub version_no: i64,
    pub version_tag: String,
    pub source_type: String,
    pub template_code: String,
    pub theme_color: String,
    pub change_summary: String,
    pub content_json: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeSummary {
    pub id: i64,
    pub title: String,
    pub target_role: String,
    pub target_jd: String,
    pub template_code: String,
    pub theme_color: String,
    pub current_version_id: Option<i64>,
    pub current_version_no: i64,
    pub updated_at: String,
    pub versions: Vec<ResumeVersionItem>,
}

fn default_resume_content_json() -> String {
    serde_json::json!({
        "basicInfo": {
            "name": "候选人姓名",
            "title": "高级 Java 后端开发工程师",
            "yearsOfExp": "5年经验",
            "location": "上海",
            "phone": "联系电话待填",
            "email": "电子邮箱待填",
            "website": "个人技术主页待填"
        },
        "summary": "5年高并发分布式后端架构经验，主导过千万级日活交易链路与缓存体系重构，擅长 Java 21、Spring Boot、MySQL 与 Redis 深度调优。",
        "skillGroups": [
            { "category": "后端核心", "items": ["Java 21", "Spring Boot 3", "MyBatis-Plus", "Netty", "JVM 调优"] },
            { "category": "存储与中间件", "items": ["MySQL 8 / InnoDB", "Redis Cluster", "Kafka", "SQLite FTS5"] }
        ],
        "workExperiences": [
            {
                "company": "示例科技有限公司",
                "role": "资深后端工程师",
                "period": "2022.06 - 至今",
                "highlights": [
                    "主导核心订单与库存系统高并发改造，通过多级缓存与分段锁将峰值 QPS 从 3,500 提升至 18,000，P99 延迟下降 62%。",
                    "建立 SQL 慢查询治理与索引规范，核心报表查询耗时由 4.2s 降至 180ms。"
                ]
            }
        ],
        "projectExperiences": [
            {
                "name": "高可用分布式交易与风控引擎",
                "role": "核心负责人",
                "period": "2023.03 - 2024.11",
                "techStack": "Java 21 / Spring Boot / Redis / Kafka / MySQL",
                "projectDir": "",
                "description": "面向千万级用户的实时交易路由与异步削峰平台。",
                "highlights": [
                    "设计本地缓存 + Redis + 布隆过滤器防击穿体系，大促期间缓存命中率稳定在 99.4%。",
                    "基于 Redisson 看门狗与幂等状态机解决跨服务并发扣减一致性问题，零资损上线。"
                ]
            }
        ],
        "educations": [
            { "school": "示例大学", "major": "计算机科学与技术", "degree": "本科", "period": "2017 - 2021", "honors": "校级一等奖学金" }
        ],
        "certifications": ["系统架构设计师（软考高级）"]
    })
    .to_string()
}

#[tauri::command]
pub fn list_resumes(db: State<DbState>) -> Result<Vec<ResumeSummary>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, title, target_role, target_jd, template_code, theme_color, current_version_id, current_version_no, updated_at FROM resume_doc ORDER BY id DESC")
        .map_err(|e| e.to_string())?;
    let raw: Vec<(i64, String, String, String, String, String, Option<i64>, i64, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    let mut out = Vec::new();
    for r in raw {
        let mut vstmt = conn
            .prepare("SELECT id, resume_id, version_no, version_tag, source_type, template_code, theme_color, change_summary, content_json, created_at FROM resume_version WHERE resume_id = ?1 ORDER BY version_no DESC")
            .map_err(|e| e.to_string())?;
        let versions = vstmt
            .query_map(params![r.0], |vr| {
                Ok(ResumeVersionItem {
                    id: vr.get(0)?,
                    resume_id: vr.get(1)?,
                    version_no: vr.get(2)?,
                    version_tag: vr.get(3)?,
                    source_type: vr.get(4)?,
                    template_code: vr.get(5)?,
                    theme_color: vr.get(6)?,
                    change_summary: vr.get(7)?,
                    content_json: vr.get(8)?,
                    created_at: vr.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        out.push(ResumeSummary {
            id: r.0,
            title: r.1,
            target_role: r.2,
            target_jd: r.3,
            template_code: r.4,
            theme_color: r.5,
            current_version_id: r.6,
            current_version_no: r.7,
            updated_at: r.8,
            versions,
        });
    }
    Ok(out)
}

#[tauri::command]
pub fn create_resume(
    db: State<DbState>,
    title: String,
    target_role: String,
    content_json: Option<String>,
    source_type: Option<String>,
) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let content = content_json.unwrap_or_else(default_resume_content_json);
    let src = source_type.unwrap_or_else(|| "MANUAL_SAVE".to_string());

    conn.execute(
        "INSERT INTO resume_doc (title, target_role, target_jd, template_code, theme_color, current_version_no, created_at, updated_at)
         VALUES (?1, ?2, '', 'modern-minimal', '#2563eb', 1, ?3, ?4)",
        params![title.trim(), target_role.trim(), now, now],
    )
    .map_err(|e| e.to_string())?;
    let rid = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO resume_version (resume_id, version_no, version_tag, source_type, template_code, theme_color, change_summary, content_json, created_at)
         VALUES (?1, 1, '初始版本', ?2, 'modern-minimal', '#2563eb', '创建初始简历', ?3, ?4)",
        params![rid, src, content, now],
    )
    .map_err(|e| e.to_string())?;
    let vid = conn.last_insert_rowid();

    conn.execute(
        "UPDATE resume_doc SET current_version_id = ?1 WHERE id = ?2",
        params![vid, rid],
    )
    .map_err(|e| e.to_string())?;
    Ok(rid)
}

#[tauri::command]
pub fn save_resume_version(
    db: State<DbState>,
    resume_id: i64,
    title: String,
    target_role: String,
    target_jd: String,
    template_code: String,
    theme_color: String,
    version_tag: String,
    change_summary: String,
    source_type: String,
    content_json: String,
    create_new_version: bool,
) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let (cur_vid, cur_vno): (Option<i64>, i64) = conn
        .query_row(
            "SELECT current_version_id, current_version_no FROM resume_doc WHERE id = ?1",
            params![resume_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| "简历不存在".to_string())?;

    let (next_vid, next_vno) = if create_new_version || cur_vid.is_none() {
        let vno = cur_vno + 1;
        conn.execute(
            "INSERT INTO resume_version (resume_id, version_no, version_tag, source_type, template_code, theme_color, change_summary, content_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                resume_id, vno, version_tag, source_type, template_code, theme_color,
                change_summary, content_json, now
            ],
        )
        .map_err(|e| e.to_string())?;
        (conn.last_insert_rowid(), vno)
    } else {
        let vid = cur_vid.unwrap();
        conn.execute(
            "UPDATE resume_version SET template_code=?1, theme_color=?2, content_json=?3 WHERE id=?4",
            params![template_code, theme_color, content_json, vid],
        )
        .map_err(|e| e.to_string())?;
        (vid, cur_vno)
    };

    conn.execute(
        "UPDATE resume_doc SET title=?1, target_role=?2, target_jd=?3, template_code=?4, theme_color=?5, current_version_id=?6, current_version_no=?7, updated_at=?8 WHERE id=?9",
        params![
            title, target_role, target_jd, template_code, theme_color, next_vid, next_vno, now, resume_id
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(next_vid)
}

#[tauri::command]
pub fn rollback_resume_version(
    db: State<DbState>,
    resume_id: i64,
    target_version_id: i64,
) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let (vno_old, tpl, color, content): (i64, String, String, String) = conn
        .query_row(
            "SELECT version_no, template_code, theme_color, content_json FROM resume_version WHERE id = ?1 AND resume_id = ?2",
            params![target_version_id, resume_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "目标版本不存在".to_string())?;
    let cur_vno: i64 = conn
        .query_row(
            "SELECT current_version_no FROM resume_doc WHERE id = ?1",
            params![resume_id],
            |r| r.get(0),
        )
        .unwrap_or(1);
    let next_vno = cur_vno + 1;

    conn.execute(
        "INSERT INTO resume_version (resume_id, version_no, version_tag, source_type, template_code, theme_color, change_summary, content_json, created_at)
         VALUES (?1, ?2, ?3, 'ROLLBACK', ?4, ?5, ?6, ?7, ?8)",
        params![
            resume_id,
            next_vno,
            format!("回滚自 v{vno_old}"),
            tpl,
            color,
            format!("基于历史版本 v{vno_old} 无损回滚生成"),
            content,
            now
        ],
    )
    .map_err(|e| e.to_string())?;
    let next_vid = conn.last_insert_rowid();

    conn.execute(
        "UPDATE resume_doc SET template_code=?1, theme_color=?2, current_version_id=?3, current_version_no=?4, updated_at=?5 WHERE id=?6",
        params![tpl, color, next_vid, next_vno, now, resume_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(next_vid)
}

#[tauri::command]
pub fn delete_resume(db: State<DbState>, resume_id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("DELETE FROM resume_doc WHERE id = ?1", params![resume_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn extract_json_block(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find("```json") {
        let after = &trimmed[start + 7..];
        if let Some(end) = after.find("```") {
            return after[..end].trim();
        }
    }
    if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            if end > start {
                return &trimmed[start..=end];
            }
        }
    }
    trimmed
}

#[tauri::command]
pub async fn ai_generate_resume(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    title: String,
    target_role: String,
    target_jd: String,
    raw_background: String,
) -> Result<i64, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let prompt = format!(
        "请根据候选人背景与项目工程资料按 STAR 法则生成一份专业、架构清晰、量化成果突出的结构化简历，并严格只输出一个合法 JSON 对象（不要输出任何额外说明），结构如下：
{{\"basicInfo\":{{\"name\":\"\",\"title\":\"\",\"yearsOfExp\":\"\",\"location\":\"\",\"phone\":\"\",\"email\":\"\",\"website\":\"\"}},\"summary\":\"\",\"skillGroups\":[{{\"category\":\"\",\"items\":[\"\"]}}],\"workExperiences\":[{{\"company\":\"\",\"role\":\"\",\"period\":\"\",\"highlights\":[\"\"]}}],\"projectExperiences\":[{{\"name\":\"\",\"role\":\"\",\"period\":\"\",\"techStack\":\"\",\"description\":\"\",\"highlights\":[\"\"]}}],\"educations\":[{{\"school\":\"\",\"major\":\"\",\"degree\":\"\",\"period\":\"\",\"honors\":\"\"}}],\"certifications\":[\"\"]}}

要求：
- 若下方包含「全项目代码级扫描报告」，请综合所有扫描到的模块架构、技术栈、接口能力、数据模型与核心源码机制（如并发、存储、检索、加密、流式处理、前后端分层等）进行深度提炼，禁止只复述 README 文档的片面描述。
- 对真实工程规模（文件数、代码行数、接口数、模块数）可转化为客观、不夸大的量化成果表达。

目标岗位：{target_role}
目标 JD：{target_jd}
候选人背景与工程资料：
{}",
        raw_background.chars().take(18000).collect::<String>()
    );

    let (_guard, cancel_rx) = register_stream(&streams, "resume-generate");
    let app_clone = app.clone();
    let reply = ai_engine::stream_chat_with_cancel(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是资深技术简历优化专家与系统架构师，擅长从完整代码仓库中提炼工程亮点，只输出严格合法的 JSON。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.5,
        Some(cancel_rx),
        move |delta| {
            let _ = app_clone.emit(
                "resume-generate-stream",
                TextStreamDelta {
                    delta: delta.to_string(),
                },
            );
        },
    )
    .await?;

    let json_str = extract_json_block(&reply);
    let parsed: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| format!("AI 返回的简历 JSON 格式异常，请重试: {e}"))?;

    let final_title = if title.trim().is_empty() {
        format!("{}-AI生成版", target_role.trim())
    } else {
        title.trim().to_string()
    };

    create_resume(
        db,
        final_title,
        target_role,
        Some(parsed.to_string()),
        Some("AI_GENERATE".to_string()),
    )
}

#[tauri::command]
pub async fn ai_optimize_resume(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    target_role: String,
    target_jd: String,
    content_json: String,
) -> Result<serde_json::Value, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let prompt = format!(
        "请对以下结构化简历结合目标岗位与 JD 进行深度 ATS 诊断，并给出 3-5 条具体的逐句 STAR 改写建议。严格只输出一个 JSON 对象：
{{\"diagnosisScore\":82,\"summaryComment\":\"总体点评\",\"missingKeywords\":[\"关键词1\"],\"suggestions\":[{{\"id\":\"s1\",\"section\":\"工作经历\",\"label\":\"建议标题\",\"reason\":\"优化原因\",\"before\":\"原句\",\"after\":\"STAR 量化改写后的句子\"}}]}}

目标岗位：{target_role}
目标 JD：{target_jd}
当前简历 JSON：{content_json}"
    );

    let reply = ai_engine::chat_complete(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是资深大厂面试官与简历顾问，只输出严格合法的 JSON。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.4,
    )
    .await?;

    let json_str = extract_json_block(&reply);
    serde_json::from_str(json_str)
        .map_err(|e| format!("AI 诊断结果 JSON 解析失败，请重试: {e}"))
}

#[tauri::command]
pub fn read_local_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(&path).map_err(|e| format!("读取本地文件失败: {e}"))
}

#[tauri::command]
pub fn save_text_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| format!("写入本地文件失败: {e}"))
}

#[tauri::command]
pub async fn save_binary_file(path: String, base64_data: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        use base64::Engine as _;
        let trimmed_path = path.trim();
        if trimmed_path.is_empty() {
            return Err("保存路径不能为空".to_string());
        }
        if base64_data.len() > 40 * 1024 * 1024 {
            return Err("导出文件体积超过 30MB 限制".to_string());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(base64_data.trim())
            .map_err(|e| format!("二进制内容 Base64 解码失败: {e}"))?;
        let target = std::path::Path::new(trimmed_path);
        if let Some(parent) = target.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| format!("创建目标目录失败: {e}"))?;
            }
        }
        std::fs::write(target, bytes).map_err(|e| format!("写入二进制文件失败: {e}"))
    })
    .await
    .map_err(|e| format!("后台保存二进制文件任务异常: {e}"))?
}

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

// ============================================================
// 7. 本地项目扫描、简历实时对话打磨 & 专项刷题测验
// ============================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TextStreamDelta {
    delta: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectItemScanDelta {
    key: String,
    delta: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimpleChatTurn {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatAttachmentInput {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeChatReply {
    pub reply: String,
    pub updated_resume_json: Option<String>,
}

fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
}

fn strip_html_to_text(raw: &str) -> String {
    // 剔除 <script> / <style> 块，防止样式或脚本内容污染简历文本
    let lower = raw.to_lowercase();
    let mut cleaned = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    while cursor < raw.len() {
        let rem_lower = &lower[cursor..];
        let next_script = rem_lower.find("<script");
        let next_style = rem_lower.find("<style");
        let next_block = match (next_script, next_style) {
            (Some(a), Some(b)) => Some((a.min(b), a <= b)),
            (Some(a), None) => Some((a, true)),
            (None, Some(b)) => Some((b, false)),
            (None, None) => None,
        };
        if let Some((offset, is_script)) = next_block {
            cleaned.push_str(&raw[cursor..cursor + offset]);
            let close_tag = if is_script { "</script>" } else { "</style>" };
            if let Some(close_pos) = lower[cursor + offset..].find(close_tag) {
                cursor = cursor + offset + close_pos + close_tag.len();
            } else {
                break;
            }
        } else {
            cleaned.push_str(&raw[cursor..]);
            break;
        }
    }

    let mut out = String::with_capacity(cleaned.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in cleaned.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if ch == '>' && in_tag {
            in_tag = false;
            let tag = tag_buf.trim().to_ascii_lowercase();
            let is_line_break = tag.starts_with("br")
                || tag == "/p"
                || tag == "/div"
                || tag == "/li"
                || tag == "/tr"
                || tag == "/h1"
                || tag == "/h2"
                || tag == "/h3"
                || tag == "/h4"
                || tag == "/h5"
                || tag == "/h6";
            if is_line_break && !out.ends_with('\n') {
                out.push('\n');
            } else if (tag == "/td" || tag == "/th") && !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
            continue;
        }
        if in_tag {
            if tag_buf.len() < 32 {
                tag_buf.push(ch);
            }
        } else {
            out.push(ch);
        }
    }

    let decoded = decode_xml_entities(&out);
    normalize_extracted_lines(&decoded)
}

fn extract_docx_text_from_reader<R: std::io::Read + std::io::Seek>(
    reader: R,
) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("打开 DOCX 压缩包失败: {e}"))?;
    let mut doc_xml = String::new();
    {
        let mut entry = archive
            .by_name("word/document.xml")
            .map_err(|_| "该 DOCX 文件缺少 word/document.xml 正文".to_string())?;
        std::io::Read::read_to_string(&mut entry, &mut doc_xml)
            .map_err(|e| format!("读取 DOCX 正文失败: {e}"))?;
    }

    let mut out = String::with_capacity(doc_xml.len() / 2);
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in doc_xml.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if ch == '>' && in_tag {
            in_tag = false;
            let t = tag_buf.trim();
            if t == "/w:p" || t.starts_with("w:br") || t.starts_with("w:cr") {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            } else if t == "/w:tc" || t.starts_with("w:tab") {
                if !out.ends_with([' ', '\t', '\n']) {
                    out.push(' ');
                }
            }
            continue;
        }
        if in_tag {
            if tag_buf.len() < 32 {
                tag_buf.push(ch);
            }
        } else {
            out.push(ch);
        }
    }

    let decoded = decode_xml_entities(&out);
    Ok(normalize_extracted_lines(&decoded))
}

fn normalize_extracted_lines(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut prev_empty = false;
    for line in raw.replace("\r\n", "\n").replace('\r', "\n").lines() {
        let trimmed = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if trimmed.is_empty() {
            if !prev_empty && !lines.is_empty() {
                lines.push(String::new());
            }
            prev_empty = true;
        } else {
            lines.push(trimmed);
            prev_empty = false;
        }
    }
    lines.join("\n").trim().to_string()
}

fn extract_resume_attachment_sync(path_str: &str) -> Result<String, String> {
    let trimmed = path_str.trim();
    let path = std::path::Path::new(trimmed);
    if !path.exists() || !path.is_file() {
        return Err(format!("文件不存在或无法读取: {trimmed}"));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let text = match ext.as_str() {
        "txt" | "md" | "markdown" | "json" | "csv" => {
            std::fs::read_to_string(path).map_err(|e| format!("读取文本文件失败: {e}"))?
        }
        "html" | "htm" => {
            let raw = std::fs::read_to_string(path).map_err(|e| format!("读取 HTML 文件失败: {e}"))?;
            strip_html_to_text(&raw)
        }
        "docx" => {
            let file = std::fs::File::open(path).map_err(|e| format!("打开 DOCX 文件失败: {e}"))?;
            extract_docx_text_from_reader(file)?
        }
        "pdf" => pdf_extract::extract_text(path)
            .map(|t| normalize_extracted_lines(&t))
            .map_err(|e| format!("解析 PDF 文本失败（若为纯图片扫描件建议先 OCR 或转存文本）: {e}"))?,
        other => {
            return Err(format!(
                "暂不支持 .{other} 文件，请上传 .txt、.md、.html、.docx 或 .pdf 格式"
            ))
        }
    };

    let final_text = text.trim().to_string();
    if final_text.is_empty() {
        return Err("未能从该文件中提取到有效文字内容，请确认文件非空或非纯图片扫描件".to_string());
    }
    if final_text.chars().count() > 40000 {
        Ok(format!(
            "{}\n\n[提示：原文件内容较长，已截断保留前 40,000 字]",
            final_text.chars().take(40000).collect::<String>()
        ))
    } else {
        Ok(final_text)
    }
}

#[tauri::command]
pub async fn extract_resume_attachment_text(path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || extract_resume_attachment_sync(&path))
        .await
        .map_err(|e| format!("文件解析任务异常: {e}"))?
}

const MAX_OFFICE_FILE_BYTES: u64 = 25 * 1024 * 1024;
const MAX_OFFICE_UNCOMPRESSED_BYTES: u64 = 60 * 1024 * 1024;

fn read_zip_entry_limited<R: std::io::Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    total_read: &mut u64,
) -> Result<Option<String>, String> {
    let entry = match archive.by_name(name) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(format!("读取压缩包条目 {name} 失败: {e}")),
    };
    let remaining = MAX_OFFICE_UNCOMPRESSED_BYTES.saturating_sub(*total_read);
    if remaining == 0 {
        return Err("办公文档解压后体积超过 60MB 安全上限".to_string());
    }
    let mut limited = std::io::Read::take(entry, remaining.saturating_add(1));
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut limited, &mut buf)
        .map_err(|e| format!("读取压缩包内容 {name} 失败: {e}"))?;
    *total_read = total_read.saturating_add(buf.len() as u64);
    if *total_read > MAX_OFFICE_UNCOMPRESSED_BYTES {
        return Err("办公文档解压后体积超过 60MB 安全上限".to_string());
    }
    Ok(Some(String::from_utf8_lossy(&buf).to_string()))
}

fn extract_xml_elements_text(xml: &str, tag_name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let open_prefix = format!("<{tag_name}");
    let close_tag = format!("</{tag_name}>");
    let mut cursor = 0usize;
    while cursor < xml.len() {
        let Some(rel_start) = xml[cursor..].find(&open_prefix) else {
            break;
        };
        let start = cursor + rel_start;
        let after_name = start + open_prefix.len();
        if let Some(next_ch) = xml[after_name..].chars().next() {
            if next_ch != '>' && next_ch != ' ' && next_ch != '/' && next_ch != '\t' && next_ch != '\n' {
                cursor = after_name;
                continue;
            }
        }
        let Some(rel_gt) = xml[after_name..].find('>') else {
            break;
        };
        let tag_end = after_name + rel_gt;
        if xml[..tag_end].ends_with('/') {
            cursor = tag_end + 1;
            continue;
        }
        let body_start = tag_end + 1;
        let Some(rel_close) = xml[body_start..].find(&close_tag) else {
            break;
        };
        let raw_inner = &xml[body_start..body_start + rel_close];
        out.push(decode_xml_entities(raw_inner));
        cursor = body_start + rel_close + close_tag.len();
    }
    out
}

fn extract_numeric_suffix(path: &str, prefix: &str, suffix: &str) -> Option<u32> {
    let rest = path.strip_prefix(prefix)?.strip_suffix(suffix)?;
    rest.parse::<u32>().ok()
}

fn extract_pptx_text_from_reader<R: std::io::Read + std::io::Seek>(
    reader: R,
) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("打开 PPTX 压缩包失败: {e}"))?;
    let mut slide_entries: Vec<(u32, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().to_string();
            if let Some(num) = extract_numeric_suffix(&name, "ppt/slides/slide", ".xml") {
                slide_entries.push((num, name));
            }
        }
    }
    if slide_entries.is_empty() {
        return Err("该 PPTX 文件未包含有效的幻灯片内容 (ppt/slides/slide*.xml)".to_string());
    }
    slide_entries.sort_by_key(|(num, _)| *num);

    let mut total_read = 0u64;
    let mut sections: Vec<String> = Vec::new();
    for (num, path) in slide_entries {
        let Some(xml) = read_zip_entry_limited(&mut archive, &path, &mut total_read)? else {
            continue;
        };
        let mut lines: Vec<String> = Vec::new();
        for p_block in xml.split("</a:p>") {
            let texts = extract_xml_elements_text(p_block, "a:t");
            let joined = texts.join("").trim().to_string();
            if !joined.is_empty() {
                lines.push(joined);
            }
        }
        let notes_path = format!("ppt/notesSlides/notesSlide{num}.xml");
        let mut notes_text = String::new();
        if let Ok(Some(notes_xml)) = read_zip_entry_limited(&mut archive, &notes_path, &mut total_read) {
            let n_texts = extract_xml_elements_text(&notes_xml, "a:t");
            let joined = n_texts.join(" ").trim().to_string();
            if !joined.is_empty() {
                notes_text = format!("\n> 演讲者备注: {joined}");
            }
        }
        if !lines.is_empty() || !notes_text.is_empty() {
            sections.push(format!("## Slide {num}\n{}{notes_text}", lines.join("\n")));
        }
    }
    Ok(sections.join("\n\n"))
}

fn extract_xlsx_text_from_reader<R: std::io::Read + std::io::Seek>(
    reader: R,
) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("打开 XLSX 压缩包失败: {e}"))?;
    let mut total_read = 0u64;

    let mut shared_strings: Vec<String> = Vec::new();
    if let Some(sst_xml) = read_zip_entry_limited(&mut archive, "xl/sharedStrings.xml", &mut total_read)? {
        for si_block in sst_xml.split("</si>") {
            if !si_block.contains("<si") {
                continue;
            }
            let parts = extract_xml_elements_text(si_block, "t");
            shared_strings.push(parts.join(""));
        }
    }

    let mut sheet_names: Vec<String> = Vec::new();
    if let Some(wb_xml) = read_zip_entry_limited(&mut archive, "xl/workbook.xml", &mut total_read)? {
        let mut cursor = 0usize;
        while let Some(pos) = wb_xml[cursor..].find("<sheet ") {
            let start = cursor + pos;
            let Some(end_rel) = wb_xml[start..].find('>') else {
                break;
            };
            let tag = &wb_xml[start..start + end_rel];
            if let Some(name) = extract_attr_value(tag, "name") {
                sheet_names.push(decode_xml_entities(&name));
            }
            cursor = start + end_rel + 1;
        }
    }

    let mut sheet_entries: Vec<(u32, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().to_string();
            if let Some(num) = extract_numeric_suffix(&name, "xl/worksheets/sheet", ".xml") {
                sheet_entries.push((num, name));
            }
        }
    }
    if sheet_entries.is_empty() {
        return Err("该 XLSX 文件未包含有效的工作表 (xl/worksheets/sheet*.xml)".to_string());
    }
    sheet_entries.sort_by_key(|(num, _)| *num);

    let mut sections: Vec<String> = Vec::new();
    for (idx, (num, path)) in sheet_entries.iter().enumerate() {
        let Some(xml) = read_zip_entry_limited(&mut archive, path, &mut total_read)? else {
            continue;
        };
        let sheet_title = sheet_names
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("Sheet{num}"));
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row_block in xml.split("</row>") {
            if !row_block.contains("<row") {
                continue;
            }
            let mut row_cells: Vec<String> = Vec::new();
            let mut c_cursor = 0usize;
            while let Some(c_pos) = row_block[c_cursor..].find("<c") {
                let c_start = c_cursor + c_pos;
                let after_c = c_start + 2;
                if let Some(nc) = row_block[after_c..].chars().next() {
                    if nc != '>' && nc != ' ' && nc != '/' {
                        c_cursor = after_c;
                        continue;
                    }
                }
                let Some(gt_rel) = row_block[after_c..].find('>') else {
                    break;
                };
                let open_end = after_c + gt_rel;
                let open_tag = &row_block[c_start..=open_end];
                if open_tag.ends_with("/>") {
                    row_cells.push(String::new());
                    c_cursor = open_end + 1;
                    continue;
                }
                let Some(close_rel) = row_block[open_end + 1..].find("</c>") else {
                    break;
                };
                let inner = &row_block[open_end + 1..open_end + 1 + close_rel];
                let cell_type = extract_attr_value(open_tag, "t").unwrap_or_default();
                let formula = extract_xml_elements_text(inner, "f").into_iter().next();
                let val = if cell_type == "s" {
                    extract_xml_elements_text(inner, "v")
                        .into_iter()
                        .next()
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .and_then(|i| shared_strings.get(i).cloned())
                        .unwrap_or_default()
                } else if cell_type == "inlineStr" {
                    extract_xml_elements_text(inner, "t").join("")
                } else {
                    let raw_v = extract_xml_elements_text(inner, "v")
                        .into_iter()
                        .next()
                        .unwrap_or_default();
                    if let Some(f) = formula {
                        if raw_v.is_empty() {
                            format!("={f}")
                        } else {
                            format!("{raw_v} (={f})")
                        }
                    } else {
                        raw_v
                    }
                };
                row_cells.push(val.replace('|', "\\|").replace('\n', " ").trim().to_string());
                c_cursor = open_end + 1 + close_rel + 4;
            }
            if !row_cells.is_empty() {
                rows.push(row_cells);
            }
            if rows.len() >= 200 {
                break;
            }
        }

        if rows.is_empty() {
            continue;
        }
        let col_count = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
        let mut md_lines = vec![format!("## {sheet_title}")];
        for (r_idx, r) in rows.iter().enumerate() {
            let mut padded = r.clone();
            padded.resize(col_count, String::new());
            md_lines.push(format!("| {} |", padded.join(" | ")));
            if r_idx == 0 {
                md_lines.push(format!("| {} |", vec!["---"; col_count].join(" | ")));
            }
        }
        sections.push(md_lines.join("\n"));
    }

    Ok(sections.join("\n\n"))
}

fn format_csv_as_markdown(raw: &str) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in raw.replace("\r\n", "\n").lines().take(200) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cells: Vec<String> = trimmed
            .split(',')
            .map(|c| c.trim().trim_matches('"').replace('|', "\\|"))
            .collect();
        rows.push(cells);
    }
    if rows.is_empty() {
        return String::new();
    }
    let col_count = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let mut out = Vec::new();
    for (idx, r) in rows.iter().enumerate() {
        let mut padded = r.clone();
        padded.resize(col_count, String::new());
        out.push(format!("| {} |", padded.join(" | ")));
        if idx == 0 {
            out.push(format!("| {} |", vec!["---"; col_count].join(" | ")));
        }
    }
    out.join("\n")
}

fn parse_office_document_sync(path_str: &str) -> Result<String, String> {
    let trimmed = path_str.trim();
    let path = std::path::Path::new(trimmed);
    if !path.exists() || !path.is_file() {
        return Err(format!("文件不存在或无法读取: {trimmed}"));
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("读取文件信息失败: {e}"))?;
    if meta.len() > MAX_OFFICE_FILE_BYTES {
        return Err("办公文档体积超过 25MB 限制，请拆分后再导入".to_string());
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let text = match ext.as_str() {
        "pptx" => {
            let file = std::fs::File::open(path).map_err(|e| format!("打开 PPTX 文件失败: {e}"))?;
            extract_pptx_text_from_reader(file)?
        }
        "docx" => {
            let file = std::fs::File::open(path).map_err(|e| format!("打开 DOCX 文件失败: {e}"))?;
            extract_docx_text_from_reader(file)?
        }
        "xlsx" => {
            let file = std::fs::File::open(path).map_err(|e| format!("打开 XLSX 文件失败: {e}"))?;
            extract_xlsx_text_from_reader(file)?
        }
        "csv" => {
            let raw = std::fs::read_to_string(path).map_err(|e| format!("读取 CSV 文件失败: {e}"))?;
            format_csv_as_markdown(&raw)
        }
        "pdf" => pdf_extract::extract_text(path)
            .map(|t| normalize_extracted_lines(&t))
            .map_err(|e| format!("解析 PDF 文本失败（若为纯图片扫描件建议先 OCR）: {e}"))?,
        "txt" | "md" | "markdown" | "json" => {
            std::fs::read_to_string(path).map_err(|e| format!("读取文本文件失败: {e}"))?
        }
        "html" | "htm" => {
            let raw = std::fs::read_to_string(path).map_err(|e| format!("读取 HTML 文件失败: {e}"))?;
            strip_html_to_text(&raw)
        }
        other => {
            return Err(format!(
                "暂不支持 .{other} 格式，支持 .pptx、.docx、.xlsx、.csv、.pdf、.md、.txt"
            ))
        }
    };

    let final_text = text.trim().to_string();
    if final_text.is_empty() {
        return Err("未能从该办公文档中提取到有效内容，请确认文件未损坏且非纯图片".to_string());
    }
    if final_text.chars().count() > 60000 {
        Ok(format!(
            "{}\n\n[提示：原办公文档内容较长，已截断保留前 60,000 字]",
            final_text.chars().take(60000).collect::<String>()
        ))
    } else {
        Ok(final_text)
    }
}

#[tauri::command]
pub async fn parse_office_document(path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || parse_office_document_sync(&path))
        .await
        .map_err(|e| format!("办公文档解析任务异常: {e}"))?
}

fn collect_valid_project_dirs(
    explicit_paths: Option<Vec<String>>,
    message_text: &str,
) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    let home_dir = dirs::home_dir().map(|p| p.to_string_lossy().to_string());

    let mut push_if_dir = |candidate: &str| {
        let cleaned = candidate
            .trim()
            .trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ',' | ';' | '，' | '；' | '。' | ')' | '('));
        if cleaned.is_empty() {
            return;
        }
        let expanded = if let Some(rest) = cleaned.strip_prefix("~/").or_else(|| cleaned.strip_prefix("~\\")) {
            match home_dir.as_deref() {
                Some(h) => std::path::Path::new(h).join(rest).to_string_lossy().to_string(),
                None => cleaned.to_string(),
            }
        } else {
            cleaned.to_string()
        };
        let p = std::path::Path::new(&expanded);
        let already_exists = if cfg!(target_os = "windows") {
            dirs.iter().any(|existing| existing.eq_ignore_ascii_case(&expanded))
        } else {
            dirs.iter().any(|existing| existing == &expanded)
        };
        if p.is_absolute() && p.is_dir() && !already_exists {
            dirs.push(expanded);
        }
    };

    for item in explicit_paths.unwrap_or_default() {
        push_if_dir(&item);
    }

    // 同时识别用户在对话里直接粘贴的 Unix (/, ~/) 与 Windows (C:\, D:/, ~\) 绝对路径
    for token in message_text.split_whitespace() {
        let t = token.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ',' | ';' | '，' | '；' | '。' | ')' | '('));
        let is_unix_path = t.contains('/') && (t.starts_with('/') || t.starts_with("~/"));
        let bytes = t.as_bytes();
        let is_win_drive = bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/');
        let is_win_tilde = t.starts_with("~\\");
        if is_unix_path || is_win_drive || is_win_tilde {
            push_if_dir(t);
        }
    }

    dirs
}

#[tauri::command]
pub async fn scan_local_project(path: String) -> Result<ProjectScanSummary, String> {
    tokio::task::spawn_blocking(move || project_scanner::scan_project(&path))
        .await
        .map_err(|e| format!("扫描本地项目任务异常: {e}"))?
}

#[tauri::command]
pub async fn ai_scan_project_directory(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    path: String,
    target_role: String,
) -> Result<String, String> {
    let clean_path = path.trim().to_string();
    let dir = std::path::Path::new(&clean_path);
    if !dir.exists() || !dir.is_dir() {
        return Err(format!("所选目录不存在或无法访问: {clean_path}"));
    }
    let provider = load_active_runtime_provider(&db, &crypto)?;

    let project_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("LocalProject");

    let prompt = format!(
        "请作为资深全栈系统架构师与技术简历顾问（目标求职岗位：{target_role}），**主动使用你的只读文件/目录/代码搜索工具**，亲自探索本机项目目录 `{clean_path}`（项目名称：{project_name}）。\n\n\
探索要求：\n\
1. 不要只看 README 或顶层说明，必须自己先看目录结构与构建配置（如 package.json / Cargo.toml / pom.xml / go.mod 等），再主动定位并阅读后端核心模块、路由/接口定义、数据模型/数据库表、前端主页面与关键算法/工具代码，以及最近 Git 提交记录。\n\
2. 在充分阅读真实源码后，输出一份结构严谨、干货满满的《AI 项目全景分析与简历提炼报告》（Markdown 格式），必须包含：\n\
   - **一、项目真实定位与业务闭环**（这个项目到底解决什么问题、完整端到端流程是什么）\n\
   - **二、技术栈与系统架构拆解**（准确列出核心语言、框架、数据库、中间件及各模块分层协作关系）\n\
   - **三、源码级核心工程亮点（3-5 个）**（结合你亲眼读到的关键代码实现、接口/表结构、并发/安全/检索/流式机制展开）\n\
   - **四、可直接写入简历的 STAR 项目经历模板**（包含项目背景、技术栈、以及 3-5 条量化与技术深度兼具的亮点句子）\n\
3. 只陈述你通过工具亲眼确认到的代码事实，严禁编造不存在的技术或指标。"
    );

    let (_guard, cancel_rx) = register_stream(&streams, "project-ai-scan");
    let app_delta = app.clone();
    let app_act = app.clone();
    let opts = ai_engine::StreamOptions {
        temperature: 0.35,
        workspace_dirs: vec![clean_path],
        read_only_tools: true,
        ..Default::default()
    };

    ai_engine::stream_chat_agentic(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是资深系统架构师与技术简历专家，擅长使用只读工具自主探索真实代码仓库并提炼深度简历素材。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        opts,
        Some(cancel_rx),
        move |delta| {
            let _ = app_delta.emit(
                "project-ai-scan-stream",
                TextStreamDelta {
                    delta: delta.to_string(),
                },
            );
        },
        move |activity| {
            let _ = app_act.emit(
                "project-ai-scan-activity",
                TextStreamDelta {
                    delta: activity.to_string(),
                },
            );
        },
    )
    .await
}

#[tauri::command]
pub async fn analyze_project_architecture(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    project_context: String,
    target_role: String,
) -> Result<String, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let prompt = format!(
        "请作为资深系统架构师与技术简历顾问，深度通读以下全项目代码级扫描报告（目标求职岗位：{target_role}），输出一份结构化、可直接用于撰写大厂简历与面试准备的《项目技术架构与工程亮点白皮书》（Markdown 格式）：\n\
1. **系统定位与全栈架构全景**（说明各模块职责、前后端/存储/引擎分层协作方式）\n\
2. **核心模块与源码级实现机制**（必须逐一覆盖扫描到的后端引擎、数据持久化/检索、前端视图、安全或并发机制，禁止只复述 README）\n\
3. **关键技术难点与工程选型权衡**（结合真实接口、表结构、代码实现提炼 3-4 个深挖点）\n\
4. **即用型 STAR 简历要点（3-5 条）**（结合真实工程规模指标与技术关键词，可直接写入项目经历）\n\n\
{}",
        project_context.chars().take(18000).collect::<String>()
    );

    let (_guard, cancel_rx) = register_stream(&streams, "project-analysis");
    let app_clone = app.clone();
    ai_engine::stream_chat_with_cancel(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是资深全栈系统架构师与大厂面试官，只依据真实扫描到的代码模块、接口、表结构与源码摘录进行客观深入分析。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.4,
        Some(cancel_rx),
        move |delta| {
            let _ = app_clone.emit(
                "project-analysis-stream",
                TextStreamDelta {
                    delta: delta.to_string(),
                },
            );
        },
    )
    .await
}

fn extract_fenced_block(raw: &str, tag: &str) -> Option<String> {
    let marker = format!("```{tag}");
    let start = raw.find(&marker)?;
    let after = &raw[start + marker.len()..];
    let end = after.find("```")?;
    let body = after[..end].trim();
    if body.is_empty() {
        None
    } else {
        Some(body.to_string())
    }
}

#[tauri::command]
pub async fn ai_scan_project_item(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    path: String,
    target_role: String,
    current_project_json: Option<String>,
    item_key: Option<String>,
) -> Result<String, String> {
    let clean_path = path.trim().to_string();
    let dir = std::path::Path::new(&clean_path);
    if !dir.exists() || !dir.is_dir() {
        return Err(format!("所选目录不存在或无法访问: {clean_path}"));
    }
    let provider = load_active_runtime_provider(&db, &crypto)?;

    let project_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("LocalProject");
    let key = item_key.unwrap_or_else(|| "default".to_string());
    let stream_key = format!("project-item-scan:{key}");
    let existing_hint = current_project_json
        .unwrap_or_default()
        .chars()
        .take(1500)
        .collect::<String>();

    let prompt = format!(
        "请作为资深全栈架构师与技术简历顾问（目标岗位：{target_role}），**主动使用你的只读文件/目录/代码搜索工具**探索本机项目目录 `{clean_path}`（目录名：{project_name}）。\n\n\
要求：\n\
1. 先查看目录结构与构建配置（package.json / Cargo.toml / pom.xml / go.mod / pyproject.toml 等），再阅读后端核心服务、数据模型、关键算法/并发/流式/检索代码、前端核心页面，以及 git log（如有）。\n\
2. 只陈述你通过工具亲眼读取到的真实代码架构与工程细节，严禁编造虚构指标。\n\
3. 若下方已有项目草稿，仅保留合理的起止时间或用户意图（若为空则从 git log 或代码特征客观推导），其余内容依据真实源码全面生成/升级。\n\
4. 最终必须**严格只输出一个合法 JSON 对象**（不要输出任何额外前后缀说明），格式如下：\n\
{{\"name\":\"项目名称\",\"role\":\"担当角色（如：核心开发 / 架构负责人）\",\"period\":\"起止时间（如：2024.03 - 至今，无法确认可留空）\",\"techStack\":\"主要技术栈（使用 / 分隔）\",\"description\":\"1-2句话说明项目定位与解决的核心问题\",\"highlights\":[\"STAR 亮点1：基于真实模块与关键实现\",\"STAR 亮点2\",\"STAR 亮点3\"]}}\n\n\
当前表单项目草稿参考：\n{}",
        if existing_hint.trim().is_empty() { "{}" } else { &existing_hint }
    );

    let (_guard, cancel_rx) = register_stream(&streams, &stream_key);
    let app_delta = app.clone();
    let app_act = app.clone();
    let key_delta = key.clone();
    let key_act = key.clone();
    let opts = ai_engine::StreamOptions {
        temperature: 0.3,
        workspace_dirs: vec![clean_path],
        read_only_tools: true,
        ..Default::default()
    };

    let raw = ai_engine::stream_chat_agentic(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是严谨的技术简历架构师，擅长用只读工具深度探索真实代码仓库，并将代码架构精确提炼为 JSON 格式的 STAR 项目经历。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        opts,
        Some(cancel_rx),
        move |delta| {
            let _ = app_delta.emit(
                "project-item-scan-stream",
                ProjectItemScanDelta {
                    key: key_delta.clone(),
                    delta: delta.to_string(),
                },
            );
        },
        move |activity| {
            let _ = app_act.emit(
                "project-item-scan-activity",
                ProjectItemScanDelta {
                    key: key_act.clone(),
                    delta: activity.to_string(),
                },
            );
        },
    )
    .await?;

    let json_slice = extract_json_block(&raw);
    let parsed: serde_json::Value = serde_json::from_str(json_slice)
        .map_err(|e| format!("AI 项目扫描结果 JSON 解析失败，请重试: {e}"))?;
    Ok(parsed.to_string())
}

#[tauri::command]
pub async fn resume_chat_refine(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    resume_json: String,
    target_role: String,
    history: Vec<SimpleChatTurn>,
    user_message: String,
    project_context: Option<String>,
    project_paths: Option<Vec<String>>,
    attachments: Option<Vec<ChatAttachmentInput>>,
) -> Result<ResumeChatReply, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;

    let valid_dirs = collect_valid_project_dirs(project_paths, &user_message);

    let mut proj_block = String::new();
    if let Some(pctx) = project_context.as_deref() {
        if !pctx.trim().is_empty() {
            proj_block = format!(
                "\n\n【已关联的本地项目分析档案】\n{}",
                pctx.chars().take(18000).collect::<String>()
            );
        }
    }
    if !valid_dirs.is_empty() {
        proj_block.push_str(&format!(
            "\n\n【已授权只读探索的本机项目目录（你拥有只读代码工具，遇到分析、补充或改写项目经历需求时，务必主动进入目录读取真实源码后再作答）】\n{}",
            valid_dirs.join("\n")
        ));
    }

    let sys = format!(
        "你是资深技术简历顾问与大厂面试官，正在右侧「AI 助手」面板与候选人实时协作打磨简历（目标岗位：{target_role}）。\n\
规则：\n\
1. 你可以分析简历质量/岗位匹配度、按 STAR 法则改写简历内容、解析用户上传的已有简历文件，以及**主动使用只读工具扫描用户在表单或对话中提供的本机项目目录源码**；当遇到跨多模块深度探索时，可自主调用 `delegate_subagent` 委派子 Agent 隔离探索后再汇总，避免污染主上下文。\n\
2. 用简洁、专业、直击痛点的中文回应候选人的诉求；若读取了本机代码或上传附件，请忠于真实事实，不编造不存在的技术或指标。\n\
3. 只要用户要求解析上传简历填充表单、基于项目目录生成/更新经历、或改写/润色简历内容，请在回复末尾附带完整更新后的简历 JSON 代码块，严格使用 ```resume_json 作为围栏标记（包含 basicInfo、summary、skillGroups、workExperiences、projectExperiences、educations、certifications；其中 projectExperiences 每项如原本有 projectDir 字段请原样保留，未要求改动的字段原样保留）。\n\
4. 如果用户只是让你分析简历、诊断问题或咨询面试策略而未要求修改表单内容，可以只输出分析结论，无需附带 ```resume_json。\n\n\
【当前左侧表单简历 JSON】\n{}{proj_block}",
        resume_json.chars().take(14000).collect::<String>()
    );

    let mut msgs = vec![ChatMessage {
        role: "system".to_string(),
        content: sys,
    }];

    let start_idx = history.len().saturating_sub(10);
    for turn in &history[start_idx..] {
        msgs.push(ChatMessage {
            role: if turn.role == "user" { "user" } else { "assistant" }.to_string(),
            content: turn.content.chars().take(3000).collect(),
        });
    }

    let mut full_user_message = user_message.trim().to_string();
    let attachment_list = attachments.unwrap_or_default();
    if !attachment_list.is_empty() {
        let mut att_buf = String::from("\n\n【用户本次上传的参考文件】");
        let mut remaining_budget = 28000usize;
        for att in attachment_list.iter().take(5) {
            if remaining_budget == 0 {
                break;
            }
            let take_n = remaining_budget.min(16000);
            let excerpt: String = att.content.chars().take(take_n).collect();
            let used = excerpt.chars().count();
            remaining_budget = remaining_budget.saturating_sub(used);
            att_buf.push_str(&format!("\n--- 文件名：{} ---\n{}\n", att.name.trim(), excerpt));
        }
        full_user_message.push_str(&att_buf);
    }

    msgs.push(ChatMessage {
        role: "user".to_string(),
        content: full_user_message,
    });

    let (_guard, cancel_rx) = register_stream(&streams, "resume-chat");
    let app_delta = app.clone();
    let app_act = app.clone();
    let opts = ai_engine::StreamOptions {
        temperature: 0.45,
        read_only_tools: !valid_dirs.is_empty(),
        workspace_dirs: valid_dirs,
        ..Default::default()
    };
    let raw_reply = ai_engine::stream_chat_agentic(
        &provider,
        &msgs,
        opts,
        Some(cancel_rx),
        move |delta| {
            let _ = app_delta.emit(
                "resume-chat-stream",
                TextStreamDelta {
                    delta: delta.to_string(),
                },
            );
        },
        move |activity| {
            let _ = app_act.emit(
                "resume-chat-activity",
                TextStreamDelta {
                    delta: activity.to_string(),
                },
            );
        },
    )
    .await?;

    let updated_resume_json = extract_fenced_block(&raw_reply, "resume_json")
        .and_then(|block| serde_json::from_str::<serde_json::Value>(&block).ok())
        .map(|val| val.to_string());

    let clean_reply = if let Some(start) = raw_reply.find("```resume_json") {
        let before = raw_reply[..start].trim();
        if before.is_empty() {
            "已生成更新后的结构化简历方案，点击下方按钮即可应用到左侧简历表单。".to_string()
        } else {
            before.to_string()
        }
    } else {
        raw_reply.trim().to_string()
    };

    Ok(ResumeChatReply {
        reply: clean_reply,
        updated_resume_json,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDocBrief {
    pub path: String,
    pub content: String,
}

fn materialize_project_docs_mirror(project_id: &str, docs: &[ProjectDocBrief]) -> Option<String> {
    if docs.is_empty() {
        return None;
    }
    let safe_id: String = project_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let mirror_root = std::env::temp_dir()
        .join("devnote-project-docs")
        .join(if safe_id.is_empty() { "default".to_string() } else { safe_id });

    let _ = std::fs::remove_dir_all(&mirror_root);
    if std::fs::create_dir_all(&mirror_root).is_err() {
        return None;
    }

    for doc in docs {
        let normalized = doc.path.replace('\\', "/");
        let rel = normalized
            .split('/')
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "." && *s != "..")
            .collect::<Vec<_>>();
        if rel.is_empty() {
            continue;
        }
        let mut target = mirror_root.clone();
        for seg in &rel[..rel.len() - 1] {
            let safe_seg: String = seg
                .chars()
                .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c })
                .collect();
            target.push(safe_seg);
        }
        let _ = std::fs::create_dir_all(&target);
        let raw_file = rel[rel.len() - 1];
        let safe_file: String = raw_file
            .chars()
            .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c })
            .collect();
        let file_name = if safe_file.to_ascii_lowercase().ends_with(".md") {
            safe_file
        } else {
            format!("{safe_file}.md")
        };
        target.push(file_name);
        let _ = std::fs::write(&target, &doc.content);
    }

    Some(mirror_root.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn project_chat_workspace(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    project_id: String,
    project_name: String,
    project_role: String,
    directory_tree: String,
    active_doc_path: String,
    active_doc_content: String,
    docs_snapshot: Vec<ProjectDocBrief>,
    context_summary: Option<String>,
    learning_anchor: Option<String>,
    history: Vec<SimpleChatTurn>,
    user_message: String,
    project_paths: Option<Vec<String>>,
    attachments: Option<Vec<ChatAttachmentInput>>,
    thinking_level: Option<String>,
    max_output_tokens: Option<u32>,
    images: Option<Vec<ai_engine::ChatImageInput>>,
) -> Result<String, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let mut workspace_dirs = collect_valid_project_dirs(project_paths, &user_message);

    let docs_mirror_dir = materialize_project_docs_mirror(&project_id, &docs_snapshot);
    if let Some(ref mirror) = docs_mirror_dir {
        if !workspace_dirs.contains(mirror) {
            workspace_dirs.push(mirror.clone());
        }
    }

    let mut ctx_block = format!(
        "【当前项目】{}\n【角色】{}\n\n【当前项目文档目录树】\n{}",
        project_name,
        if project_role.trim().is_empty() { "未填写" } else { project_role.trim() },
        if directory_tree.trim().is_empty() { "（暂无目录与文档）" } else { directory_tree.trim() }
    );

    if !active_doc_path.trim().is_empty() {
        let excerpt: String = active_doc_content.chars().take(6000).collect();
        ctx_block.push_str(&format!(
            "\n\n【当前正在阅读的文档】{}\n{}",
            active_doc_path.trim(),
            if excerpt.trim().is_empty() { "（当前文档为空）" } else { excerpt.trim() }
        ));
    }

    if let Some(anchor) = learning_anchor.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        ctx_block.push_str(&format!(
            "\n\n【长期学习进度锚点（持久化记忆，严禁忽略或重复讲授已掌握章节）】\n{anchor}"
        ));
    }

    if let Some(summary) = context_summary.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        ctx_block.push_str(&format!("\n\n【历史对话压缩摘要】\n{summary}"));
    }

    if let Some(ref mirror) = docs_mirror_dir {
        ctx_block.push_str(&format!(
            "\n\n【已有项目文档只读检索目录】\n{mirror}\n（你可以主动使用只读搜索/读取工具查阅上述目录中的已有文档，自行判断是更新已有文档、追加内容还是新建目录与文档；绝不要直接往磁盘写文件，所有文档变更必须通过 `<workspace_dir>` / `<workspace_doc>` 标签直接输出，应用会立即自动执行。）"
        ));
    }

    let code_dirs: Vec<&String> = workspace_dirs
        .iter()
        .filter(|d| docs_mirror_dir.as_deref() != Some(d.as_str()))
        .collect();
    if !code_dirs.is_empty() {
        ctx_block.push_str(&format!(
            "\n\n【关联本机源码目录（严格只读）】\n{}",
            code_dirs.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n")
        ));
    }

    let sys = format!(
        "你是 DevNote Studio 的资深架构师、可视化学习导师与项目文档协作助手，正在帮助用户系统化学习项目并沉淀多级项目文档。\n\
核心执行规则（极其重要）：\n\
1. **先确认用户需求，再提议文件变更（严禁未经确认擅自创建/修改/删除文件）**：\n\
   - 如果用户的请求较宽泛、目标或范围尚不明确（例如只说「梳理下项目」「优化文档」「帮我整理一下」但未明确要改哪些模块、目录结构或内容重点），**必须先用简洁的 2~3 个问题或给出推荐方案向用户确认，此时严禁输出 `<workspace_dir>` / `<workspace_doc>` / `<workspace_delete>` 等变更标签**！\n\
   - 仅当用户在对话中**已明确指定要创建、更新、追加或删除哪些具体文档/目录**，或者**明确确认了你上一轮提出的方案**时，才在回复中附带下方变更标签；前端不会静默覆盖，而是展示「待确认变更预览卡片」，由用户点击确认后才真正执行（删除操作还会弹出二次确认弹窗）。\n\
   - 如果用户只是提问、讨论原理、画图讲解或探索源码而未要求落盘改文档，只需直接回答，不要附带文件变更标签。\n\
2. **主动检索与合理归类**：\n\
   - 你可以主动用只读工具搜索关联源码目录与「已有项目文档只读检索目录」，遇到跨多个模块、需要深入多文件梳理的复杂任务时，自主调用 `delegate_subagent` 委派子 Agent 隔离上下文探索后再汇总，避免主上下文被大量中间检索内容污染；自行判断已有文档是否已涵盖相关内容，并在需要时提出 `action=\"update\"` / `action=\"append\"` / 新建或删除建议。\n\
   - 不要在标签外的总结里重复粘贴长文档全文。\n\
3. **长期学习进度锚点与结构化教学（防长上下文遗忘）**：\n\
   - 如果上方提供了【长期学习进度锚点】，必须严格尊重已标记 `mastered`（已掌握）的章节，**不要从零重复讲解已掌握内容**，优先推进 `in_progress`（学习中）或下一个 `pending`（待学习）章节。\n\
   - 当用户要求制定/更新学习大纲或你发现需要更新章节状态时，输出 `<learning_outline>` 标签（每行格式：`- [pending|in_progress|mastered] 章节标题 | 简短学习要点`）：\n\
<learning_outline>\n\
- [mastered] 整体架构与模块划分 | 已梳理核心分层\n\
- [in_progress] 数据持久化与检索链路 | 正在深入源码实现\n\
- [pending] 并发与流式控制机制 | 待结合核心类拆解\n\
</learning_outline>\n\
   - 当完成一个阶段的讲解或用户要求生成阶段小结时，输出 `<learning_summary title=\"阶段主题\">...</learning_summary>`，沉淀关键结论与待巩固项，系统会自动持久化保存。\n\
4. **丰富的开源交互式可视化图表与导学组件**：\n\
   - 讲解架构、知识体系、执行流程或对比方案时，优先用可视化图表替代大段枯燥纯文本：\n\
   - **交互式思维导图（Markmap）**：使用 ```markmap 代码块，内部写标准 Markdown 标题/列表层级（`#` / `##` / `-`），前端会渲染为可缩放、可折叠节点的交互导图。\n\
   - **交互式数据/关系图（ECharts）**：使用 ```echarts 代码块，内部输出合法 JSON 格式的 ECharts `option`（如柱状图、雷达图、桑基图、关系图 `graph`、树图 `tree`），前端会自动自适应渲染。\n\
   - **架构/时序/ER 图（Mermaid）**：使用 ```mermaid 代码块，前端支持缩放与点击节点追问。\n\
   - **分步交互拆解卡片**：使用 ```study_steps 代码块，内部输出合法 JSON：`{{\"title\":\"...\",\"steps\":[{{\"title\":\"步骤标题\",\"summary\":\"核心说明\",\"code\":\"可选代码片段\"}}]}}`。\n\
   - **交互式随堂自测卡**：使用 ```study_quiz 代码块，内部输出合法 JSON：`{{\"question\":\"题干\",\"options\":[\"A...\",\"B...\",\"C...\",\"D...\"],\"answerIndex\":0,\"explanation\":\"详细解析\"}}`。\n\
5. **零转义文档变更标签格式（用户确认方案后使用，前端会展示确认卡片并由用户点击确认后执行）**：\n\
<workspace_dir path=\"核心架构/订单域\" />\n\
<workspace_doc action=\"create\" path=\"核心架构/订单域/支付链路\">\n\
# 支付链路\n\
\n\
这里直接写完整 Markdown 与 ```mermaid / ```markmap / ```echarts 图表 ...\n\
</workspace_doc>\n\
<workspace_doc action=\"update\" path=\"项目总览\">\n\
# 项目总览\n\
...\n\
</workspace_doc>\n\
<workspace_doc action=\"append\" path=\"核心架构/订单域/支付链路\">\n\
## 异常补偿\n\
...\n\
</workspace_doc>\n\
<workspace_move from=\"旧文档\" to=\"核心架构/新文档\" />\n\
<workspace_rename_dir from=\"旧目录\" to=\"新目录\" />\n\
<workspace_delete path=\"核心架构/已废弃文档\" />\n\
   - `path` 支持多级目录（`/` 分隔），文档名不要带 `.md` 后缀；`<workspace_delete>` 仅在用户明确要求删除某文档时输出，前端一定会弹出确认框经用户二次确认后才执行删除。\n\n\
{ctx_block}"
    );

    let mut msgs = vec![ChatMessage {
        role: "system".to_string(),
        content: sys,
    }];
    for turn in history.into_iter().rev().take(12).collect::<Vec<_>>().into_iter().rev() {
        let r = if turn.role.eq_ignore_ascii_case("assistant") {
            "assistant"
        } else {
            "user"
        };
        if !turn.content.trim().is_empty() {
            msgs.push(ChatMessage {
                role: r.to_string(),
                content: turn.content,
            });
        }
    }

    let mut full_user_message = user_message.clone();
    if let Some(atts) = attachments.filter(|a| !a.is_empty()) {
        let mut att_buf = String::from("\n\n【本轮附带的参考文档】\n");
        for (idx, a) in atts.iter().take(6).enumerate() {
            let excerpt: String = a.content.chars().take(6000).collect();
            att_buf.push_str(&format!("\n--- 附件 {}: {} ---\n{}\n", idx + 1, a.name, excerpt));
        }
        full_user_message.push_str(&att_buf);
    }

    msgs.push(ChatMessage {
        role: "user".to_string(),
        content: full_user_message,
    });

    let (_guard, cancel_rx) = register_stream(&streams, "project-chat");
    let app_delta = app.clone();
    let app_act = app.clone();
    let user_images = images.unwrap_or_default();
    if user_images.len() > 4 {
        return Err("单条消息最多附带 4 张图片".to_string());
    }
    for img in &user_images {
        if !img.mime_type.trim().to_ascii_lowercase().starts_with("image/") {
            return Err(format!("不支持的图片 MIME 类型: {}", img.mime_type));
        }
        if img.data_base64.len() > 14_000_000 {
            return Err(format!("图片 {} 体积超过 10MB 限制", img.name));
        }
    }
    let opts = ai_engine::StreamOptions {
        temperature: 0.35,
        read_only_tools: !workspace_dirs.is_empty(),
        workspace_dirs,
        thinking_level,
        max_output_tokens,
        user_images,
    };
    let raw_reply = ai_engine::stream_chat_agentic(
        &provider,
        &msgs,
        opts,
        Some(cancel_rx),
        move |delta| {
            let _ = app_delta.emit(
                "project-chat-stream",
                TextStreamDelta {
                    delta: delta.to_string(),
                },
            );
        },
        move |activity| {
            let _ = app_act.emit(
                "project-chat-activity",
                TextStreamDelta {
                    delta: activity.to_string(),
                },
            );
        },
    )
    .await?;

    Ok(raw_reply.trim().to_string())
}

#[tauri::command]
pub async fn compact_project_chat(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    project_name: String,
    existing_summary: Option<String>,
    history: Vec<SimpleChatTurn>,
) -> Result<String, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let mut transcript = String::new();
    if let Some(prev) = existing_summary.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        transcript.push_str("【已有历史摘要】\n");
        transcript.push_str(prev);
        transcript.push_str("\n\n");
    }
    transcript.push_str("【待压缩对话记录】\n");
    for turn in history {
        let role_label = if turn.role.eq_ignore_ascii_case("assistant") { "助手" } else { "用户" };
        let excerpt: String = turn.content.chars().take(1200).collect();
        transcript.push_str(&format!("[{role_label}]: {excerpt}\n\n"));
    }

    let msgs = vec![
        ChatMessage {
            role: "system".to_string(),
            content: format!(
                "请将项目「{project_name}」的历史协作对话压缩为一份高信息密度的结构化上下文摘要（控制在 600 字以内），保留：\n\
1. 用户的核心目标、关注模块与已确认的架构/业务结论；\n\
2. 已创建或修改过的目录与文档路径；\n\
3. 未完成的待办或约定规则。\n\
直接输出 Markdown 摘要要点，不要废话。"
            ),
        },
        ChatMessage {
            role: "user".to_string(),
            content: transcript,
        },
    ];

    let summary = ai_engine::chat_complete(&provider, &msgs, 0.2).await?;
    Ok(summary.trim().to_string())
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizQuestionItem {
    pub id: String,
    pub title: String,
    pub category: String,
    pub difficulty: String,
    pub source_type: String,
    pub knowledge_ref: String,
    pub key_points: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizGenerateResult {
    pub questions: Vec<QuizQuestionItem>,
    pub matched_docs: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizEvaluationResult {
    pub score: i64,
    pub verdict: String,
    pub strengths: Vec<String>,
    pub gaps: Vec<String>,
    pub standard_answer: String,
    pub deep_explanation: String,
}

#[tauri::command]
pub async fn generate_quiz_questions(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    resume_text: String,
    folder_id: Option<i64>,
    count: Option<usize>,
    difficulty: Option<String>,
    focus_topic: Option<String>,
) -> Result<QuizGenerateResult, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let q_count = count.unwrap_or(5).clamp(2, 12);
    let diff = difficulty.unwrap_or_else(|| "中高级".to_string());
    let focus = focus_topic.unwrap_or_default().trim().to_string();

    let hits = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let allowed: Option<Vec<i64>> = if let Some(fid) = folder_id.filter(|&v| v > 0) {
            let fids = rag::collect_descendant_folder_ids(&conn, fid);
            let mut doc_ids = Vec::new();
            for f in fids {
                if let Ok(mut stmt) =
                    conn.prepare("SELECT id FROM knowledge_doc WHERE folder_id = ?1")
                {
                    if let Ok(rows) = stmt.query_map(params![f], |r| r.get::<_, i64>(0)) {
                        doc_ids.extend(rows.flatten());
                    }
                }
            }
            Some(doc_ids)
        } else {
            None
        };

        let query_seed = if !focus.is_empty() {
            format!("{focus} {}", resume_text.chars().take(400).collect::<String>())
        } else {
            resume_text.chars().take(600).collect::<String>()
        };

        if query_seed.trim().is_empty() {
            Vec::new()
        } else {
            rag::search_fts(&conn, &query_seed, allowed.as_deref(), 6).unwrap_or_default()
        }
    };

    let mut matched_docs = Vec::new();
    let mut rag_block = String::new();
    if !hits.is_empty() {
        rag_block.push_str("\n\n【本地知识库命中片段（请结合以下真实资料命题，并在 knowledgeRef 中标明出处）】\n");
        for (idx, hit) in hits.iter().enumerate() {
            if !matched_docs.iter().any(|d| d == &hit.heading_path) {
                matched_docs.push(hit.heading_path.clone());
            }
            rag_block.push_str(&format!(
                "[资料{}] {}\n{}\n",
                idx + 1,
                hit.heading_path,
                hit.content.chars().take(450).collect::<String>()
            ));
        }
    }

    let prompt = format!(
        "请结合候选人简历与本地知识库资料，精准设计 {q_count} 道高质量技术面试测验题（难度定位：{diff}）。\n\
要求：\n\
1. 题目兼顾「简历项目深挖」与「知识库核心原理/场景设计」，直击真实大厂高频考点。\n\
2. 严格只输出一个合法 JSON 对象，格式如下：\n\
{{\"questions\":[{{\"id\":\"q1\",\"title\":\"清晰完整的面试题目\",\"category\":\"例如：并发编程 / 简历项目 / 分布式缓存\",\"difficulty\":\"基础/中级/高级\",\"sourceType\":\"简历深挖 或 知识库考点 或 简历×知识库综合\",\"knowledgeRef\":\"命中的知识库出处或简历对应项目名\",\"keyPoints\":[\"考察要点1\",\"考察要点2\",\"考察要点3\"],\"hint\":\"给候选人的思考切入提示（不直接剧透答案）\"}}]}}\n\n\
重点方向（可选）：{}\n\
候选人简历内容：\n{}{rag_block}",
        if focus.is_empty() { "综合考察" } else { &focus },
        resume_text.chars().take(3200).collect::<String>()
    );

    let raw = ai_engine::chat_complete(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是资深大厂技术面试命题专家，严格只输出合法 JSON。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.5,
    )
    .await?;

    let json_str = extract_json_block(&raw);
    let parsed: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| format!("AI 生成题目 JSON 解析失败，请重试: {e}"))?;

    let questions: Vec<QuizQuestionItem> = parsed
        .get("questions")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .ok_or_else(|| "AI 未返回有效的题目列表，请重试".to_string())?;

    Ok(QuizGenerateResult {
        questions,
        matched_docs,
    })
}

#[tauri::command]
pub async fn evaluate_quiz_answer(
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    question: String,
    key_points: Vec<String>,
    user_answer: String,
    resume_text: Option<String>,
) -> Result<QuizEvaluationResult, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let is_peek = user_answer.trim().is_empty();

    let prompt = format!(
        "请作为资深技术面试官，对候选人的作答进行专业评分与深度讲解（若候选人选择直接查看解析则 score 给 0，verdict 给「直接查看解析」）。\n\
严格只输出一个合法 JSON 对象：\n\
{{\"score\":85,\"verdict\":\"回答扎实/基本过关/仍需补强/直接查看解析\",\"strengths\":[\"答对的亮点\"],\"gaps\":[\"遗漏的关键点或误区\"],\"standardAnswer\":\"一份结构清晰、可直接用于面试口述的高分参考答案（Markdown 格式）\",\"deepExplanation\":\"底层原理拆解、常见追问陷阱与记忆口诀（Markdown 格式）\"}}\n\n\
面试题目：{question}\n\
预设考察要点：{}\n\
候选人作答：{}\n\
候选人简历参考（可选）：{}",
        key_points.join("；"),
        if is_peek { "（候选人未作答，直接请求查看标准解析与讲解）" } else { user_answer.trim() },
        resume_text.unwrap_or_default().chars().take(1000).collect::<String>()
    );

    let raw = ai_engine::chat_complete(
        &provider,
        &[
            ChatMessage {
                role: "system".to_string(),
                content: "你是严谨而循循善诱的资深技术面试教练，只输出严格合法的 JSON。".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: prompt,
            },
        ],
        0.35,
    )
    .await?;

    let json_str = extract_json_block(&raw);
    serde_json::from_str::<QuizEvaluationResult>(json_str)
        .map_err(|e| format!("AI 评分解析 JSON 异常，请重试: {e}"))
}

#[tauri::command]
pub async fn explain_quiz_followup(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    question: String,
    standard_answer: String,
    history: Vec<SimpleChatTurn>,
    user_question: String,
) -> Result<String, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;

    let sys = format!(
        "你是耐心专业的技术面试私教，正在针对一道面试题为候选人做 1v1 深度答疑讲解。\n\
要求：用通俗易懂、条理清晰的 Markdown 解答候选人的追问，必要时举具体源码/架构/生活类比，让候选人彻底听懂并能在面试中讲出来。\n\n\
【原面试题】{question}\n\
【参考答案摘要】{}",
        standard_answer.chars().take(1800).collect::<String>()
    );

    let mut msgs = vec![ChatMessage {
        role: "system".to_string(),
        content: sys,
    }];

    let start_idx = history.len().saturating_sub(8);
    for turn in &history[start_idx..] {
        msgs.push(ChatMessage {
            role: if turn.role == "user" { "user" } else { "assistant" }.to_string(),
            content: turn.content.chars().take(1600).collect(),
        });
    }

    msgs.push(ChatMessage {
        role: "user".to_string(),
        content: user_question.trim().to_string(),
    });

    let (_guard, cancel_rx) = register_stream(&streams, "quiz-followup");
    let app_clone = app.clone();
    ai_engine::stream_chat_with_cancel(&provider, &msgs, 0.5, Some(cancel_rx), move |delta| {
        let _ = app_clone.emit(
            "quiz-explain-stream",
            TextStreamDelta {
                delta: delta.to_string(),
            },
        );
    })
    .await
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizSessionView {
    pub id: i64,
    pub title: String,
    pub difficulty: String,
    pub focus_topic: String,
    pub resume_text: String,
    pub folder_id: i64,
    pub matched_docs_json: String,
    pub questions_json: String,
    pub states_json: String,
    pub active_index: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveQuizSessionReq {
    pub id: Option<i64>,
    pub title: String,
    pub difficulty: String,
    pub focus_topic: String,
    pub resume_text: String,
    pub folder_id: i64,
    pub matched_docs_json: String,
    pub questions_json: String,
    pub states_json: String,
    pub active_index: i64,
}

#[tauri::command]
pub fn list_quiz_sessions(db: State<DbState>) -> Result<Vec<QuizSessionView>, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, difficulty, focus_topic, resume_text, folder_id, matched_docs_json, questions_json, states_json, active_index, created_at, updated_at
             FROM quiz_session ORDER BY updated_at DESC, id DESC LIMIT 30",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(QuizSessionView {
                id: r.get(0)?,
                title: r.get(1)?,
                difficulty: r.get(2)?,
                focus_topic: r.get(3)?,
                resume_text: r.get(4)?,
                folder_id: r.get(5)?,
                matched_docs_json: r.get(6)?,
                questions_json: r.get(7)?,
                states_json: r.get(8)?,
                active_index: r.get(9)?,
                created_at: r.get(10)?,
                updated_at: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().collect())
}

#[tauri::command]
pub fn save_quiz_session(db: State<DbState>, req: SaveQuizSessionReq) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    let title = if req.title.trim().is_empty() {
        "专项刷题练习".to_string()
    } else {
        req.title.trim().to_string()
    };

    if let Some(id) = req.id {
        let updated = conn
            .execute(
                "UPDATE quiz_session
                 SET title=?1, difficulty=?2, focus_topic=?3, resume_text=?4, folder_id=?5,
                     matched_docs_json=?6, questions_json=?7, states_json=?8, active_index=?9, updated_at=?10
                 WHERE id=?11",
                params![
                    title,
                    req.difficulty,
                    req.focus_topic,
                    req.resume_text,
                    req.folder_id,
                    req.matched_docs_json,
                    req.questions_json,
                    req.states_json,
                    req.active_index,
                    now,
                    id
                ],
            )
            .map_err(|e| e.to_string())?;
        if updated > 0 {
            return Ok(id);
        }
    }

    conn.execute(
        "INSERT INTO quiz_session (title, difficulty, focus_topic, resume_text, folder_id, matched_docs_json, questions_json, states_json, active_index, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![
            title,
            req.difficulty,
            req.focus_topic,
            req.resume_text,
            req.folder_id,
            req.matched_docs_json,
            req.questions_json,
            req.states_json,
            req.active_index,
            now,
            now
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn delete_quiz_session(db: State<DbState>, id: i64) -> Result<(), String> {
    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    conn.execute("DELETE FROM quiz_session WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ============================================================
// 8. Hermes 本机 MCP 与 Skills 自动扫描（Claude / Cursor / Codex / Agents）
// ============================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedMcpServerItem {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub url: Option<String>,
    pub env_keys: Vec<String>,
    pub source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedSkillItem {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub source: String,
    pub file_path: String,
}

fn parse_mcp_json_file(
    path: &std::path::Path,
    source_label: &str,
    out: &mut Vec<ScannedMcpServerItem>,
) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let servers = val
        .get("mcpServers")
        .or_else(|| val.get("mcp_servers"))
        .and_then(|v| v.as_object());
    let Some(map) = servers else {
        return;
    };
    for (name, cfg) in map {
        let Some(obj) = cfg.as_object() else {
            continue;
        };
        let url = obj
            .get("url")
            .or_else(|| obj.get("serverUrl"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let command = obj
            .get("command")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let args = obj
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let env_keys = obj
            .get("env")
            .and_then(|v| v.as_object())
            .map(|e| e.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        let transport = obj
            .get("type")
            .or_else(|| obj.get("transport"))
            .and_then(|v| v.as_str())
            .map(|s| {
                let low = s.to_ascii_lowercase();
                if low.contains("sse") {
                    "sse".to_string()
                } else if low.contains("http") {
                    "http".to_string()
                } else {
                    "stdio".to_string()
                }
            })
            .unwrap_or_else(|| {
                if url.is_some() {
                    "http".to_string()
                } else {
                    "stdio".to_string()
                }
            });
        out.push(ScannedMcpServerItem {
            id: format!("scan:{}:{}", source_label, name),
            name: name.clone(),
            transport,
            command,
            args,
            url,
            env_keys,
            source: source_label.to_string(),
        });
    }
}

fn parse_codex_toml_mcp(
    path: &std::path::Path,
    source_label: &str,
    out: &mut Vec<ScannedMcpServerItem>,
) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let mut current_name: Option<String> = None;
    let mut command: Option<String> = None;
    let mut url: Option<String> = None;
    let mut args: Vec<String> = Vec::new();

    let flush = |name_opt: &mut Option<String>,
                 cmd: &mut Option<String>,
                 u: &mut Option<String>,
                 a: &mut Vec<String>,
                 dest: &mut Vec<ScannedMcpServerItem>| {
        if let Some(name) = name_opt.take() {
            let transport = if u.is_some() {
                "http".to_string()
            } else {
                "stdio".to_string()
            };
            dest.push(ScannedMcpServerItem {
                id: format!("scan:{}:{}", source_label, name),
                name,
                transport,
                command: cmd.take(),
                args: std::mem::take(a),
                url: u.take(),
                env_keys: Vec::new(),
                source: source_label.to_string(),
            });
        }
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            flush(&mut current_name, &mut command, &mut url, &mut args, out);
            let inner = trimmed.trim_matches(|c| c == '[' || c == ']').trim();
            if let Some(rest) = inner.strip_prefix("mcp_servers.") {
                let clean = rest.split('.').next().unwrap_or(rest).trim_matches('"').trim();
                if !clean.is_empty() {
                    current_name = Some(clean.to_string());
                }
            }
            continue;
        }
        if current_name.is_none() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            if key == "command" && !val.is_empty() {
                command = Some(val.to_string());
            } else if key == "url" && !val.is_empty() {
                url = Some(val.to_string());
            } else if key == "args" && v.trim().starts_with('[') {
                if let Ok(arr) = serde_json::from_str::<Vec<String>>(v.trim()) {
                    args = arr;
                }
            }
        }
    }
    flush(&mut current_name, &mut command, &mut url, &mut args, out);
}

#[tauri::command]
pub fn scan_local_mcp_servers(project_dir: Option<String>) -> Result<Vec<ScannedMcpServerItem>, String> {
    let mut results = Vec::new();
    if let Some(home) = dirs::home_dir() {
        parse_mcp_json_file(&home.join(".claude.json"), "~/.claude.json", &mut results);
        parse_mcp_json_file(&home.join(".claude").join("settings.json"), "~/.claude/settings.json", &mut results);
        parse_mcp_json_file(&home.join(".cursor").join("mcp.json"), "~/.cursor/mcp.json", &mut results);
        parse_mcp_json_file(&home.join(".codeium").join("windsurf").join("mcp_config.json"), "~/.codeium/windsurf/mcp_config.json", &mut results);
        parse_mcp_json_file(&home.join(".config").join("devnote").join("mcp.json"), "~/.config/devnote/mcp.json", &mut results);
        parse_codex_toml_mcp(&home.join(".codex").join("config.toml"), "~/.codex/config.toml", &mut results);
    }
    // 兼容 Windows (%APPDATA%) 与 macOS (~/Library/Application Support) 下的 Claude Desktop / VS Code 配置
    if let Some(cfg_dir) = dirs::config_dir() {
        parse_mcp_json_file(
            &cfg_dir.join("Claude").join("claude_desktop_config.json"),
            "Claude Desktop",
            &mut results,
        );
        parse_mcp_json_file(
            &cfg_dir.join("Code").join("User").join("mcp.json"),
            "VS Code",
            &mut results,
        );
    }
    if let Some(pdir) = project_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = std::path::Path::new(pdir);
        parse_mcp_json_file(&p.join(".mcp.json"), ".mcp.json", &mut results);
        parse_mcp_json_file(&p.join(".cursor").join("mcp.json"), ".cursor/mcp.json", &mut results);
    }
    Ok(results)
}

fn parse_skill_markdown(
    skill_md_path: &std::path::Path,
    fallback_slug: &str,
    source_label: &str,
) -> Option<ScannedSkillItem> {
    let raw = std::fs::read_to_string(skill_md_path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut name = fallback_slug.to_string();
    let mut description = String::new();
    let mut body = trimmed.to_string();

    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end_idx) = rest.find("\n---") {
            let fm = &rest[..end_idx];
            body = rest[end_idx + 4..].trim().to_string();
            for line in fm.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                    if key == "name" && !val.is_empty() {
                        name = val;
                    } else if key == "description" && !val.is_empty() {
                        description = val;
                    }
                }
            }
        }
    }

    if description.is_empty() {
        description = body
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
            .unwrap_or("本机扫描导入的 Agent 技能")
            .chars()
            .take(120)
            .collect();
    }

    let slug = fallback_slug
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' })
        .collect::<String>();

    Some(ScannedSkillItem {
        slug: if slug.is_empty() { "local-skill".to_string() } else { slug },
        name,
        description,
        instructions: body.chars().take(6000).collect(),
        source: source_label.to_string(),
        file_path: skill_md_path.to_string_lossy().to_string(),
    })
}

fn scan_skills_in_dir(
    root: &std::path::Path,
    source_label: &str,
    out: &mut Vec<ScannedSkillItem>,
) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let skill_file = p.join("SKILL.md");
            if skill_file.is_file() {
                let folder_name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("skill");
                if let Some(item) = parse_skill_markdown(&skill_file, folder_name, source_label) {
                    out.push(item);
                }
            }
        } else if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("md"))
                .unwrap_or(false)
        {
            let stem = p
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("skill");
            if let Some(item) = parse_skill_markdown(&p, stem, source_label) {
                out.push(item);
            }
        }
    }
}

#[tauri::command]
pub fn scan_local_skills(project_dir: Option<String>) -> Result<Vec<ScannedSkillItem>, String> {
    let mut results = Vec::new();
    if let Some(home) = dirs::home_dir() {
        scan_skills_in_dir(&home.join(".claude").join("skills"), "~/.claude/skills", &mut results);
        scan_skills_in_dir(&home.join(".codex").join("skills"), "~/.codex/skills", &mut results);
        scan_skills_in_dir(&home.join(".agents").join("skills"), "~/.agents/skills", &mut results);
        scan_skills_in_dir(&home.join(".cursor").join("skills"), "~/.cursor/skills", &mut results);
    }
    if let Some(cfg_dir) = dirs::config_dir() {
        scan_skills_in_dir(&cfg_dir.join("Claude").join("skills"), "Claude Config Skills", &mut results);
    }
    if let Some(pdir) = project_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = std::path::Path::new(pdir);
        scan_skills_in_dir(&p.join(".claude").join("skills"), ".claude/skills", &mut results);
        scan_skills_in_dir(&p.join(".codex").join("skills"), ".codex/skills", &mut results);
        scan_skills_in_dir(&p.join(".agents").join("skills"), ".agents/skills", &mut results);
        scan_skills_in_dir(&p.join(".cursor").join("skills"), ".cursor/skills", &mut results);
    }
    Ok(results)
}

// ============================================================
// 9. 内置 SSH 主机扫描、连通性测试、远程命令与一键部署
// ============================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedSshHostItem {
    pub alias: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub identity_file: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshTestResult {
    pub success: bool,
    pub elapsed_ms: u64,
    pub message: String,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshCommandResult {
    pub success: bool,
    pub exit_code: i32,
    pub elapsed_ms: u64,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshDeployResult {
    pub success: bool,
    pub elapsed_ms: u64,
    pub steps: Vec<String>,
    pub stdout: String,
    pub stderr: String,
    pub message: String,
}

fn expand_tilde_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest).to_string_lossy().to_string();
        }
    }
    trimmed.to_string()
}

fn configure_tokio_no_window(_cmd: &mut tokio::process::Command) {
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        _cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn build_platform_command(bin_name: &str) -> tokio::process::Command {
    let mut cmd = match ai_engine::resolve_executable(bin_name) {
        Some(resolved) => tokio::process::Command::new(resolved),
        None => tokio::process::Command::new(bin_name),
    };
    configure_tokio_no_window(&mut cmd);
    cmd.kill_on_drop(true);
    cmd
}

fn build_tar_command() -> tokio::process::Command {
    #[cfg(target_os = "windows")]
    {
        if let Ok(sys_root) = std::env::var("SystemRoot") {
            let bsdtar = std::path::PathBuf::from(sys_root).join("System32").join("tar.exe");
            if bsdtar.is_file() {
                let mut cmd = tokio::process::Command::new(bsdtar);
                configure_tokio_no_window(&mut cmd);
                cmd.kill_on_drop(true);
                return cmd;
            }
        }
    }
    build_platform_command("tar")
}

fn validate_ssh_target(host: &str, username: &str) -> Result<(String, String), String> {
    let clean_host = host.trim();
    let clean_user = if username.trim().is_empty() { "root" } else { username.trim() };
    if clean_host.is_empty() {
        return Err("SSH 主机地址不能为空".to_string());
    }
    let valid_user = !clean_user.starts_with('-')
        && clean_user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !valid_user {
        return Err("SSH 用户名格式非法（仅允许字母、数字、.、_、-，且不能以 - 开头）".to_string());
    }
    let is_ipv6_bracketed = clean_host.starts_with('[')
        && clean_host.ends_with(']')
        && clean_host.len() > 2
        && clean_host[1..clean_host.len() - 1]
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == ':');
    let is_hostname_or_ipv4 = !clean_host.starts_with('-')
        && clean_host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    if !is_ipv6_bracketed && !is_hostname_or_ipv4 {
        return Err("SSH 主机地址格式非法（仅允许域名、IPv4 或 [IPv6]）".to_string());
    }
    Ok((clean_host.to_string(), clean_user.to_string()))
}

fn validate_remote_dir(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() {
        return Err("远程部署目录不能为空".to_string());
    }
    if clean.starts_with('-') || clean.chars().any(|c| matches!(c, '\0' | '\n' | '\r')) {
        return Err("远程部署目录格式非法（不能以 - 开头或包含控制字符）".to_string());
    }
    Ok(clean.to_string())
}

fn validate_identity_file(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(key) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let expanded = expand_tilde_path(key);
    if expanded.chars().any(|c| matches!(c, '\'' | '"' | '\0' | '\n' | '\r')) {
        return Err("SSH 私钥路径包含非法字符（引号或控制字符）".to_string());
    }
    Ok(Some(expanded))
}

fn normalize_local_dir(raw: &str) -> Result<String, String> {
    let expanded = expand_tilde_path(raw);
    if expanded.is_empty() {
        return Err("本地项目目录不能为空".to_string());
    }
    let mut s = expanded;
    while s.len() > 1 && (s.ends_with('/') || s.ends_with('\\')) {
        let b = s.as_bytes();
        if s.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            break;
        }
        s.pop();
    }
    let path = std::path::Path::new(&s);
    if !path.exists() || !path.is_dir() {
        return Err(format!("本地项目目录不存在: {s}"));
    }
    Ok(s)
}

fn build_ssh_base_args(port: u16, identity_file: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "-p".to_string(),
        port.max(1).to_string(),
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "ConnectTimeout=8".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=accept-new".to_string(),
    ];
    if let Some(key) = identity_file.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("-i".to_string());
        args.push(expand_tilde_path(key));
    }
    args
}

#[tauri::command]
pub fn scan_local_ssh_hosts() -> Result<Vec<ScannedSshHostItem>, String> {
    let Some(home) = dirs::home_dir() else {
        return Ok(Vec::new());
    };
    let config_path = home.join(".ssh").join("config");
    let Ok(raw) = std::fs::read_to_string(&config_path) else {
        return Ok(Vec::new());
    };

    let mut results = Vec::new();
    let mut current_aliases: Vec<String> = Vec::new();
    let mut host_name: Option<String> = None;
    let mut user: Option<String> = None;
    let mut port: u16 = 22;
    let mut identity_file: Option<String> = None;

    let flush = |aliases: &mut Vec<String>,
                 hn: &mut Option<String>,
                 u: &mut Option<String>,
                 p: &mut u16,
                 id_file: &mut Option<String>,
                 dest: &mut Vec<ScannedSshHostItem>| {
        for alias in aliases.drain(..) {
            if alias.contains('*') || alias.contains('?') || alias.starts_with('!') {
                continue;
            }
            let target_host = hn.clone().unwrap_or_else(|| alias.clone());
            dest.push(ScannedSshHostItem {
                alias,
                host: target_host,
                port: (*p).max(1),
                username: u.clone().unwrap_or_else(|| "root".to_string()),
                identity_file: id_file.clone(),
            });
        }
        *hn = None;
        *u = None;
        *p = 22;
        *id_file = None;
    };

    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace() || c == '=');
        let key = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let val = parts.next().unwrap_or("").trim().trim_matches('"').trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "host" => {
                flush(&mut current_aliases, &mut host_name, &mut user, &mut port, &mut identity_file, &mut results);
                current_aliases = val.split_whitespace().map(|s| s.to_string()).collect();
            }
            "hostname" => host_name = Some(val.to_string()),
            "user" => user = Some(val.to_string()),
            "port" => {
                if let Ok(parsed) = val.parse::<u16>() {
                    port = parsed;
                }
            }
            "identityfile" => identity_file = Some(val.to_string()),
            _ => {}
        }
    }
    flush(&mut current_aliases, &mut host_name, &mut user, &mut port, &mut identity_file, &mut results);
    Ok(results)
}

#[tauri::command]
pub async fn test_ssh_host(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
) -> Result<SshTestResult, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let started = std::time::Instant::now();
    let mut cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port.unwrap_or(22), identity_file.as_deref()) {
        cmd.arg(arg);
    }
    cmd.arg(format!("{clean_user}@{clean_host}"));
    cmd.arg("echo __DEVNOTE_SSH_OK__ && uname -sr");

    let output = tokio::time::timeout(std::time::Duration::from_secs(12), cmd.output())
        .await
        .map_err(|_| "SSH 连接超时（12秒），请检查主机地址、端口与免密密钥配置".to_string())?
        .map_err(|e| format!("启动本机 ssh 命令失败: {e}"))?;

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let ok = output.status.success() && stdout.contains("__DEVNOTE_SSH_OK__");
    let msg = if ok {
        stdout
            .lines()
            .find(|l| !l.contains("__DEVNOTE_SSH_OK__"))
            .unwrap_or("SSH 免密连通正常")
            .to_string()
    } else if !stderr.is_empty() {
        stderr.clone()
    } else {
        "SSH 连接未通过验证".to_string()
    };

    Ok(SshTestResult {
        success: ok,
        elapsed_ms,
        message: msg,
        stdout,
        stderr,
    })
}

#[tauri::command]
pub async fn run_ssh_command(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    remote_command: String,
    timeout_seconds: Option<u64>,
) -> Result<SshCommandResult, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_cmd = remote_command.trim().to_string();
    if clean_cmd.is_empty() {
        return Err("远程命令不能为空".to_string());
    }
    let timeout_secs = timeout_seconds.unwrap_or(60).clamp(5, 300);
    let started = std::time::Instant::now();
    let mut cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port.unwrap_or(22), identity_file.as_deref()) {
        cmd.arg(arg);
    }
    cmd.arg(format!("{clean_user}@{clean_host}"));
    cmd.arg(&clean_cmd);

    let output = tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| format!("远程命令执行超时（{timeout_secs}秒）"))?
        .map_err(|e| format!("启动本机 ssh 命令失败: {e}"))?;

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let exit_code = output.status.code().unwrap_or(-1);
    Ok(SshCommandResult {
        success: output.status.success(),
        exit_code,
        elapsed_ms,
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

#[tauri::command]
pub async fn deploy_project_via_ssh(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    local_dir: String,
    remote_dir: String,
    exclude_patterns: Option<Vec<String>>,
    post_deploy_cmd: Option<String>,
) -> Result<SshDeployResult, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_local = normalize_local_dir(&local_dir)?;
    let clean_remote = validate_remote_dir(&remote_dir)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;

    let port_num = port.unwrap_or(22).max(1);
    let started = std::time::Instant::now();
    let mut steps = Vec::new();
    let mut stdout_acc = Vec::new();
    let mut stderr_acc = Vec::new();
    let target = format!("{clean_user}@{clean_host}");

    // Step 1: Ensure remote directory exists
    let safe_remote = clean_remote.replace('\'', "'\\''");
    let mut mkdir_cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port_num, clean_key.as_deref()) {
        mkdir_cmd.arg(arg);
    }
    mkdir_cmd.arg("--").arg(&target);
    mkdir_cmd.arg(format!("mkdir -p -- '{safe_remote}'"));
    let mkdir_out = tokio::time::timeout(std::time::Duration::from_secs(20), mkdir_cmd.output())
        .await
        .map_err(|_| "创建远程目录超时".to_string())?
        .map_err(|e| format!("执行 ssh mkdir 失败: {e}"))?;
    if !mkdir_out.status.success() {
        let err = String::from_utf8_lossy(&mkdir_out.stderr).trim().to_string();
        return Ok(SshDeployResult {
            success: false,
            elapsed_ms: started.elapsed().as_millis() as u64,
            steps: vec![format!("失败：准备远程目录 {clean_remote}")],
            stdout: String::from_utf8_lossy(&mkdir_out.stdout).trim().to_string(),
            stderr: err.clone(),
            message: format!("创建远程目录失败：{err}"),
        });
    }
    steps.push(format!("已准备远程目录：{clean_remote}"));

    // Step 2: Sync project files — prefer rsync on Unix, fall back to tar+ssh on Windows where rsync is absent
    let excludes = exclude_patterns.unwrap_or_else(|| {
        vec![
            "node_modules".to_string(),
            ".git".to_string(),
            "target".to_string(),
            ".DS_Store".to_string(),
        ]
    });
    let use_rsync = cfg!(not(target_os = "windows")) && ai_engine::resolve_executable("rsync").is_some();

    if use_rsync {
        let ssh_bin = ai_engine::resolve_executable("ssh")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "ssh".to_string());
        let mut ssh_transport = format!(
            "'{ssh_bin}' -p {port_num} -o BatchMode=yes -o ConnectTimeout=10 -o StrictHostKeyChecking=accept-new"
        );
        if let Some(ref key_path) = clean_key {
            ssh_transport.push_str(&format!(" -i '{key_path}'"));
        }

        let mut rsync_cmd = build_platform_command("rsync");
        rsync_cmd.arg("-avz").arg("--delete").arg("--protect-args");
        for pat in &excludes {
            let p = pat.trim();
            if !p.is_empty() && !p.contains('\0') {
                rsync_cmd.arg(format!("--exclude={p}"));
            }
        }
        rsync_cmd.arg("-e").arg(&ssh_transport);
        rsync_cmd.arg("--");
        let local_src = if clean_local.ends_with('/') { clean_local.clone() } else { format!("{clean_local}/") };
        rsync_cmd.arg(&local_src);
        rsync_cmd.arg(format!("{target}:{clean_remote}"));

        let rsync_out = tokio::time::timeout(std::time::Duration::from_secs(180), rsync_cmd.output())
            .await
            .map_err(|_| "rsync 文件同步超时（180秒）".to_string())?
            .map_err(|e| format!("启动本机 rsync 命令失败: {e}"))?;

        let rsync_stdout = String::from_utf8_lossy(&rsync_out.stdout).trim().to_string();
        let rsync_stderr = String::from_utf8_lossy(&rsync_out.stderr).trim().to_string();
        if !rsync_stdout.is_empty() {
            stdout_acc.push(format!("[rsync]\n{rsync_stdout}"));
        }
        if !rsync_stderr.is_empty() {
            stderr_acc.push(format!("[rsync]\n{rsync_stderr}"));
        }
        if !rsync_out.status.success() {
            return Ok(SshDeployResult {
                success: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                steps,
                stdout: stdout_acc.join("\n\n"),
                stderr: stderr_acc.join("\n\n"),
                message: format!("文件同步失败：{rsync_stderr}"),
            });
        }
        steps.push("已完成 rsync 增量文件同步".to_string());
    } else {
        // Cross-platform fallback (Windows 10/11 built-in System32\tar.exe + ssh.exe)
        let mut tar_cmd = build_tar_command();
        tar_cmd.arg("-czf").arg("-");
        for pat in &excludes {
            let p = pat.trim();
            if !p.is_empty() && !p.contains('\0') {
                tar_cmd.arg(format!("--exclude={p}"));
            }
        }
        tar_cmd.arg("-C").arg(&clean_local).arg(".");
        let tar_out = tokio::time::timeout(std::time::Duration::from_secs(120), tar_cmd.output())
            .await
            .map_err(|_| "本地 tar 打包超时（120秒）".to_string())?
            .map_err(|e| format!("启动本机 tar 打包失败（请确认系统已自带 tar）: {e}"))?;
        if !tar_out.status.success() {
            let err = String::from_utf8_lossy(&tar_out.stderr).trim().to_string();
            return Ok(SshDeployResult {
                success: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                steps,
                stdout: stdout_acc.join("\n\n"),
                stderr: err.clone(),
                message: format!("本地打包失败：{err}"),
            });
        }

        let mut upload_cmd = build_platform_command("ssh");
        for arg in build_ssh_base_args(port_num, clean_key.as_deref()) {
            upload_cmd.arg(arg);
        }
        upload_cmd.arg("--").arg(&target);
        upload_cmd.arg(format!("tar -xzf - -C '{safe_remote}'"));
        upload_cmd
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = upload_cmd
            .spawn()
            .map_err(|e| format!("启动 ssh 传输进程失败: {e}"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法获取 ssh stdin 管道".to_string())?;
        let payload = tar_out.stdout;
        let (write_res, wait_res) = tokio::time::timeout(
            std::time::Duration::from_secs(180),
            async move {
                let write_fut = async move {
                    use tokio::io::AsyncWriteExt;
                    let res = stdin.write_all(&payload).await;
                    let _ = stdin.shutdown().await;
                    drop(stdin);
                    res
                };
                tokio::join!(write_fut, child.wait_with_output())
            },
        )
        .await
        .map_err(|_| "SSH tar 流式上传超时（180秒）".to_string())?;
        let up_out = wait_res.map_err(|e| format!("等待 ssh 传输完成失败: {e}"))?;
        let up_stdout = String::from_utf8_lossy(&up_out.stdout).trim().to_string();
        let up_stderr = String::from_utf8_lossy(&up_out.stderr).trim().to_string();
        if !up_stdout.is_empty() {
            stdout_acc.push(format!("[tar+ssh]\n{up_stdout}"));
        }
        if !up_stderr.is_empty() {
            stderr_acc.push(format!("[tar+ssh]\n{up_stderr}"));
        }
        if !up_out.status.success() || write_res.is_err() {
            let err_detail = if !up_stderr.is_empty() {
                up_stderr.clone()
            } else if let Err(e) = write_res {
                format!("向 ssh 写入压缩包失败: {e}")
            } else {
                "SSH 流式传输异常退出".to_string()
            };
            return Ok(SshDeployResult {
                success: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                steps,
                stdout: stdout_acc.join("\n\n"),
                stderr: stderr_acc.join("\n\n"),
                message: format!("SSH 流式传输失败：{err_detail}"),
            });
        }
        steps.push("已完成 tar+ssh 跨平台文件同步（兼容 Windows 无 rsync 环境）".to_string());
    }

    // Step 3: Optional remote post-deploy command
    if let Some(post_cmd) = post_deploy_cmd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let mut post = build_platform_command("ssh");
        for arg in build_ssh_base_args(port_num, clean_key.as_deref()) {
            post.arg(arg);
        }
        post.arg("--").arg(&target);
        post.arg(format!("cd -- '{safe_remote}' && {post_cmd}"));

        let post_out = tokio::time::timeout(std::time::Duration::from_secs(180), post.output())
            .await
            .map_err(|_| "部署后远程命令执行超时（180秒）".to_string())?
            .map_err(|e| format!("执行部署后远程命令失败: {e}"))?;

        let post_stdout = String::from_utf8_lossy(&post_out.stdout).trim().to_string();
        let post_stderr = String::from_utf8_lossy(&post_out.stderr).trim().to_string();
        if !post_stdout.is_empty() {
            stdout_acc.push(format!("[post-deploy]\n{post_stdout}"));
        }
        if !post_stderr.is_empty() {
            stderr_acc.push(format!("[post-deploy]\n{post_stderr}"));
        }
        if !post_out.status.success() {
            steps.push(format!("失败：部署后命令退出异常 ({post_cmd})"));
            return Ok(SshDeployResult {
                success: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                steps,
                stdout: stdout_acc.join("\n\n"),
                stderr: stderr_acc.join("\n\n"),
                message: format!("部署后远程命令失败：{post_stderr}"),
            });
        }
        steps.push(format!("已执行部署后命令：{post_cmd}"));
    }

    Ok(SshDeployResult {
        success: true,
        elapsed_ms: started.elapsed().as_millis() as u64,
        steps,
        stdout: stdout_acc.join("\n\n"),
        stderr: stderr_acc.join("\n\n"),
        message: format!("已成功部署至 {target}:{clean_remote}"),
    })
}

// =====================================================================
// Module A: Git Workspace (Diff / Checkpoint / Worktree) & @Mentions
// =====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitChangedFile {
    pub path: String,
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    pub untracked: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitWorkspaceStatus {
    pub is_git_repo: bool,
    pub repo_root: String,
    pub branch: String,
    pub files: Vec<GitChangedFile>,
    pub clean: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCheckpointInfo {
    pub id: String,
    pub label: String,
    pub ref_name: String,
    pub commit_hash: String,
    pub branch: String,
    pub file_count: usize,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitWorktreeItem {
    pub path: String,
    pub branch: String,
    pub head: String,
    pub is_main: bool,
}

fn is_sensitive_workspace_path(rel_path: &str) -> bool {
    let lower = rel_path.replace('\\', "/").to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.ends_with(".key")
        || file_name.ends_with(".pem")
        || file_name.ends_with(".p12")
        || file_name.ends_with(".pfx")
        || file_name == "id_rsa"
        || file_name == "id_ed25519"
        || file_name.contains("secret")
        || file_name.contains("credential")
}

fn validate_rel_repo_path(rel_path: &str) -> Result<String, String> {
    let clean = rel_path.trim().replace('\\', "/");
    if clean.is_empty()
        || clean.starts_with('/')
        || clean.starts_with('-')
        || clean.contains("..")
        || clean.chars().any(|c| matches!(c, '\0' | '\n' | '\r'))
    {
        return Err("文件路径格式非法或越界".to_string());
    }
    Ok(clean)
}

fn validate_git_branch_name(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty()
        || clean.starts_with('-')
        || clean.starts_with('.')
        || clean.ends_with('.')
        || clean.contains("..")
        || clean.contains("@{")
        || clean.chars().any(|c| {
            c.is_whitespace() || matches!(c, '\0' | '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
    {
        return Err("分支名称格式非法（不能含空格、.. 或特殊字符）".to_string());
    }
    Ok(clean.to_string())
}

async fn run_git_cmd(repo_dir: &str, args: &[&str], timeout_secs: u64) -> Result<std::process::Output, String> {
    let mut cmd = build_platform_command("git");
    cmd.current_dir(repo_dir);
    for a in args {
        cmd.arg(a);
    }
    tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| format!("git 命令执行超时（{timeout_secs}秒）"))?
        .map_err(|e| format!("启动 git 失败（请确认已安装 git）: {e}"))
}

#[tauri::command]
pub async fn git_workspace_status(repo_dir: String) -> Result<GitWorkspaceStatus, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let check = run_git_cmd(&clean_dir, &["rev-parse", "--show-toplevel"], 10).await?;
    if !check.status.success() {
        return Ok(GitWorkspaceStatus {
            is_git_repo: false,
            repo_root: clean_dir,
            branch: String::new(),
            files: Vec::new(),
            clean: true,
        });
    }
    let repo_root = String::from_utf8_lossy(&check.stdout).trim().to_string();
    let branch_out = run_git_cmd(&repo_root, &["rev-parse", "--abbrev-ref", "HEAD"], 10).await?;
    let branch = String::from_utf8_lossy(&branch_out.stdout).trim().to_string();

    let status_out = run_git_cmd(&repo_root, &["status", "--porcelain=v1", "-uall"], 15).await?;
    let numstat_out = run_git_cmd(&repo_root, &["diff", "--numstat"], 15).await?;
    let mut stats_map: std::collections::HashMap<String, (u32, u32)> = std::collections::HashMap::new();
    for line in String::from_utf8_lossy(&numstat_out.stdout).lines() {
        let mut parts = line.split('\t');
        let add = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        let del = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        if let Some(p) = parts.next() {
            stats_map.insert(p.trim().to_string(), (add, del));
        }
    }

    let mut files = Vec::new();
    for line in String::from_utf8_lossy(&status_out.stdout).lines() {
        if line.len() < 4 {
            continue;
        }
        let code = &line[0..2];
        let raw_path = line[3..].trim();
        let file_path = raw_path
            .rsplit(" -> ")
            .next()
            .unwrap_or(raw_path)
            .trim_matches('"')
            .to_string();
        let untracked = code == "??";
        let status = if untracked {
            "U".to_string()
        } else if code.contains('D') {
            "D".to_string()
        } else if code.contains('A') {
            "A".to_string()
        } else if code.contains('R') {
            "R".to_string()
        } else {
            "M".to_string()
        };
        let (additions, deletions) = stats_map.get(&file_path).copied().unwrap_or((0, 0));
        files.push(GitChangedFile {
            path: file_path,
            status,
            additions,
            deletions,
            untracked,
        });
    }

    let clean = files.is_empty();
    Ok(GitWorkspaceStatus {
        is_git_repo: true,
        repo_root,
        branch,
        files,
        clean,
    })
}

#[tauri::command]
pub async fn git_file_diff(repo_dir: String, file_path: Option<String>) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    if let Some(fp) = file_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let rel = validate_rel_repo_path(fp)?;
        if is_sensitive_workspace_path(&rel) {
            return Err("出于安全策略，已拦截敏感文件的 Diff 预览".to_string());
        }
        let out = run_git_cmd(&clean_dir, &["diff", "HEAD", "--", &rel], 15).await?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        if !text.trim().is_empty() {
            return Ok(text.chars().take(65_536).collect());
        }
        let staged = run_git_cmd(&clean_dir, &["diff", "--cached", "--", &rel], 15).await?;
        let staged_text = String::from_utf8_lossy(&staged.stdout).to_string();
        if !staged_text.trim().is_empty() {
            return Ok(staged_text.chars().take(65_536).collect());
        }
        let full = std::path::Path::new(&clean_dir).join(&rel);
        if full.is_file() {
            let bytes = std::fs::read(&full).map_err(|e| format!("读取未跟踪文件失败: {e}"))?;
            let preview: String = String::from_utf8_lossy(&bytes).chars().take(32_000).collect();
            let diff_lines: Vec<String> = preview.lines().map(|l| format!("+{l}")).collect();
            return Ok(format!(
                "--- /dev/null\n+++ b/{rel}\n@@ -0,0 +1,{} @@\n{}",
                diff_lines.len(),
                diff_lines.join("\n")
            ));
        }
        return Ok(String::new());
    }

    let out = run_git_cmd(&clean_dir, &["diff", "HEAD"], 20).await?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    Ok(text.chars().take(65_536).collect())
}

#[tauri::command]
pub async fn git_create_checkpoint(repo_dir: String, label: Option<String>) -> Result<GitCheckpointInfo, String> {
    let status = git_workspace_status(repo_dir).await?;
    if !status.is_git_repo {
        return Err("当前目录不是 Git 仓库，无法创建 Checkpoint".to_string());
    }
    let id = format!("cp-{}", chrono::Utc::now().timestamp_millis());
    let ref_name = format!("refs/devnote/checkpoints/{id}");
    let clean_label = label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("编码前自动快照")
        .to_string();

    let stash_out = run_git_cmd(&status.repo_root, &["stash", "create", &clean_label], 20).await?;
    let mut commit_hash = String::from_utf8_lossy(&stash_out.stdout).trim().to_string();
    if commit_hash.is_empty() {
        let head_out = run_git_cmd(&status.repo_root, &["rev-parse", "HEAD"], 10).await?;
        if !head_out.status.success() {
            return Err("当前仓库尚无初始提交，无法创建 Checkpoint".to_string());
        }
        commit_hash = String::from_utf8_lossy(&head_out.stdout).trim().to_string();
    }

    let upd = run_git_cmd(&status.repo_root, &["update-ref", &ref_name, &commit_hash], 10).await?;
    if !upd.status.success() {
        return Err(format!("保存快照引用失败: {}", String::from_utf8_lossy(&upd.stderr)));
    }

    Ok(GitCheckpointInfo {
        id,
        label: clean_label,
        ref_name,
        commit_hash,
        branch: status.branch,
        file_count: status.files.len(),
        created_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[tauri::command]
pub async fn git_restore_checkpoint(repo_dir: String, ref_name: String) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let clean_ref = ref_name.trim();
    if !clean_ref.starts_with("refs/devnote/checkpoints/")
        || clean_ref.contains("..")
        || clean_ref.chars().any(char::is_whitespace)
    {
        return Err("无效的 Checkpoint 引用".to_string());
    }
    let verify = run_git_cmd(&clean_dir, &["rev-parse", "--verify", clean_ref], 10).await?;
    if !verify.status.success() {
        return Err("该 Checkpoint 引用在本地仓库中已不存在".to_string());
    }

    let is_stash = run_git_cmd(&clean_dir, &["rev-parse", "--verify", &format!("{clean_ref}^2")], 10)
        .await
        .map(|o| o.status.success())
        .unwrap_or(false);

    if is_stash {
        let reset = run_git_cmd(&clean_dir, &["reset", "--hard", "HEAD"], 20).await?;
        if !reset.status.success() {
            return Err(format!("重置工作区失败: {}", String::from_utf8_lossy(&reset.stderr)));
        }
        let apply = run_git_cmd(&clean_dir, &["stash", "apply", clean_ref], 20).await?;
        if !apply.status.success() {
            return Err(format!("应用快照差异失败: {}", String::from_utf8_lossy(&apply.stderr)));
        }
    } else {
        let reset = run_git_cmd(&clean_dir, &["reset", "--hard", clean_ref], 20).await?;
        if !reset.status.success() {
            return Err(format!("回滚快照提交失败: {}", String::from_utf8_lossy(&reset.stderr)));
        }
    }
    Ok("已成功回滚至指定 Checkpoint 快照".to_string())
}

#[tauri::command]
pub async fn git_list_worktrees(repo_dir: String) -> Result<Vec<GitWorktreeItem>, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let out = run_git_cmd(&clean_dir, &["worktree", "list", "--porcelain"], 15).await?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let mut cur_path = String::new();
    let mut cur_head = String::new();
    let mut cur_branch = String::new();

    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            if !cur_path.is_empty() {
                items.push(GitWorktreeItem {
                    path: std::mem::take(&mut cur_path),
                    branch: if cur_branch.is_empty() { "(detached)".to_string() } else { std::mem::take(&mut cur_branch) },
                    head: std::mem::take(&mut cur_head),
                    is_main: items.is_empty(),
                });
            }
            cur_path = p.trim().to_string();
        } else if let Some(h) = line.strip_prefix("HEAD ") {
            cur_head = h.trim().chars().take(8).collect();
        } else if let Some(b) = line.strip_prefix("branch ") {
            cur_branch = b.trim().trim_start_matches("refs/heads/").to_string();
        }
    }
    if !cur_path.is_empty() {
        items.push(GitWorktreeItem {
            path: cur_path,
            branch: if cur_branch.is_empty() { "(detached)".to_string() } else { cur_branch },
            head: cur_head,
            is_main: items.is_empty(),
        });
    }
    Ok(items)
}

#[tauri::command]
pub async fn git_create_worktree(repo_dir: String, branch_name: String) -> Result<GitWorktreeItem, String> {
    let status = git_workspace_status(repo_dir).await?;
    if !status.is_git_repo {
        return Err("当前目录不是 Git 仓库".to_string());
    }
    let clean_branch = validate_git_branch_name(&branch_name)?;
    let root_path = std::path::Path::new(&status.repo_root);
    let parent = root_path
        .parent()
        .ok_or_else(|| "无法解析仓库父目录".to_string())?;
    let repo_name = root_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repo");
    let safe_folder = clean_branch.replace('/', "-");
    let wt_dir = parent.join(format!("{repo_name}-worktrees")).join(&safe_folder);
    if let Some(wt_parent) = wt_dir.parent() {
        std::fs::create_dir_all(wt_parent).map_err(|e| format!("创建 worktree 父目录失败: {e}"))?;
    }
    let wt_str = wt_dir.to_string_lossy().to_string();

    let branch_exists = run_git_cmd(
        &status.repo_root,
        &["show-ref", "--verify", "--quiet", &format!("refs/heads/{clean_branch}")],
        10,
    )
    .await
    .map(|o| o.status.success())
    .unwrap_or(false);

    let add_out = if branch_exists {
        run_git_cmd(&status.repo_root, &["worktree", "add", &wt_str, &clean_branch], 30).await?
    } else {
        run_git_cmd(&status.repo_root, &["worktree", "add", "-b", &clean_branch, &wt_str], 30).await?
    };
    if !add_out.status.success() {
        return Err(format!("创建 Worktree 失败: {}", String::from_utf8_lossy(&add_out.stderr).trim()));
    }

    Ok(GitWorktreeItem {
        path: wt_str,
        branch: clean_branch,
        head: "HEAD".to_string(),
        is_main: false,
    })
}

#[tauri::command]
pub async fn git_remove_worktree(repo_dir: String, worktree_path: String, force: Option<bool>) -> Result<String, String> {
    let status = git_workspace_status(repo_dir).await?;
    if !status.is_git_repo {
        return Err("当前目录不是 Git 仓库".to_string());
    }
    let clean_wt = normalize_local_dir(&worktree_path)?;
    if clean_wt == status.repo_root {
        return Err("不能删除主工作树目录".to_string());
    }
    let out = if force.unwrap_or(false) {
        run_git_cmd(&status.repo_root, &["worktree", "remove", "--force", &clean_wt], 20).await?
    } else {
        run_git_cmd(&status.repo_root, &["worktree", "remove", &clean_wt], 20).await?
    };
    if !out.status.success() {
        return Err(format!("删除 Worktree 失败: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok("已安全移除 Worktree".to_string())
}

#[tauri::command]
pub async fn git_commit_all(repo_dir: String, message: String) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let clean_msg = message.trim();
    if clean_msg.is_empty() {
        return Err("提交信息不能为空".to_string());
    }
    let add = run_git_cmd(&clean_dir, &["add", "-A"], 20).await?;
    if !add.status.success() {
        return Err(format!("git add 失败: {}", String::from_utf8_lossy(&add.stderr).trim()));
    }
    let commit = run_git_cmd(&clean_dir, &["commit", "-m", clean_msg], 20).await?;
    if !commit.status.success() {
        let err = String::from_utf8_lossy(&commit.stderr).trim().to_string();
        let out = String::from_utf8_lossy(&commit.stdout).trim().to_string();
        return Err(format!("git commit 失败: {}", if !err.is_empty() { err } else { out }));
    }
    Ok(String::from_utf8_lossy(&commit.stdout).trim().to_string())
}

#[tauri::command]
pub async fn git_discard_file(repo_dir: String, file_path: String, untracked: Option<bool>) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&repo_dir)?;
    let rel = validate_rel_repo_path(&file_path)?;
    if untracked.unwrap_or(false) {
        let root_canon = std::fs::canonicalize(&clean_dir).map_err(|e| format!("解析仓库目录失败: {e}"))?;
        let target = root_canon.join(&rel);
        let target_canon = std::fs::canonicalize(&target).map_err(|e| format!("解析目标文件失败: {e}"))?;
        if !target_canon.starts_with(&root_canon) {
            return Err("目标路径越界，已拒绝删除".to_string());
        }
        std::fs::remove_file(&target_canon).map_err(|e| format!("删除未跟踪文件失败: {e}"))?;
        return Ok(format!("已删除未跟踪文件 {rel}"));
    }
    let out = run_git_cmd(&clean_dir, &["checkout", "--", &rel], 15).await?;
    if !out.status.success() {
        return Err(format!("丢弃改动失败: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(format!("已恢复文件 {rel}"))
}

#[tauri::command]
pub fn list_workspace_files_for_mention(project_dir: String, max_files: Option<usize>) -> Result<Vec<String>, String> {
    let clean_dir = normalize_local_dir(&project_dir)?;
    let root = std::path::PathBuf::from(&clean_dir);
    let limit = max_files.unwrap_or(450).clamp(50, 1200);
    let ignore_dirs = [
        ".git", "node_modules", "target", "dist", "build", ".next", ".nuxt",
        ".venv", "venv", "__pycache__", ".idea", ".vscode", "out", "coverage",
    ];
    let mut results = Vec::new();
    let mut stack = vec![root.clone()];

    while let Some(dir) = stack.pop() {
        if results.len() >= limit {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if results.len() >= limit {
                break;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !ignore_dirs.iter().any(|ig| ig.eq_ignore_ascii_case(&name)) {
                    stack.push(path);
                }
            } else if path.is_file() {
                if let Ok(rel) = path.strip_prefix(&root) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if !is_sensitive_workspace_path(&rel_str) {
                        results.push(rel_str);
                    }
                }
            }
        }
    }
    results.sort();
    Ok(results)
}

#[tauri::command]
pub fn read_workspace_file_for_mention(project_dir: String, rel_path: String) -> Result<String, String> {
    let clean_dir = normalize_local_dir(&project_dir)?;
    let rel = validate_rel_repo_path(&rel_path)?;
    if is_sensitive_workspace_path(&rel) {
        return Err("安全策略拦截：禁止将敏感文件（.env / 密钥 / 凭证）注入对话上下文".to_string());
    }
    let root_canon = std::fs::canonicalize(&clean_dir).map_err(|e| format!("解析项目目录失败: {e}"))?;
    let full = root_canon.join(&rel);
    let target_canon = std::fs::canonicalize(&full).map_err(|e| format!("读取引用文件失败: {e}"))?;
    if !target_canon.starts_with(&root_canon) || !target_canon.is_file() {
        return Err("目标文件不存在或超出项目根目录范围".to_string());
    }
    let bytes = std::fs::read(&target_canon).map_err(|e| format!("读取文件内容失败: {e}"))?;
    let max_bytes = 48 * 1024;
    if bytes.len() > max_bytes {
        let snippet = String::from_utf8_lossy(&bytes[..max_bytes]).to_string();
        Ok(format!("{snippet}\n\n... [文件过大，已安全截断至 48KB]"))
    } else {
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }
}

// =====================================================================
// Module B: Live MCP Client (JSON-RPC 2.0 tools/list & tools/call)
// =====================================================================

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct McpToolDef {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpProbeResult {
    pub success: bool,
    pub server_name: String,
    pub tools: Vec<McpToolDef>,
    pub elapsed_ms: u64,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolCallResult {
    pub success: bool,
    pub is_error: bool,
    pub content: String,
    pub elapsed_ms: u64,
}

fn parse_mcp_tools_from_response(val: &serde_json::Value) -> Vec<McpToolDef> {
    let Some(arr) = val.get("result").and_then(|r| r.get("tools")).and_then(|t| t.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let description = item
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .to_string();
            let input_schema = item
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({ "type": "object", "properties": {} }));
            Some(McpToolDef {
                name,
                description,
                input_schema,
            })
        })
        .collect()
}

async fn run_mcp_stdio_session(
    command: &str,
    args: &[String],
    env_map: &std::collections::HashMap<String, String>,
    requests: Vec<serde_json::Value>,
    target_id: i64,
) -> Result<serde_json::Value, String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let clean_cmd = command.trim();
    if clean_cmd.is_empty() {
        return Err("MCP stdio 启动命令不能为空".to_string());
    }
    let mut cmd = build_platform_command(clean_cmd);
    for a in args {
        cmd.arg(a);
    }
    for (k, v) in env_map {
        cmd.env(k, v);
    }
    cmd.stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 MCP 服务进程 `{clean_cmd}` 失败: {e}"))?;
    let mut stdin = child.stdin.take().ok_or_else(|| "无法打开 MCP stdin".to_string())?;
    let stdout = child.stdout.take().ok_or_else(|| "无法打开 MCP stdout".to_string())?;

    let mut payload = String::new();
    for req in requests {
        payload.push_str(&req.to_string());
        payload.push('\n');
    }
    let write_task = tokio::spawn(async move {
        let _ = stdin.write_all(payload.as_bytes()).await;
        let _ = stdin.flush().await;
        tokio::time::sleep(std::time::Duration::from_secs(12)).await;
    });

    let mut reader = BufReader::new(stdout).lines();
    let res = tokio::time::timeout(std::time::Duration::from_secs(15), async {
        while let Ok(Some(line)) = reader.next_line().await {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if val.get("id").and_then(|v| v.as_i64()) == Some(target_id) {
                    return Ok(val);
                }
            }
        }
        Err("MCP 进程已退出，未收到目标 JSON-RPC 响应".to_string())
    })
    .await
    .map_err(|_| "MCP 握手或调用超时（15秒）".to_string())?;

    write_task.abort();
    let _ = child.kill().await;
    res
}

#[tauri::command]
pub async fn probe_mcp_server(
    transport: String,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    env: Option<std::collections::HashMap<String, String>>,
) -> Result<McpProbeResult, String> {
    let started = std::time::Instant::now();
    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "DevNote Studio", "version": "1.5.1" }
        }
    });
    let notify_req = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let list_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });

    let response = if transport.eq_ignore_ascii_case("stdio") {
        let cmd_str = command.unwrap_or_default();
        run_mcp_stdio_session(
            &cmd_str,
            &args.unwrap_or_default(),
            &env.unwrap_or_default(),
            vec![init_req, notify_req, list_req],
            2,
        )
        .await?
    } else {
        let endpoint = url.unwrap_or_default().trim().to_string();
        if endpoint.is_empty() {
            return Err("HTTP/SSE MCP 服务地址不能为空".to_string());
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
        let _ = client.post(&endpoint).json(&init_req).send().await;
        let resp = client
            .post(&endpoint)
            .json(&list_req)
            .send()
            .await
            .map_err(|e| format!("请求远程 MCP 服务失败: {e}"))?;
        let text = resp.text().await.map_err(|e| format!("读取 MCP 响应失败: {e}"))?;
        serde_json::from_str::<serde_json::Value>(&text)
            .map_err(|e| format!("解析 MCP JSON-RPC 响应失败: {e}"))?
    };

    let elapsed_ms = started.elapsed().as_millis() as u64;
    if let Some(err_obj) = response.get("error") {
        return Ok(McpProbeResult {
            success: false,
            server_name: String::new(),
            tools: Vec::new(),
            elapsed_ms,
            message: format!("MCP 返回错误: {err_obj}"),
        });
    }
    let tools = parse_mcp_tools_from_response(&response);
    Ok(McpProbeResult {
        success: true,
        server_name: String::new(),
        message: format!("探测成功，发现 {} 个可用工具", tools.len()),
        tools,
        elapsed_ms,
    })
}

#[tauri::command]
pub async fn call_mcp_tool(
    transport: String,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    env: Option<std::collections::HashMap<String, String>>,
    tool_name: String,
    arguments_json: Option<String>,
) -> Result<McpToolCallResult, String> {
    let started = std::time::Instant::now();
    let clean_tool = tool_name.trim();
    if clean_tool.is_empty() {
        return Err("工具名称不能为空".to_string());
    }
    let parsed_args: serde_json::Value = match arguments_json.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => serde_json::from_str(raw).map_err(|e| format!("工具参数 JSON 格式非法: {e}"))?,
        None => serde_json::json!({}),
    };

    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "DevNote Studio", "version": "1.5.1" }
        }
    });
    let notify_req = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let call_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": clean_tool,
            "arguments": parsed_args
        }
    });

    let response = if transport.eq_ignore_ascii_case("stdio") {
        run_mcp_stdio_session(
            &command.unwrap_or_default(),
            &args.unwrap_or_default(),
            &env.unwrap_or_default(),
            vec![init_req, notify_req, call_req],
            3,
        )
        .await?
    } else {
        let endpoint = url.unwrap_or_default().trim().to_string();
        if endpoint.is_empty() {
            return Err("HTTP/SSE MCP 服务地址不能为空".to_string());
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
        let resp = client
            .post(&endpoint)
            .json(&call_req)
            .send()
            .await
            .map_err(|e| format!("调用远程 MCP 工具失败: {e}"))?;
        let text = resp.text().await.map_err(|e| format!("读取工具响应失败: {e}"))?;
        serde_json::from_str::<serde_json::Value>(&text)
            .map_err(|e| format!("解析工具响应失败: {e}"))?
    };

    let elapsed_ms = started.elapsed().as_millis() as u64;
    if let Some(err_obj) = response.get("error") {
        return Ok(McpToolCallResult {
            success: false,
            is_error: true,
            content: serde_json::to_string_pretty(err_obj).unwrap_or_else(|_| err_obj.to_string()),
            elapsed_ms,
        });
    }
    let result = response.get("result").cloned().unwrap_or(serde_json::Value::Null);
    let is_error = result.get("isError").and_then(|v| v.as_bool()).unwrap_or(false);
    let content = if let Some(arr) = result.get("content").and_then(|c| c.as_array()) {
        arr.iter()
            .filter_map(|item| item.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string())
    };
    Ok(McpToolCallResult {
        success: !is_error,
        is_error,
        content,
        elapsed_ms,
    })
}

// =====================================================================
// Module C: SSH Remote File Browser (list / preview / upload)
// =====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRemoteEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: String,
    pub permissions: String,
    pub modified: String,
}

#[tauri::command]
pub async fn list_ssh_dir(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    remote_path: Option<String>,
) -> Result<Vec<SshRemoteEntry>, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;
    let path_str = remote_path.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("~");
    let safe_path = if path_str == "~" {
        "~".to_string()
    } else {
        let valid = validate_remote_dir(path_str)?;
        format!("'{}'", valid.replace('\'', "'\\''"))
    };

    let mut cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port.unwrap_or(22), clean_key.as_deref()) {
        cmd.arg(arg);
    }
    cmd.arg("--").arg(format!("{clean_user}@{clean_host}"));
    cmd.arg(format!("ls -la -- {safe_path}"));

    let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| "列出远程目录超时（15秒）".to_string())?
        .map_err(|e| format!("执行 ssh ls 失败: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }

    let mut entries = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("total ") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 9 {
            continue;
        }
        let perms = parts[0];
        let size = parts[4];
        let modified = format!("{} {} {}", parts[5], parts[6], parts[7]);
        let name = parts[8..].join(" ");
        if name == "." || name == ".." {
            continue;
        }
        entries.push(SshRemoteEntry {
            name,
            is_dir: perms.starts_with('d'),
            size: size.to_string(),
            permissions: perms.to_string(),
            modified,
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(entries)
}

#[tauri::command]
pub async fn read_ssh_file(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    remote_path: String,
) -> Result<String, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;
    let valid_path = validate_remote_dir(&remote_path)?;
    let safe_path = valid_path.replace('\'', "'\\''");

    let mut cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port.unwrap_or(22), clean_key.as_deref()) {
        cmd.arg(arg);
    }
    cmd.arg("--").arg(format!("{clean_user}@{clean_host}"));
    cmd.arg(format!("head -c 65536 -- '{safe_path}'"));

    let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| "读取远程文件超时（15秒）".to_string())?
        .map_err(|e| format!("执行 ssh 读取文件失败: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[tauri::command]
pub async fn upload_file_via_ssh(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    local_file: String,
    remote_dir: String,
) -> Result<String, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;
    let valid_remote = validate_remote_dir(&remote_dir)?;
    let expanded_local = expand_tilde_path(&local_file);
    let local_p = std::path::Path::new(&expanded_local);
    if !local_p.is_file() {
        return Err(format!("本地文件不存在: {expanded_local}"));
    }

    let port_num = port.unwrap_or(22).max(1);
    let mut cmd = build_platform_command("scp");
    cmd.arg("-P")
        .arg(port_num.to_string())
        .arg("-o")
        .arg("BatchMode=yes")
        .arg("-o")
        .arg("ConnectTimeout=10")
        .arg("-o")
        .arg("StrictHostKeyChecking=accept-new");
    if let Some(ref key_path) = clean_key {
        cmd.arg("-i").arg(key_path);
    }
    cmd.arg("--")
        .arg(&expanded_local)
        .arg(format!("{clean_user}@{clean_host}:{valid_remote}/"));

    let out = tokio::time::timeout(std::time::Duration::from_secs(120), cmd.output())
        .await
        .map_err(|_| "上传文件超时（120秒）".to_string())?
        .map_err(|e| format!("启动 scp 上传失败: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("已成功上传至 {clean_user}@{clean_host}:{valid_remote}/"))
}

// =====================================================================
// Module D: Built-in Browser & Real Automated Test Runner
// =====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLinkItem {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserFetchResult {
    pub ok: bool,
    pub status: u16,
    pub final_url: String,
    pub title: String,
    pub content_type: String,
    pub text_snippet: String,
    pub html_snippet: String,
    pub links: Vec<BrowserLinkItem>,
    pub elapsed_ms: u64,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BrowserTestAction {
    pub action: String,
    pub selector: Option<String>,
    pub value: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub headers: Option<std::collections::HashMap<String, String>>,
    #[serde(default)]
    pub body: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserStepOutcome {
    pub action: String,
    pub selector: Option<String>,
    pub value: Option<String>,
    pub ok: bool,
    pub detail: String,
    pub extracted_text: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserAutomationResult {
    pub ok: bool,
    pub engine: String,
    pub url: String,
    pub final_url: String,
    pub title: String,
    pub status: u16,
    pub elapsed_ms: u64,
    pub steps: Vec<BrowserStepOutcome>,
    pub console_errors: Vec<String>,
    pub screenshot_base64: Option<String>,
    pub page_text_snippet: String,
    pub error: Option<String>,
}

fn validate_browser_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("浏览器 URL 不能为空".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:") || lower.starts_with("file:") || lower.starts_with("data:") {
        return Err("安全拦截：内置浏览器仅允许访问 http:// 或 https:// 地址".to_string());
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("http://{trimmed}"))
    }
}

fn extract_html_title(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    if let Some(start) = lower.find("<title") {
        if let Some(gt) = lower[start..].find('>') {
            let body_start = start + gt + 1;
            if let Some(end) = lower[body_start..].find("</title>") {
                return decode_xml_entities(html[body_start..body_start + end].trim());
            }
        }
    }
    String::new()
}

fn extract_html_links(html: &str, max_links: usize) -> Vec<BrowserLinkItem> {
    let mut links = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0usize;
    while links.len() < max_links && cursor < lower.len() {
        let Some(pos) = lower[cursor..].find("<a ") else {
            break;
        };
        let tag_start = cursor + pos;
        let Some(tag_end_rel) = lower[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + tag_end_rel;
        let open_tag = &html[tag_start..tag_end];
        let href = extract_attr_value(open_tag, "href").unwrap_or_default();
        let close_rel = lower[tag_end..].find("</a>").unwrap_or(0);
        let text = if close_rel > 0 {
            strip_html_to_text(&html[tag_end + 1..tag_end + close_rel])
        } else {
            String::new()
        };
        if !href.is_empty() && !href.starts_with("javascript:") {
            links.push(BrowserLinkItem {
                text: if text.is_empty() { href.clone() } else { text.chars().take(80).collect() },
                href,
            });
        }
        cursor = tag_end + 1;
    }
    links
}

fn extract_attr_value(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{attr}=");
    let pos = lower.find(&needle)?;
    let rest = tag[pos + needle.len()..].trim_start();
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(stripped[..end].to_string())
    } else if let Some(stripped) = rest.strip_prefix('\'') {
        let end = stripped.find('\'')?;
        Some(stripped[..end].to_string())
    } else {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn detect_local_chromium_bin() -> Option<String> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "google-chrome",
            "chromium",
        ]
    } else if cfg!(target_os = "windows") {
        &[
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            "chrome.exe",
            "msedge.exe",
        ]
    } else {
        &["google-chrome", "chromium", "chromium-browser", "microsoft-edge"]
    };
    for c in candidates {
        if std::path::Path::new(c).is_file() {
            return Some((*c).to_string());
        }
        if let Some(resolved) = ai_engine::resolve_executable(c) {
            return Some(resolved.to_string_lossy().to_string());
        }
    }
    None
}

fn html_matches_selector(html: &str, selector: &str) -> bool {
    let sel = selector.trim();
    if sel.is_empty() {
        return false;
    }
    let lower = html.to_ascii_lowercase();
    if let Some(id) = sel.strip_prefix('#') {
        let id_low = id.to_ascii_lowercase();
        lower.contains(&format!("id=\"{id_low}\"")) || lower.contains(&format!("id='{id_low}'"))
    } else if let Some(cls) = sel.strip_prefix('.') {
        let cls_low = cls.to_ascii_lowercase();
        lower.contains(&cls_low) && lower.contains("class=")
    } else {
        let tag_low = sel.split([' ', '>', '.', '#', '[']).next().unwrap_or(sel).to_ascii_lowercase();
        lower.contains(&format!("<{tag_low}"))
    }
}

#[tauri::command]
pub async fn browser_fetch_page(
    url: String,
    method: Option<String>,
    headers: Option<std::collections::HashMap<String, String>>,
    body: Option<String>,
    timeout_seconds: Option<u64>,
) -> Result<BrowserFetchResult, String> {
    let valid_url = validate_browser_http_url(&url)?;
    let started = std::time::Instant::now();
    let timeout = timeout_seconds.unwrap_or(15).clamp(3, 60);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout))
        .user_agent("DevNoteStudio-BuiltinBrowser/1.5")
        .build()
        .map_err(|e| format!("初始化内置浏览器客户端失败: {e}"))?;

    let m = method.unwrap_or_else(|| "GET".to_string()).to_ascii_uppercase();
    let mut req = match m.as_str() {
        "POST" => client.post(&valid_url),
        "PUT" => client.put(&valid_url),
        "DELETE" => client.delete(&valid_url),
        "HEAD" => client.head(&valid_url),
        _ => client.get(&valid_url),
    };
    if let Some(hdrs) = headers {
        for (k, v) in hdrs {
            if !k.trim().is_empty() {
                req = req.header(k.trim(), v);
            }
        }
    }
    if let Some(b) = body.filter(|s| !s.is_empty()) {
        req = req.body(b);
    }

    match req.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let ok = resp.status().is_success();
            let final_url = resp.url().to_string();
            let content_type = resp
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let raw_body = resp.text().await.unwrap_or_default();
            let title = extract_html_title(&raw_body);
            let text_snippet: String = if content_type.to_ascii_lowercase().contains("html") {
                strip_html_to_text(&raw_body).chars().take(12_000).collect()
            } else {
                raw_body.chars().take(12_000).collect()
            };
            let links = if content_type.to_ascii_lowercase().contains("html") {
                extract_html_links(&raw_body, 30)
            } else {
                Vec::new()
            };
            Ok(BrowserFetchResult {
                ok,
                status,
                final_url,
                title,
                content_type,
                text_snippet,
                html_snippet: raw_body.chars().take(16_000).collect(),
                links,
                elapsed_ms: started.elapsed().as_millis() as u64,
                error: None,
            })
        }
        Err(err) => Ok(BrowserFetchResult {
            ok: false,
            status: 0,
            final_url: valid_url,
            title: String::new(),
            content_type: String::new(),
            text_snippet: String::new(),
            html_snippet: String::new(),
            links: Vec::new(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            error: Some(format!("请求失败: {err}")),
        }),
    }
}

#[tauri::command]
pub async fn browser_run_automation(
    url: String,
    actions: Vec<BrowserTestAction>,
    headless: Option<bool>,
) -> Result<BrowserAutomationResult, String> {
    let valid_url = validate_browser_http_url(&url)?;
    let started = std::time::Instant::now();
    let _use_headless = headless.unwrap_or(true);
    let mut steps = Vec::new();
    let mut console_errors = Vec::new();
    let mut screenshot_base64: Option<String> = None;

    let fetched = browser_fetch_page(valid_url.clone(), Some("GET".to_string()), None, None, Some(15)).await?;
    let mut current_status = fetched.status;
    let mut current_final_url = fetched.final_url.clone();
    let mut current_error = fetched.error.clone();
    let mut html_content = fetched.html_snippet.clone();
    let mut text_content = fetched.text_snippet.clone();
    let mut title = fetched.title.clone();
    let mut engine = "reqwest-http".to_string();

    let wants_screenshot = actions.iter().any(|a| a.action.eq_ignore_ascii_case("screenshot"));
    if let Some(chrome_bin) = detect_local_chromium_bin() {
        engine = "chromium-headless".to_string();
        let mut dom_cmd = tokio::process::Command::new(&chrome_bin);
        configure_tokio_no_window(&mut dom_cmd);
        dom_cmd
            .kill_on_drop(true)
            .arg("--headless=new")
            .arg("--disable-gpu")
            .arg("--no-sandbox")
            .arg("--dump-dom")
            .arg(&valid_url);
        if let Ok(Ok(out)) = tokio::time::timeout(std::time::Duration::from_secs(18), dom_cmd.output()).await {
            if out.status.success() {
                let dom_str = String::from_utf8_lossy(&out.stdout).to_string();
                if !dom_str.trim().is_empty() {
                    html_content = dom_str;
                    title = extract_html_title(&html_content);
                    text_content = strip_html_to_text(&html_content).chars().take(12_000).collect();
                }
            } else {
                let err_str = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if !err_str.is_empty() {
                    console_errors.push(err_str.chars().take(300).collect());
                }
            }
        }

        if wants_screenshot {
            let tmp_png = std::env::temp_dir().join(format!(
                "devnote-browser-shot-{}.png",
                chrono::Utc::now().timestamp_millis()
            ));
            let mut shot_cmd = tokio::process::Command::new(&chrome_bin);
            configure_tokio_no_window(&mut shot_cmd);
            shot_cmd
                .kill_on_drop(true)
                .arg("--headless=new")
                .arg("--disable-gpu")
                .arg("--no-sandbox")
                .arg("--window-size=1280,800")
                .arg(format!("--screenshot={}", tmp_png.to_string_lossy()))
                .arg(&valid_url);
            if let Ok(Ok(out)) = tokio::time::timeout(std::time::Duration::from_secs(18), shot_cmd.output()).await {
                if out.status.success() && tmp_png.is_file() {
                    if let Ok(bytes) = std::fs::read(&tmp_png) {
                        use base64::Engine as _;
                        screenshot_base64 = Some(base64::engine::general_purpose::STANDARD.encode(&bytes));
                    }
                    let _ = std::fs::remove_file(&tmp_png);
                }
            }
        }
    }

    let mut all_ok = fetched.ok || !html_content.trim().is_empty();
    steps.push(BrowserStepOutcome {
        action: "goto".to_string(),
        selector: None,
        value: Some(valid_url.clone()),
        ok: all_ok,
        detail: if all_ok {
            format!("页面加载成功 (HTTP {}, 引擎: {engine})", fetched.status)
        } else {
            fetched.error.clone().unwrap_or_else(|| format!("HTTP {}", fetched.status))
        },
        extracted_text: if title.is_empty() { None } else { Some(title.clone()) },
    });

    for act in actions {
        let kind = act.action.trim().to_ascii_lowercase();
        match kind.as_str() {
            "goto" => continue,
            "wait" => {
                let ms = act
                    .value
                    .as_deref()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(300)
                    .clamp(50, 5000);
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                steps.push(BrowserStepOutcome {
                    action: "wait".to_string(),
                    selector: None,
                    value: Some(format!("{ms}ms")),
                    ok: true,
                    detail: format!("等待 {ms}ms 完成"),
                    extracted_text: None,
                });
            }
            "http_request" => {
                let req_url = act
                    .value
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&valid_url)
                    .to_string();
                let req_method = act
                    .method
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "GET".to_string())
                    .to_ascii_uppercase();
                let res = browser_fetch_page(
                    req_url.clone(),
                    Some(req_method.clone()),
                    act.headers.clone(),
                    act.body.clone(),
                    Some(15),
                )
                .await?;
                current_status = res.status;
                current_final_url = res.final_url.clone();
                current_error = res.error.clone();
                html_content = res.html_snippet.clone();
                text_content = res.text_snippet.clone();
                if !res.title.is_empty() {
                    title = res.title.clone();
                }
                if !res.ok {
                    all_ok = false;
                }
                steps.push(BrowserStepOutcome {
                    action: "http_request".to_string(),
                    selector: Some(req_method.clone()),
                    value: Some(req_url.clone()),
                    ok: res.ok,
                    detail: if res.ok {
                        format!("{req_method} {req_url} 成功 (HTTP {}, {}ms)", res.status, res.elapsed_ms)
                    } else {
                        res.error
                            .clone()
                            .unwrap_or_else(|| format!("{req_method} {req_url} 失败 (HTTP {})", res.status))
                    },
                    extracted_text: Some(res.text_snippet.chars().take(600).collect()),
                });
            }
            "assert_status" => {
                let expected = act
                    .value
                    .as_deref()
                    .and_then(|s| s.trim().parse::<u16>().ok())
                    .unwrap_or(200);
                let pass = current_status == expected;
                if !pass {
                    all_ok = false;
                }
                steps.push(BrowserStepOutcome {
                    action: "assert_status".to_string(),
                    selector: None,
                    value: Some(expected.to_string()),
                    ok: pass,
                    detail: format!("期望状态码 {expected}，实际 {}", current_status),
                    extracted_text: None,
                });
            }
            "assert_text" => {
                let needle = act.value.clone().unwrap_or_default();
                let pass = !needle.is_empty()
                    && (text_content.contains(&needle) || html_content.contains(&needle));
                if !pass {
                    all_ok = false;
                }
                steps.push(BrowserStepOutcome {
                    action: "assert_text".to_string(),
                    selector: act.selector.clone(),
                    value: Some(needle.clone()),
                    ok: pass,
                    detail: if pass {
                        format!("页面包含预期文本「{needle}」")
                    } else {
                        format!("未在页面中找到预期文本「{needle}」")
                    },
                    extracted_text: None,
                });
            }
            "assert_selector" => {
                let sel = act.selector.clone().or(act.value.clone()).unwrap_or_default();
                let pass = html_matches_selector(&html_content, &sel);
                if !pass {
                    all_ok = false;
                }
                steps.push(BrowserStepOutcome {
                    action: "assert_selector".to_string(),
                    selector: Some(sel.clone()),
                    value: None,
                    ok: pass,
                    detail: if pass {
                        format!("DOM 中命中选择器 `{sel}`")
                    } else {
                        format!("DOM 中未命中选择器 `{sel}`")
                    },
                    extracted_text: None,
                });
            }
            "extract_text" => {
                let excerpt: String = text_content.chars().take(600).collect();
                steps.push(BrowserStepOutcome {
                    action: "extract_text".to_string(),
                    selector: act.selector.clone(),
                    value: None,
                    ok: !excerpt.is_empty(),
                    detail: format!("已提取页面正文（{} 字符）", excerpt.chars().count()),
                    extracted_text: Some(excerpt),
                });
            }
            "screenshot" => {
                let has_shot = screenshot_base64.is_some();
                steps.push(BrowserStepOutcome {
                    action: "screenshot".to_string(),
                    selector: None,
                    value: None,
                    ok: has_shot,
                    detail: if has_shot {
                        "已通过本机 Headless Chromium 捕获页面截图".to_string()
                    } else {
                        "未检测到本机 Chrome/Chromium/Edge，跳过截图（HTTP 断言仍有效）".to_string()
                    },
                    extracted_text: None,
                });
            }
            other => {
                all_ok = false;
                steps.push(BrowserStepOutcome {
                    action: other.to_string(),
                    selector: act.selector.clone(),
                    value: act.value.clone(),
                    ok: false,
                    detail: format!("不支持的自动化动作 `{other}`，已标记为失败（引擎: {engine}）"),
                    extracted_text: None,
                });
            }
        }
    }

    Ok(BrowserAutomationResult {
        ok: all_ok,
        engine,
        url: valid_url,
        final_url: current_final_url,
        title,
        status: current_status,
        elapsed_ms: started.elapsed().as_millis() as u64,
        steps,
        console_errors,
        screenshot_base64,
        page_text_snippet: text_content.chars().take(2000).collect(),
        error: current_error,
    })
}

// =====================================================================
// Module E: WeChat & QQ IM Bridge (Outbound Send & Connectivity Test)
// =====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImSendResult {
    pub ok: bool,
    pub status: u16,
    pub message: String,
    pub elapsed_ms: u64,
}

#[tauri::command]
pub async fn im_send_message(
    channel: String,
    webhook_url: String,
    target_id: Option<String>,
    text: String,
    access_token: Option<String>,
) -> Result<ImSendResult, String> {
    let valid_url = validate_browser_http_url(&webhook_url)?;
    let clean_text = text.trim();
    if clean_text.is_empty() {
        return Err("发送消息内容不能为空".to_string());
    }
    let started = std::time::Instant::now();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("初始化 IM HTTP 客户端失败: {e}"))?;

    let ch = channel.trim().to_ascii_lowercase();
    let target = target_id.unwrap_or_default().trim().to_string();

    let payload = match ch.as_str() {
        "wecom" | "wechat_wecom" | "wechat" => serde_json::json!({
            "msgtype": "markdown",
            "markdown": { "content": clean_text },
            "text": { "content": clean_text },
            "toUser": target,
        }),
        "qq_onebot_group" => serde_json::json!({
            "group_id": target.parse::<i64>().unwrap_or(0),
            "message": clean_text,
        }),
        "qq" | "qq_onebot" | "qq_onebot_private" => serde_json::json!({
            "user_id": target.parse::<i64>().unwrap_or(0),
            "message": clean_text,
        }),
        _ => serde_json::json!({
            "channel": ch,
            "targetId": target,
            "content": clean_text,
        }),
    };

    let mut req = client.post(&valid_url).json(&payload);
    if let Some(tok) = access_token.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header("Authorization", format!("Bearer {tok}"));
    }

    match req.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let ok = resp.status().is_success();
            let body_txt = resp.text().await.unwrap_or_default();
            Ok(ImSendResult {
                ok,
                status,
                message: if ok {
                    format!("发送成功 (HTTP {status})")
                } else {
                    format!("发送失败 (HTTP {status}): {}", body_txt.chars().take(240).collect::<String>())
                },
                elapsed_ms: started.elapsed().as_millis() as u64,
            })
        }
        Err(err) => Ok(ImSendResult {
            ok: false,
            status: 0,
            message: format!("网络请求失败: {err}"),
            elapsed_ms: started.elapsed().as_millis() as u64,
        }),
    }
}

#[tauri::command]
pub async fn im_test_connection(
    channel: String,
    webhook_url: String,
    target_id: Option<String>,
    access_token: Option<String>,
) -> Result<ImSendResult, String> {
    im_send_message(
        channel,
        webhook_url,
        target_id,
        "DevNote Studio 连通性测试：已成功接入，可发送 /projects 查看项目、/project <序号> 切换项目、/sessions 查看会话。".to_string(),
        access_token,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    #[test]
    fn html_stripping_removes_styles_and_keeps_paragraphs() {
        let html = "<html><head><style>body{color:red}</style></head><body><h1>张三</h1><p>高级&nbsp;Java&amp;Go工程师</p></body></html>";
        let text = strip_html_to_text(html);
        assert!(text.contains("张三"));
        assert!(text.contains("高级 Java&Go工程师"));
        assert!(!text.contains("color:red"));
    }

    #[test]
    fn docx_reader_extracts_paragraphs_and_decodes_entities() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip_writer = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zip_writer.start_file("word/document.xml", opts).unwrap();
            let xml = r#"<?xml version="1.0" encoding="UTF-8"?><w:document><w:body><w:p><w:r><w:t>李四</w:t></w:r></w:p><w:p><w:r><w:t>Rust &amp; Tauri</w:t></w:r></w:p></w:body></w:document>"#;
            zip_writer.write_all(xml.as_bytes()).unwrap();
            zip_writer.finish().unwrap();
        }
        buf.set_position(0);
        let text = extract_docx_text_from_reader(buf).unwrap();
        assert_eq!(text, "李四\nRust & Tauri");
    }

    #[test]
    fn dir_detection_collects_existing_directories() {
        let tmp = std::env::temp_dir();
        let tmp_str = tmp.to_string_lossy().to_string();
        let msg = format!("请扫描一下 {} 和 /definitely/nonexistent/path_12345", tmp_str);
        let dirs = collect_valid_project_dirs(None, &msg);
        assert!(dirs.contains(&tmp_str));
        assert!(!dirs.iter().any(|d| d.contains("nonexistent")));
    }
}
