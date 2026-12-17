# Bugfix Retrospective: `2026-12-17-hermes-permissions-study-access`

## 1. Bug Summary
两个叠加的 Agent Harness 核心设计缺陷导致日常体验受阻：
1. **学习模式无法访问本地项目文件**：UI 将项目目录绑定入口锁死在 `activeMode === 'work'`，且 `bindLocalProjectDir()` 强行将当前会话切回 `work` 模式；同时只读联网工具 `web_search` 被写权限守卫误拦截。
2. **权限开到最大（Full Auto / `bypass`）命令仍需逐次审批**：前端隐藏了 `bypass` 并将权限持久化降级为 `ask`；后端 `approval.rs` 硬编码拦截所有 `ToolActionKind::Command`，无视 `bypass`、`permissions.allow`、安全命令分级和会话级白名单；本地 CLI 引擎在 `accept_edits`/`bypass` 下也被写死成只读 `plan`。

## 2. Root Cause & Escape Analysis
- **Root Cause Category**: 过度防御导致的能力阉割与前后端策略契约脱节（Over-Defensive Policy Hardcoding & Frontend/Backend Contract Drift）。
  - 早期加入的硬编码降级（`p.id !== 'bypass'`、`savePermissionMode(mode === 'plan' ? 'plan' : 'ask')`、`if kind == Command { return RequireApproval }`）直接覆盖了分层权限引擎和用户显式选择，导致 `bypass` / `accept_edits` / `permissions.allow` 沦为摆设。
  - UI 把“项目目录（数据源）”和“工作模式（写权限）”错误耦合，误将只读学习模式与目录挂载隔离。
- **Why It Escaped Earlier**:
  - 现有静态契约测试只检查函数名/类型名是否存在，没有断言 `visiblePermissions` 不隐藏 `bypass`、没有断言 `bypass` 对非红线命令返回 `AutoApprove`，也没有验证学习模式下绑定目录不会强切模式。
- **Blast Radius Check**:
  - 已同步排查并修复 `claude_code` / `codex` CLI 适配器在 `accept_edits` / `bypass` 下的写权限路由、`.hermes.md` / `HERMES.md` 规则链、可写子代理继承父会话审批白名单、`prompts.rs` 学习模式源码挂载与全自动自主边界提示、以及 `web_search` 只读放行；`TaskRepo` 单仓锁模式保留原有 `ask`/`plan` 安全限制不受影响。

## 3. Regression Coverage Added
- 新增 `tests/sdd-bugfix-hermes-permissions-study-access.test.mjs`（覆盖学习模式目录绑定、4 档权限持久化与 `bypass`/`allow_session`/`permissions.allow` 放行、只读 `web_search` 放行、Hermes 规则链与 CLI 写权限路由）。
- 在 `src-tauri/src/ai_core/approval.rs` 新增 6 项 Rust 单元测试，覆盖 Hardline 红线、`permissions.deny`、`permissions.allow`、`bypass`、`accept_edits` Smart 分级、命令链注入拦截及 `ToolApprovalState` 会话白名单隔离。

## 4. Similar-Risk Checklist
- [x] 检查 `AssistantWorkspaceView.vue` 中所有 `activeMode === 'work'` 条件，确保只读数据绑定与学习伴学入口不再误隐藏。
- [x] 检查 `StreamOptions` 在全仓库的构造点（经 `sdd-rust-compile-integrity.test.mjs` 验证 100% 完整）。
- [ ] 待本机终端补跑 `cargo test --manifest-path src-tauri/Cargo.toml approval` 与 `npm run build` 验证最终二进制编译。

## 5. Proposed Constitution Updates (Status: `Pending`)
1. **【推荐】权限策略单一事实源与分级红线（Permission Policy Single Source of Truth）**：
   - 前端禁止静默降级或隐藏已声明的 4 档权限（`plan` / `ask` / `accept_edits` / `bypass`）；后端权限引擎必须严格执行 `Hardline 红线 > permissions.deny > plan > permissions.allow > session_allowlist > permission_mode` 分层优先级，严禁在业务分支中硬编码覆盖用户显式授权。
   - Status: `Pending`
2. **工作区目录绑定与写权限解耦（Workspace Mount vs. Write Permission Decoupling）**：
   - 本地项目目录挂载属于“上下文数据源”，必须在 `work` / `study` / `chat` 所有模式下开放且不得在挂载时强制切换会话模式；写权限与命令执行由 `assistant_mode` 与 `permission_mode` 独立门禁控制。
   - Status: `Pending`
