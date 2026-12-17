# Decisions — `hermes-acp-embedded-react-cutover`

| ID | 决策项 | 最终结论 | 依据 |
|---|---|---|---|
| **DEC-001** | Agent 引擎选型 | 不再自研 Agent 内核，直接**离线内嵌开源 `NousResearch/hermes-agent`**（MIT，原生支持 Windows/macOS/Linux），将其便携 Python 3.11+ 与 `hermes-agent[acp]` 打包进 Tauri 资源目录 `src-tauri/resources/hermes-runtime/`，首启免联网安装；同时提供可复现打包脚本 `scripts/bundle-hermes-runtime.ps1`。 | 用户明确选择「离线打包内置」 |
| **DEC-002** | 通信协议与旧 `ai_engine.rs` 处置 | Rust 后端通过 **ACP（Agent Client Protocol，JSON-RPC 2.0 over stdio）** 启动并管理 `hermes acp` 进程（Windows 严格 `CREATE_NO_WINDOW`），**彻底删除旧 234KB `src-tauri/src/ai_engine.rs`**（零兼容层）。 | 用户明确选择「主走 hermes acp 并彻底替换旧 ai_engine.rs」 |
| **DEC-003** | 多会话并发隔离 | 坚持不变式 **1 个活跃会话 = 1 个独立 ACP 会话句柄（绑定独立 `cwd` / Worktree）**，由 Rust `HermesAcpManager` 托管生命周期，状态持久化至隔离 `HERMES_HOME/state.db`。切换会话、切换目录或刷新页面均不停止后台运行中的任务，仅显式点击「停止」才发 `session/cancel`。 | 用户反馈切换对话停止任务 |
| **DEC-004** | 权限审批与安全配置 | 全面接入 Hermes 原生权限与 ACP `session/request_permission` 回调，前端审批卡片支持 `allow_once` / `allow_session` / `allow_always` / `deny`；设置页支持配置 Hermes `approvals.mode`（`manual` / `smart` / `off`）、`max_iterations`（默认 90）与 `security.redact_secrets = true`。 | 用户反馈权限不合理与 32 轮上限 |
| **DEC-005** | 前端技术栈全面切换 | 放弃 Vue 3 + Element Plus，全面重构为 **React 19 + TypeScript 5.7 + Vite 6 + Tailwind CSS + shadcn/ui + Zustand**；沿用 Codex Light/Dark 与护眼中灰蓝主题（主色 `#336699`，无紫色、无浏览器原生弹窗）。 | 用户明确指定 React + Tailwind + shadcn/ui |
| **DEC-006** | 前端业务范围裁剪 | 保留核心 Agent 工作台（含 Codex Diff、行内评论、Worktree、Harness、项目文档、底部折叠终端 `Ctrl+J`/`⌘J`）、RAG 知识库、Skills/Memory/MCP 管理、AI 设置、SSH PTY、IM Bridge、内置浏览器抽屉；移除 12 个旧面试/刷题视图以及 `DesktopPet`、`OfficeStudioModal`。 | 用户多选确认 |
| **DEC-007** | 一期一步到位交付 | 同阶段交付：离线 Hermes 运行时打包脚本与 Rust `HermesAcpManager` 桥接层、旧 `ai_engine.rs` 清理、以及全新 React 19 + Tailwind + shadcn/ui + Zustand 核心前端。 | 用户多选确认 |
| **DEC-008** | Mermaid 图表原生渲染修复 | React 前端内置 `MarkdownRenderer` + `MermaidBlock`，流式块闭合后自动调用 `mermaid.render` 输出原生 SVG，联动 Light/Dark 主题，具备节点标签转义预处理、全屏放大/缩放/下载 SVG/切换源码能力，解析失败展示清晰错误提示而非空白块。 | 用户截图反馈「图表也看不了」 |
