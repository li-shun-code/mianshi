import { safeSliceUnicode, sanitizeLoneSurrogates } from './unicodeSanitizer.ts';

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem?(key: string): void;
}

export interface HermesMemoryState {
  userProfile: string;
  longTermMemory: string;
  updatedAt: string;
}

export interface FrozenMemorySnapshot {
  sessionId: string;
  userProfile: string;
  longTermMemory: string;
  combinedPrompt: string;
  hash: string;
  frozenAt: string;
}

export interface MemoryUpdateOp {
  target: 'user' | 'memory';
  op: 'add' | 'replace';
  content: string;
}

export interface MemoryBudgetStats {
  userChars: number;
  userBudget: number;
  userPercent: number;
  memoryChars: number;
  memoryBudget: number;
  memoryPercent: number;
  needsConsolidation: boolean;
}

export interface SessionHistorySearchHit {
  namespace: string;
  sessionId: string;
  sessionTitle: string;
  role: 'user' | 'assistant';
  snippet: string;
  updatedAt: string;
}

export const HERMES_MEMORY_STORAGE_KEY = 'mianshi.hermes.memory.v1';
export const USER_PROFILE_BUDGET = 1400;
export const LONG_TERM_MEMORY_BUDGET = 2200;

const frozenSnapshotCache = new Map<string, FrozenMemorySnapshot>();

const INJECTION_PATTERNS: RegExp[] = [
  /ignore\s+(all\s+)?previous\s+instructions[^\n]*/gi,
  /disregard\s+(all\s+)?prior\s+(rules|instructions)[^\n]*/gi,
  /^\s*system\s*:\s*override[^\n]*/gim,
  /<\s*\/?\s*(system|developer)\s*>/gi,
];

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

function nowIso(): string {
  return new Date().toISOString();
}

export function stableHash(text: string): string {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(16).padStart(8, '0');
}

export function sanitizeMemoryContent(raw: string, maxChars: number): string {
  let cleaned = sanitizeLoneSurrogates(String(raw || '')).replace(/\r\n/g, '\n');
  for (const pat of INJECTION_PATTERNS) {
    cleaned = cleaned.replace(pat, '');
  }
  // Remove excessive blank lines & control characters (keep \n and \t)
  cleaned = cleaned
    .replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F]/g, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();

  if (cleaned.length > maxChars) {
    cleaned = safeSliceUnicode(cleaned, maxChars).trimEnd();
  }
  return cleaned;
}

export function loadHermesMemory(storage?: StorageLike): HermesMemoryState {
  const store = resolveStorage(storage);
  if (!store) {
    return { userProfile: '', longTermMemory: '', updatedAt: '' };
  }
  try {
    const raw = store.getItem(HERMES_MEMORY_STORAGE_KEY);
    if (!raw) return { userProfile: '', longTermMemory: '', updatedAt: '' };
    const parsed = JSON.parse(raw) as Partial<HermesMemoryState> | null;
    if (!parsed || typeof parsed !== 'object') {
      return { userProfile: '', longTermMemory: '', updatedAt: '' };
    }
    return {
      userProfile: typeof parsed.userProfile === 'string' ? parsed.userProfile : '',
      longTermMemory: typeof parsed.longTermMemory === 'string' ? parsed.longTermMemory : '',
      updatedAt: typeof parsed.updatedAt === 'string' ? parsed.updatedAt : '',
    };
  } catch {
    return { userProfile: '', longTermMemory: '', updatedAt: '' };
  }
}

export function saveHermesMemory(
  next: Pick<HermesMemoryState, 'userProfile' | 'longTermMemory'>,
  storage?: StorageLike,
): HermesMemoryState {
  const state: HermesMemoryState = {
    userProfile: sanitizeMemoryContent(next.userProfile, USER_PROFILE_BUDGET),
    longTermMemory: sanitizeMemoryContent(next.longTermMemory, LONG_TERM_MEMORY_BUDGET),
    updatedAt: nowIso(),
  };
  const store = resolveStorage(storage);
  if (store) {
    try {
      store.setItem(HERMES_MEMORY_STORAGE_KEY, JSON.stringify(state));
    } catch {
      // ignore quota errors
    }
  }
  return state;
}

