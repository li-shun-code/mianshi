import type { ProjectChangeBatch, ProjectWorkspaceAction } from './projectStore';
import type { SessionPlanState } from './planModeStore';
import type { SessionTokenUsage } from './tokenBudgetStore';
import type { ReplyVisualIntent } from './replyVisualPolicy.ts';

export interface ChatMessageRecord {
  role: 'user' | 'assistant';
  content: string;
  visualIntent?: ReplyVisualIntent;
  finishReason?: 'length';
  attachments?: string[];
  projectDirs?: string[];
  activities?: string[];
  updatedResumeJson?: string | null;
  applied?: boolean;
  autoApplied?: boolean;
  cancelled?: boolean;
  changeBatch?: ProjectChangeBatch;
  pendingActions?: ProjectWorkspaceAction[];
  pendingStatus?: 'pending' | 'applied' | 'dismissed';
  checkpointRef?: string;
  checkpointLabel?: string;
}

export type LockedAssistantMode = 'chat' | 'work' | 'study' | 'code';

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

export interface ChatSessionRecord {
  id: string;
  title: string;
  createdAt: string;
  updatedAt: string;
  messages: ChatMessageRecord[];
  contextSummary?: string;
  compactedCount?: number;
  lockedMode?: LockedAssistantMode;
  draftMode?: Exclude<LockedAssistantMode, 'code'>;
  activePlan?: SessionPlanState;
  tokenUsage?: SessionTokenUsage;
  pinned?: boolean;
  forkedFrom?: SessionForkOrigin;
  executionTarget?: SessionExecutionTarget;
}

