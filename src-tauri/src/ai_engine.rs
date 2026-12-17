use crate::ai_core::approval::{
    build_session_allow_key, evaluate_tool_policy_with_rules, ApprovalPolicyResult,
    ToolActionKind, ToolApprovalDecision, ToolApprovalRequest, ToolApprovalState,
};
use crate::ai_core::hooks::{load_project_hooks, run_lifecycle_hooks, MAX_VERIFY_REPAIR_ROUNDS};
use crate::ai_core::task_core::{AgentTestPhase, SourceEditProof};
use crate::ai_core::memory_fs::{read_project_memory_index, tool_memory_read, tool_memory_write};
use crate::ai_core::prompts::{build_volatile_turn_context, VolatileTurnContextParams};
use crate::ai_core::sampling::apply_openai_sampling_params;
use crate::ai_core::settings_policy::load_layered_settings;
use crate::ai_core::skills_runtime::{
    build_runtime_skill_catalog_prompt, list_runtime_skills, load_runtime_skill,
};
use crate::ai_core::bg_process::global_bg_manager;
use crate::ai_core::mcp_pool::{
    mcp_get_prompt_rpc, mcp_list_prompts_rpc, mcp_list_resources_rpc, mcp_read_resource_rpc,
};
use crate::ai_core::output_offload::offload_large_output;
use crate::ai_core::subagent::{
    collect_worktree_summary, prepare_subagent_worktree, resolve_subagent_role_prompt,
    resolve_writable_subagent_prompt, MAX_CONCURRENT_SUBAGENTS,
};
use crate::ai_core::web_search::run_web_search;
use crate::ai_core::workspace_tools::{
    tool_patch_file, tool_run_workspace_command, tool_write_file, ToolLoopBreaker,
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

pub type ToolApprovalCallback = Arc<
    dyn Fn(ToolApprovalRequest) -> Pin<Box<dyn Future<Output = Result<ToolApprovalDecision, String>> + Send>>
        + Send
        + Sync,
>;


pub(crate) type WorkspaceTestCallback = Arc<
    dyn Fn(String, AgentTestPhase, String, tokio::sync::watch::Receiver<bool>)
        -> Pin<Box<dyn Future<Output = Result<crate::commands::project_check::AgentTestReceipt, String>> + Send>>
        + Send
        + Sync,
>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceTestArgs {
    preset: String,
}

const WORKSPACE_TEST_TOOL: &str = "run_workspace_test";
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

pub type UsageReporterCallback = Arc<dyn Fn(TokenUsage) + Send + Sync>;

#[derive(Debug, Default)]
struct OpenAiSseAccumulator {
    content: String,
    finish_reason: Option<String>,
    tool_calls: std::collections::BTreeMap<usize, OpenAiToolCall>,
    usage: Option<TokenUsage>,
    saw_data: bool,
    provider_error: bool,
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
        self.saw_data = true;
        if data == "[DONE]" {
            return;
        }
        let Ok(json) = serde_json::from_str::<serde_json::Value>(data) else {
            return;
        };

        if json.get("error").is_some_and(|error| !error.is_null())
            || json.get("type").and_then(|v| v.as_str()) == Some("error")
        {
            self.provider_error = true;
            return;
        }

        if let Some(usage_obj) = json.get("usage").and_then(|v| v.as_object()) {
            let prompt_tokens = usage_obj
                .get("prompt_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let completion_tokens = usage_obj
                .get("completion_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let raw_total = usage_obj
                .get("total_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let total_tokens = if raw_total > 0 {
                raw_total
            } else {
                prompt_tokens.saturating_add(completion_tokens)
            };
            if total_tokens > 0 || prompt_tokens > 0 || completion_tokens > 0 {
                self.usage = Some(TokenUsage {
                    prompt_tokens,
                    completion_tokens,
                    total_tokens,
                });
            }
        }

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

    /// HTTP 200 only means the stream connected. OpenAI-compatible gateways
    /// can return an error data frame before [DONE], with no model choices.
    fn check_stream_result(&self, content_type: Option<&str>) -> Result<(), String> {
        if self.provider_error {
            // The provider's raw error can contain request details or secrets.
            return Err("模型服务在流式响应中返回错误。请检查模型网关的错误日志。".into());
        }
        if !self.content.trim().is_empty()
            || self.tool_calls.values().any(|call| !call.name.trim().is_empty())
        {
            return Ok(());
        }
        Err(match self.finish_reason.as_deref() {
            Some("stop") => "模型结束了响应，但没有生成文本或工具调用。",
            Some("length") => "模型在生成可用内容前达到输出长度上限。",
            Some("content_filter") => "模型服务过滤了响应内容。",
            Some("tool_calls" | "function_call") => "模型声明要调用工具，但没有返回有效的工具调用。",
            _ if !self.saw_data && content_type.is_some_and(|content_type| {
                !content_type.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("text/event-stream")
            }) => "模型服务没有返回预期的 SSE 流。请检查模型网关协议或接口地址。",
            _ => "模型流提前结束，未收到有效的文本或工具调用。",
        }.into())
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

#[derive(Clone, Default)]
pub struct StreamOptions {
    pub temperature: f32,
    pub workspace_dirs: Vec<String>,
    pub read_only_tools: bool,
    pub thinking_level: Option<String>,
    pub max_output_tokens: Option<u32>,
    pub user_images: Vec<ChatImageInput>,
    pub assistant_mode: Option<String>,
    pub permission_mode: Option<String>,
    pub allow_workspace_write: bool,
    pub writable_dirs: Vec<String>,
    pub explicit_temperature: Option<f32>,
    pub approval_requester: Option<ToolApprovalCallback>,
    pub approval_state: Option<ToolApprovalState>,
    pub approval_session_scope: Option<String>,
    pub(crate) workspace_test_runner: Option<WorkspaceTestCallback>,
    pub(crate) task_repo: Option<crate::commands::project_targets::TaskRepo>,
    pub post_edit_hook: Option<String>,
    pub usage_reporter: Option<UsageReporterCallback>,
    pub prompt_cache_key: Option<String>,
    pub volatile_turn_context: Option<String>,
    pub mcp_servers_json: Option<String>,
}

fn is_anthropic_compatible_model(model_name: &str) -> bool {
    let lower = model_name.trim().to_ascii_lowercase();
    lower.contains("claude") || lower.contains("anthropic")
}

fn build_openai_messages_json_with_cache(
    messages: &[ChatMessage],
    user_images: &[ChatImageInput],
    volatile_turn_context: Option<&str>,
    model_name: Option<&str>,
) -> Vec<serde_json::Value> {
    let last_user_idx = messages.iter().rposition(|m| m.role == "user");
    let enable_anthropic_cache = model_name
        .map(is_anthropic_compatible_model)
        .unwrap_or(false);
    let extra_ctx = volatile_turn_context
        .map(str::trim)
        .filter(|s| !s.is_empty());

    messages
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            if m.role == "system" && enable_anthropic_cache {
                serde_json::json!({
                    "role": "system",
                    "content": [{
                        "type": "text",
                        "text": m.content,
                        "cache_control": { "type": "ephemeral" }
                    }]
                })
            } else if Some(idx) == last_user_idx && (!user_images.is_empty() || extra_ctx.is_some()) {
                let merged_text = if let Some(ctx) = extra_ctx {
                    format!("{}\n\n{ctx}", m.content)
                } else {
                    m.content.clone()
                };
                if user_images.is_empty() {
                    serde_json::json!({ "role": m.role, "content": merged_text })
                } else {
                    let mut parts = vec![serde_json::json!({ "type": "text", "text": merged_text })];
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
                    serde_json::json!({ "role": m.role, "content": parts })
                }
            } else {
                serde_json::json!({ "role": m.role, "content": m.content })
            }
        })
        .collect()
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

fn apply_openai_model_options(
    payload: &mut serde_json::Value,
    model_name: &str,
    opts: &StreamOptions,
) {
    let explicit_temp = opts.explicit_temperature.or_else(|| {
        if opts.assistant_mode.is_none() {
            Some(opts.temperature)
        } else {
            None
        }
    });
    apply_openai_sampling_params(
        payload,
        model_name,
        opts.assistant_mode.as_deref(),
        explicit_temp,
        opts.thinking_level.as_deref(),
        opts.max_output_tokens,
    );
    if let Some(cache_key) = opts
        .prompt_cache_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !is_anthropic_compatible_model(model_name) {
            if let Some(obj) = payload.as_object_mut() {
                obj.insert(
                    "prompt_cache_key".to_string(),
                    serde_json::Value::String(cache_key.to_string()),
                );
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyFinishReason {
    Length,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamedReply {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<ReplyFinishReason>,
}

impl StreamedReply {
    fn from_stream(text: String, cut_at_length: bool) -> Self {
        Self {
            text,
            finish_reason: cut_at_length.then_some(ReplyFinishReason::Length),
        }
    }
}

// A provider length stop is cleared only by a nonempty continuation with
// an explicit normal finish. Missing metadata never invents an initial length stop.
fn remains_length_limited(previous_cut: bool, reason: Option<&str>, piece: &str) -> bool {
    reason == Some("length") || (previous_cut && (reason != Some("stop") || piece.trim().is_empty()))
}

pub async fn stream_chat_agentic<F, A>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    opts: StreamOptions,
    cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: F,
    on_activity: A,
) -> Result<String, String>
where
    F: FnMut(&str),
    A: FnMut(&str),
{
    stream_workspace_chat(provider, messages, opts, cancel_rx, on_delta, on_activity)
        .await.map(|reply| reply.text)
}

pub async fn stream_workspace_chat<F, A>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    opts: StreamOptions,
    cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    mut on_delta: F,
    mut on_activity: A,
) -> Result<StreamedReply, String>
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
            .await.map(|text| StreamedReply::from_stream(text, false))
        }
        other => Err(format!("不支持的 AI 引擎类型: {other}")),
    }
}

pub(crate) async fn wait_cancelled(cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>) {
    if let Some(rx) = cancel_rx.as_mut() {
        if *rx.borrow() {
            return;
        }
        loop {
            match rx.changed().await {
                Ok(()) if *rx.borrow() => return,
                Ok(()) => continue,
                Err(_) => {
                    if *rx.borrow() { return; }
                    break;
                }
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
        "stream": true,
        "stream_options": { "include_usage": true }
    });
    apply_openai_model_options(&mut payload, model_name, opts);

    let send_once = |body_val: &serde_json::Value| {
        let mut req = client
            .post(format!("{base}/chat/completions"))
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream, application/json")
            .json(body_val);
        if !api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {api_key}"));
        }
        req.send()
    };

    let mut resp = tokio::select! {
        _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
        res = send_once(&payload) => res.map_err(|e| format!("请求大模型接口失败: {e}"))?,
    };

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let body_lower = body.to_ascii_lowercase();
        if matches!(status.as_u16(), 400 | 422)
            && (body_lower.contains("stream_options") || body_lower.contains("prompt_cache_key"))
        {
            if let Some(obj) = payload.as_object_mut() {
                obj.remove("stream_options");
                obj.remove("prompt_cache_key");
            }
            resp = tokio::select! {
                _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
                res = send_once(&payload) => res.map_err(|e| format!("请求大模型接口失败: {e}"))?,
            };
            if !resp.status().is_success() {
                let retry_status = resp.status();
                let retry_body = resp.text().await.unwrap_or_default();
                let snippet: String = retry_body.chars().take(280).collect();
                return Err(format!("大模型返回 HTTP {retry_status}: {snippet}"));
            }
        } else {
            let snippet: String = body.chars().take(280).collect();
            return Err(format!("大模型返回 HTTP {status}: {snippet}"));
        }
    }

    let content_type = resp.headers().get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok()).map(str::to_owned);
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

    if let (Some(usage), Some(reporter)) = (acc.usage.clone(), opts.usage_reporter.as_ref()) {
        reporter(usage);
    }
    acc.check_stream_result(content_type.as_deref())?;

    Ok((acc.content, acc.finish_reason))
}

async fn stream_openai_api<F>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    opts: &StreamOptions,
    mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
) -> Result<StreamedReply, String>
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
    let mut cut_at_length = false;

    for cont_idx in 0..=MAX_CONTINUE_ROUNDS {
        let mut delivered = String::new();
        let mut forward = |delta: &str| {
            if cut_at_length { delivered.push_str(delta); }
            on_delta(delta);
        };
        let (piece, finish_reason) = match stream_openai_api_once(
            &client,
            base,
            api_key,
            model_name,
            &current_msgs,
            opts,
            cont_idx == 0,
            &mut cancel_rx,
            &mut forward,
        )
        .await {
            Ok(response) => response,
            Err(error) if cut_at_length && error != STREAM_CANCELLED_ERR => {
                full.push_str(&delivered);
                break;
            },
            Err(error) => return Err(error),
        };

        full.push_str(&piece);
        cut_at_length = remains_length_limited(cut_at_length, finish_reason.as_deref(), &piece);

        if finish_reason.as_deref() == Some("length")
            && cont_idx < MAX_CONTINUE_ROUNDS
            && !piece.trim().is_empty()
        {
            current_msgs = build_length_continuation_messages(&current_msgs, &piece);
            continue;
        }
        break;
    }

    Ok(StreamedReply::from_stream(full, cut_at_length))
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

// Single-repo chat constrains tool routing, not the OS rights of a build.
fn task_tool_allowed(name: &str, edit: bool, test: bool) -> bool {
    match name {
        "list_dir" | "find_files" | "search_code" | "read_file" => true,
        "patch_file" => edit,
        WORKSPACE_TEST_TOOL => test,
        _ => false,
    }
}

