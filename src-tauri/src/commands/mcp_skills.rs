use super::*;

// ============================================================
// 8. Hermes 本机 MCP 与 Skills 自动扫描（Claude / Cursor / Codex / Agents）
// ============================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedMcpServerItem {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub url: Option<String>,
    pub env_keys: Vec<String>,
    pub source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedSkillItem {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub source: String,
    pub file_path: String,
}

fn parse_mcp_json_file(
    path: &std::path::Path,
    source_label: &str,
    out: &mut Vec<ScannedMcpServerItem>,
) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let servers = val
        .get("mcpServers")
        .or_else(|| val.get("mcp_servers"))
        .and_then(|v| v.as_object());
    let Some(map) = servers else {
        return;
    };
    for (name, cfg) in map {
        let Some(obj) = cfg.as_object() else {
            continue;
        };
        let url = obj
            .get("url")
            .or_else(|| obj.get("serverUrl"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let command = obj
            .get("command")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let args = obj
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let env_keys = obj
            .get("env")
            .and_then(|v| v.as_object())
            .map(|e| e.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        let transport = obj
            .get("type")
            .or_else(|| obj.get("transport"))
            .and_then(|v| v.as_str())
            .map(|s| {
                let low = s.to_ascii_lowercase();
                if low.contains("sse") {
                    "sse".to_string()
                } else if low.contains("http") {
                    "http".to_string()
                } else {
                    "stdio".to_string()
                }
            })
            .unwrap_or_else(|| {
                if url.is_some() {
                    "http".to_string()
                } else {
                    "stdio".to_string()
                }
            });
        out.push(ScannedMcpServerItem {
            id: format!("scan:{}:{}", source_label, name),
            name: name.clone(),
            transport,
            command,
            args,
            url,
            env_keys,
            source: source_label.to_string(),
        });
    }
}

fn parse_codex_toml_mcp(
    path: &std::path::Path,
    source_label: &str,
    out: &mut Vec<ScannedMcpServerItem>,
) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let mut current_name: Option<String> = None;
    let mut command: Option<String> = None;
    let mut url: Option<String> = None;
    let mut args: Vec<String> = Vec::new();

    let flush = |name_opt: &mut Option<String>,
                 cmd: &mut Option<String>,
                 u: &mut Option<String>,
                 a: &mut Vec<String>,
                 dest: &mut Vec<ScannedMcpServerItem>| {
        if let Some(name) = name_opt.take() {
            let transport = if u.is_some() {
                "http".to_string()
            } else {
                "stdio".to_string()
            };
            dest.push(ScannedMcpServerItem {
                id: format!("scan:{}:{}", source_label, name),
                name,
                transport,
                command: cmd.take(),
                args: std::mem::take(a),
                url: u.take(),
                env_keys: Vec::new(),
                source: source_label.to_string(),
            });
        }
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            flush(&mut current_name, &mut command, &mut url, &mut args, out);
            let inner = trimmed.trim_matches(|c| c == '[' || c == ']').trim();
            if let Some(rest) = inner.strip_prefix("mcp_servers.") {
                let clean = rest.split('.').next().unwrap_or(rest).trim_matches('"').trim();
                if !clean.is_empty() {
                    current_name = Some(clean.to_string());
                }
            }
            continue;
        }
        if current_name.is_none() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            if key == "command" && !val.is_empty() {
                command = Some(val.to_string());
            } else if key == "url" && !val.is_empty() {
                url = Some(val.to_string());
            } else if key == "args" && v.trim().starts_with('[') {
                if let Ok(arr) = serde_json::from_str::<Vec<String>>(v.trim()) {
                    args = arr;
                }
            }
        }
    }
    flush(&mut current_name, &mut command, &mut url, &mut args, out);
}

