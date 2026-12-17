use super::*;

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

pub(crate) fn extract_attr_value(tag: &str, attr: &str) -> Option<String> {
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
        "ls-agent 连通性测试：已成功接入，可发送 /projects 查看项目、/project <序号> 切换项目、/sessions 查看会话。".to_string(),
        access_token,
    )
    .await
}



#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserChromeStatus {
    pub detected: bool,
    pub executable_path: Option<String>,
    pub install_hint: String,
}

#[tauri::command]
pub fn browser_detect_chrome() -> Result<BrowserChromeStatus, String> {
    let bin = detect_local_chromium_bin();
    let detected = bin.is_some();
    let install_hint = if detected {
        "已检测到本机 Chrome/Chromium，支持真实 Headless 渲染与截图".to_string()
    } else if cfg!(target_os = "macos") {
        "未检测到 Chrome/Edge，自动化测试将降级为纯 HTTP 抓取模式。可通过 brew install --cask google-chrome 安装。".to_string()
    } else if cfg!(target_os = "windows") {
        "未检测到 Chrome/Edge，自动化测试将降级为纯 HTTP 抓取模式。请安装 Google Chrome 或 Microsoft Edge。".to_string()
    } else {
        "未检测到 Chrome/Chromium，自动化测试将降级为纯 HTTP 抓取模式。请安装 chromium-browser 或 google-chrome。".to_string()
    };
    Ok(BrowserChromeStatus {
        detected,
        executable_path: bin,
        install_hint,
    })
}
