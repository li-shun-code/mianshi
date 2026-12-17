# Technical Design Plan — `hermes-acp-embedded-react-cutover`

> 日期：2026-12-17
> 对应规格：`.sdd/hermes-acp-embedded-react-cutover/spec.md`（LOCKED）
> 遵循宪章：`.sdd/constitution.md`（Pre-Launch 零历史兼容包袱）

---

## 1. 整体架构与数据流

```text
React 19 + Tailwind CSS + shadcn/ui + Zustand (Desktop Tauri / Web Browser)
  ├── runtimeSessionStore (按 session_id 路由事件、并发运行态、审批队列)
  ├── MarkdownRenderer + MermaidBlock (原生 SVG 渲染、主题联动、全屏缩放、源码切换)
  └── Core Views: WorkbenchPage | KnowledgePage | ExtensionsPage | SettingsPage
      + Drawers: SshDrawer | ImBridgeDrawer | BrowserDrawer | TerminalDock (Ctrl+J)
                           │ Tauri IPC / Events  &  web_server.rs HTTP/SSE
                           ▼
Rust Tauri v2 Kernel (src-tauri/src/)
  ├── hermes_bridge/
  │     ├── runtime.rs       (定位内置 resources/hermes-runtime -> 开发态 .hermes-runtime -> PATH，隔离 HERMES_HOME)
  │     ├── protocol.rs      (ACP JSON-RPC 2.0 帧编解码: initialize / session/* / request_permission / update)
  │     ├── manager.rs       (HermesAcpManager: HashMap<SessionId, AcpSessionHandle>, 并发托管、超时、优雅回收)
  │     └── config.rs        (安全读写 HERMES_HOME/config.yaml & .env、API Key 脱敏、Skills/Memory/MCP 读取)
  ├── process_util.rs        (抽离自旧 ai_engine 的 resolve_executable / wait_cancelled，Windows CREATE_NO_WINDOW)
  ├── commands/
  │     ├── hermes_chat.rs   (暴露 hermes_* IPC 命令给前端与 web_server.rs)
  │     ├── git_workspace.rs & git_review.rs (保留：Codex Diff / 行内评论 / Worktree / Harness)
  │     ├── knowledge.rs     (保留：本地 RAG 知识库)
  │     ├── ssh.rs / browser_im.rs / project_check.rs / system_web.rs (保留并清理旧引用)
  └── [DELETED] ai_engine.rs, commands/interview.rs, commands/interviewers.rs, commands/resume.rs
                           │ stdio (newline-delimited JSON-RPC 2.0, CREATE_NO_WINDOW)
                           ▼
Embedded Open-Source NousResearch/hermes-agent (src-tauri/resources/hermes-runtime/)
  └── Portable Python 3.11+ + hermes-agent[acp] (`hermes-acp`)
      ├── 原生 90+ 轮循环 + 上下文压缩 + 防死循环
      ├── 原生 Skills / Memory / MCP / Subagents
      └── 原生安全与权限审批回调 (`session/request_permission`)
```

---

## 2. 目标文件与模块清单

### 2.1 离线运行时打包脚本与 Tauri 资源配置
- 新增 `scripts/bundle-hermes-runtime.ps1`（Windows 便携 Python 3.11+ 与 `hermes-agent[acp]` 打包脚本，输出至 `src-tauri/resources/hermes-runtime/`）
- 新增 `scripts/bundle-hermes-runtime.sh`（macOS / Linux 对等脚本）
- 更新 `src-tauri/tauri.conf.json`：在 `bundle` 中声明 `resources` 纳入 `resources/hermes-runtime`（兼容空占位 README，开发期不阻塞构建）

### 2.2 Rust 后端核心模块（`src-tauri/src/`）
- 新增 `src-tauri/src/process_util.rs`：`resolve_executable`、`wait_cancelled`、`apply_no_window`（Windows `CREATE_NO_WINDOW` 统一封装）
- 新增 `src-tauri/src/hermes_bridge/mod.rs`
- 新增 `src-tauri/src/hermes_bridge/runtime.rs`：`HermesRuntimeLocator`、`HermesRuntimeStatus`、`resolve_hermes_home()`
- 新增 `src-tauri/src/hermes_bridge/protocol.rs`：ACP JSON-RPC 2.0 请求/响应/通知/反向权限请求结构体与严格校验（`protocolVersion: 1`、`mcpServers: []`、`stopReason` 枚举）
- 新增 `src-tauri/src/hermes_bridge/manager.rs`：`HermesAcpManager`（并发多会话表、独立 `cwd`、`session/new` ≥ 30s 超时、反向 `session/request_permission` 挂起与回调、统一 `HermesEventEnvelope` 广播、`shutdown_all()` 进程回收）
- 新增 `src-tauri/src/hermes_bridge/config.rs`：`HERMES_HOME/config.yaml` 与 `.env` 读写、API Key 脱敏掩码、Skills / Memory / MCP 列表查询
- 新增 `src-tauri/src/commands/hermes_chat.rs`：Tauri IPC 命令入口（`hermes_runtime_status`、`hermes_session_create`、`hermes_session_send`、`hermes_session_cancel`、`hermes_session_list`、`hermes_session_close`、`hermes_permission_respond`、`hermes_config_get`、`hermes_config_save`、`hermes_extensions_list`）
- 修改 `src-tauri/src/lib.rs`、`src-tauri/src/commands.rs`、`src-tauri/src/web_server.rs`、`src-tauri/src/commands/providers.rs`、`src-tauri/src/commands/ssh.rs`、`src-tauri/src/commands/browser_im.rs`、`src-tauri/src/commands/project_check.rs`、`src-tauri/src/ai_core/mcp_pool.rs`、`src-tauri/src/ai_core/runner.rs`：迁移工具函数至 `process_util`，注册 `HermesAcpManager` 与 `hermes_*` 命令，移除旧面试/简历/自研 `ai_engine.rs` 命令
- 删除 `src-tauri/src/ai_engine.rs`、`src-tauri/src/commands/interview.rs`、`src-tauri/src/commands/interviewers.rs`、`src-tauri/src/commands/resume.rs`

