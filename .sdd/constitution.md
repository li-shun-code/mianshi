# Project Constitution — 智面 AI 桌面版 (mianshi)

## 1. Tech Stack & Architecture Boundaries
- **Desktop Shell & Backend (`src-tauri/`)**: Rust 2021 + Tauri v2 + `tokio` + `reqwest` (`rustls-tls`, streaming) + `rusqlite` (bundled WAL + FTS5) + `aes-gcm`. Pure-client architecture — zero external Java/Docker server dependency on `main` branch.
- **Frontend (`src/`)**: Vue 3 (`<script setup lang="ts">`) + TypeScript 5.7 + Vite 6 + Element Plus 2.9 + Tailwind CSS 3 + `marked` + `mermaid`.
- **AI Engine (`src-tauri/src/ai_engine.rs`)**: Unified streaming engine supporting `openai_api` (with read-only workspace tool calling & sub-agents) and local CLIs (`claude_code`, `codex`, `pi`, `custom_cli`).
- **Workspace Sandbox Boundary**: All AI workspace tools (`list_dir`, `find_files`, `read_file`, `search_code`, `git_log`, sub-agents) MUST remain strictly read-only and canonicalized inside authorized workspace roots.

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
- Sensitive workspace files (`.env*`, `*.key`, `*.pem`, `*.p12`, `*secret*`, `*credential*`) MUST be blocked from all AI file/search/listing tools, including sub-agents.
- Sub-agent recursion depth and concurrency MUST be strictly bounded to prevent runaway loops or resource exhaustion.

## 4. Verification Commands
- **Frontend Typecheck & Build**: `npm run build` (`vue-tsc --noEmit && vite build`)
- **Frontend/Contract Tests**: `node --test tests/sdd-*.test.mjs`
- **Rust Unit Tests**: `cargo test --manifest-path src-tauri/Cargo.toml`
- **Rust Check**: `cargo check --manifest-path src-tauri/Cargo.toml`