fn task_entry_ok(path: &Path) -> bool {
    if path.file_name().is_some_and(|name| {
        let s = name.to_string_lossy();
        s.eq_ignore_ascii_case(".git") || s.eq_ignore_ascii_case(".devnote")
    }) { return false; }
    let Ok(meta) = std::fs::symlink_metadata(path) else { return false; };
    if meta.is_dir() {
        return matches!(std::fs::symlink_metadata(path.join(".git")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound);
    }
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 { return false; }
    meta.is_file()
}

fn task_path_ok(root: &Path, input: &str) -> bool {
    let mut path = root.to_path_buf();
    let raw = Path::new(input.trim());
    let rel = raw.strip_prefix(root).unwrap_or(raw);
    for c in rel.components() {
        match c {
            std::path::Component::CurDir => continue,
            std::path::Component::Normal(name) => path.push(name),
            _ => return false,
        }
        if !task_entry_ok(&path) { return false; }
    }
    path.canonicalize().is_ok_and(|p| p.starts_with(root))
}

fn task_patch_ok(root: &Path, path: &str) -> Result<(), String> {
    if !task_path_ok(root, path) {
        return Err("只允许修改所选任务仓库内的普通文件".into());
    }
    let hooks = load_project_hooks(root);
    if !hooks.pre_tool_use.is_empty() || !hooks.post_tool_use.is_empty() || !hooks.stop.is_empty() {
        return Err("此仓库设置了执行钩子，单仓任务不会自动运行或绕过它们，未修改文件".into());
    }
    Ok(())
}

fn tool_list_dir(roots: &[PathBuf], path_arg: &str, max_depth: usize, isolated: bool) -> String {
    let target = match resolve_safe_workspace_path(roots, path_arg) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if !target.is_dir() {
        return format!("`{path_arg}` 不是目录");
    }
    let mut lines = Vec::new();
    fn walk(isolated: bool, dir: &Path, depth: usize, max_depth: usize, lines: &mut Vec<String>) {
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
            if isolated && !task_entry_ok(&p) { continue; }
            let name = entry.file_name().to_string_lossy().to_string();
            let indent = "  ".repeat(depth);
            if p.is_dir() {
                if is_ignored_agent_dir(&name) {
                    continue;
                }
                lines.push(format!("{indent}{name}/"));
                walk(isolated, &p, depth + 1, max_depth, lines);
            } else {
                if is_sensitive_agent_file(&p) {
                    continue;
                }
                let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                lines.push(format!("{indent}{name} ({size}B)"));
            }
        }
    }
    walk(isolated, &target, 0, max_depth.clamp(1, 5), &mut lines);
    if lines.is_empty() {
        "(空目录)".to_string()
    } else {
        lines.join("\n")
    }
}

fn tool_find_files(roots: &[PathBuf], pattern: &str, dir_arg: &str, isolated: bool) -> String {
    let target = match resolve_safe_workspace_path(roots, dir_arg) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let pat = pattern.trim().to_ascii_lowercase();
    let mut found = Vec::new();
    fn walk(isolated: bool, root: &Path, dir: &Path, pat: &str, depth: usize, found: &mut Vec<String>) {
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
            if isolated && !task_entry_ok(&p) { continue; }
            let name = entry.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if is_ignored_agent_dir(&name) {
                    continue;
                }
                walk(isolated, root, &p, pat, depth + 1, found);
            } else if p.is_file() && !is_sensitive_agent_file(&p) {
                let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                if pat.is_empty() || pat == "*" || rel.to_ascii_lowercase().contains(pat) {
                    found.push(rel);
                }
            }
        }
    }
    walk(isolated, &target, &target, &pat, 0, &mut found);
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

fn tool_search_code(roots: &[PathBuf], query: &str, dir_arg: &str, isolated: bool) -> String {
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
    fn walk(isolated: bool, root: &Path, dir: &Path, q_lower: &str, depth: usize, matches: &mut Vec<String>) {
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
            if isolated && !task_entry_ok(&p) { continue; }
            let name = entry.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if is_ignored_agent_dir(&name) {
                    continue;
                }
                walk(isolated, root, &p, q_lower, depth + 1, matches);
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
    walk(isolated, &target, &target, &q_lower, 0, &mut matches);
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

fn openai_workspace_tools_schema(include_subagent: bool, allow_write_tools: bool) -> serde_json::Value {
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
            "name": "web_search",
            "description": "Search the live web (zero-key DuckDuckGo HTML search) for official docs, error messages, or technical references. Read-only.",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query keywords" },
                    "max_results": { "type": "integer", "description": "Maximum number of hits (1-10, default 5)" }
                },
                "required": ["query"]
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "load_skill",
            "description": "Load full SKILL.md instructions (or an optional bundled resource file) for a runtime skill by slug (e.g. sdd, sdd-spec, tdd-red, sdd-bugfix, or project custom skills).",
            "parameters": {
                "type": "object",
                "properties": {
                    "slug": { "type": "string", "description": "Skill slug from the runtime skill catalog" },
                    "resource_path": { "type": "string", "description": "Optional relative resource path inside the skill directory" }
                },
                "required": ["slug"]
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "search_mcp_tools",
            "description": "Discover configured MCP servers from .mcp.json and workspace settings, searching by keyword to find server_id and transport details.",
            "parameters": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional search keyword to filter MCP servers or tools" }
                }
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "mcp_call_tool",
            "description": "Invoke a real MCP tool on a local stdio or remote HTTP/SSE MCP server using JSON-RPC 2.0. Auto-resolves transport/command/url from .mcp.json when server_id is provided.",
            "parameters": {
                "type": "object",
                "properties": {
                    "server_id": { "type": "string", "description": "Optional MCP server ID from .mcp.json or workspace MCP settings" },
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
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "mcp_list_resources",
            "description": "List available MCP resources (resources/list) on a local stdio or remote HTTP/SSE MCP server.",
            "parameters": {
                "type": "object",
                "properties": {
                    "server_id": { "type": "string", "description": "Optional MCP server ID from .mcp.json" },
                    "transport": { "type": "string", "description": "stdio, http, or sse" },
                    "command": { "type": "string", "description": "Executable command for stdio MCP server" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "url": { "type": "string", "description": "Endpoint URL for http/sse MCP server" }
                }
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "mcp_read_resource",
            "description": "Read a specific MCP resource URI (resources/read) from a local stdio or remote HTTP/SSE MCP server.",
            "parameters": {
                "type": "object",
                "properties": {
                    "server_id": { "type": "string" },
                    "transport": { "type": "string" },
                    "command": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "url": { "type": "string" },
                    "uri": { "type": "string", "description": "Exact MCP resource URI to read" }
                },
                "required": ["uri"]
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "mcp_list_prompts",
            "description": "List available MCP prompt templates (prompts/list) on a local stdio or remote HTTP/SSE MCP server.",
            "parameters": {
                "type": "object",
                "properties": {
                    "server_id": { "type": "string" },
                    "transport": { "type": "string" },
                    "command": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "url": { "type": "string" }
                }
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "mcp_get_prompt",
            "description": "Render a specific MCP prompt template (prompts/get) from a local stdio or remote HTTP/SSE MCP server.",
            "parameters": {
                "type": "object",
                "properties": {
                    "server_id": { "type": "string" },
                    "transport": { "type": "string" },
                    "command": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "url": { "type": "string" },
                    "name": { "type": "string", "description": "Exact MCP prompt name" },
                    "arguments_json": { "type": "string", "description": "Optional JSON object string of prompt arguments" }
                },
                "required": ["name"]
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "memory_read",
            "description": "Read cross-session project memory index (.devnote/memory/MEMORY.md) or a specific topic file (.devnote/memory/<topic>.md).",
            "parameters": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "description": "Optional topic name; omit to read MEMORY.md index" }
                }
            }
        }
    }));
    tools.push(serde_json::json!({
        "type": "function",
        "function": {
            "name": "memory_write",
            "description": "Persist durable cross-session engineering findings into .devnote/memory/<topic>.md and automatically update MEMORY.md index.",
            "parameters": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "description": "Topic filename stem (e.g. architecture, conventions, pitfalls)" },
                    "content": { "type": "string", "description": "Markdown content to save" },
                    "summary": { "type": "string", "description": "Optional 1-line summary for MEMORY.md index" }
                },
                "required": ["topic", "content"]
            }
        }
    }));

    if allow_write_tools {
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "run_workspace_command",
                "description": "Execute a real shell command inside the authorized project source directory (e.g. git pull, git status, npm test, cargo check). Subject to real-time permission policy and hardline safety checks.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "Shell command to execute" },
                        "cwd": { "type": "string", "description": "Optional relative subdirectory inside the authorized workspace" },
                        "timeout_seconds": { "type": "integer", "description": "Timeout in seconds (5-180, default 60)" }
                    },
                    "required": ["command"]
                }
            }
        }));
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "patch_file",
                "description": "Apply a targeted text replacement to an existing source file inside the authorized project directory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative file path inside the authorized workspace" },
                        "old_text": { "type": "string", "description": "Exact existing text snippet to replace" },
                        "new_text": { "type": "string", "description": "Replacement text" },
                        "replace_all": { "type": "boolean", "description": "Replace all occurrences (default false)" }
                    },
                    "required": ["path", "old_text", "new_text"]
                }
            }
        }));
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Create or overwrite a source file inside the authorized project directory.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative file path inside the authorized workspace" },
                        "content": { "type": "string", "description": "Complete file content to write" }
                    },
                    "required": ["path", "content"]
                }
            }
        }));
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "bg_start",
                "description": "Start a long-running background shell process (e.g. dev server, watch build, test daemon) inside the authorized workspace. Returns task_id immediately.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "Shell command to run in background" },
                        "cwd": { "type": "string", "description": "Optional relative subdirectory inside authorized workspace" },
                        "label": { "type": "string", "description": "Optional short human-readable label" }
                    },
                    "required": ["command"]
                }
            }
        }));
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "bg_status",
                "description": "Inspect status and recent output tail of a managed background process by task_id.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task_id": { "type": "string", "description": "Background task ID returned by bg_start" },
                        "tail_lines": { "type": "integer", "description": "Optional number of tail lines to return (default 80)" }
                    },
                    "required": ["task_id"]
                }
            }
        }));
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "bg_send_input",
                "description": "Write stdin input to a running managed background process.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task_id": { "type": "string", "description": "Background task ID" },
                        "input": { "type": "string", "description": "Text to send to process stdin" },
                        "append_newline": { "type": "boolean", "description": "Append trailing newline (default true)" }
                    },
                    "required": ["task_id", "input"]
                }
            }
        }));
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "bg_kill",
                "description": "Terminate a managed background process by task_id.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task_id": { "type": "string", "description": "Background task ID to terminate" }
                    },
                    "required": ["task_id"]
                }
            }
        }));
    }

    if include_subagent {
        tools.push(serde_json::json!({
            "type": "function",
            "function": {
                "name": "delegate_subagent",
                "description": "Delegate an independent exploration, analysis, or isolated writable implementation subtask to a sub-agent with its own context window (max depth 1). Set writable=true and worktree=true to run edits inside an isolated Git Worktree branch.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task": { "type": "string", "description": "Clear, self-contained exploration or implementation task" },
                        "role": { "type": "string", "description": "Optional role: explorer (default), implementer, reviewer, auditor, or custom .agents/agents/<role>.md" },
                        "scope": { "type": "string", "description": "Optional target directory or module scope" },
                        "expected_output": { "type": "string", "description": "Optional expected summary structure" },
                        "writable": { "type": "boolean", "description": "Enable write tools inside an isolated Git Worktree (requires worktree=true and parent write mode)" },
                        "worktree": { "type": "boolean", "description": "Isolate writable subagent inside a dedicated Git Worktree branch" }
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
    isolated: bool,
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
            tool_list_dir(roots, p, d, isolated)
        }
        "find_files" => {
            let pat = args_val.get("pattern").and_then(|v| v.as_str()).unwrap_or("");
            let dir = args_val.get("dir").and_then(|v| v.as_str()).unwrap_or(".");
            on_activity(&format!("find_files: {pat}"));
            tool_find_files(roots, pat, dir, isolated)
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
            tool_search_code(roots, q, dir, isolated)
        }
        "git_log" => {
            let lim = args_val.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
            on_activity("git_log");
            tool_git_log(roots, lim)
        }
        other => format!("未知工具: {other}"),
    }
}

pub(crate) async fn maybe_authorize_write_tool(
    opts: Option<&StreamOptions>,
    tool_name: &str,
    kind: ToolActionKind,
    target: &str,
    summary: String,
    detail: String,
    cwd: Option<String>,
    on_activity: &mut impl FnMut(&str),
) -> Result<(), String> {
    let Some(opts) = opts else {
        return Err("当前只读上下文禁止执行写操作工具".to_string());
    };
    if !opts.allow_workspace_write {
        return Err("当前模式未开启工作区写权限（仅编码模式且非仅规划策略允许执行写操作）".to_string());
    }
    let perm = opts.permission_mode.as_deref().unwrap_or("ask");
    let layered_rules = opts
        .writable_dirs
        .first()
        .or_else(|| opts.workspace_dirs.first())
        .map(|p| load_layered_settings(Some(Path::new(p))));
    let allow_key = build_session_allow_key(tool_name, kind, target);
    let session_allowed = opts
        .approval_state
        .as_ref()
        .zip(opts.approval_session_scope.as_deref())
        .is_some_and(|(state, scope)| state.is_session_allowed(scope, &allow_key));
    match evaluate_tool_policy_with_rules(
        perm,
        kind,
        tool_name,
        target,
        session_allowed,
        layered_rules.as_ref(),
    ) {
        ApprovalPolicyResult::AutoApprove => Ok(()),
        ApprovalPolicyResult::HardBlock(reason) => Err(format!("安全策略拦截：{reason}")),
        ApprovalPolicyResult::RequireApproval { risk_level, reason } => {
            let Some(requester) = opts.approval_requester.as_ref() else {
                return Err(format!("需要用户审批确认（{reason}），但当前通道未接入实时审批器"));
            };
            let approval_id = format!("apr_{:032x}", rand::random::<u128>());
            let req = ToolApprovalRequest {
                approval_id,
                session_id: String::new(),
                tool_name: tool_name.to_string(),
                category: if kind == ToolActionKind::Command {
                    "command".to_string()
                } else {
                    "file_edit".to_string()
                },
                summary: summary.clone(),
                detail,
                risk_level: risk_level.to_string(),
                cwd,
            };
            on_activity(&format!("approval: 等待用户确认 {summary}"));
            match requester(req).await {
                Ok(ToolApprovalDecision::AllowOnce) => Ok(()),
                Ok(ToolApprovalDecision::AllowSession) => {
                    if let (Some(state), Some(scope)) = (
                        opts.approval_state.as_ref(),
                        opts.approval_session_scope.as_deref(),
                    ) {
                        state.grant_session_allow(scope, &allow_key);
                    }
                    Ok(())
                }
                Ok(ToolApprovalDecision::Deny) => Err("用户已拒绝执行该工具操作，请勿重复尝试相同操作，直接向用户说明情况。".to_string()),
                Err(e) => Err(format!("工具审批失败：{e}")),
            }
        }
    }
}

async fn tool_web_search(query: &str, max_results: usize) -> String {
    run_web_search(query, max_results).await
}

#[derive(Debug, Clone)]
struct DiscoveredMcpServer {
    id: String,
    transport: String,
    command: Option<String>,
    args: Option<Vec<String>>,
    url: Option<String>,
    tools: Vec<String>,
}

fn discover_mcp_servers(roots: &[PathBuf], opts: Option<&StreamOptions>) -> Vec<DiscoveredMcpServer> {
    let mut servers = Vec::new();
    if let Some(root) = roots.first() {
        let mcp_path = root.join(".mcp.json");
        if let Ok(raw) = std::fs::read_to_string(&mcp_path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(map) = val.get("mcpServers").and_then(|v| v.as_object()) {
                    for (id, cfg) in map {
                        let command = cfg.get("command").and_then(|v| v.as_str()).map(|s| s.to_string());
                        let url = cfg.get("url").and_then(|v| v.as_str()).map(|s| s.to_string());
                        let transport = cfg
                            .get("transport")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| if command.is_some() { "stdio".to_string() } else { "http".to_string() });
                        let args = cfg.get("args").and_then(|v| v.as_array()).map(|arr| {
                            arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()
                        });
                        servers.push(DiscoveredMcpServer {
                            id: id.clone(),
                            transport,
                            command,
                            args,
                            url,
                            tools: Vec::new(),
                        });
                    }
                }
            }
        }
    }
    if let Some(raw_json) = opts.and_then(|o| o.mcp_servers_json.as_deref()) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json) {
            if let Some(arr) = val.as_array() {
                for item in arr {
                    let id = item
                        .get("id")
                        .or_else(|| item.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if id.is_empty() {
                        continue;
                    }
                    let command = item.get("command").and_then(|v| v.as_str()).map(|s| s.to_string());
                    let url = item.get("url").and_then(|v| v.as_str()).map(|s| s.to_string());
                    let transport = item
                        .get("transport")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| if command.is_some() { "stdio".to_string() } else { "http".to_string() });
                    let args = item.get("args").and_then(|v| v.as_array()).map(|a| {
                        a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()
                    });
                    let tools = item
                        .get("tools")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| {
                                    x.get("name")
                                        .and_then(|n| n.as_str())
                                        .or_else(|| x.as_str())
                                        .map(|s| s.to_string())
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if !servers.iter().any(|s| s.id == id) {
                        servers.push(DiscoveredMcpServer {
                            id,
                            transport,
                            command,
                            args,
                            url,
                            tools,
                        });
                    }
                }
            }
        }
    }
    servers
}

