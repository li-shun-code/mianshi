import { computed, reactive } from 'vue';
import type { StorageLike } from './resumeChatHistory';

export type PluginId = 'resume-studio' | 'mock-interview' | 'knowledge-review';

export interface PluginManifest {
  id: PluginId;
  name: string;
  description: string;
  defaultEnabled: boolean;
  slashCommand: string;
  badge: string;
}

export const OFFICIAL_PLUGINS: PluginManifest[] = [
  {
    id: 'resume-studio',
    name: '简历中心',
    description: '结构化简历工坊、本地项目代码提炼、AI 对话润色与多版本导出。',
    defaultEnabled: false,
    slashCommand: '/resume',
    badge: '求职工具',
  },
  {
    id: 'mock-interview',
    name: '模拟面试 & 求职',
    description: '多角色 AI 面试官语音/文字实战模拟、面试复盘与求职进度追踪。',
    defaultEnabled: false,
    slashCommand: '/interview',
    badge: '求职工具',
  },
  {
    id: 'knowledge-review',
    name: '知识巩固',
    description: '基于资料库与简历出题演练、AI 批改追问与薄弱点复盘。',
    defaultEnabled: false,
    slashCommand: '/review',
    badge: '学习增强',
  },
];

const PLUGIN_STORAGE_KEY = 'mianshi.plugins.enabled.v1';

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

function defaultEnabledMap(): Record<PluginId, boolean> {
  return {
    'resume-studio': false,
    'mock-interview': false,
    'knowledge-review': false,
  };
}

export function loadEnabledPluginMap(storage?: StorageLike): Record<PluginId, boolean> {
  const base = defaultEnabledMap();
  const store = resolveStorage(storage);
  if (!store) return base;
  try {
    const raw = store.getItem(PLUGIN_STORAGE_KEY);
    if (!raw) return base;
    const parsed = JSON.parse(raw) as Partial<Record<PluginId, unknown>> | null;
    if (!parsed || typeof parsed !== 'object') return base;
    for (const p of OFFICIAL_PLUGINS) {
      if (typeof parsed[p.id] === 'boolean') {
        base[p.id] = parsed[p.id] as boolean;
      }
    }
  } catch {
    // ignore corrupt storage
  }
  return base;
}

export function saveEnabledPluginMap(
  map: Record<PluginId, boolean>,
  storage?: StorageLike,
): void {
  const store = resolveStorage(storage);
  if (!store) return;
  try {
    store.setItem(PLUGIN_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // ignore storage errors
  }
}

const reactivePluginState = reactive<Record<PluginId, boolean>>(loadEnabledPluginMap());

export function isPluginEnabled(id: PluginId, storage?: StorageLike): boolean {
  if (storage) {
    return Boolean(loadEnabledPluginMap(storage)[id]);
  }
  return Boolean(reactivePluginState[id]);
}

export function setPluginEnabled(
  id: PluginId,
  enabled: boolean,
  storage?: StorageLike,
): Record<PluginId, boolean> {
  if (storage) {
    const map = loadEnabledPluginMap(storage);
    map[id] = Boolean(enabled);
    saveEnabledPluginMap(map, storage);
    return map;
  }
  reactivePluginState[id] = Boolean(enabled);
  const snapshot: Record<PluginId, boolean> = {
    'resume-studio': reactivePluginState['resume-studio'],
    'mock-interview': reactivePluginState['mock-interview'],
    'knowledge-review': reactivePluginState['knowledge-review'],
  };
  saveEnabledPluginMap(snapshot);
  return snapshot;
}

export function getEnabledPluginIds(storage?: StorageLike): PluginId[] {
  const map = storage ? loadEnabledPluginMap(storage) : reactivePluginState;
  return OFFICIAL_PLUGINS.filter((p) => Boolean(map[p.id])).map((p) => p.id);
}

export function usePluginStore() {
  const enabledPlugins = computed(() =>
    OFFICIAL_PLUGINS.filter((p) => Boolean(reactivePluginState[p.id])),
  );
  const enabledPluginIds = computed<PluginId[]>(() => enabledPlugins.value.map((p) => p.id));

  return {
    plugins: OFFICIAL_PLUGINS,
    state: reactivePluginState,
    enabledPlugins,
    enabledPluginIds,
    isEnabled: (id: PluginId) => Boolean(reactivePluginState[id]),
    setEnabled: (id: PluginId, enabled: boolean) => setPluginEnabled(id, enabled),
  };
}
