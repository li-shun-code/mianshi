# Specification — agent-workbench-pro-suite (交互式 Plan Mode、内置 SDD+TDD 工作流与主流 Agent 标配机制)

## 1. Goal
将 DevNote Studio 的工作台核心 Agent 能力对齐主流编码工作台（Claude Code / Codex Desktop / Cursor / Windsurf），并直接内置 **SDD+TDD 工程工作流**，在一轮内补齐 6 项高频高价值机制：
1. **交互式 Plan Mode 完整闭环（含澄清问答卡）**；
2. **内置 SDD+TDD 工程工作流（`.sdd/` 原生状态感知、宪章初始化、`/sdd` & `/bugfix` 模板与阶段推进）**；
3. **项目级规则文件智能注入（默认注入 `AGENTS.md` / `CLAUDE.md` / `.sdd/constitution.md`，`.cursorrules` 可选勾选）**；
4. **上下文窗口占用 & Token 实时计量与自动压缩提醒**；
5. **对话轮次级自动快照、一键回滚（Turn Rewind）与消息编辑重发（Fork）**；
6. **关键词联网搜索工具（`web_search`）与项目级 Post-Edit 生命周期 Hook**。

## 2. Non-Goals
- 不修改现有「聊天 (`chat`) / 工作 (`work`) / 学习 (`study`)」三模式首轮锁定体系，也不新增第 4 个顶层模式。
- 不接入付费第三方搜索引擎 Key（`web_search` 使用零 Key 公开网页检索接口，网络不可达时返回清晰错误提示而不阻塞主流程）。
- 不做跨设备云端 Token 计费账单系统（仅统计并展示当前会话与本轮上下文占用及 Token 消耗）。
- 不允许 Post-Edit Hook 绕过现有危险命令红线黑名单（必须经过 `is_hardline_blocked_command` 与工作区目录沙箱校验）。

## 3. Requirements

### 3.1 交互式 Plan Mode 闭环与澄清问答卡 (`DEC-001` ~ `DEC-003`)
1. **Plan 阶段结构化澄清问答卡**：
   - 在工作模式且权限为 `plan` 时，系统提示词指导 AI：遇到关键需求歧义时输出结构化 ```plan_questions JSON 块（包含问题标题、单选/多选类型、2~5 个选项与推荐项标记）。
   - 前端解析渲染为交互式澄清卡片，用户点选答案并可补充自由备注后，点击「提交澄清并生成计划」自动将结构化选择发送给 AI，禁止重复弹窗打扰。
2. **结构化可编辑执行计划卡片（Plan Card）**：
   - AI 在 `plan` 状态下输出结构化 ```execution_plan JSON 块（含 `planId`、`title`、`summary`、`steps: [{ id, title, detail, files?, status }]`）。
   - 前端将计划渲染为可交互卡片，用户可在批准前：勾选/取消勾选步骤、编辑步骤标题、新增步骤、删除步骤。
3. **双按钮批准并一键切换执行**：
   - 计划卡片底部提供两个明确动作按钮：
     - **「批准并自动改文件」（主按钮）**：自动将当前会话权限策略切为 `accept_edits`，锁定计划状态为 `approved`，并自动向 AI 发送已确认的步骤清单启动实施。
     - **「批准并逐步询问」（次按钮）**：自动将当前会话权限策略切为 `ask`，锁定计划状态为 `approved`，并启动实施。
4. **执行阶段自动进度追踪与断点续跑**：
   - 计划批准进入执行后，系统提示词要求 AI 每推进/完成一个步骤时输出 `<plan_progress id="step-id" status="in_progress|done|skipped" note="..." />`（支持单次多条）。
   - 前端解析这些标记并实时更新计划卡片内对应步骤状态与完成进度条，持久化保存在当前会话记录的 `activePlan` 字段中（切换会话自动还原）。
   - 当执行被中断或仍有未完成步骤时，卡片提供「继续未完成步骤」快捷按钮，一键汇总剩余 `pending`/`in_progress` 步骤续跑。