async fn execute_async_agent_tool(
    roots: &[PathBuf],
    writable_roots: &[PathBuf],
    opts: Option<&StreamOptions>,
    fn_name: &str,
    args_val: &serde_json::Value,
    on_activity: &mut impl FnMut(&str),
) -> String {
    execute_async_agent_tool_with_edit_proof(roots, writable_roots, opts, fn_name, args_val, on_activity, None).await
}

async fn execute_async_agent_tool_with_edit_proof(
    roots: &[PathBuf],
    writable_roots: &[PathBuf],
    opts: Option<&StreamOptions>,
    fn_name: &str,
    args_val: &serde_json::Value,
    on_activity: &mut impl FnMut(&str),
    edit_proof: Option<&mut SourceEditProof>,
) -> String {
    if fn_name == "web_search" && opts.is_none() {
        return "当前为只读上下文，未授权执行外部网络搜索 (web_search)。".to_string();
    }
    if matches!(fn_name, "browser_fetch" | "memory_write") {
        let kind = if fn_name == "memory_write" { ToolActionKind::FileEdit } else { ToolActionKind::Command };
        let details = args_val.to_string();
        if let Err(e) = maybe_authorize_write_tool(opts, fn_name, kind, &details,
            format!("{}: {fn_name}", if kind == ToolActionKind::FileEdit { "写入项目记忆" } else { "访问外部网络" }),
            details.clone(), writable_roots.first().map(|p|p.display().to_string()), on_activity).await {
            return e;
        }
    }
    match fn_name {
        "web_search" => {
            let query = args_val.get("query").and_then(|v| v.as_str()).unwrap_or("").trim();
            let max_results = args_val
                .get("max_results")
                .and_then(|v| v.as_u64())
                .unwrap_or(5) as usize;
            on_activity(&format!("web_search: {query}"));
            tool_web_search(query, max_results).await
        }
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
        "load_skill" => {
            let slug = args_val.get("slug").and_then(|v| v.as_str()).unwrap_or("").trim();
            let resource_path = args_val.get("resource_path").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
            on_activity(&format!("load_skill: {slug}"));
            match load_runtime_skill(roots.first().map(|p| p.as_path()), slug, resource_path) {
                Ok(loaded) => serde_json::json!({
                    "slug": loaded.meta.slug,
                    "name": loaded.meta.name,
                    "source": loaded.meta.source,
                    "resourcePath": loaded.resource_path,
                    "availableResources": loaded.available_resources,
                    "content": loaded.content
                }).to_string(),
                Err(err) => format!("load_skill 失败: {err}"),
            }
        }
        "search_mcp_tools" => {
            let query = args_val.get("query").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
            on_activity(&format!("search_mcp_tools: {}", if query.is_empty() { "*" } else { &query }));
            let servers = discover_mcp_servers(roots, opts);
            let matched: Vec<serde_json::Value> = servers
                .into_iter()
                .filter(|s| {
                    query.is_empty()
                        || s.id.to_ascii_lowercase().contains(&query)
                        || s.tools.iter().any(|t| t.to_ascii_lowercase().contains(&query))
                })
                .map(|s| serde_json::json!({
                    "serverId": s.id,
                    "transport": s.transport,
                    "command": s.command,
                    "url": s.url,
                    "tools": s.tools
                }))
                .collect();
            serde_json::json!({ "count": matched.len(), "servers": matched }).to_string()
        }
        "memory_read" => {
            let Some(proj) = roots.first() else {
                return "memory_read 失败：未绑定项目目录".to_string();
            };
            let topic = args_val.get("topic").and_then(|v| v.as_str());
            on_activity(&format!("memory_read: {}", topic.unwrap_or("MEMORY.md")));
            tool_memory_read(proj, topic).unwrap_or_else(|e| format!("memory_read 失败: {e}"))
        }
        "memory_write" => {
            let Some(proj) = writable_roots.first() else {
                return "memory_write 失败：未绑定项目目录".to_string();
            };
            let topic = args_val.get("topic").and_then(|v| v.as_str()).unwrap_or("").trim();
            let content = args_val.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let summary = args_val.get("summary").and_then(|v| v.as_str());
            on_activity(&format!("memory_write: {topic}"));
            tool_memory_write(proj, topic, content, summary).unwrap_or_else(|e| format!("memory_write 失败: {e}"))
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
            let server_id = args_val
                .get("server_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let mut command = args_val
                .get("command")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut url = args_val
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut args = args_val
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                });
            let mut transport = args_val
                .get("transport")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            if command.is_none() && url.is_none() {
                let discovered = discover_mcp_servers(roots, opts);
                let matched = if let Some(sid) = server_id {
                    discovered.into_iter().find(|s| s.id.eq_ignore_ascii_case(sid))
                } else {
                    discovered.into_iter().find(|s| s.tools.iter().any(|t| t == &tool_name))
                };
                if let Some(srv) = matched {
                    transport = Some(srv.transport);
                    command = srv.command;
                    args = srv.args;
                    url = srv.url;
                }
            }
            let transport = transport.unwrap_or_else(|| {
                if command.is_some() {
                    "stdio".to_string()
                } else {
                    "http".to_string()
                }
            });
            let arguments_json = args_val
                .get("arguments_json")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let details = serde_json::json!({
                "transport":transport,"command":command,"args":args,"url":url,
                "tool":tool_name,"arguments":arguments_json,
            }).to_string();
            if let Err(e)=maybe_authorize_write_tool(opts,fn_name,ToolActionKind::Command,&details,
                format!("运行外部 MCP 工具: {tool_name}"), details.clone(),None,on_activity).await {
                return e;
            }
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
        "mcp_list_resources" | "mcp_read_resource" | "mcp_list_prompts" | "mcp_get_prompt" => {
            let server_id = args_val
                .get("server_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let mut command = args_val
                .get("command")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut url = args_val
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut args = args_val
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                });
            let mut transport = args_val
                .get("transport")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            if command.is_none() && url.is_none() {
                let discovered = discover_mcp_servers(roots, opts);
                let matched = if let Some(sid) = server_id {
                    discovered.into_iter().find(|s| s.id.eq_ignore_ascii_case(sid))
                } else {
                    discovered.into_iter().next()
                };
                if let Some(srv) = matched {
                    transport = Some(srv.transport);
                    command = srv.command;
                    args = srv.args;
                    url = srv.url;
                }
            }
            let transport = transport.unwrap_or_else(|| {
                if command.is_some() {
                    "stdio".to_string()
                } else {
                    "http".to_string()
                }
            });
            let args_vec = args.unwrap_or_default();
            let env_map = HashMap::new();
            let details = serde_json::json!({
                "tool": fn_name,
                "server_id": server_id,
                "transport": transport,
                "command": command,
                "url": url,
            })
            .to_string();
            if let Err(e) = maybe_authorize_write_tool(
                opts,
                fn_name,
                ToolActionKind::Command,
                &details,
                format!("调用外部 MCP 能力: {fn_name}"),
                details.clone(),
                None,
                on_activity,
            )
            .await
            {
                return e;
            }
            on_activity(&format!("{fn_name}: {}", server_id.unwrap_or(&transport)));
            match fn_name {
                "mcp_list_resources" => match mcp_list_resources_rpc(
                    &transport,
                    server_id,
                    command.as_deref(),
                    &args_vec,
                    url.as_deref(),
                    &env_map,
                )
                .await
                {
                    Ok(list) => serde_json::to_string_pretty(&list).unwrap_or_else(|_| "[]".into()),
                    Err(err) => format!("mcp_list_resources 执行失败: {err}"),
                },
                "mcp_read_resource" => {
                    let uri = args_val.get("uri").and_then(|v| v.as_str()).unwrap_or("").trim();
                    match mcp_read_resource_rpc(
                        &transport,
                        server_id,
                        command.as_deref(),
                        &args_vec,
                        url.as_deref(),
                        &env_map,
                        uri,
                    )
                    .await
                    {
                        Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".into()),
                        Err(err) => format!("mcp_read_resource 执行失败: {err}"),
                    }
                }
                "mcp_list_prompts" => match mcp_list_prompts_rpc(
                    &transport,
                    server_id,
                    command.as_deref(),
                    &args_vec,
                    url.as_deref(),
                    &env_map,
                )
                .await
                {
                    Ok(list) => serde_json::to_string_pretty(&list).unwrap_or_else(|_| "[]".into()),
                    Err(err) => format!("mcp_list_prompts 执行失败: {err}"),
                },
                "mcp_get_prompt" => {
                    let name = args_val.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                    let arguments_json = args_val.get("arguments_json").and_then(|v| v.as_str());
                    match mcp_get_prompt_rpc(
                        &transport,
                        server_id,
                        command.as_deref(),
                        &args_vec,
                        url.as_deref(),
                        &env_map,
                        name,
                        arguments_json,
                    )
                    .await
                    {
                        Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".into()),
                        Err(err) => format!("mcp_get_prompt 执行失败: {err}"),
                    }
                }
                _ => unreachable!(),
            }
        }
        "bg_start" => {
            let cmd_str = args_val
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let cwd = args_val
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let label = args_val
                .get("label")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if cmd_str.is_empty() {
                return "bg_start 失败：command 参数不能为空".to_string();
            }
            if let Err(e) = maybe_authorize_write_tool(
                opts,
                "bg_start",
                ToolActionKind::Command,
                cmd_str,
                format!("启动后台进程: {cmd_str}"),
                cmd_str.to_string(),
                None,
                on_activity,
            )
            .await
            {
                return e;
            }
            on_activity(&format!("bg_start: {cmd_str}"));
            match global_bg_manager()
                .bg_start(writable_roots, cmd_str, cwd, label)
                .await
            {
                Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".into()),
                Err(err) => format!("bg_start 执行失败: {err}"),
            }
        }
        "bg_status" => {
            if !opts.map(|o| o.allow_workspace_write).unwrap_or(false) {
                return "当前会话为只读模式，未启用 bg_status 后台进程工具。".to_string();
            }
            let task_id = args_val
                .get("task_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let tail_lines = args_val
                .get("tail_lines")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            on_activity(&format!("bg_status: {task_id}"));
            match global_bg_manager()
                .bg_status(task_id, tail_lines, roots.first().map(|p| p.as_path()))
                .await
            {
                Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".into()),
                Err(err) => format!("bg_status 执行失败: {err}"),
            }
        }
        "bg_send_input" => {
            let task_id = args_val
                .get("task_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let input = args_val
                .get("input")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let append_newline = args_val
                .get("append_newline")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let preview = format!("bg_send_input({task_id}): {}", input.chars().take(120).collect::<String>());
            if let Err(e) = maybe_authorize_write_tool(
                opts,
                "bg_send_input",
                ToolActionKind::Command,
                &preview,
                format!("向后台进程 {task_id} 写入标准输入"),
                preview.clone(),
                None,
                on_activity,
            )
            .await
            {
                return e;
            }
            on_activity(&format!("bg_send_input: {task_id}"));
            match global_bg_manager()
                .bg_send_input(task_id, input, append_newline, roots.first().map(|p| p.as_path()))
                .await
            {
                Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".into()),
                Err(err) => format!("bg_send_input 执行失败: {err}"),
            }
        }
        "bg_kill" => {
            let task_id = args_val
                .get("task_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if let Err(e) = maybe_authorize_write_tool(
                opts,
                "bg_kill",
                ToolActionKind::Command,
                task_id,
                format!("终止后台进程: {task_id}"),
                task_id.to_string(),
                None,
                on_activity,
            )
            .await
            {
                return e;
            }
            on_activity(&format!("bg_kill: {task_id}"));
            match global_bg_manager().bg_kill(task_id).await {
                Ok(res) => serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".into()),
                Err(err) => format!("bg_kill 执行失败: {err}"),
            }
        }
        "run_workspace_command" => {
            let cmd_str = args_val
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let cwd = args_val
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let timeout_secs = args_val.get("timeout_seconds").and_then(|v| v.as_u64());
            if cmd_str.is_empty() {
                return "run_workspace_command 失败：command 参数不能为空".to_string();
            }
            let cwd_path=match crate::ai_core::workspace_tools::resolve_command_cwd(writable_roots,cwd) {
                Ok(p)=>p, Err(e)=>return e,
            };
            let summary = "执行本机命令（可访问项目外文件和网络，输出会返回模型）".to_string();
            let detail = format!("command: {cmd_str}\ncwd: {}", cwd.unwrap_or("."));
            if let Err(err) = maybe_authorize_write_tool(
                opts,
                "run_workspace_command",
                ToolActionKind::Command,
                cmd_str,
                summary,
                detail,
                Some(cwd_path.display().to_string()),
                on_activity,
            )
            .await
            {
                return err;
            }
            on_activity(&format!("Exec: {cmd_str}"));
            tool_run_workspace_command(writable_roots, cmd_str, cwd, timeout_secs).await
        }
        "patch_file" => {
            let path = args_val.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let old_text = args_val.get("old_text").and_then(|v| v.as_str()).unwrap_or("");
            let new_text = args_val.get("new_text").and_then(|v| v.as_str()).unwrap_or("");
            let replace_all = args_val.get("replace_all").and_then(|v| v.as_bool()).unwrap_or(false);
            let summary = format!("修改文件: {path}");
            let detail = format!("path: {path}\nreplace_all: {replace_all}\n--- old ---\n{}\n+++ new +++\n{}",
                old_text, new_text
            );
            if let Err(err) = maybe_authorize_write_tool(
                opts,
                "patch_file",
                ToolActionKind::FileEdit,
                path,
                summary,
                detail,
                writable_roots.first().map(|p| p.display().to_string()),
                on_activity,
            )
            .await
            {
                return err;
            }
            let task = opts.and_then(|o| o.task_repo.as_ref());
            if let Some(scope) = task {
                if let Err(e) = scope.verify().await { return e; }
                if let Err(e) = task_patch_ok(Path::new(scope.root()), path) { return e; }
            } else if let Some(proj) = writable_roots.first() {
                let pre = run_lifecycle_hooks(proj, "PreToolUse", "patch_file", Some(path), None, opts).await;
                if let Some(blk) = pre.iter().find(|o| o.blocked) {
                    return format!("PreToolUse Hook 拦截 patch_file: {}", blk.output);
                }
            }
            on_activity(&format!("patch_file: {path}"));
            let before = edit_proof.as_ref()
                .and_then(|_| writable_roots.first())
                .and_then(|root| SourceEditProof::read(root, path));
            let mut out = tool_patch_file(writable_roots, path, old_text, new_text, replace_all);
            let edit_ok = out.starts_with("已成功更新 ");
            if let (Some(proof), Some(before), Some(root)) = (edit_proof, before, writable_roots.first()) {
                if edit_ok {
                    proof.record(before, SourceEditProof::read(root, path));
                }
            }
            if task.is_none() && edit_ok && opts.map(|o| o.allow_workspace_write).unwrap_or(false) {
                if let Some(proj) = writable_roots.first() {
                    let post = run_lifecycle_hooks(
                        proj,
                        "PostToolUse",
                        "patch_file",
                        Some(path),
                        opts.and_then(|o| o.post_edit_hook.as_deref()),
                        opts,
                    )
                    .await;
                    for h in post {
                        out.push_str(&format!("\n\n[PostToolUse Hook: {} | exit={}]\n{}", h.command, h.exit_code, h.output));
                    }
                }
            }
            out
        }
        "write_file" => {
            let path = args_val.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            let content = args_val.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let summary = format!("写入文件: {path} ({} 字节)", content.len());
            let detail = format!("path: {path}\nsize: {} bytes\npreview:\n{}",
                content.len(),
                content
            );
            if let Err(err) = maybe_authorize_write_tool(
                opts,
                "write_file",
                ToolActionKind::FileEdit,
                path,
                summary,
                detail,
                writable_roots.first().map(|p| p.display().to_string()),
                on_activity,
            )
            .await
            {
                return err;
            }
            if let Some(proj) = writable_roots.first() {
                let pre = run_lifecycle_hooks(proj, "PreToolUse", "write_file", Some(path), None, opts).await;
                if let Some(blk) = pre.iter().find(|o| o.blocked) {
                    return format!("PreToolUse Hook 拦截 write_file: {}", blk.output);
                }
            }
            on_activity(&format!("write_file: {path}"));
            let mut out = tool_write_file(writable_roots, path, content);
            let edit_ok = out.starts_with("已写入 ");
            if edit_ok && opts.map(|o| o.allow_workspace_write).unwrap_or(false) {
                if let Some(proj) = writable_roots.first() {
                    let post = run_lifecycle_hooks(
                        proj,
                        "PostToolUse",
                        "write_file",
                        Some(path),
                        opts.and_then(|o| o.post_edit_hook.as_deref()),
                        opts,
                    )
                    .await;
                    for h in post {
                        out.push_str(&format!("\n\n[PostToolUse Hook: {} | exit={}]\n{}", h.command, h.exit_code, h.output));
                    }
                }
            }
            out
        }
        _ => execute_readonly_workspace_tool(opts.is_some_and(|o| o.task_repo.is_some()), roots, fn_name, args_val, on_activity),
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
        "tools": tools_schema,
        "tool_choice": "auto",
        "stream": true,
        "stream_options": { "include_usage": true }
    });
    apply_openai_model_options(&mut payload, model_name, opts);

    let send_once = |body_val: &serde_json::Value| {
        let mut req = client
            .post(format!("{base}/chat/completions"))
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream, application/json")
            .json(body_val);
        if !api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {api_key}"));
        }
        req.send()
    };

    let mut resp = tokio::select! {
        _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
        res = send_once(&payload) => res.map_err(|e| format!("请求大模型接口失败: {e}"))?,
    };

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let body_lower = body.to_ascii_lowercase();
        if matches!(status.as_u16(), 400 | 422)
            && (body_lower.contains("stream_options") || body_lower.contains("prompt_cache_key"))
        {
            if let Some(obj) = payload.as_object_mut() {
                obj.remove("stream_options");
                obj.remove("prompt_cache_key");
            }
            resp = tokio::select! {
                _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
                res = send_once(&payload) => res.map_err(|e| format!("请求大模型接口失败: {e}"))?,
            };
            if !resp.status().is_success() {
                let retry_status = resp.status();
                let retry_body = resp.text().await.unwrap_or_default();
                return Ok(Err((retry_status.as_u16(), retry_body)));
            }
        } else {
            return Ok(Err((status.as_u16(), body)));
        }
    }

    let content_type = resp.headers().get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok()).map(str::to_owned);
    let mut acc = OpenAiSseAccumulator::default();
    let mut byte_stream = resp.bytes_stream();
    let mut line_buf = String::new();
    let mut utf8 = RawUtf8StreamState::default();

    loop {
        let next_chunk = tokio::select! {
            _ = wait_cancelled(cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
            chunk = byte_stream.next() => chunk,
        };
        let Some(chunk_res) = next_chunk else {
            break;
        };
        let chunk = chunk_res.map_err(|e| format!("读取流式响应失败: {e}"))?;
        utf8.push_bytes(&chunk, &mut line_buf, &mut |_| {});

        while let Some(pos) = line_buf.find('\n') {
            let line = line_buf[..pos].to_string();
            line_buf.drain(..=pos);
            acc.feed_line(&line, on_delta);
        }
    }
    utf8.flush_remaining(&mut line_buf, &mut |_| {});
    if !line_buf.trim().is_empty() {
        acc.feed_line(&line_buf, on_delta);
    }

    if let (Some(usage), Some(reporter)) = (acc.usage.clone(), opts.usage_reporter.as_ref()) {
        reporter(usage);
    }
    acc.check_stream_result(content_type.as_deref())?;

    Ok(Ok(acc))
}

