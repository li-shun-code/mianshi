export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export interface BrowserTestStep {
  id: string;
  action:
    | 'http_request'
    | 'assert_status'
    | 'assert_text'
    | 'assert_selector'
    | 'extract_text'
    | 'wait'
    | 'screenshot';
  selector?: string;
  value?: string;
  method?: 'GET' | 'POST' | 'PUT' | 'DELETE';
  headers?: Record<string, string>;
  body?: string;
}

export interface BrowserTestRecipe {
  id: string;
  name: string;
  url: string;
  steps: BrowserTestStep[];
  updatedAt: string;
}

export interface BrowserStateRecord {
  lastUrl: string;
  bookmarks: Array<{ label: string; url: string }>;
  recipes: BrowserTestRecipe[];
}

export const BUILTIN_BROWSER_STORAGE_KEY = 'mianshi.builtin.browser.v1';

const DEFAULT_BOOKMARKS = [
  { label: 'Vite 本地服务', url: 'http://localhost:5173' },
  { label: 'ls-agent Web 服务', url: 'http://127.0.0.1:19420' },
  { label: 'React / Next 本地', url: 'http://localhost:3000' },
  { label: '后端 API 健康检查', url: 'http://localhost:8080/health' },
];

const DEFAULT_RECIPES: BrowserTestRecipe[] = [
  {
    id: 'recipe-smoke-local',
    name: '本地页面冒烟验收',
    url: 'http://localhost:5173',
    steps: [
      { id: 's1', action: 'assert_status', value: '200' },
      { id: 's2', action: 'assert_selector', selector: '#app' },
      { id: 's3', action: 'extract_text' },
      { id: 's4', action: 'screenshot' },
    ],
    updatedAt: new Date().toISOString(),
  },
];

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function normalizeBrowserUrl(raw: string): { valid: boolean; url: string; reason?: string } {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return { valid: false, url: '', reason: '请输入要访问或测试的网址' };
  const lower = trimmed.toLowerCase();
  if (lower.startsWith('javascript:') || lower.startsWith('file:') || lower.startsWith('data:')) {
    return { valid: false, url: '', reason: '仅允许 http:// 或 https:// 协议地址' };
  }
  const url = /^https?:\/\//i.test(trimmed) ? trimmed : `http://${trimmed}`;
  return { valid: true, url };
}

export function loadBrowserState(storage?: StorageLike): BrowserStateRecord {
  const store = resolveStorage(storage);
  if (!store) {
    return {
      lastUrl: DEFAULT_BOOKMARKS[0].url,
      bookmarks: [...DEFAULT_BOOKMARKS],
      recipes: [...DEFAULT_RECIPES],
    };
  }
  try {
    const raw = store.getItem(BUILTIN_BROWSER_STORAGE_KEY);
    if (!raw) {
      return {
        lastUrl: DEFAULT_BOOKMARKS[0].url,
        bookmarks: [...DEFAULT_BOOKMARKS],
        recipes: [...DEFAULT_RECIPES],
      };
    }
    const parsed = JSON.parse(raw) as Partial<BrowserStateRecord>;
    return {
      lastUrl: typeof parsed.lastUrl === 'string' && parsed.lastUrl ? parsed.lastUrl : DEFAULT_BOOKMARKS[0].url,
      bookmarks: Array.isArray(parsed.bookmarks) && parsed.bookmarks.length ? parsed.bookmarks : [...DEFAULT_BOOKMARKS],
      recipes: Array.isArray(parsed.recipes) && parsed.recipes.length ? parsed.recipes : [...DEFAULT_RECIPES],
    };
  } catch {
    return {
      lastUrl: DEFAULT_BOOKMARKS[0].url,
      bookmarks: [...DEFAULT_BOOKMARKS],
      recipes: [...DEFAULT_RECIPES],
    };
  }
}

export function saveBrowserState(state: BrowserStateRecord, storage?: StorageLike): BrowserStateRecord {
  const store = resolveStorage(storage);
  if (store) {
    try {
      store.setItem(BUILTIN_BROWSER_STORAGE_KEY, JSON.stringify(state));
    } catch {
      // ignore
    }
  }
  return state;
}

export function parseBrowserTestTags(replyText: string): Array<{ url: string; expectText?: string; selector?: string }> {
  const results: Array<{ url: string; expectText?: string; selector?: string }> = [];
  const regex = /<browser_test\s+([^>]+?)\s*\/?>/gi;
  let m: RegExpExecArray | null;
  while ((m = regex.exec(String(replyText || ''))) !== null) {
    const attrs = m[1];
    const urlMatch = /url="([^"]+)"/i.exec(attrs);
    if (!urlMatch) continue;
    const norm = normalizeBrowserUrl(urlMatch[1]);
    if (!norm.valid) continue;
    const expectMatch = /expect="([^"]+)"/i.exec(attrs);
    const selMatch = /selector="([^"]+)"/i.exec(attrs);
    results.push({
      url: norm.url,
      expectText: expectMatch?.[1],
      selector: selMatch?.[1],
    });
  }
  return results;
}