#[tauri::command]
pub fn scan_local_mcp_servers(project_dir: Option<String>) -> Result<Vec<ScannedMcpServerItem>, String> {
    let mut results = Vec::new();
    if let Some(home) = dirs::home_dir() {
        parse_mcp_json_file(&home.join(".claude.json"), "~/.claude.json", &mut results);
        parse_mcp_json_file(&home.join(".claude").join("settings.json"), "~/.claude/settings.json", &mut results);
        parse_mcp_json_file(&home.join(".cursor").join("mcp.json"), "~/.cursor/mcp.json", &mut results);
        parse_mcp_json_file(&home.join(".codeium").join("windsurf").join("mcp_config.json"), "~/.codeium/windsurf/mcp_config.json", &mut results);
        parse_mcp_json_file(&home.join(".config").join("devnote").join("mcp.json"), "~/.config/devnote/mcp.json", &mut results);
        parse_codex_toml_mcp(&home.join(".codex").join("config.toml"), "~/.codex/config.toml", &mut results);
    }
    // 兼容 Windows (%APPDATA%) 与 macOS (~/Library/Application Support) 下的 Claude Desktop / VS Code 配置
    if let Some(cfg_dir) = dirs::config_dir() {
        parse_mcp_json_file(
            &cfg_dir.join("Claude").join("claude_desktop_config.json"),
            "Claude Desktop",
            &mut results,
        );
        parse_mcp_json_file(
            &cfg_dir.join("Code").join("User").join("mcp.json"),
            "VS Code",
            &mut results,
        );
    }
    if let Some(pdir) = project_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = std::path::Path::new(pdir);
        parse_mcp_json_file(&p.join(".mcp.json"), ".mcp.json", &mut results);
        parse_mcp_json_file(&p.join(".cursor").join("mcp.json"), ".cursor/mcp.json", &mut results);
    }
    Ok(results)
}

fn parse_skill_markdown(
    skill_md_path: &std::path::Path,
    fallback_slug: &str,
    source_label: &str,
) -> Option<ScannedSkillItem> {
    let raw = std::fs::read_to_string(skill_md_path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut name = fallback_slug.to_string();
    let mut description = String::new();
    let mut body = trimmed.to_string();

    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end_idx) = rest.find("\n---") {
            let fm = &rest[..end_idx];
            body = rest[end_idx + 4..].trim().to_string();
            for line in fm.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                    if key == "name" && !val.is_empty() {
                        name = val;
                    } else if key == "description" && !val.is_empty() {
                        description = val;
                    }
                }
            }
        }
    }

    if description.is_empty() {
        description = body
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
            .unwrap_or("本机扫描导入的 Agent 技能")
            .chars()
            .take(120)
            .collect();
    }

    let slug = fallback_slug
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' })
        .collect::<String>();

    Some(ScannedSkillItem {
        slug: if slug.is_empty() { "local-skill".to_string() } else { slug },
        name,
        description,
        instructions: body.chars().take(6000).collect(),
        source: source_label.to_string(),
        file_path: skill_md_path.to_string_lossy().to_string(),
    })
}

fn scan_skills_in_dir(
    root: &std::path::Path,
    source_label: &str,
    out: &mut Vec<ScannedSkillItem>,
) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let skill_file = p.join("SKILL.md");
            if skill_file.is_file() {
                let folder_name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("skill");
                if let Some(item) = parse_skill_markdown(&skill_file, folder_name, source_label) {
                    out.push(item);
                }
            }
        } else if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("md"))
                .unwrap_or(false)
        {
            let stem = p
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("skill");
            if let Some(item) = parse_skill_markdown(&p, stem, source_label) {
                out.push(item);
            }
        }
    }
}

