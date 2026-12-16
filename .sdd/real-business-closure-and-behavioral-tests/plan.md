# Technical Plan — 业务真闭环修复与真实行为测试 (`real-business-closure-and-behavioral-tests`)

## 1. Architecture & Data Flow

### 1.1 Web / 局域网命令补齐（AC-5）
- **文件**：`src-tauri/src/web_server.rs`
- **设计**：在 `dispatch_command()` 中补全 `src/api/tauri.ts` 已调用但此前漏接的 15 个业务命令，使 Web / 手机局域网端也能完整使用 KV 同步、项目源码分析、附件解析、简历生成、刷题评测与知识库导入能力。仅保留 `start_web_server`、`stop_web_server`、`download_and_install_update`、`open_external_url` 4 个明确属于桌面宿主窗口的命令不开放。

### 1.2 内置浏览器零假通过与自定义 HTTP 实测（AC-2）
- **后端（`src-tauri/src/commands.rs`）**：
  - 扩展 `BrowserTestAction`，增加 `method?: String`、`headers?: HashMap<String, String>`、`body?: String` 字段（全部 `#[serde(default)]` 向后兼容）。
  - 在 `browser_run_automation` 中：
    - 新增 `http_request` 分支：调用真实 `browser_fetch_page` 发起 `GET`/`POST`/`PUT`/`DELETE` 请求，用真实返回的状态码、HTML 与正文覆盖当前断言上下文，使后续 `assert_status`/`assert_text`/`extract_text` 基于该次请求的真实响应执行。
    - 修改兜底分支 `other =>`：**彻底移除 `ok: true`**，改为 `all_ok = false` 且该步 `ok: false`，`detail` 明确提示“不支持的自动化动作 `{other}`，仅支持 http_request / assert_status / assert_text / assert_selector / extract_text / wait / screenshot”。
- **前端（`src/utils/builtinBrowserStore.ts`, `src/components/BuiltinBrowserDrawer.vue`, `src/api/tauri.ts`）**：
  - `BrowserTestStep` 支持 `http_request` 动作与 `method`/`body` 字段。
  - 在 `BuiltinBrowserDrawer.vue` 自动化测试编排中支持添加 `http_request`（选择 HTTP 方法 + 输入请求体），并将真实返回状态码与文本摘录呈现给用户。

### 1.3 AI Agent 自主调用内置浏览器与 MCP 工具（AC-3）
- **文件**：`src-tauri/src/ai_engine.rs`、`src-tauri/src/commands.rs`
- **设计**：
  - 将 `commands::validate_browser_http_url`、`commands::browser_fetch_page`、`commands::call_mcp_tool` 与 `commands::scan_local_mcp_servers` 设为 `pub(crate)`（已为 `pub`），供 `ai_engine.rs` 直接复用，避免重复造轮子。
  - 在 `ai_engine.rs` 的 OpenAI function-calling 工具定义中新增两个工具：
    1. `browser_fetch(url, method?, body?)`：校验 `http://`/`https://` 白名单后直接调用 `commands::browser_fetch_page`，返回状态码、标题、正文摘录与链接列表。
    2. `mcp_call_tool(server_name, tool_name, arguments_json?)`：从本机已扫描的 MCP 配置（或用户传入的 `command`/`url`）定位对应 MCP 服务，调用 `commands::call_mcp_tool` 真实执行 JSON-RPC 并返回工具输出。
  - 在 Agentic 工具执行循环（`tc.name == "browser_fetch"` / `tc.name == "mcp_call_tool"`）中真实调度执行，并通过 `on_activity` 实时向前端推送工具轨迹。

### 1.4 微信 / QQ 机器人真闭环（AC-1）
- **后端（`src-tauri/src/web_server.rs`）**：
  - 重构 `POST /api/im/webhook/{channel}`：
    1. 从 `WebServerState` KV 读取项目列表（`mianshi.projects.v1`）、发送者绑定表（`mianshi.im.bridge.bindings.v1`）与通道配置（`mianshi.im.bridge.channels.v1`）。
    2. 实现后端指令路由函数 `handle_im_command_or_chat(...)`：
       - 支持 `/projects`、`/project <序号|名称>`、`/general`、`/status`、`/sessions`、`/new [title]`，命中时直接更新发送者绑定并落盘 KV。
       - 普通消息时，结合发送者当前绑定的项目信息（名称、角色、本地目录）调用 `commands::run_im_ai_reply(&db, &crypto, project_name, project_dir, &text)`（内部复用 `ai_engine::chat_complete`），若未配置 AI 引擎则返回清晰引导文案。
    3. 检查对应通道（`wechat` / `qq`）是否 `enabled == true` 且配置了非空 `webhookUrl`；若是，自动调用 `commands::im_send_message(...)` 真实回发给外部群/用户，并将 `inbound` + `outbound` 两条日志写入 `mianshi.im.bridge.logs.v1`。
    4. HTTP 响应返回 `{ ok: true, channel, senderId, received, reply, dispatched, dispatchMessage }`。
