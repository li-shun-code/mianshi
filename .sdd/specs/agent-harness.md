# Living Spec — agent-harness

> Auto-maintained by `sdd-gate.js merge-spec`. Represents the current shipped behavior for domain `agent-harness`.

## Feature Update: agent-harness-v3 (2026-12-17T00:42:52.643Z)

# Feature Specification — `agent-harness-v3`

## 1. Goal
Upgrade DevNote Studio's Agent Harness from Phase 2 (progressive skills, layered hooks/settings, read-only concurrent subagents, cold-start MCP) to Phase 3 production runtime parity by solving three high-impact operational bottlenecks:
1. **Persistent MCP Session Pool + `resources` / `prompts` Protocol Support**: Eliminate per-call stdio MCP process cold-start latency and unlock stateful MCP servers (browser automation, DB connections, REPLs), plus expose MCP `resources/list`, `resources/read`, `prompts/list`, and `prompts/get` to both Agent tools and workspace UI.
2. **Persistent Background Process / Interactive Session Tools + Large-Output Disk Offload**: Allow the Agent to start, inspect, send stdin to, and terminate long-running processes (`bg_start`, `bg_status`, `bg_send_input`, `bg_kill`) for dev servers, watchers, and interactive CLIs, while automatically offloading oversized tool/process outputs to disk with a concise head/tail summary + file path pointer so logs never blow up the LLM context window.
3. **Writable Subagents with Git Worktree Isolation**: Extend `delegate_subagent` to support `writable: true` with automatic isolated Git Worktree creation (`worktree: true`), reusing existing `git_workspace` capabilities so parallel subagents can safely edit code on separate branches without colliding on the user's active working tree.

## 2. Non-Goals
- OS-level kernel sandboxing (`sandbox-exec` / `bwrap` / containerization) — deferred to a future phase.
- Multi-agent peer-to-peer mailbox / shared autonomous task board ("Agent Teams") — subagents remain orchestrator-dispatched with depth capped at 1.
- Remote OAuth browser login flow for third-party hosted MCP servers.
- Automated `git merge` / `git push` by writable subagents without user/orchestrator review (unless explicitly overridden in `decisions.md`).

## 3. Requirements

### Pillar A: Persistent MCP Session Pool + `resources` / `prompts`
1. **Session Pool Lifecycle**:
   - Maintain a shared thread-safe in-memory stdio MCP session pool keyed by canonical server key (`server_id` + command/args fingerprint).
   - First call to a stdio MCP server initializes the child process + JSON-RPC `initialize` handshake and keeps stdin/stdout pipes alive for subsequent `tools/list`, `tools/call`, `resources/list`, `resources/read`, `prompts/list`, `prompts/get` requests.
   - Idle sessions automatically recycle after a configurable TTL (default **10 minutes**); if a pooled child exits unexpectedly or errors on write/read, the pool evicts the dead session and retries once with a fresh process.
   - Provide backend commands and UI controls to inspect active pooled MCP sessions and manually reset/close a session (or all sessions).
2. **MCP `resources` & `prompts` Protocol**:
   - Support JSON-RPC methods `resources/list`, `resources/read`, `prompts/list`, and `prompts/get` over both pooled `stdio` and `http`/`sse` transports.
   - Expose Agent tools `mcp_list_resources`, `mcp_read_resource`, `mcp_list_prompts`, and `mcp_get_prompt` (all read-only, auto-resolving server config via `server_id` from `.mcp.json` or workspace settings).
   - Expose Tauri commands (synced to `web_server.rs` and `src/api/tauri.ts`) and surface pooled status / resources / prompts in the Workspace Harness drawer.

