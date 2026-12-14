use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RagHit {
    pub chunk_id: i64,
    pub doc_id: i64,
    pub heading_path: String,
    pub content: String,
    pub score: f64,
}

/// 中英文混合分词（中文二元切分 + 英文/数字词元），零外部依赖适配 SQLite FTS5
pub fn tokenize_for_fts(text: &str) -> String {
    let mut tokens = Vec::new();
    let mut ascii_buf = String::new();
    let mut cjk_buf: Vec<char> = Vec::new();

    let flush_ascii = |buf: &mut String, out: &mut Vec<String>| {
        if !buf.is_empty() {
            out.push(buf.to_ascii_lowercase());
            buf.clear();
        }
    };

    let flush_cjk = |buf: &mut Vec<char>, out: &mut Vec<String>| {
        if buf.is_empty() {
            return;
        }
        if buf.len() == 1 {
            out.push(buf[0].to_string());
        } else {
            for w in buf.windows(2) {
                out.push(format!("{}{}", w[0], w[1]));
            }
        }
        buf.clear();
    };

    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '+' || ch == '#' {
            flush_cjk(&mut cjk_buf, &mut tokens);
            ascii_buf.push(ch);
        } else if ('\u{4E00}'..='\u{9FFF}').contains(&ch) {
            flush_ascii(&mut ascii_buf, &mut tokens);
            cjk_buf.push(ch);
        } else {
            flush_ascii(&mut ascii_buf, &mut tokens);
            flush_cjk(&mut cjk_buf, &mut tokens);
        }
    }
    flush_ascii(&mut ascii_buf, &mut tokens);
    flush_cjk(&mut cjk_buf, &mut tokens);

    tokens.join(" ")
}

/// 按 Markdown 标题层级进行结构化切片
pub fn split_structural_chunks(relative_path: &str, text: &str) -> Vec<(String, String)> {
    let mut chunks: Vec<(String, String)> = Vec::new();
    let mut heading_stack: Vec<(usize, String)> = Vec::new();
    let mut cur_buf = String::new();

    let build_path = |stack: &[(usize, String)]| -> String {
        if stack.is_empty() {
            relative_path.to_string()
        } else {
            let titles: Vec<&str> = stack.iter().map(|(_, t)| t.as_str()).collect();
            format!("{} > {}", relative_path, titles.join(" > "))
        }
    };

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|&c| c == '#').count();
            if (1..=6).contains(&level) {
                let title = trimmed[level..].trim();
                if !title.is_empty() {
                    if !cur_buf.trim().is_empty() {
                        chunks.push((build_path(&heading_stack), cur_buf.trim().to_string()));
                        cur_buf.clear();
                    }
                    while let Some((lvl, _)) = heading_stack.last() {
                        if *lvl >= level {
                            heading_stack.pop();
                        } else {
                            break;
                        }
                    }
                    heading_stack.push((level, title.to_string()));
                    continue;
                }
            }
        }
        cur_buf.push_str(line);
        cur_buf.push('\n');
        if cur_buf.chars().count() >= 900 {
            chunks.push((build_path(&heading_stack), cur_buf.trim().to_string()));
            cur_buf.clear();
        }
    }

    if !cur_buf.trim().is_empty() {
        chunks.push((build_path(&heading_stack), cur_buf.trim().to_string()));
    }
    if chunks.is_empty() && !text.trim().is_empty() {
        chunks.push((relative_path.to_string(), text.trim().to_string()));
    }
    chunks
}

pub fn ensure_folder_path(conn: &Connection, base_folder_id: i64, sub_dirs: &[&str]) -> Result<i64, String> {
    let mut current_id = base_folder_id;
    let mut current_path = if base_folder_id == 0 {
        String::new()
    } else {
        conn.query_row(
            "SELECT full_path FROM knowledge_folder WHERE id = ?1",
            params![base_folder_id],
            |r| r.get::<_, String>(0),
        )
        .unwrap_or_default()
    };

    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    for dir_name in sub_dirs {
        let clean = dir_name.trim();
        if clean.is_empty() || clean == "." || clean == ".." {
            continue;
        }
        let next_path = if current_path.is_empty() {
            clean.to_string()
        } else {
            format!("{current_path}/{clean}")
        };
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM knowledge_folder WHERE parent_id = ?1 AND name = ?2",
                params![current_id, clean],
                |r| r.get(0),
            )
            .ok();
        current_id = if let Some(id) = existing {
            id
        } else {
            conn.execute(
                "INSERT INTO knowledge_folder (parent_id, name, full_path, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![current_id, clean, next_path, now],
            )
            .map_err(|e| format!("创建目录失败: {e}"))?;
            conn.last_insert_rowid()
        };
        current_path = next_path;
    }
    Ok(current_id)
}

