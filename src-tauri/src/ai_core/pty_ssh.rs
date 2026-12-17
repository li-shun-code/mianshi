//! Secure SSH password authentication (`SSH_ASKPASS` zero-argv helper) and true POSIX PTY
//! interactive terminal session manager (`openpty` / `TIOCSWINSZ` / `kill_on_drop`).

use serde::Serialize;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tokio::process::Command;

/// Ephemeral `SSH_ASKPASS` helper script guard.
/// The password is NEVER passed in `argv` and NEVER written to disk — the helper script
/// simply reads `LS_AGENT_SSH_PW` from the child process environment.
pub struct SshAskpassGuard {
    script_path: Option<PathBuf>,
}

impl SshAskpassGuard {
    pub fn none() -> Self {
        Self { script_path: None }
    }

    pub fn prepare_for_command(
        cmd: &mut Command,
        password: Option<&str>,
    ) -> Result<Self, String> {
        let Some(pw) = password.filter(|s| !s.is_empty()) else {
            return Ok(Self::none());
        };
        let guard = Self::create_script()?;
        if let Some(ref script) = guard.script_path {
            cmd.env("SSH_ASKPASS", script)
                .env("SSH_ASKPASS_REQUIRE", "force")
                .env("DISPLAY", "ls-agent:0")
                .env("LS_AGENT_SSH_PW", pw);
        }
        Ok(guard)
    }

    fn create_script() -> Result<Self, String> {
        let nonce: u128 = rand::random();
        #[cfg(unix)]
        let script_path = std::env::temp_dir().join(format!("ls-agent-askpass-{nonce:032x}.sh"));
        #[cfg(windows)]
        let script_path = std::env::temp_dir().join(format!("ls-agent-askpass-{nonce:032x}.cmd"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o700)
                .open(&script_path)
                .map_err(|e| format!("无法创建 SSH_ASKPASS 临时脚本: {e}"))?;
            f.write_all(b"#!/bin/sh\nprintf '%s\\n' \"$LS_AGENT_SSH_PW\"\n")
                .map_err(|e| format!("写入 SSH_ASKPASS 临时脚本失败: {e}"))?;
        }

        #[cfg(windows)]
        {
            std::fs::write(&script_path, "@echo off\r\necho %LS_AGENT_SSH_PW%\r\n")
                .map_err(|e| format!("无法创建 Windows SSH_ASKPASS 临时脚本: {e}"))?;
        }

        Ok(Self {
            script_path: Some(script_path),
        })
    }

    #[cfg(test)]
    pub fn script_path(&self) -> Option<&PathBuf> {
        self.script_path.as_ref()
    }
}

