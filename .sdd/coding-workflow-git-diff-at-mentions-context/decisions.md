# Decisions — coding-workflow-git-diff-at-mentions-context

## DEC-001: 选择方案 A（编码工作流闭环增强包）作为本轮迭代范围
- **Date**: 2026-12-16
- **Context**: 对比 Hermes Agent、T3 Code、OpenCode、Goose 等开源标杆后，提出方案 A、方案 B、方案 C。
- **Decision**: 用户初步选择方案 A。
- **Rejected Alternatives**: 方案 B、方案 C。
- **Impact**: 后续被 DEC-002 扩展。

## DEC-002: 全量合并方案 A + B + C 一次性完整交付（Supersedes DEC-001 范围限制）
- **Date**: 2026-12-16
- **Context**: 用户在规格确认环节明确指示「都给我做 不止一块」，要求一次性补齐方案 A（Git Diff/Checkpoint/Worktree + `@文件` 引用 + 上下文透视）、方案 B（MCP 真连通执行引擎 `tools/list` & `tools/call`）与方案 C（技能一键自沉淀 + SSH 远程文件浏览器 + 手机端远程审批优化）。
- **Decision**: 锁定全量 A + B + C 需求规格，直接进入技术设计（Plan）与 TDD 逐任务实现，全部完成后执行全量测试与生产构建验证。
- **Rejected Alternatives**: 仅做单一模块。
- **Impact**: 扩展 `spec.md` 至 AC-1..AC-9，涵盖 Rust 后端 Git/MCP/SSH-FS 命令、前端状态与 UI 组件、移动端远程审批适配及全量自动化测试。

## DEC-003: 追加模块 D — 内置浏览器与真实自动化测试调用引擎
- **Date**: 2026-12-16
- **Context**: 用户补充要求「还需要自带内置浏览器 能自己实际测试调用」。
- **Decision**: 新增 Rust 后端 `browser_fetch_page`（真实 HTTP/DOM 抓取与链接解析）和 `browser_run_automation`（自动探测本机 Chrome/Chromium/Edge/Node 或降级 HTTP 断言引擎，支持 `goto`/`assert_status`/`assert_text`/`assert_selector`/`eval`/`screenshot` 等真实步骤执行），前端新增 `builtinBrowserStore.ts` 与 `BuiltinBrowserDrawer.vue`（支持实时预览、视口切换、测试用例编排执行、结果发送给 AI 分析及 `/browser` 命令）。
- **Rejected Alternatives**: 仅放一个静态 iframe 无法实测跨域页面或断言。
- **Impact**: 新增 AC-10、AC-11。

## DEC-004: 追加模块 E — 微信 / QQ 接入、项目维度对话与命令切换项目/会话
- **Date**: 2026-12-16
- **Context**: 用户补充要求「还需要支持接入微信 qq 支持以项目纬度对话 支持通过命令切换不同项目」「支持不同切换不同项目和会话」。
- **Decision**:
  1. Rust 后端新增 `im_send_message` 与 `im_test_connection`（支持企业微信/微信客服/WeChat Bridge 与 QQ OneBot v11/NapCat/QQ 官方机器人），并在 `web_server.rs` 开放实时入站 Webhook（`POST /api/im/webhook/wechat`、`POST /api/im/webhook/qq`），自动按发送者维度记录当前绑定的项目与会话并响应切换命令。
  2. 前端新增 `imBridgeStore.ts`（统一命令路由器，支持 `/projects`、`/project <序号|名称>`、`/sessions`、`/session <序号|标题>`、`/new [标题]`、`/general`、`/status`）和 `ImBridgeModal.vue`（微信/QQ 配置、本机 Webhook 地址复制、连通性测试、跨端项目会话实时模拟器与日志）。
  3. 主对话界面 `AssistantWorkspaceView.vue` 深度支持通过上述命令直接切换不同项目与不同会话，实现桌面端、Web 端、微信/QQ 端统一的项目×会话维度隔离与命令切换体验。
- **Rejected Alternatives**: 仅做静态 Webhook 表单而不支持项目/会话绑定与命令路由。
- **Impact**: 新增 AC-12、AC-13、AC-14。
