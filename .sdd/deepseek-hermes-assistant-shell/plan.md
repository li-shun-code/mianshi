# Technical Plan — deepseek-hermes-assistant-shell (M1)

## 1. Architecture & Data Flow
将 DevNote Studio 重构为 **DeepSeek 极简对话外壳 + 项目文件夹多对话 + 内置资料库与可视化回答 + 插件启用/禁用体系**，并保持 100% 兼容既有本地数据与后端流式接口，为 M2 自研 Rust Hermes Agent 内核留出清晰抽象边界。

```
App.vue (248px 极简左侧栏 + 主视图路由)
 ├── 顶部: 品牌 + 折叠 + [+ 新建对话]
 ├── 中部:
 │    ├── 项目（文件夹）区: ProjectRecord[] -> 展开展示 proj:<id> 多条对话 + [+ 项目内对话]
 │    └── 自由对话区: general 命名空间多条对话
 ├── 底部:
 │    ├── 内置核心: [资料库 (KnowledgeView)] + [插件中心 (PluginCenterModal)]
 │    ├── 动态已启用插件: resume-studio / mock-interview / knowledge-review（纯启用/禁用）
 │    └── 模型状态 & 设置 (SettingsModal)
 └── 主区域:
      ├── AssistantWorkspaceView.vue (默认主舞台)
      │    ├── 顶部极简条 (h-12): 对话标题/项目面包屑 + 右侧画布开关
      │    ├── 中间居中对话流 (max-w-3xl):
      │    │    ├── 空状态: 随 chat/study/code 动态适配的 4 张对称启动卡
      │    │    ├── 消息流: MarkdownWithMermaid (护眼石墨灰+Markmap/ECharts/Mermaid/StudyCards)
      │    │    │          + ToolActivityTimeline + DEC-005 待确认文档变更卡 & 删除二次弹窗
      │    │    └── 超级输入框: 左下角 [聊天|学习|编码] 模式胶囊 + / 技能 + @ 上下文 + ModelSwitcher
      │    └── 右侧按需工作区画布 (默认隐藏，点击滑出):
      │         └── 等高 h-12 切换 [项目文档 | 学习大纲]，复用专注阅读/字号/编辑/导出/删除确认
      ├── KnowledgeView.vue (内置「资料库」)
      └── 插件视图 (仅启用时可进入): ResumeView / InterviewHubView / JobsView / QuestionHubView
```

## 2. Target Files & Contracts

### 2.1 护眼视觉与内置可视化（T-001）
- `src/styles/main.css`: `--el-color-primary: #336699`（低饱和钢蓝），背景 `#f7f8fa`，纯白卡片 `1px solid #e5e7eb`，`.md-body code` 改 `#f1f5f9` / `#334155`。
- `.sdd/constitution.md`: 更新视觉规范为护眼石墨灰 + 低饱和钢蓝 `#336699` + 零紫色 + 零原生弹窗。
- `src/components/MarkdownWithMermaid.vue`, `MarkmapBlock.vue`, `EchartsBlock.vue`, `InteractiveStudyBlock.vue`: 去除 `#1d4ed8` / `#1e3a8a` / `text-blue-700` 等刺眼蓝字，统一中性石墨灰顶栏与排版，Mermaid 主题降饱和。

### 2.2 项目文件夹多对话、三模式与权限模式状态（T-002）
- `src/utils/assistantStore.ts`:
  - `export type AssistantMode = 'chat' | 'study' | 'code';`
  - `export type PermissionMode = 'plan' | 'ask' | 'accept_edits' | 'bypass';`
  - `export const GENERAL_CHAT_NAMESPACE = 'general';`
  - `export function projectChatNamespace(projectId: string): string` (`proj:${projectId}` — 无缝复用既有历史对话)
  - `export function loadAssistantMode(storage?): AssistantMode` / `saveAssistantMode(mode, storage?)`
  - `export function loadPermissionMode(storage?): PermissionMode` / `savePermissionMode(mode, storage?)`
  - `export function getModePromptPrefix(mode: AssistantMode, permission: PermissionMode): string`
  - `export function listSlashCommands(enabledPlugins: BuiltinPluginId[]): SlashCommandItem[]`（统一描述动作型命令 + 内置技能 + 已启用插件命令）
  - `export function listGeneralSessions(storage?)` / `createGeneralSession(title?, storage?)` / `listProjectSessions(projectId, storage?)` / `createProjectSession(projectId, title?, storage?)`

