# Tasks: e2e-crash-security-and-ui-hardening

## Wave 1: Core P0/P1/P2 Fixes (Parallel-Safe Disjoint Ownership)

- [x] T-001: 修复 P0 首屏 TDZ 崩溃、P1 跨视图打开内置浏览器并删除无用 `ProjectsView.vue`
  - **ACs**: AC-1, AC-2 (DEC-002)
  - **Baseline**: N/A
  - **Files**: `src/views/AssistantWorkspaceView.vue`, `src/App.vue`, `src/views/ProjectsView.vue`, `tests/sdd-p0-p1-workspace-browser.test.mjs`
  - **Verify**: `node --test tests/sdd-p0-p1-workspace-browser.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-002: 修复 P1 桌面端 CSP `frame-src` 与 Web Access Token 鉴权及 CORS 白名单加固
  - **ACs**: AC-3, AC-4 (DEC-001)
  - **Baseline**: N/A
  - **Files**: `src-tauri/tauri.conf.json`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`, `src/components/SettingsModal.vue`, `tests/sdd-p1-csp-web-auth.test.mjs`
  - **Verify**: `node --test tests/sdd-p1-csp-web-auth.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

- [x] T-003: 修复 P2 最小窗口（1024×680）弹窗溢出与网页模式 `.pdf` 优雅解析
  - **ACs**: AC-5
  - **Baseline**: N/A
  - **Files**: `src/components/MultiEngineTeamModal.vue`, `src/components/OfficeStudioModal.vue`, `src/utils/officeSuiteEngine.ts`, `tests/sdd-p2-modal-pdf-hardening.test.mjs`
  - **Verify**: `node --test tests/sdd-p2-modal-pdf-hardening.test.mjs`
  - **Depends on**: None
  - **Parallel**: Yes (disjoint files)

## Wave 2: Real Browser Homepage Smoke Test & Full Build Gate

- [x] T-004: 新增真实浏览器首页启动冒烟测试（零崩溃 + 跨页内置浏览器 + 1024×680 弹窗适配）并跑通全量门禁
  - **ACs**: AC-1, AC-2, AC-5, AC-6
  - **Baseline**: N/A
  - **Files**: `tests/sdd-real-homepage-smoke.test.mjs`
  - **Verify**: `npm run build && node --test tests/sdd-*.test.mjs`
  - **Depends on**: T-001, T-002, T-003
  - **Parallel**: No (depends on Wave 1 + built dist/)
