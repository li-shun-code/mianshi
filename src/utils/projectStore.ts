import type { ResumeContent } from './resumeTemplates';

export interface ProjectDocSnapshot {
  id: string;
  content: string;
  reason: string;
  createdAt: string;
}

export interface ProjectDocRecord {
  id: string;
  title: string;
  /** 空字符串 '' 表示顶层文档；非空字符串表示目录路径（支持多级嵌套如 '核心架构/订单域'） */
  group: string;
  content: string;
  updatedAt: string;
  /** 历史版本快照（倒序，最多保留 10 份） */
  snapshots?: ProjectDocSnapshot[];
}

export type LearningNodeStatus = 'pending' | 'in_progress' | 'mastered';

export interface LearningOutlineNode {
  id: string;
  title: string;
  goal: string;
  status: LearningNodeStatus;
  summary?: string;
  updatedAt: string;
}

export interface LearningSummaryRecord {
  id: string;
  title: string;
  takeaways: string;
  openQuestions?: string;
  createdAt: string;
}

export interface ProjectLearningState {
  outline: LearningOutlineNode[];
  summaries: LearningSummaryRecord[];
  currentTopic?: string;
  updatedAt: string;
}

export interface ProjectRecord {
  id: string;
  name: string;
  role: string;
  period: string;
  techStack: string;
  projectDir: string;
  description: string;
  highlights: string[];
  /** 兼容旧版单文档字段，与顶层「项目总览」正文保持同步 */
  businessNotes: string;
  /** 显式目录列表（支持多级嵌套路径与空目录，例如 ['核心架构', '核心架构/订单域']） */
  directories?: string[];
  docs: ProjectDocRecord[];
  activeDocId: string;
  linkedResumeIds: number[];
  learningState?: ProjectLearningState;
  postEditHookEnabled?: boolean;
  postEditHookCommand?: string;
  createdAt: string;
  updatedAt: string;
}

export interface ProjectInput {
  name: string;
  role?: string;
  period?: string;
  techStack?: string;
  projectDir?: string;
  description?: string;
  highlights?: string[];
  businessNotes?: string;
  directories?: string[];
  docs?: ProjectDocRecord[];
  activeDocId?: string;
  linkedResumeIds?: number[];
  learningState?: ProjectLearningState;
  postEditHookEnabled?: boolean;
  postEditHookCommand?: string;
}

export type ProjectWorkspaceAction =
  | { type: 'create_dir'; path: string }
  | { type: 'create_doc'; path?: string; directory?: string; title?: string; content: string }
  | { type: 'update_doc'; path?: string; directory?: string; title?: string; content: string }
  | { type: 'append_doc'; path?: string; directory?: string; title?: string; content: string }
  | { type: 'move_doc'; fromPath: string; toPath?: string; toDirectory?: string; toTitle?: string }
  | { type: 'rename_dir'; fromPath: string; toPath: string }
  | { type: 'delete_doc'; path: string; directory?: string; title?: string };

export interface ProjectChangeItem {
  kind: 'create_dir' | 'create_doc' | 'update_doc' | 'append_doc' | 'move_doc' | 'rename_dir' | 'delete_doc';
  label: string;
  path: string;
  docId?: string;
}

