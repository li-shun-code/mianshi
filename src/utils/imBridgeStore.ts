export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export type ImChannelType = 'wechat_wecom' | 'wechat_bridge' | 'qq_onebot_private' | 'qq_onebot_group';

export interface ImChannelConfig {
  id: string;
  platform: 'wechat' | 'qq';
  channelType: ImChannelType;
  name: string;
  enabled: boolean;
  webhookUrl: string;
  targetId: string;
  accessToken: string;
  defaultProjectId: string;
  updatedAt?: string;
}

export interface ImSenderBinding {
  senderKey: string;
  platform: 'wechat' | 'qq';
  projectId: string | null;
  sessionId: string | null;
  updatedAt: string;
}

export interface ImMessageLog {
  id: string;
  channel: string;
  direction: 'inbound' | 'outbound';
  senderId: string;
  projectId?: string | null;
  sessionId?: string | null;
  text: string;
  createdAt: string;
}

export interface RoutableProject {
  id: string;
  name: string;
}

export interface RoutableSession {
  id: string;
  title: string;
  messageCount?: number;
}

export type WorkspaceSwitchCommandResult =
  | {
      matched: false;
    }
  | {
      matched: true;
      action:
        | 'list_projects'
        | 'switch_project'
        | 'switch_general'
        | 'list_sessions'
        | 'switch_session'
        | 'new_session'
        | 'status'
        | 'help'
        | 'error';
      projectId?: string | null;
      projectName?: string;
      sessionId?: string | null;
      sessionTitle?: string;
      newSessionTitle?: string;
      replyText: string;
    };

export const IM_CONFIG_STORAGE_KEY = 'mianshi.im.bridge.config.v1';
export const IM_BINDINGS_STORAGE_KEY = 'mianshi.im.bridge.bindings.v1';
export const IM_LOGS_STORAGE_KEY = 'mianshi.im.bridge.logs.v1';

const DEFAULT_CHANNELS: ImChannelConfig[] = [
  {
    id: 'wechat-default',
    platform: 'wechat',
    channelType: 'wechat_wecom',
    name: '微信 / 企业微信机器人',
    enabled: false,
    webhookUrl: '',
    targetId: '',
    accessToken: '',
    defaultProjectId: '',
  },
  {
    id: 'qq-default',
    platform: 'qq',
    channelType: 'qq_onebot_private',
    name: 'QQ 机器人 (OneBot v11 / NapCat)',
    enabled: false,
    webhookUrl: '',
    targetId: '',
    accessToken: '',
    defaultProjectId: '',
  },
];

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function loadImChannels(storage?: StorageLike): ImChannelConfig[] {
  const store = resolveStorage(storage);
  if (!store) return DEFAULT_CHANNELS.map((c) => ({ ...c }));
  try {
    const raw = store.getItem(IM_CONFIG_STORAGE_KEY);
    if (!raw) return DEFAULT_CHANNELS.map((c) => ({ ...c }));
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed) || parsed.length === 0) return DEFAULT_CHANNELS.map((c) => ({ ...c }));
    return parsed as ImChannelConfig[];
  } catch {
    return DEFAULT_CHANNELS.map((c) => ({ ...c }));
  }
}

export function saveImChannels(channels: ImChannelConfig[], storage?: StorageLike): ImChannelConfig[] {
  const store = resolveStorage(storage);
  if (store) {
    try {
      store.setItem(IM_CONFIG_STORAGE_KEY, JSON.stringify(channels));
    } catch {
      // ignore
    }
  }
  return channels;
}

export function loadImBindings(storage?: StorageLike): Record<string, ImSenderBinding> {
  const store = resolveStorage(storage);
  if (!store) return {};
  try {
    const raw = store.getItem(IM_BINDINGS_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, ImSenderBinding>) : {};
  } catch {
    return {};
  }
}

export function upsertImBinding(
  senderKey: string,
  patch: Partial<Omit<ImSenderBinding, 'senderKey'>>,
  storage?: StorageLike,
): ImSenderBinding {
  const store = resolveStorage(storage);
  const all = loadImBindings(storage);
  const prev = all[senderKey];
  const next: ImSenderBinding = {
    senderKey,
    platform: patch.platform || prev?.platform || (senderKey.startsWith('qq:') ? 'qq' : 'wechat'),
    projectId: patch.projectId !== undefined ? patch.projectId : (prev?.projectId ?? null),
    sessionId: patch.sessionId !== undefined ? patch.sessionId : (prev?.sessionId ?? null),
    updatedAt: new Date().toISOString(),
  };
  all[senderKey] = next;
  if (store) {
    try {
      store.setItem(IM_BINDINGS_STORAGE_KEY, JSON.stringify(all));
    } catch {
      // ignore
    }
  }
  return next;
}

export function loadImLogs(storage?: StorageLike): ImMessageLog[] {
  const store = resolveStorage(storage);
  if (!store) return [];
  try {
    const raw = store.getItem(IM_LOGS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as ImMessageLog[]) : [];
  } catch {
    return [];
  }
}

