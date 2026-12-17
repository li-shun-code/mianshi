use super::*;

// ============================================================
// 9. 内置 SSH 主机扫描、连通性测试、远程命令与一键部署
// ============================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedSshHostItem {
    pub alias: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub identity_file: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshTestResult {
    pub success: bool,
    pub elapsed_ms: u64,
    pub message: String,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshCommandResult {
    pub success: bool,
    pub exit_code: i32,
    pub elapsed_ms: u64,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshDeployResult {
    pub success: bool,
    pub elapsed_ms: u64,
    pub steps: Vec<String>,
    pub stdout: String,
    pub stderr: String,
    pub message: String,
}

fn expand_tilde_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest).to_string_lossy().to_string();
        }
    }
    trimmed.to_string()
}

pub(crate) fn configure_tokio_no_window(_cmd: &mut tokio::process::Command) {
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        _cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

pub(crate) fn build_platform_command(bin_name: &str) -> tokio::process::Command {
    let mut cmd = match ai_engine::resolve_executable(bin_name) {
        Some(resolved) => tokio::process::Command::new(resolved),
        None => tokio::process::Command::new(bin_name),
    };
    configure_tokio_no_window(&mut cmd);
    cmd.kill_on_drop(true);
    cmd
}

fn build_tar_command() -> tokio::process::Command {
    #[cfg(target_os = "windows")]
    {
        if let Ok(sys_root) = std::env::var("SystemRoot") {
            let bsdtar = std::path::PathBuf::from(sys_root).join("System32").join("tar.exe");
            if bsdtar.is_file() {
                let mut cmd = tokio::process::Command::new(bsdtar);
                configure_tokio_no_window(&mut cmd);
                cmd.kill_on_drop(true);
                return cmd;
            }
        }
    }
    build_platform_command("tar")
}

fn validate_ssh_target(host: &str, username: &str) -> Result<(String, String), String> {
    let clean_host = host.trim();
    let clean_user = if username.trim().is_empty() { "root" } else { username.trim() };
    if clean_host.is_empty() {
        return Err("SSH 主机地址不能为空".to_string());
    }
    let valid_user = !clean_user.starts_with('-')
        && clean_user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !valid_user {
        return Err("SSH 用户名格式非法（仅允许字母、数字、.、_、-，且不能以 - 开头）".to_string());
    }
    let is_ipv6_bracketed = clean_host.starts_with('[')
        && clean_host.ends_with(']')
        && clean_host.len() > 2
        && clean_host[1..clean_host.len() - 1]
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == ':');
    let is_hostname_or_ipv4 = !clean_host.starts_with('-')
        && clean_host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    if !is_ipv6_bracketed && !is_hostname_or_ipv4 {
        return Err("SSH 主机地址格式非法（仅允许域名、IPv4 或 [IPv6]）".to_string());
    }
    Ok((clean_host.to_string(), clean_user.to_string()))
}

fn validate_remote_dir(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() {
        return Err("远程部署目录不能为空".to_string());
    }
    if clean.starts_with('-') || clean.chars().any(|c| matches!(c, '\0' | '\n' | '\r')) {
        return Err("远程部署目录格式非法（不能以 - 开头或包含控制字符）".to_string());
    }
    Ok(clean.to_string())
}

fn validate_identity_file(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(key) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let expanded = expand_tilde_path(key);
    if expanded.chars().any(|c| matches!(c, '\'' | '"' | '\0' | '\n' | '\r')) {
        return Err("SSH 私钥路径包含非法字符（引号或控制字符）".to_string());
    }
    Ok(Some(expanded))
}

pub(crate) fn normalize_local_dir(raw: &str) -> Result<String, String> {
    let expanded = expand_tilde_path(raw);
    if expanded.is_empty() {
        return Err("本地项目目录不能为空".to_string());
    }
    let mut s = expanded;
    while s.len() > 1 && (s.ends_with('/') || s.ends_with('\\')) {
        let b = s.as_bytes();
        if s.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            break;
        }
        s.pop();
    }
    let path = std::path::Path::new(&s);
    if !path.exists() || !path.is_dir() {
        return Err(format!("本地项目目录不存在: {s}"));
    }
    Ok(s)
}

