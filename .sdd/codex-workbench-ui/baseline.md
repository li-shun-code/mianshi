# Legacy Parity Baseline — codex-workbench-ui

Generated: 2026-12-17 | Scope: Full-App Codex Desktop Redesign (`DEC-001`, `DEC-002`, `DEC-003`)
Rule: **Zero Silent Reduction** — every existing feature below is marked `KEEP` unless explicitly modified/dropped via `DEC-*`.

## 1. Quantitative Inventory Summary
- **Primary Views (4 core + 3 plugin-gated views)**: `App.vue` shell, `AssistantWorkspaceView.vue`, `KnowledgeView.vue`, `AiSettingsView.vue` (embedded in `SettingsModal.vue`); optional plugin views (`ResumeView.vue`, `InterviewHubView.vue`, `JobsView.vue`, `QuestionHubView.vue`, `InterviewView.vue`).
- **Workspace Sub-Components (6)**: `WorkspaceHeaderBar.vue`, `WorkspaceMessageList.vue`, `WorkspaceComposer.vue`, `WorkspaceRightCanvas.vue`, `ProjectCheckPanel.vue`, `AgentRunEvidence.vue`.
- **Feature Drawers & Modals (10)**: `GitWorkspaceDrawer.vue` (+ `GitReview.vue`), `BuiltinBrowserDrawer.vue`, `SddWorkflowDrawer.vue`, `MemorySkillsModal.vue`, `MultiEngineTeamModal.vue`, `OfficeStudioModal.vue`, `SettingsModal.vue`, `ThemeCustomizerModal.vue`, `PluginCenterModal.vue`, `CommandPaletteModal.vue`, `SshManagerModal.vue`, `ImBridgeModal.vue`.
- **Theme Presets (4 built-in + custom JSON import/export)**: `slate-steel` (default light), `warm-paper`, `forest-mint`, `graphite-dusk` (dark).

## 2. Itemized Feature Parity Checklist

### A. Left Sidebar & Global Shell (`src/App.vue`)
- [KEEP] Collapsible sidebar (`228px` expanded / `64px` icon rail) + mobile slide-over drawer + `Esc` close.
- [KEEP] Primary actions: `新建对话` (`data-primary-chat`), `搜索` (`⌘K` / `Ctrl+K` Command Palette).
- [KEEP] Project folders: create (`新建项目` dialog + directory picker), expand/collapse, rename, delete, per-project `+ 新建对话`.
- [KEEP] Thread lists: Project threads + General threads (`自由对话`), rename, delete, active running/approval status badge (`运行中` / `等确认`).
- [KEEP] Bottom utility bar: `更多` menu (`资料库`, enabled plugins, `管理扩展`) + `设置` button (with update indicator).
- [KEEP] Global modals & bridges: `MemorySkillsModal`, `SshManagerModal`, `ThemeCustomizerModal`, `DesktopPet`, `RemoteApprovalBar`, `ImBridgeModal`, `CommandPaletteModal`, `PluginCenterModal`, `SettingsModal`, GitHub update dialog.

### B. Main Workspace (`src/views/AssistantWorkspaceView.vue` & `src/components/workspace/*`)
- [KEEP] Header bar: Mode selector (`聊天` / `工作` / `学习`, locked after first user turn), Project breadcrumb + Session title, `本地检查` trigger, `改动` (Diff) trigger.
- [KEEP] Message stream: User bubble (attachments, Git checkpoint badge, `编辑重发`, `回滚到此轮`), Assistant stream (`ToolActivityTimeline`, `MarkdownWithMermaid`, `PlanModeCard`, Office blueprint export cards, pending doc action confirmation + remote approval push, change-batch undo, copy / `沉淀为 Skill` / `重新生成`).
- [KEEP] Study mode companion bar: `生成学习大纲`, `生成思维导图`, `随堂自测`, expandable outline node pills.
- [KEEP] Composer: `/` slash commands & skills menu, `@` file & git mention menu, `TaskRepoPicker`, attachments / images (paste + drag-drop + picker), `+` tools popover (file, image, project dir, thinking level), permission mode selector (`逐项审批` / `只读规划` / `自动改文件`), `继续未完成步骤` button, `ModelSwitcher`, Send / Stop button, Token budget warning + `/compact`.
- [KEEP] Right panels & drawers: Project Docs & Learning Outline panel, Harness Runtime Drawer (`运行时技能`, `跨会话记忆`, `Hooks 与分层权限`, `MCP 连接池`, `后台进程`), `GitWorkspaceDrawer` (Diff / Checkpoint / Worktree / Commit / Discard), `BuiltinBrowserDrawer`, `SddWorkflowDrawer`, `ProjectCheckPanel`.

### C. Knowledge Base (`src/views/KnowledgeView.vue`)
- [KEEP] Header actions: `导入文件夹`, `导入文件 / ZIP`, `更多` (`新建目录`, `FTS5 召回调试`, `清空资料库`), live import progress bar.
- [KEEP] 3 summary stat cards: `文档总数`, `FTS5 知识切片`, `目录层级`.
- [KEEP] Left folder tree with search filter, `全部资料`, per-folder doc counts & delete.
- [KEEP] Right paginated document table with keyword filter, preview (`原文预览` / `AI 可视化导图` / `FTS5 切片`), `AI 提炼导图`, `存为项目文档`, copy, delete.

### D. Settings & Theme (`src/components/SettingsModal.vue`, `src/views/AiSettingsView.vue`, `src/components/ThemeCustomizerModal.vue`)
- [KEEP] `SettingsModal` 3 tabs: `大模型设置` (`AiSettingsView` with AES-256-GCM encrypted OpenAI-compatible providers, connectivity test, local CLI probes for Claude Code / Codex / Pi / Edge-TTS), `Web 访问` (local HTTP+SSE server toggle, port, LAN switch, tokenized URLs), `版本与更新` (GitHub release check + TUN proxy compatibility).
- [KEEP] `ThemeCustomizerModal`: 4 built-in presets + custom palette editor + JSON import/export (`applyThemeToDocument` + `html.devnote-dark`).
