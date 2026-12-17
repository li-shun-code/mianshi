//! Automatic large-output disk offloading for Agent tools and background processes.
//!
//! Outputs exceeding `DEFAULT_OFFLOAD_THRESHOLD_BYTES` (12,000 bytes) are persisted to
//! `<project>/.devnote/tool-outputs/<timestamp>_<tool>_<id>.log` (or OS temp dir fallback),
//! returning a bounded summary with head 2,000 chars, tail 2,000 chars, total byte/line counts,
//! and the exact saved path so the Agent can inspect middle sections on demand.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_OFFLOAD_THRESHOLD_BYTES: usize = 12_000;
pub const HEAD_PREVIEW_CHARS: usize = 2_000;
pub const TAIL_PREVIEW_CHARS: usize = 2_000;

static OFFLOAD_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffloadOutcome {
    pub content: String,
    pub offloaded: bool,
    pub saved_path: Option<String>,
    pub total_bytes: usize,
    pub total_lines: usize,
}

fn sanitize_tool_stem(tool_name: &str) -> String {
    let cleaned: String = tool_name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(32)
        .collect();
    if cleaned.is_empty() {
        "tool".to_string()
    } else {
        cleaned
    }
}

fn head_and_tail_chars(text: &str, head_chars: usize, tail_chars: usize) -> (String, String, usize) {
    let total_chars = text.chars().count();
    let head: String = text.chars().take(head_chars).collect();
    let tail: String = if total_chars <= tail_chars {
        text.to_string()
    } else {
        text.chars()
            .skip(total_chars.saturating_sub(tail_chars))
            .collect()
    };
    let omitted = total_chars.saturating_sub(head_chars.saturating_add(tail_chars));
    (head, tail, omitted)
}

fn write_offload_file(
    project_root: Option<&Path>,
    file_name: &str,
    raw_output: &str,
) -> Result<(PathBuf, String), String> {
    if let Some(root) = project_root {
        if root.is_dir() {
            let rel_dir = Path::new(".devnote").join("tool-outputs");
            let full_dir = root.join(&rel_dir);
            if fs::create_dir_all(&full_dir).is_ok() {
                let full_path = full_dir.join(file_name);
                if fs::write(&full_path, raw_output.as_bytes()).is_ok() {
                    let display_rel = format!(".devnote/tool-outputs/{file_name}");
                    return Ok((full_path, display_rel));
                }
            }
        }
    }

    let fallback_dir = std::env::temp_dir().join("ls-agent-tool-outputs");
    fs::create_dir_all(&fallback_dir)
        .map_err(|e| format!("创建临时输出落盘目录失败: {e}"))?;
    let fallback_path = fallback_dir.join(file_name);
    fs::write(&fallback_path, raw_output.as_bytes())
        .map_err(|e| format!("写入临时输出落盘文件失败: {e}"))?;
    let display_abs = fallback_path.to_string_lossy().to_string();
    Ok((fallback_path, display_abs))
}

