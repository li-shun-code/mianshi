# Feature Spec: 全站功能精简整合、项目文档大阅读区与撤回快照升级及面试备战闭环

## Goal

1. **消除菜单碎片化与功能重叠**：将原 12 个零散导航精简为 **6 大核心工作台**（`今日总览`、`项目管理`、`简历中心`、`模拟面试`、`题库与刷题`、`求职管理`）+ **2 项设置**（`本地资料库`、`AI 引擎配置`），将「成长分析」「复盘历史」「背题训练」「AI 专项刷题」「面试官管理」有机聚合到对应工作台内。
2. **彻底修复项目文档阅读空间与 AI 写入防误触**：打破原四栏挤压导致正文只剩中间极窄一条的问题，改为 **「最多两栏」大阅读区布局**（默认「文档目录 + 超宽正文」，AI 助手按需一键展开且展开时自动收起目录），升级飞书/Notion 风格 Markdown 排版；AI 写入改为「覆盖当前文档 / 追加到末尾 / 另存为新文档」三选一，并内置自动历史版本快照与一键撤回。
3. **打通「项目 → 简历 → JD 押题 → 刷题 → 模拟面试」闭环**：
   - 模拟面试支持直接勾选「项目管理」中的项目文档，让 AI 面试官按真实业务链路与数据库表结构深度拷打；
   - 求职管理升级阶段筛选看板 + 关联简历/项目 +「AI 岗位 JD 匹配诊断与一键押题」，押题可一键收入题库或发起模拟面试；
   - 背题训练升级 Markdown 渲染、题卡删除、不区分大小写检索与「AI 点评我的回答」。
4. **升级「今日总览」仪表盘**：移除占空间的纯装饰画，实时聚合近期面试倒计时、项目与文档进度、待复习题数及最近模拟面试成绩。

## Non-Goals

- 不修改 Rust 后端数据库表结构或新增后端接口，全部增强基于现有 `tauriApi` 能力与 `localStorage` 持久化完成，保持历史数据 100% 兼容。
- 不改变「简历中心」历史对话抽屉与「侧边栏收缩」核心机制。

## Requirements

### 1. 侧边栏菜单精简与双工作台聚合（`src/App.vue`、`src/views/InterviewHubView.vue`、`src/views/QuestionHubView.vue`）

- **R-1.1 精简导航结构**：
  - `primaryNavItems` 精简为 6 项：`today`（今日总览）、`projects`（项目管理）、`resume`（简历中心）、`hall`（模拟面试）、`library`（题库与刷题）、`jobs`（求职管理）。
  - `configNavItems` 精简为 2 项：`knowledge`（本地资料库）、`ai-settings`（AI 引擎配置）。
  - 保留进行中「面试间 #ID」动态快捷入口与左侧菜单栏收缩/展开（`sidebarCollapsed`）功能。
- **R-1.2 模拟面试聚合工作台（`InterviewHubView.vue`）**：
  - 顶部提供 3 个分段标签：`开始模拟`（`HallView`）、`复盘历史`（`HistoryView`）、`面试官配置`（`InterviewersView`），支持外部跳转定位子标签。
- **R-1.3 题库与刷题聚合工作台（`QuestionHubView.vue`）**：
  - 顶部提供 3 个分段标签：`记忆背题`（`PracticeView`）、`AI 专项刷题`（`QuizView`）、`题库与薄弱项`（升级后的 `LibraryView`，内置分类掌握进度条与「仅看薄弱题」筛选）。

### 2. 项目文档「最多两栏」大阅读区与 AI 覆盖/撤回/版本快照（`src/utils/projectStore.ts`、`src/components/MarkdownWithMermaid.vue`、`src/views/ProjectsView.vue`）

- **R-2.1 打破挤压的大阅读区布局与排版**：
  - `ProjectsView.vue` 详情页默认仅展示 **「左侧文档目录 + 右侧超宽正文阅读区」**，AI 助手默认收起，顶栏提供醒目的 **「AI 助手」** 开关按钮；打开 AI 助手时自动收起左侧文档目录（同时允许用户随时点击「目录」图标展开/收起），确保正文区域始终宽敞，不再被挤成中间窄条。
  - 强化 `MarkdownWithMermaid.vue` 的正文排版（清晰的 `h1`/`h2`/`h3` 字号与底线层次、`14.5px` 舒展行高、表格边框与蓝白表头、左蓝条引用块、浅灰代码块背景与充足留白）。
- **R-2.2 文档版本快照与一键撤回（`projectStore.ts`）**：
  - `ProjectDocRecord` 新增可选 `snapshots?: ProjectDocSnapshot[]`（含 `id`、`content`、`reason`、`createdAt`，最多保留最近 10 份）。
  - `appendToProjectDoc` 与新增的 `replaceProjectDocContent(projectId, docId, content, reason?)` 在覆盖或追加前自动保存旧正文快照。
  - 新增 `restoreProjectDocSnapshot(projectId, docId, snapshotId?)`：不传 `snapshotId` 时默认一键撤回至最近一次快照，传入时恢复指定历史版本。
