export interface ThemePalette {
  id: string;
  name: string;
  description: string;
  builtIn?: boolean;
  isDark: boolean;
  primary: string;
  pageBg: string;
  surfaceBg: string;
  sidebarBg: string;
  textPrimary: string;
  borderColor: string;
  radius: number;
  fontScale: number;
}

export interface ThemeStoreState {
  activeThemeId: string;
  customThemes: ThemePalette[];
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem?(key: string): void;
}

const STORAGE_KEY = 'devnote.theme.v1';

export const BUILTIN_THEMES: ThemePalette[] = [
  {
    id: 'slate-steel',
    name: '护眼钢蓝（默认）',
    description: '低饱和度柔灰底色 + 沉静钢蓝强调色，适合长时间编码与阅读',
    builtIn: true,
    isDark: false,
    primary: '#336699',
    pageBg: '#F7F8FA',
    surfaceBg: '#FFFFFF',
    sidebarBg: '#FFFFFF',
    textPrimary: '#1E293B',
    borderColor: '#E5E7EB',
    radius: 10,
    fontScale: 100,
  },
  {
    id: 'warm-paper',
    name: '暖纸阅读',
    description: '纸感米白底色 + 温润琥珀棕强调色，减少蓝光疲劳',
    builtIn: true,
    isDark: false,
    primary: '#9A5B25',
    pageBg: '#F6F2EA',
    surfaceBg: '#FFFDF9',
    sidebarBg: '#FBF7EF',
    textPrimary: '#2B251F',
    borderColor: '#E5DDD0',
    radius: 10,
    fontScale: 100,
  },
  {
    id: 'forest-mint',
    name: '森系薄荷',
    description: '清透浅青底色 + 松林墨绿强调色，专注清新不刺眼',
    builtIn: true,
    isDark: false,
    primary: '#2B7A62',
    pageBg: '#F2F7F5',
    surfaceBg: '#FFFFFF',
    sidebarBg: '#F7FBF9',
    textPrimary: '#183029',
    borderColor: '#D8E7E1',
    radius: 12,
    fontScale: 100,
  },
  {
    id: 'graphite-dusk',
    name: '石墨夜读',
    description: '深邃石墨夜色 + 柔亮海蓝强调色，适合夜间深度开发',
    builtIn: true,
    isDark: true,
    primary: '#5E92C6',
    pageBg: '#111827',
    surfaceBg: '#1B2432',
    sidebarBg: '#151D2B',
    textPrimary: '#E5ECF4',
    borderColor: '#2B374B',
    radius: 10,
    fontScale: 100,
  },
];

function getStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis) {
    return globalThis.localStorage;
  }
  return null;
}

export function normalizeHex(hex: string, fallback: string): string {
  const cleaned = String(hex || '').trim();
  if (/^#[0-9a-fA-F]{6}$/.test(cleaned)) {
    return cleaned.toUpperCase();
  }
  if (/^#[0-9a-fA-F]{3}$/.test(cleaned)) {
    const r = cleaned[1];
    const g = cleaned[2];
    const b = cleaned[3];
    return `#${r}${r}${g}${g}${b}${b}`.toUpperCase();
  }
  return fallback;
}

export function mixHexColor(hex1: string, hex2: string, weight2: number): string {
  const w = Math.max(0, Math.min(1, weight2));
  const c1 = normalizeHex(hex1, '#336699');
  const c2 = normalizeHex(hex2, '#FFFFFF');
  const r1 = parseInt(c1.slice(1, 3), 16);
  const g1 = parseInt(c1.slice(3, 5), 16);
  const b1 = parseInt(c1.slice(5, 7), 16);
  const r2 = parseInt(c2.slice(1, 3), 16);
  const g2 = parseInt(c2.slice(3, 5), 16);
  const b2 = parseInt(c2.slice(5, 7), 16);
  const r = Math.round(r1 * (1 - w) + r2 * w);
  const g = Math.round(g1 * (1 - w) + g2 * w);
  const b = Math.round(b1 * (1 - w) + b2 * w);
  return `#${r.toString(16).padStart(2, '0')}${g.toString(16).padStart(2, '0')}${b.toString(16).padStart(2, '0')}`.toUpperCase();
}

