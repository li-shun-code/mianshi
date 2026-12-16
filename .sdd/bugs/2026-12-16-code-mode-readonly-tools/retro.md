# Bugfix Retrospective: 2026-12-16-code-mode-readonly-tools

## 1. Bug Summary
- **Bug ID**: `2026-12-16-code-mode-readonly-tools`
- **Issue**: 在项目对话的「编码（`code`）」模式下无法执行 `git pull` 等命令或修改代码（AI 仅持有只读工具）；同时所有模式均被强行注入流程图/选项引导提示词，模型采样参数未按模式与模型族差异化处理，且会话中途允许随意切换模式导致上下文与权限漂移。
- **Resolution**: 抽离并建立统一模块化 AI 内核 `src-tauri/src/ai_core/{mod,sampling,prompts,approval,workspace_tools}.rs` 由 `ai_engine.rs` 驱动，补齐 Hermes 风格写/执行工具与前端 `ToolApprovalCard.vue` 实时审批闭环，重构三层模式感知提示词与采样路由，并落地 Codex 桌面版风格的首轮模式锁定。

## 2. Root Cause & Escape Analysis
### Why It Happened (Root Cause Category)
- **架构边界缺失（Monolithic Prompt & Tool Coupling）**：早期的只读分析工具、学习模式视觉提示词与模型调用参数直接硬编码在 `commands.rs` 与 `ai_engine.rs` 中，新增「编码模式」时仅改了前端 UI 切换按钮，未打通前后端模式透传与工具权限门控。
- **默认值过度侵入（Over-Eager System Prompting）**：面向「学习模式」设计的 Mermaid/Markmap/ECharts 与选项引导规则被当作全局默认提示词注入，缺乏按 `assistant_mode` 隔离的装配层。
- **模型兼容与状态机缺口**：未对推理模型（如 `o1/o3/o4`、`gpt-5/6`、`deepseek-reasoner`/`r1`、`kimi-k2` 等）建立统一的 `OMIT_TEMPERATURE` 护栏；会话数据结构未定义 `lockedMode` 状态机约束。

### Why It Escaped Earlier
- 既有前端自动化测试仅校验了「3 种模式按钮存在」与「视觉学习提示词关键字存在」，未验证 `code` 模式下工具集是否真实暴露写/执行能力、也未断言 `code`/`chat` 模式禁止强制视觉输出。
- `ai_engine.rs` 与 `commands.rs` 体积膨胀后，跨文件契约（前端模式参数 -> IPC -> 后端工具 Schema -> 提示词/采样参数）缺少端到端契约回归测试。

### Blast Radius Check
- **前端调用面**：已检查 `AssistantWorkspaceView.vue` 的普通对话（`sendMessage`）与多引擎协同（`handleLaunchTeam`）两处入口，均已透传 `assistantMode` 与 `permissionMode`，且首轮锁模同时拦截底部胶囊点击与 `/code`、`/learn` 斜杠命令。
- **后端与 Web 桥接面**：已检查 `lib.rs`、`web_server.rs`、`commands.rs`、`ai_engine.rs`，`respond_tool_approval` 与模式参数已三端对齐；CLI 桥接（`claude_code` / `codex`）同步对齐权限。
- **视觉规范回归**：修复过程中 `ToolApprovalCard.vue` 一度误用 `bg-indigo-600`，被既有宪法测试 `AC-4` 立即捕获并修正为钢蓝 `#336699` / `#2a547d`。

## 3. Regression Coverage Added
- 新增 `tests/sdd-bugfix-code-mode-tools.test.mjs`（5 条核心契约回归）：
  1. **Pillar 1**：校验 `src-tauri/src/ai_core/{mod,sampling,prompts,approval,workspace_tools}.rs` 模块化内核结构与 `ai_engine.rs` 统一调度。
  2. **Pillar 2**：校验 `code` 模式写/执行工具按 `assistant_mode == "code" && permission_mode != "plan"` 条件开放、实时审批闭环、高危命令拦截、敏感文件保护、环境变量脱敏与循环熔断。
  3. **Pillar 3**：校验三层提示词隔离，禁止 `code`/`chat` 模式主动输出流程图与选项。
  4. **Pillar 4**：校验模式 × 模型族温度路由、不混传 `top_p` 及推理模型 `OMIT_TEMPERATURE` 保护。
  5. **Pillar 5**：校验 `lockedMode` 会话持久化、首轮锁模与中途切模拦截。
