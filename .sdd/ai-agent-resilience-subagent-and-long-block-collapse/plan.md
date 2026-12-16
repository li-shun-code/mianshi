# Technical Plan — AI 长任务防中断、模型自主子 Agent、超长块收敛与双模式切换

## 1. Architecture & Data Flow

### 1.1 Rust AI 引擎：全程 SSE 流式、自动续写与上下文预算裁剪 (`src-tauri/src/ai_engine.rs`)
- **SSE 流式工具调用聚合 (`OpenAiSseTurnResult` / `OpenAiSseAccumulator`)**：
  - 将 `run_openai_tool_agent` 内每轮请求改为 `stream: true`，逐行解析 `data: {...}`。
  - 增量聚合 `choices[0].delta.content`、`choices[0].delta.tool_calls`（按 `index` 聚合 `id`、`function.name`、`function.arguments`）及 `choices[0].finish_reason`。
  - 若本轮未出现 `tool_calls`，`delta.content` 实时通过 `on_delta` 推送前端；若出现 `tool_calls`，则仅收集工具调用并进入工具执行阶段，不把过渡碎片混入最终回答。
  - 首轮若遇 HTTP 400/422（不支持 `tools`），保持平滑降级至附带目录摘要的 `stream_openai_api`。
- **`length` 截断自动续写 (`stream_openai_with_auto_continue`)**：
  - 当 `finish_reason == "length"` 且未触发 `cancel_rx` 时，最多自动续写 `MAX_CONTINUE_ROUNDS = 3` 次。
  - 续写消息在原上下文末尾追加 `{ role: "assistant", content: accumulated }` + `{ role: "user", content: "请紧接上文中断处继续输出，不要重复已输出内容，保持 Markdown/代码块/XML 标签完整闭合。" }`，通过 `on_activity("continue: 输出达到长度上限，正在自动续写...")` 通知前端，并继续流式增量推送 `on_delta`。
- **工具循环上限 & 早期工具结果压缩 (`trim_tool_messages_for_budget`)**：
  - 主 Agent 循环上限提升至 `MAX_AGENT_ROUNDS = 32`（子 Agent 上限 `MAX_SUBAGENT_ROUNDS = 12`）。
  - 每轮请求前统计所有 `role == "tool"` 消息字符总长；若超过 `TOOL_HISTORY_CHAR_BUDGET = 48_000`，保留最近 6 条 `tool` 消息完整内容，对其余更早的 `tool` 输出按头尾保留截断（保留前 260 字符 + 压缩提示 + 尾 140 字符）。

### 1.2 模型自主子 Agent (`src-tauri/src/ai_engine.rs` & `src-tauri/src/commands.rs`)
- **Tool Schema 分级 (`openai_workspace_tools_schema(include_subagent: bool)`)**：
  - 主 Agent (`include_subagent = true`) 拥有 5 个基础只读工具 + `delegate_subagent`（参数：`task` 必填，`scope` 可选，`expected_output` 可选）。
  - 子 Agent (`include_subagent = false`) 仅拥有 5 个基础只读工具（禁止递归嵌套，最大深度 = 1）。
- **隔离上下文 & 受限并行执行 (`execute_subagents_parallel`)**：
  - 每个子 Agent 使用全新空 `conv`（仅包含子 Agent 专用的只读探索系统提示词 + 主模型委派的 `task` / `scope` / `expected_output`）。
  - 若主模型同轮返回多个 `delegate_subagent` 调用，通过 `tokio::sync::Semaphore`（上限 3）并发执行并共享主任务的 `cancel_rx`。
  - 单个子 Agent 失败/超时时捕获错误并返回给主模型（不中断主循环）；成功结果裁剪至 4,000 字符内作为 `tool` 响应回传。
  - 活动上报：`on_activity("subagent: <task>")` 与 `on_activity("subagent_done: <task>")`。
- **Prompt 引导 (`commands.rs`)**：
  - 在 `project_chat_workspace` 与 `resume_chat_refine` 的系统提示词中说明：当需要深入阅读多个文件或并行梳理不同模块时，由模型自主判断是否调用 `delegate_subagent` 隔离探索，避免主上下文被大量源码细节污染。

