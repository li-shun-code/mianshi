# Decisions Log — deepseek-hermes-assistant-shell

## DEC-001: 平台重构为 DeepSeek × Hermes 风格个人 AI 助手（M1 → M2 → M3 分期演进）
- **Date**: 2026-12-16
- **Context**: 用户希望将平台从传统多 Tab 面试/文档工具箱，重构为类似 DeepSeek × Hermes 的极简个人 AI 助手，支持聊天、编码、可视化学习、模拟面试等功能融合，并由自研 Hermes Agent 内核（含 Skill + MCP）统一驱动。
- **Decision**:
  - 作废原旧壳微调计划 `eye-friendly-clean-symmetric-ui`，将其护眼配色与对称清爽要求直接融入新架构。
  - 分三期演进：
    - **M1（本特性 `deepseek-hermes-assistant-shell`）**：DeepSeek 风格极简护眼主界面 + 项目（文件夹）多对话模型 + 超级对话舞台（`@` 上下文 / `/` 技能指令）+ 右侧按需工作区画布 + 原有功能融合收纳。
    - **M2（`hermes-agent-runtime-skill-mcp`）**：自研 Rust 六模块 Hermes Agent 内核（Runtime / Memory / `SKILL.md` / MCP stdio+HTTP / ToolRegistry / Trace）与前端透视配置台。
    - **M3（`coding-agent-edit-and-exec`）**：编码助手受控写文件 Diff 审批与终端命令确认闭环。
- **Impact**: `src/App.vue`, `src/styles/main.css`, 新增核心助手视图与会话/项目存储，融合既有视图。

## DEC-002: 项目 = 文件夹，一个项目包含多个独立对话
- **Date**: 2026-12-16
- **Context**: 用户明确要求保留「项目」概念：一个项目就是一个文件夹，一个项目下可以有多个对话。
- **Decision**:
  - 左侧边栏采用「日常对话 + 项目文件夹」双分区结构：
    - **项目文件夹区**：每个项目对应一个本地文件夹路径（或独立项目文档目录），支持折叠/展开查看该项目下的多个对话列表，支持在项目内一键新建对话。
    - **项目共享上下文**：同一项目下的所有对话自动绑定该项目的本地目录、项目文档库与 Hermes 持久化学习大纲/小结；无需每次手动重新关联。
    - **自由对话区**：不归属任何项目的通用日常对话，按时间分组（今天 / 7天内 / 更早）。
- **Impact**: `src/utils/assistantStore.ts`（或扩展 `projectStore.ts` + `resumeChatHistory.ts`）, `src/App.vue`, `src/views/AssistantWorkspaceView.vue`。

## DEC-003: 护眼石墨灰文字 + 低饱和钢蓝主色体系
- **Date**: 2026-12-16
- **Context**: 用户反馈高亮蓝色文字（`#2563EB` / `#1D4ED8`）费眼，需要清爽、不臃肿、对称美的视觉体验。
- **Decision**:
  - 全局主色降饱和至柔和钢蓝 `#336699`（仅用于主按钮、焦点环与细指示条）。
  - 正文、Markdown 标题（`h1`~`h4`）、行内代码、表格表头、图表卡片顶栏、侧栏选中文字全部采用石墨灰层级（`#0F172A` / `#1E293B` / `#334155` / `#475569` / `#64748B`）配温和浅灰白底（`#F7F8FA`）与纯白卡片。
  - 保持零紫色与零原生弹窗（`alert`/`confirm`/`prompt`）红线。
- **Impact**: `src/styles/main.css`, `src/components/MarkdownWithMermaid.vue`, `src/components/MarkmapBlock.vue`, `src/components/EchartsBlock.vue`, `src/components/InteractiveStudyBlock.vue`, `.sdd/constitution.md`。

## DEC-004: 既有功能以「场景技能 + 右侧按需画布 / 轻量抽屉」无缝融合
- **Date**: 2026-12-16
- **Context**: 避免丢弃已验证的项目文档、Hermes 学习大纲、本地 FTS5 资料库、知识闪卡、简历与模拟面试能力，同时不让顶栏和侧栏臃肿。
- **Decision**:
  - 默认纯聊天时右侧画布完全收起，主对话区居中对称（`max-w-3xl`）。
  - 在项目对话中可一键展开右侧「项目画布」（内含文档树、阅读/编辑、Hermes 学习大纲与小结、AI 待确认文档变更卡与删除二次弹窗）。
  - 底部「资料库」「知识闪卡」「模拟面试 & 简历」「Skill & MCP（M2 预留入口）」作为左侧轻量工具区或 `/` 技能快捷入口进入，点击后平滑切换视图或右侧画布，不破坏主聊天简洁感。
