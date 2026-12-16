import { computed, ref } from 'vue';

export type AppMode = 'study' | 'interview';
export type UpdateProxyMode = 'auto' | 'direct' | 'custom';

const APP_MODE_KEY = 'devnote.app.mode';
const STEALTH_KEY = 'devnote.stealth.mode';
const UPDATE_PROXY_MODE_KEY = 'devnote.update.proxyMode';
const UPDATE_CUSTOM_PROXY_KEY = 'devnote.update.customProxy';

export interface StealthWordPair {
  normal: string;
  stealth: string;
}

export const STEALTH_WORD_PAIRS: StealthWordPair[] = [
  { normal: '备战工作台', stealth: '学习工作台' },
  { normal: '今日总览', stealth: '今日总览' },
  { normal: '项目管理', stealth: '项目管理' },
  { normal: '简历中心', stealth: '个人档案' },
  { normal: '模拟面试', stealth: '技术复盘' },
  { normal: '题库与刷题', stealth: '知识巩固' },
  { normal: '求职管理', stealth: '事项追踪' },
  { normal: '同步到简历', stealth: '同步到档案' },
  { normal: '面试间', stealth: '复盘室' },
  { normal: 'AI 面试官', stealth: 'AI 技术顾问' },
  { normal: '面试官', stealth: '技术顾问' },
  { normal: '面经', stealth: '技术笔记' },
  { normal: '简历', stealth: '档案' },
  { normal: '求职', stealth: '跟进' },
  { normal: '刷题', stealth: '练习' },
  { normal: '面试', stealth: '复盘' },
];

function readInitialAppMode(): AppMode {
  try {
    if (typeof localStorage === 'undefined') return 'interview';
    const saved = localStorage.getItem(APP_MODE_KEY);
    if (saved === 'study' || saved === 'interview') return saved;
    const legacy = localStorage.getItem(STEALTH_KEY);
    if (legacy === '1') return 'study';
  } catch {
    // ignore
  }
  return 'interview';
}

function readProxyMode(): UpdateProxyMode {
  try {
    const v = typeof localStorage !== 'undefined' ? localStorage.getItem(UPDATE_PROXY_MODE_KEY) : null;
    if (v === 'direct' || v === 'custom' || v === 'auto') return v;
  } catch {
    // ignore
  }
  return 'auto';
}

function readCustomProxy(): string {
  try {
    return (typeof localStorage !== 'undefined' && localStorage.getItem(UPDATE_CUSTOM_PROXY_KEY)) || '';
  } catch {
    return '';
  }
}

const appMode = ref<AppMode>(readInitialAppMode());
const stealthMode = computed(() => appMode.value === 'study');
const updateProxyMode = ref<UpdateProxyMode>(readProxyMode());
const updateCustomProxy = ref<string>(readCustomProxy());

function setAppMode(mode: AppMode) {
  appMode.value = mode;
  try {
    localStorage.setItem(APP_MODE_KEY, mode);
    localStorage.setItem(STEALTH_KEY, mode === 'study' ? '1' : '0');
  } catch {
    // ignore
  }
}

function toggleAppMode(): AppMode {
  const next: AppMode = appMode.value === 'study' ? 'interview' : 'study';
  setAppMode(next);
  return next;
}

function setStealthMode(enabled: boolean) {
  setAppMode(enabled ? 'study' : 'interview');
}

function toggleStealthMode(): boolean {
  return toggleAppMode() === 'study';
}

function setUpdateProxyConfig(mode: UpdateProxyMode, customProxy?: string) {
  updateProxyMode.value = mode;
  if (typeof customProxy === 'string') {
    updateCustomProxy.value = customProxy;
  }
  try {
    localStorage.setItem(UPDATE_PROXY_MODE_KEY, mode);
    if (typeof customProxy === 'string') {
      localStorage.setItem(UPDATE_CUSTOM_PROXY_KEY, customProxy);
    }
  } catch {
    // ignore
  }
}

export function maskStealthText(text: string, enabled = stealthMode.value): string {
  if (!enabled || !text) return text;
  let out = text;
  for (const pair of STEALTH_WORD_PAIRS) {
    if (out.includes(pair.normal)) {
      out = out.split(pair.normal).join(pair.stealth);
    }
  }
  return out;
}

export function useStealthStore() {
  const isStudyMode = computed(() => appMode.value === 'study');
  const isInterviewMode = computed(() => appMode.value === 'interview');
  const isStealth = computed(() => appMode.value === 'study');

  function t(normal: string, stealth?: string): string {
    if (appMode.value !== 'study') return normal;
    if (stealth !== undefined) return stealth;
    return maskStealthText(normal, true);
  }

  return {
    appMode,
    isStudyMode,
    isInterviewMode,
    setAppMode,
    toggleAppMode,
    stealthMode,
    isStealth,
    setStealthMode,
    toggleStealthMode,
    t,
    maskStealthText,
    updateProxyMode,
    updateCustomProxy,
    setUpdateProxyConfig,
  };
}
