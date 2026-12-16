# Spec — 业务真闭环修复与真实行为测试 (`real-business-closure-and-behavioral-tests`)

## Goal
修复此前审计发现的 5 处业务断层/假通过问题，让 DevNote Studio 的每一项核心能力（微信/QQ 机器人、AI 自主调用浏览器与 MCP、无假通过的浏览器实测、跨端高危操作远程审批、Web 局域网全功能访问）形成真正可运行的端到端闭环，并用真正执行业务逻辑与真实 HTTP/Store/路由的自动化行为测试取代“纯源码正则 grep 测试”。

## Non-Goals
- 不引入 Playwright/Puppeteer 等需要额外下载数百 MB 浏览器驱动的外部依赖（继续复用本机系统已有的 Chrome/Edge 或内置 HTTP 引擎）。
- 不在本轮修改桌面端打包签名流程或新增第三方云端中继服务器。
- 不破坏已有的 67 条历史回归测试与 UI 宪章规范（零紫色、零毛玻璃、零原生弹窗）。

## Requirements

### R1: 微信 / QQ 机器人真闭环（入站 → 路由/AI → 自动回发）
- `POST /api/im/webhook/{wechat|qq}` 收到外部消息后，必须根据持久化 KV 中的项目列表、会话列表与发送者绑定状态真实解析指令（`/projects`、`/project <arg>`、`/general`、`/sessions`、`/session <arg>`、`/new [title]`、`/status`）：
  - 若命中项目/会话切换或查询命令，直接更新该发送者的绑定状态并生成真实回复文本；
  - 若为普通对话消息，必须结合该发送者当前绑定的项目上下文调用真实的 `ai_engine::chat_complete` 生成 AI 回复（若未配置 AI 引擎则返回清晰的配置提示，严禁返回假占位回复）；
  - 若对应通道在 KV 配置中已启用且填写了出站 `webhookUrl`，后端必须自动调用 `im_send_message` 将回复真实回发至微信/QQ，并在响应 JSON 中返回 `reply` 与 `dispatched` 状态，同时将入站与出站日志落盘至 KV。
- 前端 `ImBridgeModal.vue` 的「调试模拟器」发送普通消息时，必须真实调用后端 AI 对话能力（`projectChatWorkspace`）返回真实回答，不再写死 `"已将消息路由至…"` 的假文本。

### R2: 内置浏览器彻底消除假通过 + 自定义 HTTP 实测
- `browser_run_automation` 遇到未支持的动作类型时，**严禁**返回 `ok: true`，必须将步骤与整体结果均置为 `ok: false` 并明确给出不支持原因。
- `browser_run_automation` 新增 `http_request` 动作（支持 `GET`/`POST`/`PUT`/`DELETE`、自定义请求头与 JSON Body），真实发起请求并把响应状态码与正文用于后续 `assert_status` / `assert_text` / `extract_text` 断言。
- 前端 `BuiltinBrowserDrawer.vue` 提供「自定义 HTTP 接口实测（方法 + Body）」能力，并将 `browser_fetch_page` 的真实状态码、耗时与响应体清晰呈现。

### R3: AI Agent 对话真能自主调用内置浏览器与 MCP 工具
- `ai_engine.rs` 的工具定义与执行循环中，必须正式注册 `browser_fetch`（调用真实 HTTP/HTML 抓取，拦截 `file://`/`javascript:`/`data:`）与 `mcp_call_tool`（支持从启用中的 MCP 服务列表按服务名+工具名真实发起 JSON-RPC 调用）。
- 用户在主对话中要求 AI 实测某 URL（如 `http://localhost:5173`）或调用已配置的 MCP 工具时，AI 能够在 Agentic 循环内直接执行工具并基于真实返回结果作答，同时在 `ToolActivityTimeline` 中实时展示工具调用过程。

### R4: 手机/桌面跨端远程审批真闭环（`RemoteApprovalBar`）
- 在 `AssistantWorkspaceView.vue` 的高危文档删除确认（含 `delete_doc`）以及 `SshManagerModal.vue` 的 SSH 一键部署确认处，提供「推送至跨端审批队列」真实触发入口，调用 `createApprovalRequest()` 并同步写入 `/api/kv`。
- `RemoteApprovalBar.vue` 批准或拒绝某条审批请求后，通过统一的事件回调（及跨端 KV 状态同步）真正触发原操作或标记已拒绝，不再是无生产端的死组件。
- `web_server.rs` 补齐 `sync_web_kv_set` / `sync_web_kv_get` 的 `/api/invoke` 路由，确保桌面端与 Web 端审批状态双向同步不报错。

