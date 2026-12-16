# Technical Design Plan — agent-workbench-pro-suite

## 1. Architecture & Data Flow

本特性在现有「纯前端 Vue 3 + Rust Tauri v2 统一 AI Core」架构上做增量增强，保持「聊天 (`chat`) / 工作 (`work`) / 学习 (`study`)」三模式首轮锁定体系不变，围绕 6 条主链路打通前后端：

1. **交互式 Plan Mode 闭环与澄清问答卡 (`DEC-001` ~ `DEC-003`)**
   - `prompts.rs` 在 `work` + `plan` 权限下注入结构化输出契约：遇到关键歧义输出 ```plan_questions JSON 块，形成方案输出 ```execution_plan JSON 块；当会话存在 `active_plan_context` 且处于写入权限时，要求每推进/完成步骤输出 `<plan_progress id="..." status="in_progress|done|skipped" note="..." />`。
   - 前端 `planModeStore.ts` 提供容错流式解析器（`parsePlanQuestionsBlock`、`parseExecutionPlanBlock`、`parsePlanProgressTags`、`applyPlanProgress`、`buildClarificationSubmitPrompt`、`buildPlanExecutionPrompt`、`buildResumeRemainingStepsPrompt`）。
   - `PlanModeCard.vue` 渲染交互式澄清卡（单选/多选 + 备注）与可编辑计划卡（勾选、编辑标题、新增、删除步骤），底部提供双批准按钮：**「批准并自动改文件 (`accept_edits`)」**与**「批准并逐步询问 (`ask`)」**；批准后自动切换权限、锁定 `status = 'approved'` 并触发续跑，执行中通过 `<plan_progress>` 实时回填并持久化到 `ChatSessionRecord.activePlan`。
2. **内置 SDD+TDD 工程工作流 (`DEC-005`)**
   - Rust 新模块 `src-tauri/src/ai_core/project_rules.rs` 提供安全沙箱内的 `read_project_sdd_state(project_dir)`（解析 `.sdd/state.json`、`.sdd/constitution.md` 及活跃特性的 `tasks.md` `[x]` / `[ ]` 计数）与 `init_project_sdd_constitution(project_dir, content)`（校验路径在项目根内且拒绝 `..` 与敏感文件，创建 `.sdd/constitution.md` 与初始 `.sdd/state.json`）。
   - 前端 `sddWorkflowStore.ts` 维护阶段顺序（`SPEC_DRAFTING -> SPEC_REVIEW -> PLAN_DRAFTING -> PLAN_REVIEW -> TDD_RED -> TDD_GREEN -> VERIFY -> DONE`）、默认宪章模板与阶段推进/Bugfix 提示词构造器；`assistantStore.ts` 新增 `/sdd` 与 `/bugfix` 斜杠指令；`SddWorkflowDrawer.vue` 提供顶栏胶囊抽屉与一键初始化/新特性/Bugfix/推进下一阶段操作。
3. **项目级规则文件智能探测与注入 (`DEC-004`、`DEC-005`)**
   - `project_rules.rs` 扫描首个有效 `code_dirs` 根目录下的候选规则文件：默认启用 `AGENTS.md`、`CLAUDE.md`、`.sdd/constitution.md`；可选默认关闭 `.cursorrules`。单文件截断上限 6,000 字符、总注入上限 12,000 字符，跳过二进制与敏感文件。
   - `commands.rs` 暴露只读命令 `read_project_rule_files(project_dir)`，并在 `project_chat_workspace` 中按前端传入的 `enabled_rule_files: Option<Vec<String>>` 过滤拼接后注入 `WorkspacePromptParams.project_rules_text`（Tier 2）。
4. **上下文窗口占用 & Token 实时计量与压缩提醒 (`DEC-004`)**
   - `ai_engine.rs` 在 OpenAI 流式请求中默认附加 `stream_options: { "include_usage": true }`；若上游返回 HTTP 400/422 且错误体包含 `stream_options`，自动去掉 `stream_options` 重试一次。
   - `OpenAiSseAccumulator` 提取最终 chunk 中的 `usage`（`prompt_tokens` / `completion_tokens` / `total_tokens`），通过 `StreamOptions.usage_reporter` 回调在 `commands.rs` 发射 `project-chat-usage` 事件（携带 `{ sessionId, promptTokens, completionTokens, totalTokens }`）。
   - 前端 `tokenBudgetStore.ts` 提供模型上下文上限映射表（DeepSeek 64k/128k、Claude 200k、GPT-4o/5 128k/200k、默认 128k）与中文/ASCII 确定性 Token 估算兜底，计算占用率并在 `>= 80%` 时高亮提示一键调用 `compact_project_chat`。
