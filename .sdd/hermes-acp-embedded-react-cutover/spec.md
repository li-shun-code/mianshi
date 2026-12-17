# Specification — `hermes-acp-embedded-react-cutover`

> 状态：LOCKED（用户已确认）
> 日期：2026-12-17
> 关联文档：`baseline.md`、`decisions.md`、`.sdd/constitution.md`

---

## 1. 目标与背景（Why）

将 `ls-agent` 彻底重构为 **「离线内嵌开源 `NousResearch/hermes-agent`（ACP 协议）+ Rust Tauri v2 桌面底座 + React 19 / Tailwind CSS / shadcn/ui / Zustand 核心工作台」**，一次性根除旧架构的四大核心痛点：
1. **切换对话中断任务**：多会话任务全权交由 Rust `HermesAcpManager` + 独立 `hermes acp` 进程/会话托管，前端仅订阅事件流。
2. **权限不合理与 32 轮硬编码上限**：彻底删除 234KB 自研 `src-tauri/src/ai_engine.rs`，全面复用 Hermes 原生 90+ 轮循环、上下文压缩、防死循环、自进化 Skills/Memory/MCP 与 `session/request_permission` 细粒度审批。
3. **开箱即用离线部署**：将便携 Python 3.11+ 与 `hermes-agent[acp]` 打包进 Tauri 资源目录，首启免联网配置环境。
4. **Vue 3 技术债与 Mermaid 图表空白缺陷**：全面切换 React 19 + Tailwind CSS + shadcn/ui + Zustand，裁掉 12 个旧非核心视图，并重写原生 Mermaid SVG 渲染与交互查看器。

---

## 2. 功能规格（What）

### R1. 离线内置 Hermes 运行时与环境隔离（DEC-001）
- 提供可复现打包脚本（`scripts/bundle-hermes-runtime.ps1` / `scripts/bundle-hermes-runtime.sh`），拉取便携 Python 3.11+ 并离线安装 `hermes-agent[acp]` 至 `src-tauri/resources/hermes-runtime/`，纳入 `tauri.conf.json` 的 `bundle.resources`。
- Rust 运行时定位器按优先级解析可执行入口：**内置 Tauri Resource 运行时 → 开发态本地 `.hermes-runtime` → 系统 PATH `hermes-acp`**；自动隔离 `HERMES_HOME` 至应用数据目录（不污染用户全局配置），并提供 `hermes_runtime_status` 健康诊断命令。
- Windows 平台所有子进程均使用 `CREATE_NO_WINDOW`，应用退出时优雅回收全部子进程避免僵尸进程。

### R2. Rust `HermesAcpManager` 双向 ACP 桥接与旧引擎退场（DEC-002 / DEC-003）
- 实现标准 **ACP（JSON-RPC 2.0 over newline-delimited stdio）** 客户端，严格遵守已验证的 Hermes ACP 协议细节：
  - `initialize` 必传 `protocolVersion: 1` 与客户端能力声明；
  - `session/new` 必传 `cwd` 与数组类型 `mcpServers: []`，且使用独立长超时（≥ 30s，避免插件加载慢调用误超时）；
  - 使用 Agent 返回的 `sessionId` 持久化映射至 `HERMES_HOME/state.db`，支持 `session/load` / `session/resume` / `session/list` / `session/cancel` / `session/set_mode`；
  - 正确消费 `session/prompt` 响应中的 `stopReason`（含 `end_turn`、`cancelled`、`max_tokens`、`refusal` 显式报错而非静默空回）；
  - 实时将 `session/update` 通知（`agent_message_chunk`、`agent_thought_chunk`、`tool_call`、`tool_call_update`、`plan`）封装为统一事件信封（`session_id` / `run_id` / `seq` / `payload`），同时推送给 Tauri Frontend 与 `web_server.rs` SSE/WS。
- **多会话并发隔离**：维护 `HashMap<SessionId, AcpSessionHandle>`，支持多会话并行运行；切换当前会话、切换项目目录或刷新前端视图绝不发送 `session/cancel`，仅用户显式点击「停止」才终止对应 `session_id`。
- **彻底清理旧自研引擎**：移除 `src-tauri/src/ai_engine.rs` 及仅为其服务的旧权限/循环代码，保留 Git Worktree / Codex Diff、Knowledge RAG、SSH PTY、Local Terminal PTY、Built-in Browser 与 `web_server.rs`。

### R3. 权限审批卡片与 Hermes 原生配置管理（DEC-004）
- 完整桥接 Hermes ACP 反向请求 `session/request_permission`：Rust 挂起对应 RPC 请求并将权限详情推送前端，用户在 React 审批卡片中选择 **`允许一次 (allow_once)` / `本会话允许 (allow_session)` / `始终允许 (allow_always)` / `拒绝 (deny)`** 后回写 JSON-RPC 响应。
- 提供 Rust 配置读写命令，安全管理 `HERMES_HOME/config.yaml` 与 `HERMES_HOME/.env`：
  - 模型与 Provider 切换（含 OpenAI 兼容端点、Anthropic、OpenRouter、本地模型等）；
  - 审批模式切换（`manual` / `smart` / `off`）、最大轮次 `max_iterations`（默认 90，可配 `32..300`）、密钥脱敏开关 `security.redact_secrets`（默认开启）；
  - Skills、Memory 与 MCP 服务器可视化查看与管理；
  - API Key 仅脱敏展示，严禁明文出现在日志或前端持久化缓存中。

