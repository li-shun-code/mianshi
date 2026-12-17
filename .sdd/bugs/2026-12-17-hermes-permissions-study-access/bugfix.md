# Bugfix Record: `2026-12-17-hermes-permissions-study-access`

## 1. Symptom & Reproduction
1. **学习模式无法访问项目文件**：
   - 切换至「学习模式」后，输入框 `+` 工具菜单中的「选择项目目录」被隐藏，空态无挂载入口，伴学栏未显示当前绑定目录；即使触发 `bindLocalProjectDir()` 也会被强行切回 `work` 模式。
   - 学习模式下调用只读 `web_search` 时被 `maybe_authorize_write_tool` 写权限守卫拦截。
2. **权限开最大（Full Auto / Bypass）后命令仍需要逐次审批**：
   - 前端 `visiblePermissions` 隐藏了 `bypass` 档位，且 `loadPermissionMode` / `savePermissionMode` 调用处把非 `plan` 档位强行降级为 `ask`。
   - 后端 `approval.rs::evaluate_tool_policy_with_rules` 无条件对所有 `ToolActionKind::Command` 返回 `RequireApproval`，忽略 `bypass` 模式、忽略 `permissions.allow` 规则、忽略 `session_allowed` 会话级白名单；审批卡片仅支持「允许一次 / 拒绝」，缺少「本会话允许」。

## 2. Root Cause & Blast Radius
- `src/views/AssistantWorkspaceView.vue:573,575-577,628,839`：过滤掉 `bypass` 并强行将权限持久化降级为 `ask`。
- `src/views/AssistantWorkspaceView.vue:1475-1476,2740-2756,2811,3260`：目录选择入口仅限 `activeMode === 'work'`，且 `bindLocalProjectDir()` 强制 `selectMode('work')`。
- `src/utils/assistantStore.ts:180-209`：`bypass` 元数据被弱化为“兼容旧设置，不自动运行命令”。
- `src-tauri/src/ai_core/approval.rs:188-233`：硬编码 `if kind == ToolActionKind::Command { return RequireApproval }`，无视 `bypass`、`permissions.allow`、命令风险分级和 `_session_allowed`；`ToolApprovalDecision` 缺少 `AllowSession`。
- `src-tauri/src/ai_engine.rs:2430-2472,2595`：未接入 `ToolApprovalState` 会话级白名单，且把只读 `web_search` 误放进写权限守卫；`codex` CLI 在 `bypass` 下未切换 `--sandbox danger-full-access`。

## 3. Regression Test (TDD Red)
- **Test File**: `tests/sdd-bugfix-hermes-permissions-study-access.test.mjs`
- **Tests**:
  - `Bugfix 1: Study mode allows binding and reading local project directories without forcing Work mode`
  - `Bugfix 2: Full-Auto (bypass) permission mode is exposed, persisted, and auto-approves non-hardline commands`
  - `Bugfix 3: Read-only web_search is not blocked by write-permission guard in study/plan modes`
- **Red Failure Summary**: 运行前 3/3 全部失败，精准命中目录入口限 `work` 模式、隐藏 `bypass`、忽略 `permissions.allow`/`bypass` 与误拦 `web_search`。

## 4. Fix & Verification (TDD Green)
### Changed Files
- `src-tauri/src/ai_core/approval.rs`：对齐 Hermes-Agent 三层控制模型（Hardline > `permissions.deny` > `plan` > `permissions.allow` > `session_allowlist` > `bypass`/`accept_edits`(Smart)/`ask`(Manual)），新增 `CommandRisk` 分类器、`ToolApprovalDecision::AllowSession`、会话隔离白名单及完整 Rust 单元测试。
- `src-tauri/src/ai_engine.rs`：`StreamOptions` 接入 `approval_state` + `approval_session_scope`，支持 `AllowSession` 持久化到会话白名单；移除只读 `web_search` 的写权限守卫；`codex` CLI 在 `bypass` 模式下传递 `--sandbox danger-full-access`。
- `src-tauri/src/commands/workspace_chat.rs`：将 `ToolApprovalState` 与线程级 `session_scope` 传入 `StreamOptions`。
- `src-tauri/src/ai_core/prompts.rs`：明确学习模式挂载/未挂载本机源码目录时的工具引导提示词。
- `src/api/tauri.ts` & `src/components/ToolApprovalCard.vue`：支持 `'allow_session'` 决策并在审批卡片提供「本会话允许」按钮。
- `src/utils/assistantStore.ts` & `src/views/AssistantWorkspaceView.vue`：恢复并持久化完整 4 档权限（Plan / Ask / Smart / Full Auto），开放学习模式与聊天模式本地项目目录挂载，学习模式伴学栏直出当前绑定目录与一键切换按钮。

### Verification Output
- `node --test tests/sdd-bugfix-hermes-permissions-study-access.test.mjs tests/sdd-bugfix-code-mode-tools.test.mjs tests/sdd-harness-v2-memory-policy.test.mjs tests/sdd-deepseek-hermes-assistant-shell.test.mjs tests/sdd-rust-compile-integrity.test.mjs` -> **20/20 pass, 0 fail**。
- 注：本机当前沙盒调用 `cargo` / `npm` 遇到工具通道 `Unsupported any_proto_text type` 校验异常，且当前工作目录尚未安装 `node_modules`，建议用户在本机终端补跑一次 `cargo test --manifest-path src-tauri/Cargo.toml approval` 与 `npm run build` 确认编译。
