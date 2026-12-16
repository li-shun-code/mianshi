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
pub struct ChatImageInput {
    pub name: String,
    pub mime_type: String,
    pub data_base64: String,
}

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
        if let Ok(sys_root) = std::env::var("SystemRoot") {
            dirs_list.push(PathBuf::from(&sys_root).join("System32").join("OpenSSH"));
            dirs_list.push(PathBuf::from(&sys_root).join("System32"));
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            dirs_list.push(PathBuf::from(&appdata).join("npm"));
        }
        if let Ok(program_files) = std::env::var("ProgramFiles") {
            dirs_list.push(PathBuf::from(&program_files).join("nodejs"));
            dirs_list.push(PathBuf::from(&program_files).join("OpenSSH"));
            dirs_list.push(PathBuf::from(&program_files).join("Git").join("cmd"));
            dirs_list.push(PathBuf::from(&program_files).join("Git").join("usr").join("bin"));
        }
        if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
            dirs_list.push(PathBuf::from(&local_appdata).join("Programs"));
            dirs_list.push(PathBuf::from(&local_appdata).join("pnpm"));
            dirs_list.push(PathBuf::from(&local_appdata).join("Volta").join("bin"));
            dirs_list.push(PathBuf::from(&local_appdata).join("Microsoft").join("WinGet").join("Links"));
        }
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join(".local").join("bin"));
            dirs_list.push(home.join(".cargo").join("bin"));
            dirs_list.push(home.join(".volta").join("bin"));
            dirs_list.push(home.join("scoop").join("shims"));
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
    emitted_thinking_notice: bool,
    error_message: Option<String>,
}

