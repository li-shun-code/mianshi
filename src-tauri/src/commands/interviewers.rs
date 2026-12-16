use super::*;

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

pub(crate) fn query_interviewers(conn: &rusqlite::Connection) -> Result<Vec<InterviewerView>, String> {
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

