# Research — 对标 NousResearch `hermes-agent` 重构 `ls-agent` 整套架构

## 1. Research Goal

分析开源标杆 `NousResearch/hermes-agent`（MIT，274k+ Stars，桌面/CLI/Gateway/API Server 一体化长期运行 Agent 框架）的核心架构设计，结合 `ls-agent` 当前暴露的典型问题（切对话杀任务、只读/学习模式一刀切禁 shell、`ai_engine.rs` 234KB / `AssistantWorkspaceView.vue` 161KB 巨石耦合、状态分散在 `localStorage`/SQLite/内存），给出面向**上线前零向后兼容**的全新整套架构设计方案与演进路线。

## 2. `ls-agent` 现有架构的 5 大根因问题

1. **UI 持有运行态（切对话必停任务）**：`AssistantWorkspaceView.vue`（161KB）直接持有 `sending`、`activeTurnToken`、`streamingReply` 和 `stopStreaming()`，导致切换对话触发取消、同一时刻只能跑 1 个会话、切走后工具审批被自动拒绝、桌面与 Web 状态割裂。
2. **工具暴露与权限策略耦合（学习/只读模式连 `wc -l` 都不能跑）**：通过“在 schema 层直接隐藏 `run_workspace_command`”实现只读保护，同时 3 业务模式（`chat/work/study`）与 4 审批档位（`plan/ask/accept_edits/bypass`）正交重叠，导致只读统计类 shell 命令全被误杀。
3. **执行后端与 Agent Loop 揉成巨石**：`src-tauri/src/ai_engine.rs`（234KB）混杂了 LLM 协议解析、Agent 循环、本地 CLI 池、工作区工具、Hook 调用与审批逻辑，难以插拔 Docker/OS 沙盒/SSH 后端，也难以做独立单测和观测。
4. **状态存储四处碎片化**：对话、草稿、费用、记忆、审批、设置散落在 `localStorage`、Vue `ref`、SQLite 与 `.devnote/`，缺少单一持久真相源（无法支持 Trajectory 回放、多会话并发与重启恢复）。
5. **安全防线停留在单点黑名单**：缺少 Hermes 标杆级的「记忆/规则文件防 Prompt 注入扫描」「输出密钥自动脱敏」「Per-Tool / Per-Platform 细粒度权限矩阵」与「OS/Docker 执行后端硬隔离」。

## 3. `hermes-agent` 核心架构精髓（值得直接吸收的 6 大设计）

1. **One Loop, Many Doors（单内核多入口）**：后端常驻统一 `RuntimeKernel`，桌面端（Tauri）、Web UI、IM Gateway、ACP/IDE、Headless CLI/API Server 全部作为薄入口（Door）接入同一个 `AgentLoop`，会话生命周期完全归后端托管。
2. **Backend-Owned Concurrent Sessions（后端托管多会话并发）**：每个会话拥有独立运行上下文与事件流；前端切会话仅切换事件投影视图，后台任务不受影响，待审批事件挂在原会话并向侧边栏冒泡角标。
3. **Unified Tool Registry + Toolsets + Brain-Hand 权限引擎**：
   - 工具按 Toolset 分组注册并声明副作用级别（`ReadOnly` / `Mutating` / `Network` / `Destructive`）。
   - 权限判定与工具暴露解耦：基于 `(surface, mode, toolset/tool, command_semantics, resource_scope)` 做四态裁决（`Allow` / `Deny` / `RequireApproval` / `BlockHardline`），支持 `once / session / permanent` 作用域；只读模式自动放行纯只读 shell 命令（`wc`/`rg`/`find`/`ls`/`git status|log|diff|ls-files`/`cloc`/`Measure-Object` 且无写重定向）。
4. **Pluggable Execution Backends（执行后端即隔离边界）**：抽象统一 `ExecutionBackend` Trait（`LocalSandbox` / `DockerContainer` / `SshRemote`），Docker 采用单会话长驻容器 + `docker exec`，默认不透传宿主机敏感环境变量。
5. **Prompt Stability + Structured Context Compaction**：系统提示会话级冻结（保护 Prompt Cache），上下文压缩保护首尾轮次、采用 Codex 风格 `Resolved / Pending` 结构化交接摘要并支持费用/缓存可视化。
6. **Defense-in-Depth + Unified State Home**：
   - 记忆写入与 `AGENTS.md`/`MEMORY.md` 加载前做 Prompt Injection / 隐形字符 / 密钥外泄扫描；终端与聊天输出统一密钥脱敏。
   - 统一状态目录 + SQLite WAL（`sessions`、`messages`、`tool_runs`、`checkpoints`、`cost_ledger`、`cron_jobs`）+ Profile 隔离。

## 4. Option Comparison（重构方案对比）

### 方案 A：【推荐】基于现有 Rust Tauri + Vue 3 底座，按 Hermes 分层架构做“干净推倒重来式”内核重构（分 4 期平滑闭环）
- **做法**：保留现有 Rust + Tauri v2 + Vue 3 + Tailwind/Element Plus 技术栈（性能和原生桌面体验远优于 Python），利用**上线前零向后兼容**优势，彻底重写内核分层（`runtime/`、`policy/`、`tools/`、`backends/`、`storage/`、`doors/`），并将 `AssistantWorkspaceView.vue` 拆为薄投影视图 + 后端事件驱动 Store。
- **优点**：
  - 一次性根治“切对话停任务”“只读模式禁 shell”“234KB/161KB 巨石”“localStorage 状态碎片”四大顽疾；
  - 纯 Rust 后端并发性能强、单二进制分发零 Python 环境烦恼；
  - 复用已验证的 Codex Workbench UI、MCP 池、CLI 会话池、SSH/PTY、Edge-TTS 资产，避免全盘返工。
