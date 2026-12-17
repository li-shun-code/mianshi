# Technical Design Plan — `agent-harness-v3`

## 1. Architecture & Data Flow

`agent-harness-v3` upgrades `ls-agent`'s native Agent Harness runtime with three cohesive, bounded, cross-platform (macOS + Windows) subsystems cleanly decoupled inside `src-tauri/src/ai_core/`:

1. **Large-Output Automatic Disk Offload (`ai_core/output_offload.rs`)**
   - Shared utility invoked by `bg_process`, `ai_engine` tool dispatch (`run_workspace_command`, `search_code`, `find_files`, `mcp_call_tool`, `mcp_read_resource`, `mcp_get_prompt`, `bg_status`, `bg_send_input`).
   - Threshold: `DEFAULT_OFFLOAD_THRESHOLD_BYTES = 12_000`.
   - Outputs `<= 12,000` bytes pass through unmodified.
   - Outputs `> 12,000` bytes write full UTF-8 content to `<project>/.devnote/tool-outputs/<timestamp_ms>_<sanitized_tool>_<short_hex>.log` (fallback to `std::env::temp_dir().join("ls-agent-tool-outputs")` if no writable project root is available), and return a bounded summary containing total byte/line counts, head 2,000 chars, tail 2,000 chars, and the exact saved relative (or fallback) path.

2. **Persistent MCP Session Pool + `resources` / `prompts` (`ai_core/mcp_pool.rs`)**
   - Global singleton `global_mcp_pool() -> &'static McpSessionPool` backed by `OnceLock<McpSessionPool>` and `tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<PooledStdioSession>>>>`.
   - Canonical key: `server_key(server_id, command, args, env)` (SHA/deterministic fingerprint of command + args + sorted env keys/values, keyed by `server_id` when provided).
   - Lifecycle:
     - First request spawns child with `kill_on_drop(true)` and Windows `CREATE_NO_WINDOW = 0x08000000`, sends JSON-RPC 2.0 `initialize` + `notifications/initialized`, stores `pid`, `server_id`, `command`, `created_at`, `last_used`, `request_count`, monotonic `next_id`.
     - Subsequent calls reuse the live stdin/stdout pipes.
     - Idle TTL: **10 minutes** (`DEFAULT_IDLE_TTL_SECS = 600`), evicted lazily on pool access + via `evict_idle()`.
     - Hard cap: **16 concurrent pooled sessions** (`MAX_POOLED_MCP_SESSIONS = 16`); LRU eviction when full.
     - Fault tolerance: if child exited (`try_wait`) or pipe read/write fails, evict dead session and auto-retry **once** with a fresh spawned process.
   - Protocol methods (over both pooled `stdio` and `http`/`sse`):
     - `tools/list`, `tools/call` (reused by `commands/mcp_skills.rs::probe_mcp_server` & `call_mcp_tool`)
     - `resources/list`, `resources/read`
     - `prompts/list`, `prompts/get`

3. **Persistent Background Process Manager (`ai_core/bg_process.rs`)**
   - Global singleton `global_bg_manager() -> &'static BgProcessManager` backed by `OnceLock<BgProcessManager>` and `std::sync::Mutex<HashMap<String, Arc<BgProcessEntry>>>`.
   - Hard cap: **8 concurrent running processes** (`MAX_CONCURRENT_BG_PROCESSES = 8`). Completed/killed entries are pruned (retain most recent 32 finished metadata snapshots, cap running at 8).
   - Every spawned process sets `kill_on_drop(true)`, Windows `CREATE_NO_WINDOW = 0x08000000`, `env_clear().envs(sanitized_child_env())`, and runs inside validated `resolve_command_cwd(writable_roots, cwd)`.
   - Background reader tasks drain combined stdout/stderr into a bounded ring buffer (`MAX_RING_BUFFER_BYTES = 256 * 1024`) and update `status` (`running` | `exited` | `killed`) and `exit_code` upon exit.
   - Operations:
     - `bg_start(writable_roots, command, cwd, label)` -> validates `is_hardline_blocked_command`, spawns shell (`/bin/sh -c` on Unix, `cmd /D /S /C` on Windows), waits up to 250ms for initial output, returns `BgStartResult { task_id, status, pid, cwd, initial_output }`.
     - `bg_status(task_id, tail_lines, project_root)` -> returns status, exit_code, elapsed_ms, and tail output (passed through `offload_large_output` if > 12KB).
     - `bg_send_input(task_id, input, append_newline, project_root)` -> writes bytes to stdin pipe, waits up to 250ms for output delta, returns delta (offloaded if > 12KB).
     - `bg_kill(task_id)` -> terminates process cleanly (Unix process group `kill(-pid, SIGKILL)` + `child.kill()`), marks `killed`.
     - `list_processes()` -> returns `Vec<BgProcessSummary>` for Harness Drawer UI.

