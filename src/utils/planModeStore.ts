import { marked } from 'marked';

export type PlanStepStatus = 'pending' | 'in_progress' | 'done' | 'skipped';

export interface PlanStepItem {
  id: string;
  title: string;
  detail?: string;
  files?: string[];
  status: PlanStepStatus;
  enabled: boolean;
  note?: string;
}

export interface SessionPlanState {
  planId: string;
  title: string;
  summary?: string;
  status: 'draft' | 'approved' | 'completed';
  approvedPermission?: 'accept_edits' | 'ask';
  steps: PlanStepItem[];
  updatedAt: string;
}

export interface PlanQuestionOption {
  label: string;
  value: string;
  recommended?: boolean;
}

export interface PlanQuestionItem {
  id: string;
  title: string;
  multiSelect?: boolean;
  options: PlanQuestionOption[];
}

export interface PlanQuestionsBlock {
  title: string;
  questions: PlanQuestionItem[];
}

export interface PlanProgressUpdate {
  id: string;
  status: PlanStepStatus;
  note?: string;
}

function normalizeStepStatus(raw: unknown): PlanStepStatus {
  const val = String(raw || '').trim().toLowerCase();
  if (val === 'in_progress' || val === 'running') return 'in_progress';
  if (val === 'done' || val === 'completed') return 'done';
  if (val === 'skipped') return 'skipped';
  return 'pending';
}

function extractLastFencedBlock(text: string, lang: string): string | null {
  if (!text) return null;
  const regex = new RegExp('```' + lang + '\\s*\\n([\\s\\S]*?)```', 'gi');
  let match: RegExpExecArray | null = null;
  let lastPayload: string | null = null;
  while ((match = regex.exec(text)) !== null) {
    lastPayload = match[1];
  }
  return lastPayload ? lastPayload.trim() : null;
}

function safeParseJsonObject(raw: string): Record<string, unknown> | null {
  try {
    const start = raw.indexOf('{');
    const end = raw.lastIndexOf('}');
    if (start < 0 || end <= start) return null;
    const cleaned = raw.slice(start, end + 1).replace(/,\s*([}\]])/g, '$1');
    const parsed = JSON.parse(cleaned);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return null;
    return parsed as Record<string, unknown>;
  } catch {
    return null;
  }
}

function parsePlanQuestionsPayload(payload: string): PlanQuestionsBlock | null {
  if (payload.length > 32768) return null;
  let obj: unknown;
  try { obj = JSON.parse(payload); } catch { return null; }
  if (!obj || typeof obj !== 'object' || Array.isArray(obj)) return null;
  const envelope = obj as Record<string, unknown>;
  if (!Array.isArray(envelope.questions)) return null;

  const questions: PlanQuestionItem[] = [];
  for (let i = 0; i < envelope.questions.length; i++) {
    const rawQ = envelope.questions[i];
    if (!rawQ || typeof rawQ !== 'object') continue;
    const qObj = rawQ as Record<string, unknown>;
    const title = String(qObj.title || qObj.question || '').trim();
    if (!title || !Array.isArray(qObj.options)) continue;

    const options: PlanQuestionOption[] = [];
    for (const rawOpt of qObj.options) {
      if (typeof rawOpt === 'string' && rawOpt.trim()) {
        options.push({ label: rawOpt.trim(), value: rawOpt.trim() });
      } else if (rawOpt && typeof rawOpt === 'object') {
        const o = rawOpt as Record<string, unknown>;
        const label = String(o.label || o.value || '').trim();
        const value = String(o.value || o.label || '').trim();
        if (label && value) {
          options.push({
            label,
            value,
            ...(o.recommended ? { recommended: true } : {}),
          });
        }
      }
    }
    if (options.length < 2) continue;
    questions.push({
      id: String(qObj.id || `q_${i + 1}`).trim(),
      title,
      multiSelect: Boolean(qObj.multiSelect || qObj.isMultiSelect),
      options,
    });
  }

  if (questions.length === 0) return null;
  return {
    title: String(envelope.title || '需求澄清确认').trim(),
    questions,
  };
}