fn build_ssh_base_args(port: u16, identity_file: Option<&str>, has_password: bool) -> Vec<String> {
    let mut args = vec![
        "-p".to_string(),
        port.max(1).to_string(),
        "-o".to_string(),
        if has_password { "BatchMode=no".to_string() } else { "BatchMode=yes".to_string() },
        "-o".to_string(),
        "ConnectTimeout=8".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=accept-new".to_string(),
    ];
    if has_password {
        args.push("-o".to_string());
        args.push("NumberOfPasswordPrompts=1".to_string());
        args.push("-o".to_string());
        args.push("PreferredAuthentications=publickey,keyboard-interactive,password".to_string());
    }
    if let Some(key) = identity_file.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("-i".to_string());
        args.push(expand_tilde_path(key));
    }
    args
}

#[tauri::command]
pub fn scan_local_ssh_hosts() -> Result<Vec<ScannedSshHostItem>, String> {
    let Some(home) = dirs::home_dir() else {
        return Ok(Vec::new());
    };
    let config_path = home.join(".ssh").join("config");
    let Ok(raw) = std::fs::read_to_string(&config_path) else {
        return Ok(Vec::new());
    };

    let mut results = Vec::new();
    let mut current_aliases: Vec<String> = Vec::new();
    let mut host_name: Option<String> = None;
    let mut user: Option<String> = None;
    let mut port: u16 = 22;
    let mut identity_file: Option<String> = None;

    let flush = |aliases: &mut Vec<String>,
                 hn: &mut Option<String>,
                 u: &mut Option<String>,
                 p: &mut u16,
                 id_file: &mut Option<String>,
                 dest: &mut Vec<ScannedSshHostItem>| {
        for alias in aliases.drain(..) {
            if alias.contains('*') || alias.contains('?') || alias.starts_with('!') {
                continue;
            }
            let target_host = hn.clone().unwrap_or_else(|| alias.clone());
            dest.push(ScannedSshHostItem {
                alias,
                host: target_host,
                port: (*p).max(1),
                username: u.clone().unwrap_or_else(|| "root".to_string()),
                identity_file: id_file.clone(),
            });
        }
        *hn = None;
        *u = None;
        *p = 22;
        *id_file = None;
    };

    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace() || c == '=');
        let key = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let val = parts.next().unwrap_or("").trim().trim_matches('"').trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "host" => {
                flush(&mut current_aliases, &mut host_name, &mut user, &mut port, &mut identity_file, &mut results);
                current_aliases = val.split_whitespace().map(|s| s.to_string()).collect();
            }
            "hostname" => host_name = Some(val.to_string()),
            "user" => user = Some(val.to_string()),
            "port" => {
                if let Ok(parsed) = val.parse::<u16>() {
                    port = parsed;
                }
            }
            "identityfile" => identity_file = Some(val.to_string()),
            _ => {}
        }
    }
    flush(&mut current_aliases, &mut host_name, &mut user, &mut port, &mut identity_file, &mut results);
    Ok(results)
}

#[tauri::command]
pub async fn test_ssh_host(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    password: Option<String>,
) -> Result<SshTestResult, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let has_pw = password.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let started = std::time::Instant::now();
    let mut cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port.unwrap_or(22), identity_file.as_deref(), has_pw) {
        cmd.arg(arg);
    }
    let _askpass_guard = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
        &mut cmd,
        password.as_deref(),
    )?;
    cmd.arg(format!("{clean_user}@{clean_host}"));
    cmd.arg("echo __DEVNOTE_SSH_OK__ && uname -sr");

    let output = tokio::time::timeout(std::time::Duration::from_secs(12), cmd.output())
        .await
        .map_err(|_| "SSH 连接超时（12秒），请检查主机地址、端口与免密密钥配置".to_string())?
        .map_err(|e| format!("启动本机 ssh 命令失败: {e}"))?;

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let ok = output.status.success() && stdout.contains("__DEVNOTE_SSH_OK__");
    let msg = if ok {
        stdout
            .lines()
            .find(|l| !l.contains("__DEVNOTE_SSH_OK__"))
            .unwrap_or("SSH 免密连通正常")
            .to_string()
    } else if !stderr.is_empty() {
        stderr.clone()
    } else {
        "SSH 连接未通过验证".to_string()
    };

    Ok(SshTestResult {
        success: ok,
        elapsed_ms,
        message: msg,
        stdout,
        stderr,
    })
}