impl Drop for SshAskpassGuard {
    fn drop(&mut self) {
        if let Some(ref p) = self.script_path {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshPtyOpenResult {
    pub session_id: String,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshPtyOutputPayload {
    pub session_id: String,
    pub data: String,
    pub closed: bool,
    pub exit_code: Option<i32>,
}

#[cfg(unix)]
struct UnixPtySession {
    master_fd: i32,
    child: Mutex<tokio::process::Child>,
    _askpass_guard: SshAskpassGuard,
    last_active: Mutex<Instant>,
}

#[cfg(unix)]
impl Drop for UnixPtySession {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.start_kill();
        }
        if self.master_fd >= 0 {
            unsafe {
                libc::close(self.master_fd);
            }
        }
    }
}

#[derive(Default)]
pub struct SshPtyState {
    #[cfg(unix)]
    sessions: Arc<Mutex<HashMap<String, Arc<UnixPtySession>>>>,
    #[cfg(not(unix))]
    sessions: Arc<Mutex<HashMap<String, ()>>>,
}

impl SshPtyState {
    #[cfg(unix)]
    pub fn open_ssh_pty(
        &self,
        app: AppHandle,
        ssh_bin: PathBuf,
        args: Vec<String>,
        password: Option<String>,
        cols: u16,
        rows: u16,
    ) -> Result<SshPtyOpenResult, String> {
        self.reap_idle_sessions(Duration::from_secs(30 * 60));

        let safe_cols = cols.clamp(20, 400);
        let safe_rows = rows.clamp(5, 200);
        let (master_fd, slave_fd) = open_posix_pty(safe_cols, safe_rows)?;

        let mut cmd = Command::new(&ssh_bin);
        for a in &args {
            cmd.arg(a);
        }
        cmd.env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .kill_on_drop(true);

        let askpass_guard = match SshAskpassGuard::prepare_for_command(&mut cmd, password.as_deref())
        {
            Ok(g) => g,
            Err(e) => {
                unsafe {
                    libc::close(master_fd);
                    libc::close(slave_fd);
                }
                return Err(e);
            }
        };

        // Attach slave_fd to child's stdin/stdout/stderr and acquire controlling TTY
        unsafe {
            cmd.pre_exec(move || {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                #[cfg(any(target_os = "macos", target_os = "freebsd"))]
                let tiocsctty = libc::TIOCSCTTY as libc::c_ulong;
                #[cfg(target_os = "linux")]
                let tiocsctty = libc::TIOCSCTTY as libc::c_ulong;
                #[cfg(not(any(target_os = "macos", target_os = "freebsd", target_os = "linux")))]
                let tiocsctty = libc::TIOCSCTTY as _;

                let _ = libc::ioctl(slave_fd, tiocsctty, 0);
                libc::dup2(slave_fd, 0);
                libc::dup2(slave_fd, 1);
                libc::dup2(slave_fd, 2);
                if slave_fd > 2 {
                    libc::close(slave_fd);
                }
                if master_fd > 2 {
                    libc::close(master_fd);
                }
                Ok(())
            });
        }

        let child = match cmd.spawn() {
            Ok(c) => {
                unsafe {
                    libc::close(slave_fd);
                }
                c
            }
            Err(e) => {
                unsafe {
                    libc::close(master_fd);
                    libc::close(slave_fd);
                }
                return Err(format!("启动 SSH PTY 会话失败: {e}"));
            }
        };

        let session_id = format!("pty-{:016x}", rand::random::<u64>());
        let session = Arc::new(UnixPtySession {
            master_fd,
            child: Mutex::new(child),
            _askpass_guard: askpass_guard,
            last_active: Mutex::new(Instant::now()),
        });

        {
            let mut map = self
                .sessions
                .lock()
                .map_err(|_| "PTY 会话锁异常".to_string())?;
            map.insert(session_id.clone(), Arc::clone(&session));
        }

        // Background blocking reader thread -> emits `ssh-pty-output` events
        let sessions_ref = Arc::clone(&self.sessions);
        let sid_clone = session_id.clone();
        let session_clone = Arc::clone(&session);
        tokio::task::spawn_blocking(move || {
            let mut buf = [0u8; 4096];
            loop {
                let n = unsafe {
                    libc::read(
                        session_clone.master_fd,
                        buf.as_mut_ptr() as *mut libc::c_void,
                        buf.len(),
                    )
                };
                if n > 0 {
                    if let Ok(mut ts) = session_clone.last_active.lock() {
                        *ts = Instant::now();
                    }
                    let chunk = String::from_utf8_lossy(&buf[..n as usize]).to_string();
                    let _ = app.emit(
                        "ssh-pty-output",
                        SshPtyOutputPayload {
                            session_id: sid_clone.clone(),
                            data: chunk,
                            closed: false,
                            exit_code: None,
                        },
                    );
                } else {
                    let exit_code = session_clone
                        .child
                        .lock()
                        .ok()
                        .and_then(|mut c| c.try_wait().ok().flatten())
                        .and_then(|s| s.code());
                    let _ = app.emit(
                        "ssh-pty-output",
                        SshPtyOutputPayload {
                            session_id: sid_clone.clone(),
                            data: String::new(),
                            closed: true,
                            exit_code,
                        },
                    );
                    if let Ok(mut map) = sessions_ref.lock() {
                        map.remove(&sid_clone);
                    }
                    break;
                }
            }
        });

        Ok(SshPtyOpenResult {
            session_id,
            cols: safe_cols,
            rows: safe_rows,
        })
    }

    #[cfg(not(unix))]
    pub fn open_ssh_pty(
        &self,
        _app: AppHandle,
        _ssh_bin: PathBuf,
        _args: Vec<String>,
        _password: Option<String>,
        _cols: u16,
        _rows: u16,
    ) -> Result<SshPtyOpenResult, String> {
        Err("当前系统暂不支持内置 POSIX PTY，请使用命令模式或外部终端".to_string())
    }

    #[cfg(unix)]
    pub fn write(&self, session_id: &str, data: &str) -> Result<(), String> {
        let session = {
            let map = self
                .sessions
                .lock()
                .map_err(|_| "PTY 会话锁异常".to_string())?;
            map.get(session_id)
                .cloned()
                .ok_or_else(|| "PTY 终端会话不存在或已关闭".to_string())?
        };
        if let Ok(mut ts) = session.last_active.lock() {
            *ts = Instant::now();
        }
        let bytes = data.as_bytes();
        let mut written = 0usize;
        while written < bytes.len() {
            let n = unsafe {
                libc::write(
                    session.master_fd,
                    bytes[written..].as_ptr() as *const libc::c_void,
                    bytes.len() - written,
                )
            };
            if n <= 0 {
                return Err("写入 PTY 终端失败（连接可能已断开）".to_string());
            }
            written += n as usize;
        }
        Ok(())
    }

    #[cfg(not(unix))]
    pub fn write(&self, _session_id: &str, _data: &str) -> Result<(), String> {
        Err("当前系统暂不支持内置 POSIX PTY".to_string())
    }

    #[cfg(unix)]
    pub fn resize(&self, session_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let session = {
            let map = self
                .sessions
                .lock()
                .map_err(|_| "PTY 会话锁异常".to_string())?;
            map.get(session_id)
                .cloned()
                .ok_or_else(|| "PTY 终端会话不存在或已关闭".to_string())?
        };
        let ws = libc::winsize {
            ws_row: rows.clamp(5, 200),
            ws_col: cols.clamp(20, 400),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let rc = unsafe { libc::ioctl(session.master_fd, libc::TIOCSWINSZ as _, &ws) };
        if rc != 0 {
            return Err("调整 PTY 窗口尺寸失败".to_string());
        }
        Ok(())
    }

    #[cfg(not(unix))]
    pub fn resize(&self, _session_id: &str, _cols: u16, _rows: u16) -> Result<(), String> {
        Ok(())
    }

    #[cfg(unix)]
    pub fn close(&self, session_id: &str) -> Result<(), String> {
        let removed = {
            let mut map = self
                .sessions
                .lock()
                .map_err(|_| "PTY 会话锁异常".to_string())?;
            map.remove(session_id)
        };
        if let Some(session) = removed {
            if let Ok(mut child) = session.child.lock() {
                let _ = child.start_kill();
            }
        }
        Ok(())
    }

    #[cfg(not(unix))]
    pub fn close(&self, _session_id: &str) -> Result<(), String> {
        Ok(())
    }

    #[cfg(unix)]
    fn reap_idle_sessions(&self, max_idle: Duration) {
        if let Ok(mut map) = self.sessions.lock() {
            let now = Instant::now();
            map.retain(|_, session| {
                let keep = session
                    .last_active
                    .lock()
                    .map(|ts| now.duration_since(*ts) < max_idle)
                    .unwrap_or(true);
                if !keep {
                    if let Ok(mut child) = session.child.lock() {
                        let _ = child.start_kill();
                    }
                }
                keep
            });
        }
    }
}

#[cfg(unix)]
pub(crate) fn open_posix_pty(cols: u16, rows: u16) -> Result<(i32, i32), String> {
    let mut master: libc::c_int = -1;
    let mut slave: libc::c_int = -1;
    let mut ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut ws,
        )
    };
    if rc != 0 || master < 0 || slave < 0 {
        return Err("创建 POSIX PTY 伪终端失败".to_string());
    }
    Ok((master, slave))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn askpass_guard_never_puts_password_in_argv_or_script_file() {
        let mut cmd = Command::new("ssh");
        let secret = "SuperSecret_P@ssw0rd_987!";
        let guard = SshAskpassGuard::prepare_for_command(&mut cmd, Some(secret)).unwrap();
        let script_path = guard.script_path().expect("script must be created").clone();
        assert!(script_path.is_file());
        let content = std::fs::read_to_string(&script_path).unwrap();
        assert!(
            !content.contains(secret),
            "Password must NEVER be written into askpass script file"
        );
        assert!(content.contains("LS_AGENT_SSH_PW"));
        drop(guard);
        assert!(!script_path.exists(), "Drop must clean up askpass script");
    }

    #[cfg(unix)]
    #[test]
    fn posix_pty_open_and_resize_succeeds() {
        let (master, slave) = open_posix_pty(80, 24).unwrap();
        assert!(master >= 0 && slave >= 0);
        let ws = libc::winsize {
            ws_row: 40,
            ws_col: 120,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let rc = unsafe { libc::ioctl(master, libc::TIOCSWINSZ as _, &ws) };
        assert_eq!(rc, 0, "TIOCSWINSZ resize must succeed");
        unsafe {
            libc::close(master);
            libc::close(slave);
        }
    }
}