export function parseExecutionPlanBlock(text: string): SessionPlanState | null {
  const payload = extractLastFencedBlock(text, 'execution_plan');
  if (!payload) return null;
  const obj = safeParseJsonObject(payload);
  if (!obj || !Array.isArray(obj.steps)) return null;

  const steps: PlanStepItem[] = [];
  for (let i = 0; i < obj.steps.length; i++) {
    const rawS = obj.steps[i];
    if (!rawS || typeof rawS !== 'object') continue;
    const s = rawS as Record<string, unknown>;
    const title = String(s.title || '').trim();
    if (!title) continue;
    const files = Array.isArray(s.files)
      ? s.files.map((f) => String(f || '').trim()).filter(Boolean)
      : undefined;
    steps.push({
      id: String(s.id || `step_${i + 1}`).trim(),
      title,
      ...(typeof s.detail === 'string' && s.detail.trim() ? { detail: s.detail.trim() } : {}),
      ...(files && files.length ? { files } : {}),
      status: normalizeStepStatus(s.status),
      enabled: s.enabled === undefined ? true : Boolean(s.enabled),
      ...(typeof s.note === 'string' && s.note.trim() ? { note: s.note.trim() } : {}),
    });
  }

  if (steps.length === 0) return null;
  return {
    planId: String(obj.planId || `plan_${Date.now().toString(36)}`).trim(),
    title: String(obj.title || '执行计划').trim(),
    ...(typeof obj.summary === 'string' && obj.summary.trim() ? { summary: obj.summary.trim() } : {}),
    status: 'draft',
    steps,
    updatedAt: new Date().toISOString(),
  };
}

export function parsePlanProgressTags(text: string): PlanProgressUpdate[] {
  if (!text) return [];
  const regex = /<plan_progress\b([^>]*?)\/?>/gi;
  const updates: PlanProgressUpdate[] = [];
  let match: RegExpExecArray | null = null;

  const readAttr = (attrs: string, name: string): string => {
    const attrRe = new RegExp(`${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`, 'i');
    const m = attrRe.exec(attrs);
    return (m?.[1] ?? m?.[2] ?? '').trim();
  };

  while ((match = regex.exec(text)) !== null) {
    const attrs = match[1] || '';
    const id = readAttr(attrs, 'id');
    const statusRaw = readAttr(attrs, 'status');
    const note = readAttr(attrs, 'note');
    if (!id || !statusRaw) continue;
    updates.push({
      id,
      status: normalizeStepStatus(statusRaw),
      ...(note ? { note } : {}),
    });
  }
  return updates;
}

export function applyPlanProgress(
  plan: SessionPlanState,
  updates: PlanProgressUpdate[],
): SessionPlanState {
  if (!updates.length) return plan;
  const updateMap = new Map<string, PlanProgressUpdate>();
  for (const u of updates) {
    updateMap.set(u.id, u);
  }

  const nextSteps = plan.steps.map((step) => {
    const hit = updateMap.get(step.id);
    if (!hit) return { ...step };
    return {
      ...step,
      status: hit.status,
      ...(hit.note !== undefined ? { note: hit.note } : {}),
    };
  });

  const enabledSteps = nextSteps.filter((s) => s.enabled);
  const allFinished =
    enabledSteps.length > 0 &&
    enabledSteps.every((s) => s.status === 'done' || s.status === 'skipped');

  return {
    ...plan,
    status: allFinished ? 'completed' : plan.status,
    steps: nextSteps,
    updatedAt: new Date().toISOString(),
  };
}

/** The same presentation seam is used by streamed, completed and loaded replies. */
export function presentPlanQuestions(text: string, streaming = false): {
  markdown: string; questions: PlanQuestionsBlock | null; pending: boolean;
} {
  let questions: PlanQuestionsBlock | null = null;
  let pending = false;
  const chunks = marked.lexer(text).map(token => {
    // Only top-level reserved fences. Examples inside quotes, lists and wider code
    // fences stay untouched, as does ordinary Markdown and standalone JSON.
    if (token.type !== 'code' || token.lang?.trim().toLowerCase() !== 'plan_questions') {
      if (token.type === 'html' || token.type === 'paragraph') {
        return token.raw.replace(/^[ \t]*<plan_progress\b[^<>]*?\/?>[ \t]*(?:\r?\n|$)/gim, '');
      }
      return token.raw;
    }
    const lines = token.raw.trimEnd().split(/\r?\n/);
    const open = /^ {0,3}(`{3,}|~{3,})[ \t]*plan_questions[ \t]*$/i.exec(lines[0]);
    const close = /^ {0,3}(`{3,}|~{3,})[ \t]*$/.exec(lines[lines.length - 1]);
    const complete = lines.length >= 3 && open && close &&
      open[1][0] === close[1][0] && open[1].length <= close[1].length;
    if (!complete) {
      pending = streaming;
      return streaming ? '' : token.raw;
    }
    const block = parsePlanQuestionsPayload(token.text);
    if (!block) return token.raw;
    questions = block;
    return '\n';
  });
  return { markdown: chunks.join('').trim(), questions, pending };
}

