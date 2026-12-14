# TDD Log: project-multi-docs-workspace

## Red Phase

- **Executed at**: 2026-12-15
- **Command**: `node --test tests/sdd-project-multi-docs.test.mjs`
- **Result**: 5/5 failed as expected (Red verified)
  - `AC-1`: Failed (`AssertionError: project.docs must be an array`)
  - `AC-2`: Failed (`TypeError: Cannot read properties of undefined (reading '0')` — `proj.docs` not yet implemented)
  - `AC-3`: Failed (`AssertionError: package.json dependencies must include mermaid`)
  - `AC-4`: Failed (`AssertionError: ProjectsView must use MarkdownWithMermaid`)
  - `AC-5`: Failed (`AssertionError: App.vue must track sidebarCollapsed state`)

## Green Phase

- **Executed at**: 2026-12-15
- **Command**: `node --test tests/sdd-resume-projects-ui.test.mjs tests/sdd-project-multi-docs.test.mjs && npm run build`
- **Result**: 11/11 tests passed (5 new + 6 regression), `vue-tsc --noEmit && vite build` succeeded with 0 errors (`built in 8.96s`).
- **Key Production Changes**:
  - Installed `mermaid` in `package.json`.
  - Upgraded `src/utils/projectStore.ts` with `ProjectDocRecord`, default top-level `项目总览` (`group: ''`, no preset folders), lossless legacy `businessNotes` migration, full multi-doc & custom group CRUD (`createProjectDoc`, `updateProjectDoc`, `appendToProjectDoc`, `deleteProjectDoc`, `renameProjectDocGroup`, `listProjectDocGroups`), and `exportProjectDocsToMarkdown`.
  - Created `src/components/MarkdownWithMermaid.vue` with blue-and-white Mermaid rendering, unique render IDs, zoom modal (75%–150%), SVG download, and syntax-error fallback.
  - Upgraded `src/views/ProjectsView.vue` with top-level + collapsible custom business groups doc tree, keyword search, flowchart/ER template insertion, Markdown export, Mermaid rendering in both docs and AI chat bubbles, active-doc + outline AI context injection, and 「追加到当前文档」 / 「另存为新文档」 actions.
  - Upgraded `src/App.vue` with one-click collapsible sidebar (`sidebarCollapsed`), `mianshi.sidebar.collapsed` localStorage persistence, and `el-tooltip` hover hints.
