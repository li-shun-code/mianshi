# Decisions — real-business-closure-and-behavioral-tests

## DEC-001: 远程审批队列接入真实高危操作闭环
- **Date**: 2026-12-16
- **Context**: `RemoteApprovalBar.vue` 当前只消费 `remoteApprovalStore`，全仓库没有任何地方调用 `createApprovalRequest()`，导致该功能为无法触发的死组件。
- **Decision**: 保留并真正打通 `RemoteApprovalBar`：在 AI 待确认文档变更包含高危删除（`delete_doc`）或 SSH 一键部署执行前，支持将审批请求写入跨端共享队列（同步至 `/api/kv`）；用户在桌面端或手机局域网 Web 端批准/拒绝后，状态实时回流并驱动或取消对应操作。
- **Rejected Alternatives**: 直接移除 `RemoteApprovalBar` 组件。
- **Impact**: `src/utils/remoteApprovalStore.ts`, `src/components/RemoteApprovalBar.vue`, `src/views/AssistantWorkspaceView.vue`, `src/components/SshManagerModal.vue`, `src-tauri/src/web_server.rs`

## DEC-002: 内置浏览器自动化测试彻底消除假通过并支持自定义 HTTP 实测
- **Date**: 2026-12-16
- **Context**: `browser_run_automation` 此前对未实现的动作分支直接返回 `ok: true`（假通过），且前端仅支持固定 GET 页面抓取。
- **Decision**: 彻底移除未知动作的假通过逻辑——任何不支持的动作必须明确返回 `ok: false` 并说明原因；保留真实的 HTTP 与 Headless Chromium DOM/截图断言，并新增自定义 HTTP 请求（GET/POST/PUT/DELETE + Header/Body + 状态码/正文断言）实测能力，同时将内置浏览器抓取与断言工具注册到 AI Agent 工具循环。
- **Rejected Alternatives**: 引入 Playwright 外部驱动依赖。
- **Impact**: `src-tauri/src/commands.rs`, `src-tauri/src/ai_engine.rs`, `src/components/BuiltinBrowserDrawer.vue`, `src/utils/builtinBrowserStore.ts`

## DEC-003: 规格说明书 (spec.md) 正式锁定
- **Date**: 2026-12-16
- **Context**: 用户审阅 `real-business-closure-and-behavioral-tests/spec.md` 与 `DEC-001`/`DEC-002`。
- **Decision**: 正式确认并锁定 AC-1 ~ AC-6 规格范围，进入技术方案与原子任务拆解阶段（`sdd-plan`）。
- **Impact**: 解锁 `PLAN_DRAFTING` 阶段。

## DEC-004: 技术方案 (plan.md) 与原子任务清单 (tasks.md) 正式锁定
- **Date**: 2026-12-16
- **Context**: 用户审阅 `real-business-closure-and-behavioral-tests/plan.md` 与 `tasks.md`（T-001 ~ T-006）。
- **Decision**: 正式确认技术方案与任务顺序，进入 TDD 红绿循环开发阶段（从 T-001 开始）。
- **Impact**: 解锁 `TDD_RED` 阶段。