### 3.2 内置 SDD+TDD 工程工作流 (`DEC-005`)
1. **原生 `.sdd/` 状态读取与宪章初始化**：
   - Rust 后端提供 `read_project_sdd_state(project_dir)` 命令，读取绑定项目根目录的 `.sdd/state.json`、`.sdd/constitution.md` 以及当前活跃特性的 `tasks.md` 完成统计（completed / total），无 `.sdd/` 时返回干净的 `initialized: false` 状态。
   - 提供 `init_project_sdd_constitution(project_dir, content)` 命令（受限于授权源码目录与安全路径校验），允许用户在工作台一键为任意新项目初始化 `.sdd/constitution.md` 和初始 `.sdd/state.json`。
2. **内置工作流斜杠指令与提示词编排**：
   - 在对话工作台内置 `/sdd`（启动或推进 `Spec -> Plan -> TDD Red -> TDD Green -> Verify` 门禁流程）与 `/bugfix`（启动 `复现 -> 根因定位 -> 回归红测 -> 最小修复 -> 复盘` 流程）两条斜杠指令。
   - 当用户通过 `/sdd` 或工作台「SDD 推进」触发时，自动附带当前项目的 SDD 阶段门禁指令（例如 `SPEC` 阶段强引导先出澄清问答卡并锁定 `spec.md`，`PLAN` 阶段强引导输出结构化 `execution_plan` 并校验 `tasks.md`，`TDD` 阶段先红测再实现并输出 `<plan_progress>`）。
3. **工作台 SDD 状态胶囊与阶段面板**：
   - 绑定本地源码目录且处于工作模式时，顶栏展示紧凑的 **SDD 工作流胶囊**（未初始化显示 `SDD · 初始化`，已初始化显示如 `SDD · SPEC_REVIEW` 或 `SDD · TDD_GREEN 2/4`）。
   - 点击胶囊打开 SDD 工作流抽屉/弹窗：查看当前活跃特性、阶段进度条（Spec / Plan / Red / Green / Verify）、宪章预览，并提供一键「初始化宪章」「启动新特性（Spec）」「发起 Bugfix」「推进下一阶段」快捷动作。

### 3.3 项目级规则文件智能探测与注入 (`DEC-004`、`DEC-005`)
1. **后端按默认策略探测与读取**：
   - 当会话绑定了本地源码目录（`code_dirs`）时，Rust 后端检查首个有效源码根目录下的候选规则文件：
     - **默认启用注入**：`AGENTS.md`、`CLAUDE.md`、`.sdd/constitution.md`；
     - **可选兼容文件（默认不注入，由用户按需勾选）**：`.cursorrules`。
   - 读取非空文本文件（自动跳过敏感文件与二进制文件，单文件上限 6,000 字符、总注入上限 12,000 字符，超长截断并标注截断提示），仅将已启用的规则文件汇总注入 `build_workspace_system_prompt` 的 Tier 2 上下文。
2. **前端可视徽标与逐文件勾选开关**：
   - 提供只读 Tauri 命令 `read_project_rule_files(project_dir)` 返回检测到的所有规则文件列表（文件名、相对路径、字节数、默认启用标记、正文预览）。
   - 前端工作台顶栏在存在规则文件时展示轻量徽标（如 `规范 · 2`），点击弹出只读弹窗查看详情，并支持逐文件勾选/取消注入（例如按需开启 `.cursorrules` 或临时关闭某个规则文件）。

### 3.4 上下文窗口占用 & Token 实时计量与压缩提醒 (`DEC-004`)
1. **后端真实 `usage` 解析与平滑兼容**：
   - OpenAI API 流式请求默认携带 `stream_options: { "include_usage": true }`；若上游网关返回 HTTP 400/422 且报错涉及 `stream_options`，自动去掉该字段重试，确保零兼容性回归。
   - SSE 解析器提取最终 chunk 中的 `usage.prompt_tokens`、`usage.completion_tokens`、`usage.total_tokens`，并通过专用事件 `ai-stream-usage`（带 `{namespace}:{sessionId}` 命名空间隔离）回传前端。