- **Impact**: `src/App.vue`, `src/views/AssistantWorkspaceView.vue`, 既有 `ProjectsView` / `KnowledgeView` / `QuestionHubView` / `InterviewHubView` / `ResumeView`。

## DEC-005: 明确「内置核心」与「插件体系」边界
- **Date**: 2026-12-16
- **Context**: 用户明确要求平台支持插件机制，并划清核心内置能力与插件的边界：资料管理更名为「资料库」且为内置能力，可视化回答为内置能力，而模拟面试、简历均作为插件按需启用。
- **Decision**:
  - **内置核心（Built-in，始终可用）**：
    1. DeepSeek 风格个人助手主舞台（自由对话 + 项目文件夹多对话 + Hermes 持久化学习大纲与文档）。
    2. **可视化回答引擎**（Markmap 思维导图、ECharts、Mermaid 节点点击追问、代码高亮、`study_steps`/`study_quiz` 交互学习卡）。
    3. **资料库**（原「本地资料库 / 资料管理」统一更名为「资料库」，内置 FTS5 检索与 AI 导图提炼，支持对话内 `@资料库` 挂载）。
    4. **插件中心（Plugin Registry & 启停管理）**：统一 `PluginManifest` 协议（含 `id`、`name`、`description`、`enabled`、`slashCommands`、`navEntry`），持久化保存在本地并支持一键启停。
  - **官方插件（Plugins，可在插件中心按需开启/关闭）**：
    1. **简历中心（`resume-studio`）**：简历编辑、多版本管理与 AI 精修。
    2. **模拟面试（`mock-interview`）**：面试大厅、实时模拟面试室、复盘报告与求职管理。
    3. **知识巩固（`knowledge-review`）**：知识闪卡、间隔复习与 AI 专项演练。
  - **关闭即隐身**：插件关闭时自动从左侧边栏工具区与 `/` 技能面板隐藏，彻底保持主助手清爽无干扰；开启后即时生效无需重启。
- **Impact**: 新增 `src/utils/pluginStore.ts` 与插件管理抽屉/面板，`src/App.vue`, `src/views/AssistantWorkspaceView.vue`, `src/views/KnowledgeView.vue`。

## DEC-006: 内置多模式切换（聊天模式 / 学习模式 / 编码模式）
- **Date**: 2026-12-16
- **Context**: 用户希望平台原生支持多种工作模式：学习模式是其中之一，再增加编码模式与聊天模式。
- **Decision**:
  - 平台内置 3 大核心对话模式（`AssistantMode = 'chat' | 'study' | 'code'`），在主舞台顶部/输入框提供清爽分段切换器并本地持久化：
    1. **聊天模式（`chat`）**：类 DeepSeek 极简自由问答与头脑风暴，右侧画布默认收起，回答自然简洁，需要时自动配合内置可视化图表。
    2. **学习模式（`study`）**：可视化引导带学，自动注入项目 Hermes 学习大纲与阶段小结，默认引导输出 Markmap 导图、分步卡与随堂自测卡，右侧画布优先聚焦「学习大纲」。
    3. **编码模式（`code`）**：工程源码分析与架构研发，自动侧重代码目录检索、调用链分析、精准修改建议与规范代码实现（M1 复用只读代码沙箱与文档沉淀，M3 接入写文件 Diff 审批与终端执行），右侧画布优先聚焦「项目文档与代码上下文」。
  - 模式与插件正交解耦：模拟面试、简历中心、知识巩固通过插件中心独立启停，不再与「学习模式」互斥绑死；仍保留快捷键 `Ctrl/Cmd+Shift+H` 一键切换清爽学习/工作隐身展示。
- **Impact**: `src/utils/assistantStore.ts`, `src/views/AssistantWorkspaceView.vue`, `src/App.vue`。

