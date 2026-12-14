# User Decisions Log — resume-chat-history-and-ui-polish

## DEC-001: AI 简历助手历史对话的数据组织与持久化方式
- **Date**: 2026-12-15
- **Context**: 需要在去掉「分析简历」「改写简历」快捷按钮后，新增「历史对话」入口并支持多轮会话管理。
- **Decision**: 按每份简历（`resumeId`）独立保存多条对话会话，支持新建对话、切换历史会话、重命名会话标题和删除会话，使用本地 `localStorage` 持久化存储。
- **Rejected Alternatives**: 所有简历共享单一全局历史列表；只读历史快照不支持新建/重命名/删除。
- **Impact**: `src/utils/resumeChatHistory.ts`、`src/views/ResumeView.vue`。

## DEC-002: 历史对话抽屉的弹出方式与交互
- **Date**: 2026-12-15
- **Context**: 用户要求点击「历史对话」按钮后从左侧弹出历史对话抽屉，需明确弹出层级与遮罩行为。
- **Decision**: 使用 Element Plus `el-drawer`（`direction="ltr"`）从页面/窗口最左侧滑出，带半透明遮罩，支持点击遮罩或关闭按钮关闭抽屉。
- **Rejected Alternatives**: 在右侧 AI 助手面板内部局部滑出抽屉。
- **Impact**: `src/views/ResumeView.vue`、`src/styles/main.css`。

## DEC-003: 全系统页面显示效果优化范围
- **Date**: 2026-12-15
- **Context**: 当前系统部分页面残留紫/靛蓝色（`indigo` / `#4845c8` / `#5857db` 等）、原生 HTML 表单/折叠控件，且部分页面视觉层次不够统一。
- **Decision**: 全面执行以下四项视觉优化：
  1. 全站统一纯粹蓝白视觉体系（`#2563EB` / `#0284C7` / `#FFFFFF`），彻底清除侧边栏、今日备战、面试题库/成长分析、求职管理、模拟面试大厅中的紫靛色；
  2. 升级全局页面质感与排版层次（统一页头、卡片阴影与边框层次、导航栏分组样式、空状态与进度展示）；
  3. 替换原生粗糙控件（将原生 `<input type="date">` / `<input type="datetime-local">` 替换为 `el-date-picker`，将侧边栏与题库原生 `<details>` 替换为更精致的 Vue / Element Plus 折叠交互）；
  4. 优化简历编辑页双栏比例与 AI 助手消息气泡、目录上下文条及 Markdown/代码卡片的阅读体验。
- **Rejected Alternatives**: 仅做局部样式微调或保留原生控件。
- **Impact**: `src/styles/main.css`、`src/App.vue`、`src/views/TodayView.vue`、`src/views/LibraryView.vue`、`src/views/JobsView.vue`、`src/views/HallView.vue`、`src/views/PracticeView.vue`、`src/views/ResumeView.vue`。

## DEC-004: 项目管理模块的导航位置与页面布局
- **Date**: 2026-12-15
- **Context**: 用户新增需求「项目管理功能」，需要明确在主导航中的位置和一级/二级页面形态。
- **Decision**: 在左侧「备战工作台」新增独立一级菜单「项目管理」；进入后展示项目卡片列表（支持搜索、新建、删除、快捷查看已关联简历），点击卡片进入项目学习详情页（左侧项目档案与业务学习笔记 + 右侧项目专属 AI 学习助手双栏布局）。
- **Rejected Alternatives**: 左右分栏常驻列表模式。
- **Impact**: `src/App.vue`、`src/views/ProjectsView.vue`、`src/utils/projectStore.ts`。

## DEC-005: 项目 AI 梳理业务的交互方式
- **Date**: 2026-12-15
- **Context**: 需要明确用户如何借助 AI 梳理项目学习业务。
- **Decision**: 不提供「一键扫描」或「一键生成文档」按钮，全部通过右侧项目专属 AI 学习助手**多轮对话**的方式完成项目整理与业务学习（AI 复用现有 `resumeChatRefine` 的本地目录只读工具与多轮对话能力，自动读取该项目关联的本机目录源码、附件及项目档案上下文；支持将 AI 整理好的业务笔记/项目摘要/亮点一键保存到左侧项目学习文档，并支持左侧抽屉切换历史对话）。
- **Rejected Alternatives**: 静态本地源码扫描面板、一键生成架构文档按钮。
- **Impact**: `src/views/ProjectsView.vue`、`src/utils/projectStore.ts`。

## DEC-006: 项目管理与简历中心的双向关联机制
- **Date**: 2026-12-15
- **Context**: 用户希望项目管理中的项目可以关联到简历上面。
- **Decision**: 实现双向打通：
  1. **项目 → 简历**：在项目详情页提供「关联/同步到简历」按钮，可选择目标简历，将该项目的名称、角色、起止时间、技术栈、本机目录、项目背景与核心亮点写入/更新到对应简历的 `projectExperiences` 中并自动保存，同时记录已关联简历标签；
  2. **简历 → 项目**：在 `ResumeView.vue` 简历编辑页「项目经历」区块提供「从项目库导入」按钮，弹窗选择项目库中的项目，一键导入为一条项目经历（自动带入名称、角色、时间、技术栈、本机目录、项目描述与核心亮点）。
- **Rejected Alternatives**: 仅在简历编辑页单向选择关联。
- **Impact**: `src/utils/projectStore.ts`、`src/views/ProjectsView.vue`、`src/views/ResumeView.vue`。

## DEC-007: 规格锁定与进入 TDD Red 阶段
- **Date**: 2026-12-15
- **Context**: 用户审阅完整 `spec.md`（覆盖 `AC-1` ~ `AC-8`）后明确回复「确认」。
- **Decision**: 正式锁定 `resume-chat-history-and-ui-polish` 规格说明书，进入 `TDD_RED` 阶段先编写失败测试。
- **Rejected Alternatives**: 无。
- **Impact**: `.sdd/state.json`（`spec_approved: true`, `phase: "TDD_RED"`），启动自动化测试编写。