pub fn ingest_text_doc(
    conn: &Connection,
    folder_id: i64,
    file_name: &str,
    relative_path: &str,
    file_type: &str,
    content: &str,
) -> Result<i64, String> {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let chunks = split_structural_chunks(relative_path, content);
    let chunk_count = chunks.len() as i64;
    let file_size = content.len() as i64;

    conn.execute(
        "INSERT INTO knowledge_doc (folder_id, file_name, relative_path, file_type, file_size, chunk_count, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'READY', ?7)",
        params![folder_id, file_name, relative_path, file_type, file_size, chunk_count, now],
    )
    .map_err(|e| format!("保存文档元数据失败: {e}"))?;
    let doc_id = conn.last_insert_rowid();

    for (idx, (heading_path, chunk_text)) in chunks.into_iter().enumerate() {
        let tokens = tokenize_for_fts(&format!("{heading_path} {chunk_text}"));
        conn.execute(
            "INSERT INTO knowledge_chunk (doc_id, chunk_index, heading_path, content, tokens_text, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![doc_id, idx as i64, heading_path, chunk_text, tokens, now],
        )
        .map_err(|e| format!("写入文档切片失败: {e}"))?;
        let chunk_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO knowledge_fts (chunk_id, doc_id, heading_path, tokens_text) VALUES (?1, ?2, ?3, ?4)",
            params![chunk_id, doc_id, heading_path, tokens],
        )
        .map_err(|e| format!("写入 FTS5 索引失败: {e}"))?;
    }

    Ok(doc_id)
}

pub fn import_local_files_batch<F>(
    conn: &mut Connection,
    folder_id: i64,
    paths: &[String],
    mut on_progress: F,
) -> Result<usize, String>
where
    F: FnMut(usize, usize, &str),
{
    let mut total_imported = 0usize;
    let total_paths = paths.len();

    for (p_idx, raw_path) in paths.iter().enumerate() {
        let path = Path::new(raw_path);
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("document.txt");
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext == "zip" {
            let file = File::open(path).map_err(|e| format!("打开 ZIP 文件失败: {e}"))?;
            let mut archive =
                zip::ZipArchive::new(file).map_err(|e| format!("解析 ZIP 失败: {e}"))?;
            let archive_len = archive.len();
            // 分批事务提交（每 200 篇提交一次），避免几千篇文档逐条 fsync 卡死，同时保持 WAL 体积可控
            let mut idx = 0usize;
            while idx < archive_len {
                let batch_end = (idx + 200).min(archive_len);
                let tx = conn
                    .transaction()
                    .map_err(|e| format!("开启批量导入事务失败: {e}"))?;
                for i in idx..batch_end {
                    let mut entry = archive
                        .by_index(i)
                        .map_err(|e| format!("读取压缩项失败: {e}"))?;
                    if entry.is_dir() {
                        continue;
                    }
                    let raw_name = entry.name().replace('\\', "/");
                    if raw_name.contains("..")
                        || raw_name.starts_with('/')
                        || raw_name.contains("__MACOSX")
                    {
                        continue;
                    }
                    let entry_ext = Path::new(&raw_name)
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if !matches!(
                        entry_ext.as_str(),
                        "md" | "markdown" | "txt" | "json" | "yaml" | "yml"
                    ) {
                        continue;
                    }
                    let mut buf = String::new();
                    if entry.read_to_string(&mut buf).is_err() || buf.trim().is_empty() {
                        continue;
                    }
                    let parts: Vec<&str> = raw_name.split('/').filter(|s| !s.is_empty()).collect();
                    if parts.is_empty() {
                        continue;
                    }
                    let sub_dirs = &parts[..parts.len() - 1];
                    let leaf = parts[parts.len() - 1];
                    let target_folder = ensure_folder_path(&tx, folder_id, sub_dirs)?;
                    ingest_text_doc(&tx, target_folder, leaf, &raw_name, &entry_ext, &buf)?;
                    total_imported += 1;
                    if total_imported % 25 == 0 || i + 1 == archive_len {
                        on_progress(i + 1, archive_len, leaf);
                    }
                }
                tx.commit()
                    .map_err(|e| format!("提交批量导入事务失败: {e}"))?;
                idx = batch_end;
            }
        } else {
            let content = std::fs::read_to_string(path)
                .map_err(|e| format!("读取文件内容失败（支持 UTF-8 文本/Markdown/ZIP）：{e}"))?;
            let tx = conn
                .transaction()
                .map_err(|e| format!("开启导入事务失败: {e}"))?;
            let folder_prefix = if folder_id == 0 {
                String::new()
            } else {
                tx.query_row(
                    "SELECT full_path FROM knowledge_folder WHERE id = ?1",
                    params![folder_id],
                    |r| r.get::<_, String>(0),
                )
                .unwrap_or_default()
            };
            let rel_path = if folder_prefix.is_empty() {
                file_name.to_string()
            } else {
                format!("{folder_prefix}/{file_name}")
            };
            ingest_text_doc(
                &tx,
                folder_id,
                file_name,
                &rel_path,
                if ext.is_empty() { "txt" } else { &ext },
                &content,
            )?;
            tx.commit()
                .map_err(|e| format!("提交导入事务失败: {e}"))?;
            total_imported += 1;
            on_progress(p_idx + 1, total_paths.max(1), file_name);
        }
    }

    Ok(total_imported)
}

