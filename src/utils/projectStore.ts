import type { ResumeContent } from './resumeTemplates';

export interface ProjectRecord {
  id: string;
  name: string;
  role: string;
  period: string;
  techStack: string;
  projectDir: string;
  description: string;
  highlights: string[];
  businessNotes: string;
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
  linkedResumeIds?: number[];
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export const PROJECTS_STORAGE_KEY = 'mianshi.projects.v1';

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
      .map((p) => ({
        id: String(p.id),
        name: String(p.name || '未命名项目'),
        role: String(p.role || ''),
        period: String(p.period || ''),
        techStack: String(p.techStack || ''),
        projectDir: String(p.projectDir || ''),
        description: String(p.description || ''),
        highlights: normalizeHighlights(p.highlights),
        businessNotes: String(p.businessNotes || ''),
        linkedResumeIds: normalizeLinkedIds(p.linkedResumeIds),
        createdAt: typeof p.createdAt === 'string' ? p.createdAt : nowIso(),
        updatedAt: typeof p.updatedAt === 'string' ? p.updatedAt : nowIso(),
      }))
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
  const record: ProjectRecord = {
    id: makeProjectId(),
    name: (input.name || '').trim() || '未命名项目',
    role: (input.role || '').trim(),
    period: (input.period || '').trim(),
    techStack: (input.techStack || '').trim(),
    projectDir: (input.projectDir || '').trim(),
    description: (input.description || '').trim(),
    highlights: normalizeHighlights(input.highlights),
    businessNotes: (input.businessNotes || '').trim(),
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
  const next = projects.map((p) => {
    if (p.id !== projectId) return p;
    updated = {
      ...p,
      ...(patch.name !== undefined ? { name: patch.name.trim() || p.name } : {}),
      ...(patch.role !== undefined ? { role: patch.role.trim() } : {}),
      ...(patch.period !== undefined ? { period: patch.period.trim() } : {}),
      ...(patch.techStack !== undefined ? { techStack: patch.techStack.trim() } : {}),
      ...(patch.projectDir !== undefined ? { projectDir: patch.projectDir.trim() } : {}),
      ...(patch.description !== undefined ? { description: patch.description.trim() } : {}),
      ...(patch.highlights !== undefined ? { highlights: normalizeHighlights(patch.highlights) } : {}),
      ...(patch.businessNotes !== undefined ? { businessNotes: patch.businessNotes } : {}),
      ...(patch.linkedResumeIds !== undefined ? { linkedResumeIds: normalizeLinkedIds(patch.linkedResumeIds) } : {}),
      updatedAt: nowIso(),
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

export function appendProjectNote(
  projectId: string,
  noteChunk: string,
  storage?: StorageLike,
): ProjectRecord | null {
  const clean = (noteChunk || '').trim();
  if (!clean) return loadProjects(storage).find((p) => p.id === projectId) || null;
  const existing = loadProjects(storage).find((p) => p.id === projectId);
  if (!existing) return null;
  const merged = existing.businessNotes.trim()
    ? `${existing.businessNotes.trim()}\n\n${clean}`
    : clean;
  return updateProject(projectId, { businessNotes: merged }, storage);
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