### R4. React 19 + Tailwind CSS + shadcn/ui + Zustand 全量切换（DEC-005 / DEC-006 / DEC-007）
- 彻底卸载 `vue`、`element-plus`、`@vitejs/plugin-vue` 及 12 个旧视图与 `DesktopPet` / `OfficeStudioModal`。
- 基于 **React 19 + TypeScript 5.7 + Vite 6 + Tailwind CSS + shadcn/ui + Zustand** 重建核心应用骨架：
  - **多会话 AI 工作台（`WorkbenchPage`）**：左侧会话列表（带实时运行中呼吸灯/徽标与一键新建/切换/删除）、顶部项目/Worktree 与模型切换器、主对话流（思考过程折叠、工具调用卡片、权限审批卡片、停止/重试）、右侧可切换面板（Codex Diff 审查+行内评论、Harness/项目文档）、底部可折叠真实 PTY 终端（`Ctrl+J` / `⌘J`）。
  - **知识库（`KnowledgePage`）**：复用现有 Rust RAG 后端实现文档导入、索引管理与检索。
  - **扩展中心（`ExtensionsPage`）**：Skills / Memory / MCP 管理面板。
  - **AI 设置（`SettingsPage`）**：Hermes 运行时健康状态、Providers/API Key、权限模式、轮次上限、脱敏开关、Codex Light/Dark 主题切换。
  - **全局抽屉**：SSH 真实 PTY 抽屉、IM Bridge（联动 `hermes gateway` 配置与启停）、内置浏览器抽屉。
- 严格遵守视觉与交互红线：护眼中灰蓝主色 `#336699`，浅色底 `#F7F8FA`/`#FFFFFF`，**严禁紫色系**，**严禁浏览器原生 `alert`/`confirm`/`prompt`**（全部使用 shadcn `Dialog` / `AlertDialog` / `Toast`）。

### R5. 原生 Markdown + Mermaid SVG 图表渲染与查看器（DEC-008）
- `MarkdownRenderer` 集成代码高亮（带一键复制与语言标签）、GFM 表格、数学公式与专属 `MermaidBlock` 组件。
- `MermaidBlock` 行为规格：
  - 流式输出期间平滑显示轻量占位状态，代码块闭合或流式稳定后自动调用 `mermaid.render` 渲染高清 SVG；
  - 自动对常见模型输出的未引号括号/冒号节点标签做安全预处理，降低语法报错率；
  - 实时跟随 Codex Light / Dark 主题重绘，保证文字与连线高对比度可读；
  - 每张图表提供工具栏：**放大全屏查看（支持滚轮缩放与拖拽平移）、复制 Mermaid 源码、导出 SVG、切换「预览 / 源码」视图**；
  - 遇到真实语法错误时，展示具体错误原因与可一键复制的源码，**绝不渲染空白块或失效折叠条**。

---

## 3. 验收标准（Acceptance Criteria）

- **AC-1（离线内嵌与健康启动）**：存在可执行的 `scripts/bundle-hermes-runtime.ps1` 及 `tauri.conf.json` 资源打包声明；Rust 运行时定位器可识别内置/开发态 `hermes-acp` 并完成 `initialize(protocolVersion=1)` 握手；退出应用无残留子进程。
- **AC-2（多会话真并发隔离）**：通过自动化测试（Mock ACP 进程）与真实桌面交互验证：同时启动 2 个及以上长任务会话并来回切换对话/目录，所有后台会话均持续运行至完成，流式内容与工具记录精准归属对应 `session_id`，互不串线、互不中断。
- **AC-3（ACP 双向权限审批与 Hermes 配置）**：触发 `session/request_permission` 时前端弹出非阻塞审批卡片，点击 `allow_once` / `allow_session` / `allow_always` / `deny` 后 ACP 进程收到准确响应并继续或拒绝执行；设置页修改 `max_iterations`（默认 90）、`approvals.mode`、`security.redact_secrets` 可正确读写 `HERMES_HOME/config.yaml`。
- **AC-4（旧引擎与旧前端彻底清理）**：`src-tauri/src/ai_engine.rs` 已删除；`package.json` 不再包含 `vue` / `element-plus`；12 个旧面试视图及 `DesktopPet` / `OfficeStudioModal` 已移除，保留的 3 个核心视图 + 7 项全局能力全部迁移至 React 19 + Tailwind CSS + shadcn/ui + Zustand 且无紫色/无原生弹窗。
- **AC-5（Mermaid 图表 100% 可视与交互）**：在包含 5 张以上 Mermaid 流程图/时序图的单条回复中，所有图表均渲染为可见 SVG，支持 Light/Dark 切换、弹窗缩放查看、源码切换与导出 SVG；畸形 Mermaid 语法展示明确错误卡片+源码而不出现空白。
- **AC-6（全量编译与自动化门禁）**：`cargo check --tests`、`cargo test --lib`、`npx tsc --noEmit && npm run build`、前端核心测试（`runtimeSessionStore` 并发路由 + `MermaidBlock` 渲染）及防敷衍检查全部通过。
