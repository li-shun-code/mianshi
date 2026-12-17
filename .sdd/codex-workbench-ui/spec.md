# Feature Specification — codex-workbench-ui

## Goal
Redesign the full **`ls-agent`** desktop/web application (Main Workspace, Knowledge Base, Settings Center, and Theme System) around the **OpenAI Codex Desktop App** workbench interaction model and minimalist visual craft, while honoring the project's eye-friendly Slate + steel-blue constitution (`.sdd/constitution.md`) and preserving 100% of existing features (`baseline.md`).

Instead of hiding code review, terminal checks, worktrees, and runtime telemetry behind modal overlays, the redesigned workbench lets the user and AI work side by side in a crisp, low-noise 3-pane Codex layout with live diff inline commenting, an integrated `⌘J`/`Ctrl+J` terminal + quick actions dock, thread-level Local/Worktree & Pin/Fork workflows, and seamless Light/Dark mode switching.

## Non-Goals
- Do NOT remove, break, or silently simplify any existing feature listed in `baseline.md` (`DEC-001`).
- Do NOT introduce harsh saturated blue body text, purple accents, or native browser `alert`/`confirm`/`prompt` popups (`.sdd/constitution.md`).
- Do NOT rewrite Rust AI engine core semantics or break existing 4-file command contracts (`lib.rs`, `web_server.rs`, `tauri.ts`).
- Do NOT implement macOS screen-recording Computer Use / Appshots or cloud remote SSH hosting in this UI milestone (those remain separate future features).

## Requirements

### 1. Global Codex Design System & Light/Dark Theme (`DEC-003`)
- **R-1.1 Unified Design Tokens**: Define semantic CSS tokens in `src/styles/main.css` synchronized with `themeStore.ts` (`--cx-bg`, `--cx-surface`, `--cx-sidebar`, `--cx-elevated`, `--cx-border`, `--cx-text`, `--cx-text-muted`, `--cx-accent`, `--cx-diff-add-bg`, `--cx-diff-del-bg`) covering both default **Codex Slate Light** (`#F7F8FA` / `#FFFFFF` / `#0F172A` / `#336699`) and **Codex Slate Dark** (`#0F141C` / `#161D27` / `#E6EDF5` / `#5E92C6`).
- **R-1.2 One-Click Light/Dark Toggle**: Provide a direct Light/Dark theme toggle button in the left sidebar bottom bar (synced with `themeStore.ts`, preserving all 4 presets and custom themes in `ThemeCustomizerModal`).
- **R-1.3 Consistent Full-App Visual Language**: Unify typography scale, 1px hairline borders, compact pill buttons, empty states, and card surfaces across Main Workspace, Knowledge Base (`KnowledgeView.vue`), and Settings Center (`SettingsModal.vue` + `AiSettingsView.vue`).

### 2. Codex Left Sidebar — Threads, Pin/Fork & Worktree Badges (`DEC-002`)
- **R-2.1 Thread Metadata & Persistence**: Extend `ChatSessionRecord` (`src/utils/resumeChatHistory.ts`) with optional backward-compatible fields: `pinned?: boolean`, `forkedFrom?: { sessionId: string; messageIndex: number; title?: string }`, and `executionTarget?: { mode: 'local' | 'worktree'; worktreePath?: string; branch?: string }`.
- **R-2.2 Pin & Fork Thread Actions**:
  - Pinned threads sort to the top of their Project / General section with a subtle pin indicator.
  - Users can **Pin / Unpin** any thread from its sidebar menu, and **Fork** a new thread either from the sidebar menu or from any assistant message turn (copying messages up to that turn into a new independent thread with a `分叉自 ...` origin badge).
- **R-2.3 Live Thread Status & Worktree Indicators**: Show clean Codex-style status dots/badges (`运行中` / `等审批`) and `Worktree` branch badge next to worktree-bound threads, plus quick top-level shortcuts in the sidebar for `资料库` and `Harness` without cluttering the thread list.