### Pillar B: Persistent Background Process Tools + Large-Output Disk Offload
3. **Background Process Lifecycle Manager**:
   - Maintain a bounded process registry (hard cap **8 concurrent background processes**, with `kill_on_drop` cleanup and Windows `CREATE_NO_WINDOW = 0x08000000` flag) storing process metadata (`task_id`, `command`, `cwd`, `status`: `running`/`exited`/`killed`, `exit_code`, `started_at`, bounded ring buffer of combined stdout/stderr, and optional stdin pipe).
   - Expose four write-gated Agent tools (available only when `allow_workspace_write` is true, subject to `evaluate_tool_policy_with_rules` and `is_hardline_blocked_command`):
     - `bg_start(command, cwd?, label?)` -> starts a background process inside authorized writable roots and returns `{ task_id, status, initial_output }`.
     - `bg_status(task_id, tail_lines?)` -> returns current status, exit code, elapsed time, and recent output tail (auto-offloaded if oversized).
     - `bg_send_input(task_id, input, append_newline?)` -> writes text to the running process's stdin and returns immediate output delta.
     - `bg_kill(task_id)` -> terminates the process tree cleanly and updates status to `killed`.
   - Expose Tauri commands (`bg_process_list`, `bg_process_status`, `bg_process_kill`) so the Workspace Harness drawer displays live background tasks with one-click stop.
4. **Large-Output Automatic Disk Offload**:
   - Any tool output (workspace command, background process tail, MCP tool result, or file search) exceeding **12,000 bytes** (default threshold) is automatically written to `<project>/.devnote/tool-outputs/<timestamp>_<tool>_<id>.log` (falling back to OS temp dir if no project root is writable).
   - The string returned to the LLM context contains: total byte/line count, **head 2,000 chars + tail 2,000 chars**, and the exact saved relative path so the Agent can inspect middle sections on demand via `read_file` / `search_code`.

### Pillar C: Writable Subagents + Git Worktree Isolation
5. **Writable & Worktree-Isolated `delegate_subagent`**:
   - Extend `delegate_subagent` tool schema with optional `writable: bool` (default `false`) and `worktree: bool` (default `true` when `writable: true`).
   - **Safety Gate**: `writable: true` is rejected unless the parent turn has `allow_workspace_write == true` and valid `writable_dirs`. Hardline command blocks, sensitive file blocks (`.env*`, `*.key`, `*.pem`, `*secret*`, `*credential*`), and layered permission rules MUST apply inside writable subagents.
   - **Git Worktree Isolation**: When `writable: true` and `worktree: true` inside a Git repository, automatically create an isolated worktree branch (`agent/sub-<short_id>`) via existing `git_workspace` primitives before launching the subagent, scoping the subagent's `roots` and `writable_dirs` strictly to that worktree path.
   - **Concurrency & Output Contract**: Writable subagents remain bounded by `MAX_CONCURRENT_SUBAGENTS` (4) and recursion depth 1 (cannot spawn nested subagents). Upon completion, return a structured summary including: `worktree_path`, `branch`, `changed_files` (`git status --short`), `diff_stat` (`git diff --stat`), and the subagent's summary — keeping the worktree intact for orchestrator/user review and cleanup via the Git drawer (or explicit cleanup).

## 4. Edge Cases & Constraints
- **Constitution Compliance**:
  - Zero `unwrap()` on untrusted network/user/file inputs in production Rust code; respect `STREAM_CANCELLED_ERR` across async waits.
  - Windows `CREATE_NO_WINDOW = 0x08000000` on every spawned subprocess (MCP stdio, background process, git worktree).
  - UI strictly adheres to Slate palette (`#0F172A`/`#1E293B`/`#475569`, `#F7F8FA`/`#FFFFFF`, `#336699`), zero purple hues, zero native `alert`/`confirm`/`prompt`.
  - Rust Module Split Visibility & Test Ownership Gate: all new `ai_core` / `commands` modules must pass `tests/sdd-rust-compile-integrity.test.mjs` and `cargo test` with zero warnings.
