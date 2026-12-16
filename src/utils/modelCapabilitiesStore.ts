import { tauriApi } from '../api/tauri';

export type ThinkingLevel = 'off' | 'low' | 'medium' | 'high';

export interface ModelCapabilityConfig {
  contextWindow: number;
  maxOutputTokens?: number;
  supportsVision: boolean;
  supportsThinking: boolean;
  thinkingLevel: ThinkingLevel;
  customized?: boolean;
}

export const MODEL_CAPABILITIES_STORAGE_KEY = 'mianshi.model.capabilities.v1';

export const CONTEXT_WINDOW_PRESETS: Array<{ label: string; value: number }> = [
  { label: '32K', value: 32000 },
  { label: '64K', value: 64000 },
  { label: '128K', value: 128000 },
  { label: '200K', value: 200000 },
  { label: '256K', value: 256000 },
  { label: '512K', value: 512000 },
  { label: '1M', value: 1000000 },
];

export const THINKING_LEVEL_OPTIONS: Array<{ value: ThinkingLevel; label: string; hint: string }> = [
  { value: 'off', label: '关闭', hint: '最快响应，不开启深度推理' },
  { value: 'low', label: '低', hint: '轻量推理，适合常规问答与改写' },
  { value: 'medium', label: '中', hint: '均衡深度与速度（推荐）' },
  { value: 'high', label: '高', hint: '深度推理，适合复杂架构与排障' },
];

function normalizeKey(providerId: number | string | null | undefined, modelName?: string | null): string {
  const pid = providerId === null || providerId === undefined ? 'default' : String(providerId).trim();
  const model = String(modelName || '').trim().toLowerCase() || '__default__';
  return `${pid}::${model}`;
}

export function normalizeThinkingLevel(raw: unknown, fallback: ThinkingLevel = 'off'): ThinkingLevel {
  const s = String(raw || '').trim().toLowerCase();
  if (s === 'off' || s === 'low' || s === 'medium' || s === 'high') {
    return s;
  }
  return fallback;
}

