use tauri::Manager;
use super::*;

// ============================================================
// 7. 本地项目扫描、简历实时对话打磨 & 专项刷题测验
// ============================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TextStreamDelta {
    pub(crate) delta: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectChatStreamDelta {
    delta: String,
    session_id: String,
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

pub(crate) fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
}

pub(crate) fn strip_html_to_text(raw: &str) -> String {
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectChatUsagePayload {
    session_id: String,
    prompt_tokens: u32,
    completion_tokens: u32,
    total_tokens: u32,
}

#[tauri::command]
pub fn read_project_rule_files(
    project_dir: String,
) -> Result<Vec<crate::ai_core::project_rules::ProjectRuleFileInfo>, String> {
    crate::ai_core::project_rules::read_project_rule_files(&project_dir)
}

#[tauri::command]
pub fn read_project_sdd_state(
    project_dir: String,
) -> Result<crate::ai_core::project_rules::ProjectSddState, String> {
    crate::ai_core::project_rules::read_project_sdd_state(&project_dir)
}

#[tauri::command]
pub fn init_project_sdd_constitution(
    project_dir: String,
    content: String,
) -> Result<crate::ai_core::project_rules::ProjectSddState, String> {
    crate::ai_core::project_rules::init_project_sdd_constitution(&project_dir, &content)
}

fn explicit_code_dirs(paths: Option<Vec<String>>) -> Vec<String> {
    paths.unwrap_or_default().into_iter()
        .filter(|p| std::path::Path::new(p).is_absolute())
        .filter_map(|p| std::fs::canonicalize(p).ok())
        .filter(|p| p.is_dir() && p.parent().is_some())
        .map(|p| p.to_string_lossy().into_owned()).collect()
}

fn task_system_prompt(root: &str, patch_allowed: bool) -> String {
    let tools = if patch_allowed {
        "只可用 list_dir、find_files、search_code、read_file 读取该仓；修改既有文件用 patch_file 等待逐项审批。若该仓普通 pom.xml 可用且没有 .mvn 覆盖，可单独申请 run_workspace_test，preset 固定 maven-test（mvn -o test）；基线失败并实际修改源码后最多申请一次复测。"
    } else {
        "本次是只读。仅可用 list_dir、find_files、search_code、read_file 读取该仓；不得修改、执行测试或运行命令。"
    };
    format!("你是 ls-agent 的单仓编码助手。本轮根目录为 {root}，所有相对路径都从该目录解析。{tools}\n\
            不读取相邻仓库，不搬用旧计划、上下文或项目文档，不执行通用终端、钩子、委派或插件。\
            用普通文本回答，不输出计划操作标签或自动应用的项目动作。说明实际完成和未验证的部分。")
}

pub(crate) async fn route_chat_roots(
    project_paths: Option<Vec<String>>,
    agent_target: Option<project_targets::AgentTarget>,
    desktop_main: bool,
    is_work_mode: bool,
    permission: &str,
    session_id: Option<&str>,
) -> Result<(Vec<String>, Option<project_targets::TaskRepo>), String> {
    // The trusted main window binds one explicitly selected repo to this turn.
    // Never append a docs mirror or extra review roots to a selected task.
    let task_repo = match agent_target {
        Some(target) => Some(project_targets::TaskRepo::bind(
            project_paths.as_deref().unwrap_or_default(), target, desktop_main,
            is_work_mode, permission, session_id,
        ).await?),
        None => None,
    };
    let code_dirs = match &task_repo {
        Some(repo) => vec![repo.root().to_owned()],
        None => explicit_code_dirs(project_paths),
    };
    Ok((code_dirs, task_repo))
}

/// Keep completed replies compatible with legacy callers expecting a string.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum ProjectWorkspaceChatReply {
    Text(String),
    Incomplete(ai_engine::StreamedReply),
}

