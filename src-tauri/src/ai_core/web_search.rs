//! Extracted DuckDuckGo HTML web search utility for read-only agent grounding.

use std::time::Duration;

const DDG_SEARCH_HOST: &str = "html.duckduckgo.com";
const DDG_SEARCH_PATH: &str = "/html/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebSearchHit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

pub fn decode_basic_html_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

pub fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_basic_html_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_attr_value(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(decode_basic_html_entities(&rest[..end]))
}

fn normalize_ddg_href(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(pos) = trimmed.find("uddg=") {
        let enc = &trimmed[pos + 5..];
        let enc = enc.split('&').next().unwrap_or(enc);
        let bytes = enc.as_bytes();
        let mut decoded = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                        decoded.push(val);
                        i += 3;
                        continue;
                    }
                }
            }
            if bytes[i] == b'+' {
                decoded.push(b' ');
            } else {
                decoded.push(bytes[i]);
            }
            i += 1;
        }
        if let Ok(s) = String::from_utf8(decoded) {
            if s.starts_with("http://") || s.starts_with("https://") {
                return s;
            }
        }
    }
    if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_string()
    }
}

pub fn parse_ddg_search_results(html: &str, max_results: usize) -> Vec<WebSearchHit> {
    let mut hits = Vec::new();
    let mut cursor = 0usize;
    let marker = "class=\"result__a\"";
    while hits.len() < max_results {
        let Some(pos) = html[cursor..].find(marker) else {
            break;
        };
        let abs_pos = cursor + pos;
        let tag_start = html[..abs_pos].rfind('<').unwrap_or(abs_pos);
        let Some(tag_end_rel) = html[abs_pos..].find('>') else {
            break;
        };
        let tag_end = abs_pos + tag_end_rel;
        let a_tag = &html[tag_start..=tag_end];
        let url = extract_attr_value(a_tag, "href")
            .map(|h| normalize_ddg_href(&h))
            .unwrap_or_default();

        let Some(close_a_rel) = html[tag_end + 1..].find("</a>") else {
            break;
        };
        let title_raw = &html[tag_end + 1..tag_end + 1 + close_a_rel];
        let title = strip_html_tags(title_raw);

        let after_title = tag_end + 1 + close_a_rel + 4;
        let snippet_window_end = (after_title + 2200).min(html.len());
        let window = &html[after_title..snippet_window_end];
        let snippet = if let Some(sp) = window.find("result__snippet") {
            let s_rest = &window[sp..];
            if let Some(gt) = s_rest.find('>') {
                let inner = &s_rest[gt + 1..];
                let end_idx = inner
                    .find("</a>")
                    .or_else(|| inner.find("</div>"))
                    .unwrap_or_else(|| inner.len().min(500));
                strip_html_tags(&inner[..end_idx])
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        if !title.is_empty() && !url.is_empty() {
            hits.push(WebSearchHit {
                title,
                url,
                snippet,
            });
        }
        cursor = after_title;
    }
    hits
}

pub async fn run_web_search(query: &str, max_results: usize) -> String {
    let q = query.trim();
    if q.is_empty() {
        return "搜索关键词不能为空。".to_string();
    }
    let limit = max_results.clamp(1, 8);
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (compatible; DevNoteStudio/1.0)")
        .build()
    {
        Ok(c) => c,
        Err(e) => return format!("创建搜索客户端失败: {e}"),
    };
    let endpoint = format!("https://{DDG_SEARCH_HOST}{DDG_SEARCH_PATH}");
    let resp = match client.get(&endpoint).query(&[("q", q)]).send().await {
        Ok(r) => r,
        Err(e) => return format!("联网搜索请求失败（请检查网络环境）: {e}"),
    };
    let status = resp.status();
    let html = match resp.text().await {
        Ok(t) => t,
        Err(e) => return format!("读取搜索结果失败: {e}"),
    };
    if !status.is_success() {
        return format!("联网搜索返回 HTTP {}", status.as_u16());
    }
    let hits = parse_ddg_search_results(&html, limit);
    if hits.is_empty() {
        return format!("未检索到与「{q}」相关的公开网页结果。");
    }
    let mut lines = vec![format!("联网搜索「{q}」返回 {} 条结果：", hits.len())];
    for (idx, hit) in hits.iter().enumerate() {
        lines.push(format!(
            "{}. {}\n   URL: {}\n   摘要: {}",
            idx + 1,
            hit.title,
            hit.url,
            if hit.snippet.is_empty() {
                "（无摘要）"
            } else {
                hit.snippet.as_str()
            }
        ));
    }
    lines.join("\n")
}
