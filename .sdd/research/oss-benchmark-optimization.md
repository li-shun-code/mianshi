# Research: 开源标杆对比与 DevNote Studio 下一阶段优化方案

- **调研日期**：2026-12-16
- **目标仓库**：`/Users/ls/code/mianshi`（DevNote Studio）
- **对标开源项目**：Hermes Agent（Nous Research）、T3 Code、OpenCode、Cline / Goose

## 1. 现有能力盘点（DevNote Studio 已具备）
- 对话与工作台：DeepSeek 极简对话壳、3 种工作模式、4 种权限模式、`/` 命令系统、按需右侧画布、内置资料库 + FTS5 检索、长回复/长代码块折叠。
- 记忆与缓存：Hermes 风格 `USER.md` / `MEMORY.md` 持久化记忆、冻结快照、注入清洗、Prompt Cache 前缀缓存优化与命中率统计。
- 生态与编排：Skills / MCP / Agent 统一控制中心 + 本机自动扫描；T3 Code 风格多引擎无感热切换 Handoff + 多引擎角色流水线。
- 运维与体验：内置 SSH 主机管理（手动添加 + 快捷解析 + `~/.ssh/config` 扫描）+ 交互式终端（`cwd` 持久化、历史命令）+ 一键部署（Unix `rsync` / Windows `tar+ssh`）；桌面伴侣宠物 + 桌面通知；自定义主题与护眼切换；内置 Web/SSE 远程服务；Windows 跨平台适配。

## 2. 对比开源标杆的核心差距（Gap Analysis）

| 能力维度 | 开源标杆做法 | DevNote Studio 现状 | 差距与价值 |
| :--- | :--- | :--- | :--- |
| **1. Git Worktree 隔离 + Diff 审核 + 一键回滚 Checkpoint** | **Hermes Agent**（Git Worktree 隔离分支 + 会话 Checkpoint 回滚）、**T3 Code**（每轮变更 Diff 审核 + 一键 Commit/Push/PR） | 目前仅支持项目文档快照回滚（`projectStore`），对本地代码仓库尚无 Git Diff 视图、Worktree 隔离分支或一键回滚 | **极高**：写代码时最怕改坏主分支、看不清改了哪几行、回滚麻烦 |
| **2. MCP 真正工具调用 & 连通性探测（Live MCP Client）** | **OpenCode / Cline / Goose**（通过 stdio/SSE 真正握手 `tools/list`、`tools/call`，实时显示每个 MCP 暴露了哪些工具并可直接调用） | 当前 `mcpStore.ts` + Rust 扫描已支持发现、增删改查和 Prompt 目录注入，但尚未真正拉起 stdio/HTTP MCP 进程执行 `tools/list` 探测与原生工具调用 | **高**：从“配置管理”跃升为“真能调通本地 MCP 工具” |
| **3. 会话级上下文透明化 + `@file`/`@symbol` 精准引用 + Token/费用仪表盘** | **Hermes (`prompt-size`) / OpenCode / Cline**（输入框 `@` 模糊搜索项目文件/目录/Git Diff/终端输出，顶部实时展示上下文占比条、分模块 Byte/Token 拆解与估算费用） | 当前有 Prompt Cache 命中统计与自动压缩，但输入框尚未支持 `@文件` 自动补全与精细化上下文构成透视 | **高**：日常高频痛点，直接决定代码问答准确率与省 Token 体验 |
| **4. 定时任务 / 后台自动化流水线 + 技能自进化（Self-Learning）** | **Hermes Agent**（任务完成后可选沉淀为可复用 `SKILL.md`、支持定时巡检/通知）、**Goose**（30 行 YAML Recipe 一键复跑） | 已有手动技能管理与桌面宠物通知，但缺少“从本次成功对话一键提炼为 Skill”与定时任务触发（如每日巡检服务器/代码库） | **中高**：把“聊完即忘”变成“越用越顺手”的复利能力 |
| **5. 移动端 / 远程遥控审批闭环** | **T3 Code**（手机 Web/App 随时看电脑上正在跑的 Agent、远程点同意/拒绝命令、看 Diff） | 已有 Rust 内置 Web/SSE 服务（`web_server.rs`），但移动端适配与远程交互式审批卡片尚未针对手机竖屏优化 | **中**：已有 80% 底座，补齐手机端审批卡片即可实现“出门手机盯电脑干活” |
| **6. SSH 真 PTY 交互与 SFTP 文件浏览器** | 桌面 SSH 客户端 / Termius | 已实现无状态命令封装 + `cwd` 持久化 + 历史命令，但不支持 `vim`/`top`/`htop` 等全屏 TUI 与可视化文件上传下载 | **中**：日常运维看日志/跑脚本已够用，若需 `vim`/`tail -f` 则需 PTY 流式通道 |

## 3. 推荐路线对比

- **方案 A【推荐】：编码工作流闭环增强包（Git Diff 审核 & Checkpoint 回滚 + `@文件` 上下文引用 + Context 构成透视）**
  - **收益**：每天写代码最高频的 3 个痛点一次解决，直接追平 T3 Code + Hermes + OpenCode 的核心编码体验。
  - **风险/成本**：中等（约 1 个 SDD 迭代），纯本地 Git CLI + 文件索引，不引入重型外部依赖，兼容 macOS & Windows。
- **方案 B：MCP 真连通执行引擎（stdio/SSE 握手 + `tools/list` 实时探测 + 对话原生调用）**
  - **收益**：让已扫描的 MCP 服务从“展示与提示词注入”升级为“真正可执行工具”。
  - **风险/成本**：中高（Rust 侧需实现 JSON-RPC 2.0 stdio/SSE 生命周期管理与超时回收）。
- **方案 C：SSH 真流式输出 / SFTP 文件管理 + 手机端远程审批优化**
  - **收益**：强化远程运维与离桌遥控体验，复用现有 `web_server.rs` 与 `SshManagerModal.vue`。
  - **风险/成本**：中等（PTY 需引入 `portable-pty` 或基于 SSH 流式事件推送）。

## 4. 待确认问题
- 下一步优先做 **方案 A（编码闭环：Git Diff/Worktree/Checkpoint + `@文件` 引用 + 上下文透视）**、**方案 B（MCP 真连通调用）**，还是 **方案 C（SSH 实时流/SFTP + 手机远程审批）**？
