# Technical Research — 自研 Hermes Agent 架构、持久化记忆、Token/缓存优化与多引擎协作（参考 T3 Code）

- **Date**: 2026-12-16
- **Scope**: 调研市面上主流个人/编程 Agent 架构（Hermes Agent、T3 Code、Claude-Mem、Pi / Claude Code / Codex CLI）与 Prompt Caching 工程实践，为 DevNote Studio 的 M2（自研 Hermes Agent 内核）与 M3（多引擎编码协作）提供可落地蓝图。

## 1. 调研发现：业界最佳实践拆解

### 1.1 持久化个人记忆（借鉴 Hermes Agent 三层极简架构）
Nous Research 开源的 Hermes Agent 采用**零向量、纯文件 + SQLite FTS5、严格预算控制**的三层记忆架构，非常适合纯客户端桌面应用：
- **Layer 1：两份纯 Markdown 核心记忆文件（常驻 System Prompt，零检索延迟）**
  - `USER.md`（约 1,375 字符 / ~500 tokens）：用户个人信息、编码规范、命名习惯、沟通风格与技术栈偏好。
  - `MEMORY.md`（约 2,200 字符 / ~800 tokens）：跨项目通用环境事实、历史踩坑与约定。
  - **严格容量纪律**：合计控制在 ~3,600 字符（< 1,300 tokens）以内；超过 80% 容量时触发自动合并压缩（Consolidate），自动去重并做提示词注入安全扫描；Agent 通过 `memory(add / replace / remove)` 工具自主维护，用户也可随时手改。
- **Layer 2：SQLite FTS5 全量历史会话检索（`session_search`）**
  - 所有历史对话落库 SQLite 并建 FTS5 索引（DevNote Studio 已内置 `rusqlite` + FTS5，可直接复用）。
  - 仅在需要回溯历史细节时由 Agent 主动调用 `session_search` 按需召回，绝不把旧对话全塞进上下文。
- **Layer 3：可插拔 `MemoryProvider` 抽象**
  - 默认内置 Layer 1 + Layer 2 已覆盖 80%+ 个人使用场景，预留统一 trait 便于未来按需扩展外部记忆引擎。

### 1.2 Token 节省与 Prompt Cache（前缀缓存）最大化
在多轮 Agent 工具循环中，**80% 以上的成本来自重复发送前缀**。业界核心优化手段：
1. **Frozen Snapshot（会话级冻结快照 — Hermes 核心技巧）**：
   - 对话中途写入 `USER.md` / `MEMORY.md` 时**立刻落盘**，但**当前会话的 System Prompt 前缀保持冻结不变**，直到下次新会话才加载新快照，避免中途改动 System Prompt 导致整条 Prefix Cache 失效。
2. **严格「静态在前、动态在后」的 Prompt 组装顺序**：
   - `[1] 固定内核指令` → `[2] 固定字母序工具 Schema` → `[3] 冻结的 USER.md + MEMORY.md + Skill 轻量目录` → `[4] 冻结的项目/学习锚点` → `[5] 只追加不修改的对话历史`。
   - 当前时间、临时焦点等每轮变化的信息一律放到**最新一条 User Message 尾部**，严禁放在 System Prompt 顶部。
3. **跨厂商缓存协议适配**：
   - OpenAI / DeepSeek 在前缀超过 1,024 tokens 时自动触发前缀缓存；
   - Anthropic / Claude 兼容接口需在静态前缀末尾与历史断点显式附加 `cache_control: { type: "ephemeral" }`。
4. **Progressive Disclosure（渐进式披露 — 借鉴 Claude-Mem & Hermes Skill）**：
   - Skill 启动时仅注入轻量元数据索引（名称 + 1 句描述 + 预估 token 成本），命中后再通过 `read_skill` 加载完整 `SKILL.md` 正文，可节省 80%+ 无关上下文。
   - 工具/MCP 超长输出自动做头尾截断与摘要，防止单次工具返回撑爆窗口。
   - 分级路由：标题生成、会话压缩、记忆整理自动走低价轻量模型，核心编码与复杂推导走主力模型。

### 1.3 多引擎分工协作与无感切换（借鉴 T3 Code 控制面架构）
`pingdotgg/t3code` 采用 **Agent Harness Control Plane（统一控制面）** 模式，将 Claude Code、Codex CLI、Pi、Cursor 及任意 ACP（Agent Client Protocol）代理纳入统一界面与线程管理：
- **统一线程作为唯一真相源（Thread as Source of Truth）**：会话历史、记忆文件、项目目录与任务状态统一保存在本地控制面（SQLite），不锁死在单个 CLI 内部。
- **无感引擎热切换（Seamless Handoff）**：同一对话中从 Claude Code 切到 Codex / Pi / 自配 API 时，控制面自动生成紧凑的 **Handoff Context Packet**（冻结记忆 + 项目路径 + 压缩摘要 + 最近 N 轮原话 + 当前目标）注入新引擎，前端对话流完全连续无断层。
- **角色化多引擎分工（Multi-Engine Orchestration）**：
  - 支持给不同角色绑定不同引擎（例如：Planner/架构师 → Claude Code 或强推理 API；Coder/实现手 → Codex CLI 或 Pi；Reviewer/文档讲解 → 另一模型家族交叉评审）。
  - 通过 `delegate_agent(provider, role, task)` 并行或接力执行，并在右侧「Agent 透视台」实时呈现各引擎的轨迹、耗时、Token 消耗与 Cache 命中率。

## 2. 方案对比与推荐架构

| 方案 | 说明 | 优点 | 缺点 |
| :--- | :--- | :--- | :--- |
| **【推荐】方案 A：Rust 自研统一控制面 + Hermes 冻结记忆 + 多 CLI/API Adapter** | 在 `src-tauri/src/agent/` 构建统一 `AgentRuntime` + `MemoryStore` + `SkillRegistry` + `McpClient` + `ProviderAdapter`（统一驱动自配 API / Claude Code / Codex / Pi / ACP） | 纯客户端零额外常驻进程；复用现有 SQLite FTS5 与 CLI 检测；缓存命中率可控可观测；代码分层清晰最适合精读学习 | 需自行封装各 CLI 的流式输出解析与交接包协议 |
| 方案 B：外部集成开源框架（如直接内嵌 Node/Python Hermes 或 T3Code 子进程） | 通过 Sidecar 跑外部 Agent 服务 | 上手快、直接复现上游 | 增加 Python/Node 运行时打包体积与跨平台运维复杂度，不利于深度定制和源码学习 |

## 3. 建议落地的三期演进（与当前 M1 完美衔接）
- **M1（当前 `PLAN_REVIEW`：`deepseek-hermes-assistant-shell`）**：先落地 DeepSeek 风格极简护眼外壳 + 项目文件夹多对话 + 聊天/学习/编码三模式 + 内置资料库（含项目分析自动沉淀）+ 插件启用/禁用开关。
- **M2（`hermes-agent-runtime-skill-mcp`）**：落地 Rust 六模块 Hermes Agent 内核（`USER.md`/`MEMORY.md` 冻结快照 + FTS5 `session_search` + Prompt Cache 监控 + `SKILL.md` 渐进披露 + MCP stdio/HTTP + 前端「记忆管理 & Agent 透视台」）。
- **M3（`multi-engine-orchestration-and-coding`）**：参考 T3 Code 落地多引擎控制面（Claude Code / Codex / Pi / 自配 API 无感热切换 + 角色分工委派 + 编码 Diff 审批与受控终端执行）。
