# Decisions Log — eye-friendly-clean-symmetric-ui

## DEC-001: 护眼文字与低饱和钢蓝主色体系
- **Date**: 2026-12-16
- **Context**: 用户反馈现有界面中大量高亮蓝色文字（`#2563EB` / `#1D4ED8` / `text-blue-600/700`）长时间阅读刺眼费眼。
- **Decision**: 采用「石墨灰文字 + 克制低饱和钢蓝点缀」方案：
  - 正文、标题（含 Markdown `h1`~`h4`）、行内代码、表头、图表标题、目录选中文字、时间戳、次级标签全部回归柔和中性石墨灰（`#0F172A` / `#1E293B` / `#334155` / `#475569` / `#64748B`）配淡灰底（`#F1F5F9` / `#F8FAFC`）。
  - 全局主强调色由高饱和钴蓝 `#2563EB` 降饱和至柔和钢蓝 `#336699`（hover `#28527A`，浅背景 `#F0F5FA`，边框 `#CBDCEB`），仅用于主要操作按钮、焦点环与极少量激活指示条。
  - 背景去除偏冷偏亮的蓝色渐变网格噪点，采用柔和中性浅灰白底（`#F7F8FA`）配纯白卡片与细腻 `1px` 浅灰边框（`#E5E7EB`），保留零紫色与零原生弹窗红线。
- **Rejected Alternatives**: 纯中性黑白灰零蓝色风；暖纸米白阅读风。
- **Impact**: `src/styles/main.css`, `src/components/MarkdownWithMermaid.vue`, `src/components/MarkmapBlock.vue`, `src/components/EchartsBlock.vue`, `src/components/InteractiveStudyBlock.vue`, `.sdd/constitution.md`, 全站核心视图。

## DEC-002: 全局核心工作台清爽与对称布局优化范围
- **Date**: 2026-12-16
- **Context**: 用户希望同步优化页面显示与交互，使界面整体清爽、不臃肿、具备对称美感。
- **Decision**: 覆盖全部高频核心工作台：
  1. `App.vue` 左侧导航栏（去除高亮蓝字选中态，改用柔和浅灰底 + 左侧细钢蓝指示条 + 统一节拍留白）。
  2. `MarkdownWithMermaid.vue` 与开源图表/卡片组件（去除蓝色标题/蓝色行内代码/蓝色表头/蓝色卡片顶栏，统一为清爽中性卡片与舒适排版）。
  3. `ProjectsView.vue`（顶部工具栏减负、三栏对称比例与统一顶栏高度、学习芯片收敛）。
  4. `TodayView.vue`（对称等高指标网格、精简信息密度、统一工作流卡片节奏）。
  5. `KnowledgeView.vue`（顶部操作栏收敛、对称双栏比例与抽屉预览视觉降噪）。
  6. `PracticeView.vue` / `LibraryView.vue` / `QuestionHubView.vue`（消除蓝色文案刺眼感，统一卡片间距与居中对称阅读区）。
- **Rejected Alternatives**: 仅改学习模式 4 页；仅改配色不动布局。
- **Impact**: `src/App.vue`, `src/views/ProjectsView.vue`, `src/views/TodayView.vue`, `src/views/KnowledgeView.vue`, `src/views/PracticeView.vue`, `src/views/LibraryView.vue`, `src/views/QuestionHubView.vue`。

## DEC-003: 高频工作台去臃肿与交互减负原则
- **Date**: 2026-12-16
- **Context**: 「项目管理」等高频工作台按钮、胶囊和面板元素偏多，视觉容易杂乱。
- **Decision**:
  - `ProjectsView.vue` 文档顶栏仅保留高频核心操作（阅读/编辑切换、专注阅读、字号、新建/AI 面板开关），将导出 Markdown、关联简历、删除文档、项目设置等次要操作收敛到「更多（`...`）」下拉菜单（同时保留所有既有功能与二次确认弹窗）。
  - 统一左/中/右三栏顶栏高度（`h-12` / `48px`）与边框对齐，消除参差感。
  - 聊天区上方可视化带学快捷芯片收敛为单行横向轻量胶囊（支持横向平滑滚动或精简 4 个核心入口），减少输入区堆叠高度。
- **Rejected Alternatives**: 保留所有顶栏平铺按钮仅换灰图标。
- **Impact**: `src/views/ProjectsView.vue`, `src/views/KnowledgeView.vue`。