### 2.3 React 19 + Tailwind CSS + shadcn/ui + Zustand 前端（`src/`）
- 更新 `package.json`、`vite.config.ts`、`tsconfig.json`、`index.html`、`tailwind.config.js`、`src/index.css`：移除 `vue` / `element-plus` / `@vitejs/plugin-vue` / `vue-tsc`，接入 `react` 19、`react-dom` 19、`@vitejs/plugin-react`、`zustand`、`lucide-react`、`clsx`、`tailwind-merge`、`class-variance-authority`、`@radix-ui/react-*`（shadcn/ui 基础原语）、`vitest` + `@testing-library/react`
- 新增 `src/lib/utils.ts`、`src/lib/ipc.ts`（统一 Tauri IPC / Web HTTP+SSE 客户端适配层）
- 新增 `src/components/ui/`（shadcn/ui 组件：`button.tsx`、`card.tsx`、`dialog.tsx`、`alert-dialog.tsx`、`badge.tsx`、`input.tsx`、`textarea.tsx`、`select.tsx`、`switch.tsx`、`tabs.tsx`、`scroll-area.tsx`、`separator.tsx`、`toast.tsx`）
- 新增 `src/stores/runtimeSessionStore.ts`（Zustand 多会话并发状态机：按 `session_id` 独立维护消息流、思考过程、工具卡片、待审批权限、运行状态；切换会话零取消）
- 新增 `src/stores/uiStore.ts`（Codex Light/Dark 主题、当前主视图、抽屉开关、当前项目目录/Worktree）
- 新增 `src/components/markdown/MarkdownRenderer.tsx` & `src/components/markdown/MermaidBlock.tsx`（流式稳定后原生 `mermaid.render` 输出 SVG、节点标签安全转义预处理、Light/Dark 重绘、全屏弹窗滚轮缩放/拖拽、复制源码、导出 SVG、错误卡片+源码兜底）
- 新增核心功能页面与抽屉：
  - `src/features/workbench/WorkbenchPage.tsx`（`SessionSidebar`、`ChatStream`、`PermissionApprovalCard`、`DiffReviewPanel`、`TerminalDock`、`ModelSwitcher`）
  - `src/features/knowledge/KnowledgePage.tsx`
  - `src/features/extensions/ExtensionsPage.tsx`（Skills / Memory / MCP）
  - `src/features/settings/SettingsPage.tsx`（Hermes 运行时状态、Providers、审批模式、轮次上限、脱敏开关、主题）
  - `src/features/ssh/SshDrawer.tsx`、`src/features/im-bridge/ImBridgeDrawer.tsx`、`src/features/browser/BrowserDrawer.tsx`
- 新增 `src/App.tsx`、`src/main.tsx`
- 删除全部旧 `.vue` 文件（15 个 `src/views/*.vue` + 旧 Vue `src/components/*.vue` + `src/App.vue` + `src/main.ts`）以及失效的旧 Vue 专属测试

---

## 3. 核心接口与跨层契约

### 3.1 统一事件信封（Rust → Tauri Event `hermes://event` & `web_server.rs` SSE）
```ts
export interface HermesEventEnvelope {
  session_id: string;
  run_id: string;
  seq: number;
  kind:
    | 'session_ready'
    | 'message_chunk'
    | 'thought_chunk'
    | 'tool_call'
    | 'tool_call_update'
    | 'plan_update'
    | 'permission_request'
    | 'turn_finished'
    | 'session_error';
  payload: Record<string, unknown>;
}
```

### 3.2 权限审批契约（双向闭环）
- 下行 `permission_request` payload：`{ request_id: string, tool_name: string, command_or_path: string, risk_level: string, options: Array<'allow_once' | 'allow_session' | 'allow_always' | 'deny'> }`
- 上行 IPC：`hermes_permission_respond(session_id: string, request_id: string, decision: 'allow_once' | 'allow_session' | 'allow_always' | 'deny')`

### 3.3 ACP 协议关键不变量
1. `initialize` 必须显式携带 `protocolVersion: 1`。
2. `session/new` 必须携带 `cwd` 与 `mcpServers: []`（数组而非对象），超时 ≥ 30s。
3. 业务层显式检查 `session/prompt` 返回的 `stopReason`，当为 `"refusal"` 时映射为可见 `session_error` 而非静默空消息。

---

## 4. 跨层联调与宪章合规核对
- **零紫色与护眼中灰蓝**：`src/index.css` CSS 变量锁定 `--primary: 210 50% 40%`（`#336699`），浅色底 `#F7F8FA`/`#FFFFFF`，暗色沿用 Codex 深灰蓝。
- **零浏览器原生弹窗**：所有确认、提示、输入全部通过 shadcn `Dialog` / `AlertDialog` / `Toast` 完成。
- **离线可测**：Rust 侧通过临时脚本模拟真实 stdio JSON-RPC 2.0 Mock ACP 进程测试并发多会话与反向权限审批；前端通过 Vitest 测试 `runtimeSessionStore` 并发隔离与 `MermaidBlock` SVG 渲染及容错。
