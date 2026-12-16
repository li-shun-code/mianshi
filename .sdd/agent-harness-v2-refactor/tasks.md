# Tasks — agent-harness-v2-refactor

## Wave 1: Core Rust Agent Harness Modules (`src-tauri/src/ai_core/*`)

- [x] T-001: 实现标准 `SKILL.md` 渐进式运行时与内置 9 技能 SDD+TDD 套件 (`skills_runtime.rs`)
  - **ACs**: AC-1
  - **Baseline**: N/A (new runtime module)
  - **Files**: `src-tauri/src/ai_core/skills_runtime.rs`, `tests/sdd-harness-v2-skills.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-skills.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-002: 实现跨会话项目级 Auto-Memory (`memory_fs.rs`) 与三层配置/Glob 权限规则 (`settings_policy.rs`, `approval.rs`)
  - **ACs**: AC-4, AC-7
  - **Baseline**: `ai_core/approval.rs` (KEEP + extend)
  - **Files**: `src-tauri/src/ai_core/memory_fs.rs`, `src-tauri/src/ai_core/settings_policy.rs`, `src-tauri/src/ai_core/approval.rs`, `tests/sdd-harness-v2-memory-policy.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-memory-policy.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-003: 实现生命周期 Hooks 引擎 (`hooks.rs`) 与 Prompt Cache 稳定前缀隔离 (`prompts.rs`, `ai_core/mod.rs`)
  - **ACs**: AC-3, AC-5
  - **Baseline**: `ai_core/prompts.rs` (KEEP + extend)
  - **Files**: `src-tauri/src/ai_core/hooks.rs`, `src-tauri/src/ai_core/prompts.rs`, `src-tauri/src/ai_core/mod.rs`, `tests/sdd-harness-v2-hooks-cache.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-hooks-cache.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

## Wave 2: `ai_engine.rs` Modular Extraction & Full Harness Runtime Loop

- [x] T-004: 从 `ai_engine.rs` 抽离 `sse.rs`、`web_search.rs`、`subagent.rs`（支持角色化 + `join_all` 最多 4 并发只读子 Agent）
  - **ACs**: AC-6, AC-8
  - **Baseline**: `src-tauri/src/ai_engine.rs` (3,689 lines KEEP 1:1 parity)
  - **Files**: `src-tauri/src/ai_core/sse.rs`, `src-tauri/src/ai_core/web_search.rs`, `src-tauri/src/ai_core/subagent.rs`, `src-tauri/src/ai_core/mod.rs`, `tests/sdd-harness-v2-subagent.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-subagent.test.mjs`
  - **Depends on**: T-001, T-002, T-003
  - **Parallel**: No (shared `ai_core/mod.rs`)

- [x] T-005: 在 `ai_engine.rs` 接入全套二期工具（`load_skill`、`search_mcp_tools`、自动路由 `mcp_call_tool`、`memory_read`/`memory_write`、并发角色 `delegate_subagent`）、`prompt_cache_key`/Anthropic `cache_control`、生命周期 Hooks 与 `Stop` 最多 2 轮自修复闭环
  - **ACs**: AC-1, AC-2, AC-3, AC-4, AC-5, AC-6, AC-7, AC-8
  - **Baseline**: `src-tauri/src/ai_engine.rs` (KEEP all existing streaming, tools & tests)
  - **Files**: `src-tauri/src/ai_engine.rs`, `tests/sdd-harness-v2-engine.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-engine.test.mjs`
  - **Depends on**: T-004
  - **Parallel**: No

## Wave 3: `commands.rs` Domain Split & 3-Way Contract Parity

- [x] T-006: 将 `src-tauri/src/commands.rs`（6,701 行 / 97 命令）拆分为 `src-tauri/src/commands/` 10 个领域子模块并保留 Rust 2021 `commands.rs` 门面，补齐 6 个二期命令在 `lib.rs`、`web_server.rs` 与 `src/api/tauri.ts` 的三端契约闭环
  - **ACs**: AC-1, AC-2, AC-4, AC-5, AC-7, AC-8
  - **Baseline**: `src-tauri/src/commands.rs` (all 97 commands KEEP), `src-tauri/src/web_server.rs` (all 93 routes KEEP + 6 new)
  - **Files**: `src-tauri/src/commands.rs`, `src-tauri/src/commands/*.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`, `tests/sdd-harness-v2-commands.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-commands.test.mjs`
  - **Depends on**: T-005
  - **Parallel**: No

## Wave 4: Frontend Harness Stores & 3 Giant Vue Monolith Splits

- [x] T-007: 升级 `skillStore.ts` 内置 9 技能 SDD+TDD 套件，抽离 `useWorkspaceAgentFeatures.ts` 并接入项目 Auto-Memory、生命周期 Hooks 与三层权限设置状态
  - **ACs**: AC-1, AC-4, AC-5, AC-7, AC-9
  - **Baseline**: `src/utils/skillStore.ts` (KEEP + extend)
  - **Files**: `src/utils/skillStore.ts`, `src/composables/useWorkspaceAgentFeatures.ts`, `tests/sdd-harness-v2-frontend-stores.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-frontend-stores.test.mjs`
  - **Depends on**: T-006
  - **Parallel**: Yes (disjoint files)

- [x] T-008: 拆分 `AssistantWorkspaceView.vue`（3,447 行）为 `src/components/workspace/{WorkspaceHeaderBar,WorkspaceMessageList,WorkspaceComposer,WorkspaceRightCanvas}.vue` 并接入二期项目记忆/Hooks/权限配置面板
  - **ACs**: AC-4, AC-5, AC-7, AC-9
  - **Baseline**: `src/views/AssistantWorkspaceView.vue` (3,447 lines KEEP 1:1 parity)
  - **Files**: `src/views/AssistantWorkspaceView.vue`, `src/components/workspace/*.vue`, `tests/sdd-harness-v2-workspace-split.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-workspace-split.test.mjs`
  - **Depends on**: T-007
  - **Parallel**: No

- [x] T-009: 拆分 `ResumeView.vue`（2,611 行 → `src/components/resume/*.vue`）与 `SshManagerModal.vue`（1,618 行 → `src/components/ssh/*.vue`），保持 100% 弹窗与功能等价
  - **ACs**: AC-9
  - **Baseline**: `src/views/ResumeView.vue` (2,611 lines, 5 dialogs KEEP), `src/components/SshManagerModal.vue` (1,618 lines, 2 dialogs KEEP)
  - **Files**: `src/views/ResumeView.vue`, `src/components/resume/*.vue`, `src/components/SshManagerModal.vue`, `src/components/ssh/*.vue`, `tests/sdd-harness-v2-other-splits.test.mjs`
  - **Verify**: `node --test tests/sdd-harness-v2-other-splits.test.mjs`
  - **Depends on**: T-006
  - **Parallel**: Yes (disjoint from T-007/T-008)

## Wave 5: Regression Parity Sync, Build Gate & Final Audit

- [x] T-010: 同步既有静态路径测试的模块目录读取器（零削弱断言），运行全仓回归测试（30 个既有测试文件 + 全部二期新测试）与 `npm run build` 0 错误门禁
  - **ACs**: AC-8, AC-9, AC-10
  - **Baseline**: All 30 existing `tests/sdd-*.test.mjs` (129 tests KEEP)
  - **Files**: `tests/sdd-*.test.mjs` (helper path sync only if split moved symbol to submodule)
  - **Verify**: `node --test $(ls tests/sdd-*.test.mjs | grep -v sdd-real-homepage-smoke) && npm run build`
  - **Depends on**: T-008, T-009
  - **Parallel**: No
