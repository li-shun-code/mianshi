use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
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
    raw.split_whitespace().map(|s| s.to_string()).collect()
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
            let line = line_buf[..pos].trim().to_string();
            line_buf.drain(..=pos);
            if line.is_empty() || !line.starts_with("data:") {
                continue;
            }
            let data = line[5..].trim();
            if data == "[DONE]" {
                continue;
            }
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                if let Some(piece) = json
                    .pointer("/choices/0/delta/content")
                    .and_then(|v| v.as_str())
                {
                    if !piece.is_empty() {
                        full.push_str(piece);
                        on_delta(piece);
                    }
                }
            }
        }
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

    match provider.provider_type.as_str() {
        "claude_code" => {
            // claude -p --output-format text [--model ...] (reads prompt from stdin cleanly across macOS & Windows)
            args.push("-p".to_string());
            args.push("--output-format".to_string());
            args.push("text".to_string());
            if !model.is_empty() {
                args.push("--model".to_string());
                args.push(model.to_string());
            }
            args.extend(extra);
        }
        "codex" => {
            // codex exec --skip-git-repo-check [-m model] - (桌面端非 Git 目录免报 trusted directory 错误)
            args.push("exec".to_string());
            if !extra.iter().any(|a| a == "--skip-git-repo-check") {
                args.push("--skip-git-repo-check".to_string());
            }
            if !model.is_empty() {
                args.push("-m".to_string());
                args.push(model.to_string());
            }
            args.extend(extra);
            args.push("-".to_string());
        }
        "pi" => {
            // pi -p [--model model] [extra...] (Windows 统一走 stdin，避免 .cmd 参数被换行/特殊字符截断)
            args.push("-p".to_string());
            if !model.is_empty() {
                args.push("--model".to_string());
                args.push(model.to_string());
            }
            args.extend(extra);
            #[cfg(not(target_os = "windows"))]
            if prompt.len() < 4000 {
                args.push(prompt.clone());
                use_stdin = false;
            }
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
    let mut reader = BufReader::new(stdout).lines();
    let timeout_dur = Duration::from_secs(provider.timeout_seconds.max(30));

    let read_result = tokio::time::timeout(timeout_dur, async {
        while let Ok(Some(line)) = reader.next_line().await {
            if !full.is_empty() {
                full.push('\n');
                on_delta("\n");
            }
            full.push_str(&line);
            on_delta(&line);
        }
        child.wait().await
    })
    .await;

    let err_output = stderr_task.await.unwrap_or_default();

    match read_result {
        Err(_) => {
            let _ = child.kill().await;
            Err(format!("本地 AI 执行超时（超过 {} 秒）", provider.timeout_seconds))
        }
        Ok(Err(e)) => Err(format!("等待本地 AI 进程失败: {e}")),
        Ok(Ok(status)) => {
            if !status.success() && full.trim().is_empty() {
                let snippet: String = err_output.trim().chars().take(320).collect();
                return Err(format!("本地 AI 返回退出码 {status}: {snippet}"));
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
