# Decisions — agent-harness-v2-refactor

## DEC-001: Agent Harness 二期功能范围（P0 + P1 + P2 全量落地）
- **Date**: 2026-12-16
- **Context**: 对照 `hermess-agent参考资料.zip`（30 篇 Claude Code / Codex / Anthropic 官方架构资料），需明确二期纳入范围。
- **Decision**: 一次性完成 P0 + P1 + P2 全部 7 项核心机制：
  1. **P0** — Agent Skills 开放标准（`SKILL.md` 运行时按需加载工具 `load_skill` + 项目/全局扫描）
  2. **P0** — MCP 自动发现与动态工具路由（`.mcp.json` / 配置中心服务自动按 `server_id` 路由并暴露 `search_mcp_tools` + 增强 `mcp_call_tool`）
  3. **P0** — Prompt Cache 稳定前缀优化（将易变上下文移出静态 System Prompt 前缀并下沉至当前轮次 `<turn_context>`，透传 `prompt_cache_key` / Anthropic `cache_control`）
  4. **P1** — 跨会话项目级 Auto-Memory（`.devnote/memory/MEMORY.md` + 主题记忆文件，`memory_read` / `memory_write` 工具）
  5. **P1** — 完整生命周期 Hooks 引擎与有界迭代自修复闭环（`.devnote/hooks.json`：`PreToolUse` / `PostToolUse` / `Stop` 门禁 + 最多 2 轮自动报错回喂修复）
  6. **P1** — 并发 & 角色化 Subagent（`delegate_subagent` 支持 `role` 预设/自定义角色，单轮多子任务 `join_all` 并发执行）
  7. **P2** — 三层配置体系与 Glob 级权限规则（全局 `~/.devnote/settings.json` → 项目 `.devnote/settings.json` → 本地 `.devnote/settings.local.json`，`permissions.allow` / `permissions.deny` Glob 规则）
- **Rejected Alternatives**: 仅做 P0；或做 P0 + P1 延后 P2。
- **Impact**: `src-tauri/src/ai_core/*`, `src-tauri/src/ai_engine.rs`, `src-tauri/src/commands/*`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`, `src/utils/*`, `src/views/AssistantWorkspaceView.vue`。

## DEC-002: 全仓 5 大巨石文件模块化拆分（100% 功能等价）
- **Date**: 2026-12-16
- **Context**: 经过多轮迭代，前后端 5 个核心文件已膨胀至 1,600 ~ 6,700 行，影响可维护性与增量编译体验。
- **Decision**: 在保持 100% 现有功能等价（Zero Silent Reduction）与全部 129 条既有回归测试全绿的前提下，对全仓 5 大巨石文件做领域模块化拆分：
  1. `src-tauri/src/commands.rs`（6,701 行 → `src-tauri/src/commands/` 领域子模块 + `mod.rs` 统一 re-export）
  2. `src-tauri/src/ai_engine.rs`（3,689 行 → 抽离 `ai_core/` 专用子模块）
  3. `src/views/AssistantWorkspaceView.vue`（3,447 行 → 抽离 `src/components/workspace/` 子组件与 `src/composables/` 状态组合式函数）
  4. `src/views/ResumeView.vue`（2,611 行 → 抽离 `src/components/resume/` 弹窗与编辑子组件）
  5. `src/components/SshManagerModal.vue`（1,618 行 → 抽离 `src/components/ssh/` 终端、文件浏览器与部署子组件）
- **Rejected Alternatives**: 仅拆三大核心文件；或只拆前端与 `ai_engine.rs`。
- **Impact**: 全仓模块结构；所有旧命令名、IPC 契约、Web Access 路由和现有 30 个测试文件均需 100% 兼容或显式同步。

## DEC-003: 将完整 SDD+TDD 内置技能套件纳入 `SKILL.md` 渐进式运行时
- **Date**: 2026-12-16
- **Context**: 用户要求将此前内置的 SDD+TDD 工程工作流技能套件（9 个核心技能）一并纳入二期的标准 `SKILL.md` 运行时体系，而非仅停留在斜杠指令与抽屉入口。
- **Decision**: 在 `skills_runtime.rs` 与 `skillStore.ts` 中直接内置完整的 9 技能 SDD+TDD 套件（`sdd`、`sdd-spec`、`sdd-plan`、`tdd-red`、`tdd-green`、`sdd-verify`、`sdd-bugfix`、`sdd-research`、`sdd-retro`），采用标准 `SKILL.md` Frontmatter 格式参与目录渐进式披露与 `load_skill(slug)` 按需加载，优先级遵循 `项目 .agents/skills/ & .claude/skills/ > 用户全局 ~/.devnote/skills/ > 应用内置技能`，支持零配置开箱即用且允许项目级覆盖。
- **Rejected Alternatives**: 仅保留 `/sdd` 与 `/bugfix` 静态提示词模板。
- **Impact**: `src-tauri/src/ai_core/skills_runtime.rs`, `src/utils/skillStore.ts`, `spec.md` (`AC-1`).

## DEC-004: 锁定 Phase 1 规格与全仓重构基线
- **Date**: 2026-12-16
- **Context**: 用户已审阅 `spec.md`（AC-1 ~ AC-10）、`baseline.md`（5 大巨石文件 + 97 命令 + 93 路由 + 30 测试文件）及 `DEC-001` ~ `DEC-003`。
- **Decision**: 用户回复「可以」，正式锁定 `spec_approved: true`，进入 `sdd-plan` 阶段。
- **Rejected Alternatives**: 无。
- **Impact**: 解锁 Phase 2 技术设计与 Wave 任务拆解。

## DEC-005: 锁定 Phase 2 技术方案与 5-Wave 任务清单
- **Date**: 2026-12-16
- **Context**: 用户已审阅 `plan.md` 与 `tasks.md`（Wave 1 ~ Wave 5，共 `T-001` ~ `T-010`）。
- **Decision**: 用户回复「可以」，正式锁定 `plan_approved: true`，进入 Wave 1 (`T-001` ~ `T-003`) `TDD_RED`。
- **Rejected Alternatives**: 无。
- **Impact**: 解锁全量 TDD 实施阶段。
