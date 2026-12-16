# TDD Log — model-capabilities-and-office-suite

## T-001 Red -> Green
- **ACs**: AC-1 -> `T-001 / AC-1: modelCapabilitiesStore 真实执行主流预设推导、按模型覆盖与持久化切换`
- **Red**: `ENOENT: src/utils/modelCapabilitiesStore.ts`
- **Green**: 实现 `src/utils/modelCapabilitiesStore.ts`，`1/1` 通过。

## T-002 Red -> Green
- **ACs**: AC-3 -> `T-002 / AC-3: Rust ai_engine / commands / web_server / tauri.ts 完整透传 thinkingLevel、maxOutputTokens 与 image_url 多模态消息`
- **Red**: Rust 结构体与透传参数未定义（`1 pass, 1 fail`）
- **Green**: 更新 `ai_engine.rs` / `commands.rs` / `web_server.rs` / `tauri.ts`，`2/2` 通过。

## T-003 Red -> Green
- **ACs**: AC-1, AC-2 -> `T-003 / AC-1 & AC-2: ModelSwitcher、AiSettingsView 与 AssistantWorkspaceView 完成上下文、视觉图片与思考等级全链路联动`
- **Red**: 前端 3 组件尚未接线 `getEffectiveModelCapability` / `budgetTokens` / `pendingImages` / `selectedThinkingLevel`（`2 pass, 1 fail`）
- **Green**: 更新 `ModelSwitcher.vue` / `AiSettingsView.vue` / `AssistantWorkspaceView.vue`，`3/3` 通过。

## T-004 Red -> Green
- **ACs**: AC-4, AC-5 -> `T-004 / AC-4 & AC-5: officeSuiteEngine 生成真 OOXML (.pptx/.docx/.xlsx) 并通过 ZIP/XML 解压与往返解析校验，后端注册 parse_office_document 与 save_binary_file`
- **Red**: 缺少 `src/utils/officeSuiteEngine.ts` 及 Rust `parse_office_document` / `save_binary_file`（`3 pass, 1 fail`）
- **Green**: 实现 `src/utils/officeSuiteEngine.ts`（纯 TS PKZIP + OOXML 双向构建/解析）及 Rust 异步命令 `parse_office_document` / `save_binary_file`、`lib.rs` 注册、`web_server.rs` 分发、`tauri.ts` 封装，`4/4` 通过。

## T-005 Red -> Green
- **ACs**: AC-4, AC-5, AC-6 -> `T-005 / AC-6: OfficeStudioModal 支持从零生成与导入文档处理/互转，AssistantWorkspaceView 接入附件解析、AI 蓝图一键导出与工坊入口`
- **Red**: 缺少 `src/components/OfficeStudioModal.vue` 及 `AssistantWorkspaceView.vue` 接线（`4 pass, 1 fail`）
- **Green**: 创建 `src/components/OfficeStudioModal.vue`（从零生成 + 导入文档处理/跨格式互转）并在 `AssistantWorkspaceView.vue` 接入附件解析（`parseOfficeDocument`）、内联 AI 办公蓝图一键导出卡片、工具栏「办公工坊」入口与弹窗挂载，`5/5` 通过。

## T-006 Full Regression & Build Gate
- **ACs**: AC-7 -> 修复 `vue-tsc --noEmit` 暴露的 3 处真实类型/字段问题（`AssistantWorkspaceView.vue` 中图片字段 `dataBase64` 与思考等级 `hint`，以及 `ModelSwitcher.vue`/`AiSettingsView.vue` 中 `maxOutputTokens ?? 8192` 兜底）。
- **Verify**: `npm run build`（`vue-tsc --noEmit && vite build`）零错误通过；`node --test tests/sdd-model-capabilities-and-office-suite.test.mjs` `5/5` 通过；全量回归 `node --test tests/sdd-*.test.mjs` 除按 `DEC-001` 暂停的前置 Red 测试 `sdd-real-business-behavior.test.mjs` 外 `72/72` 全部通过。