export interface ProjectChangeBatch {
  id: string;
  createdAt: string;
  reverted?: boolean;
  items: ProjectChangeItem[];
  beforeDocs: ProjectDocRecord[];
  beforeDirectories: string[];
  beforeActiveDocId: string;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export const PROJECTS_STORAGE_KEY = 'mianshi.projects.v1';
export const DEFAULT_OVERVIEW_DOC_TITLE = '项目总览';
const MAX_DOC_SNAPSHOTS = 10;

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

function makeProjectId(): string {
  return `proj_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

function makeDocId(): string {
  return `doc_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

function makeSnapshotId(): string {
  return `snap_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
}

function makeBatchId(): string {
  return `batch_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
}

export function normalizeDirectoryPath(raw: string): string {
  return String(raw || '')
    .replace(/\\/g, '/')
    .split('/')
    .map((s) => s.trim())
    .filter((s) => s && s !== '.' && s !== '..')
    .join('/');
}

export function expandDirectoryAncestors(dirPath: string): string[] {
  const norm = normalizeDirectoryPath(dirPath);
  if (!norm) return [];
  const segs = norm.split('/');
  const out: string[] = [];
  for (let i = 0; i < segs.length; i++) {
    out.push(segs.slice(0, i + 1).join('/'));
  }
  return out;
}

function normalizeDirectories(rawDirs: unknown, docs: ProjectDocRecord[]): string[] {
  const set = new Set<string>();
  if (Array.isArray(rawDirs)) {
    for (const item of rawDirs) {
      for (const anc of expandDirectoryAncestors(String(item || ''))) {
        set.add(anc);
      }
    }
  }
  for (const doc of docs) {
    for (const anc of expandDirectoryAncestors(doc.group || '')) {
      set.add(anc);
    }
  }
  return Array.from(set);
}

export function splitDocPath(
  pathOrTitle: string,
  explicitDir?: string,
  explicitTitle?: string,
): { directory: string; title: string } {
  if (explicitTitle && explicitTitle.trim()) {
    return {
      directory: normalizeDirectoryPath(explicitDir || ''),
      title: explicitTitle.trim().replace(/\.md$/i, ''),
    };
  }
  const cleaned = String(pathOrTitle || '').replace(/\\/g, '/').trim();
  if (!cleaned) {
    return { directory: normalizeDirectoryPath(explicitDir || ''), title: '未命名文档' };
  }
  const parts = cleaned.split('/').map((s) => s.trim()).filter(Boolean);
  const rawTitle = (parts.pop() || '未命名文档').replace(/\.md$/i, '').trim() || '未命名文档';
  const dirFromPath = normalizeDirectoryPath(parts.join('/'));
  const dir = dirFromPath || normalizeDirectoryPath(explicitDir || '');
  return { directory: dir, title: rawTitle };
}

export function formatDocFullPath(doc: Pick<ProjectDocRecord, 'group' | 'title'>): string {
  const dir = normalizeDirectoryPath(doc.group || '');
  return dir ? `${dir}/${doc.title}` : doc.title;
}

function normalizeHighlights(list?: string[]): string[] {
  if (!Array.isArray(list)) return [];
  return list.map((x) => String(x || '').trim()).filter(Boolean);
}

function normalizeLinkedIds(list?: number[]): number[] {
  if (!Array.isArray(list)) return [];
  const seen = new Set<number>();
  const out: number[] = [];
  for (const id of list) {
    const n = Number(id);
    if (Number.isFinite(n) && n > 0 && !seen.has(n)) {
      seen.add(n);
      out.push(n);
    }
  }
  return out;
}

function normalizeSnapshots(raw: unknown): ProjectDocSnapshot[] {
  if (!Array.isArray(raw)) return [];
  const out: ProjectDocSnapshot[] = [];
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue;
    const obj = item as Record<string, unknown>;
    out.push({
      id: typeof obj.id === 'string' && obj.id ? obj.id : makeSnapshotId(),
      content: typeof obj.content === 'string' ? obj.content : '',
      reason: typeof obj.reason === 'string' && obj.reason ? obj.reason : '历史版本',
      createdAt: typeof obj.createdAt === 'string' && obj.createdAt ? obj.createdAt : nowIso(),
    });
  }
  return out.slice(0, MAX_DOC_SNAPSHOTS);
}

function makeDefaultOverviewDoc(content = '', ts = nowIso()): ProjectDocRecord {
  return {
    id: makeDocId(),
    title: DEFAULT_OVERVIEW_DOC_TITLE,
    group: '',
    content: String(content || ''),
    updatedAt: ts,
    snapshots: [],
  };
}

function normalizeDocs(
  rawDocs: unknown,
  legacyBusinessNotes: string,
  fallbackTs: string,
): ProjectDocRecord[] {
  if (Array.isArray(rawDocs) && rawDocs.length > 0) {
    const cleaned: ProjectDocRecord[] = [];
    for (const item of rawDocs) {
      if (!item || typeof item !== 'object') continue;
      const obj = item as Record<string, unknown>;
      const id = typeof obj.id === 'string' && obj.id.trim() ? obj.id.trim() : makeDocId();
      const title = typeof obj.title === 'string' && obj.title.trim() ? obj.title.trim() : '未命名文档';
      const group = typeof obj.group === 'string' ? normalizeDirectoryPath(obj.group) : '';
      const content = typeof obj.content === 'string' ? obj.content : '';
      const updatedAt = typeof obj.updatedAt === 'string' && obj.updatedAt ? obj.updatedAt : fallbackTs;
      const snapshots = normalizeSnapshots(obj.snapshots);
      cleaned.push({ id, title, group, content, updatedAt, snapshots });
    }
    if (cleaned.length > 0) return cleaned;
  }
  return [makeDefaultOverviewDoc(legacyBusinessNotes, fallbackTs)];
}

function syncBusinessNotesFromDocs(docs: ProjectDocRecord[]): string {
  const overview = docs.find((d) => !d.group && d.title === DEFAULT_OVERVIEW_DOC_TITLE) || docs[0];
  return overview ? overview.content : '';
}

function resolveActiveDocId(docs: ProjectDocRecord[], candidate?: unknown): string {
  if (typeof candidate === 'string' && docs.some((d) => d.id === candidate)) {
    return candidate;
  }
  return docs[0]?.id || '';
}

function pushSnapshot(
  existingSnapshots: ProjectDocSnapshot[] | undefined,
  previousContent: string,
  reason: string,
  ts: string,
): ProjectDocSnapshot[] {
  const list = Array.isArray(existingSnapshots) ? [...existingSnapshots] : [];
  const snap: ProjectDocSnapshot = {
    id: makeSnapshotId(),
    content: previousContent,
    reason: reason.trim() || '修改前自动备份',
    createdAt: ts,
  };
  return [snap, ...list].slice(0, MAX_DOC_SNAPSHOTS);
}

export function loadProjects(storage?: StorageLike): ProjectRecord[] {
  const store = resolveStorage(storage);
  if (!store) return [];
  try {
    const raw = store.getItem(PROJECTS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((p) => p && typeof p.id === 'string')
      .map((p) => {
        const updatedAt = typeof p.updatedAt === 'string' ? p.updatedAt : nowIso();
        const legacyNotes = String(p.businessNotes || '');
        const docs = normalizeDocs(p.docs, legacyNotes, updatedAt);
        const directories = normalizeDirectories(p.directories, docs);
        const activeDocId = resolveActiveDocId(docs, p.activeDocId);
        return {
          id: String(p.id),
          name: String(p.name || '未命名项目'),
          role: String(p.role || ''),
          period: String(p.period || ''),
          techStack: String(p.techStack || ''),
          projectDir: String(p.projectDir || ''),
          description: String(p.description || ''),
          highlights: normalizeHighlights(p.highlights),
          businessNotes: syncBusinessNotesFromDocs(docs),
          directories,
          docs,
          activeDocId,
          linkedResumeIds: normalizeLinkedIds(p.linkedResumeIds),
          learningState: normalizeLearningState(p.learningState, updatedAt),
          postEditHookEnabled: Boolean(p.postEditHookEnabled),
          postEditHookCommand: typeof p.postEditHookCommand === 'string' ? p.postEditHookCommand.trim() : '',
          createdAt: typeof p.createdAt === 'string' ? p.createdAt : updatedAt,
          updatedAt,
        };
      })
      .sort((a, b) => (b.updatedAt || '').localeCompare(a.updatedAt || ''));
  } catch {
    return [];
  }
}

export function saveProjects(projects: ProjectRecord[], storage?: StorageLike): boolean {
  const store = resolveStorage(storage);
  if (!store) return false;
  try {
    store.setItem(PROJECTS_STORAGE_KEY, JSON.stringify(projects));
    return true;
  } catch {
    return false;
  }
}

export function createProject(input: ProjectInput, storage?: StorageLike): ProjectRecord {
  const projects = loadProjects(storage);
  const ts = nowIso();
  const initialNotes = (input.businessNotes || '').trim();
  const docs = normalizeDocs(input.docs, initialNotes, ts);
  const directories = normalizeDirectories(input.directories, docs);
  const activeDocId = resolveActiveDocId(docs, input.activeDocId);
  const record: ProjectRecord = {
    id: makeProjectId(),
    name: (input.name || '').trim() || '未命名项目',
    role: (input.role || '').trim(),
    period: (input.period || '').trim(),
    techStack: (input.techStack || '').trim(),
    projectDir: (input.projectDir || '').trim(),
    description: (input.description || '').trim(),
    highlights: normalizeHighlights(input.highlights),
    businessNotes: syncBusinessNotesFromDocs(docs),
    directories,
    docs,
    activeDocId,
    linkedResumeIds: normalizeLinkedIds(input.linkedResumeIds),
    learningState: normalizeLearningState(input.learningState, ts),
    postEditHookEnabled: Boolean(input.postEditHookEnabled),
    postEditHookCommand: (input.postEditHookCommand || '').trim(),
    createdAt: ts,
    updatedAt: ts,
  };
  saveProjects([record, ...projects], storage);
  return record;
}

export function updateProject(
  projectId: string,
  patch: Partial<ProjectInput>,
  storage?: StorageLike,
): ProjectRecord | null {
  const projects = loadProjects(storage);
  let updated: ProjectRecord | null = null;
  const ts = nowIso();
  const next = projects.map((p) => {
    if (p.id !== projectId) return p;
    let nextDocs = p.docs;
    if (patch.docs !== undefined) {
      nextDocs = normalizeDocs(patch.docs, p.businessNotes, ts);
    } else if (patch.businessNotes !== undefined) {
      const targetId =
        p.docs.find((d) => !d.group && d.title === DEFAULT_OVERVIEW_DOC_TITLE)?.id || p.docs[0]?.id;
      nextDocs = p.docs.map((d) =>
        d.id === targetId ? { ...d, content: patch.businessNotes as string, updatedAt: ts } : d,
      );
    }
    const nextActiveDocId = resolveActiveDocId(
      nextDocs,
      patch.activeDocId !== undefined ? patch.activeDocId : p.activeDocId,
    );
    const nextDirectories = normalizeDirectories(
      patch.directories !== undefined ? patch.directories : p.directories,
      nextDocs,
    );
    updated = {
      ...p,
      ...(patch.name !== undefined ? { name: patch.name.trim() || p.name } : {}),
      ...(patch.role !== undefined ? { role: patch.role.trim() } : {}),
      ...(patch.period !== undefined ? { period: patch.period.trim() } : {}),
      ...(patch.techStack !== undefined ? { techStack: patch.techStack.trim() } : {}),
      ...(patch.projectDir !== undefined ? { projectDir: patch.projectDir.trim() } : {}),
      ...(patch.description !== undefined ? { description: patch.description.trim() } : {}),
      ...(patch.highlights !== undefined ? { highlights: normalizeHighlights(patch.highlights) } : {}),
      directories: nextDirectories,
      docs: nextDocs,
      activeDocId: nextActiveDocId,
      businessNotes: syncBusinessNotesFromDocs(nextDocs),
      ...(patch.linkedResumeIds !== undefined ? { linkedResumeIds: normalizeLinkedIds(patch.linkedResumeIds) } : {}),
      ...(patch.learningState !== undefined ? { learningState: normalizeLearningState(patch.learningState, ts) } : {}),
      ...(patch.postEditHookEnabled !== undefined ? { postEditHookEnabled: Boolean(patch.postEditHookEnabled) } : {}),
      ...(patch.postEditHookCommand !== undefined ? { postEditHookCommand: patch.postEditHookCommand.trim() } : {}),
      updatedAt: ts,
    };
    return updated;
  });
  if (updated) {
    saveProjects(next, storage);
  }
  return updated;
}

export function deleteProject(projectId: string, storage?: StorageLike): ProjectRecord[] {
  const remaining = loadProjects(storage).filter((p) => p.id !== projectId);
  saveProjects(remaining, storage);
  return remaining;
}

export function createProjectDoc(
  projectId: string,
  title: string,
  content = '',
  group = '',
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const ts = nowIso();
  const cleanTitle = (title || '').trim() || '未命名文档';
  const cleanGroup = (group || '').trim();
  const doc: ProjectDocRecord = {
    id: makeDocId(),
    title: cleanTitle,
    group: cleanGroup,
    content: String(content || ''),
    updatedAt: ts,
    snapshots: [],
  };
  return updateProject(
    projectId,
    {
      docs: [...existing.docs, doc],
      activeDocId: doc.id,
    },
    storage,
  );
}

export function updateProjectDoc(
  projectId: string,
  docId: string,
  patch: Partial<Pick<ProjectDocRecord, 'title' | 'group' | 'content' | 'snapshots'>>,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const ts = nowIso();
  const nextDocs = existing.docs.map((d) => {
    if (d.id !== docId) return d;
    return {
      ...d,
      ...(patch.title !== undefined ? { title: patch.title.trim() || d.title } : {}),
      ...(patch.group !== undefined ? { group: patch.group.trim() } : {}),
      ...(patch.content !== undefined ? { content: String(patch.content) } : {}),
      ...(patch.snapshots !== undefined ? { snapshots: normalizeSnapshots(patch.snapshots) } : {}),
      updatedAt: ts,
    };
  });
  return updateProject(projectId, { docs: nextDocs }, storage);
}

export function replaceProjectDocContent(
  projectId: string,
  docId: string,
  nextContent: string,
  reason = '覆盖写入前自动备份',
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const target = existing.docs.find((d) => d.id === docId) || existing.docs[0];
  if (!target) return existing;
  const ts = nowIso();
  const snapshots =
    target.content !== nextContent
      ? pushSnapshot(target.snapshots, target.content, reason, ts)
      : target.snapshots || [];
  return updateProjectDoc(
    projectId,
    target.id,
    { content: String(nextContent), snapshots },
    storage,
  );
}

export function appendToProjectDoc(
  projectId: string,
  docId: string,
  chunk: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const clean = (chunk || '').trim();
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  if (!clean) return existing;
  const target = existing.docs.find((d) => d.id === docId) || existing.docs[0];
  if (!target) return existing;
  const merged = target.content.trim() ? `${target.content.trim()}\n\n${clean}` : clean;
  const ts = nowIso();
  const snapshots = pushSnapshot(target.snapshots, target.content, '追加内容前自动备份', ts);
  return updateProjectDoc(projectId, target.id, { content: merged, snapshots }, storage);
}

export function restoreProjectDocSnapshot(
  projectId: string,
  docId: string,
  snapshotId?: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const target = existing.docs.find((d) => d.id === docId);
  if (!target || !target.snapshots?.length) return existing;

  const idx = snapshotId
    ? target.snapshots.findIndex((s) => s.id === snapshotId)
    : 0;
  if (idx < 0) return existing;

  const chosen = target.snapshots[idx];
  const remaining = target.snapshots.filter((_, i) => i !== idx);
  return updateProjectDoc(
    projectId,
    target.id,
    {
      content: chosen.content,
      snapshots: remaining,
    },
    storage,
  );
}

export function deleteProjectDoc(
  projectId: string,
  docId: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const remaining = existing.docs.filter((d) => d.id !== docId);
  const nextDocs = remaining.length > 0 ? remaining : [makeDefaultOverviewDoc('', nowIso())];
  const nextActiveDocId =
    existing.activeDocId === docId || !nextDocs.some((d) => d.id === existing.activeDocId)
      ? nextDocs[0].id
      : existing.activeDocId;
  return updateProject(
    projectId,
    {
      docs: nextDocs,
      activeDocId: nextActiveDocId,
    },
    storage,
  );
}

export function renameProjectDocGroup(
  projectId: string,
  oldGroup: string,
  newGroup: string,
  storage?: StorageLike,
): ProjectRecord | null {
  return renameProjectDirectory(projectId, oldGroup, newGroup, storage);
}

export function createProjectDirectory(
  projectId: string,
  dirPath: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const norm = normalizeDirectoryPath(dirPath);
  if (!norm) return existing;
  const nextDirs = normalizeDirectories([...(existing.directories || []), norm], existing.docs);
  return updateProject(projectId, { directories: nextDirs }, storage);
}

export function renameProjectDirectory(
  projectId: string,
  oldPath: string,
  newPath: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const from = normalizeDirectoryPath(oldPath);
  const to = normalizeDirectoryPath(newPath);
  if (!from || from === to) return existing;
  const ts = nowIso();

  const rewritePath = (p: string): string => {
    const norm = normalizeDirectoryPath(p);
    if (norm === from) return to;
    if (norm.startsWith(`${from}/`)) {
      const suffix = norm.slice(from.length + 1);
      return to ? `${to}/${suffix}` : suffix;
    }
    return norm;
  };

  const nextDocs = existing.docs.map((d) => {
    const rewritten = rewritePath(d.group);
    return rewritten !== d.group ? { ...d, group: rewritten, updatedAt: ts } : d;
  });

  const nextRawDirs = (existing.directories || []).map(rewritePath).filter(Boolean);
  if (to) nextRawDirs.push(to);
  const nextDirs = normalizeDirectories(nextRawDirs, nextDocs);

  return updateProject(projectId, { docs: nextDocs, directories: nextDirs }, storage);
}

export function deleteProjectDirectory(
  projectId: string,
  dirPath: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const target = normalizeDirectoryPath(dirPath);
  if (!target) return existing;
  const parentDir = target.includes('/') ? target.slice(0, target.lastIndexOf('/')) : '';
  const ts = nowIso();

  // 删除目录时将其下文档安全移至父目录，避免意外丢失内容
  const nextDocs = existing.docs.map((d) => {
    const g = normalizeDirectoryPath(d.group);
    if (g === target || g.startsWith(`${target}/`)) {
      return { ...d, group: parentDir, updatedAt: ts };
    }
    return d;
  });

  const nextRawDirs = (existing.directories || []).filter(
    (d) => d !== target && !d.startsWith(`${target}/`),
  );
  const nextDirs = normalizeDirectories(nextRawDirs, nextDocs);
  return updateProject(projectId, { docs: nextDocs, directories: nextDirs }, storage);
}

export function applyProjectAiActions(
  projectId: string,
  actions: ProjectWorkspaceAction[],
  storage?: StorageLike,
): { project: ProjectRecord; batch: ProjectChangeBatch } | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing || !actions.length) return null;