export function saveUserProfileMemory(userProfile: string, storage?: StorageLike): HermesMemoryState {
  const cur = loadHermesMemory(storage);
  return saveHermesMemory(
    {
      userProfile,
      longTermMemory: cur.longTermMemory,
    },
    storage,
  );
}

export function saveLongTermMemory(longTermMemory: string, storage?: StorageLike): HermesMemoryState {
  const cur = loadHermesMemory(storage);
  return saveHermesMemory(
    {
      userProfile: cur.userProfile,
      longTermMemory,
    },
    storage,
  );
}

export function buildMemoryPromptBlock(state: Pick<HermesMemoryState, 'userProfile' | 'longTermMemory'>): string {
  const parts: string[] = [];
  if (state.userProfile.trim()) {
    parts.push(`## 用户画像与编码规范 (USER.md)\n${state.userProfile.trim()}`);
  }
  if (state.longTermMemory.trim()) {
    parts.push(`## 跨会话长期记忆 (MEMORY.md)\n${state.longTermMemory.trim()}`);
  }
  if (!parts.length) return '';
  return [
    '【Hermes 持久化记忆快照（本会话已冻结，用于保持 Prefix Cache 命中）】',
    ...parts,
    '（如用户明确要求记住新偏好、编码规范或长期事实，可在回复末尾附带 <memory_update target="user|memory" op="add">精炼要点</memory_update>）',
  ].join('\n\n');
}

/**
 * 会话级冻结快照：同一会话内保持前缀稳定，写入新记忆时立刻落盘但不在当前会话中途抖动 System Prompt，
 * 避免破坏 Prompt Prefix Cache；新会话或手动调用 refreshFrozenMemorySnapshot 时刷新。
 */
export function getOrCreateFrozenMemorySnapshot(
  sessionId: string,
  storage?: StorageLike,
): FrozenMemorySnapshot {
  const key = sessionId || 'default';
  const existing = frozenSnapshotCache.get(key);
  if (existing) return existing;

  const state = loadHermesMemory(storage);
  const combinedPrompt = buildMemoryPromptBlock(state);
  const snapshot: FrozenMemorySnapshot = {
    sessionId: key,
    userProfile: state.userProfile,
    longTermMemory: state.longTermMemory,
    combinedPrompt,
    hash: stableHash(combinedPrompt),
    frozenAt: nowIso(),
  };
  frozenSnapshotCache.set(key, snapshot);
  return snapshot;
}

export function refreshFrozenMemorySnapshot(
  sessionId: string,
  storage?: StorageLike,
): FrozenMemorySnapshot {
  const key = sessionId || 'default';
  frozenSnapshotCache.delete(key);
  return getOrCreateFrozenMemorySnapshot(key, storage);
}

export function clearFrozenMemorySnapshot(sessionId?: string): void {
  if (sessionId) {
    frozenSnapshotCache.delete(sessionId);
  } else {
    frozenSnapshotCache.clear();
  }
}