### R5: Web / 手机局域网模式补齐缺失接口
- 检查 `src/api/tauri.ts` 调用的所有命令，在 `src-tauri/src/web_server.rs` 中补齐 Web 模式下安全可用的高频业务命令（包括 `ai_scan_project_directory`、`scan_local_project`、`analyze_project_architecture`、`extract_resume_attachment_text`、`sync_web_kv_get`、`sync_web_kv_set`、`ai_generate_resume`、`generate_quiz_questions`、`evaluate_quiz_answer`、`explain_quiz_followup`、`retry_last_interview_reply`、`read_local_text_file`、`save_text_file`、`import_knowledge_files`、`import_knowledge_directory`）。
- 仅对明确属于原生桌面窗口专属操作（如 `start_web_server`、`stop_web_server`、`download_and_install_update`、`open_external_url`）保留清晰说明。

### R6: 真实行为测试（拒绝“只写给自己看的正则 grep 测试”）
- 新增真实行为与端到端集成测试套件 `tests/sdd-real-business-behavior.test.mjs`：
  - 真实编译并执行核心 TS 业务模块（`imBridgeStore`、`remoteApprovalStore`、`builtinBrowserStore`、`contextInspector`、`gitWorkspaceStore`、`assistantStore`、`projectStore`、`resumeChatHistory`），验证完整状态流转、边界输入、错误恢复与跨端审批状态机；
  - 启动真实本地 Node HTTP 测试靶机服务，验证自定义 URL 规范化、安全拦截与 HTTP 契约行为；
  - 自动化校验前后端三端契约一致性：`src/api/tauri.ts` ↔ `src-tauri/src/lib.rs` ↔ `src-tauri/src/web_server.rs` 关键业务命令 100% 对齐，且 Rust 源码中不存在 `other => ok: true` 这类假通过分支。

## Edge Cases & Constraints
- **安全性**：AI Agent 新增的 `browser_fetch` 必须复用 URL 协议白名单（仅允许 `http://` / `https://`），`mcp_call_tool` 只能调用用户已启用配置的 MCP 服务；Web 端新增的文件/目录命令须保持原有路径校验。
- **兼容性**：严格遵循 `.sdd/constitution.md`（护眼钢蓝 `#336699`、零紫色、零毛玻璃、零原生弹窗、Windows 隐藏子进程黑框）。
- **无 Rust 本地工具链提示**：本机未安装 `cargo`，Rust 修改须严格保证类型签名、导入与借用检查零瑕疵，并在交付时明确标注需在 CI 或装有 Rust 的环境运行 `cargo check`。

## Acceptance Criteria
- **AC-1 (IM 真闭环)**：Given 外部 POST 到 `/api/im/webhook/wechat` 或 `/api/im/webhook/qq`，When 消息为 `/projects` 或 `/project 1`，Then 后端更新发送者绑定并返回真实项目列表/切换结果且在启用出站 Webhook 时真实回发；When 消息为普通提问，Then 后端结合当前绑定项目调用 `ai_engine::chat_complete` 返回真实 AI 回复（或明确未配置引擎提示）；前端模拟器普通提问不再输出硬编码假文本。
- **AC-2 (浏览器零假通过 + HTTP 实测)**：Given `browser_run_automation` 收到未知 action（如 `unsupported_click`），Then 返回步骤 `ok: false` 且总结果 `ok: false`；Given 收到 `http_request`（如 `POST` + JSON Body）配合 `assert_status` / `assert_text`，Then 真实发送请求并按实际响应判定 PASS/FAIL。
- **AC-3 (AI Agent 真工具调用)**：Given `ai_engine.rs` 工具定义与分发器，Then 包含 `browser_fetch` 与 `mcp_call_tool` 两个真实工具实现，且 `browser_fetch` 拒绝 `file://`/`javascript:`/`data:` 协议。
- **AC-4 (远程审批真闭环)**：Given 存在待确认高危操作（AI 删除文档或 SSH 部署），When 用户点击推送远程审批，Then `createApprovalRequest` 写入审批队列并同步 KV；When 在 `RemoteApprovalBar` 点击批准/拒绝，Then 审批状态更新并回调执行或取消对应任务。
- **AC-5 (Web 局域网接口补齐)**：Given `src/api/tauri.ts` 中的所有业务命令，Then 除明确桌面专属命令外，其余业务命令均在 `web_server.rs` 中完成真实分发，不再报“Web 模式暂未开放”。
- **AC-6 (真实行为测试与全量构建通过)**：Given 运行 `node --test tests/sdd-*.test.mjs` 与 `npm run build`，Then 新增真实行为测试与全部历史测试 100% 通过，且 `vue-tsc --noEmit && vite build` 0 错误。