2. **确定性估算兜底与窗口占比条**：
   - 对未返回 `usage` 的本地 CLI 或第三方接口，前端纯逻辑模块按中文/ASCII 混合 token 经验公式估算当前上下文 token 数，并与模型上下文上限映射表（DeepSeek 64k/128k、Claude 200k、GPT-4o/5 128k/200k、默认 128k）计算占用百分比。
   - 在输入区底部状态栏展示紧凑的上下文占用胶囊（如 `18.4k / 128k · 14%`，悬停展示输入/输出 Token 明细）。
   - 当占用率 `>= 80%` 时高亮提示并提供一键「压缩上下文」快捷操作（复用现有 `compact_project_chat`）。

### 3.5 对话轮次级自动快照、一键回滚与消息编辑重发 (`DEC-004`)
1. **轮次级自动 Checkpoint**：
   - 在工作模式且非 `plan` 权限发送消息前，若项目绑定了有效 Git 目录，前端静默调用 `git_create_checkpoint` 创建本轮快照，将返回的 `checkpointId` 绑定到该条用户消息记录上（非 Git 目录或无变更时静默跳过，绝不阻塞发消息）。
2. **一键回滚到此轮（Turn Rewind）**：
   - 历史用户消息悬停操作区新增「回滚到此轮」按钮。
   - 点击后通过 Element Plus 弹窗让用户明确选择：**「仅回滚对话到此轮之前」** 或 **「回滚对话 + 还原代码到本轮快照」**（仅当该消息绑定了 `checkpointId` 时可选代码还原）；确认后截断该条及之后的对话消息，并按选择调用 `git_restore_checkpoint` 还原工作区。
3. **消息编辑并重新发送（Fork / Edit & Resend）**：
   - 历史用户消息悬停操作区新增「编辑重发」按钮，允许用户就地修改该条提问内容，确认后截断其后的旧回复并立即以新内容重新发起请求。

### 3.6 关键词联网搜索工具 (`web_search`) 与 Post-Edit 生命周期 Hook (`DEC-004`)
1. **后端 `web_search` 只读工具**：
   - 在 `ai_engine.rs` 工具集中注册 `web_search`（参数：`query` 必填，`max_results` 可选默认 5、上限 10），面向所有启用了工具循环的会话开放（只读安全，无需审批）。
   - 通过 `reqwest` 请求公开零 Key 搜索接口（DuckDuckGo HTML/Lite 端点），解析返回结构化结果列表（`title`、`url`、`snippet`），内置 12 秒超时与文本清洗；网络受限或解析为空时返回可读错误提示。
2. **项目级 Post-Edit 生命周期 Hook**：
   - 项目配置支持设置 `postEditHookCommand`（字符串，默认空即关闭，例如 `npm run build` 或 `cargo check`）与 `postEditHookEnabled`（布尔，默认 `false`），可在工作台快捷配置。
   - 在 `StreamOptions` 中透传 `post_edit_hook: Option<String>`；每当 `patch_file` 或 `write_file` 成功写入源码后，若启用了 Hook：
     - 先通过 `is_hardline_blocked_command` 与工作区根目录沙箱校验；
     - 在授权工作区目录执行该 Hook 命令（超时 60 秒，Windows 隐藏控制台窗口，脱敏环境变量）；
     - 将 Hook 退出码与截断后的输出附带追加到 `patch_file` / `write_file` 的工具返回结果中，并在前端工具活动时间线展示 `hook: ...` 状态，使 AI 能立即看到编译/测试报错并自动修复。