export function sanitizeThemePalette(input: Partial<ThemePalette>): ThemePalette {
  const base = BUILTIN_THEMES[0];
  const radiusRaw = Number(input.radius ?? base.radius);
  const fontRaw = Number(input.fontScale ?? base.fontScale);
  return {
    id: String(input.id || `custom-${Date.now()}`).trim() || `custom-${Date.now()}`,
    name: String(input.name || '自定义主题').trim().slice(0, 32) || '自定义主题',
    description: String(input.description || '用户自定义配色方案').trim().slice(0, 80),
    builtIn: Boolean(input.builtIn),
    isDark: Boolean(input.isDark),
    primary: normalizeHex(input.primary || '', base.primary),
    pageBg: normalizeHex(input.pageBg || '', base.pageBg),
    surfaceBg: normalizeHex(input.surfaceBg || '', base.surfaceBg),
    sidebarBg: normalizeHex(input.sidebarBg || '', base.sidebarBg),
    textPrimary: normalizeHex(input.textPrimary || '', base.textPrimary),
    borderColor: normalizeHex(input.borderColor || '', base.borderColor),
    radius: Number.isFinite(radiusRaw) ? Math.max(4, Math.min(20, Math.round(radiusRaw))) : base.radius,
    fontScale: Number.isFinite(fontRaw) ? Math.max(85, Math.min(120, Math.round(fontRaw))) : base.fontScale,
  };
}

export function loadThemeState(storage?: StorageLike): ThemeStoreState {
  const s = getStorage(storage);
  if (!s) {
    return { activeThemeId: BUILTIN_THEMES[0].id, customThemes: [] };
  }
  try {
    const raw = s.getItem(STORAGE_KEY);
    if (!raw) return { activeThemeId: BUILTIN_THEMES[0].id, customThemes: [] };
    const parsed = JSON.parse(raw) as Partial<ThemeStoreState>;
    const customThemes = Array.isArray(parsed.customThemes)
      ? parsed.customThemes.map((t) => sanitizeThemePalette({ ...t, builtIn: false }))
      : [];
    const activeThemeId = String(parsed.activeThemeId || BUILTIN_THEMES[0].id);
    const exists =
      BUILTIN_THEMES.some((t) => t.id === activeThemeId) ||
      customThemes.some((t) => t.id === activeThemeId);
    return {
      activeThemeId: exists ? activeThemeId : BUILTIN_THEMES[0].id,
      customThemes,
    };
  } catch {
    return { activeThemeId: BUILTIN_THEMES[0].id, customThemes: [] };
  }
}

function persistThemeState(state: ThemeStoreState, storage?: StorageLike): void {
  const s = getStorage(storage);
  if (!s) return;
  try {
    s.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    // ignore quota error
  }
}

export function listAllThemes(storage?: StorageLike): ThemePalette[] {
  const state = loadThemeState(storage);
  return [...BUILTIN_THEMES, ...state.customThemes];
}

export function getActiveTheme(storage?: StorageLike): ThemePalette {
  const state = loadThemeState(storage);
  return (
    listAllThemes(storage).find((t) => t.id === state.activeThemeId) ||
    BUILTIN_THEMES[0]
  );
}

export function setActiveTheme(themeId: string, storage?: StorageLike): ThemePalette {
  const state = loadThemeState(storage);
  const all = [...BUILTIN_THEMES, ...state.customThemes];
  const target = all.find((t) => t.id === themeId) || BUILTIN_THEMES[0];
  persistThemeState({ ...state, activeThemeId: target.id }, storage);
  return target;
}

export function upsertCustomTheme(
  input: Partial<ThemePalette>,
  storage?: StorageLike,
): { state: ThemeStoreState; saved: ThemePalette } {
  const state = loadThemeState(storage);
  const sanitized = sanitizeThemePalette({
    ...input,
    builtIn: false,
    id:
      input.id && !BUILTIN_THEMES.some((b) => b.id === input.id)
        ? input.id
        : `custom-${Date.now()}`,
  });
  const idx = state.customThemes.findIndex((t) => t.id === sanitized.id);
  const nextCustom = [...state.customThemes];
  if (idx >= 0) {
    nextCustom[idx] = sanitized;
  } else {
    nextCustom.push(sanitized);
  }
  const nextState: ThemeStoreState = {
    activeThemeId: sanitized.id,
    customThemes: nextCustom,
  };
  persistThemeState(nextState, storage);
  return { state: nextState, saved: sanitized };
}

