use super::*;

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

