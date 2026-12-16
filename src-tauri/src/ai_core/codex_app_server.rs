//! Capability-only bridge to Codex's app-server. There is no paid model turn in
//! this build: the pinned local protocol's read-only sandbox is not repo-read-only.
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

const MAX_FRAME_BYTES: usize = 256 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);
const BUNDLED_CODEX: &str =
    "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex";

pub(crate) struct Probe {
    pub version: String,
    pub authorization_required: bool,
}

struct ProbeDirectory {
    root: PathBuf,
    home: PathBuf,
    project: PathBuf,
}

impl ProbeDirectory {
    fn new() -> Result<Self, String> {
        let root = std::env::temp_dir().join(format!(
            "devnote-codex-probe-{:032x}",
            rand::random::<u128>()
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&root)
            .map_err(|_| "无法创建 Codex 隔离探针目录")?;
        let directory = Self {
            home: root.join("home"),
            project: root.join("project"),
            root,
        };
        fs::create_dir(&directory.home).map_err(|_| "无法创建隔离 CODEX_HOME")?;
        fs::create_dir(&directory.project).map_err(|_| "无法创建空白样例工程目录")?;
        // Avoid using the OS keychain or inheriting analytics/configuration.
        fs::write(
            directory.home.join("config.toml"),
            concat!(
                "cli_auth_credentials_store = \"file\"\n",
                "approval_policy = \"never\"\n",
                "sandbox_mode = \"read-only\"\n",
                "[analytics]\n",
                "enabled = false\n"
            ),
        )
        .map_err(|_| "无法配置隔离探针")?;
        Ok(directory)
    }

    fn command(&self, executable: &Path) -> Command {
        let mut cmd = Command::new(executable);
        cmd.env_clear()
            .current_dir(&self.project)
            .envs(
                [
                    "HOME",
                    "CFFIXED_USER_HOME",
                    "CODEX_HOME",
                    "XDG_CONFIG_HOME",
                    "XDG_CACHE_HOME",
                    "XDG_DATA_HOME",
                ]
                .into_iter()
                .map(|name| (name, &self.home)),
            )
            .env("TMPDIR", &self.root)
            .env("PATH", "/usr/bin:/bin")
            .env("GIT_TERMINAL_PROMPT", "0");
        cmd
    }
}

impl Drop for ProbeDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct AppServer {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    frame: Vec<u8>,
    next_request: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Initialized {
    user_agent: String,
    codex_home: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    account: Option<Value>,
    requires_openai_auth: bool,
}

#[derive(Deserialize)]
struct StartedThread {
    thread: Thread,
    sandbox: Value,
    #[serde(rename = "approvalPolicy")]
    approval_policy: String,
}

#[derive(Deserialize)]
struct Thread {
    id: String,
    cwd: PathBuf,
    ephemeral: bool,
}

impl AppServer {
    fn spawn(mut cmd: Command) -> Result<Self, String> {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|_| "无法启动本机 Codex App Server")?;
        Ok(Self {
            input: child.stdin.take().ok_or("Codex 缺少标准输入")?,
            output: BufReader::new(child.stdout.take().ok_or("Codex 缺少标准输出")?),
            child,
            frame: Vec::new(),
            next_request: 1,
        })
    }

    async fn send(&mut self, value: Value) -> Result<(), String> {
        let mut line = serde_json::to_vec(&value).map_err(|_| "无法编码 Codex 协议请求")?;
        if line.len() > MAX_FRAME_BYTES {
            return Err("Codex 协议请求超限".into());
        }
        line.push(b'\n');
        self.input
            .write_all(&line)
            .await
            .map_err(|_| "Codex 协议输入已关闭".to_string())
    }

    // Keep incomplete frames in self so cancelling a read cannot discard half a JSON line.
    async fn receive(&mut self) -> Result<Value, String> {
        loop {
            let buf = self
                .output
                .fill_buf()
                .await
                .map_err(|_| "读取 Codex 协议失败")?;
            if buf.is_empty() {
                return Err("Codex App Server 提前退出".into());
            }
            let newline = buf.iter().position(|byte| *byte == b'\n');
            let n = newline.map_or(buf.len(), |pos| pos + 1);
            if self.frame.len() + n > MAX_FRAME_BYTES {
                return Err("Codex 协议响应超限".into());
            }
            self.frame.extend_from_slice(&buf[..n]);
            self.output.consume(n);
            if newline.is_some() {
                let value = serde_json::from_slice(&self.frame)
                    .map_err(|_| "Codex 返回了非 JSONL 协议内容".to_string());
                self.frame.clear();
                return value;
            }
        }
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<u64, String> {
        let id = self.next_request;
        self.next_request += 1;
        self.send(json!({"id":id,"method":method,"params":params}))
            .await?;
        Ok(id)
    }

    async fn deny_server_request(&mut self, message: &Value) -> Result<bool, String> {
        let (Some(id), Some(method)) = (
            message.get("id"),
            message.get("method").and_then(Value::as_str),
        ) else {
            return Ok(false);
        };
        if !(id.is_string() || id.is_i64() || id.is_u64()) {
            return Err("Codex 发出了无效的审批请求标识".into());
        }
        let answer = match method {
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                json!({"id":id,"result":{"decision":"decline"}})
            }
            _ => {
                json!({"id":id,"error":{"code":-32601,"message":"请求未授权：连接探针不执行工具"}})
            }
        };
        self.send(answer).await?;
        Ok(true)
    }