  const ts = nowIso();
  const beforeDocs: ProjectDocRecord[] = existing.docs.map((d) => ({
    ...d,
    snapshots: d.snapshots ? d.snapshots.map((s) => ({ ...s })) : [],
  }));
  const beforeDirectories = [...(existing.directories || [])];
  const beforeActiveDocId = existing.activeDocId;

  let docs: ProjectDocRecord[] = existing.docs.map((d) => ({
    ...d,
    snapshots: d.snapshots ? d.snapshots.map((s) => ({ ...s })) : [],
  }));
  let dirSet = new Set<string>(normalizeDirectories(existing.directories, docs));
  let nextActiveDocId = existing.activeDocId;
  const items: ProjectChangeItem[] = [];

  const ensureDir = (rawDir: string) => {
    for (const anc of expandDirectoryAncestors(rawDir)) {
      dirSet.add(anc);
    }
  };

  const findDocByPath = (dir: string, title: string): number => {
    const normDir = normalizeDirectoryPath(dir);
    const normTitle = title.trim().toLowerCase();
    return docs.findIndex(
      (d) => normalizeDirectoryPath(d.group) === normDir && d.title.trim().toLowerCase() === normTitle,
    );
  };

  for (const act of actions) {
    if (act.type === 'create_dir') {
      const norm = normalizeDirectoryPath(act.path);
      if (!norm) continue;
      const existed = dirSet.has(norm);
      ensureDir(norm);
      if (!existed) {
        items.push({ kind: 'create_dir', label: `创建目录「${norm}」`, path: norm });
      }
      continue;
    }

    if (act.type === 'create_doc' || act.type === 'update_doc') {
      const { directory, title } = splitDocPath(act.path || '', act.directory, act.title);
      if (directory) ensureDir(directory);
      const idx = findDocByPath(directory, title);
      const fullPath = directory ? `${directory}/${title}` : title;
      if (idx >= 0) {
        const cur = docs[idx];
        const nextSnaps = cur.content.trim()
          ? pushSnapshot(cur.snapshots, cur.content, 'AI 自动更新前备份', ts)
          : cur.snapshots || [];
        docs[idx] = {
          ...cur,
          content: String(act.content || ''),
          updatedAt: ts,
          snapshots: nextSnaps,
        };
        nextActiveDocId = cur.id;
        items.push({ kind: 'update_doc', label: `更新文档「${fullPath}」`, path: fullPath, docId: cur.id });
      } else {
        const newDoc: ProjectDocRecord = {
          id: makeDocId(),
          title,
          group: directory,
          content: String(act.content || ''),
          updatedAt: ts,
          snapshots: [],
        };
        docs.push(newDoc);
        nextActiveDocId = newDoc.id;
        items.push({ kind: 'create_doc', label: `创建文档「${fullPath}」`, path: fullPath, docId: newDoc.id });
      }
      continue;
    }

    if (act.type === 'append_doc') {
      const { directory, title } = splitDocPath(act.path || '', act.directory, act.title);
      if (directory) ensureDir(directory);
      const idx = findDocByPath(directory, title);
      const fullPath = directory ? `${directory}/${title}` : title;
      const chunk = String(act.content || '').trim();
      if (!chunk) continue;
      if (idx >= 0) {
        const cur = docs[idx];
        const nextSnaps = cur.content.trim()
          ? pushSnapshot(cur.snapshots, cur.content, 'AI 追加前备份', ts)
          : cur.snapshots || [];
        const merged = cur.content.trim() ? `${cur.content.trim()}\n\n${chunk}` : chunk;
        docs[idx] = { ...cur, content: merged, updatedAt: ts, snapshots: nextSnaps };
        nextActiveDocId = cur.id;
        items.push({ kind: 'append_doc', label: `追加文档「${fullPath}」`, path: fullPath, docId: cur.id });
      } else {
        const newDoc: ProjectDocRecord = {
          id: makeDocId(),
          title,
          group: directory,
          content: chunk,
          updatedAt: ts,
          snapshots: [],
        };
        docs.push(newDoc);
        nextActiveDocId = newDoc.id;
        items.push({ kind: 'create_doc', label: `创建文档「${fullPath}」`, path: fullPath, docId: newDoc.id });
      }
      continue;
    }

    if (act.type === 'move_doc') {
      const from = splitDocPath(act.fromPath);
      const idx = findDocByPath(from.directory, from.title);
      if (idx < 0) continue;
      const to = act.toPath
        ? splitDocPath(act.toPath)
        : {
            directory: act.toDirectory !== undefined ? normalizeDirectoryPath(act.toDirectory) : from.directory,
            title: act.toTitle?.trim() || from.title,
          };
      if (to.directory) ensureDir(to.directory);
      docs[idx] = { ...docs[idx], group: to.directory, title: to.title, updatedAt: ts };
      const fullPath = to.directory ? `${to.directory}/${to.title}` : to.title;
      nextActiveDocId = docs[idx].id;
      items.push({ kind: 'move_doc', label: `移动文档 →「${fullPath}」`, path: fullPath, docId: docs[idx].id });
      continue;
    }

    if (act.type === 'rename_dir') {
      const from = normalizeDirectoryPath(act.fromPath);
      const to = normalizeDirectoryPath(act.toPath);
      if (!from || from === to) continue;
      const rewrite = (p: string): string => {
        const n = normalizeDirectoryPath(p);
        if (n === from) return to;
        if (n.startsWith(`${from}/`)) {
          const rest = n.slice(from.length + 1);
          return to ? `${to}/${rest}` : rest;
        }
        return n;
      };
      docs = docs.map((d) => {
        const nextG = rewrite(d.group);
        return nextG !== d.group ? { ...d, group: nextG, updatedAt: ts } : d;
      });
      const nextDirs = new Set<string>();
      for (const d of dirSet) {
        const rw = rewrite(d);
        if (rw) for (const anc of expandDirectoryAncestors(rw)) nextDirs.add(anc);
      }
      if (to) for (const anc of expandDirectoryAncestors(to)) nextDirs.add(anc);
      dirSet = nextDirs;
      items.push({ kind: 'rename_dir', label: `重命名目录「${from}」→「${to || '根目录'}」`, path: to });
      continue;
    }

    if (act.type === 'delete_doc') {
      const target = splitDocPath(act.path || '', act.directory, act.title);
      const idx = findDocByPath(target.directory, target.title);
      if (idx < 0) continue;
      const removed = docs[idx];
      const fullPath = formatDocFullPath(removed);
      docs.splice(idx, 1);
      if (docs.length === 0) {
        docs.push(makeDefaultOverviewDoc('', ts));
      }
      if (nextActiveDocId === removed.id || !docs.some((d) => d.id === nextActiveDocId)) {
        nextActiveDocId = docs[0].id;
      }
      items.push({ kind: 'delete_doc', label: `删除文档「${fullPath}」`, path: fullPath });
    }
  }

