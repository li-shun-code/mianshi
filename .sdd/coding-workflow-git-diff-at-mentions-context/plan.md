# Technical Plan — coding-workflow-git-diff-at-mentions-context (Full A + B + C)

## 1. Architecture & Data Flow
- **Module A (Git Workspace + `@` Mentions + Context Inspector)**:
  - **Rust (`src-tauri/src/commands.rs`, `lib.rs`, `web_server.rs`)**:
    - Git commands via `build_platform_command("git")` (`CREATE_NO_WINDOW` + `kill_on_drop(true)`): `git_workspace_status`, `git_file_diff`, `git_create_checkpoint` (`git stash create` + `git update-ref refs/devnote/checkpoints/<id>`), `git_restore_checkpoint` (`git reset --hard <ref>` / `git stash apply`), `git_list_worktrees`, `git_create_worktree`, `git_remove_worktree`, `git_commit_all`, `git_discard_file`.
    - Mention file commands: `list_workspace_files_for_mention` (bounded walk skipping `.git`, `node_modules`, `target`, `dist`, sensitive patterns) & `read_workspace_file_for_mention` (canonicalized inside `project_dir`, blocks `.env*`/`*.key`/`*.pem`/`*secret*`/`*credential*`, truncates > 64KB).
  - **Frontend (`src/utils/gitWorkspaceStore.ts`, `src/utils/contextInspector.ts`, `src/components/GitWorkspaceDrawer.vue`)**:
    - Structured Diff parser (`parseUnifiedDiff`), Checkpoint persistence (`mianshi.git.checkpoints.v1`), branch name validator.
    - Context Inspector (`computeContextBreakdown`, `filterMentionCandidates`, `isSensitiveMentionPath`) + `@` popover & top context pill in `AssistantWorkspaceView.vue`.
- **Module B (Live MCP Client — JSON-RPC 2.0 `tools/list` & `tools/call`)**:
  - **Rust (`src-tauri/src/commands.rs`, `lib.rs`, `web_server.rs`)**:
    - `probe_mcp_server(transport, command, args, url, env)` and `call_mcp_tool(transport, command, args, url, env, tool_name, arguments_json)`:
      - `stdio`: spawns via `build_platform_command`, writes newline-delimited JSON-RPC 2.0 `initialize` -> `notifications/initialized` -> `tools/list` (or `tools/call`), reads line-buffered responses with 15s timeout & `kill_on_drop(true)`.
      - `http`/`sse`: posts JSON-RPC 2.0 via `reqwest::Client` with 15s timeout.
  - **Frontend (`src/utils/mcpStore.ts`, `src/components/MemorySkillsModal.vue`)**:
    - Persist `discoveredTools`, `lastProbedAt`, `lastProbeOk`, `lastProbeError` on `McpServerRecord`.
    - Add "探测工具" & interactive "试调工具" drawer/dialog inside MCP tab of `MemorySkillsModal.vue`.
- **Module C (Skill Self-Learning + SSH File Browser + Mobile Remote Approval)**:
  - **Skill Self-Learning**: `extractSkillDraftFromTurn()` in `src/utils/skillStore.ts` + "沉淀为 Skill" button in `AssistantWorkspaceView.vue` AI message action bar (opens pre-filled Skill edit modal for human review).
  - **SSH File Browser**: Rust `list_ssh_dir`, `read_ssh_file`, `upload_file_via_ssh` (`scp` / `ssh` + `CREATE_NO_WINDOW` + `validate_ssh_target` + `validate_remote_dir`), wired into a new "远程文件" tab in `SshManagerModal.vue`.
  - **Mobile Remote Approval**: `src/utils/remoteApprovalStore.ts` (KV-synced approval queue `mianshi.remote.approvals.v1`) + `src/components/RemoteApprovalBar.vue` + mobile-responsive CSS adjustments in `src/styles/main.css` & `App.vue`.

## 2. Target Files
- Rust: `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/web_server.rs`
- Bridge: `src/api/tauri.ts`
- Stores: `src/utils/gitWorkspaceStore.ts` (new), `src/utils/contextInspector.ts` (new), `src/utils/remoteApprovalStore.ts` (new), `src/utils/mcpStore.ts`, `src/utils/skillStore.ts`, `src/utils/assistantStore.ts`
- UI: `src/components/GitWorkspaceDrawer.vue` (new), `src/components/RemoteApprovalBar.vue` (new), `src/components/MemorySkillsModal.vue`, `src/components/SshManagerModal.vue`, `src/views/AssistantWorkspaceView.vue`, `src/App.vue`, `src/styles/main.css`
- Tests: `tests/sdd-coding-workflow-git-context.test.mjs` (new)

## 3. Constitution Alignment
- Zero purple, zero `text-blue-700`, zero native popups (`ElMessageBox.confirm` for all destructive actions).
- Sensitive files blocked in both Rust & frontend.
- Windows `CREATE_NO_WINDOW` + `kill_on_drop(true)` on every spawned `git` / `ssh` / `scp` / MCP process.
