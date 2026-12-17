# Technical Design Plan — codex-workbench-ui

## 1. Architecture & Data Flow
The full-app Codex desktop redesign upgrades the frontend shell and workspace into a cohesive **3-Pane Codex Workbench + Bottom Terminal Dock** while reusing 100% of existing Rust Tauri/HTTP backend APIs (`gitWorkspaceStatus`, `gitFileDiff`, `gitDiscardFile`, `gitCommitAll`, `gitListWorktrees`, `gitCreateWorktree`, `gitRemoveWorktree`, `runProjectCheck`, `projectTestTargets`, `bgProcessList`, `bgProcessStatus`, `bgProcessKill`, `mcpPoolStatus`, `mcpPoolReset`, `listKnowledgeFolders`, `listKnowledgeDocs`).

```
App.vue (Codex Left Sidebar: Threads + Pin/Fork + Worktree Badge + Light/Dark Toggle + Quick Nav)
  ├── AssistantWorkspaceView.vue (Codex Center Stage + Floating Composer + Local/Worktree Pill)
  │     ├── Header Bar (Mode + Project/Thread + Branch Pill + [终端 ⌘J] [审查] [运行时] [文档])
  │     ├── Message Stream (ToolActivityTimeline + Markdown + Turn Fork)
  │     ├── CodexTerminalDock.vue (Bottom Collapsible Dock: Quick Action Chips + ProjectCheck + BgProcesses + Send to AI)
  │     └── CodexWorkbenchPane.vue (Right Resizable Split-Pane: 审查 Diff + Inline Comments | 工作树 | 运行时 Harness | 文档)
  ├── KnowledgeView.vue (Codex Minimalist Light/Dark Knowledge Base)
  └── SettingsModal.vue + AiSettingsView.vue (Codex Minimalist Light/Dark Settings Center)
```

## 2. Target Files
### New Files
- `src/utils/codexReviewComments.ts` — Numbered unified diff parser + scoped inline comment store + structured AI review prompt builder.
- `src/components/workspace/CodexWorkbenchPane.vue` — Docked resizable right Codex workbench split-pane (`审查`, `工作树`, `运行时`, `文档`).
- `src/components/workspace/CodexTerminalDock.vue` — Toggleable bottom terminal & quick-action dock (`⌘J`/`Ctrl+J`) unifying `ProjectCheckPanel` actions & `bg_process_*` live logs.
- `tests/sdd-codex-workbench-ui.test.mjs` — Automated contract & unit tests for thread Pin/Fork/Worktree metadata, theme toggle, Codex layout/styling compliance, and zero-purple/zero-popup gates.
- `tests/sdd-codex-review-comments.test.mjs` — Automated unit tests for numbered diff parsing, scoped inline comment CRUD, and structured line-specific AI fix prompt generation.

### Modified Files
- `src/utils/resumeChatHistory.ts` — Add optional `pinned`, `forkedFrom`, `executionTarget` fields + `togglePinChatSession`, `forkChatSession`, `setSessionExecutionTarget`.
- `src/utils/themeStore.ts` — Add `toggleLightDarkTheme()` helper + Codex dark/light semantic variable tokens.
- `src/styles/main.css` — Unified Codex Light/Dark CSS tokens (`--cx-*`), Element Plus dark-mode table/dialog/drawer/input polish, zero purple.
- `src/components/ToolActivityTimeline.vue` — Compact Codex collapsible step pills & Light/Dark safe output blocks.
- `src/views/KnowledgeView.vue` — Codex minimalist Light/Dark visual restyle (100% feature parity).
- `src/components/SettingsModal.vue` & `src/views/AiSettingsView.vue` — Codex minimalist Light/Dark restyle (neutral Slate active states, 100% feature parity).
- `src/App.vue` — Codex sidebar Pin/Fork menus, pinned ordering, worktree branch pills, quick `资料库` entry, 1-click Light/Dark toggle.
- `src/views/AssistantWorkspaceView.vue` — Wire `CodexWorkbenchPane`, `CodexTerminalDock` (`⌘J`/`Ctrl+J`), Composer `Local / Worktree` switcher, message-turn `从此分叉`, and Diff/Terminal -> AI feedback loops.

## 3. Shared Interfaces & Contracts

### A. Thread Metadata (`src/utils/resumeChatHistory.ts`)
```ts
export interface SessionForkOrigin {
  sessionId: string;
  messageIndex: number;
  title?: string;
}

export interface SessionExecutionTarget {
  mode: 'local' | 'worktree';
  worktreePath?: string;
  branch?: string;
}

// Added to ChatSessionRecord (all optional for 100% backward compatibility):
// pinned?: boolean;
// forkedFrom?: SessionForkOrigin;
// executionTarget?: SessionExecutionTarget;

export function togglePinChatSession(namespaceKey: string, sessionId: string, greeting: ChatMessageRecord, storage?: StorageLike): ChatHistoryState;
export function forkChatSession(namespaceKey: string, sessionId: string, upToMessageIndex: number | undefined, greeting: ChatMessageRecord, storage?: StorageLike): { state: ChatHistoryState; forkedSessionId: string | null };
export function setSessionExecutionTarget(namespaceKey: string, sessionId: string, target: SessionExecutionTarget | undefined, greeting: ChatMessageRecord, storage?: StorageLike): ChatHistoryState;
```
- Sorting rule in `sortSessionsDesc`: pinned sessions (`Boolean(s.pinned)`) always come before unpinned sessions; within each group, sort descending by `updatedAt`.

### B. Diff Inline Comments (`src/utils/codexReviewComments.ts`)
```ts
export interface NumberedDiffLine {
  type: 'meta' | 'hunk' | 'add' | 'del' | 'ctx';
  content: string;
  oldLine: number | null;
  newLine: number | null;
}

export interface InlineReviewComment {
  id: string;
  filePath: string;
  lineNumber: number;
  lineSide: 'new' | 'old';
  lineContent: string;
  comment: string;
  createdAt: string;
}

export function parseNumberedDiff(diffText: string): NumberedDiffLine[];
export function buildInlineReviewPrompt(comments: InlineReviewComment[], repoBranch?: string): string;
```

### C. Theme Light/Dark Toggle (`src/utils/themeStore.ts`)
```ts
export function toggleLightDarkTheme(storage?: StorageLike): ThemePalette;
```
- When current theme `isDark === false`, switches to `graphite-dusk` (Codex Slate Dark) and remembers previous light theme ID; when `isDark === true`, switches back to remembered light theme (default `slate-steel`).

## 4. Constitution Alignment
- **Visual Theme**: Strictly adheres to `#F7F8FA` / `#FFFFFF` / `#0F172A` / `#336699` (Light) and `#0F141C` / `#161D27` / `#E6EDF5` / `#5E92C6` (Dark); zero purple classes; zero native popups.
- **Session Isolation**: Review comments, terminal dock state, and execution target are strictly scoped to `{namespace}:{sessionId}` + `repoDir`.
- **Zero Rust Breaking Changes**: Reuses existing verified Rust commands (`97/97` tests stay intact).