  if (!items.length) return null;

  const directories = normalizeDirectories(Array.from(dirSet), docs);
  const updated = updateProject(
    projectId,
    { docs, directories, activeDocId: nextActiveDocId },
    storage,
  );
  if (!updated) return null;

  const batch: ProjectChangeBatch = {
    id: makeBatchId(),
    createdAt: ts,
    reverted: false,
    items,
    beforeDocs,
    beforeDirectories,
    beforeActiveDocId,
  };
  return { project: updated, batch };
}

export function revertProjectChangeBatch(
  projectId: string,
  batch: ProjectChangeBatch,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  return updateProject(
    projectId,
    {
      docs: batch.beforeDocs,
      directories: batch.beforeDirectories,
      activeDocId: batch.beforeActiveDocId,
    },
    storage,
  );
}

export function listProjectDocGroups(project: Pick<ProjectRecord, 'docs' | 'directories'>): string[] {
  const seen = new Set<string>();
  const groups: string[] = [];
  for (const doc of project.docs || []) {
    for (const anc of expandDirectoryAncestors(doc.group || '')) {
      if (!seen.has(anc)) {
        seen.add(anc);
        groups.push(anc);
      }
    }
  }
  for (const dir of project.directories || []) {
    for (const anc of expandDirectoryAncestors(dir)) {
      if (!seen.has(anc)) {
        seen.add(anc);
        groups.push(anc);
      }
    }
  }
  return groups;
}

