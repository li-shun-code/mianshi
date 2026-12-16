# Technical Plan — 可视化引导学习（Hermes 式记忆架构 + 富交互图表）与精细打磨

## 1. Architecture & Data Flow

### 1.1 Hermes 式持久化学习记忆（`projectStore.ts` + `projectAiActions.ts` + `commands.rs`）
- **数据结构**：在 `ProjectRecord` 中新增可选 `learningState?: ProjectLearningState`：
  - `outline: LearningOutlineNode[]`（`id`, `title`, `goal`, `status: 'pending' | 'in_progress' | 'mastered'`, `summary?`, `updatedAt`）
  - `summaries: LearningSummaryRecord[]`（`id`, `title`, `takeaways`, `openQuestions`, `createdAt`）
- **防遗忘上下文锚点**：新增 `buildLearningAnchorText(project)`，将当前学习大纲进度（已掌握 / 学习中 / 待学）及最近 3 条阶段小结压缩为结构化文本块，随每次 `project_chat_workspace` 请求发送给 Rust 后端并注入系统提示词，确保长对话压缩或新开会话后 AI 绝不重复讲解已掌握内容。
- **AI 自动更新协议**：`projectAiActions.ts` 扩展解析 `<learning_outline>`（支持增量/全量章节节点）与 `<learning_summary>` 标签，并在 `splitStreamingWorkspaceReply` 中折叠流式标签、展示进度提示。

### 1.2 开源可视化与阅读排版引擎
- **排版与高亮**：在 `tailwind.config.js` 启用 `@tailwindcss/typography`，在 `MarkdownWithMermaid.vue` 中接入 `highlight.js`（配合 `github.css` 浅色主题）与 `prose` 排版规范（`1.8` 行高、呼吸感间距），并支持 `fontSize: 'normal' | 'large'` 档位。
- **富交互可视化**：
  - `MarkmapBlock.vue`：使用 `markmap-lib` (`Transformer`) + `markmap-view` (`Markmap`) 将 ```` ```markmap ```` Markdown 渲染为可点击折叠/展开、缩放拖拽、一键适应窗口的交互式思维导图。
  - `EchartsBlock.vue`：使用 `echarts` 动态按需渲染 ```` ```echarts ```` JSON 配置（关系图、树图、桑基图、雷达图、趋势图等，自带 Tooltip 与图例交互），含安全 JSON 解析与错误回退。
  - `InteractiveStudyBlock.vue`：渲染 ```` ```study_steps ````（交互式分步演进卡片）与 ```` ```study_quiz ````（交互式随堂自测卡），支持即时反馈。
  - **Mermaid 节点交互**：在 `MarkdownWithMermaid.vue` 中监听渲染后 SVG 节点点击事件，提取节点文本并弹出轻量操作条（「复制节点」 / 「追问 AI：深入讲讲此节点」），通过 `@ask-node` 事件联动 `ProjectsView.vue`。

### 1.3 深度阅读体验与学习模式整合
- **ProjectsView.vue**：
  - 工具栏新增「专注阅读」开关（自动收起目录与 AI 面板，`max-w-3xl` 居中阅读）与「标准 / 大号」字号切换。
  - 正文容器顶部增加细阅读进度条，向下滚动显示「回到顶部」悬浮按钮；切换文档自动复位滚动条并重置大纲索引。
  - AI 助手侧新增「学习大纲与小结」折叠抽屉/面板、可视化带学快捷芯片、以及每条 AI 回复底部的「复制」「存为文档」「存为小结」操作按钮。
- **学习模式整合「知识巩固」**：
  - `App.vue` 学习模式 `STUDY_TABS` 扩展为 `['today', 'projects', 'library', 'knowledge']`。
  - `PracticeView.vue` 与 `LibraryView.vue` 在 `isStudyMode` 下隐藏跳往模拟面试的按钮。
  - `TodayView.vue` 在学习模式下展示项目/文档/闪卡/资料库指标、最近学习项目与大纲进度条、以及可视化学习工作流。
- **KnowledgeView.vue**：预览抽屉新增「AI 可视化提炼」（调用现有 `chatWithAi` 生成 Markmap/Mermaid 结构化导图与要点）及「保存到项目文档」弹窗。

## 2. Constitution Alignment
- 纯客户端架构，所有新增状态持久化在本地 `localStorage` 与现有 SQLite/Tauri 命令中。
- 严格遵循蓝白配色（`#2563EB` / `#0284C7` / `#FFFFFF` / `#F8FAFC`），禁用紫色与原生浏览器弹窗。
- 所有只读沙箱与子 Agent 安全约束保持不变。