- **Fallback When Non-Git Repo**: If `delegate_subagent(writable=true, worktree=true)` is called on a non-Git directory, return a clear error explaining that Git Worktree isolation requires a Git repository (never silently mutate the main directory without worktree isolation when `worktree: true` was requested).
- **Orphan Process Prevention**: Background processes and pooled MCP stdio children MUST set `kill_on_drop(true)` and enforce hard limits (max 8 bg processes, max 16 pooled MCP sessions, idle eviction).

## 5. Acceptance Criteria
- **AC-1 (Persistent MCP Pool)**: Consecutive `tools/call` or `tools/list` invocations to the same stdio MCP server reuse the live child process (verified via PID/session reuse unit test), evict & auto-retry once on unexpected exit, and expose pool status/reset commands.
- **AC-2 (MCP Resources & Prompts)**: Backend supports `resources/list`, `resources/read`, `prompts/list`, and `prompts/get` over stdio/HTTP; Agent schema exposes `mcp_list_resources`, `mcp_read_resource`, `mcp_list_prompts`, and `mcp_get_prompt` with `.mcp.json` `server_id` auto-routing.
- **AC-3 (Background Process Tools)**: `bg_start`, `bg_status`, `bg_send_input`, and `bg_kill` work end-to-end with bounded concurrency (cap 8), stdin interaction, hardline command blocking, permission policy enforcement, and `CREATE_NO_WINDOW` on Windows.
- **AC-4 (Large-Output Disk Offload)**: Tool/process outputs > 12KB automatically persist to `.devnote/tool-outputs/<id>.log` and return a bounded summary containing head preview, tail preview, total size, and exact file path; outputs <= 12KB pass through unmodified.
- **AC-5 (Writable Worktree Subagent)**: `delegate_subagent(writable=true, worktree=true)` creates an isolated Git worktree branch, scopes file writes/commands strictly inside that worktree, enforces hardline & sensitive-file guards, blocks nested subagent spawning, and returns `branch`, `worktree_path`, `changed_files`, and `diff_stat` without polluting the main working tree.
- **AC-6 (Command & Web Parity)**: All new Tauri commands (`mcp_pool_status`, `mcp_pool_reset`, `mcp_list_resources`, `mcp_read_resource`, `mcp_list_prompts`, `mcp_get_prompt`, `bg_process_list`, `bg_process_status`, `bg_process_kill`) are registered across `commands/`, `lib.rs`, `web_server.rs`, and `src/api/tauri.ts`.
- **AC-7 (Harness Drawer UI)**: Workspace Harness drawer displays live MCP pool / resources / prompts and active background processes with manual reset/stop actions, adhering to Slate palette and zero native popups.
- **AC-8 (Quality & Compile Gates)**: `tests/sdd-rust-compile-integrity.test.mjs`, all `tests/sdd-*.test.mjs`, and `npm run build` pass with 0 errors, and Rust unit tests compile cleanly.

## 6. Living Spec Delta
- **Domain**: `agent-harness`
- **ADDED**:
  - Persistent per-`server_id` stdio MCP session pool with 10-minute idle TTL, 1-shot crash reconnect, and manual reset.
  - Full MCP `resources` (`list`/`read`) and `prompts` (`list`/`get`) protocol support in Agent tools, Tauri/Web APIs, and Harness drawer.
  - Persistent background process manager (`bg_start`, `bg_status`, `bg_send_input`, `bg_kill`, max 8 concurrent) with live UI process list & kill controls.
  - Automatic >12KB tool output disk offloading to `.devnote/tool-outputs/*.log` with head/tail context summary and file path pointer.
  - Writable subagent execution (`delegate_subagent(writable=true, worktree=true)`) with isolated Git Worktree lifecycle and diff summary reporting.
- **MODIFIED**:
  - `mcp_call_tool` and `list_mcp_tools` now reuse pooled stdio sessions instead of cold-starting a new subprocess per invocation.
  - `delegate_subagent` now supports optional `writable` and `worktree` parameters gated by `allow_workspace_write` and Git repository presence.
