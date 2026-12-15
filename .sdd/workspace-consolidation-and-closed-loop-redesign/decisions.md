# Decisions Log: workspace-consolidation-and-closed-loop-redesign

## DEC-001: 侧边栏精简整合为 6 大工作台 + 2 项底层配置
- **Date**: 2026-12-15
- **Context**: 原侧边栏含 12 个分散入口，「成长分析」内容单薄，「面试题库 / 背题训练 / AI 专项刷题」割裂为 3 处，「模拟面试 / 复盘历史 / 面试官管理」分散在 3 处，导致高频操作来回跳转。
- **Decision**: 一级工作台精简为 6 项：`今日总览`、`项目管理`、`简历中心`、`模拟面试`（内含「开始面试 / 复盘历史 / 面试官配置」三标签）、`题库与刷题`（内含「记忆背题 / AI 专项刷题 / 题库与薄弱项」三标签）、`求职管理`；设置区精简为 2 项：`本地资料库`、`AI 引擎配置`。移除孤立的「成长分析」「复盘历史」「背题训练」「面试官管理」独立菜单入口。
- **Rejected Alternatives**: 极简 5 入口（去掉求职管理）；保留全部旧菜单。
- **Impact**: `src/App.vue`、新增聚合壳视图 `src/views/InterviewHubView.vue` 与 `src/views/QuestionHubView.vue`。

## DEC-002: 落地 3 项全链路闭环增强能力
- **Date**: 2026-12-15
- **Context**: 原有模块之间数据割裂，项目文档无法直接用于模拟面试深挖，求职岗位仅有静态表单，背题卡片缺乏删除、Markdown 渲染与 AI 点评。
- **Decision**: 本次一并落地 3 项高实用闭环能力：
  1. 模拟面试发起弹窗支持直接勾选「项目管理」中的项目，将该项目的多文档（含流程图与 ER 表定义）注入面试上下文，供 AI 面试官按真实业务深挖；
  2. 求职管理升级阶段统计筛选栏、关键词搜索、关联简历/项目，并新增「AI JD 匹配诊断与押题」（直接调用现有本地 AI 接口分析简历与 JD 匹配度、补齐建议并生成押题清单，支持一键加入题库或直接发起模拟面试）；
  3. 背题训练升级：支持 Markdown 渲染（含代码块/流程图）、删除题卡、大小写不敏感搜索，以及「AI 点评我的回答」（基于 `tauriApi.evaluateQuizAnswer` 给出得分、亮点与遗漏补强点）。
- **Rejected Alternatives**: 仅落地其中 2 项；暂不新增能力。
- **Impact**: `src/views/HallView.vue`、`src/views/JobsView.vue`、`src/views/PracticeView.vue`、`src/views/LibraryView.vue`、`src/utils/jobStore.ts`。

## DEC-003: 「今日备战」升级为全局备战总览仪表盘
- **Date**: 2026-12-15
- **Context**: 原「今日备战」顶部纯装饰 SVG 占比过高，仅展示静态背题圆环，无法反映求职面试日程、项目文档沉淀与近期模拟面试成绩。
- **Decision**: 移除大面积纯装饰背景，改版为紧凑高密度的「今日总览」仪表盘：展示目标岗位与倒计时、4 项核心实时指标（即将到来的面试/求职进度、项目管理与文档总数、今日待复习与薄弱题数、最近模拟面试评分）、待办快捷入口与近期面试日程提醒。
- **Rejected Alternatives**: 移除首页直接进项目管理；保持旧版不变。
- **Impact**: `src/views/TodayView.vue`。

## DEC-004: 项目文档「最多两栏」大阅读区重构 + AI 覆盖/追加/撤回与历史快照
- **Date**: 2026-12-15
- **Context**: 用户实际体验后反馈两个核心痛点：（1）应用侧边栏 + 文档目录 + 文档正文 + AI 对话四栏并排，导致中间正文被挤成极窄一条根本没法阅读；（2）AI 回复只有「追加」按钮，反复迭代导致正文越堆越乱，且点错无法撤回。
- **Decision**:
  1. **彻底打破三/四栏挤压（最多两栏原则）**：项目详情页默认采用 **「左侧文档目录 + 右侧超宽文档阅读主区」**（AI 助手默认收起，点击顶栏「AI 助手」按钮滑出/展开右侧面板，且打开 AI 助手时自动收起文档目录，也可手动切换目录抽屉/折叠，保证正文区域任何时候都宽敞可读）。同步强化 `MarkdownWithMermaid` 飞书/Notion 风格阅读排版（清晰标题层级、字号与行高、表格、代码块、引用块）。
  2. **AI 写入防误触与版本保护**：`ProjectDocRecord` 增加 `snapshots` 历史快照（自动保留最近 10 次修改前正文），提供 `replaceProjectDocContent` 与 `restoreProjectDocSnapshot` 纯函数；AI 回复支持「覆盖当前文档」（带确认）、「追加到末尾」、「另存为新文档」三种写入方式，文档顶栏直接提供「撤回上次写入」与「历史版本」一键回滚。
- **Rejected Alternatives**: 维持三栏固定并排仅加一个小按钮（默认依然极窄）。
- **Impact**: `src/utils/projectStore.ts`、`src/components/MarkdownWithMermaid.vue`、`src/views/ProjectsView.vue`。