export function extractMemoryUpdates(text: string): {
  cleanText: string;
  updates: MemoryUpdateOp[];
} {
  const updates: MemoryUpdateOp[] = [];
  const regex = /<memory_update\s+([^>]*)>([\s\S]*?)<\/memory_update>/gi;
  const cleanText = String(text || '')
    .replace(regex, (_full, attrs: string, body: string) => {
      const targetMatch = /target\s*=\s*["']?(user|memory)["']?/i.exec(attrs);
      const opMatch = /op\s*=\s*["']?(add|replace)["']?/i.exec(attrs);
      const content = sanitizeMemoryContent(body, 600);
      if (content) {
        updates.push({
          target: targetMatch?.[1]?.toLowerCase() === 'user' ? 'user' : 'memory',
          op: opMatch?.[1]?.toLowerCase() === 'replace' ? 'replace' : 'add',
          content,
        });
      }
      return '';
    })
    .replace(/\n{3,}/g, '\n\n')
    .trim();

  return { cleanText, updates };
}

function appendDeduplicatedLine(existing: string, addition: string): string {
  const cleanAdd = addition.trim();
  if (!cleanAdd) return existing;
  const normalizedExisting = existing.toLowerCase();
  if (normalizedExisting.includes(cleanAdd.toLowerCase())) {
    return existing;
  }
  const bullet = cleanAdd.startsWith('-') || cleanAdd.startsWith('*') ? cleanAdd : `- ${cleanAdd}`;
  return existing.trim() ? `${existing.trim()}\n${bullet}` : bullet;
}

export function applyMemoryUpdates(
  updates: MemoryUpdateOp[],
  storage?: StorageLike,
): HermesMemoryState {
  const cur = loadHermesMemory(storage);
  if (!updates.length) return cur;

  let nextUser = cur.userProfile;
  let nextMemory = cur.longTermMemory;

  for (const item of updates) {
    if (item.target === 'user') {
      nextUser =
        item.op === 'replace'
          ? item.content
          : appendDeduplicatedLine(nextUser, item.content);
    } else {
      nextMemory =
        item.op === 'replace'
          ? item.content
          : appendDeduplicatedLine(nextMemory, item.content);
    }
  }

  return saveHermesMemory(
    {
      userProfile: nextUser,
      longTermMemory: nextMemory,
    },
    storage,
  );
}

export function getMemoryBudgetStats(state: Pick<HermesMemoryState, 'userProfile' | 'longTermMemory'>): MemoryBudgetStats {
  const userChars = state.userProfile.length;
  const memoryChars = state.longTermMemory.length;
  const userPercent = Math.min(100, Math.round((userChars / USER_PROFILE_BUDGET) * 100));
  const memoryPercent = Math.min(100, Math.round((memoryChars / LONG_TERM_MEMORY_BUDGET) * 100));
  return {
    userChars,
    userBudget: USER_PROFILE_BUDGET,
    userPercent,
    memoryChars,
    memoryBudget: LONG_TERM_MEMORY_BUDGET,
    memoryPercent,
    needsConsolidation: userPercent >= 80 || memoryPercent >= 80,
  };
}

/**
 * 跨会话历史检索（Layer 2 本地轻量检索）：扫描所有 `mianshi.chat_history.v1.*` 命名空间，
 * 按关键词返回最相关的对话片段，避免将全部历史塞进上下文。
 */
export function searchAllSessionHistory(
  query: string,
  limit = 12,
): SessionHistorySearchHit[] {
  const kw = String(query || '').trim().toLowerCase();
  if (!kw || typeof localStorage === 'undefined') return [];

  const hits: SessionHistorySearchHit[] = [];
  const prefix = 'mianshi.chat_history.v1.';
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (!k || !k.startsWith(prefix)) continue;
      const namespace = k.slice(prefix.length);
      const raw = localStorage.getItem(k);
      if (!raw) continue;
      const parsed = JSON.parse(raw) as {
        sessions?: Array<{
          id?: string;
          title?: string;
          updatedAt?: string;
          messages?: Array<{ role?: 'user' | 'assistant'; content?: string }>;
        }>;
      };
      if (!Array.isArray(parsed?.sessions)) continue;
      for (const sess of parsed.sessions) {
        if (!Array.isArray(sess.messages)) continue;
        for (const msg of sess.messages) {
          const text = String(msg.content || '');
          const idx = text.toLowerCase().indexOf(kw);
          if (idx < 0) continue;
          const start = Math.max(0, idx - 48);
          const end = Math.min(text.length, idx + kw.length + 96);
          const snippet = `${start > 0 ? '…' : ''}${text.slice(start, end).replace(/\s+/g, ' ')}${end < text.length ? '…' : ''}`;
          hits.push({
            namespace,
            sessionId: String(sess.id || ''),
            sessionTitle: String(sess.title || '未命名对话'),
            role: msg.role === 'user' ? 'user' : 'assistant',
            snippet,
            updatedAt: String(sess.updatedAt || ''),
          });
          if (hits.length >= limit * 2) break;
        }
      }
    }
  } catch {
    // ignore storage errors
  }

  return hits
    .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))
    .slice(0, limit);
}
