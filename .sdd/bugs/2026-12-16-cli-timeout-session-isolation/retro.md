# Bugfix Retrospective — CLI Timeout, Session Isolation, Codex Layout & UX Hardening

- **Bug ID**: `2026-12-16-cli-timeout-session-isolation`
- **Mode**: Mode B (Automatic Post-Bugfix Retro)
- **Date**: 2026-12-16

## 1. Bug Summary

本次修复集中解决了 4 类高频根因问题并完成了配套体验收敛：
1. 本地 AI CLI（尤其是 `claude-code`）在长耗时流式输出下因固定 wall-clock 超时与非交互权限模式缺失而提前失败；
2. 侧边栏项目切换逻辑与会话 `activeSessionId` 持久化缺失，叠加前后端共享 `project-chat` 全局事件/取消键与未带命名空间的记忆缓存键，导致切换项目/会话后流式内容与记忆串台；
3. 流程图放大弹窗因 CSS `justify-center` 左溢出裁剪与滚轮缩放劫持导致遮挡且不可滚动；
4. 历史遗留的模式切换器、「展开完整回复」折叠壳、过时文档以及繁琐的微信/QQ 接入表单增加了不必要的复杂度。

## 2. Root Cause & Escape Analysis

### Why It Happened (Root Cause Categories)
- **错误超时模型（Wall-Clock vs. Idle Timeout）**：将适用于短 HTTP 请求的整请求超时直接复用于长生命周期的流式本地 CLI 子进程，忽略了「持续有输出即活跃」的流式语义。
- **全局共享可变通道（Shared Global Event/Cancel Channel）**：前后端使用硬编码 `'project-chat'` 取消键与无 `sessionId` 的广播事件，且前端异步回调直接操作当前响应式 `messages.value`，未将执行态与目标 `{namespace}:{sessionId}` 绑定。
- **CSS 滚动溢出陷阱（Flex Center Overflow Clipping）**：在 `overflow-auto` 滚动容器内使用 `justify-center` 展示可放大画布，当子元素宽于容器时左侧内容会向负坐标溢出，浏览器滚动条无法访问负坐标区域；同时无条件拦截 `wheel` 事件破坏了触控板/鼠标正常滚动。
- **产品迭代与文档/测试漂移**：早期添加的双模式切换与折叠组件在后续向 Codex 极简工作台演进时未同步清理，文档也未随架构变更更新。

### Why It Escaped Earlier
- 现有自动化测试多为静态源码契约断言，缺少对「跨会话切换期间并发流式事件过滤」及「长时间分块流式输出不触发空闲超时」的针对性检查。
- 流程图弹窗的滚动行为在 100% 初始缩放下正常，只有在放大至 >150% 且流程图宽于视口时才会暴露左边缘裁剪与滚轮劫持问题。

## 3. Regression Coverage Added

- 新增 `tests/sdd-bugfix-cli-timeout-session-isolation.test.mjs`（8 项核心回归用例），覆盖：
  - Bug 1：空闲超时 `idle_dur` + 总上限 `max_total_dur` + `acceptEdits` + `1800s` 上限；
  - Bug 2：`setActiveChatSession` 持久化与 `handleProjectHeaderClick` 非活跃项目直接切换；
  - Bug 3：`project-chat:{session_key}`、`session_id` 透传、`activeStreamSessionKey`、`isCurrentSessionStreaming`、`appendMessageToSession` 与命名空间化冻结记忆键；
  - Req 4 & 5：彻底移除模式切换与 `展开完整回复`，权限驱动读写工具与 Codex 布局类名；
  - Bug 5：`README.md` 与 `GLOSSARY.md` 同步验证；
  - Bug 7：Mermaid `w-max min-w-full` 防左裁剪、`!e.ctrlKey && !e.metaKey` 放行常规滚动、`preserveAspectRatio` 与 Markmap 视口高度上限；
  - Req 8：IM 桥接 `AppID:AppSecret` 一行拆分、NapCat 预设与 `高级配置` 折叠。
- 同步更新 3 个已被新需求取代的历史断言文件（`sdd-agent-resilience-and-modes.test.mjs`、`sdd-bugfix-code-mode-tools.test.mjs`、`sdd-deepseek-hermes-assistant-shell.test.mjs`、`sdd-ui-stealth-outline-updater.test.mjs`），全量 104 项 Node 测试与 `npm run build` 100% 通过。

## 4. Similar-Risk Checklist (Blast Radius)

- [x] `AssistantWorkspaceView.vue` 多引擎协同流水线（`handleLaunchTeam`）已同步改用 `${currentNamespace}:${sid}` 命名空间键，避免与普通对话串用缓存。
- [x] `MarkmapBlock.vue` 全屏视口高度已同步限制为 `max-h-[calc(100vh-190px)]`，避免同类遮挡。
- [x] `CollapsibleAiMessage.vue` 已改为纯透传组件，确保项目内任何其他复用点（如 `ResumeView.vue`）也不会再出现「展开完整回复」。
- [ ] 待本地验证：`src-tauri` Rust 单测与编译检查（受沙箱 Seatbelt 限制无法直接调用 `~/.cargo/bin`，需在本地终端运行 `cargo test`）。

## 5. Proposed Constitution Updates

以下 3 条规则建议补充至 `.sdd/constitution.md`（均待用户确认后方可写入）：

1. **【推荐】会话与流式状态强命名空间隔离规则（Status: `Applied`）**
   - 所有流式事件、取消令牌、冻结记忆快照与 Prompt 缓存键必须携带完整 `{namespace}:{sessionId}`（禁止使用全局共享键如裸 `'project-chat'` 或无命名空间 `sessionId`）；异步回调写回消息时必须按发起时的 `(namespace, sessionId)` 定向持久化，禁止盲目写入当前活跃视图。
2. **本地 CLI 流式空闲超时规范（Status: `Skipped`）**
   - 任何本地 CLI 子进程流式调用必须采用「逐次读取空闲超时（Idle Timeout）+ 宽松总上限」模型，禁止对整段流式响应套用短 wall-clock 超时；无头非交互模式需显式传入对应的非交互权限标志，防止闭合 stdin 挂起。
3. **可缩放画布防裁剪与滚轮礼让规则（Status: `Skipped`）**
   - 所有支持缩放的 SVG/流程图/思维导图滚动容器禁止使用 `justify-center` 直接居中可溢出子节点（须使用 `w-max min-w-full` + 子节点 `mx-auto`）；滚轮缩放必须限定在 `Ctrl/Meta + Wheel`，不得劫持常规上下/左右滚动。
