# Specification — agent-harness-v2-refactor

## 1. Goal
Upgrade DevNote Studio's pure-client Agent Runtime to full parity with modern Claude Code / Codex / Anthropic Harness standards (P0 + P1 + P2 per `DEC-001`) while refactoring the repository's 5 largest monolithic files into clean, cohesive domain modules with 100% functional parity (`DEC-002`).

## 2. Non-Goals
- No OS-level container/VM sandboxing (Docker / Seatbelt / Bubblewrap) or multi-process daemon App/Exec Server (single Rust backend + workspace path/command guard remains the architecture).
- No multi-agent parallel *write* orchestration across Git worktrees in this round (concurrent Subagents are strictly read-only).
- No removal or simplification of any existing feature, command, dialog, or route listed in `baseline.md`.

## 3. Functional Requirements

### Part A — Agent Harness Phase 2 (P0 + P1 + P2)
1. **Standard `SKILL.md` Progressive Disclosure Runtime + Built-in SDD+TDD Skill Suite (P0, `DEC-003`)**:
   - Discover standard `SKILL.md` skills from project `.agents/skills/*/SKILL.md`, `.claude/skills/*/SKILL.md`, and user-global `~/.devnote/skills/*/SKILL.md` (parsing YAML frontmatter `name` & `description`).
   - Bundle the complete 9-skill SDD+TDD engineering workflow suite (`sdd`, `sdd-spec`, `sdd-plan`, `tdd-red`, `tdd-green`, `sdd-verify`, `sdd-bugfix`, `sdd-research`, `sdd-retro`) as first-class built-in `SKILL.md` skills in both `skills_runtime.rs` and `skillStore.ts` with resolution precedence `Project > User Global > Built-in` (zero-config out of the box, project-overridable).
   - Inject only lightweight `name + description` metadata into the stable system prompt catalog; expose a read-only runtime tool `load_skill(slug, resource_path?)` so the Agent loads full `SKILL.md` instructions or bundled reference files on demand without bloating context.
2. **MCP Registry Auto-Discovery & Dynamic Tool Routing (P0)**:
   - Support reading project `.mcp.json` and configured MCP servers passed from the frontend (`mcpStore.ts`), exposing a compact tool directory and `search_mcp_tools(query)` + enhanced `mcp_call_tool(server_id?, tool_name, arguments, ...)` that resolves `transport/command/url` automatically from the registered server config instead of requiring the model to guess connection strings.
3. **True Prompt Cache Stable Prefix Separation (P0)**:
   - Separate `build_workspace_system_prompt` into a **cache-stable system prompt** (mode rules + project metadata + static rule files + skill/MCP metadata) and a **volatile turn context block** (`<turn_context>` containing active doc excerpt, active plan state, SDD phase hint, context summary) appended to the current user message so switching open docs or updating plan progress never invalidates the KV cache prefix.
   - Pass `prompt_cache_key` (derived from `project_id + session_id` or `project_id`) on OpenAI-compatible requests (with automatic 400/422 fallback if unsupported by a third-party gateway) and `cache_control: { "type": "ephemeral" }` on Anthropic requests.
4. **Cross-Session Project Auto-Memory (P1)**:
   - Backed by `.devnote/memory/MEMORY.md` (index) and `.devnote/memory/<topic>.md` inside the workspace root (strictly path-sandboxed, sensitive file patterns blocked).
   - Inject `MEMORY.md` index (capped at 4,000 chars) into workspace context and expose `memory_read(topic?)` and `memory_write(topic, content, summary?)` tools (requiring workspace write permission for `memory_write`) plus Tauri/Web commands to inspect/edit project memories.
5. **Full Lifecycle Hooks Engine & Bounded Verify-Fix Loop (P1)**:
   - Load structured hooks from `.devnote/hooks.json` (plus backward compatibility with `postEditHookCommand`) supporting 3 lifecycle events:
     - `PreToolUse` (matcher by tool name / path glob; non-zero exit code blocks the tool call and returns stderr/stdout reason to the Agent)
     - `PostToolUse` (matcher by tool name / file extension glob, e.g. `*.ts`, `*.rs`)
     - `Stop` (verification gate command run before finalizing a write-mode turn; if it fails, automatically feed the failure output back into the Agent loop for up to `MAX_VERIFY_REPAIR_ROUNDS = 2` bounded self-repair rounds).
   - Every hook command is guarded by `is_hardline_blocked_command`, workspace root sandboxing, and 60s timeout.
6. **Concurrent & Role-Based Subagent Dispatch (P1)**:
   - Extend `delegate_subagent` with an optional `role` parameter (`explorer` | `reviewer` | `auditor` | custom role loaded from `.agents/agents/*.md` or `agentStore.ts`) with role-specific system instructions and read-only tool boundaries.
   - When the model emits multiple `delegate_subagent` tool calls in a single assistant round, execute them **concurrently** (`futures_util::future::join_all`, capped at 4 concurrent subagents) and return results in original tool-call order.
7. **Layered Settings & Glob Permission Rules (P2)**:
   - Merge 3 configuration layers in ascending precedence: `~/.devnote/settings.json` → `<project>/.devnote/settings.json` → `<project>/.devnote/settings.local.json`.
   - Support `permissions.allow` and `permissions.deny` rule lists using `Tool(glob)` syntax (e.g. `Bash(npm test *)`, `Bash(git status)`, `Read(.env*)`, `Edit(src/generated/**)`).
   - Precedence in `ai_core/approval.rs`: hardline blocklist > `permissions.deny` > `permissions.allow` > active permission mode (`plan` / `ask` / `accept_edits` / `bypass`). Expose a settings/rules viewer command & UI section.

