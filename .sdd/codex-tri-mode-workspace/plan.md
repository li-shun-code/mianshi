# Technical Plan — Codex 风格三模式工作区（`codex-tri-mode-workspace`）

## 1. Architecture & Data Flow

```
User selects mode (chat / work / study) on empty session
  ├─ Default: projectId ? 'work' : 'chat' (DEC-003)
  ├─ First user turn → lockSessionMode(namespace, sessionId, mode) (DEC-001)
  └─ Existing session → normalizeAssistantMode(found.lockedMode) ('code' -> 'work')
        │
        ▼
AssistantWorkspaceView.vue (DEC-002 Frontend Differentiation)
  ├─ chat  : hide permission dropdown & repo Diff pill; Q&A starters
  ├─ work  : show 4-tier permission dropdown, repo Diff pill, ToolApprovalCard, engineering starters
  └─ study : hide permission dropdown & repo Diff pill; show Study Companion Bar (outline / mindmap / quiz + progress) & study starters
        │
        ▼ tauriApi.projectChatWorkspace({ sessionId: `${ns}:${sid}`, assistantMode, permissionMode })
src-tauri/src/commands.rs (DEC-002 Backend Hard Gate)
  ├─ mode_norm = normalize ("work" | "code" => "work", "study" => "study", _ => "chat")
  ├─ allow_workspace_write = (mode_norm == "work") && (perm_norm != "plan") && !code_dirs.is_empty()
  ├─ effective_perm = if mode_norm == "work" { perm_norm } else { "plan" }
  ├─ ai_core::prompts::build_workspace_system_prompt(mode_norm, effective_perm, allow_workspace_write, ...)
  └─ ai_core::sampling::resolve_sampling_params(model, Some(mode_norm), ...)
```

## 2. Target Files

- **Backend (`src-tauri/`)**:
  - `src-tauri/src/ai_core/prompts.rs` — 支持 `"work" | "code"` 统一路由至工作模式提示词，明确学习模式源码严格只读与渐进教学策略，明确聊天模式纯问答边界。
  - `src-tauri/src/ai_core/sampling.rs` — 支持 `"work" | "code"` 统一映射至工程低温度（`0.0` / `0.15`），`"chat"` 映射至对话温度（`1.0` / `0.6`），`"study"` 映射至教学温度（`1.2` / `0.8`）。
  - `src-tauri/src/commands.rs` — 规范化 `mode_norm`（支持 `work` / `code` / `study` / `chat`），将 `allow_workspace_write` 严格收敛为 `is_work_mode && perm_norm != "plan" && !code_dirs.is_empty()`，并在非工作模式下向 `ai_core` 与本地 CLI 强制传入只读权限 `"plan"`。
- **Frontend Stores (`src/utils/`)**:
  - `src/utils/assistantStore.ts` — 定义 `AssistantMode = 'chat' | 'work' | 'study'`、`normalizeAssistantMode(raw)`（向后兼容 `'code'` → `'work'`）、`getDefaultAssistantMode(hasProject)`（项目默认 `'work'`，自由对话默认 `'chat'`），完善 `ASSISTANT_MODES` 差异化元数据与 `getModePromptPrefix`。
  - `src/utils/resumeChatHistory.ts` — `ChatSessionRecord.lockedMode` 与 `lockSessionMode` 兼容 `'chat' | 'work' | 'study' | 'code'` 并保留既有持久化与命名空间隔离语义。
- **Frontend Workspace (`src/views/`)**:
  - `src/views/AssistantWorkspaceView.vue` — 在 Codex 风格输入框底部恢复三模式分段选择器（`聊天` / `工作` / `学习`）及首轮锁定逻辑；顶部标题栏展示简洁模式徽章与锁定提示；按三模式差异化渲染空状态、4 张引导卡、权限控件、源码 Diff 入口与 **学习伴学栏（`study-companion-bar`）**；保持 `{namespace}:{sessionId}` 命名空间隔离与无 `CollapsibleAiMessage` 折叠。
- **Tests (`tests/`)**:
  - `tests/sdd-codex-tri-mode-backend.test.mjs` — 验证 `AC-3`、`AC-4` 后端三模式权限硬门禁、提示词与采样路由。
  - `tests/sdd-codex-tri-mode-store.test.mjs` — 真执行验证 `AC-1`、`AC-2` 模式元数据、默认路由、`'code'` → `'work'` 规范化与 `lockSessionMode` 持久化。
  - `tests/sdd-codex-tri-mode-ui.test.mjs` — 验证 `AC-1`、`AC-2`、`AC-5`、`AC-6` 前端三模式交互、首轮锁定、学习伴学栏与主题红线。
  - 同步更新 `tests/sdd-bugfix-cli-timeout-session-isolation.test.mjs` 与 `tests/sdd-bugfix-code-mode-tools.test.mjs` 中已被新需求更新的旧断言。

## 3. Shared Interfaces & Contracts

- `src/utils/assistantStore.ts`:
  - `export type AssistantMode = 'chat' | 'work' | 'study';`
  - `export function normalizeAssistantMode(raw?: string | null): AssistantMode` (`'work' | 'code' => 'work'`, `'study' => 'study'`, default `'chat'`)
  - `export function getDefaultAssistantMode(hasProject: boolean): AssistantMode` (`hasProject ? 'work' : 'chat'`)
- `src-tauri/src/commands.rs`:
  - `let is_work_mode = matches!(mode_norm.as_str(), "work" | "code");`
  - `let allow_workspace_write = is_work_mode && perm_norm != "plan" && !code_dirs.is_empty();`
  - `let effective_perm = if is_work_mode { perm_norm.as_str() } else { "plan" };`

## 4. Constitution Alignment

- **Session & Stream Namespace Isolation**: 保持 `project-chat:{namespace}:{sessionId}`、冻结记忆快照与 `appendMessageToSession` 不变；`lockedMode` 按 `(namespace, sessionId)` 独立持久化。
- **Visual Theme & Red Lines**: 钢蓝 `#336699` + 柔和石墨灰，零紫色/靛蓝类，零原生弹窗，零 `展开完整回复`，不恢复设置里的旧版「学习/面试」开关。
- **Verification**: `npm run build` + `node --test` 全量通过 + 本地 `cargo test` 指令。
