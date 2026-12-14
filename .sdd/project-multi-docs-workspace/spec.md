# Feature Spec: 项目管理多文档自定义分组工作台、Mermaid 图表渲染与菜单栏收缩

## Goal

1. **默认无目录，顶层即「项目总览」**：新建项目默认只有顶层 1 篇「项目总览」文档（`group: ''`，无预设文件夹目录），老项目 `businessNotes` 自动无损迁移至此；下方支持按需自定义细分（自由新建顶层文档或自定义业务分组目录，支持重命名、改分组、删除与关键词检索）。
2. **Mermaid 流程图与数据库 ER 表渲染**：集成 `mermaid` 渲染引擎，项目文档预览区和右侧 AI 对话气泡中的 ```` ```mermaid ```` 代码块自动渲染为可视化流程图、时序图与 `erDiagram` 业务表关系图，支持点击放大缩放查看与下载 SVG。
3. **AI 深度协同与导出**：右侧 AI 对话自动感知当前文档全文及全项目文档目录，每条回复支持「追加到当前文档」和「另存为新文档（可放顶层或选择/新建业务分组）」，支持一键导出整项目 Markdown 汇总。
4. **主导航菜单栏收缩**：`App.vue` 左侧菜单栏支持一键收缩为窄图标栏 / 展开完整栏，带悬浮提示并记住用户状态，为双栏与图表浏览释放横向空间。

## Non-Goals

- 不改变项目卡片列表页主交互、项目 ↔ 简历双向同步逻辑与右侧纯对话式 AI 助手定位（不设一键扫描按钮）。
- 不预设多余空目录或空模板文档，不修改 Rust 后端 SQLite 表结构，继续沿用 `localStorage` 并确保旧数据 100% 无损兼容。

## Requirements

### 1. 多文档与自定义分组数据模型（`src/utils/projectStore.ts`）

- **R-1.1 文档与分组结构**：在 `ProjectRecord` 中新增 `docs: ProjectDocRecord[]`（每篇含 `id`、`title`、`group`、`content`、`updatedAt`）与 `activeDocId: string`。顶层文档 `group` 为空字符串 `''`，自定义细分分组为非空字符串（如 `'订单业务'`）。
- **R-1.2 默认顶层「项目总览」**：新建项目时默认不建任何分组目录，仅初始化 1 篇顶层文档 `{ title: '项目总览', group: '', content: '' }`。
- **R-1.3 旧数据无损迁移**：加载已有 `ProjectRecord` 时，若缺少 `docs` 或 `docs` 为空，自动初始化顶层「项目总览」文档（`group: ''`）并将原有 `businessNotes` 内容无损迁移填入其中；保留 `appendProjectNote` 兼容接口不破坏既有逻辑。
- **R-1.4 多文档与自定义分组 CRUD 及导出纯函数**：
  - `createProjectDoc(projectId, title, content?, group?, storage?)`：新建文档（`group` 默认 `''` 放顶层，传入非空名称即归入对应自定义分组）并设为当前活跃文档。
  - `updateProjectDoc(projectId, docId, patch, storage?)`：更新文档标题、所属分组（支持顶层 `''` 与任意分组互转）或正文。
  - `appendToProjectDoc(projectId, docId, chunk, storage?)`：将内容追加到指定文档末尾。
  - `deleteProjectDoc(projectId, docId, storage?)`：删除指定文档；删除当前活跃文档自动回退剩余第一篇，删空自动兜底补 1 篇顶层「项目总览」。
  - `renameProjectDocGroup(projectId, oldGroup, newGroup, storage?)`：批量重命名指定自定义分组。
  - `listProjectDocGroups(project)`：返回当前项目去重后的非空自定义分组列表（新建项目默认返回 `[]`）。
  - `exportProjectDocsToMarkdown(project)`：先输出顶层文档，再按自定义分组归类输出全部文档为规范 Markdown 文本。

### 2. Mermaid 流程图与业务表 ER 图渲染（`src/components/MarkdownWithMermaid.vue`）

- **R-2.1 蓝白风格自动渲染**：封装 `MarkdownWithMermaid.vue`，解析 Markdown 并将所有 ```` ```mermaid ```` 代码块渲染为蓝白清爽风格的 SVG 图表（支持 `flowchart`、`sequenceDiagram`、`erDiagram` 等）。
- **R-2.2 放大查看与下载 SVG**：每个图表卡片顶部提供工具栏，支持「放大查看」（Element Plus 大尺寸弹窗，支持 75%/100%/125%/150% 缩放）与「下载 SVG」。
- **R-2.3 错误降级**：某段 Mermaid 语法有误时降级展示源码与错误提示，不影响整篇文档其余内容。
- **R-2.4 编辑区快捷插入模板**：编辑态顶部提供「插入流程图模板」与「插入业务表 ER 图模板」快捷按钮。

### 3. 项目学习详情页多文档与 AI 协同（`src/views/ProjectsView.vue`）