#[tauri::command]
pub fn scan_local_skills(project_dir: Option<String>) -> Result<Vec<ScannedSkillItem>, String> {
    let mut results = Vec::new();
    if let Some(home) = dirs::home_dir() {
        scan_skills_in_dir(&home.join(".claude").join("skills"), "~/.claude/skills", &mut results);
        scan_skills_in_dir(&home.join(".codex").join("skills"), "~/.codex/skills", &mut results);
        scan_skills_in_dir(&home.join(".agents").join("skills"), "~/.agents/skills", &mut results);
        scan_skills_in_dir(&home.join(".cursor").join("skills"), "~/.cursor/skills", &mut results);
    }
    if let Some(cfg_dir) = dirs::config_dir() {
        scan_skills_in_dir(&cfg_dir.join("Claude").join("skills"), "Claude Config Skills", &mut results);
    }
    if let Some(pdir) = project_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let p = std::path::Path::new(pdir);
        scan_skills_in_dir(&p.join(".claude").join("skills"), ".claude/skills", &mut results);
        scan_skills_in_dir(&p.join(".codex").join("skills"), ".codex/skills", &mut results);
        scan_skills_in_dir(&p.join(".agents").join("skills"), ".agents/skills", &mut results);
        scan_skills_in_dir(&p.join(".cursor").join("skills"), ".cursor/skills", &mut results);
    }
    Ok(results)
}


// =====================================================================
// Module B: Live MCP Client (JSON-RPC 2.0 tools/list & tools/call)
// =====================================================================

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct McpToolDef {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpProbeResult {
    pub success: bool,
    pub server_name: String,
    pub tools: Vec<McpToolDef>,
    pub elapsed_ms: u64,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolCallResult {
    pub success: bool,
    pub is_error: bool,
    pub content: String,
    pub elapsed_ms: u64,
}

fn parse_mcp_tools_from_response(val: &serde_json::Value) -> Vec<McpToolDef> {
    let Some(arr) = val.get("result").and_then(|r| r.get("tools")).and_then(|t| t.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let description = item
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .to_string();
            let input_schema = item
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({ "type": "object", "properties": {} }));
            Some(McpToolDef {
                name,
                description,
                input_schema,
            })
        })
        .collect()
}

async fn run_mcp_stdio_session(
    command: &str,
    args: &[String],
    env_map: &std::collections::HashMap<String, String>,
    requests: Vec<serde_json::Value>,
    target_id: i64,
) -> Result<serde_json::Value, String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let clean_cmd = command.trim();
    if clean_cmd.is_empty() {
        return Err("MCP stdio 启动命令不能为空".to_string());
    }
    let mut cmd = build_platform_command(clean_cmd);
    for a in args {
        cmd.arg(a);
    }
    for (k, v) in env_map {
        cmd.env(k, v);
    }
    cmd.stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 MCP 服务进程 `{clean_cmd}` 失败: {e}"))?;
    let mut stdin = child.stdin.take().ok_or_else(|| "无法打开 MCP stdin".to_string())?;
    let stdout = child.stdout.take().ok_or_else(|| "无法打开 MCP stdout".to_string())?;

    let mut payload = String::new();
    for req in requests {
        payload.push_str(&req.to_string());
        payload.push('\n');
    }
    let write_task = tokio::spawn(async move {
        let _ = stdin.write_all(payload.as_bytes()).await;
        let _ = stdin.flush().await;
        tokio::time::sleep(std::time::Duration::from_secs(12)).await;
    });

    let mut reader = BufReader::new(stdout).lines();
    let res = tokio::time::timeout(std::time::Duration::from_secs(15), async {
        while let Ok(Some(line)) = reader.next_line().await {
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if val.get("id").and_then(|v| v.as_i64()) == Some(target_id) {
                    return Ok(val);
                }
            }
        }
        Err("MCP 进程已退出，未收到目标 JSON-RPC 响应".to_string())
    })
    .await
    .map_err(|_| "MCP 握手或调用超时（15秒）".to_string())?;

    write_task.abort();
    let _ = child.kill().await;
    res
}

