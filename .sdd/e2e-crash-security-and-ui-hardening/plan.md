# Technical Plan: e2e-crash-security-and-ui-hardening

## 1. Architecture & Data Flow

### 1.1 P0 TDZ 崩溃修复与 P1 跨视图内置浏览器通信 (`T-001`)
- **P0 (`src/views/AssistantWorkspaceView.vue`)**:
  - 将 `const rightPanelOpen = ref(false);`（以及所有被 `immediate: true` watcher 同步读取/写入的 ref）声明位置提前到对应的 `watch(..., { immediate: true })` 之前。
  - 逐一审计 `AssistantWorkspaceView.vue` 与 `App.vue` 中全部 `immediate: true` watcher，确保不存在任何暂时性死区（TDZ）或未初始化函数/ref 引用。
- **P1 跨视图打开内置浏览器 (`src/App.vue` ↔ `src/views/AssistantWorkspaceView.vue`)**:
  - `App.vue` 新增响应式请求状态：`const pendingBrowserRequest = ref<{ nonce: number; url: string } | null>(null);`
  - `handleOpenBuiltinBrowser(url?: string)` 改为：设置 `pendingBrowserRequest.value = { nonce: Date.now(), url: url || '' }`，并将 `activeView.value = 'assistant'`；若当前已在 `assistant` 视图，直接响应 prop 变化打开抽屉；若从其他视图切换而来，`AssistantWorkspaceView` 挂载后立即通过 `watch(() => props.pendingBrowserRequest, ..., { immediate: true })`（声明在 `browserDrawerOpen` / `browserInitialUrl` 之后！）消费该请求、打开 `BuiltinBrowserDrawer` 并触发 `emit('browser-request-handled', req.nonce)` 清理待办，彻底摆脱对同步 `window.dispatchEvent` 时序的脆弱依赖（同时保留对 `devnote:open-browser` 事件的兼容）。
- **死代码清理 (`DEC-002`)**:
  - 已确认 `src/` 中对 `ProjectsView` 的引用数为 `0`，直接删除 `src/views/ProjectsView.vue`。

### 1.2 P1 桌面端 CSP 与 Web Access Token 鉴权 + CORS 收紧 (`T-002`, `DEC-001`)
- **Tauri CSP (`src-tauri/tauri.conf.json`)**:
  - 在 `app.security.csp` 中显式追加 `frame-src 'self' http://localhost:* http://127.0.0.1:* http: https:;`，保持 `default-src`、`script-src 'self'`、`connect-src`、`img-src`、`style-src` 不变。
- **Rust Web Server (`src-tauri/src/web_server.rs`)**:
  - `WebServerStatus` 增加字段：
    - `pub access_token: String`（serde `camelCase` → `accessToken`）
    - `local_url` / `lan_url` 保持基础 URL，同时前端或后端提供带 `?token=` 的一键访问地址（`local_url` 保持兼容，或在 `SettingsModal` 拼接 `?token=` 并在 `WebServerStatus` 中返回 `accessToken`；为避免破坏既有测试中对 `localUrl` 的预期，保持 `localUrl` / `lanUrl` 为基础地址，新增 `accessToken: String`，并在 `SettingsModal.vue` 的复制/打开按钮自动拼接 `?token=${accessToken}` 同时独立展示可复制 Token）。
  - `RunningServer` 保存 `access_token: String`（使用 `rand::RngCore` 生成 24 字节 48 位小写十六进制高熵令牌，每次启动生成新令牌）。
  - `read_http_request` 返回 `HttpRequest { method, path, headers: HashMap<String, String>, body: Vec<u8> }`（Header 键统一小写，不使用 `.unwrap()`）。
  - 新增纯函数（便于 Rust 单元测试）：
    - `extract_request_token(path: &str, headers: &HashMap<String, String>) -> Option<String>`：依次检查 `authorization`（`Bearer <token>`）、`x-devnote-token`、URL 查询参数 `token=`（支持简单 percent-decode / trim）。
    - `is_token_authorized(expected: &str, provided: Option<&str>) -> bool`：常量时间字节比较，空 token 直接拒绝。
    - `resolve_allowed_cors_origin(origin: Option<&str>, port: u16, allow_lan: bool) -> Option<String>`：仅允许本机 loopback（`127.0.0.1` / `localhost`）或 `allow_lan == true` 时的私有局域网 IPv4（`10.*` / `172.16-31.*` / `192.168.*`）且端口匹配的 Origin；否则不返回 `Access-Control-Allow-Origin`（彻底移除 `*`）。
  - 鉴权强制点：`handle_connection` 对 `/api/invoke/*`、`/api/kv`、`/api/events` 强制校验 Token，未通过返回 `401 Unauthorized` JSON `{ "ok": false, "error": "Unauthorized: missing or invalid Web Access token" }`。
  - `/api/im/webhook/*` 保持原有 IM 渠道逻辑不变；静态资源 `GET /`、`/*.js`、`/*.css` 无需 Token 即可加载前端 SPA（由前端引导读取 URL `?token=` 或输入 Token）。
  - `write_response` 与 `handle_sse` 动态写入匹配的白名单 `Access-Control-Allow-Origin`（有匹配时才写 + `Vary: Origin`），并在 `Access-Control-Allow-Headers` 中放行 `Content-Type, Authorization, X-DevNote-Token`。