#[tauri::command]
pub async fn project_chat_workspace(
    app: AppHandle,
    window: tauri::WebviewWindow,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    approvals: State<'_, ToolApprovalState>,
    project_id: String,
    session_id: Option<String>,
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
    assistant_mode: Option<String>,
    response_visual_intent: Option<String>,
    permission_mode: Option<String>,
    enabled_rule_files: Option<Vec<String>>,
    post_edit_hook: Option<String>,
    active_plan_context: Option<String>,
    sdd_phase_hint: Option<String>,
    agent_target: Option<project_targets::AgentTarget>,
) -> Result<ProjectWorkspaceChatReply, String> {
    project_chat_workspace_inner(
        app, db, crypto, streams, approvals, project_id, session_id, project_name, project_role, directory_tree, active_doc_path, active_doc_content, docs_snapshot, context_summary, learning_anchor, history, user_message, project_paths, attachments, thinking_level, max_output_tokens, images, assistant_mode, response_visual_intent, permission_mode, enabled_rule_files, post_edit_hook, active_plan_context, sdd_phase_hint, agent_target, window.label() == "main",
    ).await
}

pub(crate) async fn project_chat_workspace_inner(
    app: AppHandle,
    db: State<'_, DbState>,
    crypto: State<'_, CryptoState>,
    streams: State<'_, ActiveStreamsState>,
    approvals: State<'_, ToolApprovalState>,
    project_id: String,
    session_id: Option<String>,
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
    assistant_mode: Option<String>,
    response_visual_intent: Option<String>,
    permission_mode: Option<String>,
    enabled_rule_files: Option<Vec<String>>,
    post_edit_hook: Option<String>,
    active_plan_context: Option<String>,
    sdd_phase_hint: Option<String>,
    agent_target: Option<project_targets::AgentTarget>,
    desktop_main: bool,
) -> Result<ProjectWorkspaceChatReply, String> {
    let provider = load_active_runtime_provider(&db, &crypto)?;
    let mode_norm = assistant_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("work")
        .to_ascii_lowercase();
    let perm_norm = permission_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("ask")
        .to_ascii_lowercase();
    // Built-in openai_api supports real-time per-action approvals across all modes.
    // Non-interactive CLI adapters (claude_code / codex) cannot forward per-action prompts
    // in `ask` mode, so they only receive write/exec permissions when the user explicitly
    // grants `accept_edits` (Smart) or `bypass` (Full Auto).
    let is_work_intent = matches!(mode_norm.as_str(), "work" | "code");
    let cli_write_allowed = matches!(provider.provider_type.as_str(), "claude_code" | "codex")
        && matches!(perm_norm.as_str(), "accept_edits" | "bypass");
    let is_work_mode = is_work_intent && (provider.provider_type == "openai_api" || cli_write_allowed);
    let (code_dirs, task_repo) = route_chat_roots(
        project_paths, agent_target, desktop_main, is_work_mode, &perm_norm, session_id.as_deref(),
    ).await?;
    let mut workspace_dirs = code_dirs.clone();
    let docs_mirror_dir = if task_repo.is_some() { None } else {
        materialize_project_docs_mirror(&project_id, &docs_snapshot)
    };
    if let Some(ref mirror) = docs_mirror_dir {
        if !workspace_dirs.contains(mirror) {
            workspace_dirs.push(mirror.clone());
        }
    }
    let allow_workspace_write = is_work_mode && perm_norm != "plan" && !code_dirs.is_empty();
    let effective_perm = if is_work_mode { perm_norm.as_str() } else { "plan" };

    // Select the narrow prompt before any auto-context partition is read.
    // History, summaries, plans and documents are renderer inputs, not authority.
    let sys = if let Some(repo) = &task_repo {
        task_system_prompt(repo.root(), allow_workspace_write)
    } else {
        let project_rules_text = crate::ai_core::project_rules::build_enabled_project_rules_prompt(
            &code_dirs,
            enabled_rule_files.as_deref(),
        );

        build_workspace_system_prompt(&WorkspacePromptParams {
            assistant_mode: &mode_norm,
            response_visual_intent: response_visual_intent.as_deref(),
            permission_mode: effective_perm,
            allow_workspace_write,
            project_name: &project_name,
            project_role: &project_role,
            directory_tree: &directory_tree,
            active_doc_path: &active_doc_path,
            active_doc_content: &active_doc_content,
            learning_anchor: learning_anchor.as_deref(),
            context_summary: context_summary.as_deref(),
            docs_mirror_dir: docs_mirror_dir.as_deref(),
            code_dirs: &code_dirs,
            project_rules_text: project_rules_text.as_deref(),
            active_plan_context: active_plan_context.as_deref(),
            sdd_phase_hint: sdd_phase_hint.as_deref(),
        })
    };

    let mut msgs = vec![ChatMessage {
        role: "system".to_string(),
        content: sys,
    }];
    let history = if task_repo.is_some() { Vec::new() } else { history };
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

    let session_key = session_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("default")
        .to_string();
    let (_guard, cancel_rx) = register_stream(&streams, format!("project-chat:{session_key}"));
    if *cancel_rx.borrow() { return Err(ai_engine::STREAM_CANCELLED_ERR.into()); }
    let app_delta = app.clone();
    let app_act = app.clone();
    let sid_delta = session_key.clone();
    let sid_act = session_key.clone();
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

    let scoped_turn = task_repo.is_some();
    let approval_state = approvals.inner().clone();
    let approval_requester: Option<ToolApprovalCallback> = if allow_workspace_write {
        let app_appr = app.clone();
        let state_appr = approval_state.clone();
        let origin = session_key.clone();
        Some(Arc::new(move |mut req: ToolApprovalRequest| {
            req.session_id = origin.clone();
            let app_inner = app_appr.clone();
            let state_inner = state_appr.clone();
            Box::pin(async move {
                let id = req.approval_id.clone();
                let (_pending, rx) = state_inner.register_request(&id, &req.session_id)?;
                let emitted = if scoped_turn {
                    app_inner.emit_to("main", "tool-approval-request", &req)
                } else {
                    app_inner.emit("tool-approval-request", &req)
                };
                if let Err(e) = emitted {
                    return Err(format!("推送工具审批卡片失败: {e}"));
                }
                match tokio::time::timeout(std::time::Duration::from_secs(300), rx).await {
                    Ok(Ok(decision)) => Ok(decision),
                    Ok(Err(_)) => {
                        Ok(ToolApprovalDecision::Deny)
                    }
                    Err(_) => {
                        Err("等待用户审批超时（300秒），已自动拒绝".to_string())
                    }
                }
            })
        }))
    } else {
        None
    };


    let workspace_test_runner: Option<ai_engine::WorkspaceTestCallback> =
        if let (true, true, Some(root), Some((thread, turn))) = (
            desktop_main, allow_workspace_write, code_dirs.first().cloned(), session_key.rsplit_once(":run:"),
        ) {
            if thread.is_empty() || turn.is_empty() {
                None
            } else {
                let host = app.clone();
                let thread_id = thread.to_string();
                let turn_id = session_key.clone();
                let test_repo = task_repo.clone();
                Some(Arc::new(move |tool_call_id, phase, preset, stop| {
                    let host = host.clone();
                    let root = std::path::PathBuf::from(&root);
                    let test_repo = test_repo.clone();
                    let owner = crate::ai_core::task_core::TaskOwner {
                        thread_id: thread_id.clone(), turn_id: turn_id.clone(), tool_call_id,
                    };
                    Box::pin(async move {
                        let manifest = if let Some(repo) = &test_repo {
                            if preset != "maven-test" {
                                return Err("单仓模式目前仅支持 Maven Java 测试".into());
                            }
                            Some(repo.maven_snapshot()?)
                        } else { None };
                        let runtime = host.state::<crate::ai_core::task_core::TaskRuntime>();
                        let db = host.state::<DbState>();
                        let sink = |event: crate::ai_core::task_core::TaskEvent| {
                            let _ = host.emit_to("main", "workspace-task-event", event);
                        };
                        let is_after_edit = phase.is_after_edit();
                        let result = crate::commands::project_check::run_agent_workspace_test(
                            &runtime, &db, &root, owner, phase, preset, stop, &sink,
                            |action| async {
                                let consent = crate::commands::project_check::confirm_test(host.clone(), action, true, is_after_edit).await;
                                if let Some(repo) = &test_repo {
                                    return consent && repo.verify().await.is_ok()
                                        && repo.maven_snapshot().as_ref().ok() == manifest.as_ref();
                                }
                                consent
                            },
                        ).await;
                        if result.is_err() {
                            if let Some(repo) = &test_repo {
                                repo.verify().await?;
                                if repo.maven_snapshot().ok() != manifest {
                                    return Err("审批时的 Maven 清单或配置已变化，未运行测试".into());
                                }
                            }
                        }
                        result
                    })
                }))
            }
        } else {
            None
        };

    let is_local_native_test_turn = scoped_turn || workspace_test_runner.is_some();
    let app_usage = app.clone();
    let sid_usage = session_key.clone();
    let session_scope = session_key
        .rsplit_once(":run:")
        .map_or(session_key.as_str(), |(s, _)| s)
        .to_string();
    let opts = ai_engine::StreamOptions {
        temperature: 0.35,
        read_only_tools: !workspace_dirs.is_empty(),
        workspace_dirs,
        thinking_level,
        max_output_tokens,
        user_images,
        assistant_mode: Some(mode_norm.clone()),
        permission_mode: Some(effective_perm.to_string()),
        allow_workspace_write,
        writable_dirs: code_dirs,
        explicit_temperature: None,
        approval_requester,
        approval_state: Some(approval_state),
        approval_session_scope: Some(session_scope.clone()),
        workspace_test_runner,
        post_edit_hook: post_edit_hook.filter(|_| task_repo.is_none())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        usage_reporter: Some(Arc::new(move |u: ai_engine::TokenUsage| {
            let _ = app_usage.emit(
                "project-chat-usage",
                ProjectChatUsagePayload {
                    session_id: sid_usage.clone(),
                    prompt_tokens: u.prompt_tokens,
                    completion_tokens: u.completion_tokens,
                    total_tokens: u.total_tokens,
                },
            );
        })),
        prompt_cache_key: (!scoped_turn).then(|| format!("project-chat:{session_scope}")),
        volatile_turn_context: None,
        mcp_servers_json: None,
        task_repo,
    };
    let mut reply = ai_engine::stream_workspace_chat(
        &provider,
        &msgs,
        opts,
        Some(cancel_rx),
        move |delta| {
            let payload = ProjectChatStreamDelta {
                delta: delta.to_string(), session_id: sid_delta.clone(),
            };
            if is_local_native_test_turn {
                let _ = app_delta.emit_to("main", "project-chat-stream", payload);
            } else {
                let _ = app_delta.emit("project-chat-stream", payload);
            }
        },
        move |activity| {
            let payload = ProjectChatStreamDelta {
                delta: activity.to_string(), session_id: sid_act.clone(),
            };
            if is_local_native_test_turn {
                let _ = app_act.emit_to("main", "project-chat-activity", payload);
            } else {
                let _ = app_act.emit("project-chat-activity", payload);
            }
        },
    )
    .await?;

    reply.text = reply.text.trim().to_string();
    if reply.finish_reason.is_some() {
        Ok(ProjectWorkspaceChatReply::Incomplete(reply))
    } else {
        Ok(ProjectWorkspaceChatReply::Text(reply.text))
    }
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

#[cfg(test)]
mod tests {

    #[test]
    fn task_prompt_matches_selected_permissions() {
        let plan = super::task_system_prompt("/private/work/repo", false);
        let ask = super::task_system_prompt("/private/work/repo", true);
        assert!(plan.contains("不得修改、执行测试"));
        assert!(!plan.contains("patch_file") && !plan.contains("run_workspace_test"));
        assert!(ask.contains("patch_file") && ask.contains("mvn -o test"));
        assert!(!ask.contains("run_workspace_command") && !ask.contains("delegate_subagent"));
    }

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
    fn chat_must_never_authorize_pasted_paths() {
        assert!(explicit_code_dirs(None).is_empty());
        assert!(explicit_code_dirs(Some(vec![".".into(),"/".into()])).is_empty());
        let tmp=std::env::temp_dir().canonicalize().unwrap().to_string_lossy().into_owned();
        assert_eq!(explicit_code_dirs(Some(vec![tmp.clone()])),vec![tmp]);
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

