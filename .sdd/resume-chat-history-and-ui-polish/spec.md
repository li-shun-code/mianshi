# Feature Spec: AI 简历助手历史对话抽屉、项目管理与全系统页面视觉优化

## Goal

1. **AI 简历助手改造**：移除 `ResumeView` 右侧「AI 简历助手」顶栏中的「分析简历」与「改写简历」按钮，新增「历史对话」按钮；点击后从窗口最左侧滑出历史对话抽屉（`el-drawer direction="ltr"`），按每份简历独立管理多条历史会话（新建、切换、重命名、删除、本地持久化）。
2. **新增「项目管理」模块**：在「备战工作台」新增独立一级菜单「项目管理」（卡片列表 → 项目学习详情双栏页），通过与右侧项目专属 AI 助手**多轮对话**的方式梳理项目架构、业务流程与面试亮点（不设一键扫描按钮），并实现与「简历中心」的**双向关联打通**（项目一键同步到指定简历 + 简历一键从项目库导入）。
3. **全系统页面显示效果优化**：全站统一纯粹蓝白视觉体系（零紫/靛色），替换原生粗糙表单/折叠控件，升级全局页面排版层次，并优化简历编辑页双栏比例与 AI 助手阅读体验。

## Non-Goals

- 不修改 Rust 后端（`src-tauri/`）的 SQLite 表结构或 Tauri 命令协议；简历历史对话与项目档案/学习笔记存储在前端 `localStorage`，并通过现有 `tauriApi.resumeChatRefine` + `tauriApi.saveResumeVersion` 实现 AI 读源码多轮对话与简历同步。
- 项目管理中不提供「一键源码扫描」按钮，统一通过与 AI 对话整理项目与学习业务。
- 不新增暗色模式（Dark Mode）或复杂主题切换器。
- 不使用浏览器原生 `alert()` / `confirm()` / `prompt()`，所有弹窗均使用 Element Plus 组件。

## Requirements

### 1. AI 简历助手顶栏与历史对话管理（`ResumeView`）

- **R-1.1 顶栏按钮调整**：移除 AI 简历助手顶栏中的「分析简历」和「改写简历」按钮（及其关联的 `quickAnalyzeResume`、`quickRewriteResume` 死代码），替换为「历史对话」按钮，点击后打开左侧历史对话抽屉。
- **R-1.2 左侧弹出抽屉**：使用 Element Plus `<el-drawer direction="ltr">` 从窗口最左侧滑出（宽度约 `340px`，带遮罩，支持点击空白处关闭）。抽屉顶部提供「新建对话」按钮，主体按最近更新时间倒序展示当前简历的全部会话列表，每条会话展示标题、消息条数、最近更新时间、以及「重命名」「删除」快捷操作。
- **R-1.3 按简历独立持久化**：通过 `src/utils/resumeChatHistory.ts` 按 `resumeId` 在 `localStorage` 中持久化存储多条会话（`id`、`title`、`createdAt`、`updatedAt`、`messages`）。
  - 首次打开某份简历时，若已有历史会话则自动加载最近活跃的一条；若无则初始化默认欢迎会话。
  - 切换不同简历时，会话列表严格隔离互不串扰。
  - 新建会话默认标题为「新对话」，当用户发送第一条消息且标题仍为默认标题时，自动截取消息前 20 字命名。
- **R-1.4 会话操作**：支持新建对话、点击切换并关闭抽屉、`ElMessageBox.prompt` 重命名、`ElMessageBox.confirm` 删除（删除当前活跃会话自动切换至剩余最近一条；全部删空自动新建一条默认会话）。AI 流式生成中禁止切换或删除当前会话。

### 2. 项目管理与简历双向关联（`ProjectsView` + `ResumeView`）

- **R-2.1 导航与列表页**：
  - 在 `App.vue` 左侧「备战工作台」新增「项目管理」菜单项（置于「简历中心」上方或相邻位置）。
  - 一级列表页展示所有项目卡片（项目名称、担任角色、时间段、技术栈标签、已关联本机目录路径、已关联简历标签、更新时间），支持关键词搜索、新建项目、进入学习详情、删除项目。