impl ClaudeStreamState {
    fn handle_line<F, A>(
        &mut self,
        line: &str,
        full: &mut String,
        on_delta: &mut F,
        on_activity: &mut A,
    ) where
        F: FnMut(&str),
        A: FnMut(&str),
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
            "system" => {
                let subtype = ev.get("subtype").and_then(|v| v.as_str()).unwrap_or("");
                if subtype == "init" {
                    let model = ev.get("model").and_then(|v| v.as_str()).unwrap_or("");
                    if model.is_empty() {
                        on_activity("status: Claude Code 已就绪，正在分析...");
                    } else {
                        on_activity(&format!("status: Claude Code ({model}) 已就绪，正在分析..."));
                    }
                }
            }
            "stream_event" => {
                let inner_type = ev
                    .pointer("/event/type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if inner_type == "message_start" {
                    self.saw_partial = false;
                    self.emitted_thinking_notice = false;
                } else if inner_type == "content_block_start" {
                    let btype = ev
                        .pointer("/event/content_block/type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if btype == "thinking" {
                        self.emitted_thinking_notice = true;
                        on_activity("think: Claude 正在深度思考...");
                    } else if btype == "tool_use" {
                        let name = ev
                            .pointer("/event/content_block/name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Tool");
                        on_activity(&format!("tool: 正在调用 {name}..."));
                    }
                } else if inner_type == "content_block_delta" {
                    let dtype = ev.pointer("/event/delta/type").and_then(|v| v.as_str()).unwrap_or("");
                    if dtype == "text_delta" {
                        if let Some(text) = ev.pointer("/event/delta/text").and_then(|v| v.as_str()) {
                            if !text.is_empty() {
                                self.saw_partial = true;
                                full.push_str(text);
                                on_delta(text);
                            }
                        }
                    } else if dtype == "thinking_delta" && !self.emitted_thinking_notice {
                        self.emitted_thinking_notice = true;
                        on_activity("think: Claude 正在推理分析...");
                    }
                }
            }
            "content_block_delta" => {
                if ev.pointer("/delta/type").and_then(|v| v.as_str()) == Some("text_delta") {
                    if let Some(text) = ev.pointer("/delta/text").and_then(|v| v.as_str()) {
                        if !text.is_empty() {
                            self.saw_partial = true;
                            full.push_str(text);
                            on_delta(text);
                        }
                    }
                }
            }
            "user" => {
                // tool_result 回传，提示模型已拿到工具输出
                if let Some(blocks) = ev.pointer("/message/content").and_then(|v| v.as_array()) {
                    if blocks.iter().any(|b| b.get("type").and_then(|v| v.as_str()) == Some("tool_result")) {
                        on_activity("status: 已获取工具结果，继续分析...");
                    }
                }
            }
            "assistant" => {
                if let Some(blocks) = ev.pointer("/message/content").and_then(|v| v.as_array()) {
                    for b in blocks {
                        let btype = b.get("type").and_then(|v| v.as_str()).unwrap_or("");
                        if btype == "tool_use" {
                            let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("Tool");
                            let target = b
                                .pointer("/input/file_path")
                                .or_else(|| b.pointer("/input/path"))
                                .or_else(|| b.pointer("/input/pattern"))
                                .or_else(|| b.pointer("/input/command"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            if target.is_empty() {
                                on_activity(&format!("{name}"));
                            } else {
                                on_activity(&format!("{name}: {target}"));
                            }
                        } else if btype == "thinking" {
                            if let Some(thinking) = b.get("thinking").and_then(|v| v.as_str()) {
                                let snippet: String = thinking.replace('\n', " ").trim().chars().take(72).collect();
                                if !snippet.is_empty() {
                                    on_activity(&format!("think: {snippet}"));
                                }
                            }
                        } else if btype == "text" && !self.saw_partial {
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

    fn handle_line<F, A>(
        &mut self,
        line: &str,
        full: &mut String,
        on_delta: &mut F,
        on_activity: &mut A,
    ) where
        F: FnMut(&str),
        A: FnMut(&str),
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
            "thread.started" => {
                on_activity("status: Codex 会话已建立，正在初始化...");
            }
            "turn.started" => {
                on_activity("status: Codex 正在分析任务...");
            }
            "item.started" => {
                if let Some(item) = ev.get("item") {
                    let itype = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    match itype {
                        "command_execution" => {
                            if let Some(cmd_str) = item.get("command").and_then(|v| v.as_str()) {
                                let snippet: String = cmd_str.trim().chars().take(100).collect();
                                if !snippet.is_empty() {
                                    on_activity(&format!("Exec: {snippet}"));
                                }
                            }
                        }
                        "reasoning" => {
                            let snippet = Self::extract_item_text(item)
                                .map(|s| s.replace('\n', " ").trim().chars().take(72).collect::<String>())
                                .unwrap_or_default();
                            if snippet.is_empty() {
                                on_activity("think: Codex 正在推理思考...");
                            } else {
                                on_activity(&format!("think: {snippet}"));
                            }
                        }
                        "mcp_tool_call" | "tool_call" | "function_call" => {
                            let name = item
                                .get("tool")
                                .or_else(|| item.get("name"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("工具");
                            on_activity(&format!("tool: {name}"));
                        }
                        "file_change" => {
                            let path = item.get("path").and_then(|v| v.as_str()).unwrap_or("");
                            on_activity(&format!("read: {path}"));
                        }
                        "web_search" => {
                            let q = item.get("query").and_then(|v| v.as_str()).unwrap_or("");
                            on_activity(&format!("search: {q}"));
                        }
                        _ => {}
                    }
                }
            }
            "item.updated" | "item.completed" => {
                let Some(item) = ev.get("item") else {
                    return;
                };
                let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if item_type == "command_execution" && etype == "item.completed" {
                    if let Some(cmd_str) = item.get("command").and_then(|v| v.as_str()) {
                        let snippet: String = cmd_str.trim().chars().take(100).collect();
                        if !snippet.is_empty() {
                            on_activity(&format!("Exec: {snippet}"));
                        }
                    }
                    return;
                }
                if item_type == "reasoning" {
                    if let Some(text) = Self::extract_item_text(item) {
                        let snippet: String = text.replace('\n', " ").trim().chars().take(72).collect();
                        if !snippet.is_empty() {
                            on_activity(&format!("think: {snippet}"));
                        }
                    }
                    return;
                }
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
            "item.agent_message.delta"
            | "agent_message_delta"
            | "message.delta"
            | "response.output_text.delta" => {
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

const MAX_CONTINUE_ROUNDS: usize = 3;

#[derive(Debug, Clone, Default)]
struct OpenAiToolCall {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Debug, Default)]
struct OpenAiSseAccumulator {
    content: String,
    finish_reason: Option<String>,
    tool_calls: std::collections::BTreeMap<usize, OpenAiToolCall>,
}

impl OpenAiSseAccumulator {
    fn feed_line<F>(&mut self, line: &str, on_delta: &mut F)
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
        let Ok(json) = serde_json::from_str::<serde_json::Value>(data) else {
            return;
        };

        if let Some(reason) = json
            .pointer("/choices/0/finish_reason")
            .and_then(|v| v.as_str())
        {
            if !reason.is_empty() {
                self.finish_reason = Some(reason.to_string());
            }
        }

        if let Some(tc_arr) = json
            .pointer("/choices/0/delta/tool_calls")
            .and_then(|v| v.as_array())
        {
            for tc in tc_arr {
                let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let entry = self.tool_calls.entry(idx).or_default();
                if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                    if !id.is_empty() {
                        entry.id = id.to_string();
                    }
                }
                if let Some(name) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                    if !name.is_empty() {
                        entry.name.push_str(name);
                    }
                }
                if let Some(args) = tc.pointer("/function/arguments").and_then(|v| v.as_str()) {
                    entry.arguments.push_str(args);
                }
            }
        }

        // 仅当本轮未触发 tool_calls 时向外流式输出正文，避免工具调用前过渡语污染最终输出
        let piece = json
            .pointer("/choices/0/delta/content")
            .and_then(|v| v.as_str())
            .or_else(|| {
                if self.content.is_empty() {
                    json.pointer("/choices/0/message/content")
                        .and_then(|v| v.as_str())
                } else {
                    None
                }
            });
        if let Some(piece) = piece {
            if !piece.is_empty() {
                self.content.push_str(piece);
                if self.tool_calls.is_empty() {
                    on_delta(piece);
                }
            }
        }
    }

    fn into_tool_calls(self) -> Vec<OpenAiToolCall> {
        self.tool_calls
            .into_values()
            .enumerate()
            .map(|(i, mut tc)| {
                if tc.id.is_empty() {
                    tc.id = format!("call_{}", i + 1);
                }
                tc
            })
            .collect()
    }
}

fn build_length_continuation_messages(base: &[ChatMessage], partial: &str) -> Vec<ChatMessage> {
    let mut next = base.to_vec();
    next.push(ChatMessage {
        role: "assistant".to_string(),
        content: partial.to_string(),
    });
    next.push(ChatMessage {
        role: "user".to_string(),
        content: "你的上一条输出因长度限制被截断。请紧接上面的最后一个字继续输出剩余内容，不要重复已经输出过的内容。".to_string(),
    });
    next
}

pub const STREAM_CANCELLED_ERR: &str = "__STREAM_CANCELLED__";

#[derive(Debug, Clone, Default)]
pub struct StreamOptions {
    pub temperature: f32,
    pub workspace_dirs: Vec<String>,
    pub read_only_tools: bool,
    pub thinking_level: Option<String>,
    pub max_output_tokens: Option<u32>,
    pub user_images: Vec<ChatImageInput>,
}

fn build_openai_messages_json(messages: &[ChatMessage], user_images: &[ChatImageInput]) -> Vec<serde_json::Value> {
    let last_user_idx = if user_images.is_empty() {
        None
    } else {
        messages.iter().rposition(|m| m.role == "user")
    };
    messages
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            if Some(idx) == last_user_idx {
                let mut parts = vec![serde_json::json!({
                    "type": "text",
                    "text": m.content
                })];
                for img in user_images {
                    let mime = if img.mime_type.trim().starts_with("image/") {
                        img.mime_type.trim()
                    } else {
                        "image/png"
                    };
                    let data_url = if img.data_base64.trim().starts_with("data:") {
                        img.data_base64.trim().to_string()
                    } else {
                        format!("data:{mime};base64,{}", img.data_base64.trim())
                    };
                    parts.push(serde_json::json!({
                        "type": "image_url",
                        "image_url": { "url": data_url }
                    }));
                }
                serde_json::json!({
                    "role": m.role,
                    "content": parts
                })
            } else {
                serde_json::json!({
                    "role": m.role,
                    "content": m.content
                })
            }
        })
        .collect()
}

fn apply_openai_model_options(payload: &mut serde_json::Value, opts: &StreamOptions) {
    if let Some(obj) = payload.as_object_mut() {
        if let Some(level) = opts.thinking_level.as_deref().map(str::trim) {
            let low = level.to_ascii_lowercase();
            if matches!(low.as_str(), "low" | "medium" | "high") {
                obj.insert("reasoning_effort".to_string(), serde_json::Value::String(low));
            }
        }
        if let Some(max_tok) = opts.max_output_tokens {
            if max_tok > 0 {
                obj.insert("max_tokens".to_string(), serde_json::Value::Number(serde_json::Number::from(max_tok)));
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
    on_delta: F,
) -> Result<String, String>
where
    F: FnMut(&str),
{
    stream_chat_with_cancel(provider, messages, temperature, None, on_delta).await
}

pub async fn stream_chat_with_cancel<F>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    temperature: f32,
    cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: F,
) -> Result<String, String>
where
    F: FnMut(&str),
{
    let opts = StreamOptions {
        temperature,
        workspace_dirs: Vec::new(),
        read_only_tools: false,
        ..Default::default()
    };
    stream_chat_agentic(provider, messages, opts, cancel_rx, on_delta, |_| {}).await
}

pub async fn stream_chat_agentic<F, A>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    opts: StreamOptions,
    cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    mut on_delta: F,
    mut on_activity: A,
) -> Result<String, String>
where
    F: FnMut(&str),
    A: FnMut(&str),
{
    match provider.provider_type.as_str() {
        "openai_api" => {
            if opts.read_only_tools && !opts.workspace_dirs.is_empty() {
                run_openai_tool_agent(
                    provider,
                    messages,
                    &opts,
                    cancel_rx,
                    &mut on_delta,
                    &mut on_activity,
                )
                .await
            } else {
                stream_openai_api(provider, messages, &opts, cancel_rx, &mut on_delta)
                    .await
            }
        }
        "claude_code" | "codex" | "pi" | "custom_cli" => {
            stream_local_cli(
                provider,
                messages,
                &opts,
                cancel_rx,
                &mut on_delta,
                &mut on_activity,
            )
            .await
        }
        other => Err(format!("不支持的 AI 引擎类型: {other}")),
    }
}

async fn wait_cancelled(cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>) {
    if let Some(rx) = cancel_rx.as_mut() {
        if *rx.borrow() {
            return;
        }
        while rx.changed().await.is_ok() {
            if *rx.borrow() {
                return;
            }
        }
    }
    std::future::pending::<()>().await
}

async fn stream_openai_api_once<F>(
    client: &reqwest::Client,
    base: &str,
    api_key: &str,
    model_name: &str,
    messages: &[ChatMessage],
    opts: &StreamOptions,
    include_images: bool,
    cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
) -> Result<(String, Option<String>), String>
where
    F: FnMut(&str),
{
    let msgs_json = build_openai_messages_json(
        messages,
        if include_images { &opts.user_images } else { &[] },
    );
    let mut payload = serde_json::json!({
        "model": model_name,
        "messages": msgs_json,
        "temperature": opts.temperature,
        "stream": true
    });
    apply_openai_model_options(&mut payload, opts);

    let mut req = client
        .post(format!("{base}/chat/completions"))
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream, application/json")
        .json(&payload);

    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {api_key}"));
    }

    let resp = tokio::select! {
        _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
        res = req.send() => res.map_err(|e| format!("请求大模型接口失败: {e}"))?,
    };

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let snippet: String = body.chars().take(280).collect();
        return Err(format!("大模型返回 HTTP {status}: {snippet}"));
    }

    let mut acc = OpenAiSseAccumulator::default();
    let mut byte_stream = resp.bytes_stream();
    let mut line_buf = String::new();

    loop {
        let next_chunk = tokio::select! {
            _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
            chunk = byte_stream.next() => chunk,
        };
        let Some(chunk_res) = next_chunk else {
            break;
        };
        let chunk = chunk_res.map_err(|e| format!("读取流式响应失败: {e}"))?;
        let text = String::from_utf8_lossy(&chunk);
        line_buf.push_str(&text);

        while let Some(pos) = line_buf.find('\n') {
            let line = line_buf[..pos].to_string();
            line_buf.drain(..=pos);
            acc.feed_line(&line, on_delta);
        }
    }
    if !line_buf.trim().is_empty() {
        acc.feed_line(&line_buf, on_delta);
    }

    Ok((acc.content, acc.finish_reason))
}

async fn stream_openai_api<F>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    opts: &StreamOptions,
    mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
) -> Result<String, String>
where
    F: FnMut(&str),
{
    let base = provider.base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("尚未配置 API Base URL，请先在「AI 引擎配置」中完善。".to_string());
    }
    let model_name = provider.model_name.trim();
    if model_name.is_empty() {
        return Err("尚未配置模型名称。".to_string());
    }
    let api_key = provider.api_key.trim();

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(provider.timeout_seconds.max(15)))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let mut full = String::new();
    let mut current_msgs = messages.to_vec();

    for cont_idx in 0..=MAX_CONTINUE_ROUNDS {
        let (piece, finish_reason) = stream_openai_api_once(
            &client,
            base,
            api_key,
            model_name,
            &current_msgs,
            opts,
            cont_idx == 0,
            &mut cancel_rx,
            on_delta,
        )
        .await?;

        full.push_str(&piece);

        if finish_reason.as_deref() == Some("length")
            && cont_idx < MAX_CONTINUE_ROUNDS
            && !piece.trim().is_empty()
        {
            current_msgs = build_length_continuation_messages(&current_msgs, &piece);
            continue;
        }
        break;
    }

    Ok(full)
}

fn is_ignored_agent_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | ".next"
            | ".nuxt"
            | "venv"
            | ".venv"
            | ".venv-tts"
            | "__pycache__"
            | "vendor"
            | ".gradle"
            | ".idea"
            | ".vscode"
    )
}