export interface ChatHistoryState {
  activeSessionId: string;
  sessions: ChatSessionRecord[];
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

const DEFAULT_TITLE = '新对话';
const STORAGE_PREFIX = 'mianshi.chat_history.v1.';

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function storageKeyFor(namespaceKey: string): string {
  return `${STORAGE_PREFIX}${namespaceKey}`;
}

function nowIso(): string {
  return new Date().toISOString();
}

function makeSessionId(): string {
  return `chat_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

function cloneMessage(m: ChatMessageRecord): ChatMessageRecord {
  return {
    role: m.role === 'user' ? 'user' : 'assistant',
    content: typeof m.content === 'string' ? m.content : '',
    ...(m.role === 'user' && ['none', 'auto', 'explicit', 'source'].includes(m.visualIntent ?? '') ? { visualIntent: m.visualIntent } : {}),
    ...(Array.isArray(m.attachments) && m.attachments.length ? { attachments: [...m.attachments] } : {}),
    ...(Array.isArray(m.projectDirs) && m.projectDirs.length ? { projectDirs: [...m.projectDirs] } : {}),
    ...(Array.isArray(m.activities) && m.activities.length ? { activities: [...m.activities] } : {}),
    ...(m.updatedResumeJson !== undefined ? { updatedResumeJson: m.updatedResumeJson } : {}),
    ...(m.applied !== undefined ? { applied: Boolean(m.applied) } : {}),
    ...(m.autoApplied !== undefined ? { autoApplied: Boolean(m.autoApplied) } : {}),
    ...(m.cancelled !== undefined ? { cancelled: Boolean(m.cancelled) } : {}),
    ...(m.role === 'assistant' && m.finishReason === 'length' ? { finishReason: 'length' } : {}),
    ...(m.changeBatch ? { changeBatch: m.changeBatch } : {}),
    ...(Array.isArray(m.pendingActions) && m.pendingActions.length ? { pendingActions: m.pendingActions } : {}),
    ...(m.pendingStatus ? { pendingStatus: m.pendingStatus } : {}),
    ...(typeof m.checkpointRef === 'string' && m.checkpointRef.trim() ? { checkpointRef: m.checkpointRef.trim() } : {}),
    ...(typeof m.checkpointLabel === 'string' && m.checkpointLabel.trim() ? { checkpointLabel: m.checkpointLabel.trim() } : {}),
  };
}

function makeFreshSession(greeting: ChatMessageRecord): ChatSessionRecord {
  const ts = nowIso();
  return {
    id: makeSessionId(),
    title: DEFAULT_TITLE,
    createdAt: ts,
    updatedAt: ts,
    messages: [cloneMessage(greeting)],
  };
}

function sortSessionsDesc(sessions: ChatSessionRecord[]): ChatSessionRecord[] {
  return [...sessions].sort((a, b) => {
    const pinDiff = (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0);
    if (pinDiff !== 0) return pinDiff;
    return (b.updatedAt || '').localeCompare(a.updatedAt || '');
  });
}

export function deriveSessionTitle(messages: ChatMessageRecord[], currentTitle: string): string {
  const trimmed = (currentTitle || '').trim();
  if (trimmed && trimmed !== DEFAULT_TITLE) return trimmed;
  const firstUser = messages.find((m) => m.role === 'user' && m.content.trim().length > 0);
  if (!firstUser) return DEFAULT_TITLE;
  const clean = firstUser.content.replace(/\s+/g, ' ').trim();
  if (clean.length <= 20) return clean;
  return `${clean.slice(0, 20)}…`;
}

export function saveChatSessions(
  namespaceKey: string,
  state: ChatHistoryState,
  storage?: StorageLike,
): boolean {
  const store = resolveStorage(storage);
  if (!store) return false;
  try {
    store.setItem(storageKeyFor(namespaceKey), JSON.stringify(state));
    return true;
  } catch {
    return false;
  }
}

export function loadChatSessions(
  namespaceKey: string,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): ChatHistoryState {
  const store = resolveStorage(storage);
  if (store) {
    try {
      const raw = store.getItem(storageKeyFor(namespaceKey));
      if (raw) {
        const parsed = JSON.parse(raw) as Partial<ChatHistoryState> | null;
        if (parsed && Array.isArray(parsed.sessions) && parsed.sessions.length > 0) {
          const sanitized: ChatSessionRecord[] = parsed.sessions
            .filter((s) => s && typeof s.id === 'string' && Array.isArray(s.messages))
            .map((s) => ({
              id: s.id,
              title: typeof s.title === 'string' && s.title.trim() ? s.title.trim() : DEFAULT_TITLE,
              createdAt: typeof s.createdAt === 'string' ? s.createdAt : nowIso(),
              updatedAt: typeof s.updatedAt === 'string' ? s.updatedAt : nowIso(),
              messages: s.messages.length ? s.messages.map(cloneMessage) : [cloneMessage(greeting)],
              ...(typeof s.contextSummary === 'string' && s.contextSummary ? { contextSummary: s.contextSummary } : {}),
              ...(typeof s.compactedCount === 'number' && s.compactedCount > 0 ? { compactedCount: s.compactedCount } : {}),
              ...(s.lockedMode === 'chat' || s.lockedMode === 'work' || s.lockedMode === 'study' || s.lockedMode === 'code'
                ? { lockedMode: s.lockedMode }
                : {}),
              ...(!s.lockedMode && (s.draftMode === 'chat' || s.draftMode === 'work' || s.draftMode === 'study')
                ? { draftMode: s.draftMode }
                : {}),
              ...(s.activePlan && typeof s.activePlan === 'object' && Array.isArray(s.activePlan.steps)
                ? { activePlan: s.activePlan }
                : {}),
              ...(s.tokenUsage && typeof s.tokenUsage === 'object' && typeof s.tokenUsage.totalTokens === 'number'
                ? { tokenUsage: s.tokenUsage }
                : {}),
              ...(s.pinned ? { pinned: true } : {}),
              ...(s.forkedFrom && typeof s.forkedFrom === 'object' && typeof s.forkedFrom.sessionId === 'string'
                ? {
                    forkedFrom: {
                      sessionId: s.forkedFrom.sessionId,
                      messageIndex: Number(s.forkedFrom.messageIndex) || 0,
                      ...(typeof s.forkedFrom.title === 'string' ? { title: s.forkedFrom.title } : {}),
                    },
                  }
                : {}),
              ...(s.executionTarget && (s.executionTarget.mode === 'local' || s.executionTarget.mode === 'worktree')
                ? {
                    executionTarget: {
                      mode: s.executionTarget.mode,
                      ...(typeof s.executionTarget.worktreePath === 'string' && s.executionTarget.worktreePath
                        ? { worktreePath: s.executionTarget.worktreePath }
                        : {}),
                      ...(typeof s.executionTarget.branch === 'string' && s.executionTarget.branch
                        ? { branch: s.executionTarget.branch }
                        : {}),
                    },
                  }
                : {}),
            }));
          if (sanitized.length > 0) {
            const sorted = sortSessionsDesc(sanitized);
            const activeId =
              typeof parsed.activeSessionId === 'string' && sorted.some((s) => s.id === parsed.activeSessionId)
                ? parsed.activeSessionId
                : sorted[0].id;
            return { activeSessionId: activeId, sessions: sorted };
          }
        }
      }
    } catch {
      // Fall back to fresh default session when storage contains corrupt JSON
    }
  }

  const fresh = makeFreshSession(greeting);
  const initialState: ChatHistoryState = {
    activeSessionId: fresh.id,
    sessions: [fresh],
  };
  saveChatSessions(namespaceKey, initialState, storage);
  return initialState;
}

export function createChatSession(
  namespaceKey: string,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const fresh = makeFreshSession(greeting);
  const next: ChatHistoryState = {
    activeSessionId: fresh.id,
    sessions: [fresh, ...current.sessions],
  };
  saveChatSessions(namespaceKey, next, storage);
  return next;
}

export function setActiveChatSession(
  namespaceKey: string,
  sessionId: string,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const exists = current.sessions.some((s) => s.id === sessionId);
  const next: ChatHistoryState = {
    activeSessionId: exists ? sessionId : current.activeSessionId,
    sessions: current.sessions,
  };
  saveChatSessions(namespaceKey, next, storage);
  return next;
}

export function lockSessionMode(
  namespaceKey: string,
  sessionId: string,
  mode: LockedAssistantMode,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
  messages?: ChatMessageRecord[],
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const session = current.sessions.find((s) => s.id === sessionId);
  if (!session) {
    if (messages) throw new Error('会话已不存在，请新建对话');
    return current;
  }
  // A stale, still-open draft must not overwrite a turn accepted in another window.
  if (messages && session.lockedMode) throw new Error('会话已开始，请重新打开对话');
  session.lockedMode ??= mode;
  delete session.draftMode;
  if (messages) {
    session.messages = messages.length ? messages.map(cloneMessage) : [cloneMessage(greeting)];
    session.title = deriveSessionTitle(session.messages, session.title);
    session.updatedAt = nowIso();
    current.sessions = sortSessionsDesc(current.sessions);
    current.activeSessionId = sessionId;
  }
  if (!saveChatSessions(namespaceKey, current, storage) && messages) {
    throw new Error('无法保存会话，请检查本地存储空间');
  }
  return current;
}

export function updateSessionCompaction(
  namespaceKey: string,
  sessionId: string,
  contextSummary: string,
  compactedCount: number,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const next: ChatHistoryState = {
    activeSessionId: current.activeSessionId,
    sessions: current.sessions.map((s) =>
      s.id === sessionId
        ? {
            ...s,
            contextSummary,
            compactedCount: Math.max(0, compactedCount),
            updatedAt: nowIso(),
          }
        : s,
    ),
  };
  saveChatSessions(namespaceKey, next, storage);
  return next;
}

export function upsertSessionMessages(
  namespaceKey: string,
  sessionId: string,
  messages: ChatMessageRecord[],
  greeting: ChatMessageRecord,
  storage?: StorageLike,
  options: { keepActiveSession?: boolean } = {},
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const ts = nowIso();
  const cloned = messages.length ? messages.map(cloneMessage) : [cloneMessage(greeting)];
  const exists = current.sessions.some((s) => s.id === sessionId);

  const updatedSessions = exists
    ? current.sessions.map((s) =>
        s.id === sessionId
          ? {
              ...s,
              title: deriveSessionTitle(cloned, s.title),
              updatedAt: ts,
              messages: cloned,
            }
          : s,
      )
    : [
        {
          id: sessionId || makeSessionId(),
          title: deriveSessionTitle(cloned, DEFAULT_TITLE),
          createdAt: ts,
          updatedAt: ts,
          messages: cloned,
        },
        ...current.sessions,
      ];

  const sorted = sortSessionsDesc(updatedSessions);
  const preferredId = options.keepActiveSession ? current.activeSessionId : sessionId;
  const activeId = sorted.some((s) => s.id === preferredId) ? preferredId : sorted[0].id;
  const next: ChatHistoryState = {
    activeSessionId: activeId,
    sessions: sorted,
  };
  saveChatSessions(namespaceKey, next, storage);
  return next;
}

export function renameChatSession(
  namespaceKey: string,
  sessionId: string,
  newTitle: string,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const cleaned = (newTitle || '').trim();
  if (!cleaned) return current;
  const next: ChatHistoryState = {
    ...current,
    sessions: current.sessions.map((s) => (s.id === sessionId ? { ...s, title: cleaned } : s)),
  };
  saveChatSessions(namespaceKey, next, storage);
  return next;
}

export function deleteChatSession(
  namespaceKey: string,
  sessionId: string,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const remaining = current.sessions.filter((s) => s.id !== sessionId);
  if (remaining.length === 0) {
    const fresh = makeFreshSession(greeting);
    const next: ChatHistoryState = {
      activeSessionId: fresh.id,
      sessions: [fresh],
    };
    saveChatSessions(namespaceKey, next, storage);
    return next;
  }
  const sorted = sortSessionsDesc(remaining);
  const activeId =
    current.activeSessionId === sessionId || !sorted.some((s) => s.id === current.activeSessionId)
      ? sorted[0].id
      : current.activeSessionId;
  const next: ChatHistoryState = {
    activeSessionId: activeId,
    sessions: sorted,
  };
  saveChatSessions(namespaceKey, next, storage);
  return next;
}

export function togglePinChatSession(
  namespaceKey: string,
  sessionId: string,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const updated = current.sessions.map((s) => {
    if (s.id !== sessionId) return s;
    const nextPinned = !s.pinned;
    if (nextPinned) return { ...s, pinned: true };
    const copy = { ...s };
    delete copy.pinned;
    return copy;
  });
  const next: ChatHistoryState = {
    activeSessionId: current.activeSessionId,
    sessions: sortSessionsDesc(updated),
  };
  saveChatSessions(namespaceKey, next, storage);
  return next;
}

export function forkChatSession(
  namespaceKey: string,
  sessionId: string,
  upToMessageIndex: number | undefined,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): { state: ChatHistoryState; forkedSessionId: string | null } {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const source = current.sessions.find((s) => s.id === sessionId);
  if (!source) return { state: current, forkedSessionId: null };

  const maxIdx = Math.max(0, source.messages.length - 1);
  const endIdx = typeof upToMessageIndex === 'number' && Number.isFinite(upToMessageIndex)
    ? Math.max(0, Math.min(maxIdx, Math.floor(upToMessageIndex)))
    : maxIdx;
  const clonedMsgs = source.messages.slice(0, endIdx + 1).map(cloneMessage);
  const ts = nowIso();
  const forkedId = makeSessionId();
  const baseTitle = source.title && source.title !== DEFAULT_TITLE ? source.title : DEFAULT_TITLE;
  const forkedSession: ChatSessionRecord = {
    id: forkedId,
    title: `${baseTitle} · 分叉`,
    createdAt: ts,
    updatedAt: ts,
    messages: clonedMsgs.length ? clonedMsgs : [cloneMessage(greeting)],
    ...(source.lockedMode ? { lockedMode: source.lockedMode } : {}),
    ...(source.executionTarget ? { executionTarget: { ...source.executionTarget } } : {}),
    forkedFrom: {
      sessionId: source.id,
      messageIndex: endIdx,
      title: source.title,
    },
  };
  const next: ChatHistoryState = {
    activeSessionId: forkedId,
    sessions: sortSessionsDesc([forkedSession, ...current.sessions]),
  };
  saveChatSessions(namespaceKey, next, storage);
  return { state: next, forkedSessionId: forkedId };
}

export function setSessionExecutionTarget(
  namespaceKey: string,
  sessionId: string,
  target: SessionExecutionTarget | undefined,
  greeting: ChatMessageRecord,
  storage?: StorageLike,
): ChatHistoryState {
  const current = loadChatSessions(namespaceKey, greeting, storage);
  const updated = current.sessions.map((s) => {
    if (s.id !== sessionId) return s;
    if (!target) {
      const copy = { ...s };
      delete copy.executionTarget;
      return copy;
    }
    return {
      ...s,
      executionTarget: {
        mode: target.mode,
        ...(target.worktreePath ? { worktreePath: target.worktreePath } : {}),
        ...(target.branch ? { branch: target.branch } : {}),
      },
    };
  });
  const next: ChatHistoryState = {
    activeSessionId: current.activeSessionId,
    sessions: updated,
  };
  saveChatSessions(namespaceKey, next, storage);
  return next;
}
