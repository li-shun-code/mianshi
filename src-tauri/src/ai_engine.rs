use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeProvider {
    pub id: Option<i64>,
    pub name: String,
    pub provider_type: String, // openai_api | claude_code | codex | pi | custom_cli
    pub base_url: String,
    pub api_key: String,
    pub model_name: String,
    pub cli_command: String,
    pub cli_args: String,
    pub working_dir: String,
    pub timeout_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalCliStatus {
    pub id: String,
    pub label: String,
    pub provider_type: String,
    pub command: String,
    pub installed: bool,
    pub resolved_path: String,
    pub version: String,
    pub install_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult {
    pub success: bool,
    pub elapsed_ms: u128,
    pub reply: String,
    pub message: String,
}

/// 跨平台（macOS & Windows）常见 CLI 可执行路径探测
fn candidate_bin_dirs() -> Vec<PathBuf> {
    let mut dirs_list = Vec::new();
    if let Ok(path_var) = std::env::var("PATH") {
        for p in std::env::split_paths(&path_var) {
            dirs_list.push(p);
        }
    }

    #[cfg(target_os = "macos")]
    {
        dirs_list.push(PathBuf::from("/opt/homebrew/bin"));
        dirs_list.push(PathBuf::from("/usr/local/bin"));
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join(".local/bin"));
            dirs_list.push(home.join(".npm-global/bin"));
            dirs_list.push(home.join(".volta/bin"));
            dirs_list.push(home.join(".cargo/bin"));
            dirs_list.push(home.join("Library/pnpm"));
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            dirs_list.push(PathBuf::from(&appdata).join("npm"));
        }
        if let Ok(program_files) = std::env::var("ProgramFiles") {
            dirs_list.push(PathBuf::from(&program_files).join("nodejs"));
        }
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            dirs_list.push(PathBuf::from(&local_appdata).join("Programs"));
            dirs_list.push(PathBuf::from(&local_appdata).join("pnpm"));
            dirs_list.push(PathBuf::from(&local_appdata).join("Microsoft").join("WinGet").join("Links"));
        }
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join(".local").join("bin"));
            dirs_list.push(home.join(".cargo").join("bin"));
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dirs_list.push(PathBuf::from("/usr/local/bin"));
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join(".local/bin"));
            dirs_list.push(home.join(".npm-global/bin"));
        }
    }

    dirs_list
}