## 4. Edge Cases & Constraints
- **宪章视觉约束**：护眼石板灰排版（`#0F172A` / `#1E293B` / `#475569`）、中性背景（`#F7F8FA` / `#FFFFFF`）与钢蓝主强调色（`#336699`）；严禁紫色强调色；严禁原生 `alert`/`confirm`/`prompt`。
- **宪章命名空间隔离**：Plan 状态、Token 用量事件、流式内容与取消信号全部严格绑定 `{namespace}:{sessionId}`，切换项目或会话绝不串台。
- **兼容性保护**：不支持 `stream_options` 的 OpenAI 兼容网关必须自动降级重试，不得导致普通对话失败；无 Git 仓库的项目不得因自动快照报错。
- **Hook 安全边界**：Post-Edit Hook 仅在 `allow_workspace_write == true` 时触发，强制经过 `is_hardline_blocked_command` 黑名单拦截与脱敏环境执行，且单次执行有 60 秒超时保护。
- **规则与 SDD 文件安全边界**：规则注入与 SDD 状态/宪章读写严格限定在已授权源码根目录内，绝不读取 `.env*` / `*.key` 等敏感文件，禁止 `..` 路径逃逸。

## 5. Acceptance Criteria
- **AC-1（Plan 澄清问答卡与结构化计划解析）**：纯逻辑解析器能准确解析 ```plan_questions、```execution_plan 与 `<plan_progress ... />` 标记，容错非标准/半截流式内容不崩溃；`PlanModeCard` 支持单选/多选提交澄清、编辑/增删/勾选计划步骤。
- **AC-2（Plan 双按钮批准与自动续跑）**：点击「批准并自动改文件」自动将权限切为 `accept_edits` 并触发续跑；点击「批准并逐步询问」切为 `ask` 并触发续跑；执行中 AI 输出的 `<plan_progress>` 实时更新步骤状态并持久化到会话历史，支持「继续未完成步骤」。
- **AC-3（内置 SDD+TDD 工作流）**：Rust 后端提供 `read_project_sdd_state` 与 `init_project_sdd_constitution` 命令；前端提供 `/sdd`、`/bugfix` 斜杠指令、顶栏 SDD 状态胶囊与工作流面板，支持一键初始化宪章、发起新特性/Bugfix 与按阶段推进。
- **AC-4（项目级规则文件智能注入）**：Rust 后端探测 `AGENTS.md`、`CLAUDE.md`、`.sdd/constitution.md`（默认注入）及 `.cursorrules`（默认不注入、可选开启），按长度上限安全注入 `build_workspace_system_prompt`；前端展示规则徽标并支持逐文件开关。
- **AC-5（Token 实时计量与压缩提醒）**：`OpenAiSseAccumulator` 正确解析 SSE `usage` 字段，兼容不支持 `stream_options` 的网关自动降级；前端准确计算真实/估算上下文占比并展示状态胶囊，达到 80% 阈值展示一键压缩提醒。
- **AC-6（轮次级自动快照、回滚与编辑重发）**：工作模式写权限下发送消息自动绑定 Turn Checkpoint（无 Git 时静默跳过）；支持「编辑重发」截断并重跑，支持「回滚到此轮」按选择仅回滚对话或同时调用 `git_restore_checkpoint` 还原代码。
- **AC-7（`web_search` 联网搜索工具）**：`ai_engine.rs` 注册并实现只读 `web_search` 工具，具备 HTML 结果解析、超时控制与空结果/网络异常降级提示，包含 Rust 单元测试覆盖解析逻辑。
- **AC-8（Post-Edit 生命周期 Hook）**：`StreamOptions` 与 `ai_engine.rs` 支持在 `patch_file` / `write_file` 成功后按配置执行 Post-Edit Hook，经过 `is_hardline_blocked_command` 拦截、目录沙箱与脱敏环境保护，并将结果附带返回给 AI；前端提供项目级 Hook 配置入口。
- **AC-9（构建、回归测试与宪章合规）**：新增后端/前端纯逻辑/UI 自动化测试全部通过；既有 110+ Node 回归测试无回归；`npm run build`（`vue-tsc --noEmit && vite build`）0 错误；0 紫色/原生弹窗/桩代码违规。
