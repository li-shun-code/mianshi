# Bugfix Record — `2026-12-16-rust-commands-split-compile`

## 1. Symptom & Reproduction
- **Symptom**: Running `cd src-tauri && cargo test` failed to compile with **27 lib errors and 30 test errors** plus **2 compiler warnings**, blocking desktop startup and packaging.
- **Reproduction**:
  - `cd /Users/ls/code/mianshi/src-tauri && cargo test`
  - Static regression reproduction: `node --test tests/sdd-rust-compile-integrity.test.mjs` (4/4 failed before fix).

## 2. Root Cause
1. **Cross-submodule visibility loss after `commands.rs` refactor (`E0425` / `E0422` / `E0277`)**:
   - Splitting monolithic `src-tauri/src/commands.rs` into 12 submodules under `src-tauri/src/commands/` left 8 shared internal helpers/structs private (`fn` / `struct` without `pub(crate)`), so sibling submodules importing via `use super::*;` could not resolve them (`commands.rs`'s `pub use <submod>::*;` re-exports `pub` and `pub(crate)` items, not private items):
     - `ssh.rs`: `configure_tokio_no_window`, `build_platform_command`, `normalize_local_dir` (called from `browser_im.rs`, `git_workspace.rs`, `mcp_skills.rs`)
     - `workspace_chat.rs`: `TextStreamDelta` (and its `delta` field, constructed in `resume.rs`), `decode_xml_entities`, `strip_html_to_text` (called from `browser_im.rs`)
     - `interviewers.rs`: `query_interviewers` (called from `interview.rs`)
     - `browser_im.rs`: `extract_attr_value` (called from `workspace_chat.rs`)
     - `resume.rs`: `extract_json_block` (called from `workspace_chat.rs`)
   - Additionally, the original `#[cfg(test)] mod tests` block from `commands.rs` (testing `strip_html_to_text`, `extract_docx_text_from_reader`, `collect_valid_project_dirs`) was placed at the bottom of `browser_im.rs`, causing 3 extra test compilation errors and an unused `use super::*;` warning.
2. **Incomplete `StreamOptions` struct literal (`E0063`)**:
   - `commands/workspace_chat.rs:1306` (`project_chat_workspace`) did not initialize the 3 Phase 2 fields (`prompt_cache_key`, `volatile_turn_context`, `mcp_servers_json`) and did not use `..Default::default()`.
3. **Wrong receiver type for `.pointer()` (`E0599`)**:
   - `ai_core/sse.rs:94` called `usage.pointer("/prompt_tokens_details/cached_tokens")` on `&serde_json::Map<String, Value>`, which lacks `.pointer()` (defined on `serde_json::Value`).
4. **Unused lib-build import warning**:
   - `ai_engine.rs:14` unconditionally imported `parse_ddg_search_results`, which is only called inside `#[cfg(test)] mod tests`.

## 3. Regression Test (TDD Red -> Green)
- **File**: `tests/sdd-rust-compile-integrity.test.mjs`
- **Tests**:
  1. `commands/*.rs cross-submodule references never target private items`
  2. `all StreamOptions struct literals initialize all fields or use ..Default::default()`
  3. `ai_core/sse.rs does not call .pointer() on serde_json::Map`
  4. `no known compiler warnings in ai_engine.rs and browser_im.rs`
- **Red**: All 4 tests failed with the exact 12 cross-submodule private refs, 3 missing `StreamOptions` fields, `usage.pointer(` match, and 2 warning patterns.
- **Green**: All 4 tests pass (`4/4 pass`).

## 4. Fix & Verification
- **Changed Files**:
  - `src-tauri/src/ai_core/sse.rs`: Replaced `usage.pointer(...)` with `usage.get("prompt_tokens_details").and_then(|v| v.get("cached_tokens"))`.
  - `src-tauri/src/ai_engine.rs`: Moved `parse_ddg_search_results` import into `#[cfg(test)] mod tests`.
  - `src-tauri/src/commands/ssh.rs`: Elevated `configure_tokio_no_window`, `build_platform_command`, `normalize_local_dir` to `pub(crate)`.
  - `src-tauri/src/commands/interviewers.rs`: Elevated `query_interviewers` to `pub(crate)`.
  - `src-tauri/src/commands/resume.rs`: Elevated `extract_json_block` to `pub(crate)`.
  - `src-tauri/src/commands/browser_im.rs`: Elevated `extract_attr_value` to `pub(crate)` and removed misplaced `#[cfg(test)] mod tests`.
  - `src-tauri/src/commands/workspace_chat.rs`: Elevated `TextStreamDelta` (+ `delta` field), `decode_xml_entities`, `strip_html_to_text` to `pub(crate)`, populated `prompt_cache_key: Some(format!("project-chat:{session_key}"))`, `volatile_turn_context: None`, `mcp_servers_json: None`, and relocated `#[cfg(test)] mod tests` to `workspace_chat.rs`.
  - `tests/sdd-rust-compile-integrity.test.mjs`: Added permanent compile-integrity regression guard.
- **Verification**:
  - `node --test tests/sdd-rust-compile-integrity.test.mjs`: **4/4 PASS**
  - `node --test $(ls tests/sdd-*.test.mjs | grep -v sdd-real-homepage-smoke)`: **148/148 PASS**
  - `npm run build` (`vue-tsc --noEmit && vite build`): **PASS (0 errors)**
  - Local Rust verification command (sandbox blocks `~/.cargo/bin`): `cd /Users/ls/code/mianshi/src-tauri && cargo test`