export function exportProjectDocsToMarkdown(project: ProjectRecord): string {
  const lines: string[] = [];
  lines.push(`# ${project.name}`);
  const meta: string[] = [];
  if (project.role) meta.push(`角色：${project.role}`);
  if (project.period) meta.push(`时间：${project.period}`);
  if (project.techStack) meta.push(`技术栈：${project.techStack}`);
  if (meta.length) {
    lines.push('', `> ${meta.join(' ｜ ')}`);
  }
  if (project.description) {
    lines.push('', project.description.trim());
  }

  const topDocs = (project.docs || []).filter((d) => !d.group.trim());
  for (const doc of topDocs) {
    lines.push('', `## ${doc.title}`);
    lines.push('', doc.content.trim() || '（暂无内容）');
  }

  const groups = listProjectDocGroups(project);
  for (const group of groups) {
    lines.push('', `## ${group}`);
    const groupDocs = (project.docs || []).filter((d) => d.group.trim() === group);
    for (const doc of groupDocs) {
      lines.push('', `### ${doc.title}`);
      lines.push('', doc.content.trim() || '（暂无内容）');
    }
  }

  return `${lines.join('\n').trim()}\n`;
}

export function appendProjectNote(
  projectId: string,
  noteChunk: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const targetId =
    existing.docs.find((d) => !d.group && d.title === DEFAULT_OVERVIEW_DOC_TITLE)?.id ||
    existing.activeDocId ||
    existing.docs[0]?.id;
  if (!targetId) return existing;
  return appendToProjectDoc(projectId, targetId, noteChunk, storage);
}

