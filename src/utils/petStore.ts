export type PetPersonaId = 'shiba' | 'tabby' | 'inkblob';
export type PetMood = 'idle' | 'working' | 'celebrating' | 'error' | 'happy';

export interface PetPersonaMeta {
  id: PetPersonaId;
  name: string;
  species: string;
  tagline: string;
  idleQuotes: string[];
  petReplies: string[];
  workingQuotes: string[];
  celebrateQuotes: string[];
}

export interface PetConfig {
  enabled: boolean;
  minimized: boolean;
  personaId: PetPersonaId;
  petName: string;
  desktopNotifications: boolean;
  idleChatter: boolean;
  position: { x: number; y: number } | null;
}

export interface PetTaskItem {
  taskId: string;
  title: string;
  detail?: string;
  startedAt: number;
}

export interface PetTaskEvent {
  type: 'start' | 'progress' | 'complete' | 'error';
  taskId: string;
  title: string;
  detail?: string;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem?(key: string): void;
}

const STORAGE_KEY = 'devnote.pet.config.v1';
export const PET_TASK_EVENT_NAME = 'devnote:pet-task-event';

export const PET_PERSONAS: PetPersonaMeta[] = [
  {
    id: 'shiba',
    name: '旺财',
    species: '代码柴犬',
    tagline: '元气满满的编码搭档，任务跑完第一时间摇尾巴报喜',
    idleQuotes: [
      '汪！今天也要写出零 Bug 的优雅代码呀~',
      '记得喝口水，伸个懒腰再继续写！',
      '输入 /team 可以叫多引擎小队一起干活哦',
      '我在帮你盯着后台任务呢，放心写代码吧！',
      '摸摸我的头，说不定灵感就来了~',
    ],
    petReplies: [
      '汪呜~ 好舒服！代码运势 +100！',
      '尾巴摇成螺旋桨啦，随时准备帮你跑任务！',
      '嘿嘿，今天也是被夸奖的好柴犬~',
    ],
    workingQuotes: [
      '耳朵竖起来了，正在紧盯任务进度…',
      '冲呀冲呀，马上就能交卷啦！',
    ],
    celebrateQuotes: [
      '汪！任务搞定啦，快来看看结果吧！',
      '大功告成！给你比个大大的爪印赞！',
    ],
  },
  {
    id: 'tabby',
    name: '橘座',
    species: '赛博橘猫',
    tagline: '慵懒软萌但从不漏报任务状态的小橘猫',
    idleQuotes: [
      '喵~ 键盘暖暖的，适合趴在旁边看你写代码',
      '刚才是不是忘了提交代码？本喵帮你记着呢',
      '护眼主题配橘猫，干活效率翻倍喵~',
      '没事的时候点我一下，给你表演翻肚皮！',
      '有耗时任务就交给我盯着，完成叫你喵~',
    ],
    petReplies: [
      '呼噜呼噜~ 下巴挠得刚刚好喵！',
      '喵呜！看在你这么温柔的份上，送你一个好运 Buff~',
      '蹭蹭你的鼠标指针，继续加油呀！',
    ],
    workingQuotes: [
      '本喵正盯着终端输出呢，别急喵…',
      '爪子在疯狂敲进度条中…',
    ],
    celebrateQuotes: [
      '喵！任务圆满收工啦，快夸夸本喵！',
      '叮咚~ 你的任务完成了，顺便休息一分钟吧喵~',
    ],
  },
  {
    id: 'inkblob',
    name: '小墨',
    species: '极简墨宝',
    tagline: '安静克制的钢蓝小精灵，专注播报任务与轻互动',
    idleQuotes: [
      '一切平稳运行中，随时待命。',
      '试试右上角或侧栏「主题与外观」换个护眼配色吧。',
      'Prompt 缓存命中率越高，响应越省 Token 哦。',
      '戳我一下，给你眨个眼 ✨',
    ],
    petReplies: [
      '收到轻拍！状态已刷新为满格元气 ✨',
      '微微晃动中~ 很高兴陪你一起工作。',
      '嘀嘀~ 电量 100%，继续并肩作战！',
    ],
    workingQuotes: [
      '后台任务执行中，完成后立即通知你…',
      '正在持续追踪任务状态…',
    ],
    celebrateQuotes: [
      '任务已完成，已为你送上桌面通知。',
      '执行顺利完成，可随时查看结果。',
    ],
  },
];

export const DEFAULT_PET_CONFIG: PetConfig = {
  enabled: false,
  minimized: false,
  personaId: 'shiba',
  petName: '旺财',
  desktopNotifications: true,
  idleChatter: true,
  position: null,
};

function getStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis) {
    return globalThis.localStorage;
  }
  return null;
}

export function getPetPersona(id: PetPersonaId): PetPersonaMeta {
  return PET_PERSONAS.find((p) => p.id === id) || PET_PERSONAS[0];
}

