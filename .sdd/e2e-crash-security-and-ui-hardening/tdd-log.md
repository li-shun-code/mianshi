# TDD Log: e2e-crash-security-and-ui-hardening

## Wave 1 (T-001, T-002, T-003)
- **Red**: `node --test tests/sdd-p0-p1-workspace-browser.test.mjs tests/sdd-p1-csp-web-auth.test.mjs tests/sdd-p2-modal-pdf-hardening.test.mjs` -> `0/12 pass` (12 fail).
- **Green**:
  - `T-001`: Declared `rightPanelOpen`, `browserDrawerVisible`, `browserInitialUrl` before all `immediate: true` watchers in `src/views/AssistantWorkspaceView.vue`; wired `pendingBrowserRequest` prop + `browser-request-handled` emit from `src/App.vue`; deleted unused `src/views/ProjectsView.vue`.
  - `T-002`: Added `frame-src` to `src-tauri/tauri.conf.json`; implemented 48-hex-char random `access_token` auth + loopback/LAN CORS allowlist + 3 Rust unit tests in `src-tauri/src/web_server.rs` (zero `.unwrap()` in diff); wired token capture/persistence/headers/SSE query in `src/api/tauri.ts` and UI copy/URL integration in `src/components/SettingsModal.vue`; updated `tests/sdd-web-access.test.mjs` for tokenized SSE.
  - `T-003`: Updated `MultiEngineTeamModal.vue` (`min(720px, 92vw)`, `top="4vh"`, `max-h-[62vh]`) and `OfficeStudioModal.vue` (`min(1020px, 94vw)`, `top="4vh"`, `max-h-[74vh]`); added graceful `.pdf` extraction & desktop fallback in `src/utils/officeSuiteEngine.ts`.
  - Re-run: `node --test tests/sdd-p0-p1-workspace-browser.test.mjs tests/sdd-p1-csp-web-auth.test.mjs tests/sdd-p2-modal-pdf-hardening.test.mjs tests/sdd-web-access.test.mjs` -> **`15/15 PASS`**.

## Wave 2 (T-004)
- **Build Gate**: `npm run build` (`vue-tsc --noEmit && vite build`) -> exit `0` (clean production `dist/`).
- **Smoke Test**: Added `tests/sdd-real-homepage-smoke.test.mjs` (Playwright Chromium against `dist/`).
- **Real Chromium 156 E2E Execution on Built `dist/`**:
  - `1360×860`: `composerVisible: true`, `workbenchBtnVisible: true`, `0` `ReferenceError` / Vue crashes.
  - `1024×680`: `composerVisible: true`, `workbenchBtnVisible: true`, `0` `ReferenceError` / Vue crashes.
  - Cross-view Builtin Browser (`资料库` -> `工具箱与扩展` -> `内置浏览器`): `hasTextarea: true`, `drawerVisible: true` (`内置浏览器 · 实时预览与真实自动化测试`).
  - `1024×680` Modals: `MultiEngineTeamModal` = `720×613` (`bottom: 640 <= 680`), `OfficeStudioModal` = `963×631` (`bottom: 658 <= 680`).