- **前端桥接 (`src/api/tauri.ts`) 与设置界面 (`src/components/SettingsModal.vue`)**:
  - `tauri.ts` 新增 `WEB_ACCESS_TOKEN_KEY = 'devnote.web.accessToken'` 与工具函数：
    - `captureWebAccessTokenFromLocation()`：网页模式下自动提取 `window.location.search` 中的 `token` 参数存入 `localStorage`，并通过 `history.replaceState` 去除地址栏中的敏感 token 参数。
    - `getWebAccessToken()` / `setWebAccessToken(token: string)`。
    - `invoke()`、`syncWebKvGet()`、`syncWebKvSet()` 自动附加 `X-DevNote-Token` 与 `Authorization: Bearer <token>` 请求头；`getSharedEventSource()` 自动附带 `?token=${encodeURIComponent(token)}`。
  - `WebServerStatus` 接口增加 `accessToken?: string`。
  - `SettingsModal.vue` 的「Web 访问」Tab：展示当前会话访问令牌（脱敏/复制）并在「复制」「在浏览器打开」「复制局域网地址」时自动拼接 `?token=...`，方便用户一键免输入打开。

### 1.3 P2 1024×680 弹窗适配与网页模式 `.pdf` 处理 (`T-003`)
- **`src/components/MultiEngineTeamModal.vue`**:
  - `<el-dialog>` 改为 `width="min(720px, 92vw)" top="4vh"`，主体区域包裹 `max-h-[62vh] overflow-y-auto pr-1`，确保在 `1024×680` 视口下总高度不超过 `680px` 且底部按钮完整可见。
- **`src/components/OfficeStudioModal.vue`**:
  - `<el-dialog>` 改为 `width="min(1020px, 94vw)" top="4vh"`，外层容器使用 `max-h-[72vh] overflow-y-auto` 适配 `1024×680` 窗口。
  - `onBrowserFileSelected` 对 `.pdf` 走 `parseOfficeBuffer` 前分流或在 `officeSuiteEngine.ts` 中直接支持 `.pdf`：
- **`src/utils/officeSuiteEngine.ts`**:
  - 在 `parseOfficeBuffer(fileName: string, data: Uint8Array)` 中识别 `.pdf` 扩展名或 `%PDF-` 文件头，调用新增的 `extractPdfTextFromBytes(data: Uint8Array)`：
    - 解析 PDF 流中的可读文本操作符（`(...) Tj` / `[...] TJ`）并清理转义与控制字符，若提取到可读文本则返回结构化 `ParsedOfficeDocument`（`format: 'pdf'`）；
    - 若为加密/纯图片扫描 PDF（无可读文本），不抛 ZIP 损坏异常，而是返回清晰可读的引导说明（提示可在桌面端 Tauri 版使用完整 PDF 解析引擎或转为文字/DOCX）。

### 1.4 真实页面启动冒烟测试与全量回归 (`T-004`)
- 新增 `tests/sdd-real-homepage-smoke.test.mjs`：
  - 使用本机已构建的 `dist/`（启动本地静态预览或直接用 Playwright 驱动 headless Chromium）执行真实浏览器端到端冒烟：
    1. 加载首页（1360×860 与 1024×680 双视口），断言 **0 条 `pageerror` / `ReferenceError`**、**0 条 Vue unhandled error**、主输入框与顶栏工作台工具按钮成功渲染。
    2. 切换到「资料库」或「简历中心」后，点击「工具箱与扩展 → 内置浏览器」，断言页面切回主视图且内置浏览器抽屉成功打开。
    3. 在 `1024×680` 视口下打开「多引擎协同」与「办公文档工坊」弹窗，断言弹窗 `boundingBox.height <= 680` 且 `boundingBox.width <= 1024`、底部按钮处于视口可见范围。
  - 若沙箱无网络/无浏览器权限时（如离线 CI），提供优雅回退或明确标记前置要求，确保在本机开发环境下可真实启动浏览器跑通。

## 2. Target Files
- Modify: `src/views/AssistantWorkspaceView.vue`
- Modify: `src/App.vue`
- Delete: `src/views/ProjectsView.vue`
- Modify: `src-tauri/tauri.conf.json`
- Modify: `src-tauri/src/web_server.rs`
- Modify: `src/api/tauri.ts`
- Modify: `src/components/SettingsModal.vue`
- Modify: `src/components/MultiEngineTeamModal.vue`
- Modify: `src/components/OfficeStudioModal.vue`
- Modify: `src/utils/officeSuiteEngine.ts`
- Create: `tests/sdd-p0-p1-workspace-browser.test.mjs`
- Create: `tests/sdd-p1-csp-web-auth.test.mjs`
- Create: `tests/sdd-p2-modal-pdf-hardening.test.mjs`
- Create: `tests/sdd-real-homepage-smoke.test.mjs`

## 3. Constitution Alignment
- 全程遵守护眼 slate 色系（无紫色、无 `backdrop-blur`、无原生 `alert`/`confirm`/`prompt`）。
- Rust 侧对不可信 HTTP 请求头/查询参数零 `.unwrap()`；保留 `CREATE_NO_WINDOW`。
- 所有测试覆盖真实运行时/契约行为，零 `.skip()`，零空桩。
