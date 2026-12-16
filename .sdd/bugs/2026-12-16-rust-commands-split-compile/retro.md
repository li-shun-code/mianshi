# Bugfix Retrospective — `2026-12-16-rust-commands-split-compile`

## 1. Bug Summary
- **Bug ID**: `2026-12-16-rust-commands-split-compile`
- **Impact**: P0 Rust compilation blocker (`cargo test` failed with 27 lib errors / 30 test errors + 2 warnings), preventing desktop app startup and packaging after the Phase 2 `commands.rs` modular refactor.
- **Resolution**: Elevated 8 cross-submodule helpers/structs to `pub(crate)`, relocated misplaced `#[cfg(test)] mod tests` from `browser_im.rs` to `workspace_chat.rs`, completed the 3 missing `StreamOptions` fields (`prompt_cache_key`, `volatile_turn_context`, `mcp_servers_json`), fixed `serde_json::Map::pointer` in `ai_core/sse.rs`, moved test-only `parse_ddg_search_results` import into `ai_engine.rs`'s `#[cfg(test)]` block, and added `tests/sdd-rust-compile-integrity.test.mjs`.

## 2. Root Cause & Escape Analysis
- **Why It Happened (Root Cause Category)**:
  1. **Module-Split Visibility Mismatch**: In Rust, splitting a single file into sibling submodules under `commands/` breaks private cross-helper calls even when the parent facade uses `pub use <submod>::*;`, because private items are invisible outside their defining file.
  2. **Struct Extension Without Full Call-Site Sweep**: Adding new fields (`prompt_cache_key`, `volatile_turn_context`, `mcp_servers_json`) to `StreamOptions` missed one explicit non-`..Default::default()` initializer in `commands/workspace_chat.rs:1306`.
  3. **API Type Misassumption (`serde_json::Map` vs `Value`)**: Calling `.pointer()` on `&serde_json::Map<String, Value>` (returned by `.as_object()`) instead of `serde_json::Value`.
- **Why It Escaped Earlier**:
  - The automated sandbox environment blocks `~/.cargo/bin` (Seatbelt), so `cargo check` / `cargo test` could not execute during Phase 2 Wave 3–5 verification; existing Node tests only verified string/symbol presence rather than Rust cross-submodule visibility or struct-literal field completeness.
- **Blast Radius Check**:
  - Scanned all 12 submodules in `src-tauri/src/commands/*.rs`, all `StreamOptions` literals across `src-tauri/src/`, and all 35 `.pointer(` call sites across `src-tauri/src/`. Zero remaining violations.

## 3. Regression Coverage Added
- `tests/sdd-rust-compile-integrity.test.mjs` (4 automated checks, permanently part of `node --test tests/sdd-*.test.mjs`):
  - Enforces zero cross-submodule references to private items in `src-tauri/src/commands/*.rs` (plus `pub(crate)` struct + field visibility on `TextStreamDelta`).
  - Enforces every `StreamOptions { ... }` literal initializes all declared fields or uses `..Default::default()`.
  - Enforces `ai_core/sse.rs` reads `prompt_tokens_details.cached_tokens` via `Map::get` + `Value::get` instead of `.pointer(`.
  - Enforces zero unguarded test-only `parse_ddg_search_results` import and no misplaced `#[cfg(test)]` block in `browser_im.rs`.

## 4. Similar-Risk Checklist
- Whenever splitting any large Rust file (e.g., future `ai_engine.rs` split), run a cross-submodule private-symbol audit and keep each `#[cfg(test)]` block in the module owning its target functions.
- Whenever adding fields to a `pub struct` with `#[derive(Default)]`, grep all struct literals across `src-tauri/src/` and prefer `..Default::default()` where appropriate.

## 5. Proposed Constitution Updates
1. **【推荐】Rust 模块拆分可见性与测试归属门禁** (`Status: Applied`):
   - *Rule*: Any Rust single-file-to-submodule split MUST elevate all cross-submodule shared helpers/structs (and externally constructed struct fields) to `pub(crate)`, keep each `#[cfg(test)]` block in the module defining its target functions, and pass `tests/sdd-rust-compile-integrity.test.mjs` plus `cargo check --tests` before marking `DONE`.
2. **Rust 结构体扩字段全量调用点核查** (`Status: Skipped`):
   - *Rule*: When adding fields to any shared Rust `pub struct` (such as `StreamOptions`), grep and update every non-`..Default::default()` struct literal across `src-tauri/src/` in the same commit.
3. **无 Cargo 沙箱时的 Rust 静态一致性前置校验** (`Status: Skipped`):
   - *Rule*: When `cargo` is unavailable in the sandbox, Phase 4 `sdd-verify` MUST NOT mark a Rust-touching feature `DONE` without running static visibility/struct-field/method-receiver checks and explicitly flagging `cargo test` as pending local sign-off.