- **REMOVED**:
  - None.

## Feature Update: agent-harness-v3 (2026-12-17T00:43:23.334Z)

# Feature Specification — `agent-harness-v3`

## 1. Goal
Upgrade DevNote Studio's Agent Harness from Phase 2 (progressive skills, layered hooks/settings, read-only concurrent subagents, cold-start MCP) to Phase 3 production runtime parity by solving three high-impact operational bottlenecks:
1. **Persistent MCP Session Pool + `resources` / `prompts` Protocol Support**: Eliminate per-call stdio MCP process cold-start latency and unlock stateful MCP servers (browser automation, DB connections, REPLs), plus expose MCP `resources/list`, `resources/read`, `prompts/list`, and `prompts/get` to both Agent tools and workspace UI.
2. **Persistent Background Process / Interactive Session Tools + Large-Output Disk Offload**: Allow the Agent to start, inspect, send stdin to, and terminate long-running processes (`bg_start`, `bg_status`, `bg_send_input`, `bg_kill`) for dev servers, watchers, and interactive CLIs, while automatically offloading oversized tool/process outputs to disk with a concise head/tail summary + file path pointer so logs never blow up the LLM context window.
3. **Writable Subagents with Git Worktree Isolation**: Extend `delegate_subagent` to support `writable: true` with automatic isolated Git Worktree creation (`worktree: true`), reusing existing `git_workspace` capabilities so parallel subagents can safely edit code on separate branches without colliding on the user's active working tree.

## 2. Non-Goals
- OS-level kernel sandboxing (`sandbox-exec` / `bwrap` / containerization) — deferred to a future phase.
- Multi-agent peer-to-peer mailbox / shared autonomous task board ("Agent Teams") — subagents remain orchestrator-dispatched with depth capped at 1.
- Remote OAuth browser login flow for third-party hosted MCP servers.
- Automated `git merge` / `git push` by writable subagents without user/orchestrator review (unless explicitly overridden in `decisions.md`).

## 3. Requirements

### Pillar A: Persistent MCP Session Pool + `resources` / `prompts`
1. **Session Pool Lifecycle**:
   - Maintain a shared thread-safe in-memory stdio MCP session pool keyed by canonical server key (`server_id` + command/args fingerprint).
   - First call to a stdio MCP server initializes the child process + JSON-RPC `initialize` handshake and keeps stdin/stdout pipes alive for subsequent `tools/list`, `tools/call`, `resources/list`, `resources/read`, `prompts/list`, `prompts/get` requests.
   - Idle sessions automatically recycle after a configurable TTL (default **10 minutes**); if a pooled child exits unexpectedly or errors on write/read, the pool evicts the dead session and retries once with a fresh process.
   - Provide backend commands and UI controls to inspect active pooled MCP sessions and manually reset/close a session (or all sessions).
2. **MCP `resources` & `prompts` Protocol**:
   - Support JSON-RPC methods `resources/list`, `resources/read`, `prompts/list`, and `prompts/get` over both pooled `stdio` and `http`/`sse` transports.
   - Expose Agent tools `mcp_list_resources`, `mcp_read_resource`, `mcp_list_prompts`, and `mcp_get_prompt` (all read-only, auto-resolving server config via `server_id` from `.mcp.json` or workspace settings).
   - Expose Tauri commands (synced to `web_server.rs` and `src/api/tauri.ts`) and surface pooled status / resources / prompts in the Workspace Harness drawer.