#[tauri::command]
pub async fn run_ssh_command(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    password: Option<String>,
    remote_command: String,
    timeout_seconds: Option<u64>,
) -> Result<SshCommandResult, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_cmd = remote_command.trim().to_string();
    if clean_cmd.is_empty() {
        return Err("远程命令不能为空".to_string());
    }
    let has_pw = password.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let timeout_secs = timeout_seconds.unwrap_or(60).clamp(5, 300);
    let started = std::time::Instant::now();
    let mut cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port.unwrap_or(22), identity_file.as_deref(), has_pw) {
        cmd.arg(arg);
    }
    let _askpass_guard = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
        &mut cmd,
        password.as_deref(),
    )?;
    cmd.arg(format!("{clean_user}@{clean_host}"));
    cmd.arg(&clean_cmd);

    let output = tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| format!("远程命令执行超时（{timeout_secs}秒）"))?
        .map_err(|e| format!("启动本机 ssh 命令失败: {e}"))?;

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let exit_code = output.status.code().unwrap_or(-1);
    Ok(SshCommandResult {
        success: output.status.success(),
        exit_code,
        elapsed_ms,
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

#[tauri::command]
pub async fn deploy_project_via_ssh(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    password: Option<String>,
    local_dir: String,
    remote_dir: String,
    exclude_patterns: Option<Vec<String>>,
    post_deploy_cmd: Option<String>,
) -> Result<SshDeployResult, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let has_pw = password.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let clean_local = normalize_local_dir(&local_dir)?;
    let clean_remote = validate_remote_dir(&remote_dir)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;

    let port_num = port.unwrap_or(22).max(1);
    let started = std::time::Instant::now();
    let mut steps = Vec::new();
    let mut stdout_acc = Vec::new();
    let mut stderr_acc = Vec::new();
    let target = format!("{clean_user}@{clean_host}");

    // Step 1: Ensure remote directory exists
    let safe_remote = clean_remote.replace('\'', "'\\''");
    let mut mkdir_cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port_num, clean_key.as_deref(), has_pw) {
        mkdir_cmd.arg(arg);
    }
    let _mkdir_askpass = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
        &mut mkdir_cmd,
        password.as_deref(),
    )?;
    mkdir_cmd.arg("--").arg(&target);
    mkdir_cmd.arg(format!("mkdir -p -- '{safe_remote}'"));
    let mkdir_out = tokio::time::timeout(std::time::Duration::from_secs(20), mkdir_cmd.output())
        .await
        .map_err(|_| "创建远程目录超时".to_string())?
        .map_err(|e| format!("执行 ssh mkdir 失败: {e}"))?;
    if !mkdir_out.status.success() {
        let err = String::from_utf8_lossy(&mkdir_out.stderr).trim().to_string();
        return Ok(SshDeployResult {
            success: false,
            elapsed_ms: started.elapsed().as_millis() as u64,
            steps: vec![format!("失败：准备远程目录 {clean_remote}")],
            stdout: String::from_utf8_lossy(&mkdir_out.stdout).trim().to_string(),
            stderr: err.clone(),
            message: format!("创建远程目录失败：{err}"),
        });
    }
    steps.push(format!("已准备远程目录：{clean_remote}"));

    // Step 2: Sync project files — prefer rsync on Unix, fall back to tar+ssh on Windows where rsync is absent
    let excludes = exclude_patterns.unwrap_or_else(|| {
        vec![
            "node_modules".to_string(),
            ".git".to_string(),
            "target".to_string(),
            ".DS_Store".to_string(),
        ]
    });
    let use_rsync = cfg!(not(target_os = "windows")) && ai_engine::resolve_executable("rsync").is_some();

    if use_rsync {
        let ssh_bin = ai_engine::resolve_executable("ssh")
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "ssh".to_string());
        let batch_opt = if has_pw {
            "BatchMode=no -o NumberOfPasswordPrompts=1"
        } else {
            "BatchMode=yes"
        };
        let mut ssh_transport = format!(
            "'{ssh_bin}' -p {port_num} -o {batch_opt} -o ConnectTimeout=10 -o StrictHostKeyChecking=accept-new"
        );
        if let Some(ref key_path) = clean_key {
            ssh_transport.push_str(&format!(" -i '{key_path}'"));
        }

        let mut rsync_cmd = build_platform_command("rsync");
        let _rsync_askpass = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
            &mut rsync_cmd,
            password.as_deref(),
        )?;
        rsync_cmd.arg("-avz").arg("--delete").arg("--protect-args");
        for pat in &excludes {
            let p = pat.trim();
            if !p.is_empty() && !p.contains('\0') {
                rsync_cmd.arg(format!("--exclude={p}"));
            }
        }
        rsync_cmd.arg("-e").arg(&ssh_transport);
        rsync_cmd.arg("--");
        let local_src = if clean_local.ends_with('/') { clean_local.clone() } else { format!("{clean_local}/") };
        rsync_cmd.arg(&local_src);
        rsync_cmd.arg(format!("{target}:{clean_remote}"));

        let rsync_out = tokio::time::timeout(std::time::Duration::from_secs(180), rsync_cmd.output())
            .await
            .map_err(|_| "rsync 文件同步超时（180秒）".to_string())?
            .map_err(|e| format!("启动本机 rsync 命令失败: {e}"))?;

        let rsync_stdout = String::from_utf8_lossy(&rsync_out.stdout).trim().to_string();
        let rsync_stderr = String::from_utf8_lossy(&rsync_out.stderr).trim().to_string();
        if !rsync_stdout.is_empty() {
            stdout_acc.push(format!("[rsync]\n{rsync_stdout}"));
        }
        if !rsync_stderr.is_empty() {
            stderr_acc.push(format!("[rsync]\n{rsync_stderr}"));
        }
        if !rsync_out.status.success() {
            return Ok(SshDeployResult {
                success: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                steps,
                stdout: stdout_acc.join("\n\n"),
                stderr: stderr_acc.join("\n\n"),
                message: format!("文件同步失败：{rsync_stderr}"),
            });
        }
        steps.push("已完成 rsync 增量文件同步".to_string());
    } else {
        // Cross-platform fallback (Windows 10/11 built-in System32\tar.exe + ssh.exe)
        let mut tar_cmd = build_tar_command();
        tar_cmd.arg("-czf").arg("-");
        for pat in &excludes {
            let p = pat.trim();
            if !p.is_empty() && !p.contains('\0') {
                tar_cmd.arg(format!("--exclude={p}"));
            }
        }
        tar_cmd.arg("-C").arg(&clean_local).arg(".");
        let tar_out = tokio::time::timeout(std::time::Duration::from_secs(120), tar_cmd.output())
            .await
            .map_err(|_| "本地 tar 打包超时（120秒）".to_string())?
            .map_err(|e| format!("启动本机 tar 打包失败（请确认系统已自带 tar）: {e}"))?;
        if !tar_out.status.success() {
            let err = String::from_utf8_lossy(&tar_out.stderr).trim().to_string();
            return Ok(SshDeployResult {
                success: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                steps,
                stdout: stdout_acc.join("\n\n"),
                stderr: err.clone(),
                message: format!("本地打包失败：{err}"),
            });
        }

        let mut upload_cmd = build_platform_command("ssh");
        for arg in build_ssh_base_args(port_num, clean_key.as_deref(), has_pw) {
            upload_cmd.arg(arg);
        }
        let _upload_askpass = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
            &mut upload_cmd,
            password.as_deref(),
        )?;
        upload_cmd.arg("--").arg(&target);
        upload_cmd.arg(format!("tar -xzf - -C '{safe_remote}'"));
        upload_cmd
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = upload_cmd
            .spawn()
            .map_err(|e| format!("启动 ssh 传输进程失败: {e}"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法获取 ssh stdin 管道".to_string())?;
        let payload = tar_out.stdout;
        let (write_res, wait_res) = tokio::time::timeout(
            std::time::Duration::from_secs(180),
            async move {
                let write_fut = async move {
                    use tokio::io::AsyncWriteExt;
                    let res = stdin.write_all(&payload).await;
                    let _ = stdin.shutdown().await;
                    drop(stdin);
                    res
                };
                tokio::join!(write_fut, child.wait_with_output())
            },
        )
        .await
        .map_err(|_| "SSH tar 流式上传超时（180秒）".to_string())?;
        let up_out = wait_res.map_err(|e| format!("等待 ssh 传输完成失败: {e}"))?;
        let up_stdout = String::from_utf8_lossy(&up_out.stdout).trim().to_string();
        let up_stderr = String::from_utf8_lossy(&up_out.stderr).trim().to_string();
        if !up_stdout.is_empty() {
            stdout_acc.push(format!("[tar+ssh]\n{up_stdout}"));
        }
        if !up_stderr.is_empty() {
            stderr_acc.push(format!("[tar+ssh]\n{up_stderr}"));
        }
        if !up_out.status.success() || write_res.is_err() {
            let err_detail = if !up_stderr.is_empty() {
                up_stderr.clone()
            } else if let Err(e) = write_res {
                format!("向 ssh 写入压缩包失败: {e}")
            } else {
                "SSH 流式传输异常退出".to_string()
            };
            return Ok(SshDeployResult {
                success: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                steps,
                stdout: stdout_acc.join("\n\n"),
                stderr: stderr_acc.join("\n\n"),
                message: format!("SSH 流式传输失败：{err_detail}"),
            });
        }
        steps.push("已完成 tar+ssh 跨平台文件同步（兼容 Windows 无 rsync 环境）".to_string());
    }

    // Step 3: Optional remote post-deploy command
    if let Some(post_cmd) = post_deploy_cmd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let mut post = build_platform_command("ssh");
        for arg in build_ssh_base_args(port_num, clean_key.as_deref(), has_pw) {
            post.arg(arg);
        }
        let _post_askpass = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
            &mut post,
            password.as_deref(),
        )?;
        post.arg("--").arg(&target);
        post.arg(format!("cd -- '{safe_remote}' && {post_cmd}"));

        let post_out = tokio::time::timeout(std::time::Duration::from_secs(180), post.output())
            .await
            .map_err(|_| "部署后远程命令执行超时（180秒）".to_string())?
            .map_err(|e| format!("执行部署后远程命令失败: {e}"))?;

        let post_stdout = String::from_utf8_lossy(&post_out.stdout).trim().to_string();
        let post_stderr = String::from_utf8_lossy(&post_out.stderr).trim().to_string();
        if !post_stdout.is_empty() {
            stdout_acc.push(format!("[post-deploy]\n{post_stdout}"));
        }
        if !post_stderr.is_empty() {
            stderr_acc.push(format!("[post-deploy]\n{post_stderr}"));
        }
        if !post_out.status.success() {
            steps.push(format!("失败：部署后命令退出异常 ({post_cmd})"));
            return Ok(SshDeployResult {
                success: false,
                elapsed_ms: started.elapsed().as_millis() as u64,
                steps,
                stdout: stdout_acc.join("\n\n"),
                stderr: stderr_acc.join("\n\n"),
                message: format!("部署后远程命令失败：{post_stderr}"),
            });
        }
        steps.push(format!("已执行部署后命令：{post_cmd}"));
    }

    Ok(SshDeployResult {
        success: true,
        elapsed_ms: started.elapsed().as_millis() as u64,
        steps,
        stdout: stdout_acc.join("\n\n"),
        stderr: stderr_acc.join("\n\n"),
        message: format!("已成功部署至 {target}:{clean_remote}"),
    })
}


