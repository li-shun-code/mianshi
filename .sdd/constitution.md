# Project Constitution — `ls-agent` (Hermes-Embedded Desktop Platform)

> 生效日期：2026-12-17
> 状态：Pre-Launch（未上线阶段，**严禁保留任何历史 Vue / 旧 `ai_engine.rs` 兼容层或双轨状态**）

## 1. 核心架构与技术栈
- **Agent 核心引擎**：离线打包内置开源 `NousResearch/hermes-agent`（便携 Python 3.11+ 与 `hermes-agent[acp]` 打包进 Tauri 资源目录 `resources/hermes-runtime/`），通过 **ACP（Agent Client Protocol，JSON-RPC 2.0 over stdio）** 双向通信。彻底移除旧 234KB 自研 `src-tauri/src/ai_engine.rs`。
- **Rust 桌面内核（Tauri v2）**：负责 `HermesAcpManager` 进程生命周期管理、多会话并发隔离（1 活跃会话 = 1 独立 ACP 会话句柄 + 独立 `cwd`）、`session/request_permission` 审批桥接、Hermes 配置/Skills/Memory/MCP 读写、Git Worktree / Codex Diff 审查、本地 RAG 知识库、真实 PTY 终端与 SSH、`web_server.rs` 同步事件流。Windows 所有子进程必须设置 `CREATE_NO_WINDOW`。
- **前端技术栈**：**React 19 + TypeScript 5.7 + Vite 6 + Tailwind CSS + shadcn/ui + Zustand**。彻底移除 Vue 3、Element Plus 与 12 个旧面试/刷题视图。
- **视觉与交互规范**：支持 Codex Light / Dark 切换，护眼中灰蓝主色（`#336699`，浅色底 `#F7F8FA`/`#FFFFFF`），**严禁紫色系点缀**，**严禁浏览器原生 `alert`/`confirm`/`prompt`**；Markdown 内置原生 **Mermaid SVG 图表渲染器**（支持主题联动、缩放放大、导出 SVG 与错误/源码切换，杜绝空白图块）。

## 2. 安全与数据边界
- 所有 API Key / Token 仅存于隔离 `HERMES_HOME/.env` 或系统密钥存储，严禁写入日志、报错文本或 Git 仓库；默认开启 Hermes `security.redact_secrets = true`。
- 未经用户明确审批，高危终端命令与敏感路径写入必须通过 ACP `session/request_permission` 回调至前端卡片审批（`allow_once` / `allow_session` / `allow_always` / `deny`）。

## 3. 编译、测试与防敷衍门禁
- **Rust 门禁**：`cargo check --tests` 与 `cargo test --lib` 必须 100% 通过。
- **前端门禁**：`npx tsc --noEmit && npm run build` 必须 0 报错通过，且核心 Store / ACP 事件路由 / Mermaid 渲染器具备真实自动化测试。
- **离线可测性**：所有自动化测试不得依赖外部公网 LLM API；ACP 集成测试使用本地 Mock ACP JSON-RPC 进程验证完整握手、流式事件、多会话并发与权限回调。
- **零敷衍红线**：禁止空实现、`todo!()`、假数据占位、静默吞错或跳过测试。