5. **轮次级自动快照、一键回滚与消息编辑重发 (`DEC-004`)**
   - `resumeChatHistory.ts` 为 `ChatMessageRecord` 增加 `checkpointRef?: string`、`checkpointLabel?: string`，为 `ChatSessionRecord` 增加 `activePlan?: SessionPlanState`、`tokenUsage?: SessionTokenUsage`（同步更新 `cloneMessage` 与 `loadChatSessions` 清洗逻辑）。
   - `AssistantWorkspaceView.vue` 在 `work` 模式非 `plan` 权限且存在有效 Git `projectDir` 时，发消息前静默调用 `git_create_checkpoint` 并绑定 `checkpointRef` 到该条用户消息；消息悬停操作区新增「编辑重发」与「回滚到此轮」（使用 Element Plus 弹窗选择仅回滚对话或同时 `git_restore_checkpoint`）。
6. **零 Key `web_search` 工具与项目级 Post-Edit Hook (`DEC-004`)**
   - `ai_engine.rs` 在 `openai_workspace_tools_schema` 注册只读工具 `web_search(query, max_results?)`，请求 DuckDuckGo HTML/Lite 端点（12s 超时），经纯函数 `parse_ddg_search_results` 提取结构化 `title`/`url`/`snippet`（含 Rust 单元测试）。
   - `projectStore.ts` 为 `ProjectRecord` 增加 `postEditHookEnabled?: boolean`、`postEditHookCommand?: string`；`StreamOptions` 增加 `post_edit_hook: Option<String>`。每次 `patch_file` / `write_file` 成功写入且 `allow_workspace_write == true` 时，若配置了 Hook，先经 `is_hardline_blocked_command` 与工作区目录沙箱校验，再调用 `tool_run_workspace_command(writable_roots, hook_cmd, None, Some(60))` 执行（自动复用 `CREATE_NO_WINDOW` 与 `sanitized_child_env()`），并将退出码和截断输出追加回工具结果及 `hook: ...` 活动日志。

## 2. Target Files

### 新增文件
- `src-tauri/src/ai_core/project_rules.rs` — 规则文件探测/读取/拼装 + `.sdd/` 状态读取与安全宪章初始化（含 Rust 单元测试）
- `src/utils/planModeStore.ts` — `plan_questions` / `execution_plan` / `<plan_progress>` 流式容错解析、状态归并与提示词构造
- `src/utils/tokenBudgetStore.ts` — 模型上下文窗口映射、混合字符确定性 Token 估算、占用率与 80% 压缩阈值判断
- `src/utils/sddWorkflowStore.ts` — SDD+TDD 阶段定义、默认项目宪章模板、`/sdd` & `/bugfix` 阶段提示词编排
- `src/components/PlanModeCard.vue` — 澄清问答卡 + 可编辑计划卡 + 双批准按钮 + 实时进度条与断点续跑按钮
- `src/components/SddWorkflowDrawer.vue` — 顶栏 SDD 工作流抽屉（阶段进度条、宪章预览、一键初始化/新特性/Bugfix/推进）
- `tests/sdd-workbench-pro-backend.test.mjs` — Wave 1 后端规则/SDD/Prompts 契约测试
- `tests/sdd-workbench-pro-stores.test.mjs` — Wave 1 前端纯逻辑 Store 行为测试
- `tests/sdd-workbench-pro-schema.test.mjs` — Wave 1 历史/项目/斜杠命令 Schema 持久化测试
- `tests/sdd-workbench-pro-engine.test.mjs` — Wave 2 后端 Engine/Commands/lib.rs 契约测试
- `tests/sdd-workbench-pro-components.test.mjs` — Wave 2 前端 API 与组件契约测试
- `tests/sdd-workbench-pro-ui.test.mjs` — Wave 3 工作台端到端集成与宪章合规测试

### 修改文件
- `src-tauri/src/ai_core/mod.rs` — 导出 `pub mod project_rules;`
- `src-tauri/src/ai_core/prompts.rs` — 扩展 `WorkspacePromptParams` 与 Plan/SDD/规则注入提示词
- `src-tauri/src/ai_engine.rs` — `TokenUsage`、SSE `usage` 解析、`stream_options` 400/422 降级重试、`web_search` 工具与 Post-Edit Hook 执行
- `src-tauri/src/commands.rs` — 新增 `read_project_rule_files`、`read_project_sdd_state`、`init_project_sdd_constitution`；扩展 `project_chat_workspace` 参数与 `project-chat-usage` 事件
- `src-tauri/src/lib.rs` — 在 `tauri::generate_handler![]` 中注册 3 个新 Tauri 命令
- `src/utils/resumeChatHistory.ts` — 扩展 `ChatMessageRecord`（`checkpointRef` / `checkpointLabel`）与 `ChatSessionRecord`（`activePlan` / `tokenUsage`）
- `src/utils/projectStore.ts` — 扩展 `ProjectRecord` / `ProjectInput`（`postEditHookEnabled` / `postEditHookCommand`）
- `src/utils/assistantStore.ts` — 新增 `/sdd`、`/bugfix` 内置斜杠指令
- `src/api/tauri.ts` — 封装 3 个新命令、`projectChatWorkspace` 新可选参数及 `onProjectChatUsage` 事件监听
- `src/views/AssistantWorkspaceView.vue` — 集成 Plan 卡片、SDD 胶囊与抽屉、规则徽标与开关、Token 胶囊与 80% 压缩提示、Turn 自动快照/回滚/编辑重发、Post-Edit Hook 配置入口