### Pillar B: Persistent Background Process Tools + Large-Output Disk Offload
3. **Background Process Lifecycle Manager**:
   - Maintain a bounded process registry (hard cap **8 concurrent background processes**, with `kill_on_drop` cleanup and Windows `CREATE_NO_WINDOW = 0x08000000` flag) storing process metadata (`task_id`, `command`, `cwd`, `status`: `running`/`exited`/`killed`, `exit_code`, `started_at`, bounded ring buffer of combined stdout/stderr, and optional stdin pipe).
   - Expose four write-gated Agent tools (available only when `allow_workspace_write` is true, subject to `evaluate_tool_policy_with_rules` and `is_hardline_blocked_command`):
     - `bg_start(command, cwd?, label?)` -> starts a background process inside authorized writable roots and returns `{ task_id, status, initial_output }`.
     - `bg_status(task_id, tail_lines?)` -> returns current status, exit code, elapsed time, and recent output tail (auto-offloaded if oversized).
     - `bg_send_input(task_id, input, append_newline?)` -> writes text to the running process's stdin and returns immediate output delta.
     - `bg_kill(task_id)` -> terminates the process tree cleanly and updates status to `killed`.
   - Expose Tauri commands (`bg_process_list`, `bg_process_status`, `bg_process_kill`) so the Workspace Harness drawer displays live background tasks with one-click stop.
4. **Large-Output Automatic Disk Offload**:
   - Any tool output (workspace command, background process tail, MCP tool result, or file search) exceeding **12,000 bytes** (default threshold) is automatically written to `<project>/.devnote/tool-outputs/<timestamp>_<tool>_<id>.log` (falling back to OS temp dir if no project root is writable).
   - The string returned to the LLM context contains: total byte/line count, **head 2,000 chars + tail 2,000 chars**, and the exact saved relative path so the Agent can inspect middle sections on demand via `read_file` / `search_code`.

### Pillar C: Writable Subagents + Git Worktree Isolation
5. **Writable & Worktree-Isolated `delegate_subagent`**:
   - Extend `delegate_subagent` tool schema with optional `writable: bool` (default `false`) and `worktree: bool` (default `true` when `writable: true`).
   - **Safety Gate**: `writable: true` is rejected unless the parent turn has `allow_workspace_write == true` and valid `writable_dirs`. Hardline command blocks, sensitive file blocks (`.env*`, `*.key`, `*.pem`, `*secret*`, `*credential*`), and layered permission rules MUST apply inside writable subagents.
   - **Git Worktree Isolation**: When `writable: true` and `worktree: true` inside a Git repository, automatically create an isolated worktree branch (`agent/sub-<short_id>`) via existing `git_workspace` primitives before launching the subagent, scoping the subagent's `roots` and `writable_dirs` strictly to that worktree path.
   - **Concurrency & Output Contract**: Writable subagents remain bounded by `MAX_CONCURRENT_SUBAGENTS` (4) and recursion depth 1 (cannot spawn nested subagents). Upon completion, return a structured summary including: `worktree_path`, `branch`, `changed_files` (`git status --short`), `diff_stat` (`git diff --stat`), and the subagent's summary — keeping the worktree intact for orchestrator/user review and cleanup via the Git drawer (or explicit cleanup).

## 4. Edge Cases & Constraints
- **Constitution Compliance**:
  - Zero `unwrap()` on untrusted network/user/file inputs in production Rust code; respect `STREAM_CANCELLED_ERR` across async waits.
  - Windows `CREATE_NO_WINDOW = 0x08000000` on every spawned subprocess (MCP stdio, background process, git worktree).
  - UI strictly adheres to Slate palette (`#0F172A`/`#1E293B`/`#475569`, `#F7F8FA`/`#FFFFFF`, `#336699`), zero purple hues, zero native `alert`/`confirm`/`prompt`.
  - Rust Module Split Visibility & Test Ownership Gate: all new `ai_core` / `commands` modules must pass `tests/sdd-rust-compile-integrity.test.mjs` and `cargo test` with zero warnings.
