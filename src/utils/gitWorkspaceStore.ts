export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export interface GitCheckpointRecord {
  id: string;
  repoRoot: string;
  label: string;
  refName: string;
  commitHash: string;
  branch: string;
  fileCount: number;
  createdAt: string;
}

export interface ParsedDiffLine {
  type: 'meta' | 'hunk' | 'add' | 'del' | 'context';
  content: string;
  oldLine?: number;
  newLine?: number;
}

export const GIT_CHECKPOINTS_STORAGE_KEY = 'mianshi.git.checkpoints.v1';

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function validateBranchName(raw: string): { valid: boolean; reason?: string; normalized: string } {
  const normalized = String(raw || '').trim();
  if (!normalized) {
    return { valid: false, reason: '分支名不能为空', normalized };
  }
  if (
    normalized.startsWith('-') ||
    normalized.startsWith('.') ||
    normalized.endsWith('.') ||
    normalized.includes('..') ||
    normalized.includes('@{') ||
    /[\s~^:?*[\\\0]/.test(normalized)
  ) {
    return { valid: false, reason: '分支名不能包含空格、.. 或非法符号', normalized };
  }
  return { valid: true, normalized };
}

export function parseUnifiedDiff(diffText: string): ParsedDiffLine[] {
  const raw = String(diffText || '');
  if (!raw.trim()) return [];
  const lines = raw.replace(/\r\n/g, '\n').split('\n');
  const parsed: ParsedDiffLine[] = [];
  let oldCursor = 0;
  let newCursor = 0;

  for (const line of lines) {
    if (
      line.startsWith('diff --git ') ||
      line.startsWith('index ') ||
      line.startsWith('--- ') ||
      line.startsWith('+++ ') ||
      line.startsWith('new file mode') ||
      line.startsWith('deleted file mode')
    ) {
      parsed.push({ type: 'meta', content: line });
    } else if (line.startsWith('@@ ')) {
      const m = /@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(line);
      if (m) {
        oldCursor = Number(m[1]);
        newCursor = Number(m[2]);
      }
      parsed.push({ type: 'hunk', content: line });
    } else if (line.startsWith('+')) {
      parsed.push({ type: 'add', content: line, newLine: newCursor });
      newCursor += 1;
    } else if (line.startsWith('-')) {
      parsed.push({ type: 'del', content: line, oldLine: oldCursor });
      oldCursor += 1;
    } else {
      parsed.push({
        type: 'context',
        content: line,
        oldLine: oldCursor > 0 ? oldCursor : undefined,
        newLine: newCursor > 0 ? newCursor : undefined,
      });
      if (oldCursor > 0) oldCursor += 1;
      if (newCursor > 0) newCursor += 1;
    }
  }
  return parsed;
}

export function loadGitCheckpoints(repoRoot?: string, storage?: StorageLike): GitCheckpointRecord[] {
  const store = resolveStorage(storage);
  if (!store) return [];
  try {
    const raw = store.getItem(GIT_CHECKPOINTS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const all = parsed.filter(
      (item): item is GitCheckpointRecord =>
        Boolean(item && typeof item === 'object' && typeof (item as Record<string, unknown>).refName === 'string'),
    );
    if (!repoRoot) return all;
    const norm = repoRoot.trim().replace(/\\/g, '/').toLowerCase();
    return all.filter((c) => (c.repoRoot || '').trim().replace(/\\/g, '/').toLowerCase() === norm);
  } catch {
    return [];
  }
}

export function saveGitCheckpoint(
  record: GitCheckpointRecord,
  storage?: StorageLike,
): GitCheckpointRecord[] {
  const store = resolveStorage(storage);
  const current = loadGitCheckpoints(undefined, storage);
  const next = [record, ...current.filter((c) => c.id !== record.id)].slice(0, 60);
  if (store) {
    try {
      store.setItem(GIT_CHECKPOINTS_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore quota
    }
  }
  return loadGitCheckpoints(record.repoRoot, storage);
}

export function deleteGitCheckpoint(
  id: string,
  repoRoot?: string,
  storage?: StorageLike,
): GitCheckpointRecord[] {
  const store = resolveStorage(storage);
  const next = loadGitCheckpoints(undefined, storage).filter((c) => c.id !== id);
  if (store) {
    try {
      store.setItem(GIT_CHECKPOINTS_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore
    }
  }
  return loadGitCheckpoints(repoRoot, storage);
}