async fn run_openai_subagent_task(
    client: reqwest::Client,
    base: String,
    api_key: String,
    model_name: String,
    temperature: f32,
    roots: Vec<PathBuf>,
    role: Option<String>,
    task: String,
    scope: String,
    expected_output: String,
    writable: bool,
    worktree: bool,
    parent_allow_write: bool,
    parent_permission_mode: Option<String>,
    parent_approval_requester: Option<ToolApprovalCallback>,
    parent_approval_state: Option<ToolApprovalState>,
    parent_approval_session_scope: Option<String>,
    mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
) -> Result<String, String> {
    if writable && !worktree {
        return Err("可写子 Agent 必须开启 worktree=true 进行 Git Worktree 隔离，禁止直接修改主工作区".to_string());
    }

    let (sub_roots, sub_writable_roots, sub_exec_opts, tools_schema, role_sys_prompt, worktree_info) =
        if writable && worktree {
            if !parent_allow_write {
                return Err("主会话当前为只读模式，无法启动可写 Git Worktree 子 Agent。".to_string());
            }
            let primary_root = roots
                .first()
                .ok_or_else(|| "未绑定项目根目录，无法创建 Git Worktree".to_string())?;
            let wt = prepare_subagent_worktree(primary_root).await?;
            let wt_str = wt.worktree_path.to_string_lossy().to_string();
            let (_role_name, prompt) = resolve_writable_subagent_prompt(
                Some(&wt.worktree_path),
                role.as_deref(),
                Some(&wt.branch),
            );
            let exec_opts = StreamOptions {
                temperature,
                workspace_dirs: vec![wt_str.clone()],
                writable_dirs: vec![wt_str],
                allow_workspace_write: true,
                permission_mode: parent_permission_mode,
                approval_requester: parent_approval_requester,
                approval_state: parent_approval_state,
                approval_session_scope: parent_approval_session_scope,
                ..Default::default()
            };
            (
                vec![wt.worktree_path.clone()],
                vec![wt.worktree_path.clone()],
                Some(exec_opts),
                openai_workspace_tools_schema(false, true),
                prompt,
                Some(wt),
            )
        } else {
            let (_role_name, prompt) =
                resolve_subagent_role_prompt(roots.first().map(|p| p.as_path()), role.as_deref());
            (
                roots,
                Vec::new(),
                None,
                openai_workspace_tools_schema(false, false),
                prompt,
                None,
            )
        };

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
            "content": role_sys_prompt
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
            let mut out: String = if trimmed.is_empty() {
                "子 Agent 已完成任务，但未返回文本摘要。".to_string()
            } else {
                trimmed.chars().take(4000).collect()
            };
            if let Some(wt) = &worktree_info {
                let summary = collect_worktree_summary(wt).await;
                out.push_str(&format!(
                    "\n\n【Git Worktree 变更摘要】\n{}",
                    serde_json::to_string_pretty(&summary).unwrap_or_default()
                ));
            }
            return Ok(out);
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
            let output = execute_async_agent_tool(
                &sub_roots,
                &sub_writable_roots,
                sub_exec_opts.as_ref(),
                &tc.name,
                &args_val,
                &mut noop_act,
            )
            .await;
            let offloaded = offload_large_output(
                sub_roots.first().map(|p| p.as_path()),
                &tc.name,
                &output,
                None,
            )
            .content;
            conv.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": tc.id,
                "content": offloaded
            }));
        }

        trim_tool_history_in_place(&mut conv);
    }

    let mut out = "子 Agent 达到最大执行轮次，已停止深入，请主模型基于已获取信息继续。".to_string();
    if let Some(wt) = &worktree_info {
        let summary = collect_worktree_summary(wt).await;
        out.push_str(&format!(
            "\n\n【Git Worktree 变更摘要】\n{}",
            serde_json::to_string_pretty(&summary).unwrap_or_default()
        ));
    }
    Ok(out)
}