export function markProjectLinkedResume(
  projectId: string,
  resumeId: number,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const linkedResumeIds = normalizeLinkedIds([...existing.linkedResumeIds, resumeId]);
  return updateProject(projectId, { linkedResumeIds }, storage);
}

export function projectToResumeExperience(
  project: ProjectRecord,
): ResumeContent['projectExperiences'][number] {
  const highlights = normalizeHighlights(project.highlights);
  return {
    name: project.name,
    role: project.role,
    period: project.period,
    techStack: project.techStack,
    projectDir: project.projectDir,
    description: project.description,
    highlights: highlights.length ? highlights : [''],
  };
}

export function mergeProjectIntoResumeContent(
  content: ResumeContent,
  project: ProjectRecord,
): ResumeContent {
  const exp = projectToResumeExperience(project);
  const list = Array.isArray(content.projectExperiences)
    ? content.projectExperiences.map((item) => ({
        ...item,
        highlights: Array.isArray(item.highlights) && item.highlights.length ? [...item.highlights] : [''],
      }))
    : [];

  const targetDir = project.projectDir.trim();
  const targetName = project.name.trim().toLowerCase();
  const matchIdx = list.findIndex((item) => {
    const itemDir = (item.projectDir || '').trim();
    const itemName = (item.name || '').trim().toLowerCase();
    if (targetDir && itemDir && itemDir === targetDir) return true;
    return Boolean(targetName && itemName && itemName === targetName);
  });

  if (matchIdx >= 0) {
    list[matchIdx] = exp;
  } else {
    list.push(exp);
  }

  return {
    ...content,
    projectExperiences: list,
  };
}

