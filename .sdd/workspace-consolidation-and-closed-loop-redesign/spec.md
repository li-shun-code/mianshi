# Feature Spec: 全站功能精简整合与面试备战闭环升级

## Goal

1. **消除菜单碎片化与功能重叠**：将原 12 个零散导航精简为 **6 大核心工作台**（`今日总览`、`项目管理`、`简历中心`、`模拟面试`、`题库与刷题`、`求职管理`）+ **2 项设置**（`本地资料库`、`AI 引擎配置`），将「成长分析」「复盘历史」「背题训练」「AI 专项刷题」「面试官管理」有机聚合到对应工作台内，减少来回跳转。
2. **打通「项目 → 简历 → JD 押题 → 刷题 → 模拟面试」闭环**：
   - 模拟面试支持直接勾选「项目管理」中的项目文档，让 AI 面试官按真实业务链路与数据库表结构深度拷打；
   - 求职管理升级阶段筛选看板 + 关联简历/项目 +「AI 岗位 JD 匹配诊断与一键押题」，押题可一键收入题库或发起模拟面试；
   - 背题训练升级 Markdown 渲染、题卡删除、不区分大小写检索与「AI 点评我的回答」。
3. **升级「今日总览」仪表盘**：移除占空间的纯装饰画，实时聚合近期面试倒计时、项目与文档进度、待复习题数及最近模拟面试成绩，打开即掌握备战全局。

## Non-Goals

- 不修改 Rust 后端数据库表结构或新增后端接口，全部增强基于现有 `tauriApi` 能力与 `localStorage` 持久化完成，保持历史数据 100% 兼容。
- 不改动已完成的「项目管理」多文档与 Mermaid 渲染核心、「简历中心」历史对话抽屉与「侧边栏收缩」核心机制。

## Requirements

### 1. 侧边栏菜单精简与双工作台聚合（`src/App.vue`、`src/views/InterviewHubView.vue`、`src/views/QuestionHubView.vue`）

- **R-1.1 精简导航结构**：
  - `primaryNavItems` 精简为 6 项：`today`（今日总览）、`projects`（项目管理）、`resume`（简历中心）、`hall`（模拟面试）、`library`（题库与刷题）、`jobs`（求职管理）。
  - `configNavItems` 精简为 2 项：`knowledge`（本地资料库）、`ai-settings`（AI 引擎配置）。
  - 保留进行中「面试间 #ID」动态快捷入口与左侧菜单栏收缩/展开（`sidebarCollapsed`）功能。
- **R-1.2 模拟面试聚合工作台（`InterviewHubView.vue`）**：
  - 顶部提供 3 个清晰分段标签：`开始模拟`（承载 `HallView`）、`复盘历史`（承载 `HistoryView`）、`面试官配置`（承载 `InterviewersView`）。
  - 支持外部跳转自动定位子标签（例如面试结束后自动切至「复盘历史」并打开报告抽屉，点击「管理面试官」切至「面试官配置」）。
- **R-1.3 题库与刷题聚合工作台（`QuestionHubView.vue`）**：
  - 顶部提供 3 个清晰分段标签：`记忆背题`（承载 `PracticeView`）、`AI 专项刷题`（承载 `QuizView`）、`题库与薄弱项`（承载升级后的 `LibraryView`，内置分类掌握进度条与「仅看未记住/薄弱题」筛选，替代原孤立的「成长分析」页）。
  - 从「复盘历史」或「AI 专项刷题」或「求职押题」点击「加入背题」时，自动切至 `题库与刷题 -> 记忆背题` 并打开题卡弹窗。

### 2. 模拟面试关联项目文档深挖（`src/views/HallView.vue`）

- **R-2.1 勾选项目文档**：发起模拟面试弹窗中，除选择简历外，新增「关联项目管理文档（可选，多选）」选择器，列出 `loadProjects()` 中的项目及文档篇数。
- **R-2.2 上下文注入**：开始面试时，若勾选了项目，通过 `exportProjectDocsToMarkdown` 提取项目关键文档内容（单项目合理截断防超长），拼接为 `【关联项目深度文档】` 段落一并传入 `tauriApi.startInterview`，使 AI 面试官可围绕真实业务流程、表结构与难点追问。

### 3. 求职管理升级：阶段筛选 + AI JD 匹配诊断与押题（`src/utils/jobStore.ts`、`src/views/JobsView.vue`）

- **R-3.1 数据结构与向后兼容（`src/utils/jobStore.ts`）**：
  - 沿用 `localStorage` 键 `mianshi.jobs.v1`，无损读取既有字段（`company`, `role`, `jd`, `stage`, `date`, `notes`），新增可选字段 `id`, `linkedResumeId`, `linkedProjectIds`, `aiDiagnosis`, `predictedQuestions`。
  - 提供纯函数：`loadJobs`, `saveJobs`, `upsertJob`, `deleteJob`, `summarizeJobStages`, `findUpcomingInterviews`。
- **R-3.2 阶段筛选与搜索**：顶部提供按阶段（全部 / 待投递 / 已投递 / 待面试 / 面试中 / 待反馈 / 已获 Offer / 已结束）一键过滤胶囊与计数统计，支持关键词搜索公司/岗位/JD。
- **R-3.3 AI 岗位 JD 匹配诊断与押题**：
  - 每张岗位卡片提供「AI 押题与诊断」按钮，弹窗支持选择对应简历与项目，调用 `tauriApi.generateQuizQuestions`（传入简历 + 岗位 JD）生成 5 道高命中率押题及考点提示，并保存回该岗位记录。
  - 每道押题支持一键「加入背题」或「用此题模拟面试」。