fn context_for_workspace(roots: &[PathBuf],opts: &StreamOptions) -> Option<String> {
    if opts.volatile_turn_context.is_some() {
        opts.volatile_turn_context.clone()
    } else {
        let primary_root = roots.first().map(|p| p.as_path());
        let skill_catalog = build_runtime_skill_catalog_prompt(&list_runtime_skills(primary_root));
        let mem_idx = primary_root
            .and_then(|p| read_project_memory_index(p).ok())
            .map(|m| m.memory_md)
            .filter(|s| !s.trim().is_empty());
        let mcp_servers = discover_mcp_servers(roots, Some(opts));
        let mcp_summary = if mcp_servers.is_empty() {
            None
        } else {
            Some(
                mcp_servers
                    .iter()
                    .map(|s| format!("- `{}` ({})", s.id, s.transport))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        };
        build_volatile_turn_context(&VolatileTurnContextParams {
            skill_catalog_text: if skill_catalog.is_empty() { None } else { Some(skill_catalog.as_str()) },
            memory_index_text: mem_idx.as_deref(),
            mcp_catalog_text: mcp_summary.as_deref(),
            ..Default::default()
        })
    }
}

async fn continue_tool_answer(
    client: &reqwest::Client, base: &str, api_key: &str, model_name: &str,
    conv: &[serde_json::Value], opts: &StreamOptions,
    cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut impl FnMut(&str), on_activity: &mut impl FnMut(&str), full: &mut String,
) -> Result<bool, String> {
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
    let mut cut_at_length = true;
    for cont_idx in 0..MAX_CONTINUE_ROUNDS {
        on_activity(&format!(
            "continue: 检测到输出受长度限制截断，正在自动续写 ({}/{})...",
            cont_idx + 1,
            MAX_CONTINUE_ROUNDS
        ));
        cont_msgs = build_length_continuation_messages(&cont_msgs, &last_piece);
        let mut delivered = String::new();
        let mut forward = |delta: &str| {
            delivered.push_str(delta);
            on_delta(delta);
        };
        let (piece, next_reason) = match stream_openai_api_once(
            client,
            base,
            api_key,
            model_name,
            &cont_msgs,
            opts,
            false,
            cancel_rx,
            &mut forward,
        )
        .await {
            Ok(response) => response,
            Err(error) if error != STREAM_CANCELLED_ERR => {
                full.push_str(&delivered);
                break;
            },
            Err(error) => return Err(error),
        };
        full.push_str(&piece);
        cut_at_length = remains_length_limited(cut_at_length, next_reason.as_deref(), &piece);
        if next_reason.as_deref() != Some("length") || piece.trim().is_empty() {
            break;
        }
        last_piece = piece;
    }
    Ok(cut_at_length)
}

fn workspace_test_schema() -> serde_json::Value {
    serde_json::json!({
            "type": "function",
            "function": {
                "name": WORKSPACE_TEST_TOOL,
                "description": "Run one fixed test preset in the already mounted primary project. First read project context and explain the intended validation. Each run needs fresh local approval. Only after a confirmed nonzero test exit and a real permitted source patch in this same turn may you request one follow-up with exactly the same preset. Never retry denial, timeout, cancellation, unknown result, or a success; never substitute a shell command. Only actual status and exit receipts are returned, not logs. If after-edit tests did not pass, say the change is not verified.",
                "parameters": {
                    "type": "object", "additionalProperties": false,
                    "properties": {"preset": {"type":"string", "enum":["npm-test","cargo-test","maven-test"]}},
                    "required":["preset"]
                }
            }
        })
}

struct TestCallRecord {
    id: String,
    arguments: String,
    preset: String,
    output: String,
    failed_run: Option<String>,
}

#[derive(Default)]
struct WorkspaceTestLane {
    first: Option<TestCallRecord>,
    second: Option<TestCallRecord>,
    patch: SourceEditProof,
}

async fn run_workspace_test(
    test_runner: Option<&WorkspaceTestCallback>,
    cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    tc: &OpenAiToolCall,
    lane: &mut WorkspaceTestLane,
    has_test_conflict: bool,
    visible_intent: &str,
    on_activity: &mut impl FnMut(&str),
) -> Result<String, String> {
    if tc.id.is_empty() || tc.id.len() > 160
        || !tc.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return Ok("无效的工具调用标识，未运行".into());
    }
    let (Some(run), Some(stop), Ok(spec)) = (test_runner, cancel_rx,
        serde_json::from_str::<WorkspaceTestArgs>(&tc.arguments)) else {
        return Ok("当前任务不支持本机测试，或参数无效。只接受 preset，不能指定路径、命令或参数。".into());
    };
    if !matches!(spec.preset.as_str(), "npm-test" | "cargo-test" | "maven-test") {
        return Ok("无效的本机测试预设，未运行".into());
    }
    for record in [lane.first.as_ref(), lane.second.as_ref()].into_iter().flatten() {
        if record.id == tc.id {
            return Ok(if record.arguments == tc.arguments {
                record.output.clone()
            } else {
                "同一调用标识的内容发生变化，未重新执行".into()
            });
        }
    }
    if lane.second.is_some() {
        return Ok("当前回合已经尝试改后复测，不允许第三次测试".into());
    }
    let phase = if let Some(first) = &lane.first {
        let Some(baseline_run_id) = first.failed_run.as_ref().filter(|_| lane.patch.has_net_change()) else {
            return Ok("当前回合已经提出过一次项目测试。只有该测试真实退出失败、且随后确实修改了源码，才可申请一次复测。测试、构建产物、忽略路径和无法核实的文件不作为复测凭据。".into());
        };
        if first.preset != spec.preset || has_test_conflict {
            return Ok("只能复测原预设，且本回合不能以项目钩子替代或叠加复测。未运行。".into());
        }
        AgentTestPhase::AfterEdit { baseline_run_id: baseline_run_id.clone(), proof: lane.patch.clone() }
    } else {
        AgentTestPhase::Baseline
    };
    let after = phase.is_after_edit();
    if *stop.borrow() { return Err(STREAM_CANCELLED_ERR.into()); }
    if !visible_intent.is_empty() { on_activity(&format!("计划: {visible_intent}")); }
    on_activity(if after { "approval: 等待本机确认改后复测" } else { "approval: 等待本机确认运行项目测试" });
    // The shared runner owns cancellation and final receipts; dropping it here
    // would lose the actual child termination evidence.
    let result = run(tc.id.clone(), phase, spec.preset.clone(), stop.clone()).await;
    if *stop.borrow() { return Err(STREAM_CANCELLED_ERR.into()); }
    let (output, failed_run) = match result {
        Ok(receipt) => {
            let exit = receipt.exit_code.map_or_else(|| "无".into(), |n| n.to_string());
            let label = if after { "改后复测" } else { "测试" };
            on_activity(&format!("测试: {label} · {} · 退出码 {exit} · 任务 {}", receipt.status, receipt.run_id));
            let failed = (!after && receipt.status == "failed" && receipt.exit_code.is_some_and(|n| n != 0))
                .then(|| receipt.run_id.clone());
            (serde_json::to_string(&receipt).map_err(|_| "无法生成测试回执")?, failed)
        }
        Err(_) => {
            on_activity("测试: 未完成（已拒绝或未通过本机检查）");
            ("项目测试没有完成。请查看本机任务提示，不要自动重试。".into(), None)
        }
    };
    let record = TestCallRecord { id: tc.id.clone(), arguments: tc.arguments.clone(), preset: spec.preset,
        output: output.clone(), failed_run };
    if after { lane.second = Some(record); } else { lane.first = Some(record); }
    Ok(output)
}

