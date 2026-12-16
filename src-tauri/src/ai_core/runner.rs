//! Bounded process capture shared by the desktop check panel and approved agent tools.
use serde::Serialize;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    sync::watch,
};

const LIMIT: usize = 12 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub status: &'static str,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub elapsed_ms: u64,
    pub truncated: bool,
}

impl RunResult {
    pub fn render(&self, cwd: &Path) -> String {
        let exit = self
            .exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "无".into());
        let clipped = if self.truncated {
            "\n[输出已截断]"
        } else {
            ""
        };
        format!(
            "exit_code: {exit}\nstatus: {} · {} ms\ncwd: {}\n[stdout]\n{}\n[stderr]\n{}{}",
            self.status,
            self.elapsed_ms,
            cwd.display(),
            self.stdout,
            self.stderr,
            clipped
        )
    }
}

// Dropping the future on agent stop must not strand a shell's children on macOS/Linux.
#[cfg(unix)]
struct ProcessGroup(Option<u32>);
#[cfg(unix)]
impl Drop for ProcessGroup {
    fn drop(&mut self) {
        if let Some(pid) = self.0.filter(|p| *p > 1 && *p <= i32::MAX as u32) {
            // SAFETY: this id belongs to the dedicated process group created below.
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
    }
}

async fn drain(
    mut stream: impl AsyncRead + Unpin,
    target: &mut Vec<u8>,
    is_err: bool,
    on_chunk: &(impl Fn(bool, &[u8]) + Sync),
) -> std::io::Result<()> {
    let mut buf = [0; 4096];
    loop {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            return Ok(());
        }
        // Keep draining after the cap; otherwise a child can deadlock on a full pipe.
        let publish = n.min(LIMIT.saturating_sub(target.len()));
        if publish > 0 {
            on_chunk(is_err, &buf[..publish]);
        }
        target.extend_from_slice(&buf[..n.min(LIMIT + 1 - target.len())]);
    }
}

pub async fn run_bounded(
    cmd: Command,
    cwd: &Path,
    timeout: Duration,
    stop: Option<watch::Receiver<bool>>,
) -> Result<RunResult, String> {
    run_streaming(cmd, cwd, timeout, stop, |_, _| {}).await
}

pub async fn run_streaming(
    mut cmd: Command,
    cwd: &Path,
    timeout: Duration,
    mut stop: Option<watch::Receiver<bool>>,
    on_chunk: impl Fn(bool, &[u8]) + Sync,
) -> Result<RunResult, String> {
    let started = std::time::Instant::now();
    let mut result = RunResult {
        status: "cancelled",
        exit_code: None,
        stdout: String::new(),
        stderr: String::new(),
        elapsed_ms: 0,
        truncated: false,
    };
    if stop.as_ref().is_some_and(|rx| *rx.borrow()) {
        return Ok(result);
    }
    cmd.current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .env("NO_COLOR", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd.spawn().map_err(|e| format!("无法启动命令：{e}"))?;
    #[cfg(unix)]
    let mut group = ProcessGroup(child.id());
    let out = child.stdout.take().ok_or("缺少标准输出")?;
    let err = child.stderr.take().ok_or("缺少标准错误")?;
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let capture = async {
        tokio::try_join!(
            drain(out, &mut stdout, false, &on_chunk),
            drain(err, &mut stderr, true, &on_chunk)
        )?;
        child.wait().await
    };
    tokio::select! {
        biased;
        _ = crate::ai_engine::wait_cancelled(&mut stop) => {}
        _ = tokio::time::sleep(timeout) => result.status="timeout",
        status = capture => {
            let status = status.map_err(|e|format!("读取命令结果失败：{e}"))?;
            #[cfg(unix)]
            { group.0 = None; }
            result.exit_code = status.code();
            result.status = if status.success() { "succeeded" } else { "failed" };
        }
    }
    #[cfg(unix)]
    drop(group);
    if matches!(result.status, "timeout" | "cancelled") {
        let _ = child.start_kill();
        child
            .wait()
            .await
            .map_err(|e| format!("未确认进程退出：{e}"))?;
    }
    result.truncated = stdout.len() > LIMIT || stderr.len() > LIMIT;
    stdout.truncate(LIMIT);
    stderr.truncate(LIMIT);
    result.stdout = String::from_utf8_lossy(&stdout).into_owned();
    result.stderr = String::from_utf8_lossy(&stderr).into_owned();
    result.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(result)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    fn fixture(script: &str) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", script]);
        cmd
    }
    #[tokio::test]
    async fn captures_real_exit_streams_and_bounded_utf8() {
        let out = run_bounded(
            fixture("printf '测试'; printf 'err' >&2; exit 17"),
            &std::env::temp_dir(),
            Duration::from_secs(5),
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            (&*out.stdout, &*out.stderr, out.exit_code, out.status),
            ("测试", "err", Some(17), "failed")
        );
        let big = run_bounded(
            fixture("printf '%050000d' 1"),
            &std::env::temp_dir(),
            Duration::from_secs(5),
            None,
        )
        .await
        .unwrap();
        assert!(big.truncated && big.stdout.len() == LIMIT && big.exit_code == Some(0));
    }
    #[tokio::test]
    async fn stop_and_timeout_terminate_child_group() {
        let tmp = std::env::temp_dir().join(format!("devnote-stop-{}", rand::random::<u64>()));
        std::fs::create_dir(&tmp).unwrap();
        for stop in [true, false] {
            let (tx, rx) = watch::channel(false);
            if stop {
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    tx.send(true).unwrap();
                });
            }
            let out = run_bounded(
                fixture("printf started; (sleep 0.45; printf leak > orphan) & wait"),
                &tmp,
                Duration::from_millis(180),
                Some(rx),
            )
            .await
            .unwrap();
            assert_eq!(out.status, if stop { "cancelled" } else { "timeout" });
            assert_eq!(out.exit_code, None);
            assert_eq!(out.stdout, "started");
        }
        tokio::time::sleep(Duration::from_millis(550)).await;
        assert!(!tmp.join("orphan").exists());
        std::fs::remove_dir(tmp).unwrap();
    }
}
