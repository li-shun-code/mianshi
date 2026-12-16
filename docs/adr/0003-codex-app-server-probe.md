# ADR 0003: Codex App Server：先验协议，不扩大权限

状态：已实现本机协议探针；尚未启用 Codex App Server 模型回合。

## 决定

在模型设置现有的 Codex「测试连接」中，用本机受支持的 Codex 执行 `app-server --listen stdio://`。只用一对 JSONL 管道和一次性空白样例目录，不开监听端口、不读真实项目、不接受自定义可执行路径或参数、不读取或迁移用户账号。临时 HOME 使用文件认证存储而非系统钥匙串。

探针依次执行 `initialize` / `initialized`、`account/read`（不刷新）、`thread/start`。返回的目录与隔离目录不一致、现存认证状态出现、策略不是 `never` ＋ `readOnly` ＋禁用工具联网，都会停止。任何命令/写入审批都拒绝，其他服务器主动请求返回不支持。探测有总超时、单帧上限，流程退出关闭子进程。握手成功**不是**账号授权或模型连接成功。

## 启用门槛

以安装二进制的协议为准。macOS 验证的 0.178.0-alpha.5 会返回上述空线程权限；本版生成的 `readOnly` 类型没有限定只读范围的字段，因此不能作为「只读取所选项目」的证明。正式接入要先建立真实 OS/引擎目录约束、授权后核实账号，再以同一会话回归审批、终止与迟到消息，不能靠给 `turn/start` 填个 cwd 代替隔离。原有 Codex CLI 对话路径未被此探针替换。

## 复验

- `cargo test --manifest-path src-tauri/Cargo.toml --lib codex_app_server`：真实子进程 stdio 假服务，检查错线程/轮次不串、拒绝写入/命令及未知请求、仅中断匹配回合和过滤迟到输出；假回合只在测试编译。
- macOS 安装了支持的 ChatGPT 附带 CLI：`RUN_LOCAL_CODEX_PROBE=1 cargo test --manifest-path src-tauri/Cargo.toml --lib actual_installation_starts_an_isolated_thread_without_auth_or_model -- --ignored --nocapture`。使用真实程序和空目录，不调用模型。

接口来源：[OpenAI Codex App Server](https://learn.chatgpt.com/docs/app-server)。使用本机 `app-server generate-json-schema` 核对版本字段。
