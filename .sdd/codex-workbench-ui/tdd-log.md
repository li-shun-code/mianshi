# TDD Log — codex-workbench-ui

## Wave 1 (`T-001` ~ `T-003`)
- **RED**: Added `tests/sdd-codex-workbench-ui.test.mjs` and `tests/sdd-codex-review-comments.test.mjs` verifying thread Pin/Fork/ExecutionTarget, numbered unified diff parsing & inline comment prompt building, Codex `--cx-*` light/dark tokens & `toggleLightDarkTheme()`, and constitution red-line checks (zero purple classes, zero native popups).
- **GREEN**: Implemented `resumeChatHistory.ts` extensions, `codexReviewComments.ts`, `themeStore.ts` (`toggleLightDarkTheme`, `--cx-*` CSS vars), and `src/styles/main.css` (`html.devnote-dark`).

## Wave 2 (`T-004` ~ `T-006`)
- **GREEN**: Built `CodexWorkbenchPane.vue` (Review Diff + Inline Comments -> AI fix, Worktree, Embedded Harness, `#docs` slot), `CodexTerminalDock.vue` (`⌘J` / `Ctrl+J` Quick Action presets + `bg_process_*` monitor + Send-to-AI), and restyled `ToolActivityTimeline.vue`, `KnowledgeView.vue`, `SettingsModal.vue`, and `AiSettingsView.vue` to unified Codex Light/Dark surfaces.

## Wave 3 (`T-007` ~ `T-008`)
- **GREEN**: Integrated sidebar Pin/Fork, Worktree badges, quick `资料库` entry, and 1-click Light/Dark toggle in `src/App.vue`; integrated `<CodexWorkbenchPane>`, `<CodexTerminalDock>`, Composer `Local/Worktree` switcher, and Turn Fork in `src/views/AssistantWorkspaceView.vue`.
- **Visual E2E Catch & Fix**: Live Cloud VM Playwright inspection revealed `handleToggleLightDark()` in `src/App.vue` toggled storage state without calling `applyThemeToDocument(next)`. Fixed immediately, rebuilt (`vue-tsc --noEmit && vite build`), re-ran all `191/191` unit tests, and re-verified `dark_active_verified: true` with zero console/page errors across all 4 live screenshots.