### 2.3 插件启用/禁用体系、内置「资料库」与项目知识沉淀接口（T-003）
- `src/utils/pluginStore.ts`:
  - `export type BuiltinPluginId = 'resume-studio' | 'mock-interview' | 'knowledge-review';`
  - `export interface PluginManifest { id: BuiltinPluginId; name: string; description: string; category: string; slashCommand: string; defaultEnabled: boolean; }`
  - `export function loadPluginEnabledMap(storage?): Record<BuiltinPluginId, boolean>`（默认全部 `false`）
  - `export function setPluginEnabled(id, enabled, storage?)` / `usePluginStore()` 响应式组合式 API
- `src/components/PluginCenterModal.vue`: 极简插件中心弹窗，仅提供清晰说明与 `el-switch` 启用/禁用开关。
- `src/views/KnowledgeView.vue`: 标题统一改为内置「资料库」，顶部次要按钮收敛入「更多」下拉菜单，目录选中态与切片卡片护眼降噪。
- `src-tauri/src/commands.rs`, `src-tauri/src/web_server.rs`, `src/api/tauri.ts`: 新增 `sync_project_doc_to_knowledge(project_name, doc_title, content)`，在内置资料库自动创建/复用 `项目知识库/<项目名称>` 目录并写入/更新 FTS5 索引文档。

### 2.4 超级对话主舞台、右侧按需画布与项目分析闭环（T-004）
- `src/views/AssistantWorkspaceView.vue`:
  - Props: `activeProjectId: string | null`, `activeSessionId: string`, `drawerOpen: boolean`
  - Emits: `update:drawerOpen`, `sessions-changed`, `projects-changed`, `open-plugin`, `open-knowledge`
  - 集成：三模式输入框左下角胶囊切换、`/` 技能弹出菜单、`@` 上下文挂载（项目目录/文档/资料库 FTS5 检索范围/附件）、流式回复 + `ToolActivityTimeline` + `MarkdownWithMermaid` + `CollapsibleAiMessage`、DEC-005 待确认变更卡片（`confirmPendingActions` + `delete_doc` 强制 `ElMessageBox.confirm`）、右侧按需画布（项目文档阅读/编辑/专注模式/更多菜单 + Hermes 学习大纲与小结面板 + 保留一键「项目分析」并在分析完成或保存时自动调用 `syncProjectDocToKnowledge` 沉淀至 `资料库 / 项目知识库/<项目名称>`）。

### 2.5 DeepSeek 极简主外壳（T-005）
- `src/App.vue`:
  - 保留 `KeepAlive`、Web KV 同步、GitHub 自动更新、`SettingsModal`、`Ctrl+Shift+H` 快捷键。
  - 左侧极简边栏重构为「`+ 新建对话` + 项目文件夹树（展开多对话 + 新建项目弹窗）+ 自由对话列表 + 底部内置『资料库』『插件中心』+ 动态已启用插件列表 + 设置卡片」。
  - 监听 `pluginStore`：若当前所在视图对应的插件被禁用，自动安全切回主对话舞台。

## 3. Consistency & Constitution Audit (Analyze)
- **AC Coverage**: AC-1 → T-001；AC-2 → T-002；AC-3 → T-003；AC-4 → T-005；AC-5 → T-004；AC-6 → T-006（100% 覆盖）。
- **Decision Compliance**: 全部落实 DEC-001 ~ DEC-007，无范围蔓延，零破坏既有项目/文档/对话/资料库数据。
- **Constitution Red Lines**: 零紫色、零原生弹窗、不触碰只读沙箱与密钥加密红线。