- **R-2.2 项目学习详情页（双栏）**：
  - **左侧：项目档案与业务学习笔记**
    - 支持编辑项目基础信息（项目名称、担任角色、起止时间、技术栈、关联本机目录、项目背景描述、STAR 核心亮点列表）以及「业务与架构学习笔记」（Markdown 展示/编辑切换，用于沉淀与 AI 对话梳理出的业务流程、模块职责、技术难点与面试问答要点）。
    - 顶栏提供「同步到简历」按钮与已关联简历徽标。
  - **右侧：项目专属 AI 学习助手（纯对话式）**
    - 不设「一键扫描」按钮，完全通过多轮对话向 AI 提问、让 AI 读取已关联的本机项目目录并梳理业务流程、系统架构、核心代码逻辑与面试深挖题。
    - 复用 `tauriApi.resumeChatRefine` 的流式输出与工具活动时间线（`ToolActivityTimeline`），自动携带当前项目的 `projectDir`（如已关联）与项目档案/笔记上下文；支持挂载额外参考文件、切换模型（`ModelSwitcher`）、停止生成、重试。
    - 每条 AI 回复支持「追加到业务笔记」按钮，方便一键将 AI 梳理的内容沉淀到左侧学习笔记中。
    - 同样支持按项目独立持久化历史对话与左侧「历史对话」抽屉（复用 `resumeChatHistory` 通用会话存储机制，使用 `project:<projectId>` 命名空间隔离）。
- **R-2.3 项目 ↔ 简历双向关联**：
  - **项目同步到简历**：点击「同步到简历」弹出选择简历对话框（读取 `tauriApi.listResumes()`），选择目标简历后，将该项目同步（若简历中已存在同名或同 `projectDir` 项目则更新，否则追加）到该简历的 `projectExperiences` 并调用 `tauriApi.saveResumeVersion` 持久化，同时在项目记录中保存 `linkedResumeIds`。
  - **简历从项目库导入**：在 `ResumeView.vue` 的「项目经历」区块右上角新增「从项目库导入」按钮，弹窗列出项目库中的所有项目，选中后一键导入为当前简历的一条项目经历（带入 `name`、`role`、`period`、`techStack`、`projectDir`、`description`、`highlights`），并同步标记该项目的 `linkedResumeIds`。

### 3. 全系统页面显示效果优化

- **R-3.1 全站统一纯粹蓝白视觉体系**：彻底清除 `src/` 下所有 `indigo` / `purple` / `violet` 类名及硬编码紫靛色值（`App.vue`、`TodayView.vue`、`LibraryView.vue`、`JobsView.vue`、`HallView.vue` 等），统一为蓝白主色体系（`#2563EB` / `#0284C7` / `#EFF6FF` / `#DBEAFE` / `#FFFFFF` / `#F8FAFC`）。
- **R-3.2 替换原生粗糙控件**：
  - `TodayView.vue` 与 `JobsView.vue` 的原生 `<input type="date">` / `<input type="datetime-local">` 替换为 Element Plus `<el-date-picker>`。
  - `App.vue` 侧边栏「资源与设置」与 `LibraryView.vue` 题库列表的原生 `<details>` 替换为精致的 Vue 折叠交互。
- **R-3.3 全局质感、排版与简历双栏阅读体验升级**：
  - 精调 `src/styles/main.css`（卡片层级、抽屉圆角与头部、Markdown 气泡排版）。
  - 升级 `App.vue` 侧边栏品牌徽标与导航高亮、`TodayView.vue` 蓝白山景 Banner 与进度环、`JobsView.vue` / `LibraryView.vue` / `PracticeView.vue` / `HallView.vue` 卡片与空状态、以及 `ResumeView.vue` 双栏与 AI 气泡阅读体验。

## Edge Cases & Constraints

