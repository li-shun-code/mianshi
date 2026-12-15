use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::error::Error as StdError;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

pub const GITHUB_REPO: &str = "li-shun-code/mianshi";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub release_url: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressPayload {
    pub downloaded: u64,
    pub total: u64,
    pub percent: u8,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: String,
    published_at: Option<String>,
    assets: Vec<GithubAsset>,
}

pub fn current_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn parse_semver(v: &str) -> (u64, u64, u64) {
    let cleaned = v.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split('-').next().unwrap_or(cleaned);
    let mut parts = core.split('.').map(|s| s.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn is_newer_version(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn select_platform_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    #[cfg(target_os = "windows")]
    {
        // 优先 NSIS .exe 安装包，其次 .msi
        assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".exe") && (n.contains("setup") || n.contains("x64"))
            })
            .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")))
            .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".msi")))
    }

    #[cfg(target_os = "macos")]
    {
        let arch_hint = if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            "x64"
        };
        // 优先 Universal .dmg，其次匹配当前架构 .dmg，最后任意 .dmg
        assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".dmg") && n.contains("universal")
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".dmg") && (n.contains(arch_hint) || (arch_hint == "aarch64" && n.contains("arm64")))
                })
            })
            .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".dmg")))
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".appimage") || n.ends_with(".deb")
            })
    }
}

fn format_error_chain(err: &(dyn StdError + 'static)) -> String {
    let mut parts = vec![err.to_string()];
    let mut current = err.source();
    while let Some(src) = current {
        let msg = src.to_string();
        if !parts.last().map(|p| p.contains(&msg)).unwrap_or(false) {
            parts.push(msg);
        }
        current = src.source();
    }
    parts.join(" -> ")
}

fn build_http_client(
    timeout: Duration,
    connect_timeout: Duration,
    force_tun_direct: bool,
    custom_proxy: Option<&str>,
) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(connect_timeout)
        .http1_only();

    if let Some(proxy_url) = custom_proxy.map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = reqwest::Proxy::all(proxy_url)
            .map_err(|e| format!("代理地址格式无效（{proxy_url}）: {e}"))?;
        builder = builder.proxy(proxy);
    } else if force_tun_direct {
        // TUN 模式兼容：忽略可能残留的环境变量代理，并强制 IPv4 绕过 TUN 虚拟网卡 IPv6 黑洞
        builder = builder
            .no_proxy()
            .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    }

    builder
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))
}

async fn send_get_resilient(
    url: &str,
    user_agent: &str,
    accept: Option<&str>,
    timeout: Duration,
    proxy_mode: Option<&str>,
    custom_proxy: Option<&str>,
) -> Result<reqwest::Response, String> {
    let mode = proxy_mode.unwrap_or("auto").trim().to_ascii_lowercase();

    let send_once = |client: reqwest::Client| async move {
        let mut req = client.get(url).header("User-Agent", user_agent);
        if let Some(acc) = accept {
            req = req.header("Accept", acc);
        }
        req.send().await
    };

    if mode == "custom" {
        let client = build_http_client(timeout, Duration::from_secs(12), false, custom_proxy)?;
        return send_once(client)
            .await
            .map_err(|e| format!("通过自定义代理请求失败: {}", format_error_chain(&e)));
    }

    if mode == "direct" {
        let client = build_http_client(timeout, Duration::from_secs(12), true, None)?;
        return send_once(client)
            .await
            .map_err(|e| format!("TUN 直连 IPv4 请求失败: {}", format_error_chain(&e)));
    }

    // auto 模式：先尝试标准连接（8s 建连超时），若失败立即自动降级到 TUN 兼容直连（no_proxy + 强制 IPv4 + HTTP/1.1）
    let primary_client = build_http_client(timeout, Duration::from_secs(8), false, None)?;
    match send_once(primary_client).await {
        Ok(resp) => Ok(resp),
        Err(first_err) => {
            let fallback_client = build_http_client(timeout, Duration::from_secs(10), true, None)?;
            match send_once(fallback_client).await {
                Ok(resp) => Ok(resp),
                Err(second_err) => Err(format!(
                    "标准连接与 TUN 直连降级均失败：标准={}；TUN降级={}",
                    format_error_chain(&first_err),
                    format_error_chain(&second_err)
                )),
            }
        }
    }
}

