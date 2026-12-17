# Wave-Grouped Tasks — `hermes-acp-embedded-react-cutover`

> 规则：同一 Wave 内标注 `Parallel: Yes` 的任务文件集合严格互不相交；每个任务遵循 `tdd-red -> tdd-green` 闭环。

---

## Wave 1: 离线打包脚本与 Rust 进程/ACP 协议底层契约

- [ ] T-001: 抽离公共进程工具并实现 Hermes 离线运行时定位与打包脚本
  - **ACs**: AC-1
  - **Baseline**: 离线内置 Hermes 运行时（DEC-001）
  - **Files**: `src-tauri/src/process_util.rs`, `src-tauri/src/hermes_bridge/runtime.rs`, `scripts/bundle-hermes-runtime.ps1`, `scripts/bundle-hermes-runtime.sh`, `src-tauri/resources/hermes-runtime/README.md`, `src-tauri/tauri.conf.json`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml --lib hermes_bridge::runtime`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [ ] T-002: 实现 ACP JSON-RPC 2.0 协议编解码与 Hermes 关键不变量校验
  - **ACs**: AC-1, AC-2, AC-3
  - **Baseline**: ACP 协议契约（DEC-002）
  - **Files**: `src-tauri/src/hermes_bridge/protocol.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml --lib hermes_bridge::protocol`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [ ] T-003: 实现 Hermes `config.yaml` / `.env` 安全读写与脱敏管理模块
  - **ACs**: AC-3
  - **Baseline**: Settings / Skills / Memory / MCP 配置后端（DEC-004）
  - **Files**: `src-tauri/src/hermes_bridge/config.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml --lib hermes_bridge::config`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

---

## Wave 2: Rust `HermesAcpManager` 并发运行时与旧引擎彻底清理

- [ ] T-004: 实现 `HermesAcpManager` 多会话并发托管、反向权限审批回调与 Mock ACP 集成测试
  - **ACs**: AC-1, AC-2, AC-3
  - **Baseline**: 多会话并发运行时（DEC-002 / DEC-003 / DEC-004）
  - **Files**: `src-tauri/src/hermes_bridge/mod.rs`, `src-tauri/src/hermes_bridge/manager.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml --lib hermes_bridge::manager`
  - **Depends on**: T-001, T-002, T-003
  - **Parallel**: No

- [ ] T-005: 接入 `commands/hermes_chat.rs`、`web_server.rs` 并彻底移除旧 `ai_engine.rs` 与旧面试/简历后端模块
  - **ACs**: AC-2, AC-3, AC-4, AC-6
  - **Baseline**: 删除 `ai_engine.rs` / `interview.rs` / `interviewers.rs` / `resume.rs`，保留 Git/RAG/SSH/Browser/IM/ProjectCheck
  - **Files**: `src-tauri/src/commands/hermes_chat.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/web_server.rs`, `src-tauri/src/commands/providers.rs`, `src-tauri/src/commands/ssh.rs`, `src-tauri/src/commands/browser_im.rs`, `src-tauri/src/commands/project_check.rs`, `src-tauri/src/ai_core/mcp_pool.rs`, `src-tauri/src/ai_core/runner.rs`, `src-tauri/src/ai_engine.rs` (delete), `src-tauri/src/commands/interview.rs` (delete), `src-tauri/src/commands/interviewers.rs` (delete), `src-tauri/src/commands/resume.rs` (delete)
  - **Verify**: `cargo check --manifest-path src-tauri/Cargo.toml --tests && cargo test --manifest-path src-tauri/Cargo.toml --lib`
  - **Depends on**: T-004
  - **Parallel**: No

---

## Wave 3: React 19 + Tailwind CSS + shadcn/ui + Zustand 基础设施与核心渲染器

- [ ] T-006: 完成前端工程从 Vue 3 到 React 19 + Tailwind CSS + shadcn/ui + Zustand 切换与旧 Vue 视图彻底清理
  - **ACs**: AC-4, AC-6
  - **Baseline**: 移除 Vue/ElementPlus、12 个旧视图、`DesktopPet`、`OfficeStudioModal`（DEC-005 / DEC-006）
  - **Files**: `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `tailwind.config.js`, `src/index.css`, `src/lib/utils.ts`, `src/lib/ipc.ts`, `src/components/ui/*`, `src/stores/uiStore.ts`, `src/main.tsx` (and delete legacy `src/**/*.vue`)
  - **Verify**: `npx tsc --noEmit`
  - **Depends on**: T-005
  - **Parallel**: No

