import { safeSliceTailUnicode, safeSliceUnicode, sanitizeLoneSurrogates } from './unicodeSanitizer.ts';

export interface CacheFriendlyPromptInput {
  sessionId: string;
  stableSystemCore: string;
  frozenMemoryText?: string;
  skillCatalogText?: string;
  frozenProjectAnchor?: string;
  dynamicModeText?: string;
  handoffContextText?: string;
  userMessage: string;
}

export interface PromptCacheMetrics {
  stablePrefixTokens: number;
  dynamicTailTokens: number;
  totalTurnTokens: number;
  cacheHit: boolean;
  hitCount: number;
  totalTurns: number;
  hitRatePercent: number;
  savedTokens: number;
}

export interface CacheFriendlyPromptResult {
  stablePrefix: string;
  dynamicTail: string;
  fullUserEnvelope: string;
  prefixHash: string;
  metrics: PromptCacheMetrics;
}

interface SessionCacheTracker {
  lastPrefixHash: string;
  hitCount: number;
  totalTurns: number;
  savedTokens: number;
  lastPrefixTokens: number;
}

const sessionTrackers = new Map<string, SessionCacheTracker>();

function hashString(input: string): string {
  let h = 2166136261;
  for (let i = 0; i < input.length; i++) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(16).padStart(8, '0');
}

/**
 * 轻量中英混合 Token 估算（中文约 0.65 token/字，英文/代码约 0.28 token/字符）
 */
export function estimateTokenCount(text: string): number {
  if (!text) return 0;
  let cjk = 0;
  let other = 0;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code >= 0x4e00 && code <= 0x9fff) cjk++;
    else other++;
  }
  return Math.max(1, Math.ceil(cjk * 0.65 + other * 0.28));
}

/**
 * 严格遵循「静态在前、动态在后」原则构建 Prompt，最大化 OpenAI / DeepSeek / Claude 前缀缓存命中率。
 * - 静态前缀 (stablePrefix): 内核规则 + 冻结的 USER.md/MEMORY.md + 轻量 Skill 目录 + 冻结项目学习锚点
 * - 动态后缀 (dynamicTail): 本轮模式/权限提示 + 无感引擎交接包 + 用户当前消息
 */
export function buildCacheFriendlyPrompt(
  input: CacheFriendlyPromptInput,
): CacheFriendlyPromptResult {
  const staticSegments = [
    input.stableSystemCore?.trim(),
    input.frozenMemoryText?.trim(),
    input.skillCatalogText?.trim(),
    input.frozenProjectAnchor?.trim(),
  ].filter((s): s is string => Boolean(s));

  const stablePrefix = staticSegments.join('\n\n');
  const prefixHash = hashString(stablePrefix);
  const stablePrefixTokens = estimateTokenCount(stablePrefix);

  const dynamicSegments = [
    input.dynamicModeText?.trim(),
    input.handoffContextText?.trim(),
    input.userMessage.trim(),
  ].filter((s): s is string => Boolean(s));

  const dynamicTail = dynamicSegments.join('\n\n');
  const dynamicTailTokens = estimateTokenCount(dynamicTail);
  const totalTurnTokens = stablePrefixTokens + dynamicTailTokens;

  const key = input.sessionId || 'default';
  const prev = sessionTrackers.get(key) || {
    lastPrefixHash: '',
    hitCount: 0,
    totalTurns: 0,
    savedTokens: 0,
    lastPrefixTokens: 0,
  };

  const cacheHit = Boolean(prev.lastPrefixHash && prev.lastPrefixHash === prefixHash);
  const nextTotalTurns = prev.totalTurns + 1;
  const nextHitCount = prev.hitCount + (cacheHit ? 1 : 0);
  // 前缀缓存命中通常可节省 ~75%-90% 重复输入成本，保守按 80% 计入节省 Token
  const turnSaved = cacheHit ? Math.round(stablePrefixTokens * 0.8) : 0;
  const nextSavedTokens = prev.savedTokens + turnSaved;

  sessionTrackers.set(key, {
    lastPrefixHash: prefixHash,
    hitCount: nextHitCount,
    totalTurns: nextTotalTurns,
    savedTokens: nextSavedTokens,
    lastPrefixTokens: stablePrefixTokens,
  });

  const hitRatePercent =
    nextTotalTurns <= 1
      ? 0
      : Math.round((nextHitCount / (nextTotalTurns - 1)) * 100);

  return {
    stablePrefix,
    dynamicTail,
    fullUserEnvelope: dynamicTail,
    prefixHash,
    metrics: {
      stablePrefixTokens,
      dynamicTailTokens,
      totalTurnTokens,
      cacheHit,
      hitCount: nextHitCount,
      totalTurns: nextTotalTurns,
      hitRatePercent,
      savedTokens: nextSavedTokens,
    },
  };
}

export function getSessionCacheStats(sessionId: string): PromptCacheMetrics {
  const prev = sessionTrackers.get(sessionId || 'default');
  if (!prev) {
    return {
      stablePrefixTokens: 0,
      dynamicTailTokens: 0,
      totalTurnTokens: 0,
      cacheHit: false,
      hitCount: 0,
      totalTurns: 0,
      hitRatePercent: 0,
      savedTokens: 0,
    };
  }
  return {
    stablePrefixTokens: prev.lastPrefixTokens,
    dynamicTailTokens: 0,
    totalTurnTokens: prev.lastPrefixTokens,
    cacheHit: prev.hitCount > 0,
    hitCount: prev.hitCount,
    totalTurns: prev.totalTurns,
    hitRatePercent:
      prev.totalTurns <= 1 ? 0 : Math.round((prev.hitCount / (prev.totalTurns - 1)) * 100),
    savedTokens: prev.savedTokens,
  };
}

export function resetSessionCacheStats(sessionId?: string): void {
  if (sessionId) {
    sessionTrackers.delete(sessionId);
  } else {
    sessionTrackers.clear();
  }
}

/**
 * 超长工具输出/文件片段头尾智能截断，防止单次工具结果撑爆上下文窗口
 */
export function truncateToolOutput(text: string, maxChars = 4000): string {
  const raw = sanitizeLoneSurrogates(String(text || ''));
  if (raw.length <= maxChars) return raw;
  const headLen = Math.floor(maxChars * 0.65);
  const tailLen = Math.floor(maxChars * 0.25);
  const head = safeSliceUnicode(raw, headLen);
  const tail = safeSliceTailUnicode(raw, tailLen);
  const omitted = Math.max(0, raw.length - head.length - tail.length);
  return `${head}\n\n... [中间已截断 ${omitted} 字符以节省 Token] ...\n\n${tail}`;
}