async fn run_openai_tool_agent<F, A>(
    provider: &RuntimeProvider,
    messages: &[ChatMessage],
    opts: &StreamOptions,
    mut cancel_rx: Option<tokio::sync::watch::Receiver<bool>>,
    on_delta: &mut F,
    on_activity: &mut A,
) -> Result<StreamedReply, String>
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
        if opts.task_repo.is_some() { return Err("任务仓库不再可用，请重新选择".into()); }
        return stream_openai_api(provider, messages, opts, cancel_rx, on_delta).await;
    }

    let mut client_builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(provider.timeout_seconds.max(30)));
    if reqwest::Url::parse(base).ok().and_then(|u| u.host_str().map(str::to_owned)).is_some_and(
        |host| host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
    ) {
        client_builder = client_builder.no_proxy();
    }
    let client = client_builder.build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let writable_roots: Vec<PathBuf> = opts
        .writable_dirs
        .iter()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.is_dir())
        .collect();
    let allow_write_tools = opts.allow_workspace_write && !writable_roots.is_empty();

    let task = opts.task_repo.as_ref();
    if let Some(repo) = task {
        if roots != [PathBuf::from(repo.root())] || roots != writable_roots {
            return Err("任务仓库与工具目录不一致".into());
        }
        repo.verify().await?;
    }
    let auto_volatile_ctx = if task.is_some() { None } else { context_for_workspace(&roots, opts) };
    let mut conv: Vec<serde_json::Value> = build_openai_messages_json_with_cache(
        messages,
        &opts.user_images,
        auto_volatile_ctx.as_deref(),
        Some(model_name),
    );
    let test_runner = opts.workspace_test_runner.as_ref().filter(|_| allow_write_tools && cancel_rx.is_some()
        && opts.permission_mode.as_deref() != Some("plan"));
    let mut tools_schema = openai_workspace_tools_schema(true, allow_write_tools);
    if let Some(tools) = tools_schema.as_array_mut().filter(|_| test_runner.is_some()) {
        let mut schema = workspace_test_schema();
        if task.is_some() {
            schema["function"]["parameters"]["properties"]["preset"]["enum"] = serde_json::json!(["maven-test"]);
            schema["function"]["description"] = serde_json::json!("Request approval for offline Maven test (mvn -o test) at the selected Git root. Run one baseline and, following a failed baseline and a verified source patch, at most one retest.");
        }
        tools.push(schema);
    }
    if let Some(tools) = tools_schema.as_array_mut().filter(|_| task.is_some()) {
        tools.retain(|tool| task_tool_allowed(
            tool["function"]["name"].as_str().unwrap_or(""), allow_write_tools, test_runner.is_some()));
    }
    let mut workspace_tests = WorkspaceTestLane::default();
    let mut loop_breaker = ToolLoopBreaker::default();
    let mut did_write_edit = false;
    let mut verify_repair_rounds: usize = 0;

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
                if task.is_none() && round == 0 && (status_code == 400 || status_code == 422) {
                    on_activity("当前 API 不支持 Function Calling，切换为目录摘要流式分析...");
                    let mut fallback_msgs = messages.to_vec();
                    let tree = tool_list_dir(&roots, ".", 3, false);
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
            let mut cut_at_length = finish_reason.as_deref() == Some("length");
            if cut_at_length && !full.trim().is_empty() {
                cut_at_length = continue_tool_answer(&client, base, api_key, model_name, &conv, opts,
                    &mut cancel_rx, on_delta, on_activity, &mut full).await?;
            }
            // A native test is never quietly replaced by an automatic shell hook.
            if task.is_none() && workspace_tests.first.is_none() && did_write_edit && verify_repair_rounds < MAX_VERIFY_REPAIR_ROUNDS {
                if let Some(proj) = writable_roots.first() {
                    did_write_edit = false;
                    let stop_outcomes = tokio::select! {
                        biased;
                        _ = wait_cancelled(&mut cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
                        results = run_lifecycle_hooks(proj, "Stop", "stop", None, None, Some(opts)) => results,
                    };
                    let failed: Vec<String> = stop_outcomes
                        .iter()
                        .filter(|o| !o.ok)
                        .map(|o| format!("命令 `{}` 失败 (exit={}):\n{}", o.command, o.exit_code, o.output))
                        .collect();
                    if !failed.is_empty() {
                        verify_repair_rounds += 1;
                        on_activity(&format!(
                            "verify: Stop 验证 Hook 未通过，触发自动修复 ({verify_repair_rounds}/{MAX_VERIFY_REPAIR_ROUNDS})..."
                        ));
                        conv.push(serde_json::json!({ "role": "assistant", "content": full }));
                        conv.push(serde_json::json!({
                            "role": "user",
                            "content": format!(
                                "【自动验证门禁未通过（第 {verify_repair_rounds}/{MAX_VERIFY_REPAIR_ROUNDS} 轮修复）】\n{}\n请直接定位根因并修复，然后给出最终结果。",
                                failed.join("\n\n")
                            )
                        }));
                        continue;
                    }
                }
            }
            return Ok(StreamedReply::from_stream(full.trim().to_string(), cut_at_length));
        }

        let visible_intent: String = if test_runner.is_some() && tool_calls.iter().any(|tc| tc.name == WORKSPACE_TEST_TOOL) {
            content.lines().next().unwrap_or_default().trim().chars()
                .filter(|ch| !ch.is_control()).take(240).collect()
        } else {
            String::new()
        };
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
            if let Some(repo) = task {
                repo.verify().await?;
                let name = tc.name.as_str();
                if !task_tool_allowed(name, allow_write_tools, test_runner.is_some()) {
                    tool_outputs[idx] = (tc.id.clone(), "所选仓库任务未开放此工具".into());
                    continue;
                }
                let key = if matches!(name, "find_files" | "search_code") { "dir" } else { "path" };
                let path = args_val.get(key).and_then(|v| v.as_str()).unwrap_or(".");
                if name != WORKSPACE_TEST_TOOL && !task_path_ok(&roots[0], path) {
                    tool_outputs[idx] = (tc.id.clone(), "拒绝访问所选任务仓库以外、链接或嵌套仓库的路径".into());
                    continue;
                }
                if name == "patch_file" {
                    if let Err(reason) = task_patch_ok(&roots[0], path) {
                        tool_outputs[idx] = (tc.id.clone(), reason);
                        continue;
                    }
                }
            }
            if tc.name == "delegate_subagent" {
                let task = args_val
                    .get("task")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let role = args_val
                    .get("role")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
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
                let writable = args_val
                    .get("writable")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let worktree = args_val
                    .get("worktree")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let label: String = if scope.is_empty() {
                    task.chars().take(48).collect()
                } else {
                    format!("{} ({scope})", task.chars().take(32).collect::<String>())
                };
                on_activity(&format!("subagent: {label}"));
                subagent_tasks.push((idx, tc.id.clone(), label, role, task, scope, expected_output, writable, worktree));

            } else if tc.name == WORKSPACE_TEST_TOOL {
                if task.is_some() && args_val["preset"].as_str() != Some("maven-test") {
                    tool_outputs[idx] = (tc.id.clone(), "单仓模式目前仅支持 Maven Java 测试".into());
                    continue;
                }
                let has_test_conflict = workspace_tests.first.is_some() &&
                    (opts.post_edit_hook.as_deref().is_some_and(|v| !v.trim().is_empty()) ||
                        writable_roots.first().is_some_and(|root| {
                            let hooks = load_project_hooks(root);
                            !hooks.pre_tool_use.is_empty() || !hooks.post_tool_use.is_empty() || !hooks.stop.is_empty()
                        }));
                let output = run_workspace_test(
                    test_runner, cancel_rx.clone(), tc, &mut workspace_tests, has_test_conflict,
                    &visible_intent, on_activity,
                ).await?;
                tool_outputs[idx] = (tc.id.clone(), output);
            } else if tc.name == "run_workspace_command" && workspace_tests.first.is_some() {
                tool_outputs[idx] = (tc.id.clone(), "当前回合已尝试项目测试，不能再通过终端重复尝试；请总结现有结果。".into());
            } else if matches!(tc.name.as_str(), "write_file" | "patch_file") && workspace_tests.second.is_some() {
                tool_outputs[idx] = (tc.id.clone(), "该回合已经复测过。请结束本回合，再确认后续修改，以免改变已验证的文件。".into());
            } else {
                let observe_edit = tc.name == "patch_file" &&
                    workspace_tests.first.as_ref().is_some_and(|record| record.failed_run.is_some());
                let output = match loop_breaker.record_and_check(&tc.name, &tc.arguments) {
                    Ok(()) => tokio::select! {
                        biased;
                        _ = wait_cancelled(&mut cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
                        out = execute_async_agent_tool_with_edit_proof(
                            &roots, &writable_roots, Some(opts), &tc.name, &args_val,
                            on_activity, observe_edit.then_some(&mut workspace_tests.patch),
                        ) => out,
                    },
                    Err(break_msg) => break_msg,
                };
                if matches!(tc.name.as_str(), "write_file" | "patch_file")
                    && (output.starts_with("已成功更新 ") || output.starts_with("已写入 ")) {
                    did_write_edit = true;
                    on_activity(&format!("Edit: {}", output.lines().next().unwrap_or_default()));
                }
                if tc.name == "run_workspace_command" {
                    on_activity(&format!("Console: {output}"));
                }
                tool_outputs[idx] = (tc.id.clone(), output);
            }
        }

        if !subagent_tasks.is_empty() {
            let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_SUBAGENTS));
            let child_cancel = cancel_rx.clone();
            let futs = subagent_tasks.into_iter().map(|(idx, tc_id, label, role, task, scope, expected, writable, worktree)| {
                let sem = std::sync::Arc::clone(&sem);
                let client = client.clone();
                let base = base.to_string();
                let api_key = api_key.to_string();
                let model_name = model_name.to_string();
                let roots = roots.clone();
                let cancel_rx = child_cancel.clone();
                let temperature = opts.temperature;
                let parent_permission_mode = opts.permission_mode.clone();
                let parent_approval_requester = opts.approval_requester.clone();
                let parent_approval_state = opts.approval_state.clone();
                let parent_approval_session_scope = opts.approval_session_scope.clone();
                async move {
                    let _permit = sem.acquire().await.map_err(|e| format!("并发信号量异常: {e}"))?;
                    let res = run_openai_subagent_task(
                        client,
                        base,
                        api_key,
                        model_name,
                        temperature,
                        roots,
                        role,
                        task,
                        scope,
                        expected,
                        writable,
                        worktree,
                        allow_write_tools,
                        parent_permission_mode,
                        parent_approval_requester,
                        parent_approval_state,
                        parent_approval_session_scope,
                        cancel_rx,
                    )
                    .await;
                    Ok::<_, String>((idx, tc_id, label, res))
                }
            });

            let results = tokio::select! {
                biased;
                _ = wait_cancelled(&mut cancel_rx) => return Err(STREAM_CANCELLED_ERR.to_string()),
                results = futures_util::future::join_all(futs) => results,
            };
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

        for (idx, (tc_id, output)) in tool_outputs.into_iter().enumerate() {
            let tool_name = tool_calls
                .get(idx)
                .map(|tc| tc.name.as_str())
                .unwrap_or("tool");
            let offloaded = offload_large_output(
                roots.first().map(|p| p.as_path()),
                tool_name,
                &output,
                None,
            )
            .content;
            conv.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": tc_id,
                "content": offloaded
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

    let valid_dirs_for_pool: Vec<String> = opts
        .workspace_dirs
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .collect();

    // AC-1: Use persistent local CLI session pool for Claude Code & Codex when a session key is present
    if matches!(provider.provider_type.as_str(), "claude_code" | "codex") {
        if let Some(session_key) = opts
            .prompt_cache_key
            .as_deref()
            .or(opts.approval_session_scope.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let sig = crate::ai_core::cli_session_pool::CliSessionSignature {
                provider_id: provider.id,
                provider_type: provider.provider_type.clone(),
                executable: resolved.clone(),
                model_name: model.to_string(),
                working_dir: provider.working_dir.trim().to_string(),
                workspace_dirs: valid_dirs_for_pool.clone(),
                permission_mode: opts
                    .permission_mode
                    .clone()
                    .unwrap_or_else(|| "ask".to_string()),
                allow_workspace_write: opts.allow_workspace_write,
                read_only_tools: opts.read_only_tools,
                cli_args: provider.cli_args.trim().to_string(),
            };
            let turn_prompt = messages
                .iter()
                .rev()
                .find(|m| m.role == "user")
                .map(|m| m.content.as_str())
                .unwrap_or(prompt.as_str());
            let pool = crate::ai_core::cli_session_pool::CliSessionPool::global();
            let res = if provider.provider_type == "claude_code" {
                pool.run_claude_turn(
                    session_key,
                    sig,
                    turn_prompt,
                    &extra,
                    provider.timeout_seconds,
                    cancel_rx,
                    on_delta,
                    on_activity,
                )
                .await
            } else {
                pool.run_codex_turn(
                    session_key,
                    sig,
                    turn_prompt,
                    &extra,
                    provider.timeout_seconds,
                    cancel_rx,
                    on_delta,
                    on_activity,
                )
                .await
            };
            return res.map(|r| {
                if r.resumed_after_crash {
                    on_activity(&format!(
                        "status: 已自动续接会话 (pid={:?}, sid={:?})",
                        r.pid, r.remote_session_id
                    ));
                } else if r.reused_process {
                    on_activity(&format!(
                        "status: 常驻会话响应完成 (pid={:?}, sid={:?})",
                        r.pid, r.remote_session_id
                    ));
                }
                r.text
            });
        }
    }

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
            if opts.allow_workspace_write && !valid_dirs.is_empty() {
                if !has_cli_flag(&extra, "--tools") {
                    args.push("--tools".to_string());
                    args.push("Read,Glob,Grep,Edit,Write,Bash".to_string());
                }
                if !has_cli_flag(&extra, "--permission-mode") {
                    match opts.permission_mode.as_deref().unwrap_or("ask") {
                        "bypass" => {
                            args.push("--permission-mode".to_string());
                            args.push("bypassPermissions".to_string());
                        }
                        "ask" | "accept_edits" => {
                            args.push("--permission-mode".to_string());
                            args.push("acceptEdits".to_string());
                        }
                        _ => {}
                    }
                }
                if !has_cli_flag(&extra, "--add-dir") {
                    for d in &valid_dirs {
                        args.push("--add-dir".to_string());
                        args.push(d.clone());
                    }
                }
            } else if opts.read_only_tools && !valid_dirs.is_empty() {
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
            if opts.allow_workspace_write && !valid_dirs.is_empty() {
                if !has_cli_flag(&extra, "--sandbox") {
                    args.push("--sandbox".to_string());
                    let sandbox = if opts.permission_mode.as_deref() == Some("bypass") {
                        "danger-full-access"
                    } else {
                        "workspace-write"
                    };
                    args.push(sandbox.to_string());
                }
                if !has_cli_flag(&extra, "-C") && !has_cli_flag(&extra, "--cd") {
                    args.push("-C".to_string());
                    args.push(valid_dirs[0].clone());
                }
            } else if opts.read_only_tools && !valid_dirs.is_empty() {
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
    let idle_dur = Duration::from_secs(provider.timeout_seconds.max(60));
    let max_total_dur = Duration::from_secs(provider.timeout_seconds.saturating_mul(6).clamp(900, 3600));
    let total_deadline = tokio::time::Instant::now() + max_total_dur;
    let mut claude_state = ClaudeStreamState::default();
    let mut codex_state = CodexStreamState::default();
    let mut raw_state = RawUtf8StreamState::default();
    let mut was_cancelled = false;
    let mut timed_out_reason: Option<String> = None;

    match stream_mode {
        CliStreamMode::ClaudeStreamJson | CliStreamMode::CodexJsonl => {
            let mut reader = BufReader::new(stdout).lines();
            loop {
                let remaining_total = total_deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining_total.is_zero() {
                    timed_out_reason = Some(format!(
                        "本地 AI 总耗时超过上限（{} 秒）",
                        max_total_dur.as_secs()
                    ));
                    break;
                }
                let step_timeout = idle_dur.min(remaining_total);
                let next_line = tokio::select! {
                    _ = wait_cancelled(&mut cancel_rx) => {
                        was_cancelled = true;
                        break;
                    }
                    res = tokio::time::timeout(step_timeout, reader.next_line()) => res,
                };
                match next_line {
                    Err(_) => {
                        timed_out_reason = Some(format!(
                            "本地 AI 超过 {} 秒无任何输出（空闲超时）",
                            idle_dur.as_secs()
                        ));
                        break;
                    }
                    Ok(Ok(Some(line))) => {
                        if stream_mode == CliStreamMode::ClaudeStreamJson {
                            claude_state.handle_line(&line, &mut full, on_delta, on_activity);
                        } else {
                            codex_state.handle_line(&line, &mut full, on_delta, on_activity);
                        }
                    }
                    Ok(Ok(None)) | Ok(Err(_)) => break,
                }
            }
        }
        CliStreamMode::RawText => {
            let mut reader = stdout;
            let mut buf = [0u8; 1024];
            loop {
                let remaining_total = total_deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining_total.is_zero() {
                    timed_out_reason = Some(format!(
                        "本地 AI 总耗时超过上限（{} 秒）",
                        max_total_dur.as_secs()
                    ));
                    break;
                }
                let step_timeout = idle_dur.min(remaining_total);
                let read_n = tokio::select! {
                    _ = wait_cancelled(&mut cancel_rx) => {
                        was_cancelled = true;
                        break;
                    }
                    res = tokio::time::timeout(step_timeout, reader.read(&mut buf)) => res,
                };
                match read_n {
                    Err(_) => {
                        timed_out_reason = Some(format!(
                            "本地 AI 超过 {} 秒无任何输出（空闲超时）",
                            idle_dur.as_secs()
                        ));
                        break;
                    }
                    Ok(Ok(0)) | Ok(Err(_)) => break,
                    Ok(Ok(n)) => raw_state.push_bytes(&buf[..n], &mut full, on_delta),
                }
            }
            if !was_cancelled && timed_out_reason.is_none() {
                raw_state.flush_remaining(&mut full, on_delta);
            }
        }
    }

    let wait_res = if was_cancelled || timed_out_reason.is_some() {
        let _ = child.kill().await;
        Ok(std::process::ExitStatus::default())
    } else {
        match tokio::time::timeout(Duration::from_secs(15), child.wait()).await {
            Ok(res) => res,
            Err(_) => {
                let _ = child.kill().await;
                Ok(std::process::ExitStatus::default())
            }
        }
    };

    let err_output = tokio::time::timeout(Duration::from_millis(500), stderr_task)
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();

    if was_cancelled {
        return Err(STREAM_CANCELLED_ERR.to_string());
    }

    if let Some(reason) = timed_out_reason {
        return Err(reason);
    }

    let structured_error = claude_state
        .error_message
        .or(codex_state.error_message);

    match wait_res {
        Err(e) => Err(format!("等待本地 AI 进程失败: {e}")),
        Ok(status) => {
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
    if provider.provider_type == "codex" {
        let probe = crate::ai_core::codex_app_server::probe_installed(&provider.cli_command).await;
        return ProviderTestResult {
            success: false, // An offline handshake never establishes a model connection.
            elapsed_ms: start.elapsed().as_millis(),
            reply: String::new(),
            message: match probe {
                Ok(info) if info.authorization_required => format!(
                    "Codex App Server {} 协议握手和空线程通过；需要账号授权，尚未接通模型。",
                    info.version
                ),
                Ok(info) => format!(
                    "Codex App Server {} 协议握手和空线程通过；未验证账号及模型连接。",
                    info.version
                ),
                Err(error) => format!("Codex App Server 暂不可用：{error}"),
            },
        };
    }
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
    use crate::ai_core::web_search::parse_ddg_search_results;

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
        let listing = tool_list_dir(&roots, ".", 2, false);
        assert!(listing.contains("src/"));
        assert!(!listing.contains(".env"));
        let code = tool_read_file(&roots, "src/main.rs", 1, 10);
        assert!(code.contains("println!"));
        let hits = tool_search_code(&roots, "println!", ".", false);
        assert!(hits.contains("src/main.rs:2:"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn task_repo_tools_exclude_adjacent_sources_and_ambient_execution() {
        let root = std::env::temp_dir().join(format!("ls-scope-{:x}", rand::random::<u128>()));
        let api = root.join("api");
        let sibling = root.join("ui");
        std::fs::create_dir_all(api.join("src")).unwrap();
        std::fs::create_dir_all(api.join("vendor/repo/.git")).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        std::fs::write(api.join("src/Price.java"), "class Price {}").unwrap();
        std::fs::write(api.join("vendor/repo/Other.java"), "class Other {}").unwrap();
        std::fs::write(sibling.join("Other.java"), "class Other {}").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&sibling, api.join("redirect")).unwrap();
            std::fs::hard_link(sibling.join("Other.java"), api.join("Other.java")).unwrap();
        }
        let api = api.canonicalize().unwrap();
        let dirs = vec![api.clone()];
        assert!(task_path_ok(&api,"src/Price.java"));
        assert!(task_path_ok(&api,"."));
        assert!(!task_path_ok(&api,"../ui/Other.java"));
        assert!(!task_path_ok(&api,sibling.join("Other.java").to_str().unwrap()));
        assert!(!task_path_ok(&api,"vendor/repo/Other.java"));
        assert!(!task_path_ok(&api,"redirect/Other.java"));
        assert!(!task_path_ok(&api,"Other.java"));
        assert_eq!(tool_find_files(&dirs, ".java", ".", true), "src/Price.java");
        assert!(!tool_list_dir(&dirs,".",5,true).contains("Other.java"));
        let hits = tool_search_code(&dirs, "class", ".", true);
        assert!(hits.contains("class Price"));
        assert!(!hits.contains("class Other"));
        for tool in ["run_workspace_command","write_file","delegate_subagent","web_search","memory_read","mcp_call"] {
            assert!(!task_tool_allowed(tool,true,true));
        }
        assert!(!task_tool_allowed("patch_file",false,false));
        assert!(!task_tool_allowed(WORKSPACE_TEST_TOOL,false,false));
        assert!(task_tool_allowed("patch_file",true,true));
        assert!(task_tool_allowed(WORKSPACE_TEST_TOOL,true,true));
        let _ = std::fs::remove_dir_all(root);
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
    fn length_completion_does_not_guess_or_claim_recovery_from_plain_text() {
        assert!(!remains_length_limited(false, None, "finish_reason=length"));
        assert!(remains_length_limited(false, Some("length"), "partial"));
        assert!(!remains_length_limited(true, Some("stop"), "done"));
        assert!(remains_length_limited(true, Some("stop"), ""));
        assert!(remains_length_limited(true, None, "tail without verified stop"));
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
        let with_sub = openai_workspace_tools_schema(true, false);
        let with_arr = with_sub.as_array().unwrap();
        assert!(with_arr.iter().any(|t| t.pointer("/function/name").and_then(|v| v.as_str()) == Some("delegate_subagent")));
        assert!(!with_arr.iter().any(|t| t.pointer("/function/name").and_then(|v| v.as_str()) == Some("run_workspace_command")));

        let with_write = openai_workspace_tools_schema(true, true);
        let write_arr = with_write.as_array().unwrap();
        assert!(write_arr.iter().any(|t| t.pointer("/function/name").and_then(|v| v.as_str()) == Some("run_workspace_command")));
        assert!(write_arr.iter().any(|t| t.pointer("/function/name").and_then(|v| v.as_str()) == Some("patch_file")));
        assert!(write_arr.iter().any(|t| t.pointer("/function/name").and_then(|v| v.as_str()) == Some("write_file")));

        let without_sub = openai_workspace_tools_schema(false, false);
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

    #[test]
    fn parse_ddg_search_results_extracts_titles_urls_and_snippets() {
        let sample = r#"<div class="result"><a class="result__a" href="/l/?uddg=https%3A%2F%2Fdocs.local%2Fguide">Tauri <b>Docs</b></a><a class="result__snippet">Build smaller, faster desktop apps.</a></div>"#;
        let hits = parse_ddg_search_results(sample, 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Tauri Docs");
        assert!(hits[0].url.ends_with("docs.local/guide"));
        assert_eq!(hits[0].snippet, "Build smaller, faster desktop apps.");
    }

    #[test]
    fn openai_sse_accumulator_extracts_usage_tokens() {
        let mut acc = OpenAiSseAccumulator::default();
        let mut noop = |_: &str| {};
        acc.feed_line(
            r#"data: {"choices":[],"usage":{"prompt_tokens":1200,"completion_tokens":340,"total_tokens":1540}}"#,
            &mut noop,
        );
        assert_eq!(
            acc.usage,
            Some(TokenUsage {
                prompt_tokens: 1200,
                completion_tokens: 340,
                total_tokens: 1540,
            })
        );
    }
}

#[cfg(test)]
mod workbench_flow_tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn workspace_length_completion_uses_actual_loopback_sse_and_keeps_the_delivered_text() {
        use tokio::net::TcpListener;

        async fn run(tool_path: bool, responses: Vec<(&'static str, Option<&'static str>, bool)>) -> (StreamedReply, String) {
            let fake = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = fake.local_addr().unwrap();
            let server = tokio::spawn(async move {
                for (body, finish, abort) in responses {
                    let (mut socket, _) = fake.accept().await.unwrap();
                    let mut reader = BufReader::new(&mut socket);
                    let mut line = String::new();
                    reader.read_line(&mut line).await.unwrap();
                    assert!(line.starts_with("POST /v1/chat/completions "));
                    let mut length = 0;
                    loop {
                        line.clear();
                        let n = reader.read_line(&mut line).await.unwrap();
                        assert!(n > 0);
                        if line == "\r\n" { break; }
                        let lower = line.to_ascii_lowercase();
                        assert!(!lower.starts_with("authorization:"));
                        if let Some(value) = lower.strip_prefix("content-length:") {
                            length = value.trim().parse().unwrap();
                        }
                    }
                    reader.read_exact(&mut vec![0; length]).await.unwrap();
                    let event = json!({"choices":[{"index":0, "delta":{"content":body}, "finish_reason":finish}]});
                    let payload = if abort { format!("data: {event}\n\n") }
                        else { format!("data: {event}\n\ndata: [DONE]\n\n") };
                    let declared_len = payload.len() + usize::from(abort) * 100;
                    let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {declared_len}\r\nConnection: close\r\n\r\n{payload}");
                    socket.write_all(response.as_bytes()).await.unwrap();
                    if abort { tokio::time::sleep(Duration::from_millis(60)).await; }
                    socket.shutdown().await.unwrap();
                }
            });
            let provider = RuntimeProvider {
                provider_type: "openai_api".into(),
                base_url: format!("http://{address}/v1"),
                model_name: "loopback-flash-reply".into(),
                api_key: String::new(),
                timeout_seconds: 5,
                id: None,
                name: "loopback test".into(),
                cli_command: String::new(),
                cli_args: String::new(),
                working_dir: String::new(),
            };
            let options = StreamOptions {
                read_only_tools: tool_path,
                workspace_dirs: if tool_path {
                    vec![std::env::current_dir().unwrap().join("icons").display().to_string()]
                } else { vec![] },
                ..Default::default()
            };
            let messages = vec![ChatMessage { role: "user".into(), content: "Give a test answer.".into() }];
            let mut streamed = String::new();
            let reply = tokio::time::timeout(Duration::from_secs(6), stream_workspace_chat(
                &provider, &messages, options, None, |delta| streamed.push_str(delta), |_| {},
            )).await.unwrap().unwrap();
            server.await.unwrap();
            (reply, streamed)
        }

        for tool_path in [false, true] {
            let pieces = vec![("part.", Some("length"), false); MAX_CONTINUE_ROUNDS + 1];
            let (reply, streamed) = run(tool_path, pieces).await;
            assert_eq!(reply.finish_reason, Some(ReplyFinishReason::Length));
            assert_eq!(reply.text, streamed);
            assert_eq!(reply.text, "part.".repeat(MAX_CONTINUE_ROUNDS + 1));
            let (reply, streamed) = run(tool_path, vec![("before-", Some("length"), false), ("done", Some("stop"), false)]).await;
            assert!(reply.finish_reason.is_none());
            assert_eq!(reply.text, streamed);
            assert_eq!(reply.text, "before-done");
            let (reply, streamed) = run(tool_path, vec![("before-", Some("length"), false), ("after", None, true)]).await;
            assert_eq!(reply.finish_reason, Some(ReplyFinishReason::Length));
            assert_eq!(reply.text, streamed);
            assert_eq!(reply.text, "before-after");
        }
    }

    #[tokio::test]
    async fn native_agent_requires_authority_and_reveals_the_actual_diff() {
        let tmp = std::env::temp_dir().join(format!("devnote-task-{}", rand::random::<u64>()));
        std::fs::create_dir(&tmp).unwrap();
        let root=tmp.canonicalize().unwrap();
        let roots = vec![root.clone()];
        let path = root.join("sample.txt");
        assert!(std::process::Command::new("git").args(["init", "--quiet"]).current_dir(&root).status().unwrap().success());
        let mut opts=StreamOptions {
            writable_dirs: vec![root.display().to_string()],
            allow_workspace_write:true,
            permission_mode:Some("ask".into()),
            approval_requester: Some(Arc::new(|_| Box::pin(async { Ok(ToolApprovalDecision::Deny) }))),
            ..Default::default()
        };
        let params=json!({"path":"sample.txt","content":"original"});
        let rejected=execute_async_agent_tool(&roots,&roots,Some(&opts),"write_file",&params,&mut |_|{}).await;
        assert!(rejected.contains("拒绝") && !path.exists());
        assert!(execute_async_agent_tool(&roots,&roots,None,"memory_write",&json!({"topic":"x","content":"skip"}),&mut |_|{}).await.contains("只读"));
        assert!(!root.join(".devnote").exists());
        assert!(execute_async_agent_tool(&roots,&roots,None,"web_search",&json!({"query":"skip"}),&mut |_|{}).await.contains("只读"));
        opts.approval_requester = Some(Arc::new(|req| {
            assert!(!req.detail.is_empty() && req.cwd.is_some());
            Box::pin(async { Ok(ToolApprovalDecision::AllowOnce) })
        }));
        let write=execute_async_agent_tool(&roots,&roots,Some(&opts),"write_file",&params,&mut |_|{}).await;
        assert!(write.starts_with("已写入 "));
        let patch=execute_async_agent_tool(&roots,&roots,Some(&opts),"patch_file",&json!({"path":"sample.txt","old_text":"original","new_text":"validated"}),&mut |_|{}).await;
        assert!(patch.starts_with("已成功更新 "));
        let diff=crate::commands::git_file_diff(root.display().to_string(),Some("sample.txt".into())).await.unwrap();
        assert!(diff.contains("+validated"));
        let output=execute_async_agent_tool(&roots,&roots,Some(&opts),"run_workspace_command",&json!({"command":"git status --short"}),&mut |_|{}).await;
        assert!(output.contains("exit_code: 0") && output.contains("sample.txt"));
        std::fs::remove_dir_all(tmp).unwrap();
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn native_desktop_turn_reads_plans_then_runs_one_approved_real_test() {
        use crate::ai_core::task_core::{init_task_store, TaskEvent, TaskOwner, TaskRuntime};
        use crate::db::DbState;
        use std::sync::Mutex;
        use tokio::net::TcpListener;
        use tokio::sync::watch;

        let root = std::env::temp_dir().join(format!("devnote-native-chat-{}", rand::random::<u64>()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
        }
        let _cleanup = Cleanup(root.clone());
        std::fs::write(root.join("package.json"), r#"{"name":"native-a2-fixture","private":true,"scripts":{"test":"node -e \"console.log('PRIVATE_'+'FIXTURE_STDOUT_4D');console.error('PRIVATE_'+'FIXTURE_STDERR_9E');require('fs').appendFileSync('executions','x');process.exit(17)\""}} "#).unwrap();
        assert!(resolve_executable("npm").is_some(), "fixture requires installed npm");
        let fake = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = fake.local_addr().unwrap();
        let scenario = tokio::spawn(async move {
            let emit_tool = |id: &str, name: &str, args: &str, text: &str| {
                json!({"choices":[{"index":0,"delta":{"content":text,"tool_calls":[
                    {"index":0,"id":id,"type":"function","function":{"name":name,"arguments":args}}
                ]},"finish_reason":"tool_calls"}]})
            };
            let spec = r#"{"preset":"npm-test"}"#;
            for n in 0..7 {
                let (mut socket, _) = fake.accept().await.unwrap();
                let mut lines = BufReader::new(&mut socket);
                let mut line = String::new();
                lines.read_line(&mut line).await.unwrap();
                assert!(line.starts_with("POST /v1/chat/completions "));
                let mut length = None;
                loop {
                    line.clear();
                    lines.read_line(&mut line).await.unwrap();
                    if line == "\r\n" { break; }
                    let lower = line.to_ascii_lowercase();
                    assert!(!lower.starts_with("authorization:"));
                    if let Some(number) = lower.strip_prefix("content-length:") {
                        length = Some(number.trim().parse::<usize>().unwrap());
                    }
                }
                let mut bytes = vec![0; length.unwrap()];
                lines.read_exact(&mut bytes).await.unwrap();
                let req: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert!(req["tools"].as_array().unwrap().iter().any(|t| t["function"]["name"]==WORKSPACE_TEST_TOOL));
                let thread_json = req["messages"].to_string();
                assert!(!thread_json.contains("PRIVATE_FIXTURE_STDOUT_4D") &&
                        !thread_json.contains("PRIVATE_FIXTURE_STDERR_9E"));
                let last = req["messages"].as_array().unwrap().last().unwrap();
                let last_output = last["content"].as_str().unwrap_or_default();
                let reply = match n {
                    0 => emit_tool("read-01", "read_file", r#"{"path":"package.json"}"#, ""),
                    1 => {
                        assert!(last_output.contains("native-a2-fixture"));
                        emit_tool("bad-test", WORKSPACE_TEST_TOOL,
                            r#"{"preset":"npm-test","cwd":"/tmp/not-mounted"}"#, "")
                    }
                    2 => {
                        assert!(last_output.contains("参数无效"));
                        emit_tool("test-01", WORKSPACE_TEST_TOOL, spec, "我已读到测试脚本，计划先在当前目录执行 npm 测试。")
                    }
                    3 => {
                        let receipt: serde_json::Value = serde_json::from_str(last_output).unwrap();
                        assert_eq!(receipt["exit_code"], 17);
                        assert_eq!(receipt["status"], "failed");
                        assert_eq!(receipt["has_stdout"], true);
                        assert_eq!(receipt["has_stderr"], true);
                        assert!(receipt["run_id"].as_str().is_some_and(|s| s.len() == 32));
                        emit_tool("test-01", WORKSPACE_TEST_TOOL, spec, "")
                    }
                    4 => {
                        assert!(last_output.contains("\"exit_code\":17"));
                        emit_tool("new-test-02", WORKSPACE_TEST_TOOL, spec, "")
                    }
                    5 => {
                        assert!(last_output.contains("已经提出过一次"));
                        emit_tool("legacy-retry", "run_workspace_command", r#"{"command":"npm --offline test"}"#, "")
                    }
                    _ => {
                        assert!(last_output.contains("不能再通过终端"));
                        json!({"choices":[{"index":0,"delta":{"content":"项目测试失败，真实退出码为 17。"},"finish_reason":"stop"}]})
                    }
                };
                let body = format!("data: {reply}\n\ndata: [DONE]\n\n");
                let frame = format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                if let Some(split) = frame.find("计划先").map(|index| index+1) {
                    socket.write_all(&frame.as_bytes()[..split]).await.unwrap();
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    socket.write_all(&frame.as_bytes()[split..]).await.unwrap();
                } else {
                    socket.write_all(frame.as_bytes()).await.unwrap();
                }
            }
        });

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        init_task_store(&conn).unwrap();
        let db = Arc::new(DbState(Mutex::new(conn)));
        let runtime = TaskRuntime::default();
        let events = Arc::new(Mutex::new(Vec::new()));
        let host_db = db.clone();
        let host_runtime = runtime.clone();
        let host_events = events.clone();
        let host_root = root.clone();
        let run: WorkspaceTestCallback = Arc::new(move |tool_call_id, phase, preset, stop| {
            let db = host_db.clone();
            let runtime = host_runtime.clone();
            let events = host_events.clone();
            let root = host_root.clone();
            Box::pin(async move {
                let sink = |event: TaskEvent| events.lock().unwrap().push(serde_json::to_value(event).unwrap());
                crate::commands::project_check::run_agent_workspace_test(
                    &runtime, &db, &root, TaskOwner { thread_id:"thread-fixture".into(),
                        turn_id:"turn-fixture".into(), tool_call_id }, phase, preset, stop, &sink,
                    |action| async move {
                        assert_eq!(action.preset,"npm-test");
                        assert_eq!(action.argv,["--offline","test"]);
                        true
                    }
                ).await
            })
        });
        let dir = root.display().to_string();
        let opts = StreamOptions {
            allow_workspace_write:true, read_only_tools:true, permission_mode:Some("ask".into()),
            workspace_dirs:vec![dir.clone()], writable_dirs:vec![dir],
            workspace_test_runner:Some(run), ..Default::default()
        };
        let provider = RuntimeProvider { id:None, name:"fixture".into(), provider_type:"openai_api".into(),
            base_url:format!("http://{address}/v1"), api_key:String::new(), model_name:"fixture-model".into(),
            cli_command:String::new(), cli_args:String::new(), working_dir:String::new(), timeout_seconds:30 };
        let messages = [ChatMessage {role:"user".into(), content:"读取项目清单并运行本地测试。".into()}];
        let (_tx, rx) = watch::channel(false);
        let mut text = String::new();
        let mut activity = String::new();
        let output = tokio::time::timeout(Duration::from_secs(12), stream_chat_agentic(
            &provider, &messages, opts, Some(rx), |d|text.push_str(d), |item|activity.push_str(item),
        )).await.unwrap().unwrap();
        scenario.await.unwrap();
        assert!(activity.contains("计划先") && output.contains("退出码为 17") && text.contains("退出码为 17"),
            "planned activity received: {}; final answer: {output}", activity.contains("计划先"));
        assert_eq!(std::fs::read_to_string(root.join("executions")).unwrap(), "x");
        let rows = events.lock().unwrap();
        let terminal = rows.last().unwrap();
        assert_eq!(terminal["status"], "failed");
        assert_eq!(terminal["exitCode"], 17);
        for value in [&activity, &text, &output] {
            assert!(!value.contains("PRIVATE_FIXTURE_STDOUT_4D") && !value.contains("PRIVATE_FIXTURE_STDERR_9E"));
        }
        for (stderr, marker) in [(false, "PRIVATE_FIXTURE_STDOUT_4D"), (true, "PRIVATE_FIXTURE_STDERR_9E")] {
            let bytes: Vec<u8> = rows.iter().filter(|event| event["kind"] == "process_output" && event["stderr"] == stderr)
                .flat_map(|event| event["bytes"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u8)).collect();
            assert!(String::from_utf8_lossy(&bytes).contains(marker));
        }
        assert!(rows.iter().any(|e| e["kind"]=="approval_requested"));
        assert_eq!(terminal["owner"]["threadId"],"thread-fixture");
        assert_eq!(terminal["owner"]["turnId"],"turn-fixture");
        assert_eq!(terminal["owner"]["toolCallId"],"test-01");
        let receipt = serde_json::to_value(runtime.receipt(&db,terminal["runId"].as_str().unwrap()).unwrap().unwrap()).unwrap();
        assert_eq!(receipt["owner"], terminal["owner"]);
        assert_eq!(receipt["exitCode"], 17);
        assert!(!receipt.to_string().contains("PRIVATE_FIXTURE_"));
        drop(rows);
        let (_tx, fresh) = watch::channel(false);
        let repeated = crate::commands::project_check::run_agent_workspace_test(
            &TaskRuntime::default(), &db, &root, TaskOwner { thread_id:"thread-fixture".into(),
                turn_id:"turn-fixture".into(), tool_call_id:"after-transport-loss".into() }, AgentTestPhase::Baseline, "npm-test".into(),
            fresh, &|_|panic!("already admitted turn cannot start again"), |_|async{panic!("must not prompt again")},
        ).await;
        assert!(repeated.unwrap_err().contains("未重复执行"));
        assert_eq!(std::fs::read_to_string(root.join("executions")).unwrap(), "x");
    }

}

#[cfg(all(test, unix))]
mod agent_retest_workbench_tests {
    use super::*;
    use crate::ai_core::task_core::{init_task_store, TaskEvent, TaskOwner, TaskRuntime};
    use crate::db::DbState;
    use serde_json::json;
    use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};
    use tokio::{net::TcpListener, sync::watch};

    #[tokio::test]
    async fn replay_reads_failing_fixture_patches_and_retests_once_with_fresh_approval() {
        let root = std::env::temp_dir().join(format!("devnote-retest-{}", rand::random::<u64>()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
        }
        let _cleanup = Cleanup(root.clone());
        let root = root.canonicalize().unwrap();
        std::fs::write(root.join("fare.mjs"), "export function fare(units) { return units * 3; }\n").unwrap();
        std::fs::write(root.join("package.json"), r#"{"name":"retest-fixture","private":true,"type":"module","scripts":{"test":"node test.mjs"}}"#).unwrap();
        std::fs::write(root.join("test.mjs"), r#"
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {fare} from './fare.mjs';
fs.appendFileSync('actual-runs','x');
console.log('PRIVATE_' + 'RETEST_STDOUT_2A');
console.error('PRIVATE_' + 'RETEST_STDERR_1B');
assert.equal(fare(2), 4);
"#).unwrap();

        std::fs::write(root.join("rounding.mjs"), "export const digits = 1;").unwrap();
        let fake = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = fake.local_addr().unwrap();
        let playback = tokio::spawn(async move {
            let call = |id: &str, name: &str, args: serde_json::Value| json!({
                "choices":[{"index":0,"delta":{"content":"","tool_calls":[{"index":0,"id":id,"type":"function",
                    "function":{"name":name,"arguments":args.to_string()}}]},"finish_reason":"tool_calls"}]
            });
            let npm = json!({"preset":"npm-test"});
            let patch = |after: &str| json!({"path":"fare.mjs","old_text":"units * 3","new_text":after});
            let mut before_id = String::new();
            let mut after_id = String::new();
            for n in 0..18 {
                let (mut socket, _) = fake.accept().await.unwrap();
                let mut lines = BufReader::new(&mut socket);
                let mut line = String::new();
                lines.read_line(&mut line).await.unwrap();
                assert!(line.starts_with("POST /v1/chat/completions "));
                let mut len = None;
                loop {
                    line.clear();
                    assert!(lines.read_line(&mut line).await.unwrap() > 0);
                    if line == "\r\n" { break; }
                    let lower = line.to_ascii_lowercase();
                    assert!(!lower.starts_with("authorization:"));
                    if let Some(v) = lower.strip_prefix("content-length:") { len = Some(v.trim().parse::<usize>().unwrap()); }
                }
                let mut bytes = vec![0; len.unwrap()];
                lines.read_exact(&mut bytes).await.unwrap();
                let req: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                let thread = req["messages"].as_array().unwrap();
                let last = thread.last().unwrap()["content"].as_str().unwrap_or("");
                assert!(!thread.iter().any(|message| message["content"].as_str()
                    .is_some_and(|text| text.contains("PRIVATE_RETEST_") || text.contains("AssertionError"))));
                let reply = match n {
                    0 => call("read", "read_file", json!({"path":"fare.mjs"})),
                    1 => { assert!(last.contains("units * 3")); call("baseline", WORKSPACE_TEST_TOOL, npm.clone()) }
                    2 => {
                        let r: serde_json::Value = serde_json::from_str(last).unwrap();
                        assert_eq!(r["status"], "failed");
                        assert_eq!(r["exit_code"], 1);
                        before_id = r["run_id"].as_str().unwrap().into();
                        call("baseline", WORKSPACE_TEST_TOOL, npm.clone())
                    }
                    3 => {
                        let r: serde_json::Value = serde_json::from_str(last).unwrap();
                        assert_eq!(r["run_id"], before_id);
                        call("too-early", WORKSPACE_TEST_TOOL, npm.clone())
                    }
                    4 => { assert!(last.contains("确实修改了源码")); call("noop", "patch_file", patch("units * 3")) }
                    5 => { assert!(last.starts_with("已成功更新 ")); call("after-noop", WORKSPACE_TEST_TOOL, npm.clone()) }
                    6 => { assert!(last.contains("确实修改了源码")); call("real-patch", "patch_file", patch("units * 2")) }
                    // A patch followed by an approved undo leaves no net change.
                    7 => { assert!(last.starts_with("已成功更新 ")); call("undo", "patch_file", json!({
                        "path":"fare.mjs","old_text":"units * 2","new_text":"units * 3"
                    })) }
                    8 => { assert!(last.starts_with("已成功更新 ")); call("after-undo", WORKSPACE_TEST_TOOL, npm.clone()) }
                    9 => { assert!(last.contains("确实修改了源码")); call("fix", "patch_file", patch("units * 2")) }
                    // Undoing a second file does not cancel the still-present first fix.
                    10 => { assert!(last.starts_with("已成功更新 ")); call("round", "patch_file", json!({
                        "path":"rounding.mjs","old_text":"digits = 1","new_text":"digits = 2"
                    })) }
                    11 => { assert!(last.starts_with("已成功更新 ")); call("undo-round", "patch_file", json!({
                        "path":"rounding.mjs","old_text":"digits = 2","new_text":"digits = 1"
                    })) }
                    12 => { assert!(last.starts_with("已成功更新 ")); call("wrong-preset", WORKSPACE_TEST_TOOL, json!({"preset":"cargo-test"})) }
                    13 => { assert!(last.contains("原预设")); call("after", WORKSPACE_TEST_TOOL, npm.clone()) }
                    14 => {
                        let r: serde_json::Value = serde_json::from_str(last).unwrap();
                        assert_eq!(r["status"], "succeeded");
                        assert_eq!(r["exit_code"], 0);
                        after_id = r["run_id"].as_str().unwrap().into();
                        assert_ne!(before_id, after_id);
                        call("third", WORKSPACE_TEST_TOOL, npm.clone())
                    }
                    15 => { assert!(last.contains("第三次测试")); call("after", WORKSPACE_TEST_TOOL, npm.clone()) }
                    16 => {
                        let r: serde_json::Value = serde_json::from_str(last).unwrap();
                        assert_eq!(r["run_id"], after_id);
                        call("late-patch", "patch_file", json!({"path":"fare.mjs","old_text":"units * 2","new_text":"units * 5"}))
                    }
                    _ => {
                        assert!(last.contains("该回合已经复测过"));
                        json!({"choices":[{"index":0,"delta":{"content":"实际修前失败，修后通过。"},"finish_reason":"stop"}]})
                    }
                };
                let body = format!("data: {reply}\n\ndata: [DONE]\n\n");
                let frame = format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                socket.write_all(frame.as_bytes()).await.unwrap();
            }
        });

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        init_task_store(&conn).unwrap();
        let db = Arc::new(DbState(Mutex::new(conn)));
        let runtime = TaskRuntime::default();
        let events = Arc::new(Mutex::new(Vec::new()));
        let approvals = Arc::new(AtomicUsize::new(0));
        let edit_approvals = Arc::new(AtomicUsize::new(0));
        let host = (db.clone(), runtime.clone(), events.clone(), approvals.clone(), root.clone());
        let run: WorkspaceTestCallback = Arc::new(move |id, phase, preset, stop| {
            let (db, runtime, events, approvals, root) = host.clone();
            Box::pin(async move {
                let owned = TaskOwner {thread_id:"thread".into(),turn_id:"turn".into(),tool_call_id:id };
                let sink = |event: TaskEvent| events.lock().unwrap().push(serde_json::to_value(event).unwrap());
                crate::commands::project_check::run_agent_workspace_test(
                    &runtime, &db, &root, owned, phase, preset, stop, &sink,
                    |action| async move {
                        assert_eq!(action.argv, ["--offline","test"]);
                        approvals.fetch_add(1,Ordering::SeqCst);
                        true
                    },
                ).await
            })
        });
        let dir = root.display().to_string();
        let host_edits = edit_approvals.clone();
        let opts = StreamOptions {
            allow_workspace_write:true,read_only_tools:true,permission_mode:Some("ask".into()),
            workspace_dirs:vec![dir.clone()],writable_dirs:vec![dir],workspace_test_runner:Some(run),
            approval_requester:Some(Arc::new(move |req| {
                assert!(req.detail.contains("fare.mjs") || req.detail.contains("rounding.mjs"));
                host_edits.fetch_add(1,Ordering::SeqCst);
                Box::pin(async { Ok(ToolApprovalDecision::AllowOnce) })
            })),..Default::default()
        };
        let provider = RuntimeProvider {id:None,name:"local-playback".into(),provider_type:"openai_api".into(),
            base_url:format!("http://{address}/v1"),api_key:String::new(),model_name:"simulated".into(),
            cli_command:String::new(),cli_args:String::new(),working_dir:String::new(),timeout_seconds:30};
        let turn = [ChatMessage{role:"user".into(),content:"验证计费失败并修改后复测。".into()}];
        let (_tx,rx) = watch::channel(false);
        let output = tokio::time::timeout(Duration::from_secs(12),
            stream_chat_agentic(&provider,&turn,opts,Some(rx),|_|{}, |_|{})).await.unwrap().unwrap();
        playback.await.unwrap();

        assert!(output.contains("修前失败，修后通过"));
        assert_eq!(approvals.load(Ordering::SeqCst),2);
        assert_eq!(edit_approvals.load(Ordering::SeqCst),6);
        assert_eq!(std::fs::read_to_string(root.join("rounding.mjs")).unwrap(), "export const digits = 1;");
        assert_eq!(std::fs::read_to_string(root.join("actual-runs")).unwrap(),"xx");
        assert!(std::fs::read_to_string(root.join("fare.mjs")).unwrap().contains("units * 2"));
        let event_rows = events.lock().unwrap();
        let tickets: Vec<_> = event_rows.iter().filter(|e| e["kind"] == "approval_requested").collect();
        assert_eq!(tickets.len(), 2);
        assert_ne!(tickets[0]["ticket"]["requestId"], tickets[1]["ticket"]["requestId"]);
        assert_eq!(tickets[0]["owner"]["toolCallId"], "baseline");
        assert_eq!(tickets[1]["owner"]["toolCallId"], "after");
        let finished: Vec<_> = event_rows.iter().filter(|row|row["kind"]=="finished").collect();
        assert_eq!(finished.len(), 2);
        assert_eq!(finished[0]["exitCode"],1);
        assert_eq!(finished[1]["exitCode"],0);
        assert_ne!(finished[0]["runId"],finished[1]["runId"]);
        for last in finished {
            let receipt = serde_json::to_value(runtime.receipt(&db,last["runId"].as_str().unwrap()).unwrap().unwrap()).unwrap();
            assert_eq!(receipt["owner"],last["owner"]);
            assert!(!receipt.to_string().contains("PRIVATE_RETEST_"));
        }
    }
}

#[cfg(test)]
mod openai_sse_result_tests {
    use super::*;

    #[test]
    fn openai_sse_provider_error_is_not_empty_success_or_raw_error() {
        let mut s = OpenAiSseAccumulator::default();
        let mut output = String::new();
        s.feed_line(r#"data: {"error":{"message":"PRIVATE_UPSTREAM_ERROR","type":"request_error"}}"#, &mut |d| output.push_str(d));
        s.feed_line("data: [DONE]", &mut |d| output.push_str(d));
        assert!(output.is_empty());
        let error = s.check_stream_result(Some("text/event-stream")).unwrap_err();
        assert!(error.contains("流式响应中返回错误"));
        assert!(!error.contains("PRIVATE_UPSTREAM_ERROR"));
    }

    #[test]
    fn openai_sse_incomplete_or_empty_streams_have_distinct_errors() {
        let mut s = OpenAiSseAccumulator::default();
        s.feed_line(r#"{"unexpected":"json"}"#, &mut |_| {});
        assert!(s.check_stream_result(Some("application/json; charset=utf-8")).unwrap_err().contains("预期的 SSE"));
        s.feed_line("data: [DONE]", &mut |_| {});
        assert!(s.check_stream_result(Some("text/event-stream")).unwrap_err().contains("提前结束"));
        s.feed_line(r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#, &mut |_| {});
        assert!(s.check_stream_result(Some("text/event-stream")).unwrap_err().contains("没有生成文本"));
        s.feed_line(r#"data: {"choices":[{"delta":{},"finish_reason":"length"}]}"#, &mut |_| {});
        assert!(s.check_stream_result(Some("text/event-stream")).unwrap_err().contains("长度上限"));
    }

    #[test]
    fn openai_sse_valid_content_and_valid_tool_calls_remain_compatible() {
        let mut s = OpenAiSseAccumulator::default();
        s.feed_line(r#"data: {"choices":[{"delta":{"content":"有效文本"},"finish_reason":"stop"}]}"#, &mut |_| {});
        assert_eq!(s.check_stream_result(Some("text/event-stream")),Ok(()));
        assert_eq!(s.content,"有效文本");
        let mut s=OpenAiSseAccumulator::default();
        s.feed_line(r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_test","function":{"name":"read_file","arguments":"{"}}]}}]}"#,&mut |_|{});
        s.feed_line(r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"}"}}]},"finish_reason":"tool_calls"}]}"#,&mut |_|{});
        assert_eq!(s.check_stream_result(Some("application/json")),Ok(()));
        assert_eq!(s.into_tool_calls()[0].arguments,"{}");
    }
}
