use std::path::{Path, PathBuf};
use tokio::process::Command;

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Apply `CREATE_NO_WINDOW` on Windows to prevent console window flashes.
pub fn apply_no_window_tokio(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

/// Apply `CREATE_NO_WINDOW` on Windows for `std::process::Command`.
pub fn apply_no_window_std(cmd: &mut std::process::Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

fn candidate_bin_dirs() -> Vec<PathBuf> {
    let mut dirs_list = Vec::new();
    if let Some(path_os) = std::env::var_os("PATH") {
        dirs_list.extend(std::env::split_paths(&path_os));
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let base = PathBuf::from(local_app_data);
            dirs_list.push(base.join("hermes").join("bin"));
            dirs_list.push(base.join("Programs").join("Python"));
        }
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join(".local").join("bin"));
            dirs_list.push(home.join(".cargo").join("bin"));
            dirs_list.push(home.join("AppData").join("Roaming").join("npm"));
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        dirs_list.push(PathBuf::from("/opt/homebrew/bin"));
        dirs_list.push(PathBuf::from("/usr/local/bin"));
        if let Some(home) = dirs::home_dir() {
            dirs_list.push(home.join(".hermes").join("bin"));
            dirs_list.push(home.join(".local").join("bin"));
            dirs_list.push(home.join(".npm-global").join("bin"));
        }
    }

    dirs_list
}

/// Resolve an executable name or path across PATH and common user tool directories.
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

/// Wait until a cancellation watch receiver flips to `true` (or pending forever if `None`).
pub(crate) async fn wait_cancelled(
    cancel_rx: &mut Option<tokio::sync::watch::Receiver<bool>>,
) {
    match cancel_rx {
        Some(rx) => {
            if *rx.borrow() {
                return;
            }
            while rx.changed().await.is_ok() {
                if *rx.borrow() {
                    return;
                }
            }
            std::future::pending::<()>().await;
        }
        None => std::future::pending::<()>().await,
    }
}
