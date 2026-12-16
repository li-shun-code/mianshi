# Atomic Tasks — eye-friendly-clean-symmetric-ui

- [ ] T-001: 护眼全局主色降饱和与基础排版样式升级（`src/styles/main.css`, `.sdd/constitution.md`）
  - **ACs**: AC-1
  - **Files**: `src/styles/main.css`, `.sdd/constitution.md`, `tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`
  - **Verify**: `node --test tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`
  - **Depends on**: None

- [ ] T-002: Markdown 阅读与交互图表组件去蓝字刺眼（`MarkdownWithMermaid.vue`, `MarkmapBlock.vue`, `EchartsBlock.vue`, `InteractiveStudyBlock.vue`）
  - **ACs**: AC-2
  - **Files**: `src/components/MarkdownWithMermaid.vue`, `src/components/MarkmapBlock.vue`, `src/components/EchartsBlock.vue`, `src/components/InteractiveStudyBlock.vue`, `tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`
  - **Verify**: `node --test tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`
  - **Depends on**: T-001

- [ ] T-003: 左侧导航栏清爽与对称收敛（`src/App.vue`）
  - **ACs**: AC-3
  - **Files**: `src/App.vue`, `tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`
  - **Verify**: `node --test tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`
  - **Depends on**: T-001

- [ ] T-004: `ProjectsView.vue` 三栏等高对齐、顶栏次要操作入「更多」下拉菜单与聊天芯片单行化
  - **ACs**: AC-4
  - **Files**: `src/views/ProjectsView.vue`, `tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`, `tests/sdd-ui-stealth-outline-updater.test.mjs`
  - **Verify**: `node --test tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`
  - **Depends on**: T-002

- [ ] T-005: `TodayView.vue`、`KnowledgeView.vue`、`PracticeView.vue`、`LibraryView.vue` 对称降噪与全量回归构建验证
  - **ACs**: AC-5, AC-6
  - **Files**: `src/views/TodayView.vue`, `src/views/KnowledgeView.vue`, `src/views/PracticeView.vue`, `src/views/LibraryView.vue`, `tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`
  - **Verify**: `node --test tests/sdd-*.test.mjs && npm run build`
  - **Depends on**: T-003, T-004
