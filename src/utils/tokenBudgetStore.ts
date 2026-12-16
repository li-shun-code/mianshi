export interface SessionTokenUsage {
  promptTokens: number;
  completionTokens: number;
  totalTokens: number;
  source: 'api' | 'estimated';
  updatedAt: string;
}

export interface ContextMeterSnapshot {
  usedTokens: number;
  promptTokens: number;
  completionTokens: number;
  limitTokens: number;
  percent: number;
  source: 'api' | 'estimated';
  shouldWarnCompact: boolean;
}

export const COMPACT_WARNING_THRESHOLD_PERCENT = 80;

export function getModelContextLimit(modelName?: string | null): number {
  const m = String(modelName || '').trim().toLowerCase();
  if (!m) return 128000;

  if (m.includes('claude')) return 200000;
  if (m.includes('gemini')) return 1000000;
  if (m.includes('gpt-5') || m.includes('o3') || m.includes('o4')) return 200000;
  if (m.includes('gpt-4o') || m.includes('gpt-4.1') || m.includes('gpt-4-turbo')) return 128000;
  if (m.includes('deepseek')) {
    if (m.includes('128k') || m.includes('v3.2') || m.includes('r1-0528')) return 128000;
    return 64000;
  }
  if (m.includes('qwen')) return 128000;
  return 128000;
}

/**
 * Deterministic mixed CJK / ASCII token estimation fallback for local CLIs
 * and OpenAI-compatible gateways that do not return `usage`.
 */
export function estimateTextTokens(text?: string | null): number {
  const s = String(text || '');
  if (!s) return 0;
  let cjkCount = 0;
  let otherCount = 0;
  for (let i = 0; i < s.length; i++) {
    const code = s.charCodeAt(i);
    if (
      (code >= 0x4e00 && code <= 0x9fff) ||
      (code >= 0x3400 && code <= 0x4dbf) ||
      (code >= 0x3000 && code <= 0x303f) ||
      (code >= 0xff00 && code <= 0xffef)
    ) {
      cjkCount += 1;
    } else {
      otherCount += 1;
    }
  }
  // CJK averages ~1.5 chars/token (0.67 token/char); ASCII/code averages ~4 chars/token
  return Math.max(1, Math.ceil(cjkCount * 0.72 + otherCount / 3.8));
}

export function computeContextMeter(params: {
  modelName?: string | null;
  apiUsage?: SessionTokenUsage | null;
  messages: Array<{ role: string; content: string }>;
  contextSummary?: string | null;
}): ContextMeterSnapshot {
  const limitTokens = getModelContextLimit(params.modelName);

  if (params.apiUsage && params.apiUsage.totalTokens > 0) {
    const usedTokens = params.apiUsage.totalTokens;
    const percent = Math.min(100, Math.round((usedTokens / limitTokens) * 100));
    return {
      usedTokens,
      promptTokens: params.apiUsage.promptTokens,
      completionTokens: params.apiUsage.completionTokens,
      limitTokens,
      percent,
      source: params.apiUsage.source || 'api',
      shouldWarnCompact: percent >= COMPACT_WARNING_THRESHOLD_PERCENT,
    };
  }

  let promptTokens = estimateTextTokens(params.contextSummary || '');
  let completionTokens = 0;
  for (const msg of params.messages || []) {
    const est = estimateTextTokens(msg.content);
    if (msg.role === 'assistant') {
      completionTokens += est;
    } else {
      promptTokens += est;
    }
  }
  const usedTokens = promptTokens + completionTokens;
  const percent = limitTokens > 0 ? Math.min(100, Math.round((usedTokens / limitTokens) * 100)) : 0;

  return {
    usedTokens,
    promptTokens,
    completionTokens,
    limitTokens,
    percent,
    source: 'estimated',
    shouldWarnCompact: percent >= COMPACT_WARNING_THRESHOLD_PERCENT,
  };
}

export function formatTokenCount(tokens: number): string {
  const n = Math.max(0, Math.round(tokens || 0));
  if (n >= 1000000) return `${(n / 1000000).toFixed(1)}M`;
  if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
  return String(n);
}
