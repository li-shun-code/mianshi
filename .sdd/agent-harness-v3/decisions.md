# Decisions Log — `agent-harness-v3`

## DEC-001: Phase 3 Three-Pillar Scope
- **Date**: 2026-12-16
- **Context**: Following the Phase 2 completion and post-Phase-2 gap analysis against the reference agent harness architecture, the user prioritized the top 3 high-ROI runtime capabilities.
- **Decision**: Scope `agent-harness-v3` strictly to: (1) Persistent MCP session pool + `resources`/`prompts` protocol support, (2) Persistent background process tools (`bg_start`/`bg_status`/`bg_send_input`/`bg_kill`) + automatic large-output disk offload, and (3) Writable subagents with Git Worktree isolation (`delegate_subagent(writable=true, worktree=true)`).
- **Rejected Alternatives**: OS kernel sandboxing (`sandbox-exec`/`bwrap`), Agent Teams peer mailbox, and long-horizon two-stage relay harness (deferred to later phases).
- **Impact**: `spec.md`, `plan.md`, `tasks.md`, `src-tauri/src/ai_core/`, `src-tauri/src/commands/`, `src-tauri/src/ai_engine.rs`, `src/composables/useWorkspaceAgentFeatures.ts`, `src/components/workspace/WorkspaceRightCanvas.vue`.
