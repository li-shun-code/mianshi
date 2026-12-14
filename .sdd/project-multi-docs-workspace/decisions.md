# User Decisions Log — project-multi-docs-workspace

## DEC-001: 单项目多文档组织结构
- **Date**: 2026-12-15
- **Context**: 原项目管理模块每个项目仅有一篇 `businessNotes` 文本，内容变多后难以按业务、架构、难点、问答维度清晰沉淀。
- **Decision**: 采用「预设核心文档 + 支持自由新增、重命名、删除任意文档」结构；老项目若已有 `businessNotes`，自动无损迁移至第一篇文档。（默认初始化结构由 `DEC-005` 修订）
- **Rejected Alternatives**: 不可增删的固定标签页。
- **Impact**: `src/utils/projectStore.ts`、`src/views/ProjectsView.vue`。

## DEC-002: AI 对话与多文档的协同及导出方式
- **Date**: 2026-12-15
- **Context**: 需要明确右侧项目 AI 助手如何与多篇项目文档联动沉淀内容。
- **Decision**:
  1. AI 每条回复提供「追加到当前文档」和「另存为新文档」两个快捷操作；
  2. 对话时自动携带「当前打开的文档全文 + 项目其他文档（含分组）目录」作为上下文，便于 AI 结合已有沉淀继续深挖；
  3. 支持一键导出整个项目的全部文档为汇总 Markdown 文件。
- **Rejected Alternatives**: 仅保留单一追加按钮无导出；额外增加一键提取 STAR 亮点按钮。
- **Impact**: `src/utils/projectStore.ts`、`src/views/ProjectsView.vue`。

## DEC-003: 接入 Mermaid 原生流程图与数据库 ER 表关系图渲染
- **Date**: 2026-12-15
- **Context**: 用户希望在项目管理中方便查看业务流程图和具体业务表结构关系。
- **Decision**:
  1. 安装并集成 `mermaid` 渲染引擎，封装通用组件 `src/components/MarkdownWithMermaid.vue`；
  2. 项目文档预览区与右侧 AI 助手气泡中，所有 ```` ```mermaid ```` 代码块（支持 `flowchart`、`sequenceDiagram`、`erDiagram` 等）自动渲染为蓝白清爽风格的可视化 SVG 图表，支持点击「放大查看」（弹窗缩放查看）与「下载 SVG」；若语法有误则降级展示源码与提示而不崩页；
  3. AI 对话上下文提示词明确告知 AI 可使用 `mermaid` 语法输出业务流程图与 `erDiagram` 数据库表关系图。
- **Rejected Alternatives**: 集成 Excalidraw 手绘画板；仅纯文本表格不渲染图表。
- **Impact**: `package.json`、`src/components/MarkdownWithMermaid.vue`、`src/utils/projectStore.ts`、`src/views/ProjectsView.vue`。

## DEC-004: 项目文档支持按业务分组与检索
- **Date**: 2026-12-15
- **Context**: 用户希望在查看某个具体业务实现时，能按分组快速找到该业务相关的所有文档（如业务流程、数据库表、核心代码、问答等）。
- **Decision**:
  1. 每篇项目文档支持 `group` 分组字段，左侧支持按分组折叠展示及顶部实时关键词检索（搜分组名/标题/正文）；
  2. 新建文档、移动文档或「另存为新文档」时，支持留空（放顶层）或通过可输入下拉框选择/新建业务分组，并支持重命名分组；
  3. 导出整项目 Markdown 时按顶层 + 自定义分组归类输出。
- **Rejected Alternatives**: 仅扁平列表不分组。
- **Impact**: `src/utils/projectStore.ts`、`src/views/ProjectsView.vue`。

## DEC-005: 默认无分组目录，顶层直接为「项目总览」，下方按需自定义细分（修订 DEC-001 / DEC-004）
- **Date**: 2026-12-15
- **Context**: 用户明确要求「默认不要有目录，顶层就是项目纵览，下面再细分，支持自定义」。
- **Decision**:
  1. 新建项目默认**不创建任何分组目录**，顶层直接初始化 1 篇无分组文档「项目总览」（`group: ''`），界面简洁直观；
  2. 老项目原有 `businessNotes` 无损迁移到顶层「项目总览」文档中；
  3. 顶层「项目总览」下方支持用户随时自定义细分：可自由新建顶层文档，或新建自定义业务分组（如「订单业务」「支付链路」「数据库表与流程」）并在分组下沉淀多篇文档，同样支持重命名、移动分组与删除。
- **Rejected Alternatives**: 默认预建「项目总览」文件夹目录及 5 篇空模板文档。
- **Impact**: `src/utils/projectStore.ts`、`src/views/ProjectsView.vue`。

## DEC-006: 主应用左侧菜单栏支持一键收缩/展开
- **Date**: 2026-12-15
- **Context**: 双栏编辑简历、查看项目多文档与流程图/ER 图时，需要更大的横向工作区空间。
- **Decision**: 在 `App.vue` 左侧导航栏增加一键「收起菜单栏 / 展开菜单栏」按钮，收缩后变为窄图标栏（`68px`）并配 `el-tooltip` 悬浮提示菜单名，同时将收缩状态持久化到 `localStorage`（`mianshi.sidebar.collapsed`）。
- **Rejected Alternatives**: 完全隐藏侧边栏（缺少快捷切换入口）。
- **Impact**: `src/App.vue`。

## DEC-007: 规格锁定与进入 TDD Red 阶段
- **Date**: 2026-12-15
- **Context**: 用户审阅完整 `spec.md`（覆盖 `AC-1` ~ `AC-6`）后明确回复「确认」。
- **Decision**: 正式锁定 `project-multi-docs-workspace` 规格说明书，进入 `TDD_RED` 阶段先编写失败测试。
- **Rejected Alternatives**: 无。
- **Impact**: `.sdd/state.json`（`spec_approved: true`, `phase: "TDD_RED"`）。
