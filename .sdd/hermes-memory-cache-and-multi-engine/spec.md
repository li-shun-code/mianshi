# Specification — hermes-memory-cache-and-multi-engine (M2 + M3)

## Goal
在 M1 DeepSeek 风格极简主外壳之上，落地完整可用的 **Hermes 持久化记忆与编码规范体系**、**Prompt Cache 前缀缓存与 Token 节省引擎**、**渐进披露自定义技能（Skills）**，以及参考 **T3 Code** 的 **多引擎无感热切换与多引擎角色分工协同编排**。

## Acceptance Criteria
- **AC-1 (Hermes 持久化个人记忆与冻结快照)**: 支持跨会话持久化 `USER.md`（个人信息/编码规范/偏好）与 `MEMORY.md`（长期事实/踩坑记录），带严格容量预算、注入安全清洗、`<memory_update>` 解析、跨会话历史检索，以及会话级冻结快照（Frozen Snapshot）避免中途破坏 Prefix Cache。
- **AC-2 (Token 节省与 Prompt Cache 利用率优化)**: 严格按「静态在前、动态在后」组装 Prompt；实时估算并追踪每会话稳定前缀哈希复用率（Cache Hit %）与节省 Token 数，支持超长工具输出头尾智能截断。
- **AC-3 (渐进披露自定义技能 Skills + 记忆技能管理弹窗)**: 支持内置与用户自定义技能 CRUD，默认仅注入极简目录（Progressive Disclosure），命中 `/<skill>` 时才展开完整正文；提供 `MemorySkillsModal.vue` 统一管理。
- **AC-4 (T3 Code 式多引擎无感热切换 + 分工协同编排)**: 同一对话切换引擎（Claude Code / Codex / Pi / API）时自动生成紧凑 Handoff Packet 并保持对话流连续；支持多引擎分工模板（Planner → Coder → Reviewer 等）为各角色绑定独立引擎串行接力执行并自动恢复原主引擎。
- **AC-5 (全链路集成与宪法合规)**: 集成至 `AssistantWorkspaceView.vue`、`assistantStore.ts`、`ModelSwitcher.vue`、`App.vue`；全站零紫色、零原生弹窗、零刺眼 `text-blue-700`，全量测试与 `npm run build` 100% 通过。