/// Automatically offloads outputs exceeding `threshold_bytes` (default 12,000 bytes) to disk.
/// Outputs `<= threshold` pass through completely unmodified.
pub fn offload_large_output(
    project_root: Option<&Path>,
    tool_name: &str,
    raw_output: &str,
    threshold_bytes: Option<usize>,
) -> OffloadOutcome {
    let threshold = threshold_bytes.unwrap_or(DEFAULT_OFFLOAD_THRESHOLD_BYTES);
    let total_bytes = raw_output.len();
    let total_lines = raw_output.lines().count();

    if total_bytes <= threshold {
        return OffloadOutcome {
            content: raw_output.to_string(),
            offloaded: false,
            saved_path: None,
            total_bytes,
            total_lines,
        };
    }

    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = OFFLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
    let stem = sanitize_tool_stem(tool_name);
    let file_name = format!("{ts_ms}_{stem}_{seq:04x}.log");

    let (head, tail, omitted_chars) =
        head_and_tail_chars(raw_output, HEAD_PREVIEW_CHARS, TAIL_PREVIEW_CHARS);

    match write_offload_file(project_root, &file_name, raw_output) {
        Ok((_full_path, display_path)) => {
            let rendered = format!(
                "[输出过大已自动落盘] tool={stem} | total_bytes={total_bytes} | total_lines={total_lines}\n\
                 完整日志路径: {display_path}\n\
                 （可用 read_file 或 search_code 按需查看中间片段）\n\n\
                 --- HEAD ({HEAD_PREVIEW_CHARS} chars) ---\n\
                 {head}\n\n\
                 ... [已省略中间 {omitted_chars} 字符] ...\n\n\
                 --- TAIL ({TAIL_PREVIEW_CHARS} chars) ---\n\
                 {tail}"
            );
            OffloadOutcome {
                content: rendered,
                offloaded: true,
                saved_path: Some(display_path),
                total_bytes,
                total_lines,
            }
        }
        Err(err) => {
            let rendered = format!(
                "[输出过大截断（落盘失败: {err}）] tool={stem} | total_bytes={total_bytes} | total_lines={total_lines}\n\n\
                 --- HEAD ({HEAD_PREVIEW_CHARS} chars) ---\n\
                 {head}\n\n\
                 ... [已省略中间 {omitted_chars} 字符] ...\n\n\
                 --- TAIL ({TAIL_PREVIEW_CHARS} chars) ---\n\
                 {tail}"
            );
            OffloadOutcome {
                content: rendered,
                offloaded: false,
                saved_path: None,
                total_bytes,
                total_lines,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_dir(label: &str) -> PathBuf {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ls_agent_offload_{label}_{ts}"));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn small_output_passes_through_unmodified() {
        let sample = "line 1\nline 2\nline 3\n";
        let out = offload_large_output(None, "run_workspace_command", sample, None);
        assert!(!out.offloaded);
        assert!(out.saved_path.is_none());
        assert_eq!(out.content, sample);
        assert_eq!(out.total_bytes, sample.len());
        assert_eq!(out.total_lines, 3);
    }

    #[test]
    fn exact_threshold_output_passes_through_unmodified() {
        let exact = "a".repeat(DEFAULT_OFFLOAD_THRESHOLD_BYTES);
        let out = offload_large_output(None, "bg_status", &exact, None);
        assert!(!out.offloaded);
        assert_eq!(out.content.len(), DEFAULT_OFFLOAD_THRESHOLD_BYTES);
    }

    #[test]
    fn large_output_offloads_to_project_devnote_tool_outputs_with_head_and_tail() {
        let dir = make_temp_dir("proj");
        let mut big = String::from("HEAD_MARKER_START\n");
        for i in 0..800 {
            big.push_str(&format!("log line {i:04}: 中文日志内容 payload_block_1234567890\n"));
        }
        big.push_str("TAIL_MARKER_END\n");
        assert!(big.len() > DEFAULT_OFFLOAD_THRESHOLD_BYTES);

        let out = offload_large_output(Some(&dir), "run/workspace..cmd", &big, None);
        assert!(out.offloaded);
        let saved_rel = out.saved_path.expect("saved relative path");
        assert!(saved_rel.starts_with(".devnote/tool-outputs/"));
        assert!(saved_rel.ends_with(".log"));
        assert!(!saved_rel.contains(".."));

        let saved_full = dir.join(&saved_rel);
        assert!(saved_full.is_file());
        let disk_content = fs::read_to_string(&saved_full).expect("read offloaded file");
        assert_eq!(disk_content, big);

        assert!(out.content.contains("HEAD_MARKER_START"));
        assert!(out.content.contains("TAIL_MARKER_END"));
        assert!(out.content.contains(&saved_rel));
        assert!(out.content.contains(&format!("total_bytes={}", big.len())));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn large_output_without_project_root_falls_back_to_os_temp_dir() {
        let big = format!("START\n{}END\n", "x".repeat(DEFAULT_OFFLOAD_THRESHOLD_BYTES + 2048));
        let out = offload_large_output(None, "mcp_call_tool", &big, None);
        assert!(out.offloaded);
        let saved = out.saved_path.expect("fallback temp path");
        let saved_path = PathBuf::from(&saved);
        assert!(saved_path.is_file());
        assert_eq!(fs::read_to_string(&saved_path).expect("read temp file"), big);
        let _ = fs::remove_file(&saved_path);
    }
}