pub fn resolve_executable(cmd: &str) -> Option<PathBuf> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);

    #[cfg(target_os = "windows")]
    {
        let win_exts = [".exe", ".cmd", ".bat", ".com"];
        if direct.is_absolute() {
            // 若传入的是无后缀的 npm POSIX shim（如 C:\Program Files\nodejs\claude），优先改用同目录 .exe/.cmd/.bat
            if direct.extension().is_none() {
                for ext in win_exts {
                    let with_ext = PathBuf::from(format!("{trimmed}{ext}"));
                    if with_ext.is_file() {
                        return Some(with_ext);
                    }
                }
            }
            if direct.is_file() {
                return Some(direct.to_path_buf());
            }
            return None;
        }

        let lower = trimmed.to_ascii_lowercase();
        let has_win_ext = win_exts.iter().any(|e| lower.ends_with(e));
        for dir in candidate_bin_dirs() {
            if has_win_ext {
                let candidate = dir.join(trimmed);
                if candidate.is_file() {
                    return Some(candidate);
                }
            } else {
                for ext in win_exts {
                    let candidate = dir.join(format!("{trimmed}{ext}"));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
        None
    }

    #[cfg(not(target_os = "windows"))]
    {
        if direct.is_absolute() && direct.is_file() {
            return Some(direct.to_path_buf());
        }
        for dir in candidate_bin_dirs() {
            let candidate = dir.join(trimmed);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
}

fn build_cli_command(program: &Path, args: &[String]) -> Command {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let ext = program
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "cmd" || ext == "bat" {
            // 使用 cmd /D /S /C + 外层引号包裹，安全处理含空格路径（如 C:\Program Files\nodejs\claude.cmd）与任意参数
            let mut std_cmd = std::process::Command::new("cmd");
            std_cmd.arg("/D").arg("/S").arg("/C");
            let mut raw = String::from("\"");
            raw.push('"');
            raw.push_str(&program.to_string_lossy().replace('"', "\"\""));
            raw.push('"');
            for a in args {
                raw.push(' ');
                if a.is_empty() || a.contains([' ', '\t', '"', '&', '|', '<', '>', '^']) {
                    raw.push('"');
                    raw.push_str(&a.replace('"', "\"\""));
                    raw.push('"');
                } else {
                    raw.push_str(a);
                }
            }
            raw.push('"');
            std_cmd.raw_arg(raw);
            // CREATE_NO_WINDOW (0x08000000): Windows 下避免闪出黑框命令行窗口
            std_cmd.creation_flags(0x08000000);
            Command::from(std_cmd)
        } else {
            let mut cmd = Command::new(program);
            cmd.args(args);
            cmd.creation_flags(0x08000000);
            cmd
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut cmd = Command::new(program);
        cmd.args(args);
        // 补充常见 PATH，确保 macOS GUI App 启动时能找到 node / npm / homebrew 依赖
        let mut paths = candidate_bin_dirs();
        paths.dedup();
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
        cmd
    }
}

async fn probe_cli_version(program: &Path) -> String {
    let mut cmd = build_cli_command(program, &[String::from("--version")]);
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let fut = cmd.output();
    match tokio::time::timeout(Duration::from_secs(5), fut).await {
        Ok(Ok(out)) => {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let fallback = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let first = if !text.is_empty() { text } else { fallback };
            first.lines().next().unwrap_or("已安装").chars().take(60).collect()
        }
        _ => "已检测到可执行文件".to_string(),
    }
}

pub async fn detect_local_clis() -> Vec<LocalCliStatus> {
    let specs = [
        (
            "claude_code",
            "Claude Code",
            "claude_code",
            "claude",
            "npm install -g @anthropic-ai/claude-code",
        ),
        (
            "codex",
            "OpenAI Codex CLI",
            "codex",
            "codex",
            "npm install -g @openai/codex",
        ),
        (
            "pi",
            "Pi Coding Agent",
            "pi",
            "pi",
            "npm install -g @mariozechner/pi-coding-agent",
        ),
        (
            "edge_tts",
            "Edge-TTS 语音引擎",
            "edge_tts",
            "edge-tts",
            "pip install edge-tts",
        ),
    ];

    let mut results = Vec::new();
    for (id, label, ptype, bin_name, hint) in specs {
        if let Some(resolved) = resolve_executable(bin_name) {
            let version = probe_cli_version(&resolved).await;
            results.push(LocalCliStatus {
                id: id.to_string(),
                label: label.to_string(),
                provider_type: ptype.to_string(),
                command: bin_name.to_string(),
                installed: true,
                resolved_path: resolved.to_string_lossy().to_string(),
                version,
                install_hint: hint.to_string(),
            });
        } else {
            results.push(LocalCliStatus {
                id: id.to_string(),
                label: label.to_string(),
                provider_type: ptype.to_string(),
                command: bin_name.to_string(),
                installed: false,
                resolved_path: String::new(),
                version: String::new(),
                install_hint: hint.to_string(),
            });
        }
    }
    results
}

fn format_messages_as_prompt(messages: &[ChatMessage]) -> String {
    let mut buf = String::new();
    for m in messages {
        let tag = match m.role.as_str() {
            "system" => "[系统指令]",
            "assistant" => "[面试官/助手]",
            _ => "[用户/候选人]",
        };
        buf.push_str(tag);
        buf.push('\n');
        buf.push_str(&m.content);
        buf.push_str("\n\n");
    }
    buf.push_str("请直接输出你的回复正文，不要输出多余的思考过程或元说明。");
    buf
}

fn parse_extra_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut in_token = false;

    for ch in raw.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            in_token = true;
        } else if ch.is_whitespace() {
            if in_token {
                args.push(std::mem::take(&mut cur));
                in_token = false;
            }
        } else {
            cur.push(ch);
            in_token = true;
        }
    }
    if in_token {
        args.push(cur);
    }
    args
}

fn has_cli_flag(args: &[String], flag: &str) -> bool {
    let eq_prefix = format!("{flag}=");
    args.iter().any(|a| a == flag || a.starts_with(&eq_prefix))
}

fn cli_flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let eq_prefix = format!("{flag}=");
    for (idx, a) in args.iter().enumerate() {
        if let Some(val) = a.strip_prefix(&eq_prefix) {
            return Some(val);
        }
        if a == flag {
            return args.get(idx + 1).map(|s| s.as_str());
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CliStreamMode {
    ClaudeStreamJson,
    CodexJsonl,
    RawText,
}

#[derive(Default)]
struct ClaudeStreamState {
    saw_partial: bool,
    error_message: Option<String>,
}

impl ClaudeStreamState {
    fn handle_line<F>(&mut self, line: &str, full: &mut String, on_delta: &mut F)
    where
        F: FnMut(&str),
    {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        let Ok(ev) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            return;
        };
        let etype = ev.get("type").and_then(|v| v.as_str()).unwrap_or("");

        match etype {
            "stream_event" => {
                let inner_type = ev
                    .pointer("/event/type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if inner_type == "message_start" {
                    self.saw_partial = false;
                } else if inner_type == "content_block_delta"
                    && ev.pointer("/event/delta/type").and_then(|v| v.as_str())
                        == Some("text_delta")
                {
                    if let Some(text) = ev.pointer("/event/delta/text").and_then(|v| v.as_str()) {
                        if !text.is_empty() {
                            self.saw_partial = true;
                            full.push_str(text);
                            on_delta(text);
                        }
                    }
                }
            }
            "assistant" => {
                if !self.saw_partial {
                    if let Some(blocks) = ev.pointer("/message/content").and_then(|v| v.as_array())
                    {
                        for b in blocks {
                            if b.get("type").and_then(|v| v.as_str()) == Some("text") {
                                if let Some(text) = b.get("text").and_then(|v| v.as_str()) {
                                    if !text.is_empty() {
                                        full.push_str(text);
                                        on_delta(text);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "result" => {
                let is_err = ev
                    .get("is_error")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if is_err {
                    let msg = ev
                        .get("result")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .or_else(|| {
                            ev.get("errors").and_then(|v| v.as_array()).map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.as_str())
                                    .collect::<Vec<_>>()
                                    .join("; ")
                            })
                        })
                        .unwrap_or_else(|| "Claude Code 执行返回错误".to_string());
                    self.error_message = Some(msg);
                } else if full.is_empty() {
                    if let Some(res_text) = ev.get("result").and_then(|v| v.as_str()) {
                        if !res_text.is_empty() {
                            full.push_str(res_text);
                            on_delta(res_text);
                        }
                    }
                }
            }
            "error" => {
                let msg = ev
                    .pointer("/error/message")
                    .or_else(|| ev.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Claude Code 流式输出错误");
                self.error_message = Some(msg.to_string());
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct CodexStreamState {
    emitted_len_by_item: HashMap<String, usize>,
    error_message: Option<String>,
}

impl CodexStreamState {
    fn extract_item_text(item: &serde_json::Value) -> Option<String> {
        if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
            return Some(t.to_string());
        }
        if let Some(arr) = item.get("content").and_then(|v| v.as_array()) {
            let mut joined = String::new();
            for part in arr {
                let ptype = part.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if matches!(ptype, "output_text" | "text" | "") {
                    if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
                        joined.push_str(t);
                    }
                }
            }
            if !joined.is_empty() {
                return Some(joined);
            }
        }
        None
    }

    fn handle_line<F>(&mut self, line: &str, full: &mut String, on_delta: &mut F)
    where
        F: FnMut(&str),
    {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        let Ok(ev) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            return;
        };
        let etype = ev.get("type").and_then(|v| v.as_str()).unwrap_or("");

        match etype {
            "item.updated" | "item.completed" => {
                let Some(item) = ev.get("item") else {
                    return;
                };
                let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if !matches!(item_type, "agent_message" | "message") {
                    return;
                }
                let item_id = item
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("default")
                    .to_string();
                let Some(text) = Self::extract_item_text(item) else {
                    return;
                };

                let prev = self.emitted_len_by_item.get(&item_id).copied().unwrap_or(0);
                if text.len() > prev {
                    let mut start = prev;
                    while start > 0 && !text.is_char_boundary(start) {
                        start -= 1;
                    }
                    let delta = &text[start..];
                    if !delta.is_empty() {
                        full.push_str(delta);
                        on_delta(delta);
                    }
                    self.emitted_len_by_item.insert(item_id, text.len());
                }
            }
            "item.agent_message.delta" | "agent_message_delta" | "message.delta" => {
                if let Some(delta) = ev
                    .get("delta")
                    .or_else(|| ev.pointer("/item/delta"))
                    .and_then(|v| v.as_str())
                {
                    if !delta.is_empty() {
                        let item_id = ev
                            .get("item_id")
                            .or_else(|| ev.pointer("/item/id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("default")
                            .to_string();
                        let prev = self.emitted_len_by_item.get(&item_id).copied().unwrap_or(0);
                        self.emitted_len_by_item
                            .insert(item_id, prev + delta.len());
                        full.push_str(delta);
                        on_delta(delta);
                    }
                }
            }
            "error" => {
                let msg = ev
                    .get("message")
                    .or_else(|| ev.pointer("/error/message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Codex CLI 返回错误");
                self.error_message = Some(msg.to_string());
            }
            "turn.failed" => {
                let msg = ev
                    .pointer("/error/message")
                    .or_else(|| ev.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Codex 执行失败");
                self.error_message = Some(msg.to_string());
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct RawUtf8StreamState {
    pending: Vec<u8>,
}

impl RawUtf8StreamState {
    fn push_bytes<F>(&mut self, chunk: &[u8], full: &mut String, on_delta: &mut F)
    where
        F: FnMut(&str),
    {
        if chunk.is_empty() {
            return;
        }
        self.pending.extend_from_slice(chunk);

        loop {
            match std::str::from_utf8(&self.pending) {
                Ok(valid) => {
                    if !valid.is_empty() {
                        full.push_str(valid);
                        on_delta(valid);
                    }
                    self.pending.clear();
                    break;
                }
                Err(e) => {
                    let valid_up_to = e.valid_up_to();
                    if valid_up_to > 0 {
                        let valid = std::str::from_utf8(&self.pending[..valid_up_to])
                            .unwrap_or_default()
                            .to_string();
                        if !valid.is_empty() {
                            full.push_str(&valid);
                            on_delta(&valid);
                        }
                        self.pending.drain(..valid_up_to);
                    }
                    if let Some(err_len) = e.error_len() {
                        // 无效字节序列：用 U+FFFD 替换并继续推进，防止死循环
                        let lossy = String::from_utf8_lossy(&self.pending[..err_len]).to_string();
                        full.push_str(&lossy);
                        on_delta(&lossy);
                        self.pending.drain(..err_len);
                    } else {
                        // 末尾多字节 UTF-8 被截断，等待下一批字节
                        break;
                    }
                }
            }
        }
    }

    fn flush_remaining<F>(&mut self, full: &mut String, on_delta: &mut F)
    where
        F: FnMut(&str),
    {
        if !self.pending.is_empty() {
            let lossy = String::from_utf8_lossy(&self.pending).to_string();
            if !lossy.is_empty() {
                full.push_str(&lossy);
                on_delta(&lossy);
            }
            self.pending.clear();
        }
    }
}

fn process_openai_sse_line<F>(line: &str, full: &mut String, on_delta: &mut F)
where
    F: FnMut(&str),
{
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.starts_with("data:") {
        return;
    }
    let data = trimmed[5..].trim();
    if data == "[DONE]" {
        return;
    }
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
        let piece = json
            .pointer("/choices/0/delta/content")
            .and_then(|v| v.as_str())
            .or_else(|| {
                if full.is_empty() {
                    json.pointer("/choices/0/message/content")
                        .and_then(|v| v.as_str())
                } else {
                    None
                }
            });
        if let Some(piece) = piece {
            if !piece.is_empty() {
                full.push_str(piece);
                on_delta(piece);
            }
        }
    }
}

pub async fn chat_complete(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    temperature: f32,
) -> Result<String, String> {
    let mut collected = String::new();
    stream_chat(provider, messages, temperature, |delta| {
        collected.push_str(delta);
    })
    .await?;
    Ok(collected)
}

pub async fn stream_chat<F>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    temperature: f32,
    mut on_delta: F,
) -> Result<String, String>
where
    F: FnMut(&str),
{
    match provider.provider_type.as_str() {
        "openai_api" => stream_openai_api(provider, messages, temperature, &mut on_delta).await,
        "claude_code" | "codex" | "pi" | "custom_cli" => {
            stream_local_cli(provider, messages, &mut on_delta).await
        }
        other => Err(format!("不支持的 AI 引擎类型: {other}")),
    }
}

async fn stream_openai_api<F>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    temperature: f32,
    on_delta: &mut F,
) -> Result<String, String>
where
    F: FnMut(&str),
{
    let base = provider.base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("尚未配置 API Base URL，请先在「AI 引擎配置」中完善。".to_string());
    }
    if provider.model_name.trim().is_empty() {
        return Err("尚未配置模型名称。".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(provider.timeout_seconds.max(15)))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let payload = serde_json::json!({
        "model": provider.model_name.trim(),
        "messages": messages,
        "temperature": temperature,
        "stream": true
    });

    let mut req = client
        .post(format!("{base}/chat/completions"))
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream, application/json")
        .json(&payload);

    if !provider.api_key.trim().is_empty() {
        req = req.header("Authorization", format!("Bearer {}", provider.api_key.trim()));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("请求大模型接口失败: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let snippet: String = body.chars().take(280).collect();
        return Err(format!("大模型返回 HTTP {status}: {snippet}"));
    }

    let mut full = String::new();
    let mut byte_stream = resp.bytes_stream();
    let mut line_buf = String::new();

    while let Some(chunk_res) = byte_stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("读取流式响应失败: {e}"))?;
        let text = String::from_utf8_lossy(&chunk);
        line_buf.push_str(&text);

        while let Some(pos) = line_buf.find('\n') {
            let line = line_buf[..pos].to_string();
            line_buf.drain(..=pos);
            process_openai_sse_line(&line, &mut full, on_delta);
        }
    }
    if !line_buf.trim().is_empty() {
        process_openai_sse_line(&line_buf, &mut full, on_delta);
    }

    Ok(full)
}

async fn stream_local_cli<F>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    on_delta: &mut F,
) -> Result<String, String>
where
    F: FnMut(&str),
{
    let default_bin = match provider.provider_type.as_str() {
        "claude_code" => "claude",
        "codex" => "codex",
        "pi" => "pi",
        _ => "",
    };
    let raw_bin = if provider.cli_command.trim().is_empty() {
        default_bin
    } else {
        provider.cli_command.trim()
    };
    let resolved = resolve_executable(raw_bin).ok_or_else(|| {
        format!(
            "未在本机找到本地 AI 命令 `{raw_bin}`，请确认已安装或在「AI 引擎配置」中指定完整可执行文件路径。"
        )
    })?;

    let prompt = format_messages_as_prompt(messages);
    let extra = parse_extra_args(&provider.cli_args);
    let model = provider.model_name.trim();

    let mut args: Vec<String> = Vec::new();
    let mut use_stdin = true;
    let stream_mode: CliStreamMode;

    match provider.provider_type.as_str() {
        "claude_code" => {
            // 默认启用 stream-json + --verbose + --include-partial-messages 实现毫秒级逐 token 真流式输出
            if !has_cli_flag(&extra, "-p") && !has_cli_flag(&extra, "--print") {
                args.push("-p".to_string());
            }
            if let Some(fmt) = cli_flag_value(&extra, "--output-format") {
                stream_mode = if fmt == "stream-json" {
                    CliStreamMode::ClaudeStreamJson
                } else {
                    CliStreamMode::RawText
                };
            } else {
                args.push("--output-format".to_string());
                args.push("stream-json".to_string());
                if !has_cli_flag(&extra, "--verbose") {
                    args.push("--verbose".to_string());
                }
                if !has_cli_flag(&extra, "--include-partial-messages") {
                    args.push("--include-partial-messages".to_string());
                }
                stream_mode = CliStreamMode::ClaudeStreamJson;
            }
            if !has_cli_flag(&extra, "--tools")
                && !has_cli_flag(&extra, "--allowedTools")
                && !has_cli_flag(&extra, "--allowed-tools")
                && !has_cli_flag(&extra, "--permission-mode")
            {
                // 纯对话模式关闭本地工具调用，防止扫描启动目录导致首字阻塞
                args.push("--tools".to_string());
                args.push(String::new());
            }
            if !model.is_empty() && !has_cli_flag(&extra, "--model") {
                args.push("--model".to_string());
                args.push(model.to_string());
            }
            args.extend(extra);
        }
        "codex" => {
            // codex exec --json --skip-git-repo-check [-m model] - (JSONL 流式事件输出)
            args.push("exec".to_string());
            if !has_cli_flag(&extra, "--skip-git-repo-check") {
                args.push("--skip-git-repo-check".to_string());
            }
            if !has_cli_flag(&extra, "--json") && !has_cli_flag(&extra, "--experimental-json") {
                args.push("--json".to_string());
            }
            if !model.is_empty()
                && !has_cli_flag(&extra, "-m")
                && !has_cli_flag(&extra, "--model")
            {
                args.push("-m".to_string());
                args.push(model.to_string());
            }
            args.extend(extra);
            args.push("-".to_string());
            stream_mode = CliStreamMode::CodexJsonl;
        }
        "pi" => {
            // pi -p [--model model] [extra...] (Windows 统一走 stdin，避免 .cmd 参数被换行/特殊字符截断)
            args.push("-p".to_string());
            if !model.is_empty() && !has_cli_flag(&extra, "--model") {
                args.push("--model".to_string());
                args.push(model.to_string());
            }
            args.extend(extra);
            #[cfg(not(target_os = "windows"))]
            if prompt.len() < 4000 {
                args.push(prompt.clone());
                use_stdin = false;
            }
            stream_mode = CliStreamMode::RawText;
        }
        _ => {
            // custom_cli: supports {prompt} placeholder in cli_args, otherwise pipes via stdin
            let mut substituted = false;
            for a in extra {
                if a.contains("{prompt}") {
                    args.push(a.replace("{prompt}", &prompt));
                    substituted = true;
                } else {
                    args.push(a);
                }
            }
            use_stdin = !substituted;
            stream_mode = CliStreamMode::RawText;
        }
    }

    let mut cmd = build_cli_command(&resolved, &args);

    if !provider.working_dir.trim().is_empty() {
        let wd = Path::new(provider.working_dir.trim());
        if wd.is_dir() {
            cmd.current_dir(wd);
        }
    }

    cmd.stdin(if use_stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动本地 AI 进程 `{}` 失败: {e}", resolved.display()))?;

    if use_stdin {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(prompt.as_bytes()).await;
            let _ = stdin.shutdown().await;
        }
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取本地 AI 标准输出".to_string())?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut err_text = String::new();
        if let Some(se) = stderr {
            let mut reader = BufReader::new(se).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                err_text.push_str(&line);
                err_text.push('\n');
            }
        }
        err_text
    });

    let mut full = String::new();
    let timeout_dur = Duration::from_secs(provider.timeout_seconds.max(30));
    let mut claude_state = ClaudeStreamState::default();
    let mut codex_state = CodexStreamState::default();
    let mut raw_state = RawUtf8StreamState::default();

    let read_result = tokio::time::timeout(timeout_dur, async {
        match stream_mode {
            CliStreamMode::ClaudeStreamJson | CliStreamMode::CodexJsonl => {
                let mut reader = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    if stream_mode == CliStreamMode::ClaudeStreamJson {
                        claude_state.handle_line(&line, &mut full, on_delta);
                    } else {
                        codex_state.handle_line(&line, &mut full, on_delta);
                    }
                }
            }
            CliStreamMode::RawText => {
                let mut reader = stdout;
                let mut buf = [0u8; 1024];
                loop {
                    match reader.read(&mut buf).await {
                        Ok(0) => break,
                        Ok(n) => raw_state.push_bytes(&buf[..n], &mut full, on_delta),
                        Err(_) => break,
                    }
                }
                raw_state.flush_remaining(&mut full, on_delta);
            }
        }
        child.wait().await
    })
    .await;

    let err_output = tokio::time::timeout(Duration::from_millis(500), stderr_task)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();

    let structured_error = claude_state
        .error_message
        .or(codex_state.error_message);

    match read_result {
        Err(_) => {
            let _ = child.kill().await;
            Err(format!("本地 AI 执行超时（超过 {} 秒）", provider.timeout_seconds))
        }
        Ok(Err(e)) => Err(format!("等待本地 AI 进程失败: {e}")),
        Ok(Ok(status)) => {
            if full.trim().is_empty() {
                if let Some(err_msg) = structured_error {
                    let snippet: String = err_msg.trim().chars().take(360).collect();
                    return Err(format!("本地 AI 返回错误: {snippet}"));
                }
                if !status.success() {
                    let snippet: String = err_output.trim().chars().take(360).collect();
                    return Err(format!("本地 AI 返回退出码 {status}: {snippet}"));
                }
            }
            Ok(full.trim().to_string())
        }
    }
}

pub async fn test_provider(provider: &RuntimeProvider) -> ProviderTestResult {
    let start = Instant::now();
    let msgs = vec![ChatMessage {
        role: "user".to_string(),
        content: "请只回复 OK".to_string(),
    }];
    match chat_complete(provider, &msgs, 0.0).await {
        Ok(reply) => {
            let elapsed_ms = start.elapsed().as_millis();
            ProviderTestResult {
                success: true,
                elapsed_ms,
                reply: reply.trim().chars().take(120).collect(),
                message: format!("连接成功！响应耗时 {} ms", elapsed_ms),
            }
        }
        Err(err) => ProviderTestResult {
            success: false,
            elapsed_ms: start.elapsed().as_millis(),
            reply: String::new(),
            message: format!("连接失败：{err}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_extra_args_with_quotes() {
        let parsed = parse_extra_args(r#"--tools "" --permission-mode "bypassPermissions" -m sonnet"#);
        assert_eq!(
            parsed,
            vec!["--tools", "", "--permission-mode", "bypassPermissions", "-m", "sonnet"]
        );
    }

    #[test]
    fn test_claude_stream_json_incremental_and_no_duplicate() {
        let lines = [
            r#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"m1"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"你好"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"，面试官"}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"你好，面试官"}]}}"#,
            r#"{"type":"result","is_error":false,"result":"你好，面试官"}"#,
        ];

        let mut state = ClaudeStreamState::default();
        let mut full = String::new();
        let mut deltas = Vec::new();
        for l in lines {
            state.handle_line(l, &mut full, &mut |d| deltas.push(d.to_string()));
        }

        assert_eq!(deltas, vec!["你好", "，面试官"]);
        assert_eq!(full, "你好，面试官");
        assert!(state.error_message.is_none());
    }

    #[test]
    fn test_codex_jsonl_incremental_dedup_and_filters_reasoning() {
        let lines = [
            r#"{"type":"thread.started","thread_id":"t1"}"#,
            r#"{"type":"item.completed","item":{"id":"item_0","type":"reasoning","text":"internal thinking"}}"#,
            r#"{"type":"item.updated","item":{"id":"item_1","type":"agent_message","text":"第一句"}}"#,
            r#"{"type":"item.updated","item":{"id":"item_1","type":"agent_message","text":"第一句，第二句"}}"#,
            r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"第一句，第二句。"}}"#,
        ];

        let mut state = CodexStreamState::default();
        let mut full = String::new();
        let mut deltas = Vec::new();
        for l in lines {
            state.handle_line(l, &mut full, &mut |d| deltas.push(d.to_string()));
        }

        assert_eq!(deltas, vec!["第一句", "，第二句", "。"]);
        assert_eq!(full, "第一句，第二句。");
    }

    #[test]
    fn test_raw_utf8_stream_splits_multibyte_chars_cleanly() {
        let text = "中文流式输出ABC";
        let bytes = text.as_bytes();
        let mut state = RawUtf8StreamState::default();
        let mut full = String::new();
        let mut chunks = Vec::new();

        // 故意在多字节 UTF-8 中间切分
        state.push_bytes(&bytes[..2], &mut full, &mut |d| chunks.push(d.to_string()));
        state.push_bytes(&bytes[2..7], &mut full, &mut |d| chunks.push(d.to_string()));
        state.push_bytes(&bytes[7..], &mut full, &mut |d| chunks.push(d.to_string()));
        state.flush_remaining(&mut full, &mut |d| chunks.push(d.to_string()));

        assert_eq!(full, text);
        assert!(chunks.len() >= 2);
    }
}
