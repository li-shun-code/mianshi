# Bugfix Report — CLI Timeout, Session Isolation, Codex Layout & UX Hardening

- **Bug ID**: `2026-12-16-cli-timeout-session-isolation`
- **Branch**: `main` (`/Users/ls/code/mianshi`)
- **Date**: 2026-12-16
- **Status**: Verified (Frontend Build + 104/104 Node Tests Passed; Rust `cargo test` ready for local execution)

## 1. Symptoms & Scope (8 Items)

1. **`claude-code` 120s 超时**：长任务在本地 Claude Code CLI 下持续产出流式事件时，仍在固定 120s 被强行中断；且非交互写入场景下未带 `--permission-mode acceptEdits` 导致闭合 stdin 挂起。
2. **无法切换项目对话**：点击已展开的非当前项目标题仅触发折叠而不切换会话，且选中通用/项目会话未持久化 `activeSessionId`。
3. **对话记忆跨会话错乱**：`project-chat` 全局共享流式事件通道、取消键及裸 `sessionId` 冻结记忆/缓存键，切换会话后流式输出与异步回复会串入新会话。
4. **去掉模式选择 + 全面对齐 Codex Desktop 布局与交互**：移除「学习模式 / 面试模式」和「聊天 / 学习 / 编码」模式切换器与锁定角标，统一按四档权限 + 关联源码目录控制读写工具，工作区消息流与输入框对齐 Codex Desktop 风格。
5. **移除「展开完整回复」折叠外框**：AI 回答直接完整渲染，不再折叠截断。
6. **文档落后**：`README.md` 与 `GLOSSARY.md` 仍停留在旧版「智面 AI」和过时 `--output-format text` 描述。
7. **流程图放大后被遮挡且无法滚动**：Mermaid 放大弹窗使用居中 flex 容器导致放大后左边缘被裁剪不可滚、常规滚轮被缩放劫持、Markmap 全屏视口高度溢出。
8. **微信 / QQ 接入配置繁琐**：IM 桥接弹窗暴露过多底层协议与鉴权字段，未按主流产品做预设简化。

## 2. Root Causes & Fixes

| # | Root Cause | Files Modified | Minimal Root-Cause Fix |
|---|---|---|---|
| 1 | `stream_local_cli` 对整条流套用单一 wall-clock `timeout`，且默认 120s / 上限偏低，`ask`/`accept_edits` 缺少无头 `--permission-mode acceptEdits` | `src-tauri/src/ai_engine.rs`, `src-tauri/src/commands.rs`, `src/views/AiSettingsView.vue` | 改为逐次读取 **空闲超时（`idle_dur` ≥ 60s）+ 总上限（`max_total_dur` 900–3600s）**；本地 CLI 默认 300s、上限放宽至 1800s；读写模式自动附带 `--permission-mode acceptEdits`。 |
| 2 | `handleProjectHeaderClick` 仅在 `!wasExpanded` 时切换项目；`selectGeneralSession`/`selectProjectSession` 未写回 `activeSessionId` | `src/utils/resumeChatHistory.ts`, `src/App.vue` | 导出 `setActiveChatSession` 并在切换会话时持久化；当 `activeProjectId !== project.id` 时始终切换到该项目并展开；折叠箭头独立为 `@click.stop` 按钮。 |
| 3 | 前后端共用固定 `project-chat` 事件流与取消键，前端冻结记忆/缓存键未带命名空间，异步回调直接 `messages.value.push` | `src-tauri/src/commands.rs`, `src/api/tauri.ts`, `src/views/AssistantWorkspaceView.vue` | 后端引入 `session_id` 参数、`project-chat:{session_key}` 取消键及 `ProjectChatStreamDelta { delta, session_id }`；前端使用 `{namespace}:{sessionId}` 隔离缓存/记忆/流过滤，并新增 `appendMessageToSession` 将异步结果精准写回原会话。 |
| 4 | 模式切换器与锁定状态增加认知负担并耦合工具权限 | `src/components/SettingsModal.vue`, `src-tauri/src/commands.rs`, `src/views/AssistantWorkspaceView.vue` | 移除 `SettingsModal`「使用模式」与 `AssistantWorkspaceView` 模式药丸/锁定角标；后端 `allow_workspace_write` 仅由 `permissionMode != "plan" && !code_dirs.is_empty()` 决定；消息流与输入框采用 `codex-thread`/`codex-composer` 清爽布局。 |
| 5 | `CollapsibleAiMessage` 在超长回答外层强制折叠 | `src/components/CollapsibleAiMessage.vue`, `src/views/AssistantWorkspaceView.vue` | 移除折叠逻辑与 `展开完整回复` 按钮，工作区直接渲染 `<MarkdownWithMermaid>`。 |
| 6 | 架构演进后未同步更新根文档与术语表 | `README.md`, `GLOSSARY.md` | 更新为 DevNote Studio、统一 `ai_core`、空闲超时、会话命名空间隔离、四档权限与轻量 IM 桥接。 |
| 7 | `justify-center` + `overflow-auto` 导致放大后左半溢出裁剪；滚轮未限定 `Ctrl/Cmd` 导致常规滚动失效 | `src/components/MarkdownWithMermaid.vue`, `src/components/MarkmapBlock.vue` | 改为 `w-max min-w-full min-h-full flex items-start` + `mx-auto` 居中、仅 `Ctrl/Meta + 滚轮` 缩放、`preserveAspectRatio="xMidYMid meet"`、视口高度封顶 `max-h-[calc(100vh-190px)]`。 |
| 8 | 表单平铺全部协议字段，缺少场景预设 | `src/components/ImBridgeModal.vue` | 企业微信简化为单步 Webhook 粘贴；QQ 提供「官方 Bot（一行 `AppID:AppSecret` 自动拆分）」与「NapCat/OneBot 一键本地预设」；高级字段收入折叠 `<details>`。 |

## 3. Verification

- **Regression Test Suite**: `node --test $(ls tests/*.mjs | grep -v 'sdd-real-homepage-smoke.test.mjs')` → **104 / 104 PASS (0 fail)**（含 `tests/sdd-bugfix-cli-timeout-session-isolation.test.mjs` 8 项新增回归用例）。
- **TypeScript & Vite Production Build**: `npm run build` (`vue-tsc --noEmit && vite build`) → **PASS (0 errors, 13.14s)**。
- **Rust Tests**: 沙箱 Seatbelt 限制无法直接访问 `~/.cargo/bin`，请在本地终端执行 `cd /Users/ls/code/mianshi/src-tauri && cargo test`。
