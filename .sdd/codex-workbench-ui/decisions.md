# Decisions Log — codex-workbench-ui

## DEC-001: 全应用 Codex 桌面端统一重塑范围
- **Date**: 2026-12-17
- **Context**: 确定参考 OpenAI Codex 桌面端进行页面功能与视觉效果改造的覆盖边界。
- **Decision**: 全应用统一重塑 — 主工作区（左侧边栏、中央对话与悬浮输入框、右侧分屏工作台）、资料库（KnowledgeView）、设置中心（SettingsModal / AiSettingsView）全部按 Codex 桌面端设计语言统一重构，同时 100% 保留所有已有功能（0 静默删减）。
- **Rejected Alternatives**: 仅改造主工作区；仅视觉排版精修。
- **Impact**: `src/App.vue`, `src/views/AssistantWorkspaceView.vue`, `src/components/workspace/*`, `src/views/KnowledgeView.vue`, `src/components/SettingsModal.vue`, `src/views/AiSettingsView.vue`, `src/styles/main.css` 及相关组件。

## DEC-002: Codex 核心工作台三件套优先落地
- **Date**: 2026-12-17
- **Context**: 明确本次改造中需要重点落地的 Codex 桌面端交互能力。
- **Decision**: 完整落地 Codex 工作台三件套：
  1. 右侧常驻可折叠分屏 **Review Diff**（文件变更树 + 语法高亮 Diff + **行内评论 Inline Comment 直接发回 AI 按行修改** + Stage/Revert）；
  2. 集成终端与一键 **Action 快捷按钮**（支持 `⌘J` / `Ctrl+J` 呼出与收起，并与现有后台进程/项目检查联动）；
  3. 线程级 **Local / Worktree 执行环境切换**、侧边栏多线程运行态徽章与 **线程 Fork / 置顶（Pin）**。
- **Rejected Alternatives**: 仅做代码审查与对话体验；仅做多任务与终端。
- **Impact**: 前端工作台三栏分屏、Diff 行内评论、集成终端、线程管理与后端 Git/Worktree/Command 命令。

## DEC-003: Codex 极简质感 + 护眼宪章双主题体系
- **Date**: 2026-12-17
- **Context**: 确定参考 Codex 桌面端视觉风格时的配色与明暗主题策略。
- **Decision**: 采用 Codex 极简清爽留白、细腻 1px 分隔线、高信噪比排版层级，同时严格遵循 `.sdd/constitution.md` 护眼规范（浅色默认 `#F7F8FA` / `#FFFFFF` + Slate 字体 `#0F172A` / `#475569` + 低饱和钢蓝 `#336699` 主强调色，零紫色、零原生弹窗），并支持 **浅色 / 深色（Codex Dark Slate）双主题一键切换**。
- **Rejected Alternatives**: 原版纯黑主色（需修改宪章）；仅做浅色模式。
- **Impact**: 全局 CSS Design Tokens（`src/styles/main.css`）、`src/utils/themeStore.ts` 与全应用明暗适配。

## DEC-004: 规范审批通过（Spec Lock）
- **Date**: 2026-12-17
- **Context**: 用户评审 `.sdd/codex-workbench-ui/spec.md` 与 `baseline.md`。
- **Decision**: 批准 `codex-workbench-ui` 规范（`AC-1` ~ `AC-8`），锁定 Spec 并进入 `sdd-plan` 技术设计与任务拆解阶段。
- **Rejected Alternatives**: 无。
- **Impact**: 解锁 `PLAN_DRAFTING`，允许编写 `plan.md` 与 `tasks.md`。

## DEC-005: 计划审批通过（Plan Lock）
- **Date**: 2026-12-17
- **Context**: 用户评审 `.sdd/codex-workbench-ui/plan.md` 与 `tasks.md`（Wave 1-3，共 8 项任务）。
- **Decision**: 批准技术方案与三波次任务拆解，锁定 Plan 并立即从 Wave 1 进入 `TDD_RED`。
- **Rejected Alternatives**: 无。
- **Impact**: 解锁 `TDD_RED` -> `TDD_GREEN` -> `VERIFY_DONE` 全流程执行。