4. **Writable Subagents with Git Worktree Isolation (`ai_core/subagent.rs` + `ai_engine.rs`)**
   - Extend `delegate_subagent` tool schema with `writable: bool` (default `false`) and `worktree: bool` (default `true` when `writable: true`).
   - Safety gates in `ai_engine.rs`:
     - If `writable == true`: reject unless `opts.allow_workspace_write && !writable_roots.is_empty()` and `task.is_none()` (single-repo task mode stays isolated).
     - Require write authorization via `maybe_authorize_write_tool` before spawning a writable subagent.
     - Nested `delegate_subagent` remains absent from subagent tool schema (`include_subagent = false`, depth 1).
     - Concurrency remains bounded by `MAX_CONCURRENT_SUBAGENTS = 4`.
   - Worktree lifecycle (`ai_core/subagent.rs`):
     - When `writable == true && worktree == true`: verify primary root is a Git repo via `git rev-parse --show-toplevel` (fail clearly with an explicit error on non-Git dirs; never silently mutate main working tree).
     - Create isolated worktree branch `agent/sub-<short_id>` under `<parent>/<repo_name>-worktrees/agent-sub-<short_id>` via `git worktree add -b` (with `CREATE_NO_WINDOW` on Windows).
     - Scope subagent's `roots` and `writable_dirs` strictly to `[worktree_path]`.
     - Subagent write tools (`patch_file`, `write_file`, `run_workspace_command`) inherit `allow_workspace_write: true`, `permission_mode`, `approval_requester`, hardline command blocks, and sensitive file blocks.
     - On completion, collect `git status --short` (`changed_files`) and `git diff --stat` (`diff_stat`) in the worktree and return structured JSON/Markdown summary with `worktree_path`, `branch`, `changed_files`, `diff_stat`, and `summary`, leaving the worktree intact for user/orchestrator review.

## 2. Target Files

### New Files
- `src-tauri/src/ai_core/output_offload.rs`
- `src-tauri/src/ai_core/mcp_pool.rs`
- `src-tauri/src/ai_core/bg_process.rs`
- `src-tauri/src/commands/harness_v3.rs`
- `tests/sdd-agent-harness-v3.test.mjs`

### Modified Files
- `src-tauri/src/ai_core/mod.rs`
- `src-tauri/src/ai_core/subagent.rs`
- `src-tauri/src/commands.rs`
- `src-tauri/src/commands/mcp_skills.rs`
- `src-tauri/src/ai_engine.rs`
- `src-tauri/src/lib.rs`
- `src-tauri/src/web_server.rs`
- `src/api/tauri.ts`
- `src/composables/useWorkspaceAgentFeatures.ts`
- `src/components/workspace/WorkspaceRightCanvas.vue`
- `src/views/AssistantWorkspaceView.vue`

## 3. Interfaces & Contracts

### 3.1 `ai_core/output_offload.rs`
```rust
pub const DEFAULT_OFFLOAD_THRESHOLD_BYTES: usize = 12_000;
pub const HEAD_PREVIEW_CHARS: usize = 2_000;
pub const TAIL_PREVIEW_CHARS: usize = 2_000;

pub struct OffloadOutcome {
    pub content: String,
    pub offloaded: bool,
    pub saved_path: Option<String>,
    pub total_bytes: usize,
    pub total_lines: usize,
}

pub fn offload_large_output(
    project_root: Option<&Path>,
    tool_name: &str,
    raw_output: &str,
    threshold_bytes: Option<usize>,
) -> OffloadOutcome;
```

### 3.2 `ai_core/mcp_pool.rs`
```rust
pub const MAX_POOLED_MCP_SESSIONS: usize = 16;
pub const DEFAULT_MCP_IDLE_TTL_SECS: u64 = 600;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPoolSessionInfo {
    pub session_key: String,
    pub server_id: String,
    pub command: String,
    pub args: Vec<String>,
    pub pid: Option<u32>,
    pub request_count: u64,
    pub idle_seconds: u64,
    pub alive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceDef {
    pub uri: String,
    pub name: String,
    pub description: String,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptArgDef {
    pub name: String,
    pub description: String,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptDef {
    pub name: String,
    pub description: String,
    pub arguments: Vec<McpPromptArgDef>,
}

pub fn global_mcp_pool() -> &'static McpSessionPool;
```

