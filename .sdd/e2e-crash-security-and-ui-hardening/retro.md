# Retrospective: e2e-crash-security-and-ui-hardening

## 1. Feature Summary
- **Feature**: `e2e-crash-security-and-ui-hardening`（`2026-12-16`，状态：`DONE`）
- **Scope & Outcome**: 修复真实浏览器实测发现的 1 个 P0 首屏 TDZ 崩溃、3 个 P1 功能/安全缺陷（跨视图打开内置浏览器、Tauri CSP `frame-src`、Web Access 全局 Token 鉴权与 CORS 白名单）、2 个 P2 边界问题（`1024×680` 弹窗溢出、网页模式 `.pdf` 解析），删除零引用旧视图 `src/views/ProjectsView.vue`（`-3,024` 行），并补齐真实浏览器首页启动冒烟测试与 `401` 未授权异步容错。
- **Final Verification**: `npm run build`（3,583 模块）通过；Rust `cargo test` **`17/17`** 通过；Node `node --test tests/*.mjs` **`91/91`** 非浏览器用例 + 真实 Chrome / Chromium 156 双视口（`1360×860`、`1024×680`）端到端验收全部通过。

## 2. What Went Well
- **Wave 1 并行切片干净无冲突**：`T-001`（工作区 TDZ + 跨视图内置浏览器 + 删旧视图）、`T-002`（CSP + Web Access Token/CORS）、`T-003`（窄屏弹窗 + PDF 网页解析）文件归属完全互斥，零合并冲突。
- **真实浏览器冒烟测试立竿见影（`T-004` / `AC-6`）**：新加的 `tests/sdd-real-homepage-smoke.test.mjs` 在首次真实 Chrome 验收中直接抓出 `AC-4` 引入 `401 Unauthorized` 后的真实隐藏 Bug——`aiProviderStore.ts` / `ModelSwitcher.vue` 未捕获 `401` Promise 拒绝导致首页 `pageerror`。
- **机械式宪章审计有效拦截回退**：Phase 4 的 `git diff` 静态扫描成功拦截了 `web_server.rs` 中 `active_auth_context()` 新引入的 `.lock().unwrap()`，在交付前改为安全 `PoisonError` 处理。

## 3. Friction & Root Causes

| 编号 | 摩擦 / 逃逸现象 | 关联任务 / AC | 根本原因 |
|---|---|---|---|
| **F-1** | P0 首屏 `rightPanelOpen` TDZ 崩溃在早期静态检查与 30+ 单测中完全逃逸 | `T-001` / `AC-1` | `vue-tsc` 不校验 `<script setup>` 内 `watch(..., { immediate: true })` 的运行时声明顺序；既有 `sdd-*.test.mjs` 偏重源码正则断言，缺乏真实挂载 `App.vue` + `AssistantWorkspaceView.vue` 的浏览器运行门禁。 |
| **F-2** | 删除 `ProjectsView.vue`（`DEC-002`）与改造 SSE `?token=`（`T-002`）后，7 条历史测试断裂 | `T-001`, `T-002` / `DEC-002` | `plan.md` 仅检查了 `src/` 内零引用，未在删文件/改契约前同步检索 `tests/` 中的硬编码路径和旧字面量正则（如 `sdd-web-access.test.mjs` 硬编码 `new EventSource('/api/events')`）。 |
| **F-3** | 开启 Web Access 401 鉴权后，未登录网页首页抛出未捕获 `pageerror: unauthorized` | `T-002`, `T-004` / `AC-4`, `AC-6` | `aiProviderStore.ts` 的 `ensureProvidersLoaded()` 未捕获 `listAiProviders()` 异常，且 `ModelSwitcher.vue` 等 3 处 `onMounted` 调用均为 `void ensureProvidersLoaded()` 无 `.catch()` 兜底。 |
| **F-4** | `sdd-real-homepage-smoke.test.mjs` 首次在本机运行因缺少 `chromium_headless_shell-1208` 启动失败 | `T-004` / `AC-6` | 初版脚本写死默认 `p.chromium.launch(headless=True)`，未按 `channel="chrome"` → `channel="chromium"` → 默认引擎做环境自适应回退。 |
| **F-5** | `T-001` TDZ 守卫正则首次出现误报 | `T-001` / `AC-1` | 正则未容忍 Prettier 风格的尾随逗号 `{ immediate: true },`，跨匹配了中间函数体内的 `activeProject.value`。 |

## 4. Actionable Takeaways
1. **将真实浏览器冒烟纳入主视图改动必过门禁**：凡触及 `App.vue`、`AssistantWorkspaceView.vue`、全局 Store 或 `tauri.ts` 的改动，必须运行 `tests/sdd-real-homepage-smoke.test.mjs` 验证零 `pageerror` 与关键弹窗视口不溢出。
2. **统一 `onMounted` 异步加载容错**：全局 Store 的懒加载入口（`ensure*` / `init*`）应对 `401` 与离线错误内部兜底，避免页面在未鉴权 Web 模式下产生未捕获 Promise 拒绝。
3. **删文件或改契约先扫 `tests/`**：执行 `DEC-*` 清理旧文件或修改桥接协议前，先 `grep -rn <filename_or_symbol> tests/` 纳入本轮任务清单，并在 Green 阶段跑全量 `node --test tests/*.mjs`。
4. **后续独立性能优化项**：当前前端主包 `dist/assets/index-*.js` 体积为 `5.44 MB`（gzip `1.71 MB`），建议在后续独立需求中按视图与重型弹窗（Mermaid / ECharts / Markmap / OfficeStudio）做动态懒加载与 `manualChunks` 拆分。

## 5. Proposed Constitution Updates
以下建议待你确认后才会写入 `.sdd/constitution.md`（未批准前不会改动宪章）：

1. **【推荐】真实浏览器启动冒烟门禁**（Status: `Pending`）
   - 规则内容：任何修改根视图（`App.vue`、`AssistantWorkspaceView.vue`）、全局 Store 或 `src/api/tauri.ts` 桥接层的特性，交付前必须运行 `tests/sdd-real-homepage-smoke.test.mjs`（支持 `chrome` → `chromium` 自动回退），在 `1360×860` 与 `1024×680` 双视口下验证 `0` `pageerror`、`0` Vue 未捕获错误及核心弹窗不溢出，不得仅以 `vue-tsc` 或源码正则单测替代运行时验证。
2. **Vue `<script setup>` 声明顺序与 `onMounted` 异步容错**（Status: `Pending`）
   - 规则内容：所有 `{ immediate: true }` watcher 访问的 `ref`/`computed` 必须声明在 watcher 之前以杜绝 TDZ；所有在 `onMounted` 中触发的异步初始化函数（如 `ensureProvidersLoaded`、KV 同步）必须在 Store 内部或调用处捕获 `401`/网络异常，严禁产生未处理 Promise 拒绝。
3. **删除文件与变更跨端契约的全量测试反查**（Status: `Pending`）
   - 规则内容：删除任意 `src/` 文件或修改 IPC/HTTP/SSE 契约时，必须在规划阶段反查 `tests/` 引用并在验收阶段跑通全量 `node --test tests/*.mjs`（含历史测试套件），禁止仅跑新增测试就宣布通过。
