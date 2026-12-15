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

fn load_active_runtime_provider(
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
            full_user_message.push_str(
        "\n\n[系统执行提示：如需创建目录、创建文档或更新/追加文档，请直接在回复末尾输出 `<workspace_dir path=\"...\" />` 与 `<workspace_doc action=\"create|update|append\" path=\"...\">...</workspace_doc>` 标签，系统会自动直接落库生效，无需询问用户确认。]",
    );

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
        let expanded = if let Some(rest) = cleaned.strip_prefix("~/") {
            match home_dir.as_deref() {
                Some(h) => format!("{h}/{rest}"),
                None => cleaned.to_string(),
            }
        } else {
            cleaned.to_string()
        };
        let p = std::path::Path::new(&expanded);
        if p.is_absolute() && p.is_dir() && !dirs.iter().any(|existing| existing == &expanded) {
            dirs.push(expanded);
        }
    };

    for item in explicit_paths.unwrap_or_default() {
        push_if_dir(&item);
    }

    // 同时识别用户在对话里直接粘贴的绝对路径或 ~/ 路径
    for token in message_text.split_whitespace() {
        if token.contains('/') && (token.starts_with('/') || token.starts_with("~/") || token.starts_with("\"/") || token.starts_with("'/")) {
            push_if_dir(token);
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
1. 你可以分析简历质量/岗位匹配度、按 STAR 法则改写简历内容、解析用户上传的已有简历文件，以及**主动使用只读工具扫描用户在表单或对话中提供的本机项目目录源码**。\n\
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
        full_user_message.push_str(
        "\n\n[系统执行提示：如需创建目录、创建文档或更新/追加文档，请直接在回复末尾输出 `<workspace_dir path=\"...\" />` 与 `<workspace_doc action=\"create|update|append\" path=\"...\">...</workspace_doc>` 标签，系统会自动直接落库生效，无需询问用户确认。]",
    );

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

    full_user_message.push_str(
        "\n\n[系统执行提示：如需创建目录、创建文档或更新/追加文档，请直接在回复末尾输出 `<workspace_dir path=\"...\" />` 与 `<workspace_doc action=\"create|update|append\" path=\"...\">...</workspace_doc>` 标签，系统会自动直接落库生效，无需询问用户确认。]",
    );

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
    history: Vec<SimpleChatTurn>,
    user_message: String,
    project_paths: Option<Vec<String>>,
    attachments: Option<Vec<ChatAttachmentInput>>,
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
        "你是 DevNote Studio 的资深架构师与项目文档协作助手，正在帮助用户直接维护和沉淀多级项目文档。\n\
核心执行规则（极其重要）：\n\
1. **你拥有直接创建/修改项目目录和文档的完整权限**：\n\
   - 只要用户要求梳理项目、分析模块、整理架构、画流程图/ER图、创建目录、创建文档、更新或补充文档，**不要询问用户确认、不要说你只有只读权限、不要让用户手动复制粘贴**！\n\
   - 请直接输出 2~4 句简明总结，紧接着用下方 `<workspace_dir>` / `<workspace_doc>` 标签输出全部目录与文档内容，前端会**自动立即创建目录和写入文档**，无需用户任何手动点击。\n\
   - 仅当用户明确只是闲聊或单点概念提问（且未要求梳理/整理/沉淀文档）时，才只做纯文本回答。\n\
2. **主动检索与合理归类**：\n\
   - 你可以主动用只读工具搜索关联源码目录与「已有项目文档只读检索目录」，自行判断已有文档是否已涵盖相关内容，自主决定是 `action=\"update\"` / `action=\"append\"` 还是在合理的多级目录下新建文档。\n\
   - 严禁删除已有文档；不要在标签外的总结里重复粘贴长文档全文。\n\
3. **零转义标签格式（推荐直接输出原生 Markdown + Mermaid，无需任何 JSON 转义）**：\n\
<workspace_dir path=\"核心架构/订单域\" />\n\
<workspace_doc action=\"create\" path=\"核心架构/订单域/支付链路\">\n\
# 支付链路\n\
\n\
这里直接写完整 Markdown 与 ```mermaid 流程图 / erDiagram ...\n\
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
   - `path` 支持多级目录（`/` 分隔），文档名不要带 `.md` 后缀；可一次输出多个 `<workspace_dir>` 和 `<workspace_doc>` 标签批量创建。\n\n\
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
            full_user_message.push_str(
        "\n\n[系统执行提示：如需创建目录、创建文档或更新/追加文档，请直接在回复末尾输出 `<workspace_dir path=\"...\" />` 与 `<workspace_doc action=\"create|update|append\" path=\"...\">...</workspace_doc>` 标签，系统会自动直接落库生效，无需询问用户确认。]",
    );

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

    full_user_message.push_str(
        "\n\n[系统执行提示：如需创建目录、创建文档或更新/追加文档，请直接在回复末尾输出 `<workspace_dir path=\"...\" />` 与 `<workspace_doc action=\"create|update|append\" path=\"...\">...</workspace_doc>` 标签，系统会自动直接落库生效，无需询问用户确认。]",
    );

    msgs.push(ChatMessage {
        role: "user".to_string(),
        content: full_user_message,
    });

    let (_guard, cancel_rx) = register_stream(&streams, "project-chat");
    let app_delta = app.clone();
    let app_act = app.clone();
    let opts = ai_engine::StreamOptions {
        temperature: 0.35,
        read_only_tools: !workspace_dirs.is_empty(),
        workspace_dirs,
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
        full_user_message.push_str(
        "\n\n[系统执行提示：如需创建目录、创建文档或更新/追加文档，请直接在回复末尾输出 `<workspace_dir path=\"...\" />` 与 `<workspace_doc action=\"create|update|append\" path=\"...\">...</workspace_doc>` 标签，系统会自动直接落库生效，无需询问用户确认。]",
    );

    msgs.push(ChatMessage {
            role: if turn.role == "user" { "user" } else { "assistant" }.to_string(),
            content: turn.content.chars().take(1600).collect(),
        });
    }
    full_user_message.push_str(
        "\n\n[系统执行提示：如需创建目录、创建文档或更新/追加文档，请直接在回复末尾输出 `<workspace_dir path=\"...\" />` 与 `<workspace_doc action=\"create|update|append\" path=\"...\">...</workspace_doc>` 标签，系统会自动直接落库生效，无需询问用户确认。]",
    );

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
