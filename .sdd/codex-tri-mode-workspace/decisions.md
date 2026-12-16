# Decisions — codex-tri-mode-workspace

## DEC-001: Codex 风格首轮消息锁定会话模式
- **Date**: 2026-12-16
- **Context**: 需要确定聊天 / 工作 / 学习三种模式是在会话全程可随时切换，还是按 Codex Desktop 习惯在首次发消息后锁定。
- **Decision**: 新建对话时可在 **聊天 / 工作 / 学习** 之间自由选择；发送首条用户消息后立即锁定该会话的模式并持久化到会话记录（`lockedMode`），会话中途不可切换（顶部显示模式标签与锁定状态），如需切换模式则新建对话。
- **Rejected Alternatives**: 会话全程随时自由切换模式（易导致系统提示词、工具集与对话上下文风格互相冲突）。
- **Impact**: `src/utils/resumeChatHistory.ts`、`src/utils/assistantStore.ts`、`src/views/AssistantWorkspaceView.vue` 及对应回归测试。

## DEC-002: 三模式全链路差异化效果（后端工具/提示词/采样 + 前端界面/交互）
- **Date**: 2026-12-16
- **Context**: 用户明确要求「不同模式效果要不一样的」，需确定差异化的深度与边界。
- **Decision**: 实施前后端全链路差异化：
  - **聊天模式（`chat`）**：纯问答与方案讨论；后端禁用写入文件与执行命令工具，禁止无端输出流程图/菜单选项，采用自然流畅的对话采样温度；前端隐藏权限档位选择器与 Git Diff 入口，提供清爽对话空状态与问答快捷卡片。
  - **工作模式（`work`，兼容旧值 `code`）**：完整 Codex 风格研发代理；后端开放完整源码读写与命令执行工具（受四档权限与实时审批卡片保护），采用低温度精确工程采样，要求最小改动、简洁直接、不主动画图；前端展示四档权限选择器、源码目录与 Git Diff 入口、实时工具审批卡片与工程任务引导卡。
  - **学习模式（`study`）**：渐进式引导教学体验；后端严格限制源码为只读（允许读代码讲解，绝不篡改本地源码），注入渐进式苏格拉底教学提示词并按需鼓励使用 `markmap` / `mermaid` / `study_steps` / `study_quiz` 可视化互动块与 `<learning_outline>` / `<learning_summary>` 进度沉淀；前端隐藏写入权限档位，展示专属学习进度条/大纲状态区、学习快捷动作（生成大纲 / 思维导图 / 随堂自测）与学习主题引导卡。
- **Rejected Alternatives**: 仅改提示词与工具开关的轻量差异化（用户体感区分度不足）。
- **Impact**: `src-tauri/src/ai_core/prompts.rs`、`src-tauri/src/ai_core/sampling.rs`、`src-tauri/src/commands.rs`、`src/utils/assistantStore.ts`、`src/views/AssistantWorkspaceView.vue`。

## DEC-003: 按场景自动设定新建对话默认模式
- **Date**: 2026-12-16
- **Context**: 需要在自由对话与项目对话两种场景下提供最符合直觉的默认模式。
- **Decision**: 项目内新建对话默认进入 **工作模式**，自由对话区新建对话默认进入 **聊天模式**；在发送首条消息前用户均可一键切换至任意其他模式（包括 **学习模式**）。
- **Rejected Alternatives**: 全局固定单一默认模式或全局记忆上次模式（易导致从自由闲聊切回项目开发时误停留在聊天模式）。
- **Impact**: `src/views/AssistantWorkspaceView.vue`、`src/utils/assistantStore.ts`。

## DEC-004: 需求规格锁定批准
- **Date**: 2026-12-16
- **Context**: 用户审阅 `spec.md` 后明确确认（「确认，干活吧」）。
- **Decision**: 锁定 `codex-tri-mode-workspace` 需求规格（`AC-1` ~ `AC-6`），进入技术设计（`sdd-plan`）与后续 TDD 实现。
- **Rejected Alternatives**: 无。
- **Impact**: 解锁 `PLAN_DRAFTING` 阶段。

## DEC-005: 技术计划与任务拆解批准
- **Date**: 2026-12-16
- **Context**: 用户审阅 `plan.md`、`tasks.md` 及学习模式说明后明确确认（「可以」）。
- **Decision**: 锁定 `codex-tri-mode-workspace` 技术方案，进入 Wave 1 (`T-001`, `T-002`) 的 `tdd-red` 阶段。
- **Rejected Alternatives**: 无。
- **Impact**: 解锁 `TDD_RED` 阶段。