- **R-2.3 AI 写入方式清晰可选**：
  - AI 回复底部提供明确区分的写入操作：「覆盖当前文档」（当当前文档非空时带确认提示，适合 AI 整理/重写整篇文档）、「追加到末尾」、「另存为新文档」。
  - 当前文档存在历史快照时，文档顶栏直接显示「撤回上次写入」快捷按钮与「历史版本 (N)」弹窗（可预览并恢复任意旧版本）。

### 3. 模拟面试关联项目文档深挖（`src/views/HallView.vue`）

- **R-3.1 勾选项目文档**：发起模拟面试弹窗中新增「关联项目管理文档（可选，多选）」选择器，列出 `loadProjects()` 中的项目及文档篇数。
- **R-3.2 上下文注入**：开始面试时，通过 `exportProjectDocsToMarkdown` 提取选中项目文档内容，拼接为 `【关联项目深度文档】` 注入 `tauriApi.startInterview`。

### 4. 求职管理升级：阶段筛选 + AI JD 匹配诊断与押题（`src/utils/jobStore.ts`、`src/views/JobsView.vue`）

- **R-4.1 数据结构与向后兼容（`src/utils/jobStore.ts`）**：
  - 沿用 `localStorage` 键 `mianshi.jobs.v1`，无损读取既有字段，新增 `id`, `linkedResumeId`, `linkedProjectIds`, `predictedQuestions`；提供 `loadJobs`, `saveJobs`, `upsertJob`, `deleteJob`, `summarizeJobStages`, `findUpcomingInterviews`。
- **R-4.2 阶段筛选、搜索与 AI 押题**：
  - 顶部提供按阶段计数过滤与关键词搜索；每张岗位卡片提供「AI 押题与诊断」按钮，结合所选简历与岗位 JD 调用 `tauriApi.generateQuizQuestions` 生成高命中率押题并保存，每题支持一键「加入背题」或「用此题模拟面试」。

### 5. 背题训练与题库体验升级（`src/views/PracticeView.vue`、`src/views/LibraryView.vue`）

- **R-5.1 Markdown 渲染、删题与 AI 点评**：
  - `PracticeView.vue` 参考要点使用 `MarkdownWithMermaid` 渲染；支持删除题卡（二次确认）；搜索不区分大小写；支持「AI 点评回答」（调用 `tauriApi.evaluateQuizAnswer` 展示得分、亮点与补强点）。
- **R-5.2 题库融合薄弱项分析**：
  - `LibraryView.vue` 内置「各分类掌握进度条」与「全部 / 待复习 / 未记住（薄弱）」筛选及题卡删除。

### 6. 「今日总览」全局备战仪表盘（`src/views/TodayView.vue`）

- **R-6.1 紧凑抬头与实时指标卡**：移除原大面积纯装饰 SVG（`class="landscape"`），展示目标岗位与倒计时、4 张实时指标卡（近期面试数、项目与文档数、今日待复习与薄弱题数、最近模拟面试分），以及近期面试日程提醒与快捷入口。

## Edge Cases & Constraints

- 所有既有 `localStorage` 数据（`mianshi.jobs.v1`、`mianshi.projects.v1`、背题题卡）必须 100% 无损兼容。
- 严格遵循全站蓝白清爽配色，零 `indigo` / `purple` / `violet` 类名或十六进制紫/靛色；零原生 `alert`/`confirm`/`prompt`/`<details>`/`<input type="date">`。

## Acceptance Criteria

- **AC-1（菜单精简与双工作台聚合）**：`App.vue` 一级主导航精简为 6 项、设置区精简为 2 项；存在 `InterviewHubView.vue` 与 `QuestionHubView.vue`。
- **AC-2（项目文档「最多两栏」大阅读区 + AI 覆盖/撤回/版本快照）**：`projectStore.ts` 支持 `replaceProjectDocContent` 与 `restoreProjectDocSnapshot` 并在覆盖/追加前自动保留 `snapshots`；`ProjectsView.vue` 支持默认收起 AI 助手让正文全宽阅读（打开 AI 时自动收起文档目录，可手动切换）、提供「覆盖当前文档」「撤回上次写入」与「历史版本」恢复。
- **AC-3（模拟面试关联项目文档深挖）**：`HallView.vue` 支持多选项目库项目并将文档注入 `startInterview` 上下文。
- **AC-4（求职管理存储与 AI 押题闭环）**：`src/utils/jobStore.ts` 兼容旧数据并提供 CRUD/统计/近期面试查询；`JobsView.vue` 支持阶段筛选、搜索与「AI 押题与诊断」。
- **AC-5（背题训练与题库升级）**：`PracticeView.vue` 使用 `MarkdownWithMermaid`、支持删题与「AI 点评回答」；`LibraryView.vue` 融合分类掌握度与薄弱筛选。
- **AC-6（今日总览仪表盘）**：`TodayView.vue` 移除大面积纯装饰 SVG，聚合展示项目、求职、题库与模拟面试实时指标。
- **AC-7（全站合规与构建门禁）**：全站零紫/靛色合规，全部自动化测试及 `npm run build` 0 错误通过。