- [ ] T-007: 实现 `runtimeSessionStore` 多会话并发状态机与事件路由（含自动化单测）
  - **ACs**: AC-2, AC-3
  - **Baseline**: `AssistantWorkspaceView` 多会话并发核心状态迁移
  - **Files**: `src/stores/runtimeSessionStore.ts`, `tests/runtimeSessionStore.test.ts`
  - **Verify**: `npx vitest run tests/runtimeSessionStore.test.ts`
  - **Depends on**: T-006
  - **Parallel**: Yes (disjoint files)

- [ ] T-008: 实现原生 `MarkdownRenderer` + `MermaidBlock` SVG 渲染器（主题联动/语法容错/缩放查看/源码切换/导出 SVG 及单测）
  - **ACs**: AC-5
  - **Baseline**: 修复「图表未预览 · 查看源码」空白缺陷（DEC-008）
  - **Files**: `src/components/markdown/MarkdownRenderer.tsx`, `src/components/markdown/MermaidBlock.tsx`, `tests/mermaidBlock.test.tsx`
  - **Verify**: `npx vitest run tests/mermaidBlock.test.tsx`
  - **Depends on**: T-006
  - **Parallel**: Yes (disjoint files)

---

## Wave 4: React 核心业务工作台、扩展中心、知识库、设置页与全局抽屉

- [ ] T-009: 实现多会话 AI 工作台（`WorkbenchPage` + 会话侧栏 + 流式消息与权限审批卡片 + Codex Diff 审查与行内评论 + Worktree/Harness + 底部折叠终端 `Ctrl+J`）
  - **ACs**: AC-2, AC-3, AC-4, AC-5
  - **Baseline**: KEEP `AssistantWorkspaceView.vue`, `ModelSwitcher.vue`, 底部折叠终端
  - **Files**: `src/features/workbench/WorkbenchPage.tsx`, `src/features/workbench/SessionSidebar.tsx`, `src/features/workbench/ChatStream.tsx`, `src/features/workbench/PermissionApprovalCard.tsx`, `src/features/workbench/DiffReviewPanel.tsx`, `src/features/workbench/TerminalDock.tsx`, `src/features/workbench/ModelSwitcher.tsx`
  - **Verify**: `npx tsc --noEmit`
  - **Depends on**: T-007, T-008
  - **Parallel**: Yes (disjoint files)

- [ ] T-010: 实现知识库（`KnowledgePage`）与扩展中心（`ExtensionsPage`: Skills / Memory / MCP）
  - **ACs**: AC-4
  - **Baseline**: KEEP `KnowledgeView.vue`, Memory/Skills/MCP 管理器
  - **Files**: `src/features/knowledge/KnowledgePage.tsx`, `src/features/extensions/ExtensionsPage.tsx`
  - **Verify**: `npx tsc --noEmit`
  - **Depends on**: T-007
  - **Parallel**: Yes (disjoint files)

- [ ] T-011: 实现 AI 设置页（`SettingsPage`: Hermes 健康状态/Providers/权限模式/轮次上限/脱敏/主题）与全局抽屉（SSH PTY / IM Bridge / Built-in Browser）
  - **ACs**: AC-3, AC-4
  - **Baseline**: KEEP `AiSettingsView.vue`, SSH PTY, IM Bridge, Built-in Browser Drawer
  - **Files**: `src/features/settings/SettingsPage.tsx`, `src/features/ssh/SshDrawer.tsx`, `src/features/im-bridge/ImBridgeDrawer.tsx`, `src/features/browser/BrowserDrawer.tsx`
  - **Verify**: `npx tsc --noEmit`
  - **Depends on**: T-007
  - **Parallel**: Yes (disjoint files)

---

## Wave 5: 顶层壳装配、清理失效旧测试与全量编译/验收门禁

- [ ] T-012: 装配 `src/App.tsx` 顶层导航壳、清理旧 Vue 失效测试并跑通全量 Rust + React 编译与自动化测试门禁
  - **ACs**: AC-1, AC-2, AC-3, AC-4, AC-5, AC-6
  - **Baseline**: 全部 KEEP 模块端到端可达 + 零旧 Vue 残留
  - **Files**: `src/App.tsx`, `tests/` (cleanup obsolete Vue-only tests)
  - **Verify**: `cargo check --manifest-path src-tauri/Cargo.toml --tests && cargo test --manifest-path src-tauri/Cargo.toml --lib && npx tsc --noEmit && npm run build && npx vitest run`
  - **Depends on**: T-009, T-010, T-011
  - **Parallel**: No