pub async fn check_latest_release(
    proxy_mode: Option<String>,
    custom_proxy: Option<String>,
) -> Result<UpdateCheckResult, String> {
    let current = current_app_version();
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let ua = format!("DevNoteStudio-Desktop/{current}");

    let resp = send_get_resilient(
        &url,
        &ua,
        Some("application/vnd.github+json"),
        Duration::from_secs(15),
        proxy_mode.as_deref(),
        custom_proxy.as_deref(),
    )
    .await
    .map_err(|e| format!("连接 GitHub 检查更新失败: {e}"))?;

    let status = resp.status();
    if status.as_u16() == 404 {
        return Err("未找到已发布的公开 Release（请确认仓库已设为 Public 且已发布正式版本标签）".to_string());
    }
    if status.as_u16() == 403 {
        return Err("GitHub API 访问频率受限，请稍后再试".to_string());
    }
    if !status.is_success() {
        return Err(format!("GitHub 返回异常状态码 HTTP {status}"));
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("解析 GitHub Release 数据失败: {e}"))?;

    let latest_version = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_version(&latest_version, &current);
    let matched_asset = select_platform_asset(&release.assets);

    Ok(UpdateCheckResult {
        current_version: current,
        latest_version: latest_version.clone(),
        has_update,
        release_name: release
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("v{latest_version}")),
        release_notes: release.body.unwrap_or_default(),
        published_at: release.published_at.unwrap_or_default(),
        release_url: release.html_url,
        asset_name: matched_asset.map(|a| a.name.clone()).unwrap_or_default(),
        download_url: matched_asset
            .map(|a| a.browser_download_url.clone())
            .unwrap_or_default(),
        asset_size: matched_asset.map(|a| a.size).unwrap_or(0),
    })
}

pub async fn download_and_install(
    app: AppHandle,
    download_url: String,
    asset_name: String,
    proxy_mode: Option<String>,
    custom_proxy: Option<String>,
) -> Result<String, String> {
    if download_url.trim().is_empty() {
        return Err("当前 Release 暂未包含适配本平台的安装包，请点击「前往 Release 页面」手动下载。".to_string());
    }

    let safe_name = std::path::Path::new(&asset_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("DevNoteStudio-Update-Installer");

    let update_dir: PathBuf = std::env::temp_dir().join("devnote-studio-update");
    tokio::fs::create_dir_all(&update_dir)
        .await
        .map_err(|e| format!("创建临时下载目录失败: {e}"))?;
    let target_path = update_dir.join(safe_name);

    let ua = format!("DevNoteStudio-Desktop/{}", current_app_version());
    let resp = send_get_resilient(
        &download_url,
        &ua,
        None,
        Duration::from_secs(300),
        proxy_mode.as_deref(),
        custom_proxy.as_deref(),
    )
    .await
    .map_err(|e| format!("下载安装包失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("下载安装包返回 HTTP {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&target_path)
        .await
        .map_err(|e| format!("创建安装包文件失败: {e}"))?;

    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_percent: u8 = 0;

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("读取安装包数据流失败: {e}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入安装包文件失败: {e}"))?;
        downloaded += chunk.len() as u64;

        let percent = if total > 0 {
            ((downloaded.saturating_mul(100)) / total).min(100) as u8
        } else {
            0
        };
        if percent != last_percent || downloaded == total {
            last_percent = percent;
            let _ = app.emit(
                "update-download-progress",
                DownloadProgressPayload {
                    downloaded,
                    total,
                    percent,
                },
            );
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("刷新安装包文件失败: {e}"))?;
    drop(file);

    let _ = app.emit(
        "update-download-progress",
        DownloadProgressPayload {
            downloaded,
            total: total.max(downloaded),
            percent: 100,
        },
    );

    launch_installer(&target_path)?;

    #[cfg(target_os = "windows")]
    {
        // Windows 安装器需要覆盖当前 exe，延迟短暂时间后退出当前进程
        let app_for_exit = app.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            app_for_exit.exit(0);
        });
    }

    Ok(target_path.to_string_lossy().to_string())
}

fn launch_installer(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "msi" {
            std::process::Command::new("msiexec")
                .arg("/i")
                .arg(path)
                .spawn()
                .map_err(|e| format!("启动 MSI 安装程序失败: {e}"))?;
        } else {
            std::process::Command::new(path)
                .spawn()
                .map_err(|e| format!("启动 Windows 安装程序失败: {e}"))?;
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("打开 macOS 安装镜像失败: {e}"))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("打开安装包失败: {e}"))?;
        Ok(())
    }
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("仅允许打开 HTTP/HTTPS 链接".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/D", "/C", "start", "", trimmed])
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {e}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {e}"))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {e}"))?;
        Ok(())
    }
}
