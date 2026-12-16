# Technical Plan — agent-harness-v2-refactor

## 1. Architecture & Modular Boundaries

### A. Backend Rust Architecture (`src-tauri/src/`)
1. **`src-tauri/src/ai_core/` (Cohesive Agent Harness Primitives)**:
   - `skills_runtime.rs` (NEW): Discovers `.agents/skills/*/SKILL.md`, `.claude/skills/*/SKILL.md`, `~/.devnote/skills/*/SKILL.md`; embeds the complete 9-skill built-in SDD+TDD suite (`sdd`, `sdd-spec`, `sdd-plan`, `tdd-red`, `tdd-green`, `sdd-verify`, `sdd-bugfix`, `sdd-research`, `sdd-retro`) with `Project > Global > Built-in` precedence; builds lightweight catalog metadata and executes `load_skill(slug, resource_path?)` with canonical path + sensitive-file guards.
   - `memory_fs.rs` (NEW): Manages `.devnote/memory/MEMORY.md` and `.devnote/memory/<topic>.md` inside workspace roots with canonical path sandboxing; exposes `read_memory_index`, `tool_memory_read`, and `tool_memory_write`.
   - `settings_policy.rs` (NEW): Merges 3 config layers (`~/.devnote/settings.json` → `<project>/.devnote/settings.json` → `<project>/.devnote/settings.local.json`) and evaluates `permissions.allow` / `permissions.deny` `Tool(glob)` patterns.
   - `approval.rs` (EXTEND): Integrates `settings_policy::evaluate_glob_rules` into `evaluate_tool_policy` with strict precedence `hardline > deny > allow > permission_mode`.
   - `hooks.rs` (NEW): Loads `.devnote/hooks.json` (plus legacy `post_edit_hook` fallback), matches `PreToolUse` / `PostToolUse` / `Stop` hooks by tool name & file glob, enforces `is_hardline_blocked_command` + 60s timeout, and returns structured `HookOutcome { blocked, output }`.
   - `prompts.rs` (EXTEND): Splits `build_workspace_system_prompt` (cache-stable prefix: mode core, project metadata, static rules, skill/MCP metadata, memory index) from `build_volatile_turn_context` (`<turn_context>` containing active doc excerpt, active plan state, SDD phase hint, context summary) so KV cache prefixes stay stable across turns.
   - `sse.rs` (EXTRACTED from `ai_engine.rs`): `TokenUsage`, `UsageReporterCallback`, `OpenAiToolCall`, `OpenAiSseAccumulator`.
   - `web_search.rs` (EXTRACTED from `ai_engine.rs`): `WebSearchHit`, `parse_ddg_search_results`, `tool_web_search`.
   - `subagent.rs` (EXTRACTED from `ai_engine.rs`): Role registry (`explorer`, `reviewer`, `auditor`, plus `.agents/agents/*.md` custom roles) and concurrent read-only batch execution helper (`futures_util::future::join_all`, capped at 4 concurrent).
2. **`src-tauri/src/ai_engine.rs` (Clean Agent Loop Orchestrator)**:
   - Delegates SSE, web search, skills, memory, hooks, settings policy, and subagents to `ai_core::*`.
   - Registers tools: `load_skill`, `search_mcp_tools`, enhanced `mcp_call_tool` (auto-resolving `server_id` from `.mcp.json` + passed MCP registry), `memory_read`, `memory_write`, role-aware concurrent `delegate_subagent`.
   - Attaches `prompt_cache_key` (with HTTP 400/422 strip-and-retry fallback alongside `stream_options`) and Anthropic `cache_control: { "type": "ephemeral" }`.
   - Executes `PreToolUse` before tool dispatch (blocking on non-zero exit), `PostToolUse` after tool dispatch, and `Stop` verification hook before finalizing a write-mode turn (bounded self-repair loop `MAX_VERIFY_REPAIR_ROUNDS = 2`).