- **Fallback When Non-Git Repo**: If `delegate_subagent(writable=true, worktree=true)` is called on a non-Git directory, return a clear error explaining that Git Worktree isolation requires a Git repository (never silently mutate the main directory without worktree isolation when `worktree: true` was requested).
- **Orphan Process Prevention**: Background processes and pooled MCP stdio children MUST set `kill_on_drop(true)` and enforce hard limits (max 8 bg processes, max 16 pooled MCP sessions, idle eviction).

## 5. Acceptance Criteria
- **AC-1 (Persistent MCP Pool)**: Consecutive `tools/call` or `tools/list` invocations to the same stdio MCP server reuse the live child process (verified via PID/session reuse unit test), evict & auto-retry once on unexpected exit, and expose pool status/reset commands.
- **AC-2 (MCP Resources & Prompts)**: Backend supports `resources/list`, `resources/read`, `prompts/list`, and `prompts/get` over stdio/HTTP; Agent schema exposes `mcp_list_resources`, `mcp_read_resource`, `mcp_list_prompts`, and `mcp_get_prompt` with `.mcp.json` `server_id` auto-routing.
- **AC-3 (Background Process Tools)**: `bg_start`, `bg_status`, `bg_send_input`, and `bg_kill` work end-to-end with bounded concurrency (cap 8), stdin interaction, hardline command blocking, permission policy enforcement, and `CREATE_NO_WINDOW` on Windows.
- **AC-4 (Large-Output Disk Offload)**: Tool/process outputs > 12KB automatically persist to `.devnote/tool-outputs/<id>.log` and return a bounded summary containing head preview, tail preview, total size, and exact file path; outputs <= 12KB pass through unmodified.
- **AC-5 (Writable Worktree Subagent)**: `delegate_subagent(writable=true, worktree=true)` creates an isolated Git worktree branch, scopes file writes/commands strictly inside that worktree, enforces hardline & sensitive-file guards, blocks nested subagent spawning, and returns `branch`, `worktree_path`, `changed_files`, and `diff_stat` without polluting the main working tree.
- **AC-6 (Command & Web Parity)**: All new Tauri commands (`mcp_pool_status`, `mcp_pool_reset`, `mcp_list_resources`, `mcp_read_resource`, `mcp_list_prompts`, `mcp_get_prompt`, `bg_process_list`, `bg_process_status`, `bg_process_kill`) are registered across `commands/`, `lib.rs`, `web_server.rs`, and `src/api/tauri.ts`.
- **AC-7 (Harness Drawer UI)**: Workspace Harness drawer displays live MCP pool / resources / prompts and active background processes with manual reset/stop actions, adhering to Slate palette and zero native popups.
- **AC-8 (Quality & Compile Gates)**: `tests/sdd-rust-compile-integrity.test.mjs`, all `tests/sdd-*.test.mjs`, and `npm run build` pass with 0 errors, and Rust unit tests compile cleanly.

## 6. Living Spec Delta
- **Domain**: `agent-harness`
- **ADDED**:
  - Persistent per-`server_id` stdio MCP session pool with 10-minute idle TTL, 1-shot crash reconnect, and manual reset.
  - Full MCP `resources` (`list`/`read`) and `prompts` (`list`/`get`) protocol support in Agent tools, Tauri/Web APIs, and Harness drawer.
  - Persistent background process manager (`bg_start`, `bg_status`, `bg_send_input`, `bg_kill`, max 8 concurrent) with live UI process list & kill controls.
  - Automatic >12KB tool output disk offloading to `.devnote/tool-outputs/*.log` with head/tail context summary and file path pointer.
  - Writable subagent execution (`delegate_subagent(writable=true, worktree=true)`) with isolated Git Worktree lifecycle and diff summary reporting.
- **MODIFIED**:
  - `mcp_call_tool` and `list_mcp_tools` now reuse pooled stdio sessions instead of cold-starting a new subprocess per invocation.
  - `delegate_subagent` now supports optional `writable` and `worktree` parameters gated by `allow_workspace_write` and Git repository presence.
- **REMOVED**:
  - None.
