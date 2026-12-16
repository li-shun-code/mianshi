# Bugfix Record: 2026-12-16-code-mode-readonly-tools

## 1. 现象与复现
- **用户反馈**：
  1. 在项目对话中选择「编码（`code`）」模式并让 AI 拉取最新代码（如 `git pull`）时，AI 回复自己只有只读工具，无法执行命令或修改文件。
  2. 无论发什么消息，AI 都会主动输出流程图（Mermaid/Markmap）、选项卡片等冗余内容。
  3. 希望以 Hermes-Agent / Codex 桌面版为标杆，将所有 AI 能力统一收口到模块化 AI 内核驱动，且首次对话即锁定模式（`chat` / `study` / `code`），后续不可中途切换。
- **复现路径**：
  1. 在项目工作区选择「编码」模式，发送“帮我拉取最新代码”。
  2. 前端未将 `assistantMode` / `permissionMode` 透传给后端，且后端 `openai_workspace_tools_schema` 仅暴露只读文件检索工具，导致模型只能声明“只有只读工具”。
  3. 后端无条件注入可视化/选项引导提示词，且未按模式与模型族差异化路由采样参数（`temperature` / `top_p` / 推理模型禁传 `temperature`）。

## 2. 根因分析（5 大支柱）
1. **缺少统一模块化 AI 内核**：提示词拼接、采样参数、工具 Schema 与执行逻辑散落在 `commands.rs` 与 `ai_engine.rs` 中，耦合度高且难以统一治理。
2. **编码模式工具链缺失写/执行能力与实时审批门控**：后端工具集未暴露 `run_workspace_command` / `patch_file` / `write_file`，也缺少前端实时审批闭环、高危命令拦截、敏感文件保护、环境变量清洗与重复调用熔断。
3. **无条件视觉/选项提示词污染**：系统提示词在所有模式下强制追加 Mermaid/Markmap/ECharts 与选项引导规则，导致 `code` 与 `chat` 模式答非所问。
4. **模型采样参数未按模式与模型族路由**：未区分 `code`（低温确定性）、`chat`（均衡）、`study`（启发探索），也未对推理/受限模型（`o1/o3/o4`、`gpt-5/6`、`deepseek-reasoner`/`r1`、`kimi-k2`/`thinking`、`claude-4-7`/`5`、`gemini-3/4` 或开启 `thinking_level`）省略 `temperature`，且存在与 `top_p` 混传风险。
5. **会话模式未在首轮锁定**：`resumeChatHistory` 未持久化 `lockedMode`，用户可在同一上下文中随意切换 `chat` / `study` / `code` 导致角色与工具权限漂移。

## 3. 模块化修复方案
遵循“单一 AI 内核 + 高内聚模块拆分”原则：
- **后端模块化 AI 内核 (`src-tauri/src/ai_core/`)**：
  - `mod.rs`：统一导出 AI 内核子模块，由 `ai_engine.rs` 统一调度，不另起平行引擎。
  - `sampling.rs`：按 `mode × model_family` 路由 `temperature`（`code`: DeepSeek `0.0` / 通用 `0.15`；`chat`: `1.0` / `0.6`；`study`: `1.2` / `0.8`），严禁同时下发 `top_p`，对推理/受限模型及激活 `thinking_level` 时执行 `OMIT_TEMPERATURE`。
  - `prompts.rs`：三层模式感知提示词装配；`code` / `chat` 模式明确禁止主动输出流程图与选项；`study` 模式可视化组件改为按需可选。
  - `approval.rs`：基于 Tauri 事件 `"tool-approval-request"` 与命令 `respond_tool_approval` 的实时审批门控，支持 **允许一次 / 本会话同类放行 / 拒绝** 及会话级白名单。
  - `workspace_tools.rs`：仅在 `assistant_mode == "code"` 且 `permission_mode != "plan"` 时开放 `run_workspace_command`、`patch_file`、`write_file`，严格限定在授权 `code_dirs` 内（永不触碰 `docs_mirror_dir`），内置高危命令黑名单、敏感文件拦截、环境变量脱敏、Windows `CREATE_NO_WINDOW = 0x0800_0000` 及 3 次相同调用循环熔断。
  - 入口接线：`lib.rs`、`web_server.rs`、`commands.rs`、`ai_engine.rs` 完整透传 `assistant_mode` / `permission_mode` 并注册 `respond_tool_approval`，CLI 模式（`claude_code` / `codex`）权限对齐。
- **前端实时审批与首轮锁模**：
  - 新增独立组件 `src/components/ToolApprovalCard.vue`（遵循钢蓝 `#336699` / `#2a547d` 视觉规范，零紫色系类）。
  - `src/utils/resumeChatHistory.ts` 新增 `LockedAssistantMode`、`lockedMode?` 与 `lockSessionMode`。
  - `src/utils/assistantStore.ts` 清理侵入式模式前缀。
  - `src/api/tauri.ts` 扩展 `assistantMode` / `permissionMode`、`respondToolApproval` 与 `onToolApprovalRequest`。
  - `src/views/AssistantWorkspaceView.vue` 实现首轮发送前自由切换、首条用户消息即锁定模式（禁用底部模式胶囊与 `/code` / `/learn` 中途切换、顶部展示 `· 已锁定` 徽标、切换会话自动恢复 `lockedMode`），并在发送中挂载实时审批卡片。

## 4. 验证证据
- **新增专项回归测试**：`tests/sdd-bugfix-code-mode-tools.test.mjs` — **5/5 PASS**（修复前红灯 0/5，修复后全绿 5/5）。
- **全量非浏览器 Node 回归测试**：`node --test $(ls tests/*.mjs | grep -v 'sdd-real-homepage-smoke.test.mjs')` — **96/96 PASS，0 失败**（已同步更新 3 个旧静态契约测试以适配 `ai_core/` 模块化拆分与双参工具 Schema）。
- **前端类型检查与生产构建**：`npm run build`（`vue-tsc --noEmit && vite build`）— **PASS**（0 TS 错误，3585 模块打包完成）。
- **环境受限说明（需本机补跑）**：
  - 当前 macOS Seatbelt 沙箱拦截 `/Users/ls/.cargo/bin`，无法在沙箱内执行 `cargo test`；`ai_core/*` 已内置 12 条 Rust 单元测试，请在本机终端执行 `cd /Users/ls/code/mianshi/src-tauri && cargo test`。
  - Chromium 冒烟测试（`tests/sdd-real-homepage-smoke.test.mjs`）因沙箱 `ProcessSingleton` 限制未在沙箱内运行，可在本机单独执行复核。
