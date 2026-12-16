use crate::ai_core::approval::{is_hardline_blocked_command, is_sensitive_file, sanitized_child_env};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Circuit breaker preventing infinite identical tool call loops (trips at 3 identical calls).
#[derive(Debug, Default)]
pub struct ToolLoopBreaker {
    counts: HashMap<String, usize>,
}

impl ToolLoopBreaker {
    pub fn record_and_check(&mut self, tool_name: &str, canonical_args: &str) -> Result<(), String> {
        let key = format!("{tool_name}::{canonical_args}");
        let entry = self.counts.entry(key).or_insert(0);
        *entry += 1;
        if *entry >= 3 {
            return Err(format!(
                "安全熔断：检测到连续重复调用 `{tool_name}` 达到 3 次，已中止重复循环，请调整策略或直接总结当前结果。"
            ));
        }
        Ok(())
    }
}

/// Resolves a target file path for write/patch operations strictly within `writable_roots`.
/// Blocks `..` traversal, symlinks escaping root, and sensitive files.
pub fn resolve_writable_path(writable_roots: &[PathBuf], rel_or_abs: &str) -> Result<PathBuf, String> {
    let primary = writable_roots
        .first()
        .ok_or_else(|| "当前没有已授权可写的本地源码目录".to_string())?;
    let trimmed = rel_or_abs.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Err("目标文件路径不能为空".to_string());
    }
    if trimmed.chars().any(|c| matches!(c, '\0' | '\n' | '\r')) {
        return Err("目标文件路径包含非法控制字符".to_string());
    }

    let raw_path = Path::new(trimmed);
    for comp in raw_path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("安全拦截：文件路径不允许包含上级目录跳转 (`..`)".to_string());
        }
    }

    let candidate = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        primary.join(raw_path)
    };

    if is_sensitive_file(&candidate) {
        return Err("安全策略拦截：禁止修改敏感密钥或环境变量文件".to_string());
    }

    // Also reject dangling links and hard links: a new file must not follow an alias.
    for path in candidate.ancestors() {
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err("拒绝通过符号链接写入文件".into());
            }
            #[cfg(unix)]
            if meta.is_file() && std::os::unix::fs::MetadataExt::nlink(&meta) > 1 {
                return Err("拒绝修改多重硬链接文件".into());
            }
        }
        if writable_roots.iter().any(|root|root == path) { break; }
    }
    if candidate.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(".git")) {
        return Err("不允许直接改写 Git 元数据".into());
    }

    // Verify existing ancestor canonicalizes inside one of the authorized writable roots
    let mut probe = candidate.as_path();
    let existing_ancestor = loop {
        if probe.exists() {
            break probe.canonicalize().map_err(|e| format!("解析目标路径失败: {e}"))?;
        }
        match probe.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => probe = parent,
            _ => return Err("目标路径缺少合法的父目录".to_string()),
        }
    };

    let inside_root = writable_roots.iter().any(|r| {
        r.canonicalize()
            .map(|rc| existing_ancestor.starts_with(&rc))
            .unwrap_or(false)
    });
    if !inside_root {
        return Err("安全策略拒绝：目标路径超出已授权的源码工作区目录".to_string());
    }

    Ok(candidate)
}

pub fn resolve_command_cwd(writable_roots: &[PathBuf], cwd_arg: Option<&str>) -> Result<PathBuf, String> {
    let primary = writable_roots
        .first()
        .ok_or_else(|| "当前没有已授权可执行的本地源码目录".to_string())?;
    let target = match cwd_arg.map(str::trim).filter(|s| !s.is_empty() && *s != ".") {
        None => primary.clone(),
        Some(raw) => {
            let p = Path::new(raw);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                primary.join(p)
            }
        }
    };
    let canon = target
        .canonicalize()
        .map_err(|_| format!("工作目录不存在或无法访问: {}", target.display()))?;
    if !canon.is_dir() {
        return Err(format!("指定工作目录不是文件夹: {}", canon.display()));
    }
    let inside = writable_roots.iter().any(|r| {
        r.canonicalize()
            .map(|rc| canon.starts_with(&rc))
            .unwrap_or(false)
    });
    if !inside {
        return Err("安全策略拒绝：命令执行目录超出已授权的源码工作区".to_string());
    }
    Ok(canon)
}

