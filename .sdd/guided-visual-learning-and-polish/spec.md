# Specification — 可视化引导学习（Hermes 式记忆架构 + 富交互图表）与精细打磨

## Goal
在现有「写简历 / 模拟面试 / 项目梳理」能力基础上，打造**不会遗忘学习进度的可视化引导学习系统**：
1. **借鉴 Hermes Agent 持久化记忆架构**：为每个学习项目建立结构化的**学习大纲（Curriculum）**与**阶段小结（Learning Summaries）**，在每次对话时作为固定锚点注入上下文，彻底解决上下文超长截断后 AI 遗忘已学内容、重复从头教的问题。
2. **丰富且可交互的可视化图表**：支持全类型 Mermaid 图表（思维导图、架构/流程图、时序图、ER 图、状态机、类图、时间线、象限图、甘特图）的**节点点击追问交互**，并新增**交互式分步演进卡片与随堂自测卡**。
3. **学习模式模块整合与精细打磨**：将「知识巩固（知识闪卡 + AI 专项演练 + 知识点汇总）」合并入学习模式，完善 AI 回复快捷沉淀、文档阅读联动与本地资料库可视化导图提炼。

## Non-Goals
- 不引入重型第三方白板编辑器（复用并增强现有 `MarkdownWithMermaid.vue` + 轻量级 Vue 交互卡片）。
- 不影响面试模式下的简历、模拟面试与求职管理流程。
- 不破坏只读代码沙箱与子 Agent 安全约束。

## Requirements

### R1. Hermes 式持久化学习记忆（学习大纲 + 阶段小结 + 防遗忘锚点）
1. **持久化学习大纲与小结存储（`projectStore.ts`）**：
   - 每个项目新增 `learningState`：包含 `outline`（学习大纲节点列表：id、标题、目标、状态 `pending | in_progress | mastered`、小结内容、更新时间）与 `summaries`（阶段学习小结列表：标题、核心结论、遗留问题、时间戳）。
   - 支持界面手动勾选/切换章节状态（`未学 / 学习中 / 已掌握`）、点击「围绕本节继续学」，以及在 AI 生成大纲/小结时自动落库并支持撤回。
2. **上下文防遗忘固定锚点（`ProjectsView.vue` & `commands.rs`）**：
   - 每次调用 `project_chat_workspace` 时，自动携带压缩后的「当前学习大纲状态（已掌握哪些、正在学哪节、待学哪些）+ 最近阶段小结」作为固定上下文锚点注入系统提示词，确保即使长对话触发压缩或新开会话，AI 也**精准衔接进度，绝不重复讲已掌握内容**。
3. **AI 自动更新大纲与沉淀小结（`projectAiActions.ts`）**：
   - 扩展标签协议支持 `<learning_outline>` / `<learning_summary>`（或安全 JSON 兜底），AI 在规划学习路线或完成某阶段讲解后，可自动生成/更新大纲节点与阶段小结卡片。

### R2. 丰富且可交互的可视化学习引擎
1. **全类型 Mermaid 图表 + 节点点击交互（`MarkdownWithMermaid.vue`）**：
   - 引导 AI 根据场景灵活选用 `mindmap`、`flowchart`、`sequenceDiagram`、`erDiagram`、`stateDiagram-v2`、`classDiagram`、`timeline`、`quadrantChart`、`gantt`。
   - 为渲染后的 Mermaid 图表节点增加**可点击交互**：点击图表中的节点（支持选中高亮与悬浮提示），可直接触发「复制节点」或「向 AI 追问此节点（如：深入讲讲 XXX 的实现与原理）」。
2. **交互式学习卡片（`InteractiveStudyBlock.vue` + `MarkdownWithMermaid.vue`）**：
   - 支持解析渲染两种交互式 Markdown 代码块：
     - `study_steps`：交互式分步演进卡片（支持「上一步 / 下一步」切换步骤、进度指示、关键要点高亮）。
     - `study_quiz`：交互式随堂自测卡（选项点击作答、即时判分与解析反馈）。
3. **可视化带学快捷芯片（`ProjectsView.vue`）**：
   - 提供一键带学芯片：`🗺️ 生成学习大纲`、`🔀 画核心时序/状态图`、`🧩 拆解架构与模块`、`📝 总结本节并出题自测`、`💡 通俗带学当前章节`。

### R3. 学习模式整合「知识巩固」与总览升级
1. **导航与去面试化（`App.vue`, `PracticeView.vue`, `LibraryView.vue`）**：
   - 学习模式保留 4 大模块：`今日工作台`（`today`）、`项目学习`（`projects`）、`知识巩固`（`library`）、`本地资料库`（`knowledge`）。
   - 学习模式下隐藏 `PracticeView` / `LibraryView` 中跳往「模拟面试」的入口。
