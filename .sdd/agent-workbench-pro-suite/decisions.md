# Decisions Log — agent-workbench-pro-suite

## DEC-001: 交互式 Plan Mode 保持在工作模式权限体系内并形成完整闭环
- **Date**: 2026-12-16
- **Context**: 需要确定 Plan Mode 升级后的入口形态与核心交互闭环。
- **Decision**: 保持在「工作模式（`work`）」的 4 档权限策略中（`plan` 档位），升级为完整闭环：支持 Plan 阶段结构化澄清问答卡（单选/多选）、产出结构化可编辑执行计划卡片（勾选/增删/修改步骤），点击批准后一键切换执行权限并自动开始按计划续跑。
- **Rejected Alternatives**: 拆分为第 4 个独立顶层模式；仅识别普通 Markdown 清单做简单按钮。
- **Impact**: `src-tauri/src/ai_core/prompts.rs`、`src/utils/planModeStore.ts`、`src/components/PlanModeCard.vue`、`src/views/AssistantWorkspaceView.vue`。

## DEC-002: 计划批准采用双按钮（默认自动改文件，可选逐步询问）
- **Date**: 2026-12-16
- **Context**: 批准计划后需要自动切换工作模式的执行权限，平衡效率与安全性。
- **Decision**: 计划卡片提供双批准按钮：主按钮为「批准并自动改文件（`accept_edits`）」，次按钮为「批准并逐步询问（`ask`）」，由用户在批准当下按需选择执行力度。
- **Rejected Alternatives**: 批准后固定切为 `accept_edits`；批准后固定切为 `ask`。
- **Impact**: `src/components/PlanModeCard.vue`、`src/views/AssistantWorkspaceView.vue`。

## DEC-003: 执行阶段 AI 自动回填步骤状态并持久化到会话历史
- **Date**: 2026-12-16
- **Context**: 需要确定批准执行后计划步骤的进度追踪深度。
- **Decision**: AI 执行每一步时通过结构化进度标记（`<plan_progress>`）实时更新计划卡片状态（`pending` / `in_progress` / `done` / `skipped`），持久化到当前会话记录中，中断或重开会话后支持一键「继续未完成步骤」。
- **Rejected Alternatives**: 仅前端静态手动勾选，不做 AI 自动状态同步。
- **Impact**: `src-tauri/src/ai_core/prompts.rs`、`src/utils/planModeStore.ts`、`src/utils/resumeChatHistory.ts`、`src/views/AssistantWorkspaceView.vue`。

## DEC-004: 本轮一并纳入主流 Agent 平台 5 项标配机制
- **Date**: 2026-12-16
- **Context**: 用户要求将对照主流平台（Claude Code / Codex / Cursor / Windsurf）梳理出的 5 项缺失机制全部排进本轮一起实现，完成后再推进 `daily-weekly-report`。
- **Decision**: 本轮 `agent-workbench-pro-suite` 统一交付：
  1. 交互式 Plan Mode 闭环 + Plan 阶段结构化澄清问答卡；
  2. 项目级规则文件自动探测与注入；
  3. 上下文窗口占用与 Token 实时计量条（解析真实 `usage` + 本地估算兜底 + 80% 阈值压缩提醒）；
  4. 对话轮次级自动 Checkpoint 快照、一键回滚（Turn Rewind）与消息编辑重发（Fork）；
  5. 零 Key 关键词联网搜索工具（`web_search`）与项目级 Post-Edit 生命周期 Hook（改码后自动触发校验命令）。
- **Rejected Alternatives**: 分拆多轮零散开发。
- **Impact**: `src-tauri/src/ai_core/`、`src-tauri/src/ai_engine.rs`、`src-tauri/src/commands.rs`、`src/utils/`、`src/components/`、`src/views/AssistantWorkspaceView.vue`。

## DEC-005: 直接内置 SDD+TDD 工程工作流并统一规则文件注入策略
- **Date**: 2026-12-16
- **Context**: 用户在讨论 `.sdd/constitution.md` 与 `.cursorrules` 时决定直接把这套 SDD+TDD 工程工作流内置到 DevNote Studio 中，使工作台原生支持规格驱动与测试驱动开发。
- **Decision**:
  1. 在 DevNote Studio 内置 **SDD+TDD 工程工作流**（`Spec -> Plan -> TDD Red -> TDD Green -> Verify` 以及 `Bugfix -> Retro`）：
     - 后端提供只读/初始化命令读取项目本地 `.sdd/state.json` 与 `.sdd/constitution.md`，支持一键初始化项目宪章；
     - 在工作台提供 `/sdd` 与 `/bugfix` 内置工作流斜杠指令及顶栏 SDD 状态胶囊（展示当前活跃特性、阶段与任务完成数，点击可查看宪章/状态并一键推进下一阶段）；
     - 将交互式 Plan Mode 的澄清问答卡、可编辑计划卡和步骤进度追踪与 SDD 阶段提示词无缝打通。
  2. 规则文件注入策略调整为：**默认自动注入** `AGENTS.md`、`CLAUDE.md` 和内置工作流的 `.sdd/constitution.md`；若检测到 `.cursorrules` 则列在规则抽屉中默认不勾选，由用户按需手动开启，避免跨工具规则冲突。
- **Rejected Alternatives**: 仅外部手工维护 `.sdd/` 而不提供工作台原生入口；无差别默认注入 `.cursorrules`。
- **Impact**: `src-tauri/src/ai_core/prompts.rs`、`src-tauri/src/commands.rs`、`src/utils/sddWorkflowStore.ts`、`src/utils/assistantStore.ts`、`src/views/AssistantWorkspaceView.vue`。

## DEC-006: 规格确认并锁定进入技术设计阶段
- **Date**: 2026-12-16
- **Context**: 用户审阅 `agent-workbench-pro-suite` 完整规格（`AC-1` ~ `AC-9`）后回复「可以」。
- **Decision**: 锁定 `spec.md`，将状态推进至 `PLAN_DRAFTING`，进入 `sdd-plan`。
- **Rejected Alternatives**: 无。
- **Impact**: `.sdd/state.json`、`plan.md`、`tasks.md`。

## DEC-007: 锁定技术设计计划与 Wave 拆解并启动 Wave 1 TDD Red
- **Date**: 2026-12-16
- **Context**: 用户批准将 ECharts 复盘规范写入 `.sdd/constitution.md`，并确认继续执行 `agent-workbench-pro-suite`。
- **Decision**: 锁定 `plan.md` 与 `tasks.md`（Wave 1-3 共 6 项任务），状态推进至 `TDD_RED`，并行启动 Wave 1（`T-001`、`T-002`、`T-003`）。
- **Rejected Alternatives**: 无。
- **Impact**: `.sdd/state.json`、Wave 1-3 实施。
