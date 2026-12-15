export interface JobPredictedQuestion {
  id: string;
  title: string;
  category: string;
  difficulty: string;
  hint: string;
  keyPoints: string[];
}

export interface JobRecord {
  id: string;
  company: string;
  role: string;
  jd: string;
  stage: string;
  date: string;
  notes: string;
  linkedResumeId?: number;
  linkedProjectIds?: string[];
  predictedQuestions?: JobPredictedQuestion[];
  updatedAt: string;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export const JOBS_STORAGE_KEY = 'mianshi.jobs.v1';

export const JOB_STAGES = [
  '待投递',
  '已投递',
  '待面试',
  '面试中',
  '待反馈',
  '已获 Offer',
  '已结束',
] as const;

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

function makeJobId(index = 0): string {
  return `job_${Date.now().toString(36)}_${index}_${Math.random().toString(36).slice(2, 6)}`;
}

function normalizePredictedQuestions(raw: unknown): JobPredictedQuestion[] {
  if (!Array.isArray(raw)) return [];
  return raw
    .filter((item) => item && typeof item === 'object')
    .map((item, idx) => {
      const obj = item as Record<string, unknown>;
      return {
        id: typeof obj.id === 'string' && obj.id ? obj.id : `q_${idx + 1}`,
        title: String(obj.title || '').trim(),
        category: String(obj.category || '岗位押题').trim(),
        difficulty: String(obj.difficulty || '中高级').trim(),
        hint: String(obj.hint || '').trim(),
        keyPoints: Array.isArray(obj.keyPoints)
          ? obj.keyPoints.map((k) => String(k || '').trim()).filter(Boolean)
          : [],
      };
    })
    .filter((q) => Boolean(q.title));
}

export function loadJobs(storage?: StorageLike): JobRecord[] {
  const store = resolveStorage(storage);
  if (!store) return [];
  try {
    const raw = store.getItem(JOBS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item) => item && typeof item === 'object')
      .map((item, idx) => {
        const obj = item as Record<string, unknown>;
        return {
          id: typeof obj.id === 'string' && obj.id.trim() ? obj.id.trim() : makeJobId(idx),
          company: String(obj.company || '').trim(),
          role: String(obj.role || '').trim(),
          jd: String(obj.jd || ''),
          stage: typeof obj.stage === 'string' && obj.stage ? obj.stage : JOB_STAGES[0],
          date: String(obj.date || ''),
          notes: String(obj.notes || ''),
          linkedResumeId:
            typeof obj.linkedResumeId === 'number' && obj.linkedResumeId > 0
              ? obj.linkedResumeId
              : undefined,
          linkedProjectIds: Array.isArray(obj.linkedProjectIds)
            ? obj.linkedProjectIds.map((x) => String(x)).filter(Boolean)
            : [],
          predictedQuestions: normalizePredictedQuestions(obj.predictedQuestions),
          updatedAt:
            typeof obj.updatedAt === 'string' && obj.updatedAt
              ? obj.updatedAt
              : new Date().toISOString(),
        };
      });
  } catch {
    return [];
  }
}

export function saveJobs(jobs: JobRecord[], storage?: StorageLike): boolean {
  const store = resolveStorage(storage);
  if (!store) return false;
  try {
    store.setItem(JOBS_STORAGE_KEY, JSON.stringify(jobs));
    return true;
  } catch {
    return false;
  }
}

export function upsertJob(
  input: Omit<JobRecord, 'id' | 'updatedAt'> & { id?: string },
  storage?: StorageLike,
): JobRecord[] {
  const list = loadJobs(storage);
  const now = new Date().toISOString();
  const nextItem: JobRecord = {
    id: input.id && input.id.trim() ? input.id.trim() : makeJobId(list.length),
    company: input.company.trim(),
    role: input.role.trim(),
    jd: input.jd || '',
    stage: input.stage || JOB_STAGES[0],
    date: input.date || '',
    notes: input.notes || '',
    linkedResumeId: input.linkedResumeId,
    linkedProjectIds: Array.isArray(input.linkedProjectIds) ? input.linkedProjectIds : [],
    predictedQuestions: normalizePredictedQuestions(input.predictedQuestions),
    updatedAt: now,
  };
  const idx = list.findIndex((j) => j.id === nextItem.id);
  const next = idx >= 0 ? list.map((j, i) => (i === idx ? nextItem : j)) : [nextItem, ...list];
  saveJobs(next, storage);
  return next;
}

export function deleteJob(jobId: string, storage?: StorageLike): JobRecord[] {
  const next = loadJobs(storage).filter((j) => j.id !== jobId);
  saveJobs(next, storage);
  return next;
}

export function summarizeJobStages(jobs: JobRecord[]): Record<string, number> {
  const summary: Record<string, number> = {};
  for (const s of JOB_STAGES) {
    summary[s] = 0;
  }
  for (const job of jobs) {
    summary[job.stage] = (summary[job.stage] || 0) + 1;
  }
  return summary;
}

export function parseJobDateMs(dateStr: string): number {
  if (!dateStr || !dateStr.trim()) return Number.NaN;
  const normalized = dateStr.trim().replace(' ', 'T');
  return Date.parse(normalized);
}

export function findUpcomingInterviews(jobs: JobRecord[], nowMs = Date.now()): JobRecord[] {
  return jobs
    .filter((j) => {
      if (j.stage === '已结束' || j.stage === '已获 Offer') return false;
      const ts = parseJobDateMs(j.date);
      return Number.isFinite(ts) && ts >= nowMs - 2 * 3600 * 1000;
    })
    .sort((a, b) => parseJobDateMs(a.date) - parseJobDateMs(b.date));
}
