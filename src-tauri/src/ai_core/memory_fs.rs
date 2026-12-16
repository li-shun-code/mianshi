//! Cross-session Project Auto-Memory filesystem store.
//!
//! Stores a compact index at `<project>/.devnote/memory/MEMORY.md` (injected into volatile turn context,
//! capped at 200 lines / 25KB) and topic detail files at `<project>/.devnote/memory/<topic>.md`.

use crate::ai_core::approval::is_sensitive_file;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_MEMORY_INDEX_LINES: usize = 200;
const MAX_MEMORY_INDEX_BYTES: usize = 25 * 1024;
const MAX_MEMORY_FILE_CHARS: usize = 24_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMemoryIndex {
    pub memory_md: String,
    pub topics: Vec<String>,
    pub line_count: usize,
    pub truncated: bool,
}

fn memory_root_dir(project_dir: &Path) -> PathBuf {
    project_dir.join(".devnote").join("memory")
}

fn sanitize_topic_filename(topic: &str) -> Result<String, String> {
    let trimmed = topic.trim();
    if trimmed.is_empty() {
        return Err("记忆主题名不能为空".to_string());
    }
    if trimmed.eq_ignore_ascii_case("memory") || trimmed.eq_ignore_ascii_case("memory.md") {
        return Ok("MEMORY.md".to_string());
    }
    let raw_stem = trimmed.strip_suffix(".md").unwrap_or(trimmed);
    let path_check = Path::new(raw_stem);
    for comp in path_check.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("禁止在记忆主题名中使用越权路径: {topic}"));
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }
    if raw_stem.contains('/') || raw_stem.contains('\\') || raw_stem.contains("..") {
        return Err(format!("记忆主题名只能包含单层文件名: {topic}"));
    }
    let safe: String = raw_stem
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c >= '\u{4e00}')
        .collect();
    if safe.is_empty() {
        return Err(format!("无效的记忆主题名: {topic}"));
    }
    let filename = format!("{safe}.md");
    if is_sensitive_file(Path::new(&filename)) {
        return Err(format!("禁止将敏感文件名作为记忆主题: {topic}"));
    }
    Ok(filename)
}

/// Reads `<project>/.devnote/memory/MEMORY.md` (capped to 200 lines / 25KB) and lists topic files.
pub fn read_project_memory_index(project_dir: &Path) -> Result<ProjectMemoryIndex, String> {
    let root = memory_root_dir(project_dir);
    if !root.exists() {
        return Ok(ProjectMemoryIndex {
            memory_md: String::new(),
            topics: Vec::new(),
            line_count: 0,
            truncated: false,
        });
    }

    let mut topics = Vec::new();
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() || is_sensitive_file(&p) {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.ends_with(".md") && !fname.eq_ignore_ascii_case("MEMORY.md") {
                topics.push(fname.trim_end_matches(".md").to_string());
            }
        }
    }
    topics.sort();

    let index_path = root.join("MEMORY.md");
    if !index_path.is_file() {
        return Ok(ProjectMemoryIndex {
            memory_md: String::new(),
            topics,
            line_count: 0,
            truncated: false,
        });
    }

    let raw = fs::read_to_string(&index_path).map_err(|e| format!("读取 MEMORY.md 失败: {e}"))?;
    let mut kept_lines = Vec::new();
    let mut byte_len = 0usize;
    let mut truncated = false;
    for line in raw.lines() {
        if kept_lines.len() >= MAX_MEMORY_INDEX_LINES
            || byte_len + line.len() + 1 > MAX_MEMORY_INDEX_BYTES
        {
            truncated = true;
            break;
        }
        byte_len += line.len() + 1;
        kept_lines.push(line);
    }
    let line_count = kept_lines.len();
    let mut memory_md = kept_lines.join("\n");
    if truncated {
        memory_md.push_str("\n\n...(MEMORY.md 已按 200 行 / 25KB 上限截断，可调用 memory_read 读取具体主题)");
    }

    Ok(ProjectMemoryIndex {
        memory_md,
        topics,
        line_count,
        truncated,
    })
}