- **R-3.1 左侧顶层 + 自定义分组文档栏**：
  - 顶部提供关键词搜索框（按分组名/标题/正文过滤）与「新建文档」按钮。
  - 顶层直接平铺显示无分组文档（默认即「项目总览」），无多余折叠外壳；下方仅当用户创建了自定义分组时才展示对应的可折叠业务分组（分组头部支持「在此分组新建」与「重命名分组」）。
  - 每篇文档带内容状态蓝点，支持点击切换、重命名/改分组、删除。
  - 主区域使用 `MarkdownWithMermaid` 渲染当前文档，支持切换编辑态，顶栏新增「导出 Markdown」按钮。
- **R-3.2 右侧 AI 对话深度协同**：
  - 发送消息时自动注入当前文档（含所属分组、标题与正文）+ 全项目文档结构清单，并提示 AI 可直接输出 `mermaid` 流程图与 `erDiagram` 数据库表关系图。
  - AI 气泡正文使用 `MarkdownWithMermaid` 渲染。
  - AI 每条有效回复底部提供「追加到当前文档」和「另存为新文档」（弹窗可填写文档标题，并自由留空放顶层或选择/输入自定义业务分组）。
- **R-3.3 项目列表卡片文档进度**：卡片上展示文档数量（如 `3 篇文档`）。

### 4. 主导航菜单栏一键收缩（`src/App.vue`）

- **R-4.1 收缩/展开切换**：左侧 `<aside>` 顶部品牌区提供收缩/展开按钮（`Fold` / `Expand` 图标），平滑过渡宽度（展开 `w-52 xl:w-56` ↔ 收缩 `w-[68px]`）。
- **R-4.2 收缩态交互**：收缩后导航项仅显示居中图标，悬停时通过 `el-tooltip` 右侧提示菜单名称；「资源与设置」分组项在收缩态下直接以图标形式平铺展示（带分隔线），底部 AI 引擎状态卡收缩为带状态绿/黄点的简洁图标按钮。
- **R-4.3 状态持久化**：收缩状态自动保存到 `localStorage`（`mianshi.sidebar.collapsed`），下次打开保持一致。

## Edge Cases & Constraints

- 每个 Mermaid 图表使用唯一渲染 ID，避免多气泡/多文档同时渲染产生 DOM ID 冲突。
- 删除最后一篇文档时自动补充顶层「项目总览」，新建/重命名文档或分组时过滤空白名称。
- 全站保持零紫/靛色与无原生日期/details 控件，既有测试 + 新增测试 + `npm run build` 全部通过。

## Acceptance Criteria

- **AC-1**：新建项目默认不创建任何分组目录（`listProjectDocGroups` 为 `[]`），顶层直接初始化 1 篇无分组文档「项目总览」（`group: ''`）；加载只有旧 `businessNotes` 的历史项目时，自动无损迁移至顶层「项目总览」。
- **AC-2**：`projectStore` 支持 `createProjectDoc`（顶层或自定义分组）、`updateProjectDoc`（支持修改标题/正文/分组）、`appendToProjectDoc`、`deleteProjectDoc`、`renameProjectDocGroup`、`listProjectDocGroups` 与 `exportProjectDocsToMarkdown`；删除活跃文档自动回退，删空自动兜底。
- **AC-3**：项目依赖包含 `mermaid`，且存在 `src/components/MarkdownWithMermaid.vue` 支持渲染 `mermaid` 代码块、提供「放大查看」缩放弹窗与「下载 SVG」及错误降级。
- **AC-4**：`ProjectsView.vue` 左侧顶层直出「项目总览」且下方支持自定义业务分组折叠、关键词检索、分组重命名、新建/切换/重命名/删除文档、快捷插入流程图/ER 图模板与「导出 Markdown」；文档预览与 AI 气泡均使用 `MarkdownWithMermaid` 渲染；AI 回复提供「追加到当前文档」与「另存为新文档」且对话携带当前文档上下文。
- **AC-5**：`App.vue` 左侧菜单栏支持收缩/展开切换（含 `sidebarCollapsed` 状态与 `mianshi.sidebar.collapsed` 持久化及收缩态 `el-tooltip` 提示）。
- **AC-6**：全站保持零紫/靛色合规，全部新旧自动化测试及 `npm run build` 全部通过。

## Implementation Outline

- **依赖**：安装 `mermaid`。
- **新增** `src/components/MarkdownWithMermaid.vue`：通用 Markdown + Mermaid 流程图/ER 图渲染组件。
- **修改** `src/utils/projectStore.ts`：顶层「项目总览」+ 自定义分组多文档模型、旧数据无损迁移、CRUD 与 Markdown 导出。
- **修改** `src/views/ProjectsView.vue`：左侧顶层 + 自定义分组文档导航 + 搜索 + 模板插入 + 导出 Markdown；右侧 AI 气泡接入 `MarkdownWithMermaid` 与「追加到当前文档」「另存为新文档」。
- **修改** `src/App.vue`：新增菜单栏一键收缩/展开图标按钮、窄图标栏样式、`el-tooltip` 提示与 `localStorage` 持久化。
- **新增测试** `tests/sdd-project-multi-docs.test.mjs`：覆盖 `AC-1` ~ `AC-6`。
