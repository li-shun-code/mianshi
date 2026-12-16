# Decisions Log — daily-weekly-report

## DEC-001: 独立内置一级入口定位
- **Date**: 2026-12-16
- **Context**: 需要确定「日报/周报」在 DevNote Studio 桌面端中的产品入口形态（一级内置导航 vs 插件中心 vs 工具箱弹窗）。
- **Decision**: 作为独立内置一级入口「日报/周报」，在左侧边栏与「资料库」并列展示，同时支持全局快捷命令面板 (`Cmd/Ctrl + K`) 与对话输入区 `/report` 斜杠指令直达。
- **Rejected Alternatives**: 作为「插件中心」默认关闭的可选插件；仅收纳在左下角「工具箱与扩展」菜单中的轻量弹窗。
- **Impact**: `src/App.vue`、`src/components/CommandPaletteModal.vue`、`src/utils/assistantStore.ts`、`src/views/WorkReportView.vue`。

## DEC-002: 多源自动采集与周报汇总日报
- **Date**: 2026-12-16
- **Context**: 需要明确日报与周报生成时的真实素材来源，避免 AI 凭空编造工作内容。
- **Decision**: 支持自动采集三类素材并由用户按需勾选组合：（1）所选本地项目的 Git 提交记录（按时间范围与可选作者过滤，含提交说明与变更统计）；（2）DevNote Studio 同期项目对话与自由对话的会话摘要；（3）用户手动补充的零散要点（会议、评审、阻塞项、明日/下周计划）。此外，生成周报时支持一键汇总本周已保存的日报作为高置信度输入。
- **Rejected Alternatives**: 仅扫描 Git 提交记录；仅手动输入要点润色。
- **Impact**: `src-tauri/src/commands.rs`（新增只读 Git 提交聚合命令）、`src/utils/workReportStore.ts`、`src/views/WorkReportView.vue`。

## DEC-003: 完整本地归档与全渠道分发闭环
- **Date**: 2026-12-16
- **Context**: 需要明确日报/周报生成后的沉淀与外发能力范围。
- **Decision**: 实现完整闭环：（1）本地持久化历史归档（支持编辑、按类型/日期检索、删除）；（2）一键复制 Markdown 与导出本地 `.md` 文件；（3）一键沉淀到内置「资料库」（复用 `sync_project_doc_to_knowledge`）；（4）一键推送到企业微信 / QQ（复用现有 IM 桥接配置与 `im_send_message`）。
- **Rejected Alternatives**: 不接微信/QQ 推送；仅预览复制不做归档与沉淀。
- **Impact**: `src/utils/workReportStore.ts`、`src/views/WorkReportView.vue`、`src/api/tauri.ts`。

## DEC-004: 支持 AI 主动写日报/周报并开放专用 Agent 工具集
- **Date**: 2026-12-16
- **Context**: 用户补充要求「还支持 AI 主动写周报，提供必要的工具」，让 AI 既能在对话中自主采集证据并落库保存报告，也能在合适时机主动提醒/一键代写。
- **Decision**:
  1. 在 Rust 侧 SQLite (`db.rs`) 建立统一 `work_reports` 持久化表（前端保留 `localStorage` 降级兼容），使前端工作台与 Rust AI Agent 共享同一份数据源。
  2. 在 `ai_core` / `ai_engine.rs` 中向 AI 开放 3 个专用报告工具：`collect_git_activity`（按日期/作者采集多目录 Git 提交与统计）、`list_work_reports`（按类型与日期范围读取历史日报/周报）和 `save_work_report`（将 AI 撰写的日报/周报直接归档保存并通知前端刷新）。
  3. 同步在系统提示词中告知 AI 具备日报/周报工具能力，用户在任意对话里说「帮我写今日日报 / 本周周报」即可自主调用工具完成采集、撰写与归档。
  4. 增加轻量非打扰式「主动撰写提醒」：支持可开关的提醒策略（默认工作日 17:30 后未写当日日报、周五 16:00 后未写本周周报），在侧边栏徽标与日报/周报页顶部展示一键「让 AI 主动帮我写」提示条；所有外发微信/QQ 仍严格由用户手动确认，绝不静默发送。
- **Rejected Alternatives**: 仅在前端拼 prompt 而不向 AI 暴露真实工具；后台静默自动推送到群聊。
- **Impact**: `src-tauri/src/db.rs`、`src-tauri/src/ai_engine.rs`、`src-tauri/src/ai_core/prompts.rs`、`src-tauri/src/commands.rs`、`src/utils/workReportStore.ts`、`src/views/WorkReportView.vue`、`src/App.vue`。
