# Specification — coding-workflow-git-diff-at-mentions-context (Full A + B + C)

## 1. Goal
一次性补齐 DevNote Studio 与 **Hermes Agent / T3 Code / OpenCode / Goose** 对标的全部 3 大模块，打造完整的本地 AI 编码、工具执行与远程运维工作台：
- **模块 A（编码工作流闭环）**：Git Diff 审核 + Checkpoint 快照回滚 + Git Worktree 隔离分支 + 输入框 `@文件`/`@git-diff`/`@git-status` 模糊引用 + 顶部上下文 Token 构成透视条。
- **模块 B（MCP 真连通执行引擎）**：Rust 侧实现标准 JSON-RPC 2.0（stdio / Streamable HTTP）MCP 客户端，支持对已配置/已扫描的 MCP 服务一键探测连通、拉取真实 `tools/list` 工具列表、在线试调 `tools/call`，并将真实工具清单同步到控制中心与对话上下文。
- **模块 C（技能一键自沉淀 + SSH 远程文件浏览器 + 手机端远程审批优化）**：
  - 对话消息栏支持「一键沉淀为 Skill」，自动提取有效流程草稿并弹窗人工审核保存（遵循 Hermes 默认人工确认原则）；
  - SSH 管理弹窗新增「远程文件浏览」Tab，支持目录导航、文本文件预览、远程目录新建及本地文件上传至远端；
  - 基于现有 `web_server.rs` 与前端布局优化手机竖屏响应式体验，并新增远程操作审批队列（支持手机/Web 端查看待审批动作并一键批准/拒绝）。

## 2. Non-Goals
- 不引入第三方云端中继服务器（远程访问继续基于本机内置 Web/SSE + 局域网/Tailscale）。
- 不做重型三栏 Git Merge Conflict 图形化合并器。
- 不破坏现有 `mianshi.projects.v1`、对话历史、Hermes 记忆、SSH 主机、宠物与主题配置。

## 3. Acceptance Criteria
- **AC-1（Rust Git + 文件引用后端）**：实现并注册 `git_workspace_status`、`git_file_diff`、`git_create_checkpoint`、`git_restore_checkpoint`、`git_list_worktrees`、`git_create_worktree`、`git_remove_worktree`、`git_commit_all`、`git_discard_file`、`list_workspace_files_for_mention`、`read_workspace_file_for_mention`（同时暴露在 `lib.rs`、`web_server.rs`、`src/api/tauri.ts`），全部经过敏感文件拦截、参数防注入与 Windows `CREATE_NO_WINDOW` + `kill_on_drop(true)` 适配。
- **AC-2（Git 抽屉与 Checkpoint/Worktree UI）**：`src/utils/gitWorkspaceStore.ts` + `src/components/GitWorkspaceDrawer.vue` 实现变更 Diff 审核、Checkpoint 快照与回滚、Worktree 创建/切换/删除，所有破坏性操作均有 `ElMessageBox.confirm` 二次确认。
- **AC-3（`@` 模糊引用与上下文 Token 透视条）**：`src/utils/contextInspector.ts` + `src/views/AssistantWorkspaceView.vue` 实现 `@文件`/`@git-diff`/`@git-status` 模糊浮层与芯片注入、顶部上下文分模块 Token 构成透视 Popover 及 `/diff` `/git` 命令。
- **AC-4（Rust MCP 真连通客户端）**：实现并注册 `probe_mcp_server`（JSON-RPC 2.0 `initialize` + `notifications/initialized` + `tools/list` 握手，支持 stdio 与 HTTP）与 `call_mcp_tool`（`tools/call` 执行），带超时与 `kill_on_drop(true)`，并在 `mcpStore.ts` 持久化探测结果（在线状态、真实工具列表、耗时）。
- **AC-5（MCP 实时探测与试调 UI）**：在 `src/components/MemorySkillsModal.vue` 的 MCP Tab 增加「探测工具」「查看/试调工具」能力，支持选择任意工具填 JSON 参数实时调用并展示返回结果。
- **AC-6（技能一键自沉淀）**：`src/utils/skillStore.ts` 新增 `extractSkillDraftFromTurn()`，在 `AssistantWorkspaceView.vue` 的 AI 回复操作栏新增「沉淀为 Skill」按钮，点击后弹出预填草稿供人工微调保存并立即生效。
- **AC-7（SSH 远程文件浏览器）**：Rust 后端新增 `list_ssh_dir`、`read_ssh_file`、`upload_file_via_ssh`（基于 `ssh` / `scp` + Windows `CREATE_NO_WINDOW` + 路径防注入），`SshManagerModal.vue` 新增「远程文件」Tab 支持目录点击进入/返回上级、文本预览与一键上传本地文件。
- **AC-8（手机端远程适配与远程审批队列）**：`src/utils/remoteApprovalStore.ts` + `src/components/RemoteApprovalBar.vue` 实现跨端审批请求队列（同步至 `/api/kv`），并在 `src/styles/main.css` 与 `App.vue` 优化手机竖屏侧栏与触控布局。
- **AC-9（全量测试、构建与宪法合规）**：新增 `tests/sdd-coding-workflow-git-context.test.mjs` 全面覆盖 A+B+C，全量 `node --test tests/sdd-*.test.mjs` 0 失败 0 跳过，`npm run build` 0 错误退出，且满足宪法零紫色 / 零 `text-blue-700` / 零原生弹窗红线。