### 3. Codex Center Stage — Compact Header, Activity Cards & Floating Composer (`DEC-002`)
- **R-3.1 Codex Top Bar**: Compact 44px–48px top bar displaying: Mode badge/selector, Project + Thread title, active **Git Branch / Worktree pill** (when repo bound), and concise **Quick Action buttons** (`终端 ⌘J`, `审查 Diff`, `Harness`, `项目文档`) with active toggle states.
- **R-3.2 Codex-Style Tool & Command Timeline**: Upgrade `ToolActivityTimeline.vue` to clean Codex collapsible step pills with file/command monospace chips, status indicators, and expandable output blocks that work cleanly in both Light and Dark themes.
- **R-3.3 Codex Floating Composer**: Refine the bottom composer with a clean segmented bottom toolbar:
  - Left: `+` attachments/images/thinking menu, **Local / Worktree execution target switcher** (when repo bound in Work mode, allowing switching to an existing worktree or creating a new isolated worktree), and Permission pill.
  - Right: Context usage indicator (compact pill), `ModelSwitcher`, and crisp Send / Stop control.
- **R-3.4 Message Turn Fork**: Add a `从此分叉` (Fork from here) button on assistant message action bars to branch a fresh thread from that exact turn without polluting the original conversation.

### 4. Codex Right Split-Pane Workbench — Review Diff + Inline Comments + Harness (`DEC-002`)
- **R-4.1 Docked Resizable Right Workbench Pane**: Replace forced modal-only blocking for Diff/Docs/Harness with a toggleable, side-by-side **Codex Workbench Split-Pane** docked on the right side of the chat stage (with draggable resize handle on desktop and responsive drawer fallback on narrow viewports) containing unified tabs:
  - **Review Diff (`审查`)**: File change list with `+add / -del` stats, unified syntax-colored diff viewer with clickable line numbers, **Inline Comment box on any diff line** (users can add multiple line-specific review comments and click **「发送给 AI 修改」** to dispatch a structured line-referenced fix prompt directly into the active chat thread), per-file Discard, and quick Commit bar.
  - **Harness (`运行时`)**: Direct embedded view of Skills, Memory, Hooks/Policy, MCP Pool, and Background Processes (reusing `WorkspaceRightCanvas` logic without extra nested modal layers).
  - **项目文档 (`文档`)**: Project docs & Learning outline tabs (preserving 100% of existing doc editing, sync to Knowledge Base, and outline tracking).
  - **Worktree (`工作树`)**: List, create, switch, and remove Git worktrees directly in the workbench pane.
- **R-4.2 Preserve Full Multi-Repo Git Review**: Keep a 1-click button inside the Review tab to open the full-screen `GitReview` / `GitWorkspaceDrawer` modal when reviewing multi-repo workspaces.

### 5. Codex Integrated Bottom Terminal & Quick Actions (`⌘J` / `Ctrl+J`) (`DEC-002`)
- **R-5.1 Toggleable Integrated Terminal Dock**: Add a collapsible bottom terminal & action dock inside the center workspace toggled via `⌘J` / `Ctrl+J` or the header `终端` button.
- **R-5.2 One-Click Action Chips & Live Output**: Integrate the existing `ProjectCheckPanel` safe presets (`工作区状态`, `改动统计`, `空白检查`, `最近提交`, `Node 测试`, `Rust 测试`, `Java 测试`) AND live **Background Processes (`bg_process_list` / `bg_process_status` / `bg_process_kill`)** into a clean Codex terminal dock with ANSI-safe monospace log view, Stop button, and "发送错误给 AI 排查" (Send error output to AI) button.

### 6. Full-App Codex Styling — Knowledge Base & Settings Center (`DEC-001`, `DEC-003`)
- **R-6.1 Knowledge Base (`KnowledgeView.vue`)**: Restyle into Codex minimalist workspace aesthetics (clean hairline cards, subtle monochrome stat pills, refined folder tree & table spacing, full Light/Dark theme compatibility, preserving every import/FTS5/preview/mindmap/save-to-project feature).
- **R-6.2 Settings Center (`SettingsModal.vue` & `AiSettingsView.vue`)**: Restyle into Codex Settings aesthetics (crisp left rail navigation, neutral Slate active states instead of bright `bg-blue-50 text-blue-700`, clean provider cards, full Light/Dark theme compatibility, preserving every model/CLI/Web/Update/Proxy feature).