## DEC-007: 锁定 M1 规格并采用推荐交互默认值
- **Date**: 2026-12-16
- **Context**: 用户委托助手完成整体功能规划与默认细节拍板。
- **Decision**:
  1. 模式切换器（`聊天` / `学习` / `编码`）置于**输入框左下角**轻量胶囊区（类 DeepSeek 风格），保持顶栏极致清爽。
  2. 官方插件（`resume-studio` 简历中心、`mock-interview` 模拟面试、`knowledge-review` 知识巩固）**默认禁用**，打开即为最纯净的个人助手；在「插件中心」一键启用/禁用即时生效。
  3. 锁定 M1 规格（`spec_approved: true`），进入技术方案与原子任务拆分（`sdd-plan`）。
- **Impact**: `.sdd/state.json`, `.sdd/deepseek-hermes-assistant-shell/plan.md`, `.sdd/deepseek-hermes-assistant-shell/tasks.md`。

## DEC-008: 保留项目分析能力并自动沉淀到内置「资料库」（按项目名称分目录组织）
- **Date**: 2026-12-16
- **Context**: 用户要求保留原先的项目分析功能，并将其作为平台的项目知识库，分析产出的文档自动沉淀到内置「资料库」中按项目名称组织的目录下。
- **Decision**:
  - 保留项目源码扫描与 AI 项目架构/业务分析能力（`scanLocalProject` / `aiScanProjectDirectory` / `analyzeProjectArchitecture`），在项目右侧画布及项目快捷操作中一键触发。
  - 新增后端命令 `sync_project_doc_to_knowledge(project_name, doc_title, content)`（及前端 `tauriApi.syncProjectDocToKnowledge`）：自动在内置「资料库」中创建/复用 `项目知识库/<项目名称>` 目录，写入或更新同名 `.md` 文档并实时构建 SQLite FTS5 切片索引。
  - 当项目分析完成生成文档（或用户在项目画布点击「同步到资料库」/确认保存项目分析文档）时，自动沉淀至 `资料库 -> 项目知识库/<项目名称>/<文档标题>.md`，实现「项目分析 → 项目文档 → 平台知识库 FTS5 检索」全自动闭环。
- **Impact**: `src-tauri/src/commands.rs`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`, `src/views/AssistantWorkspaceView.vue`, `src/views/ProjectsView.vue`。

## DEC-009: 标准 4 档权限模式与对话内 `/` 命令/技能调用适配
- **Date**: 2026-12-16
- **Context**: 用户要求支持业界常见权限模式供选择，并把对话中调用命令和技能（Slash Commands / Skills）完整适配好。
- **Decision**:
  1. **对齐 Claude Code / Codex / T3 Code 的标准 4 档权限模式（`PermissionMode = 'plan' | 'ask' | 'accept_edits' | 'bypass'`，默认 `ask`）**：
     - `plan`（只读规划 / Plan Mode）：仅阅读、分析与规划方案，禁止任何文档/文件写入或命令执行。
     - `ask`（逐项审批 / Default Ask，默认）：AI 提出的文档/文件变更进入「待确认审批卡」，用户点击确认才执行；删除操作强制二次确认弹窗。
     - `accept_edits`（自动同意编辑 / Accept Edits）：非破坏性文档与代码编辑自动执行并保留一键撤回批次；删除与外部命令仍需确认。
     - `bypass`（全自动放行 / Full Auto）：连续自动执行非高危操作并记录轨迹，仅保留敏感文件拦截与删除二次确认底线。
     - 在输入框底栏提供清晰的权限模式下拉选择器并本地持久化，M2/M3 的 MCP 工具与编码写文件/终端命令统一受此权限模式管控。
  2. **对话内 `/` 命令与技能完整适配**：
     - 输入框输入 `/`（或点击 `/` 按钮）弹出支持键盘上下键、模糊过滤与回车补全的命令/技能浮层。
     - 区分**动作型命令**（`/analyze` 项目源码分析并沉淀资料库、`/compact` 手动压缩历史省 Token、`/new` 新建对话）与**技能型指令**（`/code`、`/learn`、`/outline`、`/mindmap`、`/quiz`，及已启用插件的 `/resume`、`/interview`、`/review`），自动联动模式切换、上下文注入或插件跳转，并为 M2 的 `SKILL.md` 动态注入预留统一注册协议。
- **Impact**: `src/utils/assistantStore.ts`, `src/views/AssistantWorkspaceView.vue`, `src/utils/pluginStore.ts`。