// =====================================================================
// Module C: SSH Remote File Browser (list / preview / upload)
// =====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRemoteEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: String,
    pub permissions: String,
    pub modified: String,
}

#[tauri::command]
pub async fn list_ssh_dir(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    password: Option<String>,
    remote_path: Option<String>,
) -> Result<Vec<SshRemoteEntry>, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;
    let has_pw = password.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let path_str = remote_path.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("~");
    let safe_path = if path_str == "~" {
        "~".to_string()
    } else {
        let valid = validate_remote_dir(path_str)?;
        format!("'{}'", valid.replace('\'', "'\\''"))
    };

    let mut cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port.unwrap_or(22), clean_key.as_deref(), has_pw) {
        cmd.arg(arg);
    }
    let _askpass_guard = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
        &mut cmd,
        password.as_deref(),
    )?;
    cmd.arg("--").arg(format!("{clean_user}@{clean_host}"));
    cmd.arg(format!("ls -la -- {safe_path}"));

    let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| "列出远程目录超时（15秒）".to_string())?
        .map_err(|e| format!("执行 ssh ls 失败: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }

    let mut entries = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("total ") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 9 {
            continue;
        }
        let perms = parts[0];
        let size = parts[4];
        let modified = format!("{} {} {}", parts[5], parts[6], parts[7]);
        let name = parts[8..].join(" ");
        if name == "." || name == ".." {
            continue;
        }
        entries.push(SshRemoteEntry {
            name,
            is_dir: perms.starts_with('d'),
            size: size.to_string(),
            permissions: perms.to_string(),
            modified,
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(entries)
}

#[tauri::command]
pub async fn read_ssh_file(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    password: Option<String>,
    remote_path: String,
) -> Result<String, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;
    let has_pw = password.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let valid_path = validate_remote_dir(&remote_path)?;
    let safe_path = valid_path.replace('\'', "'\\''");

    let mut cmd = build_platform_command("ssh");
    for arg in build_ssh_base_args(port.unwrap_or(22), clean_key.as_deref(), has_pw) {
        cmd.arg(arg);
    }
    let _askpass_guard = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
        &mut cmd,
        password.as_deref(),
    )?;
    cmd.arg("--").arg(format!("{clean_user}@{clean_host}"));
    cmd.arg(format!("head -c 65536 -- '{safe_path}'"));

    let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output())
        .await
        .map_err(|_| "读取远程文件超时（15秒）".to_string())?
        .map_err(|e| format!("执行 ssh 读取文件失败: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[tauri::command]
pub async fn upload_file_via_ssh(
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    password: Option<String>,
    local_file: String,
    remote_dir: String,
) -> Result<String, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;
    let has_pw = password.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let valid_remote = validate_remote_dir(&remote_dir)?;
    let expanded_local = expand_tilde_path(&local_file);
    let local_p = std::path::Path::new(&expanded_local);
    if !local_p.is_file() {
        return Err(format!("本地文件不存在: {expanded_local}"));
    }

    let port_num = port.unwrap_or(22).max(1);
    let mut cmd = build_platform_command("scp");
    cmd.arg("-P")
        .arg(port_num.to_string())
        .arg("-o")
        .arg(if has_pw { "BatchMode=no" } else { "BatchMode=yes" })
        .arg("-o")
        .arg("ConnectTimeout=10")
        .arg("-o")
        .arg("StrictHostKeyChecking=accept-new");
    if has_pw {
        cmd.arg("-o").arg("NumberOfPasswordPrompts=1");
    }
    let _askpass_guard = crate::ai_core::pty_ssh::SshAskpassGuard::prepare_for_command(
        &mut cmd,
        password.as_deref(),
    )?;
    if let Some(ref key_path) = clean_key {
        cmd.arg("-i").arg(key_path);
    }
    cmd.arg("--")
        .arg(&expanded_local)
        .arg(format!("{clean_user}@{clean_host}:{valid_remote}/"));

    let out = tokio::time::timeout(std::time::Duration::from_secs(120), cmd.output())
        .await
        .map_err(|_| "上传文件超时（120秒）".to_string())?
        .map_err(|e| format!("启动 scp 上传失败: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("已成功上传至 {clean_user}@{clean_host}:{valid_remote}/"))
}


// =====================================================================
// Module C2: True POSIX PTY Interactive SSH Terminal
// =====================================================================

#[tauri::command]
pub fn ssh_pty_open(
    app: AppHandle,
    pty: State<'_, crate::ai_core::pty_ssh::SshPtyState>,
    host: String,
    port: Option<u16>,
    username: String,
    identity_file: Option<String>,
    password: Option<String>,
    cols: Option<u16>,
    rows: Option<u16>,
) -> Result<crate::ai_core::pty_ssh::SshPtyOpenResult, String> {
    let (clean_host, clean_user) = validate_ssh_target(&host, &username)?;
    let clean_key = validate_identity_file(identity_file.as_deref())?;
    let has_pw = password.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let ssh_bin = ai_engine::resolve_executable("ssh")
        .unwrap_or_else(|| std::path::PathBuf::from("ssh"));

    let mut args = vec!["-tt".to_string()];
    args.extend(build_ssh_base_args(port.unwrap_or(22), clean_key.as_deref(), has_pw));
    args.push(format!("{clean_user}@{clean_host}"));

    pty.open_ssh_pty(
        app,
        ssh_bin,
        args,
        password,
        cols.unwrap_or(100),
        rows.unwrap_or(28),
    )
}

#[tauri::command]
pub fn ssh_pty_write(
    pty: State<'_, crate::ai_core::pty_ssh::SshPtyState>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    pty.write(&session_id, &data)
}

#[tauri::command]
pub fn ssh_pty_resize(
    pty: State<'_, crate::ai_core::pty_ssh::SshPtyState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    pty.resize(&session_id, cols, rows)
}

#[tauri::command]
pub fn ssh_pty_close(
    pty: State<'_, crate::ai_core::pty_ssh::SshPtyState>,
    session_id: String,
) -> Result<(), String> {
    pty.close(&session_id)
}