pub async fn tool_run_workspace_command(
    writable_roots: &[PathBuf],
    command: &str,
    cwd_arg: Option<&str>,
    timeout_seconds: Option<u64>,
) -> String {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return "错误：command 参数不能为空".to_string();
    }
    if let Some(reason) = is_hardline_blocked_command(trimmed) {
        return format!("安全红线拦截：{reason}");
    }

    let cwd = match resolve_command_cwd(writable_roots, cwd_arg) {
        Ok(dir) => dir,
        Err(e) => return e,
    };

    let timeout_secs = timeout_seconds.unwrap_or(60).clamp(5, 180);

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/D", "/S", "/C", trimmed]);
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };

    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut c = Command::new("/bin/sh");
        c.args(["-c", trimmed]);
        c
    };

    cmd.env_clear().envs(sanitized_child_env());
    match super::runner::run_bounded(cmd, &cwd, Duration::from_secs(timeout_secs), None).await {
        Ok(result) => result.render(&cwd),
        Err(e) => e,
    }
}

pub fn tool_patch_file(
    writable_roots: &[PathBuf],
    path_arg: &str,
    old_text: &str,
    new_text: &str,
    replace_all: bool,
) -> String {
    if old_text.is_empty() {
        return "错误：old_text 不能为空（如需新建或整文件覆盖请使用 write_file）".to_string();
    }
    let target = match resolve_writable_path(writable_roots, path_arg) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if !target.is_file() {
        return format!("目标文件不存在: {path_arg}");
    }
    let content = match std::fs::read_to_string(&target) {
        Ok(s) => s,
        Err(e) => return format!("读取文件失败: {e}"),
    };
    let match_count = content.matches(old_text).count();
    if match_count == 0 {
        return format!("未在 `{path_arg}` 中找到匹配的 old_text，请先 read_file 确认精确内容");
    }
    if match_count > 1 && !replace_all {
        return format!(
            "`{path_arg}` 中匹配到 {match_count} 处相同的 old_text，请补充更多上下文使其唯一，或设置 replace_all=true"
        );
    }

    let updated = if replace_all {
        content.replace(old_text, new_text)
    } else {
        content.replacen(old_text, new_text, 1)
    };

    if let Err(e) = std::fs::write(&target, &updated) {
        return format!("写入修改失败: {e}");
    }
    format!(
        "已成功更新 `{path_arg}`（替换 {} 处，当前大小 {} 字节）",
        if replace_all { match_count } else { 1 },
        updated.len()
    )
}

pub fn tool_write_file(writable_roots: &[PathBuf], path_arg: &str, content: &str) -> String {
    if content.len() > 2 * 1024 * 1024 {
        return "安全拦截：单次写入内容不能超过 2MB".to_string();
    }
    let target = match resolve_writable_path(writable_roots, path_arg) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if let Some(parent) = target.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return format!("创建父目录失败: {e}");
        }
    }
    if let Err(e) = std::fs::write(&target, content) {
        return format!("写入文件失败: {e}");
    }
    format!("已写入 `{path_arg}`（{} 字节）", content.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_breaker_trips_on_third_identical_call() {
        let mut breaker = ToolLoopBreaker::default();
        assert!(breaker.record_and_check("run_workspace_command", "git status").is_ok());
        assert!(breaker.record_and_check("run_workspace_command", "git status").is_ok());
        assert!(breaker.record_and_check("run_workspace_command", "git status").is_err());
    }

    #[test]
    fn writable_sandbox_allows_patch_and_write_inside_root_and_blocks_escape() {
        let tmp = std::env::temp_dir().join(format!(
            "devnote_write_sandbox_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let roots = vec![tmp.clone()];

        assert!(resolve_writable_path(&roots, "../escape.txt").is_err());
        assert!(resolve_writable_path(&roots, ".env").is_err());

        let w = tool_write_file(&roots, "src/demo.txt", "hello world\n");
        assert!(w.contains("已写入"));
        let p = tool_patch_file(&roots, "src/demo.txt", "world", "rust", false);
        assert!(p.contains("已成功更新"));
        let content = std::fs::read_to_string(tmp.join("src/demo.txt")).unwrap();
        assert_eq!(content, "hello rust\n");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn run_workspace_command_executes_safely_in_root() {
        let tmp = std::env::temp_dir();
        let roots = vec![tmp];
        let out = tool_run_workspace_command(&roots, "echo devnote_ok", None, Some(10)).await;
        assert!(out.contains("exit_code: 0"));
        assert!(out.contains("devnote_ok"));
    }
}
