# TDD Log: workspace-consolidation-and-closed-loop-redesign

## Red Phase

- **Executed at**: 2026-12-15
- **Command**: `node --test tests/sdd-workspace-redesign.test.mjs`
- **Result**: 6/6 failed as expected (Red verified)
  - `AC-1`: Failed (`InterviewHubView.vue must exist`)
  - `AC-2`: Failed (`replaceProjectDocContent must be exported`)
  - `AC-3`: Failed (`HallView must load projects from projectStore`)
  - `AC-4`: Failed (`src/utils/jobStore.ts must exist`)
  - `AC-5`: Failed (`PracticeView must render answers with MarkdownWithMermaid`)
  - `AC-6`: Failed (`TodayView must remove oversized decorative landscape hero`)

## Green Phase

- **Executed at**: 2026-12-15
- **Command**: `node --test tests/sdd-resume-projects-ui.test.mjs tests/sdd-project-multi-docs.test.mjs tests/sdd-workspace-redesign.test.mjs && npm run build`
- **Result**: 17/17 tests passed (6 new + 11 regression), `vue-tsc --noEmit && vite build` succeeded with 0 errors (`built in 8.58s`).
- **Key Production Changes**:
  - Consolidated `src/App.vue` sidebar into 6 primary workspaces + 2 settings and mounted `src/views/InterviewHubView.vue` & `src/views/QuestionHubView.vue`.
  - Upgraded `src/utils/projectStore.ts`, `src/components/MarkdownWithMermaid.vue`, and `src/views/ProjectsView.vue` to a max-2-column spacious reading layout (AI assistant collapsed by default, auto-collapsing doc tree when opened), Notion/Feishu-grade Markdown typography, and AI overwrite/append/save-as-new with automatic snapshots (`snapshots`, max 10) + 1-click undo & version history restore.
  - Upgraded `src/views/HallView.vue` to select projects from the project library and inject `exportProjectDocsToMarkdown` context into `startInterview`.
  - Created `src/utils/jobStore.ts` and upgraded `src/views/JobsView.vue` with stage filter pills, keyword search, resume/project linking, and AI JD prediction dialog (with 1-click add to flashcards or mock interview).
  - Upgraded `src/views/PracticeView.vue` (MarkdownWithMermaid rendering, delete card, case-insensitive search, AI answer evaluation) and `src/views/LibraryView.vue` (collapsible category mastery bars, due/weak filters, delete card).
  - Rebuilt `src/views/TodayView.vue` into a compact live dashboard aggregating upcoming interviews, project/doc counts, due/weak cards, and recent mock interview score.