### 4. 背题训练与题库体验升级（`src/views/PracticeView.vue`、`src/views/LibraryView.vue`）

- **R-4.1 Markdown 渲染与删题**：
  - `PracticeView.vue` 参考要点改用 `MarkdownWithMermaid` 渲染（支持代码块、列表与流程图）；编辑/卡片区支持删除当前题卡（带 Element Plus 二次确认）；右侧列表搜索改为不区分大小写。
- **R-4.2 AI 点评我的回答**：
  - 用户在背题草稿框写下回答后，点击「AI 点评回答」调用 `tauriApi.evaluateQuizAnswer`，在卡片内直接展示得分、亮点、遗漏补强点与高分口述参考。
- **R-4.3 题库融合薄弱项分析**：
  - `LibraryView.vue` 顶部可折叠展示「各分类掌握进度条」（原成长分析能力），并新增「全部 / 待复习 / 未记住（薄弱）」筛选按钮与题卡删除按钮。

### 5. 「今日总览」全局备战仪表盘（`src/views/TodayView.vue`）

- **R-5.1 紧凑抬头与实时指标卡**：移除原大面积纯装饰 SVG，顶部简洁展示目标岗位、面试倒计时与设置按钮；下方展示 4 张实时指标卡（即将到来的面试数、管理中项目与文档数、今日待复习/薄弱题数、最近一次模拟面试得分），每张卡可点击直达对应模块。
- **R-5.2 近期日程与备战快捷入口**：展示最近 3 场即将到来的求职面试（来自 `findUpcomingInterviews`）及高频备战动作清单，信息直观紧凑。

## Edge Cases & Constraints

- 所有既有 `localStorage` 数据（`mianshi.jobs.v1`、`mianshi.projects.v1`、背题题卡）必须 100% 无损兼容，禁止因新增字段导致解析异常。
- 严格遵循全站蓝白清爽配色，零 `indigo` / `purple` / `violet` 类名或十六进制紫/靛色；零原生 `alert`/`confirm`/`prompt`/`<details>`/`<input type="date">`。
- 兼容既有自动化测试（更新受菜单精简影响的断言或保持核心兼容）并通过全部新增测试与 `npm run build`。

## Acceptance Criteria

- **AC-1（菜单精简与双工作台聚合）**：`App.vue` 一级主导航精简为 6 项（`今日总览`、`项目管理`、`简历中心`、`模拟面试`、`题库与刷题`、`求职管理`），设置区精简为 2 项（`本地资料库`、`AI 引擎配置`）；存在 `InterviewHubView.vue`（整合开始模拟/复盘历史/面试官配置）和 `QuestionHubView.vue`（整合记忆背题/AI 专项刷题/题库与薄弱项）。
- **AC-2（模拟面试关联项目文档深挖）**：`HallView.vue` 发起面试弹窗支持多选项目库项目，并将选中项目的 Markdown 文档内容注入 `startInterview` 上下文。
- **AC-3（求职管理存储与 AI 押题闭环）**：`src/utils/jobStore.ts` 支持旧版 `mianshi.jobs.v1` 无损加载、`upsertJob`、`deleteJob`、`summarizeJobStages`、`findUpcomingInterviews`；`JobsView.vue` 支持阶段筛选、关键词搜索与「AI 押题与诊断」弹窗（支持一键加入背题）。
- **AC-4（背题训练与题库升级）**：`PracticeView.vue` 使用 `MarkdownWithMermaid` 渲染要点、支持删除题卡与「AI 点评回答」；`LibraryView.vue` 融合分类掌握度统计与「薄弱题」筛选。
- **AC-5（今日总览仪表盘）**：`TodayView.vue` 移除旧版大面积装饰 SVG（`class="landscape"`），聚合展示项目文档数、求职近期面试与模拟面试成绩等实时指标。
- **AC-6（全站合规与构建门禁）**：全站保持零紫/靛色合规，全部自动化测试及 `npm run build`（`vue-tsc --noEmit && vite build`）0 错误通过。

## Implementation Outline

- **新增** `src/utils/jobStore.ts`：求职岗位数据模型（兼容旧数据）、阶段统计、近期面试检索纯函数。
- **新增** `src/views/InterviewHubView.vue`：模拟面试聚合壳（开始模拟 / 复盘历史 / 面试官配置）。
- **新增** `src/views/QuestionHubView.vue`：题库与刷题聚合壳（记忆背题 / AI 专项刷题 / 题库与薄弱项）。
- **修改** `src/App.vue`：精简为 6+2 导航结构，挂载双聚合工作台并打通跨页跳转事件。
- **修改** `src/views/HallView.vue`：发起面试弹窗支持勾选项目文档并注入面试上下文。
- **修改** `src/views/JobsView.vue`：阶段筛选统计条 + 搜索 + 关联简历/项目 + AI 岗位 JD 押题弹窗（支持一键加入背题与模拟面试）。
- **修改** `src/views/PracticeView.vue` & `src/views/LibraryView.vue`：Markdown 渲染、删题、AI 点评回答、题库融合掌握度与薄弱筛选。
- **修改** `src/views/TodayView.vue`：改版为全局备战总览仪表盘。
- **新增测试** `tests/sdd-workspace-redesign.test.mjs`：覆盖 `AC-1` ~ `AC-6`。
