# Atomic Tasks — hermes-memory-cache-and-multi-engine (M2 + M3 + SSH)

- [x] T-001: Hermes 持久化记忆（USER.md/MEMORY.md + 冻结快照 + 注入清洗 + 历史检索）与 Prompt Cache 前缀缓存优化引擎（`src/utils/hermesMemoryStore.ts`, `src/utils/promptCacheOptimizer.ts`）
- [x] T-002: Skills 管理与本机自动扫描 + MCP 服务管理与本机自动扫描 + Agent 角色管理 + 统一控制中心弹窗（`src/utils/skillStore.ts`, `src/utils/mcpStore.ts`, `src/utils/agentStore.ts`, `src-tauri/src/{commands.rs, lib.rs, web_server.rs}`, `src/api/tauri.ts`, `src/components/MemorySkillsModal.vue`）
- [x] T-003: 参考 T3 Code 的多引擎控制面（无感热切换 Handoff + 多引擎角色分工协同编排）与协同配置弹窗（`src/utils/multiEngineOrchestrator.ts`, `src/components/MultiEngineTeamModal.vue`, `src/components/ModelSwitcher.vue`）
- [x] T-004: 深度集成至主对话舞台、`/` 命令系统与极简侧边栏（`src/utils/assistantStore.ts`, `src/views/AssistantWorkspaceView.vue`, `src/App.vue`）
- [x] T-005: 内置 SSH 主机管理与编码一键部署（`~/.ssh/config` 自动扫描、主机 CRUD、连通性测试、远程命令/一键部署、SSH 弹窗与 `/ssh` `/deploy` 命令集成：`src/utils/sshStore.ts`, `src/components/SshManagerModal.vue`, `src-tauri/src/{commands.rs, lib.rs, web_server.rs}`, `src/api/tauri.ts`）
- [x] T-006: 全功能打磨、全量单元/集成测试、零紫色/零原生弹窗审计、生产构建验证与 3 轮独立子代理审核闭环（`tests/sdd-hermes-memory-cache-multi-engine.test.mjs`, `npm run build`）
- [x] T-007: 桌面伴侣宠物（任务状态播报、完成桌面通知、日常卖萌互动）+ 自定义主题与主题切换 + Windows 跨平台全链路适配（`src/utils/{themeStore.ts, petStore.ts}`, `src/components/{DesktopPet.vue, ThemeCustomizerModal.vue}`, `src/styles/main.css`, `src-tauri/src/{ai_engine.rs, commands.rs}`）