export function loadPetConfig(storage?: StorageLike): PetConfig {
  const s = getStorage(storage);
  if (!s) return { ...DEFAULT_PET_CONFIG };
  try {
    const raw = s.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULT_PET_CONFIG };
    const parsed = JSON.parse(raw) as Partial<PetConfig>;
    const personaId: PetPersonaId =
      parsed.personaId === 'tabby' || parsed.personaId === 'inkblob' ? parsed.personaId : 'shiba';
    const pos =
      parsed.position &&
      typeof parsed.position.x === 'number' &&
      typeof parsed.position.y === 'number' &&
      Number.isFinite(parsed.position.x) &&
      Number.isFinite(parsed.position.y)
        ? { x: parsed.position.x, y: parsed.position.y }
        : null;
    return {
      enabled: parsed.enabled ?? DEFAULT_PET_CONFIG.enabled,
      minimized: Boolean(parsed.minimized),
      personaId,
      petName: String(parsed.petName || getPetPersona(personaId).name).trim().slice(0, 16) || getPetPersona(personaId).name,
      desktopNotifications: parsed.desktopNotifications !== false,
      idleChatter: parsed.idleChatter !== false,
      position: pos,
    };
  } catch {
    return { ...DEFAULT_PET_CONFIG };
  }
}

export function savePetConfig(patch: Partial<PetConfig>, storage?: StorageLike): PetConfig {
  const current = loadPetConfig(storage);
  const next: PetConfig = {
    ...current,
    ...patch,
  };
  const s = getStorage(storage);
  if (s) {
    try {
      s.setItem(STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore quota error
    }
  }
  return next;
}

export function pickCuteIdleQuote(personaId: PetPersonaId, seed?: number): string {
  const persona = getPetPersona(personaId);
  const list = persona.idleQuotes;
  const idx = typeof seed === 'number' ? Math.abs(seed) % list.length : Math.floor(Math.random() * list.length);
  return list[idx] || list[0];
}

export function pickPetInteractionReply(personaId: PetPersonaId, seed?: number): string {
  const persona = getPetPersona(personaId);
  const list = persona.petReplies;
  const idx = typeof seed === 'number' ? Math.abs(seed) % list.length : Math.floor(Math.random() * list.length);
  return list[idx] || list[0];
}

export function pickCelebrateQuote(personaId: PetPersonaId, seed?: number): string {
  const persona = getPetPersona(personaId);
  const list = persona.celebrateQuotes;
  const idx = typeof seed === 'number' ? Math.abs(seed) % list.length : Math.floor(Math.random() * list.length);
  return list[idx] || list[0];
}

export function reducePetTaskState(
  activeTasks: PetTaskItem[],
  event: PetTaskEvent,
): { activeTasks: PetTaskItem[]; mood: PetMood; bannerText: string } {
  const filtered = activeTasks.filter((t) => t.taskId !== event.taskId);
  if (event.type === 'start' || event.type === 'progress') {
    const existing = activeTasks.find((t) => t.taskId === event.taskId);
    const updated: PetTaskItem = {
      taskId: event.taskId,
      title: event.title,
      detail: event.detail,
      startedAt: existing?.startedAt || Date.now(),
    };
    const nextList = [...filtered, updated];
    const banner = event.detail ? `${event.title} · ${event.detail}` : `正在执行：${event.title}`;
    return { activeTasks: nextList, mood: 'working', bannerText: banner };
  }
  if (event.type === 'complete') {
    const banner = event.detail ? `已完成：${event.title}（${event.detail}）` : `已完成：${event.title}`;
    return {
      activeTasks: filtered,
      mood: filtered.length > 0 ? 'working' : 'celebrating',
      bannerText: banner,
    };
  }
  const banner = event.detail ? `任务异常：${event.title}（${event.detail}）` : `任务异常：${event.title}`;
  return {
    activeTasks: filtered,
    mood: filtered.length > 0 ? 'working' : 'error',
    bannerText: banner,
  };
}

export function emitPetTaskEvent(event: PetTaskEvent): void {
  if (typeof window === 'undefined') return;
  window.dispatchEvent(new CustomEvent<PetTaskEvent>(PET_TASK_EVENT_NAME, { detail: event }));
}

export function subscribePetTaskEvents(handler: (event: PetTaskEvent) => void): () => void {
  if (typeof window === 'undefined') return () => {};
  const listener = (e: Event) => {
    const ce = e as CustomEvent<PetTaskEvent>;
    if (ce.detail && ce.detail.taskId) {
      handler(ce.detail);
    }
  };
  window.addEventListener(PET_TASK_EVENT_NAME, listener);
  return () => window.removeEventListener(PET_TASK_EVENT_NAME, listener);
}

export async function triggerDesktopNotification(title: string, body: string): Promise<boolean> {
  if (typeof window === 'undefined' || !('Notification' in window)) {
    return false;
  }
  try {
    if (Notification.permission === 'granted') {
      new Notification(title, { body, silent: false });
      return true;
    }
    if (Notification.permission === 'default') {
      const perm = await Notification.requestPermission();
      if (perm === 'granted') {
        new Notification(title, { body, silent: false });
        return true;
      }
    }
    return false;
  } catch {
    return false;
  }
}