export function deleteCustomTheme(themeId: string, storage?: StorageLike): ThemeStoreState {
  const state = loadThemeState(storage);
  const nextCustom = state.customThemes.filter((t) => t.id !== themeId);
  const nextActive = state.activeThemeId === themeId ? BUILTIN_THEMES[0].id : state.activeThemeId;
  const nextState: ThemeStoreState = { activeThemeId: nextActive, customThemes: nextCustom };
  persistThemeState(nextState, storage);
  return nextState;
}

const LAST_LIGHT_THEME_KEY = 'devnote.theme.lastLightId';

export function toggleLightDarkTheme(storage?: StorageLike): ThemePalette {
  const s = getStorage(storage);
  const current = getActiveTheme(storage);
  if (!current.isDark) {
    if (s) {
      try {
        s.setItem(LAST_LIGHT_THEME_KEY, current.id);
      } catch {
        // ignore
      }
    }
    const darkTheme = listAllThemes(storage).find((t) => t.isDark) || BUILTIN_THEMES[3];
    return setActiveTheme(darkTheme.id, storage);
  }
  const preferredLightId = s?.getItem(LAST_LIGHT_THEME_KEY) || BUILTIN_THEMES[0].id;
  const lightTheme =
    listAllThemes(storage).find((t) => !t.isDark && t.id === preferredLightId) ||
    listAllThemes(storage).find((t) => !t.isDark) ||
    BUILTIN_THEMES[0];
  return setActiveTheme(lightTheme.id, storage);
}

export function resetToDefaultTheme(storage?: StorageLike): ThemePalette {
  return setActiveTheme(BUILTIN_THEMES[0].id, storage);
}

export function computeThemeCssVars(theme: ThemePalette): Record<string, string> {
  const mixTarget = theme.isDark ? '#111827' : '#FFFFFF';
  const darkTarget = theme.isDark ? '#FFFFFF' : '#0F172A';
  return {
    '--el-color-primary': theme.primary,
    '--el-color-primary-light-3': mixHexColor(theme.primary, mixTarget, 0.3),
    '--el-color-primary-light-5': mixHexColor(theme.primary, mixTarget, 0.5),
    '--el-color-primary-light-7': mixHexColor(theme.primary, mixTarget, 0.7),
    '--el-color-primary-light-8': mixHexColor(theme.primary, mixTarget, 0.8),
    '--el-color-primary-light-9': mixHexColor(theme.primary, mixTarget, 0.9),
    '--el-color-primary-dark-2': mixHexColor(theme.primary, darkTarget, 0.2),
    '--el-border-radius-base': `${theme.radius}px`,
    '--el-border-radius-small': `${Math.max(4, theme.radius - 2)}px`,
    '--devnote-accent': theme.primary,
    '--devnote-page-bg': theme.pageBg,
    '--devnote-surface-bg': theme.surfaceBg,
    '--devnote-sidebar-bg': theme.sidebarBg,
    '--devnote-text-primary': theme.textPrimary,
    '--devnote-border-color': theme.borderColor,
    '--devnote-font-scale': `${theme.fontScale}%`,
    '--cx-bg': theme.pageBg,
    '--cx-surface': theme.surfaceBg,
    '--cx-sidebar': theme.sidebarBg,
    '--cx-border': theme.borderColor,
    '--cx-text': theme.textPrimary,
    '--cx-accent': theme.primary,
  };
}

export function applyThemeToDocument(theme: ThemePalette): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const vars = computeThemeCssVars(theme);
  for (const [k, v] of Object.entries(vars)) {
    root.style.setProperty(k, v);
  }
  root.classList.toggle('devnote-dark', theme.isDark);
  root.dataset.devnoteTheme = theme.id;
}