/// Reads either `MEMORY.md` (when `topic` is None/empty) or `<project>/.devnote/memory/<topic>.md`.
pub fn tool_memory_read(project_dir: &Path, topic: Option<&str>) -> Result<String, String> {
    let root = memory_root_dir(project_dir);
    let trimmed = topic.map(str::trim).filter(|s| !s.is_empty());
    if trimmed.is_none() {
        let idx = read_project_memory_index(project_dir)?;
        if idx.memory_md.trim().is_empty() && idx.topics.is_empty() {
            return Ok("当前项目尚无跨会话持久化记忆（.devnote/memory/MEMORY.md 为空）。".to_string());
        }
        let topics_line = if idx.topics.is_empty() {
            "（无细分主题文件）".to_string()
        } else {
            idx.topics.join(", ")
        };
        return Ok(format!(
            "【项目持久化记忆索引 MEMORY.md】\n{}\n\n【可用主题文件】\n{}",
            if idx.memory_md.trim().is_empty() {
                "（索引为空）"
            } else {
                idx.memory_md.trim()
            },
            topics_line
        ));
    }

    let filename = sanitize_topic_filename(trimmed.unwrap())?;
    let target = root.join(&filename);
    if !target.is_file() {
        return Err(format!("未找到项目记忆文件: .devnote/memory/{filename}"));
    }
    let content = fs::read_to_string(&target).map_err(|e| format!("读取记忆文件失败: {e}"))?;
    let capped: String = content.chars().take(MAX_MEMORY_FILE_CHARS).collect();
    Ok(capped)
}

fn upsert_memory_index_entry(root: &Path, topic_stem: &str, summary: &str) -> Result<(), String> {
    let index_path = root.join("MEMORY.md");
    let existing = if index_path.is_file() {
        fs::read_to_string(&index_path).unwrap_or_default()
    } else {
        "# Project Memory Index\n".to_string()
    };
    let entry_prefix = format!("- [{topic_stem}](./{topic_stem}.md):");
    let clean_summary = summary.replace('\n', " ").trim().to_string();
    let new_line = format!("{entry_prefix} {clean_summary}");

    let mut lines: Vec<String> = existing.lines().map(|l| l.to_string()).collect();
    let mut replaced = false;
    for line in &mut lines {
        if line.trim_start().starts_with(&entry_prefix) {
            *line = new_line.clone();
            replaced = true;
            break;
        }
    }
    if !replaced {
        lines.push(new_line);
    }
    let mut updated = lines.join("\n");
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    fs::write(&index_path, updated).map_err(|e| format!("更新 MEMORY.md 索引失败: {e}"))
}

/// Writes `<project>/.devnote/memory/<topic>.md` (or `MEMORY.md`) and updates `MEMORY.md` index when a summary is provided.
pub fn tool_memory_write(
    project_dir: &Path,
    topic: &str,
    content: &str,
    summary: Option<&str>,
) -> Result<String, String> {
    let filename = sanitize_topic_filename(topic)?;
    let root = memory_root_dir(project_dir);
    for name in [&*filename,"MEMORY.md"] {
        super::workspace_tools::resolve_writable_path(&[project_dir.to_path_buf()], &format!(".devnote/memory/{name}"))?;
    }
    fs::create_dir_all(&root).map_err(|e| format!("创建 .devnote/memory 目录失败: {e}"))?;

    let target = root.join(&filename);
    let capped: String = content.chars().take(MAX_MEMORY_FILE_CHARS).collect();
    fs::write(&target, &capped).map_err(|e| format!("写入记忆文件失败: {e}"))?;

    if filename != "MEMORY.md" {
        let stem = filename.trim_end_matches(".md");
        let auto_summary = summary
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                capped
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("已更新主题记忆")
                    .trim_start_matches('#')
                    .trim()
                    .chars()
                    .take(120)
                    .collect()
            });
        upsert_memory_index_entry(&root, stem, &auto_summary)?;
    }

    Ok(format!(
        "已持久化项目记忆到 .devnote/memory/{filename}（{} 字符）",
        capped.chars().count()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("devnote_memory_{label}_{ts}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_and_reads_topic_memory_and_updates_index() {
        let dir = make_temp_dir("rw");
        let msg = tool_memory_write(
            &dir,
            "architecture",
            "# Arch\nUse Tauri v2 + Vue 3",
            Some("核心架构约定"),
        )
        .unwrap();
        assert!(msg.contains("architecture.md"));

        let idx = read_project_memory_index(&dir).unwrap();
        assert!(idx.memory_md.contains("核心架构约定"));
        assert_eq!(idx.topics, vec!["architecture".to_string()]);

        let detail = tool_memory_read(&dir, Some("architecture")).unwrap();
        assert!(detail.contains("Tauri v2"));

        assert!(tool_memory_write(&dir, "../evil", "x", None).is_err());
        assert!(tool_memory_write(&dir, "secret_keys", "x", None).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
