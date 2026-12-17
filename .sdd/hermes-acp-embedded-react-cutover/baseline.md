# Legacy Baseline — `hermes-acp-embedded-react-cutover`

> 生成日期：2026-12-17
> 适用范围：`ls-agent`（`E:\code\project\mianshi`）离线内嵌开源 `NousResearch/hermes-agent`（ACP 协议）+ 彻底替换旧 234KB `ai_engine.rs` + React 19 / Tailwind CSS / shadcn/ui / Zustand 前端全量切换。

---

## 1. 现有前端视图清点（`src/views/` 共 15 个 Vue 视图）

| # | 旧视图文件 | Phase 1 处置 | 新模块归属 / 依据 |
|---|---|---|---|
| 1 | `AssistantWorkspaceView.vue` | **KEEP（React 重写）** | `src/features/workbench/`（多会话工作台、流式对话+Mermaid、Codex Diff 审查+行内评论、Worktree、Harness、项目文档、底部折叠终端） |
| 2 | `KnowledgeView.vue` | **KEEP（React 重写）** | `src/features/knowledge/KnowledgePage.tsx`（RAG 文档导入与检索） |
| 3 | `AiSettingsView.vue` | **KEEP（React 重写）** | `src/features/settings/SettingsPage.tsx`（Hermes Providers/模型、权限模式、轮次/脱敏、Skills/Memory/MCP、主题） |
| 4–15 | `Interview`, `Interviewers`, `InterviewHub`, `History`, `Resume`, `Practice`, `Quiz`, `Jobs`, `Today`, `Hall`, `Library`, `QuestionHub`（12 个旧视图） | **DROP** | DEC-006：聚焦核心 Agent 平台 |

**全局组件/抽屉清点**：
- **KEEP（React 重写）**：Memory/Skills/MCP 管理器、SSH 真实 PTY 抽屉、IM Bridge（对接 `hermes gateway`）、内置浏览器抽屉、模型切换器、底部折叠终端（`Ctrl+J`/`⌘J`）、**全新原生 Markdown + Mermaid SVG 图表渲染器**。
- **DROP**：`DesktopPet`、`OfficeStudioModal`。

---

## 2. 现有后端核心清点（`src-tauri/src/`）

| # | 现有模块 | 处置 | 说明 |
|---|---|---|---|
| 1 | `src-tauri/src/ai_engine.rs`（234KB 自研工具循环、硬编码 `MAX_AGENT_ROUNDS = 32`） | **DROP（彻底替换）** | DEC-002：由内嵌 `hermes-agent`（`hermes acp`）与 Rust `src-tauri/src/hermes_bridge/` 彻底替代 |
| 2 | `src-tauri/src/ai_core/approval.rs`（粗粒度按工具名一刀切，导致学习模式无法统计代码量） | **DROP（彻底替换）** | 由 Hermes 原生 `approvals.mode`（`manual`/`smart`/`off`）+ ACP `session/request_permission`（`allow_once`/`allow_session`/`allow_always`/`deny`）接管 |
| 3 | `src-tauri/src/commands/git_workspace.rs`（Git Diff、Worktree、Harness） | **KEEP** | 保留并对接 React Codex Diff 审查面板 |
| 4 | `src-tauri/src/commands/`（Knowledge RAG、SSH PTY、本地终端 PTY、Browser、IM Bridge） | **KEEP** | 保留并统一响应协议，IM Bridge 可选联动 `hermes gateway` |
| 5 | `src-tauri/src/web_server.rs` | **KEEP（升级）** | 复用 `HermesAcpManager` 统一事件流，保证 Desktop 与 Web 端同源 |

---

## 3. 已定位用户痛点与根因映射

| 痛点 | 旧实现根因 | 内嵌 Hermes ACP + React 解决路径 |
|---|---|---|
| 切换对话导致运行中任务停止 | 旧 `AssistantWorkspaceView.vue:794,842,1879` 单会话 `sending` 状态且切换即调 `stopStreaming()` | Rust `HermesAcpManager` 按 `session_id` 维护独立 ACP 会话与事件通道；React `runtimeSessionStore` 按 `session_id` 订阅，切换零中断 |
| 学习模式无法统计代码量 | 旧权限层直接禁掉整个 shell 工具 | 交由 Hermes 内置权限策略与只读/危险命令分级 + ACP `session/request_permission` 细粒度审批 |
| 硬编码 32 轮工具上限 | `ai_engine.rs:2308` 写死 `const MAX_AGENT_ROUNDS = 32` | Hermes 原生默认 90 轮且可在 `~/.hermes/config.yaml` 自由配置，自带上下文压缩与防死循环 |
| Mermaid 图表全部空白（`图表未预览 · 查看源码`） | 旧 Vue Markdown/Mermaid 渲染管线失效/静默吞错 | React `MarkdownRenderer` + `MermaidBlock` 原生渲染 SVG，支持主题联动、特殊字符预处理、放大/缩放/导出 SVG 及清晰错误+源码切换 |
