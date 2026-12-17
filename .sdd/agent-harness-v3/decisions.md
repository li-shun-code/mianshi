# Decisions Log — `agent-harness-v3`

## DEC-001: Phase 3 Three-Pillar Scope
- **Date**: 2026-12-16
- **Context**: Following the Phase 2 completion and post-Phase-2 gap analysis against the reference agent harness architecture, the user prioritized the top 3 high-ROI runtime capabilities.
- **Decision**: Scope `agent-harness-v3` strictly to: (1) Persistent MCP session pool + `resources`/`prompts` protocol support, (2) Persistent background process tools (`bg_start`/`bg_status`/`bg_send_input`/`bg_kill`) + automatic large-output disk offload, and (3) Writable subagents with Git Worktree isolation (`delegate_subagent(writable=true, worktree=true)`).
- **Rejected Alternatives**: OS kernel sandboxing (`sandbox-exec`/`bwrap`), Agent Teams peer mailbox, and long-horizon two-stage relay harness (deferred to later phases).
- **Impact**: `spec.md`, `plan.md`, `tasks.md`, `src-tauri/src/ai_core/`, `src-tauri/src/commands/`, `src-tauri/src/ai_engine.rs`, `src/composables/useWorkspaceAgentFeatures.ts`, `src/components/workspace/WorkspaceRightCanvas.vue`.

## DEC-002: Spec Approval, Hermes+Codex Alignment & Offline-First Testing Policy
- **Date**: 2026-12-17
- **Context**: User confirmed updating `.sdd/constitution.md`, proceeding into `agent-harness-v3` planning as the next step toward the self-developed Hermes-Agent + Codex-superset architecture, and explicitly instructed that real model API testing should only be used when strictly necessary.
- **Decision**:
  1. Lock `spec.md` (`spec_approved: true`) and enter `PLAN_REVIEW`.
  2. Default all intermediate TDD Red/Green runs to offline Rust unit tests (`cargo test`), loopback HTTP/stdio mocks, Node contract tests (`tests/*.test.mjs`), and `npm run build`.
  3. Upon completing all `agent-harness-v3` tasks, execute one comprehensive final end-to-end test pass against the user's real model gateway (without ever persisting the API key to disk/repo) covering both existing core workflows and new `agent-harness-v3` capabilities, fixing any issues discovered.
- **Impact**: `.sdd/state.json`, `plan.md`, `tasks.md`.

## DEC-003: Modular `ai_core` + `commands/harness_v3.rs` Architecture
- **Date**: 2026-12-17
- **Context**: `src-tauri/src/ai_engine.rs` (~4,700L) and `src-tauri/src/commands/mcp_skills.rs` are already large. Putting new pool/process/offload logic directly inline would bloat existing files and create merge conflicts across parallel tasks.
- **Decision**: Isolate all new runtime engines into dedicated, unit-tested `ai_core` modules (`output_offload.rs`, `mcp_pool.rs`, `bg_process.rs`) plus `commands/harness_v3.rs`, keeping `ai_engine.rs` and `mcp_skills.rs` changes minimal and focused on schema/routing wiring.
- **Impact**: `src-tauri/src/ai_core/mod.rs`, `src-tauri/src/ai_core/{output_offload,mcp_pool,bg_process,subagent}.rs`, `src-tauri/src/commands/harness_v3.rs`, `src-tauri/src/commands.rs`.