2. **学习工作台（`TodayView.vue`）**：
   - 学习模式下展示「项目与文档沉淀」「待复习知识闪卡」「本地资料库」统计、最近学习的项目与大纲进度卡片，以及三步「可视化学习工作流」引导。

### R4. AI 回复快捷沉淀、阅读打磨与资料库导图提炼
1. **AI 回复操作栏 & 切换回顶（`ProjectsView.vue`）**：
   - 每条已完成 AI 回复底部提供「复制全文」「存为项目文档」「存为学习小结」按钮；切换项目文档时正文滚动条自动回顶并重置大纲高亮索引。
2. **本地资料库 AI 可视化导图提炼（`KnowledgeView.vue`）**：
   - 预览抽屉新增「AI 可视化提炼」，将选中资料提炼为「核心脉络 + Mermaid 导图 + 关键要点」，支持一键保存到指定项目的学习文档中。

### R5. 深度阅读体验打磨（排版呼吸感 + 专注阅读 + 进度感知）
1. **排版与视觉呼吸感（`MarkdownWithMermaid.vue`）**：
   - 优化 Markdown 正文行高（`1.8`）、段落间距、标题层级对比、引用块呼吸感及表格单元格留白，让长技术文档和 AI 讲解清晰易读。
2. **专注阅读模式与字号切换（`ProjectsView.vue`）**：
   - 文档工具栏新增一键「专注阅读」开关（自动收起左侧目录与右侧 AI 面板，正文以 `max-w-3xl` 舒适行宽居中呈现）与「标准 / 大号」阅读字号切换。
   - 长文阅读时在文档容器顶部显示柔和细阅读进度条，并在向下滚动后出现「回到顶部」悬浮按钮。

## Edge Cases & Constraints
- **Mermaid 交互兼容性**：部分 Mermaid 图表类型（如 `mindmap` / `sequenceDiagram`）DOM 结构不同，点击监听需统一识别 `<g class="node">` / `<text>` 等安全提取可读文本，无文本时安全忽略，绝不抛异常。
- **交互块解析容错**：`study_steps` / `study_quiz` JSON 格式异常或流式输出未闭合时，平滑降级为普通代码块或加载提示，不阻塞渲染。
- **蓝白主题一致性**：所有大纲面板、进度条、交互卡片均采用蓝白配色（`#2563EB` / `#0284C7` / `#FFFFFF` / `#F8FAFC`），禁用紫色与原生弹窗。

## Acceptance Criteria
- **AC-1（Hermes 式学习记忆与防遗忘锚点）**：`projectStore.ts` 持久化存储每个项目的 `learningState`（大纲节点与阶段小结）；`ProjectsView.vue` 展示可交互学习大纲与小结面板，并在每次 AI 请求时将学习进度与小结作为固定锚点传给 `project_chat_workspace`（`commands.rs`）。
- **AC-2（AI 自动更新大纲与小结）**：`projectAiActions.ts` 支持解析学习大纲与小结变更并在 `ProjectsView.vue` 自动落库更新。
- **AC-3（Mermaid 节点点击交互 & 交互式学习卡片）**：`MarkdownWithMermaid.vue` 支持点击 Mermaid 图表节点触发追问回调，并支持渲染 `study_steps`（分步演进）与 `study_quiz`（交互自测）卡片。
- **AC-4（学习模式合并「知识巩固」并去面试化）**：`App.vue` 学习模式下展示 `today`、`projects`、`library`、`knowledge`；`PracticeView.vue` / `LibraryView.vue` / `TodayView.vue` 在学习模式下隐藏模拟面试跳转与面试文案。
- **AC-5（AI 回复沉淀、文档回顶与资料库导图提炼）**：`ProjectsView.vue` 支持复制回复/存为文档/存为小结及切换文档回顶；`KnowledgeView.vue` 支持「AI 可视化提炼」并保存到项目文档。
- **AC-6（深度阅读体验升级）**：`MarkdownWithMermaid.vue` 具备舒适阅读排版（`1.8` 行高、段落/标题呼吸感）；`ProjectsView.vue` 支持「专注阅读」模式、阅读字号切换（标准/大号）、顶部阅读进度条与回到顶部按钮。
- **AC-7（全量构建与测试通过）**：`node --test tests/sdd-*.test.mjs` 与 `npm run build` 全部通过。