- **前端（`src/components/ImBridgeModal.vue`）**：
  - 模拟器发送普通消息时改为 `async` 调用真实 `tauriApi.projectChatWorkspace(...)`，流式/等待完成后将真实 AI 回复写入日志（出错时展示真实报错而非硬编码假文本）。

### 1.5 手机/桌面跨端远程审批真闭环（AC-4）
- **Store（`src/utils/remoteApprovalStore.ts`）**：
  - 为 `RemoteApprovalItem` 增加可选 `payload?: Record<string, unknown>` 与 `executed?: boolean` 字段，支持 `markApprovalExecuted(id)`。
- **生产端**：
  - `src/views/AssistantWorkspaceView.vue`：在待确认文档变更卡片（特别是含 `delete_doc` 高危删除时）新增「推送跨端审批」按钮，调用 `createApprovalRequest({ actionType: 'workspace_write', title, summary, payload: { projectId, msgIdx } })` 并立即调用 `tauriApi.syncWebKvSet` 同步至后端 KV；监听 `window` 的 `devnote:remote-approval-resolved` 事件，当审批结果为 `approved` 时自动应用该变更批次并标记已执行。
  - `src/components/SshManagerModal.vue`：在 SSH 一键部署操作区新增「推送跨端审批」按钮，写入 `actionType: 'ssh_deploy'` 请求并同步 KV；监听 `devnote:remote-approval-resolved` 事件，审批通过后自动触发 `runDeploy()`。
- **消费端（`src/components/RemoteApprovalBar.vue`）**：
  - 点击「批准执行」或「拒绝」后更新本地与 `/api/kv`，并通过 `window.dispatchEvent(new CustomEvent('devnote:remote-approval-resolved', { detail: { item, decision } }))` 实时回调生产端；同时在定时轮询 `/api/kv` 发现其他端（如手机端）已批准待执行任务时，也触发 `devnote:remote-approval-resolved` 实现真正跨端驱动。

### 1.6 真实行为测试套件（AC-6）
- **文件**：`tests/sdd-real-business-behavior.test.mjs`
- **测试内容**：
  1. 实时编译并运行 `imBridgeStore.ts`、`remoteApprovalStore.ts`、`builtinBrowserStore.ts`、`contextInspector.ts`、`gitWorkspaceStore.ts`、`assistantStore.ts`，断言真实状态流转（项目切换、会话新建、跨端审批创建→批准→标记已执行、危险 URL 协议拦截、敏感文件拦截）。
  2. 启动本机真实 `node:http` 靶机服务（随机端口），真实测试 GET/POST 响应、状态码与文本契约。
  3. 三端接口契约自动化校验：`src/api/tauri.ts` ↔ `src-tauri/src/lib.rs` ↔ `src-tauri/src/web_server.rs` 业务命令全对齐（仅允许 4 个桌面宿主命令例外）。
  4. 零假通过守卫：断言 `commands.rs` 的 `browser_run_automation` 不含未知动作返回 `ok: true` 的分支，断言 `ImBridgeModal.vue` 不含硬编码假路由文本，断言 `ai_engine.rs` 已注册 `browser_fetch` 与 `mcp_call_tool`，断言 `createApprovalRequest` 在前端组件中被真实调用。

## 2. Target Files
- `src-tauri/src/web_server.rs`
- `src-tauri/src/commands.rs`
- `src-tauri/src/ai_engine.rs`
- `src/api/tauri.ts`
- `src/utils/builtinBrowserStore.ts`
- `src/utils/remoteApprovalStore.ts`
- `src/components/BuiltinBrowserDrawer.vue`
- `src/components/ImBridgeModal.vue`
- `src/components/RemoteApprovalBar.vue`
- `src/components/SshManagerModal.vue`
- `src/views/AssistantWorkspaceView.vue`
- `tests/sdd-real-business-behavior.test.mjs`

## 3. Constitution Alignment
- **UI 红线**：零紫色系、零 `backdrop-blur`、零原生 `alert`/`confirm`/`prompt`，统一使用 Element Plus 与 `#336699` 钢蓝主色。
- **安全红线**：`browser_fetch` 强制校验 `http://`/`https://`；`mcp_call_tool` 仅限已配置服务；Rust 路径避免对不可信输入使用 `.unwrap()`；Windows 子进程继续隐藏控制台窗口。
- **验证命令**：`node --test tests/sdd-*.test.mjs` 与 `npm run build`（`vue-tsc --noEmit && vite build`）；Rust 变更按严格类型签名编写，交付时明确提示 CI / 本地 Rust 环境执行 `cargo check --manifest-path src-tauri/Cargo.toml`。
