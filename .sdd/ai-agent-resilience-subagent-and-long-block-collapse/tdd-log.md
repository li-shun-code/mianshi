# TDD Execution Log — ai-agent-resilience-subagent-and-long-block-collapse

## T-001 Red Phase
- **AC-to-Test Mapping**:
  - `AC-1`, `AC-2` -> `openai_sse_aggregates_chunked_tool_calls`, `openai_sse_streams_content_and_detects_length_truncation`, `openai_sse_builds_length_continuation_messages` in `src-tauri/src/ai_engine.rs`
  - `AC-1`, `AC-2` -> `T-001: ai_engine.rs supports OpenAiSseAccumulator and length auto-continuation` in `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Command**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs` (note: `cargo` binary is outside the connected folder sandbox so Rust unit tests are verified via `node --test` contract checks + static code inspection)
- **Red Result**: Failed (`AssertionError: The input did not match the regular expression /struct OpenAiSseAccumulator/`).

## T-001 Green & Review
- **Files Changed**: `src-tauri/src/ai_engine.rs`, `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Verify**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs` -> `1/1` passed.
- **Review Verdict**: `OpenAiSseAccumulator` cleanly aggregates chunked `delta.tool_calls` by `index`, suppresses partial transition text when `tool_calls` are present, tracks `finish_reason`, and `stream_openai_api` auto-continues up to `MAX_CONTINUE_ROUNDS = 3` on `finish_reason == "length"` while honoring `cancel_rx`.

## T-002 Red Phase
- **AC-to-Test Mapping**:
  - `AC-1`, `AC-3`, `AC-4` -> `T-002: ai_engine.rs supports 32-round streaming tool loop, history trimming, and isolated delegate_subagent` in `tests/sdd-agent-resilience-and-modes.test.mjs`
  - `AC-3`, `AC-4` -> `trim_tool_history_in_place_preserves_recent_and_truncates_old`, `openai_workspace_tools_schema_toggles_delegate_subagent` in `src-tauri/src/ai_engine.rs`
- **Command**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs`
- **Red Result**: Failed (`AssertionError: The input did not match the regular expression /const MAX_AGENT_ROUNDS:\s*usize\s*=\s*32/`).

## T-002 Green & Review
- **Files Changed**: `src-tauri/src/ai_engine.rs`, `src-tauri/src/commands.rs`, `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Verify**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs` -> `2/2` passed.
- **Review Verdict**: `run_openai_tool_agent` now streams SSE across up to `MAX_AGENT_ROUNDS = 32` rounds, auto-continues up to `MAX_CONTINUE_ROUNDS = 3` on `length`, trims older `tool` outputs via `trim_tool_history_in_place` when exceeding `48_000` chars (preserving the latest 6), and executes `delegate_subagent` with isolated fresh context, `include_subagent = false` (max depth 1), `MAX_SUBAGENT_ROUNDS = 12`, and `Semaphore::new(3)` bounded parallelism.

## T-003 Red Phase
- **AC-to-Test Mapping**:
  - `AC-5` -> `T-003: ToolActivityTimeline.vue visualizes subagent delegation and auto-continue steps` in `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Command**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs`
- **Red Result**: Failed (`AssertionError: The input did not match the regular expression /head === 'subagent'/`).

## T-003 Green & Review
- **Files Changed**: `src/components/ToolActivityTimeline.vue`, `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Verify**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs` -> `3/3` passed.
- **Review Verdict**: `ToolActivityTimeline.vue` cleanly parses `subagent:`, `subagent_done:`, `subagent_error:`, and `continue:` events with sky/amber accents, dedicated icons (`Connection`, `RefreshRight`, `Warning`), and summary count in collapsed header.

## T-004 Red Phase
- **AC-to-Test Mapping**:
  - `AC-6` -> `T-004: MarkdownWithMermaid.vue collapses tall code blocks, Mermaid diagrams, and tables` in `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Command**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs`
- **Red Result**: Failed (`AssertionError: The input did not match the regular expression /mmd-collapsible-pre/`).

## T-004 Green & Review
- **Files Changed**: `src/components/MarkdownWithMermaid.vue`, `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Verify**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs` -> `4/4` passed.
- **Review Verdict**: Tall `<pre>` (>320px), `<table>` (>360px), and Mermaid diagrams (>420px doc / >300px compact) now collapse cleanly with scroll/gradient, expand/collapse toggle, and code copy button while preserving Mermaid zoom and SVG export.

## T-005 Red Phase
- **AC-to-Test Mapping**:
  - `AC-7` -> `T-005: CollapsibleAiMessage.vue collapses long completed AI replies in ProjectsView and ResumeView` in `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Command**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs`
- **Red Result**: Failed (missing `src/components/CollapsibleAiMessage.vue`).

## T-005 Green & Review
- **Files Changed**: `src/components/CollapsibleAiMessage.vue`, `src/views/ProjectsView.vue`, `src/views/ResumeView.vue`, `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Verify**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs` -> `5/5` passed.
- **Review Verdict**: `CollapsibleAiMessage.vue` collapses completed AI replies > 480px to 460px with soft gradient and `"展开完整回复"` / `"收起"` toggle without obscuring active streaming.

## T-006 Red Phase
- **AC-to-Test Mapping**:
  - `AC-8`, `AC-9`, `AC-7` -> `T-006: Study/Interview dual mode hides interview menus and de-interviews ProjectsView & TodayView` in `tests/sdd-agent-resilience-and-modes.test.mjs`
- **Command**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs`
- **Red Result**: Failed (`1` fail out of `6` before updating `stealthStore.ts`, `SettingsModal.vue`, `App.vue`, `ProjectsView.vue`, `TodayView.vue`).

## T-006 Green & Review
- **Files Changed**: `src/utils/stealthStore.ts`, `src/components/SettingsModal.vue`, `src/App.vue`, `src/views/ProjectsView.vue`, `src/views/TodayView.vue`, `tests/sdd-agent-resilience-and-modes.test.mjs`, `tests/sdd-ui-stealth-outline-updater.test.mjs`
- **Verify**: `node --test tests/sdd-*.test.mjs` -> `36/36` passed; `npm run build` (`vue-tsc --noEmit && vite build`) -> passed.
- **Review Verdict**: Upgraded Stealth Mode to Study/Interview dual mode (`devnote.app.mode` with legacy migration), filtered sidebar menus and auto-redirected to `today` in Study Mode, preserved `Ctrl/Cmd+Shift+H` shortcut, and de-interviewed `ProjectsView.vue` & `TodayView.vue`.