fn collect_dir_text_files(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, std::path::PathBuf)>) {
    if depth > 10 || out.len() >= 10000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<_> = entries.flatten().collect();
    items.sort_by_key(|e| e.file_name());

    for entry in items {
        if out.len() >= 10000 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if path.is_dir() {
            if lower.starts_with('.')
                || matches!(
                    lower.as_str(),
                    "node_modules" | "target" | "dist" | "build" | "__macosx" | "venv" | ".venv" | "__pycache__"
                )
            {
                continue;
            }
            collect_dir_text_files(root, &path, depth + 1, out);
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "md" | "markdown" | "txt" | "json" | "yaml" | "yml") {
                continue;
            }
            if let Ok(meta) = std::fs::metadata(&path) {
                if meta.len() > 2 * 1024 * 1024 {
                    continue;
                }
            }
            if let Ok(rel) = path.strip_prefix(root) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                out.push((rel_str, path));
            }
        }
    }
}

pub fn import_local_directory<F>(
    conn: &mut Connection,
    folder_id: i64,
    dir_path_str: &str,
    mut on_progress: F,
) -> Result<usize, String>
where
    F: FnMut(usize, usize, &str),
{
    let dir_path = Path::new(dir_path_str.trim());
    if !dir_path.exists() || !dir_path.is_dir() {
        return Err(format!("所选目录不存在或无法访问: {dir_path_str}"));
    }

    let root_folder_name = dir_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("导入目录")
        .to_string();

    let mut files = Vec::new();
    collect_dir_text_files(dir_path, dir_path, 0, &mut files);
    let total = files.len();
    if total == 0 {
        return Err("所选目录下未找到可导入的 Markdown / TXT / JSON / YAML 文档".to_string());
    }

    let mut total_imported = 0usize;
    let mut idx = 0usize;
    while idx < total {
        let batch_end = (idx + 200).min(total);
        let tx = conn
            .transaction()
            .map_err(|e| format!("开启目录导入事务失败: {e}"))?;
        let base_target = ensure_folder_path(&tx, folder_id, &[root_folder_name.as_str()])?;

        for (i, (rel_path, full_path)) in files[idx..batch_end].iter().enumerate() {
            let Ok(content) = std::fs::read_to_string(full_path) else {
                continue;
            };
            if content.trim().is_empty() {
                continue;
            }
            let parts: Vec<&str> = rel_path.split('/').filter(|s| !s.is_empty()).collect();
            if parts.is_empty() {
                continue;
            }
            let sub_dirs = &parts[..parts.len() - 1];
            let leaf = parts[parts.len() - 1];
            let ext = full_path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("txt")
                .to_ascii_lowercase();
            let target_folder = ensure_folder_path(&tx, base_target, sub_dirs)?;
            let display_rel = format!("{root_folder_name}/{rel_path}");
            ingest_text_doc(&tx, target_folder, leaf, &display_rel, &ext, &content)?;
            total_imported += 1;
            let done_num = idx + i + 1;
            if done_num % 20 == 0 || done_num == total {
                on_progress(done_num, total, leaf);
            }
        }

        tx.commit()
            .map_err(|e| format!("提交目录导入事务失败: {e}"))?;
        idx = batch_end;
    }

    Ok(total_imported)
}