### 1.3 前端活动时间线与超长块限高收敛
- **`src/components/ToolActivityTimeline.vue`**：
  - `parseStep` 增加对 `subagent:`、`subagent_done:`、`subagent_error:`、`continue:` 的识别与中文标签/图标渲染。
- **`src/components/MarkdownWithMermaid.vue`**：
  - **代码块 (`<pre>`)**：渲染后测量高度，超过 `320px` 时默认限高 `320px`（内部滚动 + 底部渐变遮罩），并在块顶部/底部提供「展开全部 / 收起」及「复制」按钮。
  - **表格 (`<table>`)**：渲染后测量高度，超过 `360px` 时包裹限高容器（`max-h-[360px] overflow-auto`），提供「展开全部 / 收起」按钮。
  - **Mermaid 图表**：SVG 渲染后若高度超过阈值（默认 `420px`，`compact` 模式 `300px`），默认限高显示柔和渐变与「展开完整图表 / 收起」按钮，同时保留「放大查看」与「下载 SVG」。
- **`src/components/CollapsibleAiMessage.vue` + `ProjectsView.vue` / `ResumeView.vue`**：
  - 新增轻量折叠容器组件 `CollapsibleAiMessage.vue`，对已完成渲染的聊天 AI 回复高度超过 `480px` 时默认收敛至 `460px` 并显示底部渐变与「展开完整回复 / 收起」按钮。

### 1.4 学习模式 / 面试模式双模式切换
- **`src/utils/stealthStore.ts`**：
  - 引入 `export type AppMode = 'study' | 'interview'`，持久化键 `devnote.app.mode`（兼容旧 `devnote.stealth.mode`：`1` -> `'study'`，`0` -> `'interview'`）。
  - 导出 `appMode`、`isStudyMode`、`isInterviewMode`、`setAppMode`、`toggleAppMode`，保留原有 `stealthMode` / `t` 等导出保证平滑过渡。
- **`src/App.vue`**：
  - 学习模式下侧边栏隐藏 `resume`、`hall`、`library`、`jobs` 与活跃 `interview` 入口，仅保留 `today`（今日工作台）、`projects`（项目学习）、`knowledge`（本地资料库）。
  - 监听模式切换：进入学习模式若当前在被隐藏 tab，自动切回 `today`。
  - `Ctrl/Cmd + Shift + H` 切换学习/面试模式并弹出提示；左下角设置按钮展示当前模式徽章。
- **`src/components/SettingsModal.vue`**：
  - 将「隐身模式」Tab 升级为「使用模式」，提供「学习模式」与「面试模式」双卡片选择与功能范围说明。
- **`src/views/ProjectsView.vue` & `src/views/TodayView.vue`**：
  - 学习模式下 `ProjectsView.vue` 隐藏「同步到简历」按钮、卡片「已关联简历」角标及简历 STAR 引导文案。
  - 学习模式下 `TodayView.vue` 隐藏面试日程、模拟面试成绩、背题目标与刷题入口，聚焦项目学习与资料库。

## 2. Target Files
- `src-tauri/src/ai_engine.rs`
- `src-tauri/src/commands.rs`
- `src/components/ToolActivityTimeline.vue`
- `src/components/MarkdownWithMermaid.vue`
- `src/components/CollapsibleAiMessage.vue` (new)
- `src/views/ProjectsView.vue`
- `src/views/ResumeView.vue`
- `src/utils/stealthStore.ts`
- `src/App.vue`
- `src/components/SettingsModal.vue`
- `src/views/TodayView.vue`
- `tests/sdd-agent-resilience-and-modes.test.mjs` (new)

## 3. Constitution Alignment
- **纯客户端 & 只读沙箱**：子 Agent 仅拥有 5 个只读工具且禁止递归，严格复用 `resolve_safe_workspace_path` 与 `is_sensitive_agent_file`。
- **蓝白主题**：所有折叠条、模式切换卡片、子 Agent 标签均使用 `#2563EB` / `#0284C7` / `#F8FAFC` / `#E2E8F0`，零紫色、零原生浏览器弹窗。
- **验证命令**：`cargo test --manifest-path src-tauri/Cargo.toml`、`node --test tests/sdd-*.test.mjs`、`npm run build`。