export function inferModelCapabilityPreset(modelName?: string | null): ModelCapabilityConfig {
  const m = String(modelName || '').trim().toLowerCase();

  // Gemini 2.5 / 2.0 / 1.5
  if (m.includes('gemini-2.5') || m.includes('gemini-2-5') || m.includes('gemini-3')) {
    return {
      contextWindow: 1000000,
      maxOutputTokens: 65536,
      supportsVision: true,
      supportsThinking: true,
      thinkingLevel: 'medium',
      customized: false,
    };
  }
  if (m.includes('gemini-2.0') || m.includes('gemini-1.5') || m.includes('gemini-pro')) {
    return {
      contextWindow: 1000000,
      maxOutputTokens: 8192,
      supportsVision: true,
      supportsThinking: m.includes('thinking'),
      thinkingLevel: m.includes('thinking') ? 'medium' : 'off',
      customized: false,
    };
  }

  // Anthropic Claude 4 / 3.7 / 3.5
  if (
    m.includes('claude-4') ||
    m.includes('claude-sonnet-4') ||
    m.includes('claude-opus-4') ||
    m.includes('claude-3-7') ||
    m.includes('claude-3.7')
  ) {
    return {
      contextWindow: 200000,
      maxOutputTokens: 16384,
      supportsVision: true,
      supportsThinking: true,
      thinkingLevel: 'medium',
      customized: false,
    };
  }
  if (m.includes('claude-3-5') || m.includes('claude-3.5') || m.includes('claude')) {
    return {
      contextWindow: 200000,
      maxOutputTokens: 8192,
      supportsVision: true,
      supportsThinking: false,
      thinkingLevel: 'off',
      customized: false,
    };
  }

  // OpenAI o1 / o3 / o4 reasoning series
  if (/(^|\/|-)(o1|o3|o4)($|-|_)/.test(m)) {
    return {
      contextWindow: 200000,
      maxOutputTokens: 32768,
      supportsVision: true,
      supportsThinking: true,
      thinkingLevel: 'medium',
      customized: false,
    };
  }

  // OpenAI GPT-5 / GPT-4.1 / GPT-4o
  if (m.includes('gpt-5')) {
    return {
      contextWindow: 400000,
      maxOutputTokens: 32768,
      supportsVision: true,
      supportsThinking: true,
      thinkingLevel: 'medium',
      customized: false,
    };
  }
  if (m.includes('gpt-4.1')) {
    return {
      contextWindow: 1000000,
      maxOutputTokens: 32768,
      supportsVision: true,
      supportsThinking: false,
      thinkingLevel: 'off',
      customized: false,
    };
  }
  if (m.includes('gpt-4o') || m.includes('gpt-4-vision') || m.includes('gpt-4-turbo')) {
    return {
      contextWindow: 128000,
      maxOutputTokens: 16384,
      supportsVision: true,
      supportsThinking: false,
      thinkingLevel: 'off',
      customized: false,
    };
  }

  // DeepSeek R1 / Reasoner / V3 / Chat
  if (m.includes('deepseek-r1') || m.includes('deepseek-reasoner') || m.includes('r1')) {
    return {
      contextWindow: 128000,
      maxOutputTokens: 16384,
      supportsVision: false,
      supportsThinking: true,
      thinkingLevel: 'medium',
      customized: false,
    };
  }
  if (m.includes('deepseek')) {
    return {
      contextWindow: 128000,
      maxOutputTokens: 8192,
      supportsVision: false,
      supportsThinking: false,
      thinkingLevel: 'off',
      customized: false,
    };
  }

  // Qwen / QwQ / GLM / Kimi / Moonshot
  if (m.includes('qwq') || m.includes('qwen3') || m.includes('qwen-3')) {
    return {
      contextWindow: 128000,
      maxOutputTokens: 16384,
      supportsVision: m.includes('vl') || m.includes('omni'),
      supportsThinking: true,
      thinkingLevel: 'medium',
      customized: false,
    };
  }
  if (m.includes('vl') || m.includes('vision') || m.includes('glm-4v') || m.includes('omni')) {
    return {
      contextWindow: 128000,
      maxOutputTokens: 8192,
      supportsVision: true,
      supportsThinking: false,
      thinkingLevel: 'off',
      customized: false,
    };
  }
  if (m.includes('kimi') || m.includes('moonshot')) {
    return {
      contextWindow: 200000,
      maxOutputTokens: 8192,
      supportsVision: m.includes('k2') || m.includes('vl'),
      supportsThinking: m.includes('thinking') || m.includes('k1.5'),
      thinkingLevel: m.includes('thinking') || m.includes('k1.5') ? 'medium' : 'off',
      customized: false,
    };
  }

  // Safe universal fallback
  return {
    contextWindow: 128000,
    maxOutputTokens: 8192,
    supportsVision: false,
    supportsThinking: false,
    thinkingLevel: 'off',
    customized: false,
  };
}

