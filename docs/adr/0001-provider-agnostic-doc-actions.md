# ADR 0001: Provider-Agnostic Workspace Action Protocol, Permission Gating & Native Execution Receipts

Status: Updated (2026-12-17)

Project AI assistants in **ls-agent** run across both OpenAI-compatible HTTP APIs and local coding CLIs (`claude`, `codex`, `pi`, custom CLI), which do not share a single native function-calling wire protocol.

## Decision

1. **Zero-Escape XML Document Action Protocol (with JSON Fallback)**: For in-app project documentation mutations (directories and Markdown documents), assistants emit zero-escape `<workspace_doc>`, `<workspace_mkdir>`, `<workspace_move>`, and `<workspace_delete>` tags (with legacy `<workspace_actions>` JSON fallback). The frontend folds these blocks during streaming and applies them as an atomic **Change Batch** with one-click full revert.
2. **Permission-Gated Execution (Four-Tier Control)**: Automated application is governed by the active **Permission Mode** (`plan`, `ask`, `accept_edits`, `bypass`). Destructive deletions (`delete_doc`) are never auto-applied and always require explicit confirmation; overwrites capture a reversible **Snapshot**.
3. **Native Function Calling & Desktop Execution Receipts**: For OpenAI-compatible providers in **Work** mode, `ai_core` additionally exposes native workspace tools (`read_file`, `search_code`, `patch_file`, `write_file`, `run_workspace_command`, `delegate_subagent`, `mcp_call_tool`, `web_search`, `memory_read`/`memory_write`). Desktop test runs emit sequence-checked **Execution Receipts** (`AgentRunEvidence` / `task_core`) scoped to `(threadId, turnId, toolCallId)` so verification outcomes are cryptographically/structurally isolated from model prose.

## Considered Options

- **OpenAI native function calling only**: cleaner for HTTP APIs, but incompatible with arbitrary local CLI providers for in-app document trees.
- **Unconditional auto-apply on every turn**: fast, but unsafe once Work mode gained real filesystem and command execution.

## Consequences

- Every AI provider (API or CLI) can organize nested project documentation without provider-specific adapters.
- Local code edits and test runs follow strict permission gating, per-turn Git checkpoints, and tamper-resistant desktop execution receipts.
