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
  /** 空字符串 '' 表示顶层文档（无分组）；非空字符串表示自定义业务分组 */
  group: string;
  content: string;
  updatedAt: string;
  /** 历史版本快照（倒序，最多保留 10 份） */
  snapshots?: ProjectDocSnapshot[];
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
  docs: ProjectDocRecord[];
  activeDocId: string;
  linkedResumeIds: number[];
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
  docs?: ProjectDocRecord[];
  activeDocId?: string;
  linkedResumeIds?: number[];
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
      const group = typeof obj.group === 'string' ? obj.group.trim() : '';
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
          docs,
          activeDocId,
          linkedResumeIds: normalizeLinkedIds(p.linkedResumeIds),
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
    docs,
    activeDocId,
    linkedResumeIds: normalizeLinkedIds(input.linkedResumeIds),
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
    updated = {
      ...p,
      ...(patch.name !== undefined ? { name: patch.name.trim() || p.name } : {}),
      ...(patch.role !== undefined ? { role: patch.role.trim() } : {}),
      ...(patch.period !== undefined ? { period: patch.period.trim() } : {}),
      ...(patch.techStack !== undefined ? { techStack: patch.techStack.trim() } : {}),
      ...(patch.projectDir !== undefined ? { projectDir: patch.projectDir.trim() } : {}),
      ...(patch.description !== undefined ? { description: patch.description.trim() } : {}),
      ...(patch.highlights !== undefined ? { highlights: normalizeHighlights(patch.highlights) } : {}),
      docs: nextDocs,
      activeDocId: nextActiveDocId,
      businessNotes: syncBusinessNotesFromDocs(nextDocs),
      ...(patch.linkedResumeIds !== undefined ? { linkedResumeIds: normalizeLinkedIds(patch.linkedResumeIds) } : {}),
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
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const from = (oldGroup || '').trim();
  const to = (newGroup || '').trim();
  if (!from || from === to) return existing;
  const ts = nowIso();
  const nextDocs = existing.docs.map((d) =>
    d.group === from ? { ...d, group: to, updatedAt: ts } : d,
  );
  return updateProject(projectId, { docs: nextDocs }, storage);
}

export function listProjectDocGroups(project: Pick<ProjectRecord, 'docs'>): string[] {
  const seen = new Set<string>();
  const groups: string[] = [];
  for (const doc of project.docs || []) {
    const g = (doc.group || '').trim();
    if (g && !seen.has(g)) {
      seen.add(g);
      groups.push(g);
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