pub fn collect_descendant_folder_ids(conn: &Connection, root_folder_id: i64) -> Vec<i64> {
    let mut result = vec![root_folder_id];
    let mut queue = vec![root_folder_id];
    while let Some(cur) = queue.pop() {
        if let Ok(mut stmt) = conn.prepare("SELECT id FROM knowledge_folder WHERE parent_id = ?1") {
            if let Ok(rows) = stmt.query_map(params![cur], |r| r.get::<_, i64>(0)) {
                for id in rows.flatten() {
                    result.push(id);
                    queue.push(id);
                }
            }
        }
    }
    result
}

pub fn resolve_interviewer_doc_ids(conn: &Connection, interviewer_id: i64) -> Vec<i64> {
    let mut doc_ids: HashSet<i64> = HashSet::new();
    let mut folder_ids: Vec<i64> = Vec::new();

    if let Ok(mut stmt) = conn.prepare(
        "SELECT target_type, target_id FROM interviewer_knowledge_rel WHERE interviewer_id = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![interviewer_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        }) {
            for item in rows.flatten() {
                if item.0 == "DOC" {
                    doc_ids.insert(item.1);
                } else if item.0 == "FOLDER" {
                    folder_ids.extend(collect_descendant_folder_ids(conn, item.1));
                }
            }
        }
    }

    for fid in folder_ids {
        if let Ok(mut stmt) = conn.prepare("SELECT id FROM knowledge_doc WHERE folder_id = ?1") {
            if let Ok(rows) = stmt.query_map(params![fid], |r| r.get::<_, i64>(0)) {
                for id in rows.flatten() {
                    doc_ids.insert(id);
                }
            }
        }
    }

    doc_ids.into_iter().collect()
}

pub fn search_fts(
    conn: &Connection,
    query: &str,
    allowed_doc_ids: Option<&[i64]>,
    top_k: usize,
) -> Result<Vec<RagHit>, String> {
    let tokenized = tokenize_for_fts(query);
    let terms: Vec<String> = tokenized
        .split_whitespace()
        .filter(|t| !t.is_empty())
        .take(24)
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .collect();
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let fts_query = terms.join(" OR ");

    let mut sql = String::from(
        "SELECT c.id, c.doc_id, c.heading_path, c.content, bm25(knowledge_fts, 0.0, 0.0, 2.0, 1.0) AS score
         FROM knowledge_fts
         JOIN knowledge_chunk c ON c.id = knowledge_fts.chunk_id
         WHERE knowledge_fts MATCH ?1",
    );

    if let Some(ids) = allowed_doc_ids {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let id_list = ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        sql.push_str(&format!(" AND c.doc_id IN ({id_list})"));
    }

    sql.push_str(&format!(" ORDER BY score ASC LIMIT {}", top_k.max(1)));

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("准备 FTS5 检索失败: {e}"))?;
    let rows = stmt
        .query_map(params![fts_query], |r| {
            Ok(RagHit {
                chunk_id: r.get(0)?,
                doc_id: r.get(1)?,
                heading_path: r.get(2)?,
                content: r.get(3)?,
                score: r.get(4)?,
            })
        })
        .map_err(|e| format!("执行 FTS5 检索失败: {e}"))?;

    Ok(rows.flatten().collect())
}