// ==================== Hermes 式持久化学习记忆（大纲 + 小结 + 锚点） ====================

function makeLearningId(prefix: string): string {
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
}

function normalizeLearningStatus(raw: unknown): LearningNodeStatus {
  const s = String(raw || '').toLowerCase();
  if (s === 'mastered' || s === 'done') return 'mastered';
  if (s === 'in_progress' || s === 'learning') return 'in_progress';
  return 'pending';
}

export function normalizeLearningState(raw: unknown, fallbackTs = nowIso()): ProjectLearningState {
  const obj = raw && typeof raw === 'object' ? (raw as Record<string, unknown>) : {};
  const rawOutline = Array.isArray(obj.outline) ? obj.outline : [];
  const outline: LearningOutlineNode[] = rawOutline
    .filter((item): item is Record<string, unknown> => Boolean(item && typeof item === 'object'))
    .map((item) => ({
      id: typeof item.id === 'string' && item.id.trim() ? item.id.trim() : makeLearningId('node'),
      title: String(item.title || '').trim(),
      goal: String(item.goal || '').trim(),
      status: normalizeLearningStatus(item.status),
      summary: typeof item.summary === 'string' && item.summary.trim() ? item.summary.trim() : undefined,
      updatedAt: typeof item.updatedAt === 'string' && item.updatedAt ? item.updatedAt : fallbackTs,
    }))
    .filter((item) => Boolean(item.title));

  const rawSummaries = Array.isArray(obj.summaries) ? obj.summaries : [];
  const summaries: LearningSummaryRecord[] = rawSummaries
    .filter((item): item is Record<string, unknown> => Boolean(item && typeof item === 'object'))
    .map((item) => ({
      id: typeof item.id === 'string' && item.id.trim() ? item.id.trim() : makeLearningId('sum'),
      title: String(item.title || '阶段学习小结').trim(),
      takeaways: String(item.takeaways || '').trim(),
      openQuestions:
        typeof item.openQuestions === 'string' && item.openQuestions.trim()
          ? item.openQuestions.trim()
          : undefined,
      createdAt: typeof item.createdAt === 'string' && item.createdAt ? item.createdAt : fallbackTs,
    }))
    .filter((item) => Boolean(item.takeaways))
    .slice(0, 30);

  return {
    outline,
    summaries,
    currentTopic: typeof obj.currentTopic === 'string' && obj.currentTopic.trim() ? obj.currentTopic.trim() : undefined,
    updatedAt: typeof obj.updatedAt === 'string' && obj.updatedAt ? obj.updatedAt : fallbackTs,
  };
}