export function parsePlanQuestionsBlock(text: string): PlanQuestionsBlock | null {
  return presentPlanQuestions(text).questions;
}

export function stripPlanProtocolBlocks(text: string): string {
  return presentPlanQuestions(text).markdown;
}

export function buildClarificationSubmitPrompt(
  questions: PlanQuestionItem[],
  answers: Record<string, string[]>,
  extraNote = '',
): string {
  const lines: string[] = ['【澄清确认结果】以下是我确认的需求选择，请基于此生成结构化的 ```execution_plan 执行计划：'];
  for (const q of questions) {
    const chosenValues = answers[q.id] || [];
    const labels = chosenValues.map((v) => {
      const opt = q.options.find((o) => o.value === v);
      return opt ? `${opt.label} (${opt.value})` : v;
    });
    lines.push(`- ${q.title}：${labels.length ? labels.join('、') : '按推荐默认'}`);
  }
  if (extraNote.trim()) {
    lines.push(`- 补充说明：${extraNote.trim()}`);
  }
  return lines.join('\n');
}

export function buildPlanExecutionPrompt(
  plan: SessionPlanState,
  permission: 'accept_edits' | 'ask',
): string {
  const activeSteps = plan.steps.filter((s) => s.enabled);
  const permText =
    permission === 'accept_edits'
      ? '已切换为「自动改文件 (accept_edits)」权限，请直接按步骤落地修改与验证'
      : '已切换为「逐步询问 (ask)」权限，涉及写文件或执行命令时请按步骤提交审批';
  const stepLines = activeSteps.map(
    (s, idx) =>
      `${idx + 1}. [${s.id}] ${s.title}${s.detail ? ` — ${s.detail}` : ''}${s.files?.length ? ` (文件: ${s.files.join(', ')})` : ''}`,
  );
  return [
    `【已批准执行计划：${plan.title}】${permText}。`,
    '请按以下已确认步骤顺序执行，并在每开始/完成一个步骤时输出 `<plan_progress id="步骤ID" status="in_progress|done|skipped" note="简短进展" />` 以便工作台同步进度：',
    ...stepLines,
  ].join('\n');
}

export function buildResumeRemainingStepsPrompt(plan: SessionPlanState): string {
  const remaining = plan.steps.filter(
    (s) => s.enabled && s.status !== 'done' && s.status !== 'skipped',
  );
  if (remaining.length === 0) {
    return `计划「${plan.title}」的所有启用步骤已全部完成，请做最终验证汇总。`;
  }
  const lines = remaining.map(
    (s, idx) => `${idx + 1}. [${s.id}] ${s.title}${s.detail ? ` — ${s.detail}` : ''}`,
  );
  return [
    `【断点续跑计划：${plan.title}】请跳过已完成步骤，继续执行以下剩余未完成步骤，并持续输出 \`<plan_progress id="..." status="in_progress|done|skipped" note="..." />\`：`,
    ...lines,
  ].join('\n');
}

export function buildActivePlanContextString(plan: SessionPlanState | null | undefined): string {
  if (!plan || plan.status === 'draft') return '';
  const lines = plan.steps
    .filter((s) => s.enabled)
    .map((s) => `- [${s.id}] (${s.status}) ${s.title}${s.note ? ` — ${s.note}` : ''}`);
  if (!lines.length) return '';
  return `当前已批准执行计划：${plan.title} (planId=${plan.planId})\n${lines.join('\n')}`;
}
