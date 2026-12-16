# Spec: e2e-crash-security-and-ui-hardening

## 1. 背景与目标（What & Why）
在真实 Chrome 浏览器端到端实测（1360×860 与 1024×680 双视口）与后端契约安全审查中，发现当前版本（`HEAD 70fa02d`）存在 **1 个 P0 阻塞级崩溃、3 个 P1 功能/安全缺陷、2 个 P2 适配/边界问题**，且现有测试缺乏真实挂载首页组件（`App.vue` + `AssistantWorkspaceView.vue`）的运行时冒烟覆盖。

本特性目标：
1. **彻底根除 P0 首屏崩溃**：修复 `AssistantWorkspaceView.vue` 初始化 TDZ 报错，并排查同文件与 `App.vue` 的 `immediate: true` watcher 声明顺序。
2. **修复 P1 跨视图交互与桌面安全缺陷**：
   - 修复从非主视图（资料库、简历中心、模拟面试、知识巩固等）打开「内置浏览器」抽屉失效的问题。
   - 放行 Tauri WebView CSP 的 `frame-src`，使桌面端内置浏览器 `<iframe>` 可正常预览本地开发服务器与外部网页。
   - 加固 Web Access 局域网模式：为 `/api/invoke/*`、`/api/kv`、`/api/events` 增加访问令牌（Token）鉴权与严格 CORS 校验，消除 `0.0.0.0` + `*` 带来的未授权命令执行风险。
3. **修复 P2 窄屏弹窗溢出与网页模式 PDF 边界**：
   - 适配最小窗口（1024×680）下的 `MultiEngineTeamModal` 与 `OfficeStudioModal` 宽高与滚动区，避免裁切底部按钮。
   - 修复非 Tauri 网页模式下 `OfficeStudioModal` 上传 `.pdf` 被误当成损坏 ZIP 报错的问题。
4. **补齐真实首页挂载与核心交互冒烟测试**：新增可重复执行的真实浏览器/DOM 挂载与运行时断言测试，确保首屏零 `ReferenceError`、零未捕获 Vue 警告、跨页打开内置浏览器生效、且后端鉴权与前端适配具备行为级回归测试。

## 2. 范围边界（In Scope / Out of Scope）
### In Scope
- `src/views/AssistantWorkspaceView.vue`：TDZ 修复及所有 `immediate: true` watcher 的引用声明顺序审计。
- `src/App.vue` 与 `src/views/AssistantWorkspaceView.vue`：跨页面触发「内置浏览器」的可靠状态传递（不再依赖同步 `window.dispatchEvent` 时组件已挂载）。
- `src-tauri/tauri.conf.json`：补充 `frame-src` 策略（保持 `script-src 'self'` 等既有安全限制不降级）。
- `src-tauri/src/web_server.rs`、`src/api/tauri.ts`、`src/components/SettingsModal.vue`：Web Access 随机访问令牌生成/校验、CORS 白名单收紧、前端自动携带 Token 与设置页展示/复制 Token。
- `src/components/MultiEngineTeamModal.vue`、`src/components/OfficeStudioModal.vue`、`src/utils/officeSuiteEngine.ts`：1024×680 最小视口响应式尺寸与内部滚动适配；网页模式 `.pdf` 上传优雅处理（文本提取或清晰引导，不抛 ZIP 损坏异常）。
- 新增自动化测试：真实挂载/浏览器冒烟测试 + Rust 鉴权/CORS 单元测试 + 前端工具/组件行为测试。
- 清理无引用的死代码视图 `src/views/ProjectsView.vue`（DEC-002）。

### Out of Scope
- 前端主包体代码分割重构（5.44 MB chunk 拆包优化留待后续独立性能优化需求）。
- 非本次审计涉及的新业务功能扩展。

## 3. 验收标准（Acceptance Criteria）

### AC-1：P0 首页主工作区零崩溃启动与 TDZ 清零
- **Given** 启动前端页面（`vite dev` 或 `vite preview` 构建产物）并进入默认主视图 `AssistantWorkspaceView`
- **When** 页面完成初始挂载并渲染主对话区、输入框及顶栏「工作台工具」
- **Then**
  - 控制台与页面运行时 **0 条 `ReferenceError`**（不再出现 `Cannot access 'rightPanelOpen' before initialization` 或压缩后的同名错误）
  - **0 条 `[Vue warn]: Unhandled error during execution of watcher callback / setup function`**
  - `AssistantWorkspaceView.vue` 与 `App.vue` 中所有 `{ immediate: true }` watcher 访问的响应式变量与函数均在其声明之后使用

### AC-2：P1 跨页面打开「内置浏览器」100% 生效
- **Given** 用户当前停留在非主视图（如「资料库」「简历中心」「模拟面试」「知识巩固」）
- **When** 用户点击左下角「工具箱与扩展 → 内置浏览器」或通过 `Cmd/Ctrl + K` 命令面板触发「内置浏览器」
- **Then**
  - 应用切换到主工作区视图，且「内置浏览器」右侧抽屉**自动打开**（无论此前 `AssistantWorkspaceView` 是否已挂载）
  - 当已在主工作区视图时，触发同一入口仍正常打开（并支持传入目标 URL 跳转）