3. **`src-tauri/src/commands.rs` + `src-tauri/src/commands/*.rs` (Rust 2021 Facade Split)**:
   - `src-tauri/src/commands.rs` becomes a clean module root (`pub mod ...; pub use ...::*;`) preserving 100% of all 97 `commands::<fn>` paths in `lib.rs` and `web_server.rs`, plus 6 new Phase 2 commands:
     - `list_runtime_skills(project_dir: Option<String>)`
     - `load_runtime_skill(project_dir: Option<String>, slug: String, resource_path: Option<String>)`
     - `read_project_memory(project_dir: String, topic: Option<String>)`
     - `write_project_memory(project_dir: String, topic: String, content: String, summary: Option<String>)`
     - `read_project_settings_and_hooks(project_dir: String)`
     - `save_project_settings_and_hooks(project_dir: String, settings_json: String, hooks_json: String)`
   - Domain submodules under `src-tauri/src/commands/`:
     - `shared.rs` (shared structs, `ActiveStreamsState`, `load_active_runtime_provider`, path helpers)
     - `ai_providers.rs` (10 commands)
     - `knowledge.rs` (12 commands)
     - `interview.rs` (12 commands)
     - `resume_office.rs` (12 commands)
     - `app_web.rs` (9 commands)
     - `workspace_chat.rs` (10 existing + 6 new Phase 2 commands = 16 commands)
     - `quiz.rs` (6 commands)
     - `git_ops.rs` (11 commands)
     - `mcp_skills_browser_im.rs` (15 commands)

### B. Frontend Vue/TS Architecture (`src/`)
1. **Shared API & Store Upgrades**:
   - `src/api/tauri.ts`: Add IPC bridges for the 6 new Phase 2 commands + forward `mcpServers` / `customAgents` into `projectChatWorkspace`.
   - `src/utils/skillStore.ts`: Bundle all 9 SDD+TDD skills (`sdd`, `sdd-spec`, `sdd-plan`, `tdd-red`, `tdd-green`, `sdd-verify`, `sdd-bugfix`, `sdd-research`, `sdd-retro`) as standard `SKILL.md` entries alongside existing built-ins.
   - `src/composables/useWorkspaceAgentFeatures.ts` (NEW): Extracts Rules, SDD, Plan Mode, Token meter, Rewind/Fork, Project Auto-Memory, Lifecycle Hooks, and Layered Settings state out of `AssistantWorkspaceView.vue`.
2. **Three Frontend Monolith Decompositions**:
   - **`AssistantWorkspaceView.vue` (3,447 lines)** → extracts:
     - `src/components/workspace/WorkspaceHeaderBar.vue`
     - `src/components/workspace/WorkspaceMessageList.vue`
     - `src/components/workspace/WorkspaceComposer.vue`
     - `src/components/workspace/WorkspaceRightCanvas.vue`
   - **`ResumeView.vue` (2,611 lines)** → extracts:
     - `src/components/resume/ResumePreviewDialog.vue`
     - `src/components/resume/ResumeImportModal.vue`
     - `src/components/resume/ResumeHighlightDialog.vue`
   - **`SshManagerModal.vue` (1,618 lines)** → extracts:
     - `src/components/ssh/SshHostFormDialog.vue`
     - `src/components/ssh/SshTerminalPane.vue`
     - `src/components/ssh/SshFileBrowserPane.vue`

## 2. Constitution & Test Compatibility Alignment
- **UI Palette**: Strict Slate (`#0F172A` / `#1E293B` / `#475569`), neutral `#F7F8FA` / `#FFFFFF`, muted steel-blue `#336699`, zero purple hues, zero `window.alert/confirm/prompt`.
- **Session Isolation**: All stream/activity/usage/plan/memory events remain scoped by `{namespace}:{sessionId}`.
- **Zero-Weakening Test Sync**: Existing static-code tests that read `commands.rs`, `ai_engine.rs`, `AssistantWorkspaceView.vue`, `ResumeView.vue`, or `SshManagerModal.vue` will be updated only to read the whole split module tree (e.g., `commands.rs` + `commands/*.rs`), keeping every single original assertion intact.
