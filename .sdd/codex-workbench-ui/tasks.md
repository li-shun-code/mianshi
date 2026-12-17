# Tasks — codex-workbench-ui

## Wave 1: Core Contracts, Diff Inline Comments & Codex Theme Tokens

- [x] T-001: Extend `resumeChatHistory.ts` with thread Pin, Fork, and Local/Worktree execution target metadata
  - **ACs**: AC-2
  - **Baseline**: A (Thread lists, backward-compatible localStorage sessions)
  - **Files**: `src/utils/resumeChatHistory.ts`, `tests/sdd-codex-workbench-ui.test.mjs`
  - **Verify**: `node --test tests/sdd-codex-workbench-ui.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-002: Create `codexReviewComments.ts` for numbered unified diff parsing and line-specific AI fix prompt formatting
  - **ACs**: AC-4
  - **Baseline**: B (Git Diff review)
  - **Files**: `src/utils/codexReviewComments.ts`, `tests/sdd-codex-review-comments.test.mjs`
  - **Verify**: `node --test tests/sdd-codex-review-comments.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-003: Upgrade `src/styles/main.css` and `src/utils/themeStore.ts` with Codex Light/Dark design tokens and 1-click `toggleLightDarkTheme()`
  - **ACs**: AC-1
  - **Baseline**: D (4 built-in theme presets + custom theme editor + dark mode tokens)
  - **Files**: `src/styles/main.css`, `src/utils/themeStore.ts`
  - **Verify**: `node --test tests/sdd-codex-workbench-ui.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

## Wave 2: Codex Split-Pane, Bottom Terminal Dock & Full-App Visual Restyle

- [x] T-004: Build docked resizable `CodexWorkbenchPane.vue` (Review Diff + Inline Comments -> AI fix, Worktree, Embedded Harness, Project Docs)
  - **ACs**: AC-3, AC-4
  - **Baseline**: B (Right panels: Project Docs, Learning Outline, Harness 5 tabs, GitWorkspaceDrawer Diff/Worktree/Commit/Discard)
  - **Files**: `src/components/workspace/CodexWorkbenchPane.vue`
  - **Verify**: `npm run build`
  - **Depends on**: T-002, T-003
  - **Parallel**: Yes (disjoint files)

- [x] T-005: Build collapsible `CodexTerminalDock.vue` (`⌘J` / `Ctrl+J` bottom terminal with Quick Action chips, live output, bg processes & Send-to-AI)
  - **ACs**: AC-5
  - **Baseline**: B (`ProjectCheckPanel` safe presets & `bg_process_*` background process monitor)
  - **Files**: `src/components/workspace/CodexTerminalDock.vue`
  - **Verify**: `npm run build`
  - **Depends on**: T-003
  - **Parallel**: Yes (disjoint files)

- [x] T-006: Restyle `ToolActivityTimeline.vue`, `KnowledgeView.vue`, `SettingsModal.vue`, and `AiSettingsView.vue` to unified Codex Light/Dark aesthetics
  - **ACs**: AC-1, AC-7
  - **Baseline**: B (`ToolActivityTimeline`), C (`KnowledgeView` 100% actions), D (`SettingsModal` 3 tabs & `AiSettingsView` 100% controls)
  - **Files**: `src/components/ToolActivityTimeline.vue`, `src/views/KnowledgeView.vue`, `src/components/SettingsModal.vue`, `src/views/AiSettingsView.vue`
  - **Verify**: `npm run build && node --test tests/sdd-codex-workbench-ui.test.mjs`
  - **Depends on**: T-003
  - **Parallel**: Yes (disjoint files)

## Wave 3: Shell & Workspace Integration + Verification

- [x] T-007: Upgrade `src/App.vue` Codex sidebar (Pin/Fork thread actions, Worktree badges, quick `资料库` entry, 1-click Light/Dark theme toggle)
  - **ACs**: AC-1, AC-2
  - **Baseline**: A (Left sidebar, collapsible rail, mobile drawer, projects, threads, `⌘K`, bottom utility bar, all global modals)
  - **Files**: `src/App.vue`
  - **Verify**: `npm run build`
  - **Depends on**: T-001, T-003
  - **Parallel**: Yes (disjoint files)

- [x] T-008: Integrate `CodexWorkbenchPane`, `CodexTerminalDock` (`⌘J`), Composer `Local/Worktree` switcher, and Turn Fork into `AssistantWorkspaceView.vue`
  - **ACs**: AC-2, AC-3, AC-4, AC-5, AC-6, AC-8
  - **Baseline**: B (All Main Workspace header, message stream, study bar, composer, `/` & `@`, approvals, drawers)
  - **Files**: `src/views/AssistantWorkspaceView.vue`
  - **Verify**: `npm run build && node --test tests/sdd-codex-workbench-ui.test.mjs tests/sdd-codex-review-comments.test.mjs`
  - **Depends on**: T-001, T-002, T-004, T-005, T-006
  - **Parallel**: Yes (disjoint files)