export function appendImLog(
  entry: Omit<ImMessageLog, 'id' | 'createdAt'>,
  storage?: StorageLike,
): ImMessageLog[] {
  const store = resolveStorage(storage);
  const current = loadImLogs(storage);
  const next: ImMessageLog[] = [
    ...current,
    {
      ...entry,
      id: `im_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      createdAt: new Date().toISOString(),
    },
  ].slice(-120);
  if (store) {
    try {
      store.setItem(IM_LOGS_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore
    }
  }
  return next;
}

export function parseProjectSessionCommand(params: {
  input: string;
  projects: RoutableProject[];
  currentProjectId: string | null;
  currentSessions: RoutableSession[];
  currentSessionId: string | null;
}): WorkspaceSwitchCommandResult {
  const trimmed = String(params.input || '').trim();
  if (!trimmed.startsWith('/')) {
    return { matched: false };
  }
  const spaceIdx = trimmed.indexOf(' ');
  const cmd = (spaceIdx >= 0 ? trimmed.slice(0, spaceIdx) : trimmed).toLowerCase();
  const arg = spaceIdx >= 0 ? trimmed.slice(spaceIdx + 1).trim() : '';

  const curProj = params.projects.find((p) => p.id === params.currentProjectId) || null;
  const curSess = params.currentSessions.find((s) => s.id === params.currentSessionId) || null;

  if (cmd === '/projects' || ((cmd === '/project' || cmd === '/proj') && !arg)) {
    if (params.projects.length === 0) {
      return {
        matched: true,
        action: 'list_projects',
        replyText: '当前还没有项目，可在左侧边栏新建项目，或输入 `/general` 使用自由对话区。',
      };
    }
    const lines = params.projects.map(
      (p, idx) => `${idx + 1}. ${p.name}${p.id === params.currentProjectId ? '（当前）' : ''}`,
    );
    return {
      matched: true,
      action: 'list_projects',
      replyText: `可用项目列表（发送 \`/project 序号或名称\` 切换，或 \`/general\` 切回自由对话）：\n${lines.join('\n')}`,
    };
  }

  if (cmd === '/general') {
    return {
      matched: true,
      action: 'switch_general',
      projectId: null,
      projectName: '自由对话',
      replyText: '已切换至「自由对话」工作区。',
    };
  }

  if (cmd === '/project' || cmd === '/proj') {
    const q = arg.toLowerCase();
    if (q === '0' || q === 'general' || q === '自由对话') {
      return {
        matched: true,
        action: 'switch_general',
        projectId: null,
        projectName: '自由对话',
        replyText: '已切换至「自由对话」工作区。',
      };
    }
    let matchedProj: RoutableProject | undefined;
    const asNum = Number(arg);
    if (Number.isInteger(asNum) && asNum >= 1 && asNum <= params.projects.length) {
      matchedProj = params.projects[asNum - 1];
    }
    if (!matchedProj) {
      matchedProj =
        params.projects.find((p) => p.id.toLowerCase() === q || p.name.toLowerCase() === q) ||
        params.projects.find((p) => p.name.toLowerCase().includes(q));
    }
    if (!matchedProj) {
      return {
        matched: true,
        action: 'error',
        replyText: `未找到匹配「${arg}」的项目，请发送 \`/projects\` 查看完整列表。`,
      };
    }
    return {
      matched: true,
      action: 'switch_project',
      projectId: matchedProj.id,
      projectName: matchedProj.name,
      replyText: `已切换至项目「${matchedProj.name}」，可继续对话或发送 \`/sessions\` 查看该项目下的会话。`,
    };
  }

  if (cmd === '/sessions' || ((cmd === '/session' || cmd === '/sess') && !arg)) {
    const scopeName = curProj ? `项目「${curProj.name}」` : '自由对话';
    if (params.currentSessions.length === 0) {
      return {
        matched: true,
        action: 'list_sessions',
        replyText: `${scopeName}暂无历史会话，发送 \`/new\` 可开启新会话。`,
      };
    }
    const lines = params.currentSessions.map(
      (s, idx) =>
        `${idx + 1}. ${s.title}${s.id === params.currentSessionId ? '（当前）' : ''}${
          typeof s.messageCount === 'number' ? ` · ${s.messageCount}条` : ''
        }`,
    );
    return {
      matched: true,
      action: 'list_sessions',
      replyText: `${scopeName}会话列表（发送 \`/session 序号或标题\` 切换，或 \`/new\` 新建）：\n${lines.join('\n')}`,
    };
  }

  if (cmd === '/session' || cmd === '/sess') {
    const q = arg.toLowerCase();
    let matchedSess: RoutableSession | undefined;
    const asNum = Number(arg);
    if (Number.isInteger(asNum) && asNum >= 1 && asNum <= params.currentSessions.length) {
      matchedSess = params.currentSessions[asNum - 1];
    }
    if (!matchedSess) {
      matchedSess =
        params.currentSessions.find((s) => s.id.toLowerCase() === q || s.title.toLowerCase() === q) ||
        params.currentSessions.find((s) => s.title.toLowerCase().includes(q));
    }
    if (!matchedSess) {
      return {
        matched: true,
        action: 'error',
        replyText: `未找到匹配「${arg}」的会话，请发送 \`/sessions\` 查看当前项目会话列表。`,
      };
    }
    return {
      matched: true,
      action: 'switch_session',
      projectId: params.currentProjectId,
      sessionId: matchedSess.id,
      sessionTitle: matchedSess.title,
      replyText: `已切换至会话「${matchedSess.title}」。`,
    };
  }

  if (cmd === '/new') {
    return {
      matched: true,
      action: 'new_session',
      projectId: params.currentProjectId,
      newSessionTitle: arg || undefined,
      replyText: `已在${curProj ? `项目「${curProj.name}」` : '自由对话'}中开启全新会话${arg ? `「${arg}」` : ''}。`,
    };
  }

  if (cmd === '/status') {
    return {
      matched: true,
      action: 'status',
      projectId: params.currentProjectId,
      sessionId: params.currentSessionId,
      replyText: `当前工作区：${curProj ? `项目「${curProj.name}」` : '自由对话'}\n当前会话：${curSess ? curSess.title : '未选择'}\n支持命令：/projects、/project <序号|名>、/sessions、/session <序号|标题>、/new、/general`,
    };
  }

  return { matched: false };
}