## 3. Interfaces & Contracts

### 3.1 Rust 后端新增结构体与命令 (`project_rules.rs` / `commands.rs`)
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRuleFileInfo {
    pub file_name: String,        // "AGENTS.md" | "CLAUDE.md" | ".sdd/constitution.md" | ".cursorrules"
    pub relative_path: String,
    pub byte_size: usize,
    pub default_enabled: bool,    // AGENTS.md, CLAUDE.md, .sdd/constitution.md => true; .cursorrules => false
    pub truncated: bool,
    pub preview: String,          // 前 600 字符预览
    pub content: String,          // 截断后正文（<= 6,000 字符）
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSddState {
    pub initialized: bool,
    pub has_constitution: bool,
    pub constitution_preview: String,
    pub active_feature: Option<String>,
    pub phase: String,            // "UNINITIALIZED" | "SPEC_DRAFTING" | ... | "DONE"
    pub spec_approved: bool,
    pub plan_approved: bool,
    pub tasks_completed: usize,
    pub tasks_total: usize,
    pub updated_at: String,
}

#[tauri::command]
pub fn read_project_rule_files(project_dir: String) -> Result<Vec<ProjectRuleFileInfo>, String>;
#[tauri::command]
pub fn read_project_sdd_state(project_dir: String) -> Result<ProjectSddState, String>;
#[tauri::command]
pub fn init_project_sdd_constitution(project_dir: String, content: String) -> Result<ProjectSddState, String>;
```

### 3.2 Rust `ai_engine.rs` 与 `commands.rs` 扩展契约
- `TokenUsage`: `{ pub prompt_tokens: u32, pub completion_tokens: u32, pub total_tokens: u32 }`
- `StreamOptions`: 新增 `pub post_edit_hook: Option<String>`、`pub usage_reporter: Option<Arc<dyn Fn(TokenUsage) + Send + Sync>>`
- `ProjectChatUsagePayload`（事件名 `"project-chat-usage"`）：`{ session_id: String, prompt_tokens: u32, completion_tokens: u32, total_tokens: u32 }`（camelCase 序列化）
- `project_chat_workspace` 新增可选参数：
  - `enabled_rule_files: Option<Vec<String>>`
  - `post_edit_hook: Option<String>`
  - `active_plan_context: Option<String>`
  - `sdd_phase_hint: Option<String>`
- `web_search` 工具 Schema：`{ query: string (required), max_results?: number (1..=10, default 5) }`；`parse_ddg_search_results(html: &str, max_results: usize) -> Vec<WebSearchHit>` 独立纯函数便于单测。

### 3.3 前端 TypeScript 共享类型 (`planModeStore.ts` / `tokenBudgetStore.ts` / `sddWorkflowStore.ts` / `resumeChatHistory.ts`)
```ts
export type PlanStepStatus = 'pending' | 'in_progress' | 'done' | 'skipped';
export interface PlanStepItem {
  id: string;
  title: string;
  detail?: string;
  files?: string[];
  status: PlanStepStatus;
  enabled: boolean;
  note?: string;
}
export interface SessionPlanState {
  planId: string;
  title: string;
  summary?: string;
  status: 'draft' | 'approved' | 'completed';
  approvedPermission?: 'accept_edits' | 'ask';
  steps: PlanStepItem[];
  updatedAt: string;
}
export interface PlanQuestionItem {
  id: string;
  title: string;
  multiSelect?: boolean;
  options: Array<{ label: string; value: string; recommended?: boolean }>;
}
export interface SessionTokenUsage {
  promptTokens: number;
  completionTokens: number;
  totalTokens: number;
  source: 'api' | 'estimated';
  updatedAt: string;
}
```

## 4. Constitution Alignment
- **视觉红线**：所有新增卡片、胶囊与抽屉采用护眼石板灰（`#0F172A` / `#1E293B` / `#475569`）、中性浅灰表面（`#F7F8FA` / `#FFFFFF`）与钢蓝主强调色（`#336699`）；严禁任何紫色强调色；所有确认框统一使用 Element Plus `ElMessageBox` / `el-dialog`，严禁原生 `alert`/`confirm`/`prompt`。
- **安全红线**：Post-Edit Hook 强制校验 `allow_workspace_write == true`、`is_hardline_blocked_command`、目录沙箱、`sanitized_child_env()` 与 Windows `CREATE_NO_WINDOW`；规则文件与 SDD 读写严禁越界（`..`）与读取敏感文件（`.env*` / `*.key` / `*.pem` / `*secret*` / `*credential*`）。
- **会话隔离**：`project-chat-usage`、`activePlan`、`tokenUsage` 与流式取消键全部按 `{namespace}:{sessionId}` 隔离。
- **构建与验证门禁**：`npm run build`（`vue-tsc --noEmit && vite build`）0 错误；新增与既有 Node 回归测试全绿（排除 Seatbelt 限制的 Chromium smoke 测试）。
