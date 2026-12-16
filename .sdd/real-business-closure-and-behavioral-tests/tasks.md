# Tasks — real-business-closure-and-behavioral-tests

- [x] T-001: 补齐 `web_server.rs` 缺失的 15 个 Web 端业务命令分发路由（含 KV 读写与源码分析）
  - **ACs**: AC-5, AC-4
  - **Files**: `tests/sdd-real-business-behavior.test.mjs`, `src-tauri/src/web_server.rs`
  - **Verify**: `node --test tests/sdd-real-business-behavior.test.mjs`
  - **Depends on**: None

- [x] T-002: 修复 `browser_run_automation` 消除未知动作假通过，并新增 `http_request` 自定义 HTTP 实测（前后端）
  - **ACs**: AC-2
  - **Files**: `tests/sdd-real-business-behavior.test.mjs`, `src-tauri/src/commands.rs`, `src/api/tauri.ts`, `src/utils/builtinBrowserStore.ts`, `src/components/BuiltinBrowserDrawer.vue`
  - **Verify**: `node --test tests/sdd-real-business-behavior.test.mjs`
  - **Depends on**: None

- [x] T-003: 在 `ai_engine.rs` Agent 工具循环中正式注册 `browser_fetch` 与 `mcp_call_tool` 真实工具
  - **ACs**: AC-3
  - **Files**: `tests/sdd-real-business-behavior.test.mjs`, `src-tauri/src/ai_engine.rs`, `src-tauri/src/commands.rs`
  - **Verify**: `node --test tests/sdd-real-business-behavior.test.mjs`
  - **Depends on**: T-002

- [x] T-004: 打通微信 / QQ 真闭环（`web_server.rs` 入站指令路由 + AI 回复 + 自动回发；`ImBridgeModal.vue` 模拟器真调 AI）
  - **ACs**: AC-1
  - **Files**: `tests/sdd-real-business-behavior.test.mjs`, `src-tauri/src/commands.rs`, `src-tauri/src/web_server.rs`, `src/components/ImBridgeModal.vue`
  - **Verify**: `node --test tests/sdd-real-business-behavior.test.mjs`
  - **Depends on**: T-001

- [x] T-005: 打通跨端远程审批真闭环（`remoteApprovalStore` 载荷/已执行标记 + `AssistantWorkspaceView` / `SshManagerModal` 触发端 + `RemoteApprovalBar` 跨端回调）
  - **ACs**: AC-4
  - **Files**: `tests/sdd-real-business-behavior.test.mjs`, `src/utils/remoteApprovalStore.ts`, `src/components/RemoteApprovalBar.vue`, `src/views/AssistantWorkspaceView.vue`, `src/components/SshManagerModal.vue`
  - **Verify**: `node --test tests/sdd-real-business-behavior.test.mjs`
  - **Depends on**: T-001

- [x] T-006: 完善真实行为与本地 HTTP 靶机测试套件，全量回归 67+ 测试与生产构建 `npm run build`
  - **ACs**: AC-6
  - **Files**: `tests/sdd-real-business-behavior.test.mjs`
  - **Verify**: `node --test tests/sdd-*.test.mjs && npm run build`
  - **Depends on**: T-001, T-002, T-003, T-004, T-005
