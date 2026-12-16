# Tasks — model-capabilities-and-office-suite

- [x] T-001: 实现模型能力配置中心 `modelCapabilitiesStore.ts`（主流预设推导 + 按模型覆盖持久化 + KV 同步）
  - **ACs**: AC-1
  - **Files**: `tests/sdd-model-capabilities-and-office-suite.test.mjs`, `src/utils/modelCapabilitiesStore.ts`
  - **Verify**: `node --test tests/sdd-model-capabilities-and-office-suite.test.mjs`
  - **Depends on**: None

- [x] T-002: 实现 Rust 后端多模态图片与思考等级参数透传（`ai_engine.rs` / `commands.rs` / `web_server.rs` / `tauri.ts`）
  - **ACs**: AC-3
  - **Files**: `tests/sdd-model-capabilities-and-office-suite.test.mjs`, `src-tauri/src/ai_engine.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`
  - **Verify**: `node --test tests/sdd-model-capabilities-and-office-suite.test.mjs`
  - **Depends on**: T-001

- [x] T-003: 实现前端模型能力配置 UI 与对话联动（`ModelSwitcher.vue` / `AiSettingsView.vue` / `AssistantWorkspaceView.vue` 上下文上限、图片上传与思考等级选择器）
  - **ACs**: AC-1, AC-2
  - **Files**: `tests/sdd-model-capabilities-and-office-suite.test.mjs`, `src/components/ModelSwitcher.vue`, `src/views/AiSettingsView.vue`, `src/views/AssistantWorkspaceView.vue`
  - **Verify**: `node --test tests/sdd-model-capabilities-and-office-suite.test.mjs`
  - **Depends on**: T-001, T-002

- [x] T-004: 实现纯本地 OOXML 办公文档生成与解析核心引擎（`.pptx` / `.docx` / `.xlsx` / `.csv` + Rust `parse_office_document` / `save_binary_file`）
  - **ACs**: AC-4, AC-5
  - **Files**: `tests/sdd-model-capabilities-and-office-suite.test.mjs`, `src/utils/officeSuiteEngine.ts`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`
  - **Verify**: `node --test tests/sdd-model-capabilities-and-office-suite.test.mjs`
  - **Depends on**: None

- [x] T-005: 实现独立「办公文档工坊」`OfficeStudioModal.vue` 并接入对话区（附件解析 + AI 蓝图一键导出 + 导入文档改写/汇总/跨格式互转）
  - **ACs**: AC-4, AC-5, AC-6
  - **Files**: `tests/sdd-model-capabilities-and-office-suite.test.mjs`, `src/components/OfficeStudioModal.vue`, `src/views/AssistantWorkspaceView.vue`
  - **Verify**: `node --test tests/sdd-model-capabilities-and-office-suite.test.mjs`
  - **Depends on**: T-003, T-004

- [x] T-006: 完善全链路真实行为测试（生成→解压校验→往返解析 round-trip + 模型联动）并执行全量回归与生产构建 `npm run build`
  - **ACs**: AC-7
  - **Files**: `tests/sdd-model-capabilities-and-office-suite.test.mjs`
  - **Verify**: `node --test tests/sdd-*.test.mjs && npm run build`
  - **Depends on**: T-001, T-002, T-003, T-004, T-005
