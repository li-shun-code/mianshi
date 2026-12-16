export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export type ApprovalStatus = 'pending' | 'approved' | 'rejected';

export interface RemoteApprovalItem {
  id: string;
  title: string;
  summary: string;
  actionType: 'workspace_write' | 'git_commit' | 'ssh_deploy' | 'mcp_tool' | 'browser_test' | 'other';
  status: ApprovalStatus;
  createdAt: string;
  resolvedAt?: string;
  resolvedBy?: string;
  payload?: Record<string, unknown>;
  executed?: boolean;
  executedAt?: string;
  executionResult?: string;
}

export const REMOTE_APPROVALS_STORAGE_KEY = 'mianshi.remote.approvals.v1';

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function loadRemoteApprovals(storage?: StorageLike): RemoteApprovalItem[] {
  const store = resolveStorage(storage);
  if (!store) return [];
  try {
    const raw = store.getItem(REMOTE_APPROVALS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (item): item is RemoteApprovalItem =>
        Boolean(item && typeof item === 'object' && typeof (item as Record<string, unknown>).id === 'string'),
    );
  } catch {
    return [];
  }
}

export function saveRemoteApprovals(
  items: RemoteApprovalItem[],
  storage?: StorageLike,
): RemoteApprovalItem[] {
  const store = resolveStorage(storage);
  const trimmed = items.slice(0, 50);
  if (store) {
    try {
      store.setItem(REMOTE_APPROVALS_STORAGE_KEY, JSON.stringify(trimmed));
    } catch {
      // ignore
    }
  }
  return trimmed;
}

export function createApprovalRequest(
  input: {
    title: string;
    summary: string;
    actionType?: RemoteApprovalItem['actionType'];
    payload?: Record<string, unknown>;
  },
  storage?: StorageLike,
): RemoteApprovalItem {
  const item: RemoteApprovalItem = {
    id: `apr_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
    title: input.title.trim() || '待确认操作',
    summary: input.summary.trim(),
    actionType: input.actionType || 'other',
    status: 'pending',
    createdAt: new Date().toISOString(),
    ...(input.payload ? { payload: input.payload } : {}),
  };
  const current = loadRemoteApprovals(storage);
  saveRemoteApprovals([item, ...current], storage);
  return item;
}

export function resolveApprovalRequest(
  id: string,
  decision: 'approved' | 'rejected',
  resolvedBy = 'web-mobile',
  storage?: StorageLike,
): RemoteApprovalItem[] {
  const current = loadRemoteApprovals(storage);
  const next = current.map((item) =>
    item.id === id
      ? {
          ...item,
          status: decision,
          resolvedAt: new Date().toISOString(),
          resolvedBy,
        }
      : item,
  );
  return saveRemoteApprovals(next, storage);
}

export function markApprovalExecuted(
  id: string,
  executionResult?: string,
  storage?: StorageLike,
): RemoteApprovalItem[] {
  const current = loadRemoteApprovals(storage);
  const next = current.map((item) =>
    item.id === id
      ? {
          ...item,
          executed: true,
          executedAt: new Date().toISOString(),
          ...(executionResult !== undefined ? { executionResult } : {}),
        }
      : item,
  );
  return saveRemoteApprovals(next, storage);
}

export function listPendingApprovals(storage?: StorageLike): RemoteApprovalItem[] {
  return loadRemoteApprovals(storage).filter((item) => item.status === 'pending');
}

export function listApprovedUnexecutedApprovals(storage?: StorageLike): RemoteApprovalItem[] {
  return loadRemoteApprovals(storage).filter(
    (item) => item.status === 'approved' && !item.executed,
  );
}
