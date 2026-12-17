# Project Constitution — ls-agent (mianshi)

## 1. Tech Stack & Architecture Boundaries
- **Desktop Shell & Backend (`src-tauri/`)**: Rust 2021 + Tauri v2 + `tokio` + `reqwest` (`rustls-tls`, streaming) + `rusqlite` (bundled WAL + FTS5) + `aes-gcm`. Pure-client architecture — zero external Java/Docker server dependency on `main` branch.
- **Frontend (`src/`)**: Vue 3 (`<script setup lang="ts">`) + TypeScript 5.7 + Vite 6 + Element Plus 2.9 + Tailwind CSS 3 + `marked` + `mermaid`.
- **AI Engine (`src-tauri/src/ai_engine.rs` & `src-tauri/src/ai_core/`)**: Unified self-developed Hermes-Agent + Codex-superset streaming runtime supporting `openai_api` (native function calling, sub-agents, persistent MCP, background processes/PTY) and local CLIs (`claude_code`, `codex`, `pi`, `custom_cli`).
- **Mode-Scoped Workspace Sandbox Boundary**:
  - **Chat / Study / Plan modes** and read-only sub-agents MUST remain strictly read-only (`list_dir`, `find_files`, `read_file`, `search_code`, `git_log`) and canonicalized inside authorized workspace roots.
  - **Work mode (`ask` / `accept_edits` / `bypass`)** permits gated local edits (`patch_file`, `write_file`), sandboxed command/test execution (`run_workspace_command`, `project_check.rs`), and explicit Worktree-isolated writable sub-agents, guarded by per-turn Git checkpoints, `TaskRepo` single-repo fingerprint verification, `GitReview` read-only snapshot tickets, and sequence-checked `AgentRunEvidence` desktop execution receipts.

## 2. Coding & UI Standards
- **Visual Theme**: Eye-friendly slate typography (`#0F172A` / `#1E293B` / `#475569`) on soft neutral surfaces (`#F7F8FA` / `#FFFFFF`) with muted steel-blue accent (`#336699`) reserved strictly for primary actions and focus indicators; zero harsh blue body/heading text, zero purple accents, zero native browser `alert`/`confirm`/`prompt` popups (always use Element Plus components).
- **TypeScript Strictness**: No type errors (`vue-tsc --noEmit` must pass cleanly).
- **Rust Hygiene**: No `unwrap()` on untrusted network/user/file inputs in production paths; support cancellation (`STREAM_CANCELLED_ERR`) across all long-running async loops.
- **Cross-Platform**: Any spawned CLI/git subprocess must hide console windows on Windows (`CREATE_NO_WINDOW = 0x08000000`).
- **Session & Stream Namespace Isolation**: All streaming events, cancellation keys, frozen memory snapshots, and prompt caches MUST be scoped to `{namespace}:{sessionId}` (never a global shared key like bare `'project-chat'` or un-namespaced `sessionId`), and async completion/cancellation callbacks MUST persist replies back to their originating `(namespace, sessionId)` rather than blindly mutating the currently viewed session.
- **Imperative DOM Instance Remount Guard**: Vue components wrapping imperative DOM/Canvas/SVG renderers (such as ECharts, Markmap, Mermaid, or XTerm) with `v-if` / `v-else` placeholder branches MUST verify `inst.isDisposed() || inst.getDom() !== el` before reusing a cached instance, dispose stale instances when unmounting or changing DOM nodes, and re-bind `ResizeObserver` to the newly mounted element.
- **Rust Module Split Visibility & Test Ownership Gate**: Any Rust single-file-to-submodule split MUST elevate all cross-submodule shared helpers/structs (and externally constructed struct fields) to `pub(crate)`, keep each `#[cfg(test)]` block in the module defining its target functions, and pass `tests/sdd-rust-compile-integrity.test.mjs` plus `cargo check --tests` before marking `DONE`.

## 3. Security & Data Red Lines
- API keys MUST remain AES-256-GCM encrypted at rest and never logged or sent to unauthorized endpoints.
- Sensitive workspace files (`.env*`, `*.key`, `*.pem`, `*.p12`, `*secret*`, `*credential*`) MUST be blocked from all AI file/search/listing/diff tools, including sub-agents and `GitReview`.
- Sub-agent recursion depth, worktree count, background process count, and MCP pool size MUST be strictly bounded to prevent runaway loops or resource exhaustion.

## 4. Verification Commands
- **Frontend Typecheck & Build**: `npm run build` (`vue-tsc --noEmit && vite build`)
- **Frontend/Contract Tests**: `node --test $(ls tests/*.test.mjs | grep -v sdd-real-homepage-smoke)` (covers all `tests/sdd-*.test.mjs`, `tests/git-review.test.mjs`, `tests/native-agent-receipts.test.mjs`, and `tests/project-manual-roots.test.mjs`)
- **Rust Unit Tests**: `cargo test --manifest-path src-tauri/Cargo.toml`
- **Rust Check**: `cargo check --tests --manifest-path src-tauri/Cargo.toml`
