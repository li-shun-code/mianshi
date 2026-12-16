# Atomic Tasks — deepseek-hermes-assistant-shell (M1)

- [x] T-001: 护眼石墨灰文字与低饱和钢蓝主色体系（`main.css`, `constitution.md`, `MarkdownWithMermaid.vue`, `MarkmapBlock.vue`, `EchartsBlock.vue`, `InteractiveStudyBlock.vue`）
  - **ACs**: AC-1
  - **Files**: `src/styles/main.css`, `.sdd/constitution.md`, `src/components/MarkdownWithMermaid.vue`, `src/components/MarkmapBlock.vue`, `src/components/EchartsBlock.vue`, `src/components/InteractiveStudyBlock.vue`, `tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Verify**: `node --test tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Depends on**: None

- [x] T-002: 项目（文件夹）多对话 + 自由对话 + 三模式 + 三档权限模式与 `/` 命令技能注册表（`src/utils/assistantStore.ts`）
  - **ACs**: AC-2, AC-5
  - **Files**: `src/utils/assistantStore.ts`, `tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Verify**: `node --test tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Depends on**: None

- [x] T-003: 插件启用/禁用注册表、内置「资料库」更名降噪与项目知识自动沉淀接口（`pluginStore.ts`, `PluginCenterModal.vue`, `KnowledgeView.vue`, `commands.rs`, `web_server.rs`, `tauri.ts`）
  - **ACs**: AC-3, AC-5
  - **Files**: `src/utils/pluginStore.ts`, `src/components/PluginCenterModal.vue`, `src/views/KnowledgeView.vue`, `src-tauri/src/commands.rs`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`, `tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Verify**: `node --test tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Depends on**: T-001

- [x] T-004: 新建多模式超级对话主舞台（含权限模式、`/` 键盘命令技能浮层）、右侧按需画布与项目分析自动沉淀资料库闭环（`src/views/AssistantWorkspaceView.vue`）
  - **ACs**: AC-5
  - **Files**: `src/views/AssistantWorkspaceView.vue`, `tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Verify**: `node --test tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Depends on**: T-001, T-002, T-003

- [x] T-005: 重构 `src/App.vue` 为 DeepSeek 风格极简主外壳（左侧项目文件夹多对话树 + 内置资料库/插件中心 + 动态已启用插件）
  - **ACs**: AC-4
  - **Files**: `src/App.vue`, `tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Verify**: `node --test tests/sdd-deepseek-hermes-assistant-shell.test.mjs`
  - **Depends on**: T-002, T-003, T-004

- [x] T-006: 全量回归测试对齐、零紫色校验与生产构建验证
  - **ACs**: AC-6
  - **Files**: `tests/sdd-deepseek-hermes-assistant-shell.test.mjs`, 相关既有测试兼容对齐（若旧导航结构断言需同步）
  - **Verify**: `node --test tests/sdd-*.test.mjs && npm run build`
  - **Depends on**: T-005