    async fn call<T: serde::de::DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<T, String> {
        let id = self.request(method, params).await?;
        loop {
            let response = self.receive().await?;
            if self.deny_server_request(&response).await? {
                continue;
            }
            if response["id"].as_u64() == Some(id) {
                if response.get("error").is_some() {
                    // Don't retain upstream errors: they may contain paths or provider details.
                    return Err(format!("当前 Codex App Server 拒绝 {method}"));
                }
                return serde_json::from_value(response["result"].clone())
                    .map_err(|_| format!("当前 Codex App Server 的 {method} 协议不兼容"));
            }
        }
    }

    async fn initialize(&mut self, home: &Path) -> Result<String, String> {
        let response: Initialized = self.call("initialize", json!({
            "clientInfo": {"name":"devnote_workbench","title":"DevNote Studio","version":env!("CARGO_PKG_VERSION")}
        })).await?;
        if response.codex_home.canonicalize().ok().as_deref() != home.canonicalize().ok().as_deref()
            || !home.is_dir()
        {
            return Err("Codex 未使用隔离配置目录，已停止".into());
        }
        let version = response
            .user_agent
            .strip_prefix("devnote_workbench/")
            .and_then(|rest| rest.split_ascii_whitespace().next())
            .filter(|v| {
                !v.is_empty()
                    && v.len() < 45
                    && v.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
            })
            .ok_or("无法确认 Codex App Server 版本")?;
        self.send(json!({"method":"initialized"})).await?;
        Ok(version.to_string())
    }

    async fn open_empty_thread(&mut self, selected_project: &Path) -> Result<Thread, String> {
        let project = selected_project
            .canonicalize()
            .map_err(|_| "样例项目目录无效")?;
        if !project.is_dir() {
            return Err("样例项目不是目录".into());
        }
        let reply: StartedThread = self
            .call(
                "thread/start",
                json!({
                    "cwd":project,
                    "sandbox":"read-only",
                    "approvalPolicy":"never",
                    "approvalsReviewer":"user",
                    "ephemeral":true
                }),
            )
            .await?;
        if reply.approval_policy != "never"
            || reply.sandbox["type"] != "readOnly"
            || reply.sandbox["networkAccess"] != false
            || !reply.thread.ephemeral
            || !valid_id(&reply.thread.id)
            || reply.thread.cwd != project
        {
            return Err("Codex 空线程未确认约定的目录和权限，已停止".into());
        }
        Ok(reply.thread)
    }

