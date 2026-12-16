# Tasks — Codex 风格三模式工作区（`codex-tri-mode-workspace`）

## Wave 1: Core Backend & Frontend Store Contracts（并行安全）

- [x] T-001: 后端 `ai_core` 与 `commands.rs` 三模式权限硬门禁、提示词与采样差异化
  - **ACs**: AC-3, AC-4
  - **Baseline**: N/A
  - **Files**: `tests/sdd-codex-tri-mode-backend.test.mjs`, `src-tauri/src/ai_core/prompts.rs`, `src-tauri/src/ai_core/sampling.rs`, `src-tauri/src/commands.rs`
  - **Verify**: `node --test tests/sdd-codex-tri-mode-backend.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-002: 前端 `assistantStore.ts` 与 `resumeChatHistory.ts` 三模式元数据、默认路由及 `code`→`work` 兼容
  - **ACs**: AC-1, AC-2
  - **Baseline**: N/A
  - **Files**: `tests/sdd-codex-tri-mode-store.test.mjs`, `src/utils/assistantStore.ts`, `src/utils/resumeChatHistory.ts`
  - **Verify**: `node --test tests/sdd-codex-tri-mode-store.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

## Wave 2: Codex 风格三模式工作区 UI 与学习伴学栏

- [x] T-003: `AssistantWorkspaceView.vue` 接入三模式选择器、首轮锁定、差异化控件与学习伴学栏
  - **ACs**: AC-1, AC-2, AC-5
  - **Baseline**: N/A
  - **Files**: `tests/sdd-codex-tri-mode-ui.test.mjs`, `src/views/AssistantWorkspaceView.vue`
  - **Verify**: `node --test tests/sdd-codex-tri-mode-ui.test.mjs`
  - **Depends on**: T-001, T-002
  - **Parallel**: No

## Wave 3: 历史回归测试对齐与全量构建验证

- [x] T-004: 对齐历史测试断言并运行全量 Node 测试与 `npm run build`
  - **ACs**: AC-6
  - **Baseline**: N/A
  - **Files**: `tests/sdd-bugfix-cli-timeout-session-isolation.test.mjs`, `tests/sdd-bugfix-code-mode-tools.test.mjs`, `tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Verify**: `node --test $(ls tests/*.mjs | grep -v 'sdd-real-homepage-smoke.test.mjs') && npm run build`
  - **Depends on**: T-003
  - **Parallel**: No
