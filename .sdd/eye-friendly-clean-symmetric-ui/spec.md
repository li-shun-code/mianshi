# Specification — 护眼石墨灰文字体系与清爽对称界面交互优化

## Goal
解决当前界面中大量高饱和蓝色文字（`#2563EB` / `#1D4ED8`）长时间阅读刺眼费眼的问题，同时系统梳理全局核心工作台的视觉层次、对称网格与操作密度，让 DevNote Studio 呈现出**护眼耐看、清爽克制、左右对齐对称、交互轻盈**的现代桌面工作台质感。

## Non-Goals
- 不删减任何已有业务功能（Hermes 学习大纲/小结、AI 变更确认卡、删除二次弹窗、Markmap/ECharts/Mermaid 图表、FTS5 检索、面试模式功能等全部保留）。
- 不引入暗黑模式切换或花哨动画特效。
- 不触碰 Rust 后端业务逻辑与数据库结构。

## Requirements

### R1. 护眼石墨灰文字与低饱和钢蓝主色体系（全局样式 + 宪章更新）
1. **全局主色降饱和**：`src/styles/main.css` 中 `--el-color-primary` 调整为柔和护眼钢蓝 `#336699`（衍生阶梯 `#5B87B2` / `#85A8CA` / `#B4CBE0` / `#DCE7F2` / `#F0F5FA`，深色态 `#28527A`），主背景改为温和中性浅灰白 `#F7F8FA`（去除高存在感蓝色背景光斑），卡片统一 `1px solid #E5E7EB` 浅灰边框与极轻投影。
2. **消除刺眼蓝字**：全站非按钮的阅读文本（标题、正文、副标题、时间戳、标签、目录项、路径名）统一采用石墨灰层级（`#0F172A` 主标题、`#1E293B` 正文、`#475569` 次级说明、`#64748B` 辅助元信息），将高饱和蓝色文字严格收敛到极少数文字链接与主要操作按钮。
3. **同步更新 `.sdd/constitution.md`**：将视觉规范更新为「护眼石墨灰文字 + 柔和低饱和钢蓝点缀、零紫色、零原生弹窗」。

### R2. Markdown 阅读与可视化图表护眼降噪
1. **`MarkdownWithMermaid.vue`**：
   - `h3` 标题由 `#1d4ed8` 改为深石墨灰 `#1e293b`；行内 `code` 由蓝底蓝字（`#eff6ff` / `#1d4ed8`）改为柔和浅灰底深灰字（`#f1f5f9` / `#334155`）配细边框；表格表头由蓝底蓝字改为中性浅灰底深灰字（`#f8fafc` / `#334155`）；引用块左侧细线改为柔和灰蓝 `#64748b` / `#94a3b8`。
   - Mermaid / Markmap / ECharts / InteractiveStudyBlock 图表卡片顶栏由 `bg-blue-50` + `text-blue-700` 统一改为清爽中性 `bg-slate-50/80` + `text-slate-700` 与 `border-slate-200`，点击节点提示条改用柔和浅灰蓝底深灰字。
   - Mermaid 主题配色同步降饱和（柔和灰蓝边框与淡灰节点填充，深灰文字）。

### R3. 左侧导航栏清爽与对称收敛（`App.vue`）
1. 导航选中态由刺眼蓝底蓝字改为柔和浅灰底（`bg-slate-100/90`）+ 深石墨灰加粗文字（`text-slate-900`）+ 左侧 `3px` 柔和钢蓝指示条，图标仅用柔和钢蓝或深灰，降低视觉噪音。
2. 顶部 Brand 区与底部设置卡片保持统一内边距、圆角与留白节奏，模式徽标改用低饱和中性胶囊。