    async fn close(&mut self) {
        let _ = self.child.start_kill();
        let _ = timeout(Duration::from_millis(700), self.child.wait()).await;
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}

async fn capability_probe(executable: &Path) -> Result<Probe, String> {
    let fixture = ProbeDirectory::new()?;
    let mut command = fixture.command(executable);
    command.args(["app-server", "--listen", "stdio://"]);
    let mut peer = AppServer::spawn(command)?;
    let result = timeout(PROBE_TIMEOUT, async {
        let version = peer.initialize(&fixture.home).await?;
        let account: Account = peer
            .call("account/read", json!({"refreshToken":false}))
            .await?;
        if account.account.is_some() {
            return Err("隔离环境出现现有账号，已停止探测".into());
        }
        peer.open_empty_thread(&fixture.project).await?;
        Ok(Probe {
            version,
            authorization_required: account.requires_openai_auth,
        })
    })
    .await;
    peer.close().await;
    result.map_err(|_| "Codex App Server 探测超时".to_string())?
}

pub(crate) async fn probe_installed(cli_command: &str) -> Result<Probe, String> {
    // Do not run a settings field as an executable or forward arbitrary CLI arguments.
    if !cfg!(target_os = "macos") {
        return Err("当前 App Server 探针仅支持已验证的 macOS 自带版本".into());
    }
    let configured = cli_command.trim();
    if !configured.is_empty()
        && configured != "codex"
        && configured != BUNDLED_CODEX
        && configured != "/Applications/ChatGPT.app/Contents/Resources/codex-cli/bin/codex"
    {
        return Err("本机协议探针仅使用受支持的 Codex 安装，不执行自定义命令".into());
    }
    let executable = Path::new(BUNDLED_CODEX);
    if !executable.is_file() {
        return Err("没有找到受支持的本机 Codex App Server".into());
    }
    capability_probe(executable).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // The genuine binary can negotiate a protocol and instantiate a thread without
    // using account state or a model. Opt in with RUN_LOCAL_CODEX_PROBE=1.
    #[tokio::test]
    #[ignore = "uses a locally installed macOS Codex binary; no model request"]
    async fn actual_installation_starts_an_isolated_thread_without_auth_or_model() {
        assert_eq!(std::env::var("RUN_LOCAL_CODEX_PROBE").as_deref(), Ok("1"));
        let result = probe_installed("codex").await.unwrap();
        assert!(!result.version.is_empty());
        assert!(result.authorization_required);
        eprintln!(
            "Codex {}: stdio + isolated ephemeral thread + no auth; no model request",
            result.version
        );
    }

    // Test the client over a real child process, without a provider key or model.
    // This driver is deliberately test-only because the installed build cannot guarantee
    // workspace-only reads on a live turn. Do not route user requests through it.
    #[derive(Deserialize)]
    #[serde(tag = "method", content = "params")]
    enum Notification {
        #[serde(rename = "item/agentMessage/delta")]
        Message {
            #[serde(rename = "threadId")]
            thread_id: String,
            #[serde(rename = "turnId")]
            turn_id: String,
            delta: String,
        },
        #[serde(rename = "turn/completed")]
        Completed {
            #[serde(rename = "threadId")]
            thread_id: String,
            turn: Turn,
        },
    }

    #[derive(Deserialize)]
    struct Turn {
        id: String,
        status: String,
    }

    #[derive(Deserialize)]
    struct TurnStarted {
        turn: Turn,
    }

    #[derive(Debug, PartialEq)]
    enum Event {
        ReplyChunk { run_id: u128, text: String },
        ApprovalDenied { run_id: u128, action: &'static str },
        Interrupted { run_id: u128 },
    }

    async fn test_turn(
        peer: &mut AppServer,
        thread: &Thread,
        host_run_id: u128,
        mut stop: tokio::sync::watch::Receiver<bool>,
        mut emit: impl FnMut(Event),
    ) -> Result<(), String> {
        let response: TurnStarted = peer
            .call(
                "turn/start",
                json!({
                    "threadId":thread.id, "cwd":thread.cwd,
                    "input":[{"type":"text","text":"protocol fixture only","text_elements":[]}],
                    "approvalPolicy":"never",
                    "sandboxPolicy":{"type":"readOnly","networkAccess":false}
                }),
            )
            .await?;
        let turn_id = response.turn.id;
        if !valid_id(&turn_id) {
            return Err("invalid turn id".into());
        }
        let mut interrupt_id = None;
        let mut interrupt_accepted = false;
        let mut terminal = None;
        loop {
            if interrupt_accepted && terminal.as_deref() == Some("interrupted") {
                emit(Event::Interrupted {
                    run_id: host_run_id,
                });
                return Ok(());
            }
            let frame = tokio::select! {
                biased;
                _ = async {
                    if !*stop.borrow() { stop.wait_for(|stopped| *stopped).await.ok().map(drop); }
                    if !*stop.borrow() { std::future::pending::<()>().await; }
                }, if interrupt_id.is_none() => {
                    interrupt_id = Some(peer.request("turn/interrupt", json!({
                        "threadId":thread.id, "turnId":turn_id
                    })).await?);
                    continue;
                }
                reply = peer.receive() => reply?,
            };
            if frame["id"]
                .as_u64()
                .is_some_and(|id| Some(id) == interrupt_id)
                && frame.get("method").is_none()
            {
                interrupt_accepted = frame.get("result").is_some();
                if !interrupt_accepted {
                    return Err("interrupt rejected".into());
                }
                continue;
            }
            if peer.deny_server_request(&frame).await? {
                if frame["params"]["threadId"] == thread.id && frame["params"]["turnId"] == turn_id
                {
                    let action = match frame["method"].as_str() {
                        Some("item/commandExecution/requestApproval") => Some("command"),
                        Some("item/fileChange/requestApproval") => Some("write"),
                        _ => None,
                    };
                    if let Some(action) = action {
                        emit(Event::ApprovalDenied {
                            run_id: host_run_id,
                            action,
                        });
                    }
                }
                continue;
            }
            match serde_json::from_value::<Notification>(frame) {
                Ok(Notification::Message {
                    thread_id,
                    turn_id: current,
                    delta,
                }) if thread_id == thread.id && current == turn_id && interrupt_id.is_none() => {
                    emit(Event::ReplyChunk {
                        run_id: host_run_id,
                        text: delta,
                    });
                }
                Ok(Notification::Completed { thread_id, turn })
                    if thread_id == thread.id && turn.id == turn_id =>
                {
                    terminal = Some(turn.status);
                    if terminal.as_deref() != Some("interrupted") {
                        return Err("expected interrupted terminal state".into());
                    }
                }
                _ => {}
            }
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stdio_scope_rejects_unapproved_requests_and_interrupts_only_matching_turn() {
        use tokio::sync::watch;
        let fixture = ProbeDirectory::new().unwrap();
        let python = ["/opt/homebrew/bin/python3", "/usr/bin/python3"]
            .into_iter()
            .find(|p| Path::new(p).is_file())
            .expect("a local Python 3 installation for stdio fixture");
        let mut command = fixture.command(Path::new(python));
        command.args(["-u","-c",r#"
import json, os, sys
def recv():
    line = sys.stdin.readline()
    assert line
    return json.loads(line)
def emit(**msg): print(json.dumps(msg),flush=True)
def reply(req, value): emit(id=req['id'],result=value)
init=recv(); assert init['method']=='initialize'
reply(init, {'userAgent':'devnote_workbench/fixture-1.0','codexHome':os.environ['CODEX_HOME']})
assert recv()['method']=='initialized'
req=recv(); assert req['method']=='thread/start'
params=req['params']
assert os.getcwd()==params['cwd'] and params['ephemeral'] and params['approvalPolicy']=='never'
assert 'OPENAI_API_KEY' not in os.environ
reply(req, {'thread':{'id':'thread-A','cwd':params['cwd'],'ephemeral':True},'approvalPolicy':'never','sandbox':{'type':'readOnly','networkAccess':False}})
r=recv(); assert r['method']=='turn/start' and r['params']['threadId']=='thread-A' and r['params']['cwd']==params['cwd']
assert r['params']['sandboxPolicy']=={'type':'readOnly','networkAccess':False} and r['params']['approvalPolicy']=='never'
turn={'id':'turn-A','status':'inProgress'}
reply(r, {'turn':turn})
for i,method in enumerate(['item/commandExecution/requestApproval','item/fileChange/requestApproval','unexpected/tool/something','item/fileChange/requestApproval']):
    emit(id='server-'+str(i),method=method,params={'threadId':'thread-X' if i==3 else 'thread-A','turnId':'turn-A'})
    a=recv()
    assert a['id']=='server-'+str(i)
    assert (a['error']['code']==-32601 if i==2 else a['result']['decision']=='decline')
for thread,current,text in [('thread-B','turn-A','NO'),('thread-A','turn-B','NO'),('thread-A','turn-A','visible')]:
    emit(method='item/agentMessage/delta',params={'threadId':thread,'turnId':current,'itemId':'item-1','delta':text})
cancel=recv()
assert cancel['method']=='turn/interrupt' and cancel['params']=={'threadId':'thread-A','turnId':'turn-A'}
emit(method='item/agentMessage/delta',params={'threadId':'thread-A','turnId':'turn-A','itemId':'item-1','delta':'late'})
emit(method='turn/completed',params={'threadId':'thread-A','turn':{'id':'turn-B','status':'interrupted'}})
emit(method='turn/completed',params={'threadId':'thread-A','turn':{'id':'turn-A','status':'interrupted'}})
reply(cancel,{})
"#]);
        let mut peer = AppServer::spawn(command).unwrap();
        let event_log = timeout(Duration::from_secs(5), async {
            assert_eq!(peer.initialize(&fixture.home).await.unwrap(), "fixture-1.0");
            let thread = peer.open_empty_thread(&fixture.project).await.unwrap();
            let (stop, watch) = watch::channel(false);
            let mut events = Vec::new();
            test_turn(&mut peer, &thread, 123, watch, |event| {
                if matches!(event, Event::ReplyChunk { .. }) {
                    stop.send(true).unwrap();
                }
                events.push(event);
            })
            .await
            .unwrap();
            events
        })
        .await
        .unwrap();
        peer.close().await;
        assert_eq!(
            event_log,
            vec![
                Event::ApprovalDenied {
                    run_id: 123,
                    action: "command"
                },
                Event::ApprovalDenied {
                    run_id: 123,
                    action: "write"
                },
                Event::ReplyChunk {
                    run_id: 123,
                    text: "visible".into()
                },
                Event::Interrupted { run_id: 123 },
            ]
        );
    }

    #[tokio::test]
    async fn configured_shell_is_never_executed_by_test_connection() {
        let error = probe_installed("/bin/sh")
            .await
            .err()
            .expect("unexpected program allowed");
        assert!(error.contains("不执行自定义命令") || error.contains("仅支持"));
    }
}