fn is_sensitive_agent_file(path: &Path) -> bool {
    let lower_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    lower_name.starts_with(".env")
        || lower_name.ends_with(".key")
        || lower_name.ends_with(".pem")
        || lower_name.ends_with(".p12")
        || lower_name.contains("secret")
        || lower_name.contains("credential")
}

fn resolve_safe_workspace_path(roots: &[PathBuf], rel_or_abs: &str) -> Result<PathBuf, String> {
    let primary = roots
        .first()
        .ok_or_else(|| "未指定有效的项目根目录".to_string())?;
    let trimmed = rel_or_abs.trim();
    let candidate = if trimmed.is_empty() || trimmed == "." {
        primary.clone()
    } else {
        let p = Path::new(trimmed);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            let mut matched = primary.join(p);
            if !matched.exists() && roots.len() > 1 {
                for r in roots.iter().skip(1) {
                    let alt = r.join(p);
                    if alt.exists() {
                        matched = alt;
                        break;
                    }
                    if let Some(dir_name) = r.file_name().and_then(|n| n.to_str()) {
                        if let Some(rest) = trimmed.strip_prefix(&format!("{dir_name}/")) {
                            let alt2 = r.join(rest);
                            if alt2.exists() {
                                matched = alt2;
                                break;
                            }
                        }
                    }
                }
            }
            matched
        }
    };
    let canon = candidate
        .canonicalize()
        .map_err(|_| format!("路径不存在或无法访问: {rel_or_abs}"))?;

    for r in roots {
        if let Ok(rc) = r.canonicalize() {
            if canon.starts_with(&rc) {
                if is_sensitive_agent_file(&canon) {
                    return Err("安全策略禁止读取敏感密钥文件".to_string());
                }
                return Ok(canon);
            }
        }
    }
    Err("安全策略拒绝访问项目目录之外的路径".to_string())
}

fn tool_list_dir(roots: &[PathBuf], path_arg: &str, max_depth: usize) -> String {
    let target = match resolve_safe_workspace_path(roots, path_arg) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if !target.is_dir() {
        return format!("`{path_arg}` 不是目录");
    }
    let mut lines = Vec::new();
    fn walk(dir: &Path, depth: usize, max_depth: usize, lines: &mut Vec<String>) {
        if depth > max_depth || lines.len() >= 220 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut items: Vec<_> = entries.flatten().collect();
        items.sort_by_key(|e| e.file_name());
        for entry in items {
            if lines.len() >= 220 {
                lines.push("... (truncated)".to_string());
                break;
            }
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let indent = "  ".repeat(depth);
            if p.is_dir() {
                if is_ignored_agent_dir(&name) {
                    continue;
                }
                lines.push(format!("{indent}{name}/"));
                walk(&p, depth + 1, max_depth, lines);
            } else {
                if is_sensitive_agent_file(&p) {
                    continue;
                }
                let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                lines.push(format!("{indent}{name} ({size}B)"));
            }
        }
    }
    walk(&target, 0, max_depth.clamp(1, 5), &mut lines);
    if lines.is_empty() {
        "(空目录)".to_string()
    } else {
        lines.join("\n")
    }
}

fn tool_find_files(roots: &[PathBuf], pattern: &str, dir_arg: &str) -> String {
    let target = match resolve_safe_workspace_path(roots, dir_arg) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let pat = pattern.trim().to_ascii_lowercase();
    let mut found = Vec::new();
    fn walk(root: &Path, dir: &Path, pat: &str, depth: usize, found: &mut Vec<String>) {
        if depth > 10 || found.len() >= 150 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut items: Vec<_> = entries.flatten().collect();
        items.sort_by_key(|e| e.file_name());
        for entry in items {
            if found.len() >= 150 {
                break;
            }
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if is_ignored_agent_dir(&name) {
                    continue;
                }
                walk(root, &p, pat, depth + 1, found);
            } else if p.is_file() && !is_sensitive_agent_file(&p) {
                let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                if pat.is_empty() || pat == "*" || rel.to_ascii_lowercase().contains(pat) {
                    found.push(rel);
                }
            }
        }
    }
    walk(&target, &target, &pat, 0, &mut found);
    if found.is_empty() {
        "未找到匹配文件".to_string()
    } else {
        found.join("\n")
    }
}