#[tauri::command]
pub async fn probe_mcp_server(
    transport: String,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    env: Option<std::collections::HashMap<String, String>>,
) -> Result<McpProbeResult, String> {
    let started = std::time::Instant::now();
    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "DevNote Studio", "version": "1.5.1" }
        }
    });
    let notify_req = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let list_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });

    let response = if transport.eq_ignore_ascii_case("stdio") {
        let cmd_str = command.unwrap_or_default();
        run_mcp_stdio_session(
            &cmd_str,
            &args.unwrap_or_default(),
            &env.unwrap_or_default(),
            vec![init_req, notify_req, list_req],
            2,
        )
        .await?
    } else {
        let endpoint = url.unwrap_or_default().trim().to_string();
        if endpoint.is_empty() {
            return Err("HTTP/SSE MCP 服务地址不能为空".to_string());
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
        let _ = client.post(&endpoint).json(&init_req).send().await;
        let resp = client
            .post(&endpoint)
            .json(&list_req)
            .send()
            .await
            .map_err(|e| format!("请求远程 MCP 服务失败: {e}"))?;
        let text = resp.text().await.map_err(|e| format!("读取 MCP 响应失败: {e}"))?;
        serde_json::from_str::<serde_json::Value>(&text)
            .map_err(|e| format!("解析 MCP JSON-RPC 响应失败: {e}"))?
    };

    let elapsed_ms = started.elapsed().as_millis() as u64;
    if let Some(err_obj) = response.get("error") {
        return Ok(McpProbeResult {
            success: false,
            server_name: String::new(),
            tools: Vec::new(),
            elapsed_ms,
            message: format!("MCP 返回错误: {err_obj}"),
        });
    }
    let tools = parse_mcp_tools_from_response(&response);
    Ok(McpProbeResult {
        success: true,
        server_name: String::new(),
        message: format!("探测成功，发现 {} 个可用工具", tools.len()),
        tools,
        elapsed_ms,
    })
}

#[tauri::command]
pub async fn call_mcp_tool(
    transport: String,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    env: Option<std::collections::HashMap<String, String>>,
    tool_name: String,
    arguments_json: Option<String>,
) -> Result<McpToolCallResult, String> {
    let started = std::time::Instant::now();
    let clean_tool = tool_name.trim();
    if clean_tool.is_empty() {
        return Err("工具名称不能为空".to_string());
    }
    let parsed_args: serde_json::Value = match arguments_json.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => serde_json::from_str(raw).map_err(|e| format!("工具参数 JSON 格式非法: {e}"))?,
        None => serde_json::json!({}),
    };

    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "DevNote Studio", "version": "1.5.1" }
        }
    });
    let notify_req = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let call_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": clean_tool,
            "arguments": parsed_args
        }
    });

    let response = if transport.eq_ignore_ascii_case("stdio") {
        run_mcp_stdio_session(
            &command.unwrap_or_default(),
            &args.unwrap_or_default(),
            &env.unwrap_or_default(),
            vec![init_req, notify_req, call_req],
            3,
        )
        .await?
    } else {
        let endpoint = url.unwrap_or_default().trim().to_string();
        if endpoint.is_empty() {
            return Err("HTTP/SSE MCP 服务地址不能为空".to_string());
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
        let resp = client
            .post(&endpoint)
            .json(&call_req)
            .send()
            .await
            .map_err(|e| format!("调用远程 MCP 工具失败: {e}"))?;
        let text = resp.text().await.map_err(|e| format!("读取工具响应失败: {e}"))?;
        serde_json::from_str::<serde_json::Value>(&text)
            .map_err(|e| format!("解析工具响应失败: {e}"))?
    };

    let elapsed_ms = started.elapsed().as_millis() as u64;
    if let Some(err_obj) = response.get("error") {
        return Ok(McpToolCallResult {
            success: false,
            is_error: true,
            content: serde_json::to_string_pretty(err_obj).unwrap_or_else(|_| err_obj.to_string()),
            elapsed_ms,
        });
    }
    let result = response.get("result").cloned().unwrap_or(serde_json::Value::Null);
    let is_error = result.get("isError").and_then(|v| v.as_bool()).unwrap_or(false);
    let content = if let Some(arr) = result.get("content").and_then(|c| c.as_array()) {
        arr.iter()
            .filter_map(|item| item.get("text").and_then(|t| t.as_str()).map(|s| s.to_string()))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string())
    };
    Ok(McpToolCallResult {
        success: !is_error,
        is_error,
        content,
        elapsed_ms,
    })
}