### 3.3 `ai_core/bg_process.rs`
```rust
pub const MAX_CONCURRENT_BG_PROCESSES: usize = 8;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BgProcessSummary {
    pub task_id: String,
    pub label: String,
    pub command: String,
    pub cwd: String,
    pub status: String, // running | exited | killed
    pub exit_code: Option<i32>,
    pub pid: Option<u32>,
    pub started_at: String,
    pub elapsed_ms: u64,
    pub output_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BgProcessStatusView {
    pub summary: BgProcessSummary,
    pub output_tail: String,
    pub offloaded_path: Option<String>,
}

pub fn global_bg_manager() -> &'static BgProcessManager;
```

### 3.4 9 Tauri / Web / TypeScript Commands (Full Parity — AC-6)
| Rust Command (`commands/harness_v3.rs`) | `web_server.rs` Route | `src/api/tauri.ts` Method |
|---|---|---|
| `mcp_pool_status()` | `"mcp_pool_status"` | `mcpPoolStatus()` |
| `mcp_pool_reset(server_key: Option<String>)` | `"mcp_pool_reset"` | `mcpPoolReset(serverKey?)` |
| `mcp_list_resources(transport, command?, args?, url?, env?, server_id?)` | `"mcp_list_resources"` | `mcpListResources(payload)` |
| `mcp_read_resource(transport, command?, args?, url?, env?, server_id?, uri)` | `"mcp_read_resource"` | `mcpReadResource(payload)` |
| `mcp_list_prompts(transport, command?, args?, url?, env?, server_id?)` | `"mcp_list_prompts"` | `mcpListPrompts(payload)` |
| `mcp_get_prompt(transport, command?, args?, url?, env?, server_id?, name, arguments_json?)` | `"mcp_get_prompt"` | `mcpGetPrompt(payload)` |
| `bg_process_list()` | `"bg_process_list"` | `bgProcessList()` |
| `bg_process_status(task_id, tail_lines?, project_dir?)` | `"bg_process_status"` | `bgProcessStatus(payload)` |
| `bg_process_kill(task_id)` | `"bg_process_kill"` | `bgProcessKill(taskId)` |

### 3.5 Agent Tool Schemas (`ai_engine.rs`)
- Read-only MCP protocol tools (always available in workspace tool mode):
  - `mcp_list_resources(server_id?, transport?, command?, args?, url?)`
  - `mcp_read_resource(uri, server_id?, transport?, command?, args?, url?)`
  - `mcp_list_prompts(server_id?, transport?, command?, args?, url?)`
  - `mcp_get_prompt(name, arguments_json?, server_id?, transport?, command?, args?, url?)`
- Write-gated background process tools (only when `allow_write_tools == true`, gated by `maybe_authorize_write_tool` + `is_hardline_blocked_command`):
  - `bg_start(command, cwd?, label?)`
  - `bg_status(task_id, tail_lines?)`
  - `bg_send_input(task_id, input, append_newline?)`
  - `bg_kill(task_id)`
- Extended subagent tool:
  - `delegate_subagent(task, role?, scope?, expected_output?, writable?, worktree?)`

## 4. Constitution Alignment
- **Zero `unwrap()` on untrusted inputs**: All JSON parsing, path canonicalization, lock acquisitions, and child I/O return `Result<_, String>` or safe fallbacks.
- **Cross-Platform Process Hygiene**: Every spawned subprocess (`mcp_pool`, `bg_process`, `subagent` git worktree) sets `kill_on_drop(true)` and Windows `CREATE_NO_WINDOW = 0x08000000`.
- **Bounded Resources**: Max 16 pooled MCP sessions (10-min idle TTL), max 8 concurrent background processes, max 4 concurrent subagents (depth 1), 256KB ring buffer per bg process, 12KB auto-offload threshold.
- **UI Palette & Zero Native Popups**: Harness Drawer tabs in `WorkspaceRightCanvas.vue` strictly use Slate palette (`#0F172A`/`#1E293B`/`#475569`, `#F7F8FA`/`#FFFFFF`, `#336699`), zero purple accents, and Element Plus `ElMessage` / inline controls (no `alert`/`confirm`/`prompt`).
- **Offline-First Verification**: All unit/integration/contract tests run offline via `cargo test`, `node --test`, and `npm run build` with zero external API keys or real-model calls unless explicitly needed.