fn tool_read_file(roots: &[PathBuf], path_arg: &str, start_line: usize, end_line: usize) -> String {
    let target = match resolve_safe_workspace_path(roots, path_arg) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if !target.is_file() {
        return format!("`{path_arg}` 不是可读文件");
    }
    if let Ok(meta) = std::fs::metadata(&target) {
        if meta.len() > 1024 * 1024 {
            return format!("文件过大 ({} bytes)，请改用 search_code 定位片段", meta.len());
        }
    }
    let Ok(text) = std::fs::read_to_string(&target) else {
        return "文件为二进制或非 UTF-8 编码，无法作为文本读取".to_string();
    };
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let start = start_line.max(1);
    let end = end_line.max(start).min(start + 259).min(total);
    if start > total {
        return format!("文件总计 {total} 行，起始行 {start} 超出范围");
    }
    let mut out = format!("File: {path_arg} (lines {start}-{end} of {total})\n");
    for idx in start..=end {
        out.push_str(&format!("{idx}: {}\n", lines[idx - 1]));
    }
    out
}

fn tool_search_code(roots: &[PathBuf], query: &str, dir_arg: &str) -> String {
    let q = query.trim();
    if q.is_empty() {
        return "请提供搜索关键词".to_string();
    }
    let target = match resolve_safe_workspace_path(roots, dir_arg) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let q_lower = q.to_ascii_lowercase();
    let mut matches = Vec::new();
    fn walk(root: &Path, dir: &Path, q_lower: &str, depth: usize, matches: &mut Vec<String>) {
        if depth > 10 || matches.len() >= 50 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut items: Vec<_> = entries.flatten().collect();
        items.sort_by_key(|e| e.file_name());
        for entry in items {
            if matches.len() >= 50 {
                break;
            }
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if is_ignored_agent_dir(&name) {
                    continue;
                }
                walk(root, &p, q_lower, depth + 1, matches);
            } else if p.is_file() && !is_sensitive_agent_file(&p) {
                if let Ok(meta) = std::fs::metadata(&p) {
                    if meta.len() > 512 * 1024 {
                        continue;
                    }
                }
                let Ok(text) = std::fs::read_to_string(&p) else {
                    continue;
                };
                let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                for (i, line) in text.lines().enumerate() {
                    if line.to_ascii_lowercase().contains(q_lower) {
                        let snippet: String = line.trim().chars().take(160).collect();
                        matches.push(format!("{rel}:{}: {snippet}", i + 1));
                        if matches.len() >= 50 {
                            break;
                        }
                    }
                }
            }
        }
    }
    walk(&target, &target, &q_lower, 0, &mut matches);
    if matches.is_empty() {
        format!("未找到包含 `{query}` 的源码行")
    } else {
        matches.join("\n")
    }
}

fn tool_git_log(roots: &[PathBuf], limit: usize) -> String {
    let Some(root) = roots.first() else {
        return "无项目根目录".to_string();
    };
    let n = limit.clamp(1, 30).to_string();
    let mut cmd = std::process::Command::new("git");
    cmd.args(["log", "-n", &n, "--oneline", "--no-decorate"])
        .current_dir(root);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if s.is_empty() {
                "暂无 Git 提交记录".to_string()
            } else {
                s
            }
        }
        _ => "当前目录不是 Git 仓库或未安装 git".to_string(),
    }
}

fn openai_workspace_tools_schema(include_subagent: bool) -> serde_json::Value {
    let mut tools = vec![
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "list_dir",
                "description": "List directory structure and file sizes inside the user's project directory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative path from project root (use '.' for root)" },
                        "max_depth": { "type": "integer", "description": "Traversal depth 1-5 (default 2)" }
                    }
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "find_files",
                "description": "Find files in the project whose path or filename contains a pattern (e.g. '.rs', 'Controller', 'views/').",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "pattern": { "type": "string", "description": "Substring or extension filter (empty for all)" },
                        "dir": { "type": "string", "description": "Relative start directory (default '.')" }
                    }
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read source file lines from the project (up to 260 lines per call).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative file path to read" },
                        "start_line": { "type": "integer", "description": "1-based start line (default 1)" },
                        "end_line": { "type": "integer", "description": "1-based end line (default 220)" }
                    },
                    "required": ["path"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "search_code",
                "description": "Search for a symbol, route, table name, or keyword across project source files.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Search keyword" },
                        "dir": { "type": "string", "description": "Relative start directory (default '.')" }
                    },
                    "required": ["query"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "git_log",
                "description": "Read recent git commit messages to understand development history.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "limit": { "type": "integer", "description": "Number of commits (default 20)" }
                    }
                }
            }
        }),
    ];

    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "browser_fetch",
            "description": "Fetch a real HTTP/HTTPS web page or API endpoint and return HTTP status, page title, and text snippet. Blocks non-HTTP schemes.",
            "parameters": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Target HTTP or HTTPS URL" },
                    "method": { "type": "string", "description": "HTTP method: GET, POST, PUT, DELETE (default GET)" },
                    "body": { "type": "string", "description": "Optional request body for POST/PUT" }
                },
                "required": ["url"]
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "mcp_call_tool",
            "description": "Invoke a real MCP tool on a local stdio or remote HTTP/SSE MCP server using JSON-RPC 2.0.",
            "parameters": {
                "type": "object",
                "properties": {
                    "transport": { "type": "string", "description": "stdio, http, or sse" },
                    "command": { "type": "string", "description": "Executable command for stdio MCP server" },
                    "args": { "type": "array", "items": { "type": "string" }, "description": "Optional command arguments for stdio MCP server" },
                    "url": { "type": "string", "description": "Endpoint URL for http/sse MCP server" },
                    "tool_name": { "type": "string", "description": "Exact MCP tool name to call" },
                    "arguments_json": { "type": "string", "description": "Optional JSON object string of tool arguments" }
                },
                "required": ["tool_name"]
            }
        }
    }));

    if include_subagent {
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "delegate_subagent",
                "description": "Delegate an independent, read-only exploration or analysis subtask to an isolated sub-agent with its own context window (max depth 1). Use autonomously for multi-module or deep code exploration to keep main context clean.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task": { "type": "string", "description": "Clear, self-contained exploration or analysis task" },
                        "scope": { "type": "string", "description": "Optional target directory or module scope" },
                        "expected_output": { "type": "string", "description": "Optional expected summary structure" }
                    },
                    "required": ["task"]
                }
            }
        }));
    }

    serde_json::Value::Array(tools)
}

const MAX_AGENT_ROUNDS: usize = 32;
const MAX_SUBAGENT_ROUNDS: usize = 12;
const TOOL_HISTORY_CHAR_BUDGET: usize = 48_000;