- **缺点/风险**：前 1–2 期重构跨度较大，需要严格按 SDD 规格与波次 TDD 推进，确保每期可编译可运行。

### 方案 B：仅在现有 `ai_engine.rs` 和 `AssistantWorkspaceView.vue` 上打补丁修 Bug + 堆功能
- **做法**：修完切对话 Bug 和只读白名单后，继续往现有巨石文件里加 Checkpoint、Hooks、RepoMap、沙盒。
- **优点**：短期改动最小。
- **缺点/风险**：234KB 后端和 161KB 前端会迅速恶化到不可维护，多会话并发、OS/Docker 沙盒与 Trajectory 回放都会被旧架构卡死，后续返工成本翻倍。

### 方案 C：直接引入 Python `hermes-agent` 作为 sidecar，前端仅保留 Vue 壳
- **做法**：把后端 AI 引擎全部换成上游 Python `hermes-agent`，Tauri 只负责打包和转发。
- **优点**：直接白嫖上游生态更新。
- **缺点/风险**：违背 `.sdd/constitution.md` 纯 Rust 原生客户端定位；打包体积和 Windows Python 环境问题严重；深度定制（面试/学习模式、Codex Diff/行级评论、内置知识库 RAG）改造成本高。

## 5. Recommended Target Architecture（推荐目标架构蓝图）

```
Doors (薄入口层):
  Tauri IPC  |  HTTP/SSE Web & OpenAI API  |  IM Gateway  |  Headless CLI / ACP
                          ↓ (统一 SessionCommand / SessionEvent)
RuntimeKernel (Rust 后端常驻核心):
  ├── SessionManager       # 多会话并发 Actor，切对话永不中断，重启可恢复
  ├── AgentLoop            # 纯推理-工具循环 + 取消/重试/fallback/预算上限
  ├── ContextEngine        # 冻结 Prompt Cache + 水位监控 + Resolved/Pending 结构化压缩
  ├── SubagentOrchestrator # 有界并发子代理（深度<=2，独立上下文/成本限额/看板）
  └── Scheduler (Cron)     # 定时/事件驱动后台任务
                          ↓
Policy & Security Engine (Brain-Hand 隔离闸门):
  ├── PolicyMatrix         # (Surface × Mode × Toolset × CommandSemantics) -> Allow/Ask/Deny
  ├── CommandClassifier    # Hardline 红线 / ReadOnly 白名单 / Mutating 分类（替代一刀切）
  ├── InjectionScanner     # 记忆与规则文件防注入扫描
  ├── OutputRedactor       # 终端与对话输出密钥自动脱敏
  └── LifecycleHooks       # PreToolUse / PostEdit(fileGlob) / PostToolUse / PreCommit / Stop
                          ↓
Unified ToolRegistry & Pluggable ExecutionBackends:
  ├── Toolsets: files | terminal | checkpoint(Shadow) | code_intel(RepoMap/LSP) | mcp | browser | memory | skills
  └── Backends: LocalSandbox (Seatbelt/Landlock/Win) | DockerBackend (长驻容器) | SshPtyBackend
                          ↓
Unified State Layer (~/.ls-agent/profiles/<id>/ + <project>/.devnote/):
  └── SQLite WAL + FTS5 (sessions, messages, tool_runs/trajectory, checkpoints, cost_ledger, cron)
```

## 6. 建议分期实施路线（全部按 SDD 闭环）

- **Phase 1（内核立骨 + 立刻止痛）**：后端 `SessionManager` 多会话并发运行态（根治切对话停任务、支持后台并行与待审批角标）+ `PolicyEngine` & `CommandClassifier`（根治学习/只读模式禁用只读 shell）+ 统一 `OutputRedactor` 与 `InjectionScanner` + `AssistantWorkspaceView.vue` 解耦瘦身。
- **Phase 2（高频编码闭环）**：Shadow Checkpoint 一键回滚 + `ContextEngine`（水位/费用/结构化 Compaction）+ Lifecycle Hooks 增强 + 本地模型零配置自动发现（Ollama/LM Studio/vLLM/llama.cpp）。
- **Phase 3（代码理解与可观测性）**：内置 Tree-sitter RepoMap + 自动探测本机 LSP 诊断 + SQLite Trajectory 轨迹持久化与回放。
- **Phase 4（隔离与生态完全体）**：`ExecutionBackend` 插件化（OS 原生轻量沙盒 + 可选长驻 Docker 容器）+ `SubagentOrchestrator` 多子代理并发看板 + Headless CLI / OpenAI API / ACP 入口。

## 7. Open Questions（进入 `sdd-spec` 前待确认）

1. 是否采纳 **方案 A（纯 Rust 内核按 Hermes 分层重构，废除旧兼容包袱）** 并从 **Phase 1（多会话并发内核 + 细粒度权限引擎 + 前端瘦身）** 开始，替代刚才暂定的 M1 起点？
2. 现有 `localStorage` 里的旧会话历史是否按「上线前零向后兼容」直接切换为后端 SQLite 单一真相源（不再维护双轨同步）？
3. 业务模式是否顺手精简清晰：保留 **学习 (Study) / 对话 (Chat) / 工作 (Work)** 三种角色视图，统一底层权限策略为 **只读 (ReadOnly，放行安全只读命令) / 逐项审批 (Ask) / 智能放行 (Smart) / 完全自主 (Autonomous)**？
