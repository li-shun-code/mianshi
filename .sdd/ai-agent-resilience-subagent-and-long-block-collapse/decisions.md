# Decisions Log — ai-agent-resilience-subagent-and-long-block-collapse

## DEC-001: 自定义 OpenAI API 复杂任务防中断策略
- **Date**: 2026-12-15
- **Context**: 当前自定义 `openai_api` 引擎存在 14 轮硬上限、工具循环内非流式请求易超时、忽略 `finish_reason == "length"` 截断、以及工具结果无限制堆积导致上下文爆窗的问题，遇到复杂任务时活没干完就提前停止。
- **Decision**: 采用组合防中断策略：提高工具循环上限至 32 轮 + 全程 SSE 流式解析（含 tool_calls 增量聚合与正文逐 token 实时输出）+ 自动检测 `finish_reason == "length"` 截断并自动续写（最多续写 3 次）+ 工具循环内自动压缩/裁剪早期大体积工具输出以防上下文爆窗。
- **Rejected Alternatives**: 仅提高轮次上限并在截断时让用户手动点“继续”；无轮次硬上限仅靠总超时熔断。
- **Impact**: `src-tauri/src/ai_engine.rs`、`src-tauri/src/commands.rs`、相关单元测试。

## DEC-002: 模型自主决策的子 Agent（Sub-Agent）上下文隔离与展示
- **Date**: 2026-12-15
- **Context**: 复杂项目梳理或多模块探索时，大量原始源码文件内容直接进入主对话上下文会造成上下文污染和注意力稀释，需要由主模型自主判断是否委派给子 Agent 处理。
- **Decision**: 为自定义 OpenAI API Agent 提供模型可自主调用的子 Agent 工具（`delegate_subagent`）：每个子 Agent 拥有独立干净的隔离上下文和只读探索工具集，支持主模型单轮并行调用多个子 Agent（受限于最大并发数与最大嵌套深度防止死循环），仅将精炼后的结构化摘要返回主模型；同时在前端活动时间线（`ToolActivityTimeline.vue`）清晰展示子 Agent 委派与完成状态。
- **Rejected Alternatives**: 仅串行静默执行不展示过程；同步修改本地 CLI 提示词强引导子 Agent。
- **Impact**: `src-tauri/src/ai_engine.rs`、`src-tauri/src/commands.rs`、`src/components/ToolActivityTimeline.vue`、前后端测试。

## DEC-003: AI 生成超长内容块的统一限高折叠收敛
- **Date**: 2026-12-15
- **Context**: AI 生成的 Mermaid 图表、长代码块、大表格以及聊天区超长回复目前均无最大高度限制，导致单块内容极长、页面滚动条被拉得特别长，严重影响浏览与定位体验。
- **Decision**: 统一收敛所有超长内容块：在 `MarkdownWithMermaid.vue` 及聊天消息渲染中，对代码块（超长限高内部滚动/折叠）、Mermaid 图表（限高预览，点击可展开或弹窗放大）、超长表格（限高内部滚动/折叠）以及聊天区超长 AI 回复默认限高收敛，并提供一键「展开全部 / 收起」交互。
- **Rejected Alternatives**: 仅限制代码块和 Mermaid 图表；仅在聊天区折叠而在文档区不限制。
- **Impact**: `src/components/MarkdownWithMermaid.vue`、`src/views/ProjectsView.vue`、`src/views/ResumeView.vue`、`src/styles/main.css`、前端测试。

## DEC-004: 将隐身模式升级为「学习模式 / 面试模式」双模式切换
- **Date**: 2026-12-15
- **Context**: 用户希望将原有的「隐身模式（仅替换敏感词）」改造为明确的双模式可选：「学习模式」与「面试模式」。在学习模式下彻底不涉及面试相关功能、菜单与概念，使项目管理回归纯粹的项目学习工具。
- **Decision**:
  1. **双模式切换**：在 `stealthStore.ts` 中将开关升级为可选模式 `appMode: 'study' | 'interview'`（保留向后兼容读取逻辑：原隐身开启映射为 `study`、关闭映射为 `interview`），保留 `Ctrl/Cmd + Shift + H` 快捷键一键互切，并在 `SettingsModal.vue` 将「隐身模式」升级为「使用模式（学习模式 / 面试模式）」。
  2. **学习模式菜单精简**：学习模式下隐藏所有面试/求职/简历/刷题相关菜单（`简历中心`、`模拟面试`、`题库与刷题`、`求职管理` 及活跃 `面试间` 入口），仅保留纯学习菜单：`今日工作台`、`项目学习`（项目管理）、`本地资料库`。若切换至学习模式时正处于被隐藏页面，自动切回 `today`。
  3. **项目管理与总览去面试化**：学习模式下，`ProjectsView.vue` 隐藏「同步到简历」按钮、卡片「已关联简历」角标及简历 STAR 提示，专注项目源码梳理与文档沉淀；`TodayView.vue` 隐藏近期面试日程、模拟面试成绩、背题目标与刷题快捷入口，聚焦项目学习与资料库沉淀。
- **Rejected Alternatives**: 仅做文案替换而保留全部菜单入口。
- **Impact**: `src/utils/stealthStore.ts`、`src/App.vue`、`src/components/SettingsModal.vue`、`src/views/ProjectsView.vue`、`src/views/TodayView.vue`、前端测试。

## DEC-005: 规格确认与锁定
- **Date**: 2026-12-15
- **Context**: 用户确认 `spec.md`（R1–R4，AC-1–AC-9）与 `constitution.md`。
- **Decision**: 锁定规格，进入 `PLAN_DRAFTING` 阶段。
- **Impact**: 启动 `sdd-plan` 设计与任务拆解。