### R4. 「项目管理」工作台去臃肿与三栏对称（`ProjectsView.vue`）
1. **三栏顶栏等高对齐**：左栏（文件/大纲/学习）、中栏（文档阅读/编辑顶栏）、右栏（AI 助手顶栏）统一采用等高顶栏（`h-12` / `48px`）与 `border-b border-slate-200/80`，横向视线完全齐平对称。
2. **顶栏按钮收敛减负**：文档顶栏仅保留高频按钮（阅读/编辑切换、专注阅读、字号 `A/A+`、AI 面板展开/收起），将「导出 Markdown」「关联简历」「重命名/项目设置」「删除当前文档」收敛入「更多」`el-dropdown` 菜单，保持界面清爽同时不丢功能与确认弹窗。
3. **聊天区与学习芯片收敛**：输入框上方可视化带学快捷芯片收敛为单行可横向滚动的轻量灰白胶囊（无蓝字轰炸），AI 变更待确认卡片与撤回条保持清晰但不抢眼。

### R5. 「今日工作台」「本地资料库」「知识巩固」对称美与降噪
1. **`TodayView.vue`**：顶部抬头更简洁；指标卡片采用等高对称网格（学习模式 3 列等宽、面试模式 4 列等宽），图标容器统一柔和中性底色；工作流列表去除多余色彩跳跃，保持清晰对齐。
2. **`KnowledgeView.vue`**：顶部操作按钮收敛（将「新建目录」「清空」等低频项收入「更多」下拉菜单，主操作仅留「导入」与「检索」）；3 列统计卡等宽对称；左侧目录树选中态改用柔和中性高亮而非整块高饱和纯蓝填充；预览抽屉内的切片卡片与标题去除刺眼蓝字。
3. **`PracticeView.vue` / `LibraryView.vue` / `QuestionHubView.vue`**：统一居中对称阅读容器宽度，将蓝色统计数字/标签/边框替换为柔和中性石墨灰与低饱和强调色。

## Edge Cases & Constraints
- **既有测试兼容性**：不得破坏既有 43 项 SDD 自动化测试（如 `sdd-resume-chat-history-and-ui-polish.test.mjs` 的零紫色检查、`sdd-guided-visual-learning.test.mjs` 的全部能力检查、`sdd-ui-stealth-outline-updater.test.mjs` 的核心交互检查）；若某旧测试硬编码了被收敛进下拉菜单的圆形按钮样式，需在确认等价能力保留的前提下同步对齐测试。
- **零紫色红线**：全站继续严格禁止 `indigo`/`purple`/`violet` 类名与对应色值。
- **无障碍对比度**：所有石墨灰文字（`#0F172A`/`#1E293B`/`#334155`/`#475569`）在白底/浅灰底上均满足 WCAG AA 对比度（≥ 4.5:1）。

## Acceptance Criteria
- **AC-1（护眼主色与全局基础样式）**：`src/styles/main.css` 将 `--el-color-primary` 降饱和至 `#336699`（不再使用刺眼 `#2563eb`），背景采用柔和中性 `#f7f8fa`，且 `.md-body code` 使用中性浅灰底深灰字（非蓝底蓝字）。
- **AC-2（Markdown 与图表组件去蓝字刺眼）**：`MarkdownWithMermaid.vue` 的 `h3`、行内 `code`、表格 `th` 与 Mermaid/Markmap/ECharts/InteractiveStudyBlock 卡片顶栏全部改为中性石墨灰系配色，不再使用 `#1d4ed8` / `#1e3a8a` / `text-blue-700` 作为正文或标题文字色。
- **AC-3（侧栏清爽收敛）**：`src/App.vue` 导航激活态使用中性浅灰底与深石墨灰文字（配合细指示条），移除刺眼蓝底蓝字导航项。
- **AC-4（ProjectsView 三栏等高对称与顶栏减负）**：`src/views/ProjectsView.vue` 左/中/右三栏顶栏统一等高对齐，次要操作（导出/关联简历/删除等）收敛到 `el-dropdown`「更多」菜单，聊天快捷芯片收敛为单行轻量胶囊。
- **AC-5（TodayView / KnowledgeView / PracticeView 对称与降噪）**：`TodayView.vue`、`KnowledgeView.vue`、`PracticeView.vue`、`LibraryView.vue` 消除大面积高饱和蓝字与纯蓝块选中态，`KnowledgeView.vue` 顶栏次要操作收敛且保持对称网格。
- **AC-6（全量回归测试与构建通过）**：`node --test tests/sdd-*.test.mjs`（含新增本特性测试）与 `npm run build` 全部通过，且全站零紫色校验持续通过。