fn trim_tool_history_in_place(conv: &mut [serde_json::Value]) {
    let tool_indices: Vec<usize> = conv
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            if item.get("role").and_then(|v| v.as_str()) == Some("tool") {
                Some(idx)
            } else {
                None
            }
        })
        .collect();

    if tool_indices.len() <= 6 {
        return;
    }

    let mut total_chars: usize = tool_indices
        .iter()
        .map(|&idx| {
            conv[idx]
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.chars().count())
                .unwrap_or(0)
        })
        .sum();

    if total_chars <= TOOL_HISTORY_CHAR_BUDGET {
        return;
    }

    let protected_start = tool_indices.len().saturating_sub(6);
    for &idx in &tool_indices[..protected_start] {
        if total_chars <= TOOL_HISTORY_CHAR_BUDGET {
            break;
        }
        let Some(content) = conv[idx].get("content").and_then(|v| v.as_str()) else {
            continue;
        };
        let char_len = content.chars().count();
        if char_len <= 520 {
            continue;
        }
        let head: String = content.chars().take(240).collect();
        let tail: String = content
            .chars()
            .rev()
            .take(160)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let compacted = format!("{head}\n...[早期工具输出已裁剪，省略中间 {} 字]...\n{tail}", char_len - 400);
        let new_len = compacted.chars().count();
        total_chars = total_chars.saturating_sub(char_len).saturating_add(new_len);
        if let Some(obj) = conv[idx].as_object_mut() {
            obj.insert("content".to_string(), serde_json::Value::String(compacted));
        }
    }
}

fn execute_readonly_workspace_tool(
    roots: &[PathBuf],
    fn_name: &str,
    args_val: &serde_json::Value,
    on_activity: &mut impl FnMut(&str),
) -> String {
    match fn_name {
        "list_dir" => {
            let p = args_val.get("path").and_then(|v| v.as_str()).unwrap_or(".");
            let d = args_val.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(2) as usize;
            on_activity(&format!("list_dir: {p}"));
            tool_list_dir(roots, p, d)
        }
        "find_files" => {
            let pat = args_val.get("pattern").and_then(|v| v.as_str()).unwrap_or("");
            let dir = args_val.get("dir").and_then(|v| v.as_str()).unwrap_or(".");
            on_activity(&format!("find_files: {pat}"));
            tool_find_files(roots, pat, dir)
        }
        "read_file" => {
            let p = args_val.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let s = args_val.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let e = args_val.get("end_line").and_then(|v| v.as_u64()).unwrap_or(220) as usize;
            on_activity(&format!("read_file: {p} ({s}-{e})"));
            tool_read_file(roots, p, s, e)
        }
        "search_code" => {
            let q = args_val.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let dir = args_val.get("dir").and_then(|v| v.as_str()).unwrap_or(".");
            on_activity(&format!("search_code: {q}"));
            tool_search_code(roots, q, dir)
        }
        "git_log" => {
            let lim = args_val.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
            on_activity("git_log");
            tool_git_log(roots, lim)
        }
        other => format!("未知工具: {other}"),
    }
}

async fn execute_async_agent_tool(
    roots: &[PathBuf],
    fn_name: &str,
    args_val: &serde_json::Value,
    on_activity: &mut impl FnMut(&str),
) -> String {
    match fn_name {
        "browser_fetch" => {
            let raw_url = args_val
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let lower = raw_url.to_ascii_lowercase();
            if raw_url.is_empty() {
                return "browser_fetch 失败：url 参数不能为空".to_string();
            }
            if lower.starts_with("javascript:") || lower.starts_with("file:") || lower.starts_with("data:") {
                return "安全拦截：browser_fetch 仅允许访问 HTTP/HTTPS 地址".to_string();
            }
            let method = args_val
                .get("method")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_uppercase())
                .filter(|s| !s.is_empty());
            let body = args_val
                .get("body")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            on_activity(&format!("browser_fetch: {raw_url}"));
            match crate::commands::browser_fetch_page(
                raw_url.to_string(),
                method,
                None,
                body,
                Some(15),
            )
            .await
            {
                Ok(res) => serde_json::json!({
                    "ok": res.ok,
                    "status": res.status,
                    "finalUrl": res.final_url,
                    "title": res.title,
                    "contentType": res.content_type,
                    "textSnippet": res.text_snippet.chars().take(4000).collect::<String>(),
                    "error": res.error
                })
                .to_string(),
                Err(err) => format!("browser_fetch 执行失败: {err}"),
            }
        }
        "mcp_call_tool" => {
            let tool_name = args_val
                .get("tool_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if tool_name.is_empty() {
                return "mcp_call_tool 失败：tool_name 参数不能为空".to_string();
            }
            let command = args_val
                .get("command")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let url = args_val
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let transport = args_val
                .get("transport")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if command.is_some() {
                        "stdio".to_string()
                    } else {
                        "http".to_string()
                    }
                });
            let args = args_val
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                });
            let arguments_json = args_val
                .get("arguments_json")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            on_activity(&format!("mcp_call_tool: {tool_name}"));
            match crate::commands::call_mcp_tool(
                transport,
                command,
                args,
                url,
                None,
                tool_name,
                arguments_json,
            )
            .await
            {
                Ok(res) => serde_json::json!({
                    "success": res.success,
                    "isError": res.is_error,
                    "elapsedMs": res.elapsed_ms,
                    "content": res.content.chars().take(6000).collect::<String>()
                })
                .to_string(),
                Err(err) => format!("mcp_call_tool 执行失败: {err}"),
            }
        }
        _ => execute_readonly_workspace_tool(roots, fn_name, args_val, on_activity),
    }
}

async fn stream_openai_tool_round<F>(
    client: &reqwest::Client,
    base: &str,
    api_key: &str,
    model_name: &str,
    conv: &[serde_json::Value],
    opts: &StreamOptions,
    tools_schema: &serde_json::Value,
    cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
) -> Result<Result<OpenAiSseAccumulator, (u16, String)>, String>
where
    F: FnMut(&str),
{
    let mut payload = serde_json::json!({
        "model": model_name,
        "messages": conv,
        "temperature": opts.temperature,
        "tools": tools_schema,
        "tool_choice": "auto",
        "stream": true
    });
    apply_openai_model_options(&mut payload, opts);

    let mut req = client
        .post(format!("{base}/chat/completions"))
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream, application/json")
        .json(&payload);
    if !api_key.is_empty() {
        req = req.header("Authorization", format!("Bearer {api_key}"));
    }

    let resp = tokio::select! {
        _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
        res = req.send() => res.map_err(|e| format!("请求大模型接口失败: {e}"))?,
    };

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Ok(Err((status.as_u16(), body)));
    }

    let mut acc = OpenAiSseAccumulator::default();
    let mut byte_stream = resp.bytes_stream();
    let mut line_buf = String::new();

    loop {
        let next_chunk = tokio::select! {
            _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
            chunk = byte_stream.next() => chunk,
        };
        let Some(chunk_res) = next_chunk else {
            break;
        };
        let chunk = chunk_res.map_err(|e| format!("读取流式响应失败: {e}"))?;
        let text = String::from_utf8_lossy(&chunk);
        line_buf.push_str(&text);

        while let Some(pos) = line_buf.find('\n') {
            let line = line_buf[..pos].to_string();
            line_buf.drain(..=pos);
            acc.feed_line(&line, on_delta);
        }
    }
    if !line_buf.trim().is_empty() {
        acc.feed_line(&line_buf, on_delta);
    }

    Ok(Ok(acc))
}

