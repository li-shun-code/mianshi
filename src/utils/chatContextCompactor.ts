import type { ChatMessageRecord } from './resumeChatHistory';

export const DEFAULT_CONTEXT_BUDGET_TOKENS = 24000;
export const AUTO_COMPACT_THRESHOLD_RATIO = 0.75;
export const KEEP_RECENT_MESSAGES = 6;

export interface ContextUsageStats {
  usedTokens: number;
  budgetTokens: number;
  ratio: number;
  percent: number;
  level: 'normal' | 'warn' | 'danger';
  activeMessageCount: number;
  compactedCount: number;
  shouldAutoCompact: boolean;
}

/** 轻量估算中英文混合 Token 数（中文约 0.75 token/字，英文/符号约 0.28 token/字符） */
export function estimateTextTokens(text: string): number {
  if (!text) return 0;
  let cjk = 0;
  let other = 0;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code >= 0x4e00 && code <= 0x9fff) {
      cjk++;
    } else {
      other++;
    }
  }
  return Math.ceil(cjk * 0.75 + other * 0.28);
}

/** 选出尚未被压缩的对话消息（跳过首条欢迎语和已压缩的前置消息） */
export function selectActiveMessages(
  messages: ChatMessageRecord[],
  compactedCount = 0,
): ChatMessageRecord[] {
  const withoutGreeting = messages.slice(1);
  const start = Math.max(0, Math.min(compactedCount, withoutGreeting.length));
  return withoutGreeting.slice(start);
}

export function computeContextUsage(params: {
  baseContextTokens?: number;
  contextSummary?: string;
  messages: ChatMessageRecord[];
  compactedCount?: number;
  budgetTokens?: number;
}): ContextUsageStats {
  const budgetTokens = params.budgetTokens || DEFAULT_CONTEXT_BUDGET_TOKENS;
  const compactedCount = Math.max(0, params.compactedCount || 0);
  const active = selectActiveMessages(params.messages, compactedCount);

  let usedTokens = (params.baseContextTokens || 1400) + estimateTextTokens(params.contextSummary || '');
  for (const m of active) {
    usedTokens += estimateTextTokens(m.content) + 16;
    if (m.changeBatch?.items?.length) {
      usedTokens += m.changeBatch.items.length * 14;
    }
  }

  const ratio = budgetTokens > 0 ? usedTokens / budgetTokens : 0;
  const percent = Math.min(100, Math.round(ratio * 100));
  const level: 'normal' | 'warn' | 'danger' =
    ratio >= 0.85 ? 'danger' : ratio >= 0.65 ? 'warn' : 'normal';
  const shouldAutoCompact =
    active.length > KEEP_RECENT_MESSAGES &&
    (ratio >= AUTO_COMPACT_THRESHOLD_RATIO || active.length >= 14);

  return {
    usedTokens,
    budgetTokens,
    ratio,
    percent,
    level,
    activeMessageCount: active.length,
    compactedCount,
    shouldAutoCompact,
  };
}

/** 本地确定性降级压缩：保留已有摘要、用户关键诉求与 AI 落库变更清单 */
export function buildLocalCompactionSummary(
  existingSummary: string,
  messagesToCompact: ChatMessageRecord[],
): string {
  const lines: string[] = [];
  if (existingSummary.trim()) {
    lines.push(existingSummary.trim());
  }
  const userGoals: string[] = [];
  const aiChanges: string[] = [];

  for (const m of messagesToCompact) {
    if (m.role === 'user') {
      const snippet = m.content.replace(/\s+/g, ' ').trim().slice(0, 100);
      if (snippet) userGoals.push(`- 用户诉求：${snippet}`);
    } else {
      if (m.changeBatch?.items?.length) {
        const labels = m.changeBatch.items.map((it) => it.label).join('、');
        aiChanges.push(`- 已执行文档变更：${labels}`);
      } else {
        const snippet = m.content.replace(/\s+/g, ' ').trim().slice(0, 120);
        if (snippet) aiChanges.push(`- 关键结论：${snippet}`);
      }
    }
  }

  if (userGoals.length) {
    lines.push('### 历史对话要点', ...userGoals.slice(-8));
  }
  if (aiChanges.length) {
    lines.push('### 已落库/已确认结论', ...aiChanges.slice(-8));
  }

  return lines.join('\n').slice(0, 3200);
}

export function formatTokenCount(tokens: number): string {
  if (tokens < 1000) return `${tokens}`;
  return `${(tokens / 1000).toFixed(1)}k`;
}