### AC-3：P1 桌面端 CSP 允许内置浏览器 `<iframe>` 预览
- **Given** `src-tauri/tauri.conf.json` 的安全策略配置
- **When** 桌面端 `BuiltinBrowserDrawer` 通过 `<iframe :src="activeUrl">` 加载本地开发端口（如 `localhost` / `127.0.0.1`）或外部网页地址
- **Then**
  - `tauri.conf.json` 的 `csp` 显式包含 `frame-src`，允许 `self`、`localhost`、`127.0.0.1` 及标准 `http:`/`https:` 预览地址
  - 既有 `default-src`、`script-src`、`connect-src`、`img-src`、`style-src` 安全基线不被放宽

### AC-4：P1 Web Access 鉴权与 CORS 加固
- **Given** 用户在设置中启用 Web Access（尤其是开启 `allow_lan` 绑定 `0.0.0.0` 局域网访问）
- **When** 外部客户端访问 `/api/invoke/*`、`/api/kv` 或 `/api/events`
- **Then**
  - 服务端启动时生成高熵随机 `access_token`（可通过 `WebServerStatus` 返回给桌面端 UI 展示，并支持一键复制带 Token 的访问链接或独立 Token）
  - 未携带有效 Token（请求头 `Authorization: Bearer <token>`、`X-DevNote-Token: <token>`，或 SSE `/api/events` 查询参数 `?token=<token>`）的敏感 API 请求返回 `401 Unauthorized`（局域网模式下强制校验；本机未开启局域网时保持同源可用或统一携带 Token）
  - HTTP 响应不再无条件返回 `Access-Control-Allow-Origin: *`，改为仅对受信任同源/本机/局域网匹配 Origin 回显，并声明允许 `Authorization, X-DevNote-Token` 请求头
  - 浏览器端前端（`src/utils/tauri.ts`）自动读取 URL `?token=` 并持久化到 `localStorage`，所有 `/api/invoke/*`、`/api/kv`、`/api/events` 请求自动附带 Token；若 Token 失效/缺失则提示用户输入 Token
  - 既有 IM Webhook（`/api/im/webhook/*`）仍按自身渠道校验机制正常工作

### AC-5：P2 最小窗口（1024×680）弹窗适配与网页模式 `.pdf` 优雅处理
- **Given** 窗口处于最小尺寸 `1024×680`
- **When** 打开 `MultiEngineTeamModal`（「多引擎协同」）或 `OfficeStudioModal`（「办公文档工坊」）
- **Then**
  - 弹窗宽度使用 `min(..., 92vw/94vw)` 响应式约束，不超出视口左右边界
  - 弹窗总高度不超过 `680px`（内部主体区域设置 `max-h` 与纵向滚动），底部操作按钮完整可见且可点击
- **Given** 应用运行在非 Tauri 网页/浏览器模式
- **When** 用户在 `OfficeStudioModal` 中选择或上传 `.pdf` 文件
- **Then**
  - 不再把 `.pdf` 送入仅支持 ZIP/OOXML 的 `parseOfficeBuffer` 触发压缩包损坏报错
  - 网页模式能够提取 PDF 可读文本（或对扫描/加密 PDF 给出清晰的非崩溃提示，说明桌面端 Tauri 模式支持完整解析）

### AC-6：真实首页启动冒烟测试与全量门禁
- **Given** 项目完成全部修复并构建 `npm run build`
- **When** 运行全量自动化测试套件与真实页面启动冒烟测试
- **Then**
  - 新增真实页面启动/挂载冒烟测试：真实启动页面或挂载根应用（含 `AssistantWorkspaceView`），验证零 `ReferenceError`、零未捕获 Vue 异常、跨视图打开内置浏览器生效、1024×680 视口弹窗不溢出
  - 所有既有与新增 Node 测试 100% 通过（0 fail / 0 skip）
  - `npm run build`（`vue-tsc && vite build`）零错误通过
  - Rust 侧代码保持零 `.unwrap()` 风险且兼容 `cargo test`（如本机无 `cargo`，需在验证报告中如实注明并提供静态与单元测试覆盖）

## 4. 非功能与宪法约束（`.sdd/constitution.md`）
- 视觉与组件严格遵循护眼低饱和 slate 色系（`#0F172A` / `#1E293B` / `#475569` + `#F7F8FA` / `#FFFFFF` + `#336699`），严禁紫色、严禁 `backdrop-blur`、严禁原生 `alert`/`confirm`/`prompt`。
- Rust 代码严禁对不可信 HTTP 请求头/查询参数/JSON 使用 `.unwrap()`；Windows 子进程保持 `CREATE_NO_WINDOW`。
- 所有测试必须测试真实业务路径，严禁 `test.skip` 或空桩断言。
