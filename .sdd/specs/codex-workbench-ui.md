# Living Spec — codex-workbench-ui

> Auto-maintained by `sdd-gate.js merge-spec`. Represents the current shipped behavior for domain `codex-workbench-ui`.

## Feature Update: codex-workbench-ui (2026-12-17T02:09:06.042Z)

## Living Spec Delta
- **Domain**: `codex-workbench-ui`
- **ADDED**:
  - Codex 3-pane split workbench (`CodexWorkbenchPane.vue`) with docked Review Diff, line-level Inline Comments -> AI prompt dispatch, Worktree management, embedded Harness runtime, and Project Docs.
  - Integrated bottom terminal & quick-action dock (`CodexTerminalDock.vue`) toggled by `⌘J`/`Ctrl+J` unifying project checks and background processes.
  - Thread Pin, Fork (from sidebar or any message turn), and Local/Worktree execution target metadata in `resumeChatHistory.ts`.
  - Global Codex Light/Dark design token system and 1-click sidebar theme toggle.
- **MODIFIED**:
  - `App.vue`, `AssistantWorkspaceView.vue`, `ToolActivityTimeline.vue`, `KnowledgeView.vue`, `SettingsModal.vue`, and `AiSettingsView.vue` restyled to unified Codex minimalist Slate Light/Dark visual language while keeping 100% functional parity.
- **REMOVED**:
  - None (100% legacy feature parity preserved per `baseline.md`).
