# TDD Log — real-business-closure-and-behavioral-tests

## T-001 — 补齐 `web_server.rs` 缺失的 Web 端业务命令分发路由
- **RED**: `node --test tests/sdd-real-business-behavior.test.mjs` — FAILED (expected): `web_server.rs dispatch_command` 缺少 17 个非桌面独占业务命令（含 `sync_web_kv_get`, `sync_web_kv_set`, `ai_optimize_resume`, `ai_scan_project_item` 等）。
- **GREEN**: 在 `src-tauri/src/web_server.rs` 补齐全部 17 个业务命令分发分支（含 KV 读写、简历优化/生成、项目扫描/架构分析、刷题评估、知识库导入、本地文本读写），`node --test tests/sdd-real-business-behavior.test.mjs` — PASSED (1/1)。

## T-002 — 修复 `browser_run_automation` 未知动作假通过并新增 `http_request`
- **RED**: `node --test tests/sdd-real-business-behavior.test.mjs` — FAILED (expected): `browser_run_automation` 存在未知动作 `other => ok: true` 假通过且缺少 `http_request` 分支与前端自定义 HTTP 步骤。
- **GREEN**: 修复 `commands.rs`（未知动作强制 `all_ok = false` + `ok: false`，新增 `http_request` 并动态更新 `current_status`/`text_content`），同步扩展 `BrowserTestAction`、`builtinBrowserStore.ts`、`tauri.ts` 与 `BuiltinBrowserDrawer.vue`。`node --test tests/sdd-real-business-behavior.test.mjs` — PASSED (2/2)。

## T-003 — 在 `ai_engine.rs` Agent 工具循环中正式注册 `browser_fetch` 与 `mcp_call_tool`
- **RED**: `node --test tests/sdd-real-business-behavior.test.mjs` — FAILED (expected): `openai_workspace_tools_schema` 未注册 `browser_fetch` / `mcp_call_tool`，且工具执行循环未调度真实 HTTP/MCP 调用。
- **GREEN**: 在 `src-tauri/src/ai_engine.rs` 正式注册 `browser_fetch` 与 `mcp_call_tool` Schema，新增 `async fn execute_async_agent_tool` 显式拦截 `javascript:`/`file:`/`data:` 并真实调用 `crate::commands::browser_fetch_page` 与 `crate::commands::call_mcp_tool`，同时接入主 Agent 与子 Agent 循环。`node --test tests/sdd-real-business-behavior.test.mjs` — PASSED (3/3)。

## T-004 — 打通微信 / QQ 真闭环（入站指令路由 + AI 回复 + 自动回发 + 模拟器真调 AI）
- **RED**: `node --test tests/sdd-real-business-behavior.test.mjs` — FAILED (expected): `web_server.rs` webhook 仅回显无指令路由与真实 AI 回复，`ImBridgeModal.vue` 存在硬编码假回复。
- **GREEN**: 将 `load_active_runtime_provider` 设为 `pub(crate)`，在 `web_server.rs` `/api/im/webhook/{wechat|qq}` 实现 `/projects`、`/project`、`/general`、`/sessions`、`/session`、`/new`、`/status` 路由、真实 `ai_engine::chat_complete` 回复、`im_send_message` 自动回发与 `inbound`/`outbound` 双向日志；将 `ImBridgeModal.vue` 模拟器改为异步真实调用 `tauriApi.projectChatWorkspace`。`node --test tests/sdd-real-business-behavior.test.mjs` — PASSED (4/4)。

## T-005 — 打通跨端远程审批真闭环（载荷/已执行标记 + 触发端 + 跨端回调执行）
- **RED**: `node --test tests/sdd-real-business-behavior.test.mjs` — FAILED (expected): `remoteApprovalStore.ts` 缺少 `markApprovalExecuted` / `listApprovedUnexecutedApprovals` 及 `payload` 字段，触发端与回调执行未打通。
- **GREEN**: 扩展 `remoteApprovalStore.ts`（`payload`、`executed`、`executedAt`、`executionResult`、`markApprovalExecuted`、`listApprovedUnexecutedApprovals`），在 `RemoteApprovalBar.vue` 派发 `devnote:approval-resolved` 并轮询未执行批准项，在 `AssistantWorkspaceView.vue` 与 `SshManagerModal.vue` 接入"推送跨端审批"与批准后真实执行回调。`node --test tests/sdd-real-business-behavior.test.mjs` — PASSED (5/5)。

## T-006 — 完善真实行为与本地 HTTP 靶机测试套件 + 全量回归与生产构建
- **GREEN**: 在 `tests/sdd-real-business-behavior.test.mjs` 补充 `T-006a`（真实编译执行 `contextInspector`、`gitWorkspaceStore`、`assistantStore`、`projectStore`、`resumeChatHistory`，并顺带修复 `isSensitiveMentionPath` 未拦截 `*.env` 结尾文件的真实隐患）与 `T-006b`（本地真实 Node HTTP 靶机覆盖 `GET/POST/PUT/DELETE/404/500`）。全量 `node --test tests/sdd-*.test.mjs` — **79/79 PASSED**，`npm run build` 0 错误通过。
