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
use tauri::{AppHandle, Emitter, State};

pub struct CryptoState(pub CryptoService);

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
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let (iname, irole, iprompt, candidate) = {
        let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
        let row: (String, String, String) = conn
            .query_row(
                "SELECT name, role_title, system_prompt FROM interviewer WHERE id = ?1",
                params![interviewer_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| "未找到指定面试官".to_string())?;
        let cname = if candidate_name.trim().is_empty() {
            "候选人".to_string()
        } else {
            candidate_name.trim().to_string()
        };
        (row.0, row.1, row.2, cname)
    };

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

    let opening = ai_engine::chat_complete(
        &provider,
        &[
            ChatMessage { role: "system".to_string(), content: sys },
            ChatMessage { role: "user".to_string(), content: user_ctx },
        ],
        0.7,
    )
    .await?;

    let conn = db.0.lock().map_err(|_| "数据库锁异常".to_string())?;
    let now = now_str();
    conn.execute(
        "INSERT INTO interview_session (interviewer_id, candidate_name, resume_text, current_stage, round_count, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'OPENING', 0, 'IN_PROGRESS', ?4, ?5)",
        params![interviewer_id, candidate, resume_text, now, now],
    )
    .map_err(|e| e.to_string())?;
    let session_id = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO interview_message (session_id, role, stage, content, citations_json, created_at)
         VALUES (?1, 'ASSISTANT', 'OPENING', ?2, '[]', ?3)",
        params![session_id, opening.trim(), now],
    )
    .map_err(|e| e.to_string())?;

    Ok(session_id)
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

#[tauri::command]
pub async fn send_interview_message(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    session_id: i64,
    user_content: String,
) -> Result<ChatTurnResult, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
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

        let next_round = round_count + 1;
        let stage = next_stage(next_round, max_rounds).to_string();

        let allowed_docs = rag::resolve_interviewer_doc_ids(&conn, interviewer_id);
        let citations = if allowed_docs.is_empty() {
            Vec::new()
        } else {
            rag::search_fts(&conn, &user_content, Some(&allowed_docs), 3).unwrap_or_default()
        };

        let now = now_str();
        conn.execute(
            "INSERT INTO interview_message (session_id, role, stage, content, citations_json, created_at)
             VALUES (?1, 'USER', ?2, ?3, '[]', ?4)",
            params![session_id, stage, user_content.trim(), now],
        )
        .map_err(|e| e.to_string())?;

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

    let sid = session_id;
    let app_clone = app.clone();
    let reply = ai_engine::stream_chat(&provider, &messages_for_llm, 0.7, move |delta| {
        let _ = app_clone.emit(
            "interview-stream",
            StreamEventPayload {
                session_id: sid,
                delta: delta.to_string(),
            },
        );
    })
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

    let app_clone = app.clone();
    let reply = ai_engine::stream_chat(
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
pub async fn check_github_update() -> Result<UpdateCheckResult, String> {
    updater::check_latest_release().await
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    download_url: String,
    asset_name: String,
) -> Result<String, String> {
    updater::download_and_install(app, download_url, asset_name).await
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    updater::open_external_url(&url)
}

// ============================================================
// 7. 本地项目扫描、简历实时对话打磨 & 专项刷题测验
// ============================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TextStreamDelta {
    delta: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimpleChatTurn {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeChatReply {
    pub reply: String,
    pub updated_resume_json: Option<String>,
}

#[tauri::command]
pub async fn scan_local_project(path: String) -> Result<ProjectScanSummary, String> {
    tokio::task::spawn_blocking(move || project_scanner::scan_project(&path))
        .await
        .map_err(|e| format!("扫描本地项目任务异常: {e}"))?
}

#[tauri::command]
pub async fn analyze_project_architecture(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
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

    let app_clone = app.clone();
    ai_engine::stream_chat(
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
pub async fn resume_chat_refine(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    resume_json: String,
    target_role: String,
    history: Vec<SimpleChatTurn>,
    user_message: String,
    project_context: Option<String>,
) -> Result<ResumeChatReply, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;

    let mut proj_block = String::new();
    if let Some(pctx) = project_context.as_deref() {
        if !pctx.trim().is_empty() {
            proj_block = format!(
                "\n\n【用户本机全项目代码级扫描报告（涵盖模块拆解、接口/表结构与跨模块源码，请综合整个项目提炼 STAR 亮点，切勿只根据 README 片面概括）】\n{}",
                pctx.chars().take(18000).collect::<String>()
            );
        }
    }

    let sys = format!(
        "你是资深技术简历顾问与大厂面试官，正在与候选人实时对话打磨简历（目标岗位：{target_role}）。\n\
规则：\n\
1. 先用简洁、专业、友好的中文回应候选人的诉求，给出具体修改思路；若附带了全项目扫描报告，必须全面结合前后端/核心引擎/数据存储/接口等各模块源码细节来提炼，不要只看 README 写片面内容。\n\
2. 只要候选人要求修改、补充、润色或基于本地项目生成简历内容，请在回复末尾附带一个完整的更新后简历 JSON 代码块，严格使用 ```resume_json 作为围栏标记（保持 basicInfo、summary、skillGroups、workExperiences、projectExperiences、educations、certifications 结构完整，未修改的字段原样保留）。\n\
3. 如果候选人只是咨询问题、不需要改简历，则无需输出 ```resume_json 代码块。\n\n\
【当前简历 JSON】\n{}{proj_block}",
        resume_json.chars().take(5200).collect::<String>()
    );

    let mut msgs = vec![ChatMessage {
        role: "system".to_string(),
        content: sys,
    }];

    let start_idx = history.len().saturating_sub(10);
    for turn in &history[start_idx..] {
        msgs.push(ChatMessage {
            role: if turn.role == "user" { "user" } else { "assistant" }.to_string(),
            content: turn.content.chars().take(2000).collect(),
        });
    }
    msgs.push(ChatMessage {
        role: "user".to_string(),
        content: user_message.trim().to_string(),
    });

    let app_clone = app.clone();
    let raw_reply = ai_engine::stream_chat(&provider, &msgs, 0.55, move |delta| {
        let _ = app_clone.emit(
            "resume-chat-stream",
            TextStreamDelta {
                delta: delta.to_string(),
            },
        );
    })
    .await?;

    let updated_resume_json = extract_fenced_block(&raw_reply, "resume_json")
        .and_then(|block| serde_json::from_str::<serde_json::Value>(&block).ok())
        .map(|val| val.to_string());

    let clean_reply = if let Some(start) = raw_reply.find("```resume_json") {
        let before = raw_reply[..start].trim();
        if before.is_empty() {
            "已根据你的要求生成了更新后的简历方案，点击下方「一键应用到简历」即可同步到左侧表单与右侧预览。".to_string()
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

    let app_clone = app.clone();
    ai_engine::stream_chat(&provider, &msgs, 0.5, move |delta| {
        let _ = app_clone.emit(
            "quiz-explain-stream",
            TextStreamDelta {
                delta: delta.to_string(),
            },
        );
    })
    .await
}
