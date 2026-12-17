# Acceptance Verification Report: runtime-and-cli-hardening

## Verdict
**PASS** — All 6 Acceptance Criteria (`AC-1` ~ `AC-6`), 11 Atomic Tasks (`T-001` ~ `T-011`), and all security & compiler gates verified green.

## Verification Evidence
1. **Rust Compiler Hygiene (`AC-6`)**:
   - `CARGO_INCREMENTAL=0 cargo check --tests --manifest-path src-tauri/Cargo.toml`: **0 errors, 0 warnings** (zero `dead_code` warnings).
2. **Rust Unit & Real Subprocess Tests (`AC-1`, `AC-2`, `AC-3`, `AC-4`, `AC-6`)**:
   - `CARGO_INCREMENTAL=0 cargo test --manifest-path src-tauri/Cargo.toml --lib`: **107 passed, 0 failed** (1 ignored macOS-only local binary probe).
   - Verified `claude_persistent_session_reuses_same_pid_across_turns_and_resumes_after_crash` (Turn 1 PID === Turn 2 PID; crash auto-resumes via `--resume <session_id>`).
   - Verified `codex_app_server_persistent_session_reuses_same_pid_and_rebuilds_on_model_switch` (Turn 1 PID === Turn 2 PID; model switch rebuilds PID; idle reaper evicts expired sessions).
   - Verified `askpass_guard_never_puts_password_in_argv_or_script_file` & `posix_pty_open_and_resize_succeeds`.
   - Verified `sanitize_tts_text_strips_markdown_and_code_blocks` & `validate_tts_voice_and_rate_reject_injection`.
   - Verified `collects_claude_and_codex_models_from_local_config_and_presets`.
3. **Frontend Type Check & Production Build (`AC-2` ~ `AC-6`)**:
   - `npm run build` (`vue-tsc --noEmit && vite build`): **0 errors**, clean production build.
4. **Node Behavioral & 3-Way Contract Tests (`AC-2` ~ `AC-6`)**:
   - `node --test tests/sdd-cli-model-switcher.test.mjs tests/sdd-ssh-pty-auth.test.mjs tests/sdd-interview-edge-tts.test.mjs tests/sdd-browser-im-ux.test.mjs tests/sdd-real-business-behavior.test.mjs`: **15/15 passed, 0 failed**.
   - Verified 3-way command parity (`tauri.ts <-> lib.rs <-> web_server.rs`), memory-only SSH password isolation (never written to `localStorage`), and `T-006b` sandbox `EPERM`/`EACCES` resilience.