- `localStorage` 读写均需 `try/catch` 容错，遇到损坏 JSON 时安全回退默认空状态，不阻塞 UI。
- 同步项目到简历时，若目标简历尚未包含 `highlights` 或项目 `highlights` 为空，需保证归一化后至少含合法数组结构，不破坏 `ResumeContent` 校验。
- AI 流式生成中禁止切换/删除会话或切换项目，避免流式输出串写。
- `npm run build`（`vue-tsc --noEmit && vite build`）必须 0 报错通过；所有自动化测试必须通过。

## Acceptance Criteria

- **AC-1**：`ResumeView.vue` 右侧 AI 简历助手顶栏不再包含「分析简历」与「改写简历」按钮，新增「历史对话」按钮；点击后弹出左侧抽屉（`el-drawer` 且 `direction="ltr"`）。
- **AC-2**：`resumeChatHistory` 工具模块支持按命名空间（简历 `resumeId` / 项目 `projectId`）隔离存储多条会话，具备新建、倒序列表、切换、重命名、删除、消息同步与首条用户消息自动命名能力，并容错损坏的 `localStorage` 数据。
- **AC-3**：删除当前活跃会话时自动回退到最近一条剩余会话；全部删空时自动补充一条默认初始会话；不同简历/项目间会话数据完全隔离。
- **AC-4**：全站 `src/` 目录下零 `indigo` / `purple` / `violet` 样式类名及硬编码紫靛色值（`#4845c8`、`#5857db`、`#bbbff9`、`#8c91e7`、`#656acd`、`#383d89`、`#dcdefd` 等）。
- **AC-5**：`TodayView.vue` 与 `JobsView.vue` 不再使用原生 `<input type="date">` / `<input type="datetime-local">`，改用 `el-date-picker`；`App.vue` 侧边栏与 `LibraryView.vue` 题库列表不再使用原生 `<details>` 折叠。
- **AC-6**：`projectStore` 工具模块支持项目的增删改查、业务学习笔记保存、以及双向简历同步纯函数（`mergeProjectIntoResumeContent` 与 `projectToResumeExperience`）：同名或同目录更新、不重复追加、保留原有其他项目经历，并正确维护 `linkedResumeIds`。
- **AC-7**：`App.vue` 侧边栏包含「项目管理」入口并渲染 `ProjectsView.vue`；`ProjectsView.vue` 采用卡片列表 → 详情学习页布局，通过右侧 AI 对话梳理项目（无一键扫描按钮），支持「追加到业务笔记」与「同步到简历」；`ResumeView.vue` 支持「从项目库导入」项目经历。
- **AC-8**：前端 TypeScript 类型检查与构建（`npm run build`）及全部自动化测试全部通过。

## Implementation Outline

- **新增** `src/utils/resumeChatHistory.ts`：通用多会话历史存储与管理纯函数模块（同时服务简历助手与项目 AI 助手）。
- **新增** `src/utils/projectStore.ts`：项目管理数据模型、本地持久化 CRUD、以及项目 ↔ 简历双向映射与合并纯函数。
- **新增** `src/views/ProjectsView.vue`：项目管理一级卡片列表 + 二级双栏学习详情页（左侧档案与业务学习笔记 + 右侧纯对话式 AI 项目学习助手 + 左侧历史对话抽屉 + 同步到简历弹窗）。
- **修改** `src/views/ResumeView.vue`：移除「分析简历」「改写简历」按钮；接入历史对话与左侧抽屉；新增「从项目库导入」项目经历弹窗；优化双栏与 AI 气泡视觉。
- **修改** `src/App.vue`：新增「项目管理」菜单与 `ProjectsView` 挂载；替换侧边栏紫靛色与原生 `<details>`。
- **修改** `src/styles/main.css`、`src/views/TodayView.vue`、`src/views/LibraryView.vue`、`src/views/JobsView.vue`、`src/views/HallView.vue`、`src/views/PracticeView.vue`：全站蓝白视觉统一、原生控件替换与整体显示效果优化。
- **测试**：新增自动化测试套件覆盖 `AC-1` ~ `AC-8`。