async fn run_openai_subagent_task(
    client: reqwest::Client,
    base: String,
    api_key: String,
    model_name: String,
    temperature: f32,
    roots: Vec<PathBuf>,
    task: String,
    scope: String,
    expected_output: String,
    mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
) -> Result<String, String> {
    let tools_schema = openai_workspace_tools_schema(false);
    let mut user_prompt = format!("【委派子任务】\n{task}");
    if !scope.trim().is_empty() {
        user_prompt.push_str(&format!("\n\n【限定探索范围】\n{}", scope.trim()));
    }
    if !expected_output.trim().is_empty() {
        user_prompt.push_str(&format!("\n\n【期望输出格式】\n{}", expected_output.trim()));
    }

    let mut conv = vec![
        serde_json::json!({
            "role": "system",
            "content": "你是隔离上下文的只读代码探索子 Agent。请使用提供的只读工具高效定位并阅读目标代码/文档，然后直接返回精炼、准确、带文件路径与关键符号的事实性摘要（控制在 3500 字以内），不要编造未读取到的内容。"
        }),
        serde_json::json!({
            "role": "user",
            "content": user_prompt
        }),
    ];

    let mut noop_delta = |_: &str| {};
    let mut noop_act = |_: &str| {};

    for _round in 0..MAX_SUBAGENT_ROUNDS {
        let sub_opts = StreamOptions {
            temperature,
            ..Default::default()
        };
        let round_res = stream_openai_tool_round(
            &client,
            &base,
            &api_key,
            &model_name,
            &conv,
            &sub_opts,
            &tools_schema,
            &mut cancel_rx,
            &mut noop_delta,
        )
        .await?;

        let acc = match round_res {
            Ok(a) => a,
            Err((code, body)) => {
                let snippet: String = body.chars().take(200).collect();
                return Err(format!("子 Agent 请求返回 HTTP {code}: {snippet}"));
            }
        };

        let content = acc.content.clone();
        let tool_calls = acc.into_tool_calls();

        if tool_calls.is_empty() {
            let trimmed = content.trim();
            if trimmed.is_empty() {
                return Ok("子 Agent 已完成探索，但未返回文本摘要。".to_string());
            }
            return Ok(trimmed.chars().take(4000).collect());
        }

        let assistant_tool_calls: Vec<serde_json::Value> = tool_calls
            .iter()
            .map(|tc| {
                serde_json::json!({
                    "id": tc.id,
                    "type": "function",
                    "function": {
                        "name": tc.name,
                        "arguments": if tc.arguments.trim().is_empty() { "{}" } else { tc.arguments.as_str() }
                    }
                })
            })
            .collect();

        conv.push(serde_json::json!({
            "role": "assistant",
            "content": if content.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(content) },
            "tool_calls": assistant_tool_calls
        }));

        for tc in &tool_calls {
            let args_val: serde_json::Value =
                serde_json::from_str(&tc.arguments).unwrap_or_else(|_| serde_json::json!({}));
            let output = execute_async_agent_tool(&roots, &tc.name, &args_val, &mut noop_act).await;
            conv.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": tc.id,
                "content": output
            }));
        }

        trim_tool_history_in_place(&mut conv);
    }

    Ok("子 Agent 达到最大探索轮次，已停止深入，请主模型基于已获取信息继续。".to_string())
}

async fn run_openai_tool_agent<F, A>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    opts: &StreamOptions,
    mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
    on_activity: &mut A,
) -> Result<String, String>
where
    F: FnMut(&str),
    A: FnMut(&str),
{
    let base = provider.base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("尚未配置 API Base URL，请先在「AI 引擎配置」中完善。".to_string());
    }
    let model_name = provider.model_name.trim();
    if model_name.is_empty() {
        return Err("尚未配置模型名称。".to_string());
    }
    let api_key = provider.api_key.trim();

    let roots: Vec<PathBuf> = opts
        .workspace_dirs
        .iter()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.is_dir())
        .collect();
    if roots.is_empty() {
        return stream_openai_api(provider, messages, opts, cancel_rx, on_delta).await;
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(provider.timeout_seconds.max(30)))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let mut conv: Vec<serde_json::Value> = build_openai_messages_json(messages, &opts.user_images);
    let tools_schema = openai_workspace_tools_schema(true);

    for round in 0..MAX_AGENT_ROUNDS {
        let round_res = stream_openai_tool_round(
            &client,
            base,
            api_key,
            model_name,
            &conv,
            opts,
            &tools_schema,
            &mut cancel_rx,
            on_delta,
        )
        .await?;

        let acc = match round_res {
            Ok(a) => a,
            Err((status_code, body)) => {
                // 若模型/网关不支持 tools 参数，第一轮即平滑回退为附带顶层目录的普通流式请求
                if round == 0 && (status_code == 400 || status_code == 422) {
                    on_activity("当前 API 不支持 Function Calling，切换为目录摘要流式分析...");
                    let mut fallback_msgs = messages.to_vec();
                    let tree = tool_list_dir(&roots, ".", 3);
                    fallback_msgs.push(ChatMessage {
                        role: "user".to_string(),
                        content: format!("【项目目录结构】\n{tree}"),
                    });
                    return stream_openai_api(
                        provider,
                        &fallback_msgs,
                        opts,
                        cancel_rx,
                        on_delta,
                    )
                    .await;
                }
                let snippet: String = body.chars().take(280).collect();
                return Err(format!("大模型返回 HTTP {status_code}: {snippet}"));
            }
        };

        let finish_reason = acc.finish_reason.clone();
        let content = acc.content.clone();
        let tool_calls = acc.into_tool_calls();

        if tool_calls.is_empty() {
            let mut full = content;
            if finish_reason.as_deref() == Some("length") && !full.trim().is_empty() {
                let mut cont_msgs: Vec<ChatMessage> = conv
                    .iter()
                    .filter_map(|v| {
                        let role = v.get("role")?.as_str()?;
                        let text = v.get("content")?.as_str()?;
                        if role == "tool" {
                            Some(ChatMessage {
                                role: "user".to_string(),
                                content: format!("[工具结果]\n{text}"),
                            })
                        } else {
                            Some(ChatMessage {
                                role: role.to_string(),
                                content: text.to_string(),
                            })
                        }
                    })
                    .collect();

                let mut last_piece = full.clone();
                for cont_idx in 0..MAX_CONTINUE_ROUNDS {
                    on_activity(&format!(
                        "continue: 检测到输出受长度限制截断，正在自动续写 ({}/{})...",
                        cont_idx + 1,
                        MAX_CONTINUE_ROUNDS
                    ));
                    cont_msgs = build_length_continuation_messages(&cont_msgs, &last_piece);
                    let (piece, next_reason) = stream_openai_api_once(
                        &client,
                        base,
                        api_key,
                        model_name,
                        &cont_msgs,
                        opts,
                        false,
                        &mut cancel_rx,
                        on_delta,
                    )
                    .await?;
                    full.push_str(&piece);
                    if next_reason.as_deref() != Some("length") || piece.trim().is_empty() {
                        break;
                    }
                    last_piece = piece;
                }
            }
            return Ok(full.trim().to_string());
        }

        let assistant_tool_calls: Vec<serde_json::Value> = tool_calls
            .iter()
            .map(|tc| {
                serde_json::json!({
                    "id": tc.id,
                    "type": "function",
                    "function": {
                        "name": tc.name,
                        "arguments": if tc.arguments.trim().is_empty() { "{}" } else { tc.arguments.as_str() }
                    }
                })
            })
            .collect();

        conv.push(serde_json::json!({
            "role": "assistant",
            "content": if content.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(content) },
            "tool_calls": assistant_tool_calls
        }));

        let mut subagent_tasks = Vec::new();
        let mut tool_outputs: Vec<(String, String)> = vec![(String::new(), String::new()); tool_calls.len()];

        for (idx, tc) in tool_calls.iter().enumerate() {
            let args_val: serde_json::Value =
                serde_json::from_str(&tc.arguments).unwrap_or_else(|_| serde_json::json!({}));
            if tc.name == "delegate_subagent" {
                let task = args_val
                    .get("task")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let scope = args_val
                    .get("scope")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let expected_output = args_val
                    .get("expected_output")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let label: String = if scope.is_empty() {
                    task.chars().take(48).collect()
                } else {
                    format!("{} ({scope})", task.chars().take(32).collect::<String>())
                };
                on_activity(&format!("subagent: {label}"));
                subagent_tasks.push((idx, tc.id.clone(), label, task, scope, expected_output));
            } else {
                let output = execute_async_agent_tool(&roots, &tc.name, &args_val, on_activity).await;
                tool_outputs[idx] = (tc.id.clone(), output);
            }
        }

        if !subagent_tasks.is_empty() {
            let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(3));
            let futs = subagent_tasks.into_iter().map(|(idx, tc_id, label, task, scope, expected)| {
                let sem = std::sync::Arc::clone(&sem);
                let client = client.clone();
                let base = base.to_string();
                let api_key = api_key.to_string();
                let model_name = model_name.to_string();
                let roots = roots.clone();
                let cancel_rx = cancel_rx.clone();
                let temperature = opts.temperature;
                async move {
                    let _permit = sem.acquire().await.map_err(|e| format!("并发信号量异常: {e}"))?;
                    let res = run_openai_subagent_task(
                        client,
                        base,
                        api_key,
                        model_name,
                        temperature,
                        roots,
                        task,
                        scope,
                        expected,
                        cancel_rx,
                    )
                    .await;
                    Ok::<_, String>((idx, tc_id, label, res))
                }
            });

            let results = futures_util::future::join_all(futs).await;
            for item in results {
                let (idx, tc_id, label, res) = item?;
                match res {
                    Ok(summary) => {
                        on_activity(&format!("subagent_done: {label}"));
                        tool_outputs[idx] = (tc_id, summary);
                    }
                    Err(e) if e == STREAM_CANCELLED_ERR => {
                        return Err(STREAM_CANCELLED_ERR.to_string());
                    }
                    Err(e) => {
                        on_activity(&format!("subagent_error: {label}"));
                        tool_outputs[idx] = (tc_id, format!("子 Agent 执行失败: {e}"));
                    }
                }
            }
        }

        for (tc_id, output) in tool_outputs {
            conv.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": tc_id,
                "content": output
            }));
        }

        trim_tool_history_in_place(&mut conv);
    }

    // 达到工具调用轮次上限，最后做一次流式总结输出
    on_activity("continue: 已达到 32 轮工具探索上限，正在汇总最终分析报告...");
    let summary_msgs: Vec<ChatMessage> = conv
        .iter()
        .filter_map(|v| {
            let role = v.get("role")?.as_str()?;
            let content = v.get("content")?.as_str()?;
            if role == "tool" {
                Some(ChatMessage {
                    role: "user".to_string(),
                    content: format!("[工具检索结果]\n{}", content.chars().take(2400).collect::<String>()),
                })
            } else {
                Some(ChatMessage {
                    role: role.to_string(),
                    content: content.to_string(),
                })
            }
        })
        .collect();
    stream_openai_api(provider, &summary_msgs, opts, cancel_rx, on_delta).await
}