## Edge Cases & Constraints
- **Session Isolation**: Switching threads or projects MUST preserve per-session draft text, inline review comments scoped by `(sessionKey, repoDir)`, and never leak worktree paths across unrelated projects.
- **Non-Git & Browser-Mode Safety**: When a project has no local directory or is not a Git repo, Review Diff / Worktree / Terminal tabs MUST display clear, non-crashing empty/guidance states; in browser (non-Tauri) mode, desktop-only local check actions remain safely disabled with clear hints.
- **Zero Native Popups & Zero Purple**: All confirmations use Element Plus `ElMessageBox`; zero purple classes (`purple-*`, `violet-*`, `indigo-*`) introduced.
- **Backward Compatibility**: Existing `localStorage` chat histories without `pinned`/`forkedFrom`/`executionTarget` MUST load seamlessly with zero data loss.

## Acceptance Criteria
- **AC-1 (Codex Design Tokens & Light/Dark Toggle)**: `src/styles/main.css` defines unified Codex Light & Dark CSS tokens synced with `themeStore.ts`; sidebar provides a 1-click Light/Dark toggle that updates `html.devnote-dark` and persists across reloads, with zero purple accents.
- **AC-2 (Thread Pin, Fork & Worktree Metadata)**: `resumeChatHistory.ts` supports `togglePinChatSession`, `forkChatSession`, and `setSessionExecutionTarget`; pinned threads sort first, forked threads clone messages up to the chosen turn with `forkedFrom` metadata, and legacy sessions without these fields load cleanly.
- **AC-3 (Docked Right Codex Workbench Split-Pane)**: `AssistantWorkspaceView.vue` renders a toggleable, resizable right split-pane (`CodexWorkbenchPane.vue`) with `审查 (Diff)` / `工作树` / `运行时 (Harness)` / `文档` tabs alongside the chat stream without blocking chat interaction.
- **AC-4 (Review Diff Inline Comments -> AI Fix Loop)**: Clicking any diff line in the Review tab opens an inline comment editor; saved comments list file path + line number + comment text, and clicking「发送给 AI 修改」constructs and sends a structured line-specific review prompt to the active chat thread (and clears submitted comments).
- **AC-5 (Integrated Bottom Terminal Dock & `⌘J`/`Ctrl+J`)**: Pressing `⌘J`/`Ctrl+J` or clicking the header `终端` button toggles the bottom terminal dock (`CodexTerminalDock.vue`), surfacing one-click project check Actions, live output, background process logs, and a「发送输出给 AI 排查」button.
- **AC-6 (Local / Worktree Switcher in Composer)**: When a Git repo is bound in Work mode, the composer displays a `Local / Worktree` pill allowing switching between main repo and existing worktrees or creating a new worktree, updating session `executionTarget` and active repo directory cleanly.
- **AC-7 (Knowledge Base & Settings Codex Polish)**: `KnowledgeView.vue`, `SettingsModal.vue`, and `AiSettingsView.vue` adopt the unified Codex minimalist Slate Light/Dark design tokens (removing harsh `bg-blue-50 text-blue-700` active states) while retaining 100% of baseline actions.
- **AC-8 (Build, Contract Tests & Visual Verification)**: `npm run build` (`vue-tsc --noEmit && vite build`) passes with 0 errors; new automated tests (`tests/sdd-codex-workbench-ui.test.mjs`) + existing `tests/sdd-*.test.mjs` pass 100%; Cloud VM Playwright renders and screenshots Light Mode, Dark Mode, Right Split-Pane Review Diff + Inline Comment, Bottom Terminal Dock (`⌘J`), Knowledge Base, and Settings Center with 0 uncaught page errors.

## Living Spec Delta
- **Domain**: `codex-workbench-ui`
- **ADDED**:
  - Codex 3-pane split workbench (`CodexWorkbenchPane.vue`) with docked Review Diff, line-level Inline Comments -> AI prompt dispatch, Worktree management, embedded Harness runtime, and Project Docs.
  - Integrated bottom terminal & quick-action dock (`CodexTerminalDock.vue`) toggled by `⌘J`/`Ctrl+J` unifying project checks and background processes.
  - Thread Pin, Fork (from sidebar or any message turn), and Local/Worktree execution target metadata in `resumeChatHistory.ts`.
  - Global Codex Light/Dark design token system and 1-click sidebar theme toggle.
- **MODIFIED**:
  - `App.vue`, `AssistantWorkspaceView.vue`, `ToolActivityTimeline.vue`, `KnowledgeView.vue`, `SettingsModal.vue`, and `AiSettingsView.vue` restyled to unified Codex minimalist Slate Light/Dark visual language while keeping 100% functional parity.
- **REMOVED**:
  - None (100% legacy feature parity preserved per `baseline.md`).
