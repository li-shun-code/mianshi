# Decisions Log — guided-visual-learning-and-polish

## DEC-001: 拓展「可视化引导学习（带我学）」能力并精细打磨现有功能
- **Date**: 2026-12-15
- **Context**: 用户希望本应用除了写简历、模拟面试、梳理项目外，还能以**可视化的方式主动带用户学习**，同时精细打磨已有功能的交互细节。
- **Decision**: 强化可视化教学引导、AI 回复沉淀（复制/存为文档）、学习模式工作台升级及资料库可视化导图提炼。
- **Impact**: `src-tauri/src/commands.rs`, `src/views/ProjectsView.vue`, `src/views/TodayView.vue`, `src/views/KnowledgeView.vue`, `src/App.vue`。

## DEC-002: 将「知识巩固（QuestionHub）」合并入学习模式
- **Date**: 2026-12-15
- **Context**: 用户确认将其他适合学习的模块合并入学习模式。
- **Decision**: 在学习模式下保留 `today`、`projects`、`library`（知识巩固：知识闪卡 + AI 专项演练 + 知识点汇总）、`knowledge`（本地资料库）4 大工作台；并在 `PracticeView.vue` / `LibraryView.vue` / `TodayView.vue` 中隐藏跳往模拟面试的入口，保持学习模式纯粹性。
- **Impact**: `src/App.vue`, `src/views/PracticeView.vue`, `src/views/LibraryView.vue`, `src/views/TodayView.vue`。

## DEC-003: 借鉴 Hermes Agent 架构实现持久化学习记忆（大纲 + 小结 + 富交互图表）
- **Date**: 2026-12-15
- **Context**: 用户指出普通长对话在上下文超长/截断后模型会遗忘已学内容导致重复教学，需要借鉴 Hermes Agent 的持久化记忆与结构化上下文锚点架构，提供学习大纲与阶段小结，同时支持丰富且可交互的可视化图表。
- **Decision**:
  1. **Hermes 式持久化学习记忆（`learningStore.ts` / `projectStore.ts`）**：
     - 每个项目维护持久化的**学习大纲（章节/知识点树 + 状态 `pending | in_progress | mastered`）**与**阶段小结列表（Chapter Summaries & Key Takeaways）**。
     - 每次向 AI 发送请求时，后端/前端将「当前学习大纲进度 + 已掌握章节 + 最近阶段小结」作为**固定系统锚点（Pinned Learning Anchor）**注入上下文，彻底避免上下文压缩或新开会话后遗忘已学内容。
     - AI 可通过 `<workspace_doc>` / `<learning_action>` 标签或界面操作自动更新大纲进度与沉淀阶段小结。
  2. **富可视化与交互引擎（`MarkdownWithMermaid.vue` + `InteractiveStudyBlock.vue`）**：
     - 扩展 `MarkdownWithMermaid.vue` 支持全类型 Mermaid 图表（`mindmap`、`flowchart`、`sequenceDiagram`、`erDiagram`、`stateDiagram-v2`、`classDiagram`、`timeline`、`quadrantChart`、`gantt`），并支持**点击图表节点触发交互追问（「深入讲讲这个节点」）或复制**。
     - 新增交互式学习块解析与渲染（如 ```` ```study_steps ```` 分步演进卡片、```` ```study_quiz ```` 交互式自测题卡），支持直接在消息内点选交互、即时反馈并联动标记大纲进度。
- **Impact**: `src/utils/projectStore.ts`, `src/utils/projectAiActions.ts`, `src/components/MarkdownWithMermaid.vue`, `src/components/InteractiveStudyBlock.vue`, `src/views/ProjectsView.vue`, `src-tauri/src/commands.rs`。

## DEC-004: 强化平台内容阅读体验（排版呼吸感、专注阅读模式与阅读进度）
- **Date**: 2026-12-15
- **Context**: 用户强调平台有大量技术文档、AI 讲解与资料供用户阅读，需重点关注阅读体验。
- **Decision**:
  1. **排版呼吸感升级（`MarkdownWithMermaid.vue`）**：优化正文默认字号与行高（`1.8`）、段落与标题间距、引用块与列表视觉层次、表格留白，避免长文密不透风。
  2. **专注阅读与字号切换（`ProjectsView.vue` & `KnowledgeView.vue`）**：项目文档阅读区提供「专注阅读」切换（收起两侧栏、以舒适阅读行宽居中展示）及「标准 / 大号」阅读字号切换，长文滚动时显示顶部细进度条与右下角「回到顶部」按钮。
- **Impact**: `src/components/MarkdownWithMermaid.vue`, `src/views/ProjectsView.vue`, `src/views/KnowledgeView.vue`, `src/styles/main.css`。

## DEC-005: 修复项目管理 AI 未确认直接改文件 Bug，并支持带确认弹窗的删除文件
- **Date**: 2026-12-15
- **Context**: 用户反馈项目管理中 AI 在未确认好用户需求前就直接创建或编辑文件，且需要支持删除文件但必须先弹出确认弹窗经用户确认后才能删除。
- **Decision**:
  1. **需求先澄清、变更先确认**：更新 `project_chat_workspace` 系统提示词，要求需求不明确时先向用户澄清确认，严禁未经确认直接修改文件；前端取消静默自动落库，改为在 AI 消息内渲染「待确认的文档变更」预览卡片，需用户点击「确认执行变更」后才写入。
  2. **支持删除文件（强制确认弹窗）**：在 `projectStore.ts`、`projectAiActions.ts`、`commands.rs` 与 `ProjectsView.vue` 中新增 `delete_doc` / `<workspace_delete path="..." />` 动作支持；凡包含删除操作的变更在执行前必须弹出 `ElMessageBox.confirm` 确认弹窗列出待删除文档清单，经用户明确确认后才执行删除（并保留在变更批次中支持撤回）。
- **Impact**: `src-tauri/src/commands.rs`, `src/utils/projectStore.ts`, `src/utils/projectAiActions.ts`, `src/utils/resumeChatHistory.ts`, `src/views/ProjectsView.vue`。