function readAllOverrides(): Record<string, ModelCapabilityConfig> {
  try {
    const raw = localStorage.getItem(MODEL_CAPABILITIES_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {};
    return parsed as Record<string, ModelCapabilityConfig>;
  } catch {
    return {};
  }
}

function persistOverrides(map: Record<string, ModelCapabilityConfig>): void {
  const serialized = JSON.stringify(map);
  try {
    localStorage.setItem(MODEL_CAPABILITIES_STORAGE_KEY, serialized);
  } catch {
    // ignore quota errors
  }
  if (typeof window !== 'undefined' && typeof window.dispatchEvent === 'function') {
    try {
      window.dispatchEvent(new CustomEvent('devnote:model-capabilities-updated', { detail: map }));
    } catch {
      // ignore
    }
  }
  try {
    void tauriApi.syncWebKvSet({ [MODEL_CAPABILITIES_STORAGE_KEY]: serialized }).catch(() => {});
  } catch {
    // ignore in non-runtime test environments
  }
}

export function listModelCapabilityOverrides(): Record<string, ModelCapabilityConfig> {
  return readAllOverrides();
}

export function getEffectiveModelCapability(
  providerId: number | string | null | undefined,
  modelName?: string | null,
): ModelCapabilityConfig {
  const preset = inferModelCapabilityPreset(modelName);
  const key = normalizeKey(providerId, modelName);
  const overrides = readAllOverrides();
  const saved = overrides[key];
  if (!saved) {
    return preset;
  }
  const contextWindow = Math.max(4000, Math.round(Number(saved.contextWindow) || preset.contextWindow));
  const maxOutputTokens =
    saved.maxOutputTokens !== undefined && Number(saved.maxOutputTokens) > 0
      ? Math.round(Number(saved.maxOutputTokens))
      : preset.maxOutputTokens;
  const supportsVision = typeof saved.supportsVision === 'boolean' ? saved.supportsVision : preset.supportsVision;
  const supportsThinking =
    typeof saved.supportsThinking === 'boolean' ? saved.supportsThinking : preset.supportsThinking;
  const thinkingLevel = supportsThinking
    ? normalizeThinkingLevel(saved.thinkingLevel, preset.thinkingLevel === 'off' ? 'medium' : preset.thinkingLevel)
    : 'off';

  return {
    contextWindow,
    maxOutputTokens,
    supportsVision,
    supportsThinking,
    thinkingLevel,
    customized: true,
  };
}

export function saveModelCapabilityOverride(
  providerId: number | string | null | undefined,
  modelName: string | null | undefined,
  patch: Partial<ModelCapabilityConfig>,
): ModelCapabilityConfig {
  const key = normalizeKey(providerId, modelName);
  const current = getEffectiveModelCapability(providerId, modelName);
  const supportsThinking =
    typeof patch.supportsThinking === 'boolean' ? patch.supportsThinking : current.supportsThinking;
  const next: ModelCapabilityConfig = {
    contextWindow: Math.max(4000, Math.round(Number(patch.contextWindow ?? current.contextWindow) || 128000)),
    maxOutputTokens:
      patch.maxOutputTokens !== undefined
        ? Number(patch.maxOutputTokens) > 0
          ? Math.round(Number(patch.maxOutputTokens))
          : undefined
        : current.maxOutputTokens,
    supportsVision: typeof patch.supportsVision === 'boolean' ? patch.supportsVision : current.supportsVision,
    supportsThinking,
    thinkingLevel: supportsThinking
      ? normalizeThinkingLevel(patch.thinkingLevel ?? current.thinkingLevel, 'medium')
      : 'off',
    customized: true,
  };
  const overrides = readAllOverrides();
  overrides[key] = next;
  persistOverrides(overrides);
  return next;
}

export function resetModelCapabilityOverride(
  providerId: number | string | null | undefined,
  modelName?: string | null,
): ModelCapabilityConfig {
  const key = normalizeKey(providerId, modelName);
  const overrides = readAllOverrides();
  if (key in overrides) {
    delete overrides[key];
    persistOverrides(overrides);
  }
  return inferModelCapabilityPreset(modelName);
}

export function formatContextWindowLabel(tokens: number): string {
  const n = Math.max(0, Math.round(Number(tokens) || 0));
  if (n >= 1000000) {
    const m = n / 1000000;
    return Number.isInteger(m) ? `${m}M` : `${m.toFixed(1)}M`;
  }
  if (n >= 1000) {
    // 32768 -> 32K, 128000 -> 128K, 200000 -> 200K
    if (n % 1024 === 0 && n % 1000 !== 0) {
      return `${Math.round(n / 1024)}K`;
    }
    return `${Math.round(n / 1000)}K`;
  }
  return `${n}`;
}