async fn stream_local_cli<F, A>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    opts: &StreamOptions,
    mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
    on_activity: &mut A,
) -> Result<String, String>
where
    F: FnMut(&str),
    A: FnMut(&str),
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

    let valid_dirs: Vec<String> = opts
        .workspace_dirs
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .collect();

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
            if opts.read_only_tools && !valid_dirs.is_empty() {
                if !has_cli_flag(&extra, "--tools") {
                    args.push("--tools".to_string());
                    args.push("Read,Glob,Grep".to_string());
                }
                if !has_cli_flag(&extra, "--allowedTools") && !has_cli_flag(&extra, "--allowed-tools") {
                    args.push("--allowedTools".to_string());
                    args.push("Read,Glob,Grep".to_string());
                }
                if !has_cli_flag(&extra, "--add-dir") {
                    for d in &valid_dirs {
                        args.push("--add-dir".to_string());
                        args.push(d.clone());
                    }
                }
            } else if !has_cli_flag(&extra, "--tools")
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
            if opts.read_only_tools && !valid_dirs.is_empty() {
                if !has_cli_flag(&extra, "--sandbox") {
                    args.push("--sandbox".to_string());
                    args.push("read-only".to_string());
                }
                if !has_cli_flag(&extra, "-C") && !has_cli_flag(&extra, "--cd") {
                    args.push("-C".to_string());
                    args.push(valid_dirs[0].clone());
                }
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
    } else if opts.read_only_tools {
        if let Some(first_dir) = valid_dirs.first() {
            cmd.current_dir(Path::new(first_dir));
        }
    }

    cmd.stdin(if use_stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .env("LANG", "C.UTF-8");

    let cli_label = match provider.provider_type.as_str() {
        "claude_code" => "Claude Code",
        "codex" => "Codex CLI",
        "pi" => "Pi Agent",
        _ => "本地 CLI",
    };
    on_activity(&format!("status: 正在启动 {cli_label}..."));

    cmd.kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动本地 AI 进程 `{}` 失败: {e}", resolved.display()))?;

    if use_stdin {
        if let Some(mut stdin) = child.stdin.take() {
            let payload = prompt.as_bytes().to_vec();
            tokio::spawn(async move {
                let _ = stdin.write_all(&payload).await;
                let _ = stdin.shutdown().await;
            });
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
    let mut was_cancelled = false;

    let read_result = tokio::time::timeout(timeout_dur, async {
        match stream_mode {
            CliStreamMode::ClaudeStreamJson | CliStreamMode::CodexJsonl => {
                let mut reader = BufReader::new(stdout).lines();
                loop {
                    let next_line = tokio::select! {
                        _ = wait_cancelled(&mut cancel_rx) => {
                            was_cancelled = true;
                            break;
                        }
                        res = reader.next_line() => res,
                    };
                    let Ok(Some(line)) = next_line else {
                        break;
                    };
                    if stream_mode == CliStreamMode::ClaudeStreamJson {
                        claude_state.handle_line(&line, &mut full, on_delta, on_activity);
                    } else {
                        codex_state.handle_line(&line, &mut full, on_delta, on_activity);
                    }
                }
            }
            CliStreamMode::RawText => {
                let mut reader = stdout;
                let mut buf = [0u8; 1024];
                loop {
                    let read_n = tokio::select! {
                        _ = wait_cancelled(&mut cancel_rx) => {
                            was_cancelled = true;
                            break;
                        }
                        res = reader.read(&mut buf) => res,
                    };
                    match read_n {
                        Ok(0) => break,
                        Ok(n) => raw_state.push_bytes(&buf[..n], &mut full, on_delta),
                        Err(_) => break,
                    }
                }
                if !was_cancelled {
                    raw_state.flush_remaining(&mut full, on_delta);
                }
            }
        }
        if was_cancelled {
            let _ = child.kill().await;
            return Ok(std::process::ExitStatus::default());
        }
        child.wait().await
    })
    .await;

    let err_output = tokio::time::timeout(Duration::from_millis(500), stderr_task)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();

    if was_cancelled {
        return Err(STREAM_CANCELLED_ERR.to_string());
    }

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

pub async fn fetch_openai_models(
    base_url: &str,
    api_key: &str,
    timeout_seconds: u64,
) -> Result<Vec<String>, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("请先填写 API Base URL".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_seconds.clamp(10, 60)))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let mut urls = vec![format!("{base}/models")];
    if !base.ends_with("/v1") && !base.ends_with("/v1beta") {
        urls.push(format!("{base}/v1/models"));
    }

    let mut last_err = String::new();
    for url in urls {
        let mut req = client.get(&url).header("Accept", "application/json");
        if !api_key.trim().is_empty() {
            req = req.header("Authorization", format!("Bearer {}", api_key.trim()));
        }

        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("请求模型列表失败: {e}");
                continue;
            }
        };

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let snippet: String = body.chars().take(200).collect();
            last_err = format!("获取模型列表返回 HTTP {status}: {snippet}");
            if status.as_u16() == 404 || status.as_u16() == 405 {
                continue;
            }
            return Err(last_err);
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("解析模型列表 JSON 失败: {e}"))?;

        let mut models: Vec<String> = Vec::new();
        let arr = json
            .get("data")
            .and_then(|v| v.as_array())
            .or_else(|| json.get("models").and_then(|v| v.as_array()))
            .or_else(|| json.as_array());

        if let Some(items) = arr {
            for item in items {
                let id = item
                    .as_str()
                    .or_else(|| item.get("id").and_then(|v| v.as_str()))
                    .or_else(|| item.get("model").and_then(|v| v.as_str()))
                    .or_else(|| item.get("name").and_then(|v| v.as_str()));
                if let Some(raw_id) = id {
                    let clean = raw_id.trim().trim_start_matches("models/").to_string();
                    if !clean.is_empty() && !models.iter().any(|m| m == &clean) {
                        models.push(clean);
                    }
                }
            }
        }

        if models.is_empty() {
            return Err("接口返回成功，但未解析到可用模型列表".to_string());
        }
        models.sort();
        return Ok(models);
    }

    Err(if last_err.is_empty() {
        "未能获取到模型列表，请检查 Base URL 与 API Key".to_string()
    } else {
        last_err
    })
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
            state.handle_line(l, &mut full, &mut |d| deltas.push(d.to_string()), &mut |_| {});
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
            state.handle_line(l, &mut full, &mut |d| deltas.push(d.to_string()), &mut |_| {});
        }

        assert_eq!(deltas, vec!["第一句", "，第二句", "。"]);
        assert_eq!(full, "第一句，第二句。");
    }

    #[test]
    fn test_workspace_sandbox_tools_block_escape_and_secrets() {
        let tmp = std::env::temp_dir().join(format!(
            "zhimian_agent_tool_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).unwrap();
        std::fs::write(tmp.join(".env"), "API_KEY=secret").unwrap();
        std::fs::write(tmp.join("src/main.rs"), "fn main() {\n    println!(\"hello\");\n}\n").unwrap();

        let roots = vec![tmp.clone()];
        assert!(resolve_safe_workspace_path(&roots, ".env").is_err());
        assert!(resolve_safe_workspace_path(&roots, "../").is_err());
        let listing = tool_list_dir(&roots, ".", 2);
        assert!(listing.contains("src/"));
        assert!(!listing.contains(".env"));
        let code = tool_read_file(&roots, "src/main.rs", 1, 10);
        assert!(code.contains("println!"));
        let hits = tool_search_code(&roots, "println!", ".");
        assert!(hits.contains("src/main.rs:2:"));

        let _ = std::fs::remove_dir_all(&tmp);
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

    #[test]
    fn openai_sse_aggregates_chunked_tool_calls() {
        let lines = [
            r#"data: {"choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"read_file","arguments":"{\"path\":"}}]}}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"src/main.rs\"}"}},{"index":1,"id":"call_b","type":"function","function":{"name":"search_code","arguments":"{\"query\":\"App\"}"}}]}}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
            "data: [DONE]",
        ];

        let mut acc = OpenAiSseAccumulator::default();
        let mut streamed = Vec::new();
        for l in lines {
            acc.feed_line(l, &mut |d| streamed.push(d.to_string()));
        }

        assert!(streamed.is_empty());
        assert_eq!(acc.finish_reason.as_deref(), Some("tool_calls"));
        let calls = acc.into_tool_calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].id, "call_a");
        assert_eq!(calls[0].name, "read_file");
        assert_eq!(calls[0].arguments, r#"{"path":"src/main.rs"}"#);
        assert_eq!(calls[1].id, "call_b");
        assert_eq!(calls[1].name, "search_code");
        assert_eq!(calls[1].arguments, r#"{"query":"App"}"#);
    }

    #[test]
    fn openai_sse_streams_content_and_detects_length_truncation() {
        let lines = [
            r#"data: {"choices":[{"index":0,"delta":{"content":"第一段"}}]}"#,
            r#"data: {"choices":[{"index":0,"delta":{"content":"未完待续"},"finish_reason":"length"}]}"#,
            "data: [DONE]",
        ];

        let mut acc = OpenAiSseAccumulator::default();
        let mut deltas = Vec::new();
        for l in lines {
            acc.feed_line(l, &mut |d| deltas.push(d.to_string()));
        }

        assert_eq!(deltas, vec!["第一段", "未完待续"]);
        assert_eq!(acc.content, "第一段未完待续");
        assert_eq!(acc.finish_reason.as_deref(), Some("length"));
    }

    #[test]
    fn openai_sse_builds_length_continuation_messages() {
        let base = vec![
            ChatMessage {
                role: "system".to_string(),
                content: "你是架构师".to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: "请详细分析".to_string(),
            },
        ];
        let next = build_length_continuation_messages(&base, "已经输出的一半");
        assert_eq!(next.len(), 4);
        assert_eq!(next[2].role, "assistant");
        assert_eq!(next[2].content, "已经输出的一半");
        assert_eq!(next[3].role, "user");
        assert!(next[3].content.contains("继续"));
    }

    #[test]
    fn openai_workspace_tools_schema_toggles_delegate_subagent() {
        let with_sub = openai_workspace_tools_schema(true);
        let with_arr = with_sub.as_array().unwrap();
        assert!(with_arr.iter().any(|t| t.pointer("/function/name").and_then(|v| v.as_str()) == Some("delegate_subagent")));

        let without_sub = openai_workspace_tools_schema(false);
        let without_arr = without_sub.as_array().unwrap();
        assert!(!without_arr.iter().any(|t| t.pointer("/function/name").and_then(|v| v.as_str()) == Some("delegate_subagent")));
    }

    #[test]
    fn trim_tool_history_in_place_preserves_recent_and_truncates_old() {
        let big = "a".repeat(8000);
        let mut conv = vec![serde_json::json!({"role": "system", "content": "sys"})];
        for i in 0..10 {
            conv.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": format!("c{i}"),
                "content": big
            }));
        }
        trim_tool_history_in_place(&mut conv);
        for i in 5..=10 {
            assert_eq!(conv[i]["content"].as_str().unwrap().len(), 8000);
        }
        let old_text = conv[1]["content"].as_str().unwrap();
        assert!(old_text.len() < 1000);
        assert!(old_text.contains("早期工具输出已裁剪"));
    }
}