export function upsertProjectLearningOutline(
  projectId: string,
  items: Array<{ title: string; goal?: string; status?: LearningNodeStatus; summary?: string }>,
  replace = false,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing || !items.length) return null;
  const ts = nowIso();
  const cur = normalizeLearningState(existing.learningState, ts);
  const nextOutline: LearningOutlineNode[] = replace ? [] : cur.outline.map((n) => ({ ...n }));

  for (const item of items) {
    const cleanTitle = (item.title || '').trim();
    if (!cleanTitle) continue;
    const idx = nextOutline.findIndex((n) => n.title.toLowerCase() === cleanTitle.toLowerCase());
    if (idx >= 0) {
      nextOutline[idx] = {
        ...nextOutline[idx],
        goal: item.goal?.trim() || nextOutline[idx].goal,
        status: item.status ? normalizeLearningStatus(item.status) : nextOutline[idx].status,
        summary: item.summary?.trim() || nextOutline[idx].summary,
        updatedAt: ts,
      };
    } else {
      nextOutline.push({
        id: makeLearningId('node'),
        title: cleanTitle,
        goal: (item.goal || '').trim(),
        status: normalizeLearningStatus(item.status || 'pending'),
        summary: item.summary?.trim() || undefined,
        updatedAt: ts,
      });
    }
  }

  const activeNode = nextOutline.find((n) => n.status === 'in_progress') || nextOutline.find((n) => n.status === 'pending');
  return updateProject(
    projectId,
    {
      learningState: {
        ...cur,
        outline: nextOutline,
        currentTopic: activeNode?.title || cur.currentTopic,
        updatedAt: ts,
      },
    },
    storage,
  );
}

export function setLearningOutlineNodeStatus(
  projectId: string,
  nodeId: string,
  status: LearningNodeStatus,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const ts = nowIso();
  const cur = normalizeLearningState(existing.learningState, ts);
  const nextOutline = cur.outline.map((n) =>
    n.id === nodeId ? { ...n, status, updatedAt: ts } : n,
  );
  const activeNode = nextOutline.find((n) => n.status === 'in_progress') || nextOutline.find((n) => n.status === 'pending');
  return updateProject(
    projectId,
    {
      learningState: {
        ...cur,
        outline: nextOutline,
        currentTopic: activeNode?.title || cur.currentTopic,
        updatedAt: ts,
      },
    },
    storage,
  );
}

export function deleteLearningOutlineNode(
  projectId: string,
  nodeId: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const ts = nowIso();
  const cur = normalizeLearningState(existing.learningState, ts);
  return updateProject(
    projectId,
    {
      learningState: {
        ...cur,
        outline: cur.outline.filter((n) => n.id !== nodeId),
        updatedAt: ts,
      },
    },
    storage,
  );
}

export function addProjectLearningSummary(
  projectId: string,
  input: { title: string; takeaways: string; openQuestions?: string },
  storage?: StorageLike,
): ProjectRecord | null {
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  const takeaways = (input.takeaways || '').trim();
  if (!existing || !takeaways) return null;
  const ts = nowIso();
  const cur = normalizeLearningState(existing.learningState, ts);
  const nextSummary: LearningSummaryRecord = {
    id: makeLearningId('sum'),
    title: (input.title || '').trim() || '阶段学习小结',
    takeaways,
    openQuestions: input.openQuestions?.trim() || undefined,
    createdAt: ts,
  };
  return updateProject(
    projectId,
    {
      learningState: {
        ...cur,
        summaries: [nextSummary, ...cur.summaries].slice(0, 30),
        updatedAt: ts,
      },
    },
    storage,
  );
}

export function buildLearningAnchorText(project: Pick<ProjectRecord, 'name' | 'learningState'> | null): string {
  if (!project?.learningState) return '';
  const { outline, summaries, currentTopic } = project.learningState;
  if (!outline.length && !summaries.length) return '';

  const lines: string[] = [];
  const mastered = outline.filter((n) => n.status === 'mastered');
  const inProgress = outline.filter((n) => n.status === 'in_progress');
  const pending = outline.filter((n) => n.status === 'pending');

  lines.push(`【持久化学习进度锚点（共 ${outline.length} 节：已掌握 ${mastered.length} / 学习中 ${inProgress.length} / 待学 ${pending.length}）】`);
  if (currentTopic) {
    lines.push(`- 当前聚焦主题：${currentTopic}`);
  }
  if (mastered.length) {
    lines.push(`- 已掌握（请勿重复从零讲解）：${mastered.map((n) => n.title).join('、')}`);
  }
  if (inProgress.length) {
    lines.push(`- 正在学习：${inProgress.map((n) => `${n.title}${n.goal ? `（目标：${n.goal}）` : ''}`).join('；')}`);
  }
  if (pending.length) {
    lines.push(`- 后续待学：${pending.slice(0, 8).map((n) => n.title).join('、')}`);
  }
  if (summaries.length) {
    lines.push('【最近阶段学习小结（跨会话记忆）】');
    for (const s of summaries.slice(0, 3)) {
      const snippet = s.takeaways.length > 260 ? `${s.takeaways.slice(0, 260)}...` : s.takeaways;
      lines.push(`- ${s.title}：${snippet}`);
    }
  }
  return lines.join('\n');
}