- 同步更新 `tests/sdd-guided-visual-learning.test.mjs`、`tests/sdd-agent-resilience-and-modes.test.mjs`、`tests/sdd-model-capabilities-and-office-suite.test.mjs`，全部非浏览器 Node 回归 **96/96 PASS**。
- 在 `src-tauri/src/ai_core/` 内新增 12 条 Rust 单元测试（待本机 `cargo test` 执行）。

## 4. Similar-Risk Checklist
后续新增 AI 模式、工具或模型适配时，必须逐项核对：
- [ ] 新增前端模式或权限开关时，是否同步透传至 `tauri.ts`、`web_server.rs`、`commands.rs` 与 `ai_core`？
- [ ] 新增系统提示词规则时，是否明确限定所属模式层级，避免污染 `code` / `chat` 模式输出？
- [ ] 新增具有副作用的工具（命令执行、写文件、删除、外部写操作）时，是否强制经过 `approval.rs` 实时审批门控与路径边界校验（仅限授权目录）？
- [ ] 接入新模型族时，是否在 `ai_core/sampling.rs` 核查 `temperature`/`top_p` 与推理模式兼容性？
- [ ] 新增前端组件时，是否遵守钢蓝 `#336699` 视觉宪法（零 `purple`/`indigo`/`violet` 类）？

## 5. Proposed Constitution Updates
> 状态：**Pending**（等待用户确认后方可写入 `.sdd/constitution.md`）

1. **【推荐】单一模块化 AI 内核与按模式隔离原则**
   - **规则内容**：所有 AI 能力（提示词装配、模型采样参数、工具 Schema 与执行、审批门控）必须统一经由 `src-tauri/src/ai_core/` 与 `ai_engine.rs` 驱动，禁止在业务命令或前端另建平行 AI 引擎；系统提示词与工具暴露必须按 `assistant_mode` 严格隔离，严禁将学习/可视化引导指令作为全局默认值注入 `code` 或 `chat` 模式。
   - **可验证方式**：所有新 AI 能力 PR 必须将提示词与采样逻辑落在 `ai_core/prompts.rs` 与 `ai_core/sampling.rs`，并在回归测试中验证模式隔离。
   - **状态**：`Pending`

2. **副作用工具强制门控与路径沙箱原则**
   - **规则内容**：凡涉及本地命令执行或文件写入的 Agent 工具，必须同时满足（a）仅在 `code` 模式且非 `plan` 权限下暴露，（b）经由 `ai_core/approval.rs` 实时审批闭环（允许一次 / 本会话同类放行 / 拒绝），（c）严格限定在授权 `code_dirs` 内（永不触碰 `docs_mirror_dir` 与敏感文件）并启用高危命令黑名单与循环熔断。
   - **可验证方式**：新增写/执行类工具必须在 `workspace_tools.rs` 挂载路径边界与审批守卫，并附带负例单元测试。
   - **状态**：`Pending`

3. **推理模型采样参数护栏原则**
   - **规则内容**：向模型下发采样参数时严禁同时发送 `temperature` 与 `top_p`；针对推理/受限模型族（如 `o1/o3/o4`、`gpt-5/6`、`deepseek-reasoner`/`r1`、`kimi-k2`/`thinking`、`claude-4-7`/`5`、`gemini-3/4`）或用户显式开启 `thinking_level` 时，必须统一走 `ai_core/sampling.rs` 的 `OMIT_TEMPERATURE` 路径省略温度参数。
   - **可验证方式**：`ai_core/sampling.rs` 单元测试与 Node 静态契约测试持续覆盖上述模型族。
   - **状态**：`Pending`
