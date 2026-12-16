# Tasks — agent-workbench-pro-suite

## Wave 1: Core Contracts, Pure Logic Stores & Backend Rules/SDD Module

- [x] T-001: 实现后端项目规则探测/SDD 状态与宪章初始化模块 (`project_rules.rs`) 及 Plan/SDD/规则提示词注入 (`prompts.rs`)
  - **ACs**: AC-1, AC-2, AC-3, AC-4
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/ai_core/project_rules.rs`, `src-tauri/src/ai_core/mod.rs`, `src-tauri/src/ai_core/prompts.rs`, `tests/sdd-workbench-pro-backend.test.mjs`
  - **Verify**: `node --test tests/sdd-workbench-pro-backend.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-002: 实现前端三大纯逻辑 Store（交互式 Plan 解析器、Token 预算计量、内置 SDD+TDD 工作流编排）
  - **ACs**: AC-1, AC-2, AC-3, AC-5
  - **Baseline**: N/A
  - **Files**: `src/utils/planModeStore.ts`, `src/utils/tokenBudgetStore.ts`, `src/utils/sddWorkflowStore.ts`, `tests/sdd-workbench-pro-stores.test.mjs`
  - **Verify**: `node --test tests/sdd-workbench-pro-stores.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-003: 扩展现有持久化 Schema（消息 Checkpoint / 会话 `activePlan` & `tokenUsage`、项目 Post-Edit Hook、`/sdd` & `/bugfix` 斜杠指令）
  - **ACs**: AC-2, AC-3, AC-5, AC-6, AC-8
  - **Baseline**: N/A
  - **Files**: `src/utils/resumeChatHistory.ts`, `src/utils/projectStore.ts`, `src/utils/assistantStore.ts`, `tests/sdd-workbench-pro-schema.test.mjs`
  - **Verify**: `node --test tests/sdd-workbench-pro-schema.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

## Wave 2: Backend Engine/Commands Wiring & Frontend API + Interactive Components

- [x] T-004: 升级 Rust AI 引擎与命令层（SSE `usage` 解析 + `stream_options` 400/422 降级、零 Key `web_search`、Post-Edit Hook 及 3 个新命令注册）
  - **ACs**: AC-3, AC-4, AC-5, AC-7, AC-8
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/ai_engine.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `tests/sdd-workbench-pro-engine.test.mjs`
  - **Verify**: `node --test tests/sdd-workbench-pro-engine.test.mjs`
  - **Depends on**: T-001
  - **Parallel**: Yes (disjoint files)

- [x] T-005: 扩展前端 Tauri API 桥接并实现 `PlanModeCard.vue` 与 `SddWorkflowDrawer.vue` 交互组件
  - **ACs**: AC-1, AC-2, AC-3, AC-4, AC-5, AC-8
  - **Baseline**: N/A
  - **Files**: `src/api/tauri.ts`, `src/components/PlanModeCard.vue`, `src/components/SddWorkflowDrawer.vue`, `tests/sdd-workbench-pro-components.test.mjs`
  - **Verify**: `node --test tests/sdd-workbench-pro-components.test.mjs`
  - **Depends on**: T-002, T-003
  - **Parallel**: Yes (disjoint files)

## Wave 3: Workbench Integration & Regression Gate

- [x] T-006: 在 `AssistantWorkspaceView.vue` 完成全链路集成（Plan 卡片闭环、SDD 胶囊与抽屉、规则徽标开关、Token 胶囊与 80% 压缩、轮次自动快照/回滚/编辑重发、Post-Edit Hook 配置）并通过构建与回归验证
  - **ACs**: AC-1, AC-2, AC-3, AC-4, AC-5, AC-6, AC-8, AC-9
  - **Baseline**: N/A
  - **Files**: `src/views/AssistantWorkspaceView.vue`, `tests/sdd-workbench-pro-ui.test.mjs`
  - **Verify**: `node --test tests/sdd-workbench-pro-ui.test.mjs && npm run build`
  - **Depends on**: T-004, T-005
  - **Parallel**: No (final integration)