### Part B — Full-Repo 5-Monolith Structural Refactor (`DEC-002`)
8. **Backend Rust Modularization**:
   - Refactor `src-tauri/src/commands.rs` (6,701 lines) into `src-tauri/src/commands/` domain submodules (`mod.rs` re-exporting all 97 existing commands + new Phase 2 commands so `lib.rs` and `web_server.rs` remain 100% intact).
   - Refactor `src-tauri/src/ai_engine.rs` (3,689 lines) by extracting `sse.rs`, `web_search.rs`, `hooks.rs`, `skills_runtime.rs`, `memory_fs.rs`, `subagent.rs`, and `settings_policy.rs` into `src-tauri/src/ai_core/`.
9. **Frontend Vue Modularization**:
   - Split `src/views/AssistantWorkspaceView.vue` (3,447 lines) into cohesive `src/components/workspace/` components + `src/composables/useWorkspaceAgentFeatures.ts`.
   - Split `src/views/ResumeView.vue` (2,611 lines) into cohesive `src/components/resume/` dialog/panel subcomponents.
   - Split `src/components/SshManagerModal.vue` (1,618 lines) into cohesive `src/components/ssh/` host-form, terminal, and file-browser subcomponents.
   - Target: significantly reduce each monolith's line count while keeping zero regressions across all 129 existing tests and `npm run build`.

## 4. Edge Cases & Constraints
- All file paths in `load_skill`, `memory_read`, `memory_write`, `.devnote/hooks.json`, and `.devnote/settings*.json` must be canonicalized inside allowed roots; symlinks escaping root or touching `.env`/`.key`/`.pem`/credentials are rejected.
- Third-party OpenAI gateways that reject `prompt_cache_key` or `stream_options` with HTTP 400/422 must gracefully strip the unsupported key and retry once.
- Constitution red lines remain binding: Slate typography, `#336699` steel-blue accent, zero purple hues, zero native `alert/confirm/prompt`, `{namespace}:{sessionId}` isolation, imperative DOM remount guard, `npm run build` 0 errors.

## 5. Acceptance Criteria
- **AC-1 (`SKILL.md` Runtime + Built-in SDD Suite)**: Backend discovers `.agents/skills/*/SKILL.md` / `.claude/skills/*/SKILL.md` / `~/.devnote/skills/*/SKILL.md` and bundles all 9 built-in SDD+TDD skills (`sdd`, `sdd-spec`, `sdd-plan`, `tdd-red`, `tdd-green`, `sdd-verify`, `sdd-bugfix`, `sdd-research`, `sdd-retro`) with `Project > Global > Built-in` precedence; system prompt injects metadata only, and `load_skill` returns full instructions or bundled reference files while blocking path traversal.
- **AC-2 (MCP Auto-Discovery & Routing)**: Backend reads `.mcp.json` + passed server configs, exposes `search_mcp_tools`, and `mcp_call_tool` resolves `server_id` automatically without requiring raw command/url parameters.
- **AC-3 (Prompt Cache Prefix Separation)**: `prompts.rs` separates stable system prompt from volatile `<turn_context>` payload; `ai_engine.rs` attaches `prompt_cache_key` (with 400/422 fallback) and Anthropic `cache_control: ephemeral`.
- **AC-4 (Cross-Session Auto-Memory)**: `memory_fs.rs` reads/writes `.devnote/memory/MEMORY.md` & topic files with path/sensitive guards; `memory_read` & `memory_write` tools are registered and exposed to the UI/commands.
- **AC-5 (Lifecycle Hooks & Verify-Fix Loop)**: `hooks.rs` parses `.devnote/hooks.json`, enforces `PreToolUse` blocking on non-zero exit, runs matcher-filtered `PostToolUse`, and runs `Stop` hook with bounded (max 2 rounds) self-repair feedback.
- **AC-6 (Concurrent Role-Based Subagents)**: `delegate_subagent` supports `role` selection and executes multiple read-only subagent calls concurrently via `join_all` (max 4 concurrent).
- **AC-7 (Layered Settings & Glob Permissions)**: `settings_policy.rs` merges 3 settings layers and evaluates `permissions.allow` / `permissions.deny` glob patterns in `approval.rs` with strict precedence (`hardline > deny > allow > mode`).
- **AC-8 (Backend Refactor Parity)**: `src-tauri/src/commands/` and `src-tauri/src/ai_core/` modular splits preserve 100% of all 97 existing commands + new commands across `lib.rs`, `web_server.rs`, and `tauri.ts`.
- **AC-9 (Frontend Refactor Parity)**: `AssistantWorkspaceView.vue`, `ResumeView.vue`, and `SshManagerModal.vue` are cleanly decomposed into domain subcomponents/composables with 100% feature parity and `npm run build` 0 errors.
- **AC-10 (Zero Regression & Constitution Gate)**: Full Node regression suite (`tests/sdd-*.test.mjs` excl. homepage smoke) + all new Phase 2 tests pass 100% with 0 stubs, 0 skipped tests, and 0 constitution violations.
