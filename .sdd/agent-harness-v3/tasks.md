# Implementation Tasks — `agent-harness-v3`

## Wave 1: Shared Output Offload Contract

- [x] T-001: Implement automatic >12KB large-output disk offload module and register in `ai_core/mod.rs`
  - **ACs**: AC-4
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/ai_core/output_offload.rs`, `src-tauri/src/ai_core/mod.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml output_offload`
  - **Depends on**: None
  - **Parallel**: No (shared module declaration in `ai_core/mod.rs`)

## Wave 2: Core Runtime Pillars (Disjoint Parallel Modules)

- [x] T-002: Implement persistent stdio MCP session pool + `resources`/`prompts` JSON-RPC 2.0 client
  - **ACs**: AC-1, AC-2
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/ai_core/mcp_pool.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml mcp_pool`
  - **Depends on**: T-001
  - **Parallel**: Yes (disjoint files)

- [x] T-003: Implement bounded background process manager (`bg_start`, `bg_status`, `bg_send_input`, `bg_kill`) with disk offload
  - **ACs**: AC-3, AC-4
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/ai_core/bg_process.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml bg_process`
  - **Depends on**: T-001
  - **Parallel**: Yes (disjoint files)

- [x] T-004: Extend `subagent.rs` with writable subagent role prompt, Git Worktree isolation (`agent/sub-<id>`), non-Git guard, and diff summary collector
  - **ACs**: AC-5
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/ai_core/subagent.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml subagent`
  - **Depends on**: T-001
  - **Parallel**: Yes (disjoint files)

## Wave 3: Backend Commands, Agent Engine & Dual-End API Parity

- [x] T-005: Export `mcp_pool` & `bg_process`, route `mcp_skills.rs` stdio calls through pool, and implement 9 Tauri commands in `commands/harness_v3.rs`
  - **ACs**: AC-1, AC-2, AC-3, AC-6
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/ai_core/mod.rs`, `src-tauri/src/commands/mcp_skills.rs`, `src-tauri/src/commands/harness_v3.rs`, `src-tauri/src/commands.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml mcp_pool && cargo test --manifest-path src-tauri/Cargo.toml bg_process`
  - **Depends on**: T-002, T-003, T-004
  - **Parallel**: No (shared `ai_core/mod.rs` and `commands.rs`)

- [x] T-006: Wire MCP `resources`/`prompts`, `bg_*` tools, >12KB output offload, and writable worktree `delegate_subagent` into `ai_engine.rs`
  - **ACs**: AC-2, AC-3, AC-4, AC-5
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/ai_engine.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml ai_engine::tests`
  - **Depends on**: T-005
  - **Parallel**: No (central engine file)

- [x] T-007: Register all 9 new commands across `lib.rs`, `web_server.rs`, and `src/api/tauri.ts` + add contract test suite
  - **ACs**: AC-6, AC-8
  - **Baseline**: N/A
  - **Files**: `src-tauri/src/lib.rs`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`, `tests/sdd-agent-harness-v3.test.mjs`
  - **Verify**: `node --test tests/sdd-agent-harness-v3.test.mjs tests/sdd-rust-compile-integrity.test.mjs`
  - **Depends on**: T-005
  - **Parallel**: No (depends on T-005 exports and spans lib/web/ts parity)

## Wave 4: Workspace Harness Drawer UI & Full Offline Verification

- [x] T-008: Add live MCP Pool / Resources / Prompts and Background Processes management UI to Workspace Harness Drawer
  - **ACs**: AC-7
  - **Baseline**: N/A
  - **Files**: `src/composables/useWorkspaceAgentFeatures.ts`, `src/components/workspace/WorkspaceRightCanvas.vue`, `src/views/AssistantWorkspaceView.vue`
  - **Verify**: `npm run build && node --test tests/sdd-agent-harness-v3.test.mjs`
  - **Depends on**: T-007
  - **Parallel**: No (UI wiring across composable + drawer + view)

- [x] T-009: Run full offline verification gate (`cargo test`, `npm run build`, all `tests/*.test.mjs`, `sdd-gate.js anti-bluff`) plus final real-model E2E smoke test of existing & v3 features (fixing any issues found)
  - **ACs**: AC-1, AC-2, AC-3, AC-4, AC-5, AC-6, AC-7, AC-8
  - **Baseline**: N/A
  - **Files**: `tests/sdd-agent-harness-v3.test.mjs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml && npm run build && node --test $(ls tests/*.test.mjs | grep -v sdd-real-homepage-smoke) && node .sdd/scripts/sdd-gate.js anti-bluff`
  - **Depends on**: T-006, T-008
  - **Parallel**: No (final verification)
