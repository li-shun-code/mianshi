# Atomic Tasks — guided-visual-learning-and-polish

- [x] T-001: 实现 Hermes 式持久化学习记忆（`projectStore.ts` 学习大纲/小结/锚点构建 + `projectAiActions.ts` 标签解析）
  - **ACs**: AC-1, AC-2
  - **Files**: `src/utils/projectStore.ts`, `src/utils/projectAiActions.ts`, `tests/sdd-guided-visual-learning.test.mjs`
  - **Verify**: `node --test tests/sdd-guided-visual-learning.test.mjs`
  - **Depends on**: None

- [x] T-002: 后端 `project_chat_workspace` 注入 Hermes 学习记忆锚点与可视化教学引导
  - **ACs**: AC-1
  - **Files**: `src-tauri/src/commands.rs`, `src/api/tauri.ts`, `tests/sdd-guided-visual-learning.test.mjs`
  - **Verify**: `node --test tests/sdd-guided-visual-learning.test.mjs`
  - **Depends on**: T-001

- [x] T-003: 新增开源交互式图表与学习卡片组件（`MarkmapBlock.vue`, `EchartsBlock.vue`, `InteractiveStudyBlock.vue`）
  - **ACs**: AC-3
  - **Files**: `src/components/MarkmapBlock.vue`, `src/components/EchartsBlock.vue`, `src/components/InteractiveStudyBlock.vue`, `tests/sdd-guided-visual-learning.test.mjs`
  - **Verify**: `node --test tests/sdd-guided-visual-learning.test.mjs`
  - **Depends on**: None

- [x] T-004: 升级 `MarkdownWithMermaid.vue` 与 `tailwind.config.js`（`@tailwindcss/typography` + `highlight.js` + Markmap/ECharts/交互卡片 + Mermaid 节点点击追问）
  - **ACs**: AC-3, AC-6
  - **Files**: `tailwind.config.js`, `src/components/MarkdownWithMermaid.vue`, `tests/sdd-guided-visual-learning.test.mjs`
  - **Verify**: `node --test tests/sdd-guided-visual-learning.test.mjs`
  - **Depends on**: T-003

- [x] T-005: 升级 `ProjectsView.vue`（学习大纲/小结面板、可视化带学芯片、AI 回复沉淀按钮、专注阅读模式与阅读进度条 + DEC-005 变更确认与删除二次弹窗）
  - **ACs**: AC-1, AC-2, AC-3, AC-5, AC-6
  - **Files**: `src/views/ProjectsView.vue`, `tests/sdd-guided-visual-learning.test.mjs`
  - **Verify**: `node --test tests/sdd-guided-visual-learning.test.mjs`
  - **Depends on**: T-001, T-002, T-004

- [x] T-006: 学习模式整合「知识巩固」与总览升级（`App.vue`, `PracticeView.vue`, `LibraryView.vue`, `TodayView.vue`）
  - **ACs**: AC-4
  - **Files**: `src/App.vue`, `src/views/PracticeView.vue`, `src/views/LibraryView.vue`, `src/views/TodayView.vue`, `tests/sdd-guided-visual-learning.test.mjs`
  - **Verify**: `node --test tests/sdd-guided-visual-learning.test.mjs`
  - **Depends on**: T-001

- [x] T-007: `KnowledgeView.vue` 本地资料库 AI 可视化导图提炼、一键保存项目文档与全量构建测试
  - **ACs**: AC-5, AC-7
  - **Files**: `src/views/KnowledgeView.vue`, `tests/sdd-guided-visual-learning.test.mjs`
  - **Verify**: `node --test tests/sdd-*.test.mjs && npm run build`
  - **Depends on**: T-004, T-005, T-006
