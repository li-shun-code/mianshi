export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem?(key: string): void;
}

export type SshAuthType = 'key' | 'agent' | 'config' | 'password';

export interface SshHostRecord {
  id: string;
  name: string;
  host: string;
  port: number;
  username: string;
  authType: SshAuthType;
  identityFile?: string;
  defaultRemoteDir: string;
  preDeployCmd?: string;
  postDeployCmd?: string;
  excludePatterns?: string[];
  tags?: string[];
  source: 'manual' | 'ssh_config';
  lastTestedAt?: string;
  lastTestOk?: boolean;
  updatedAt: string;
}

export interface ScannedSshHostInput {
  alias: string;
  host: string;
  port?: number;
  username?: string;
  identityFile?: string;
}

export interface SshDeployHistoryRecord {
  id: string;
  hostId: string;
  hostName: string;
  localDir: string;
  remoteDir: string;
  success: boolean;
  summary: string;
  elapsedMs: number;
  createdAt: string;
}

export const DEFAULT_DEPLOY_EXCLUDES = [
  'node_modules',
  '.git',
  'target',
  '.DS_Store',
  'dist/.cache',
  '*.log',
];

const SSH_HOSTS_KEY = 'mianshi.ssh.hosts.v1';
const SSH_HISTORY_KEY = 'mianshi.ssh.deployHistory.v1';
const MAX_DEPLOY_HISTORY = 30;

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

function nowIso(): string {
  return new Date().toISOString();
}

function normalizeHostId(raw: string): string {
  const clean = raw
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '');
  return clean || `ssh-${Date.now()}`;
}

export function loadSshHosts(storage?: StorageLike): SshHostRecord[] {
  const store = resolveStorage(storage);
  try {
    const raw = store?.getItem(SSH_HOSTS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item): item is SshHostRecord => Boolean(item && typeof item.host === 'string'))
      .map((item) => ({
        ...item,
        port: Number(item.port) > 0 ? Number(item.port) : 22,
        username: (item.username || 'root').trim(),
        authType: item.authType === 'agent' || item.authType === 'config' || item.authType === 'password' ? item.authType : 'key',
        defaultRemoteDir: (item.defaultRemoteDir || '/opt/apps').trim(),
        excludePatterns:
          Array.isArray(item.excludePatterns) && item.excludePatterns.length > 0
            ? item.excludePatterns
            : [...DEFAULT_DEPLOY_EXCLUDES],
        tags: Array.isArray(item.tags) ? item.tags : [],
        source: item.source === 'ssh_config' ? 'ssh_config' : 'manual',
      }));
  } catch {
    return [];
  }
}

// Session-only in-memory SSH password map (NEVER persisted to localStorage)
const sessionSshPasswords = new Map<string, string>();

export function setSessionSshPassword(hostId: string, password: string): void {
  const cleanId = hostId.trim();
  if (!cleanId) return;
  if (password) {
    sessionSshPasswords.set(cleanId, password);
  } else {
    sessionSshPasswords.delete(cleanId);
  }
}

export function getSessionSshPassword(hostId: string): string | undefined {
  return sessionSshPasswords.get(hostId.trim());
}

export function clearSessionSshPassword(hostId: string): void {
  sessionSshPasswords.delete(hostId.trim());
}

function saveSshHosts(hosts: SshHostRecord[], storage?: StorageLike): SshHostRecord[] {
  const store = resolveStorage(storage);
  const sanitized = hosts.map((h) => {
    const copy = { ...h } as Record<string, unknown>;
    delete copy.password;
    return copy as unknown as SshHostRecord;
  });
  try {
    store?.setItem(SSH_HOSTS_KEY, JSON.stringify(sanitized));
  } catch {
    // ignore storage quota errors
  }
  return sanitized;
}

export function upsertSshHost(
  input: Omit<SshHostRecord, 'id' | 'updatedAt'> & { id?: string },
  storage?: StorageLike,
): SshHostRecord[] {
  const existing = loadSshHosts(storage);
  const id = input.id?.trim() ? input.id.trim() : normalizeHostId(`${input.name || input.host}`);
  const record: SshHostRecord = {
    id,
    name: (input.name || input.host).trim(),
    host: input.host.trim(),
    port: Number(input.port) > 0 ? Number(input.port) : 22,
    username: (input.username || 'root').trim(),
    authType: input.authType || 'key',
    identityFile: input.identityFile?.trim() || undefined,
    defaultRemoteDir: (input.defaultRemoteDir || '/opt/apps').trim(),
    preDeployCmd: input.preDeployCmd?.trim() || undefined,
    postDeployCmd: input.postDeployCmd?.trim() || undefined,
    excludePatterns:
      Array.isArray(input.excludePatterns) && input.excludePatterns.length > 0
        ? input.excludePatterns.map((p) => p.trim()).filter(Boolean)
        : [...DEFAULT_DEPLOY_EXCLUDES],
    tags: Array.isArray(input.tags) ? input.tags.map((t) => t.trim()).filter(Boolean) : [],
    source: input.source === 'ssh_config' ? 'ssh_config' : 'manual',
    lastTestedAt: input.lastTestedAt,
    lastTestOk: input.lastTestOk,
    updatedAt: nowIso(),
  };

  const idx = existing.findIndex((h) => h.id === id);
  const next =
    idx >= 0
      ? existing.map((h, i) => (i === idx ? record : h))
      : [record, ...existing];
  return saveSshHosts(next, storage);
}

export function deleteSshHost(id: string, storage?: StorageLike): SshHostRecord[] {
  const next = loadSshHosts(storage).filter((h) => h.id !== id);
  return saveSshHosts(next, storage);
}

export function markSshHostTestResult(
  id: string,
  ok: boolean,
  storage?: StorageLike,
): SshHostRecord[] {
  const next = loadSshHosts(storage).map((h) =>
    h.id === id ? { ...h, lastTestOk: ok, lastTestedAt: nowIso() } : h,
  );
  return saveSshHosts(next, storage);
}

export function mergeScannedSshHosts(
  scanned: ScannedSshHostInput[],
  storage?: StorageLike,
): SshHostRecord[] {
  const existing = loadSshHosts(storage);
  const byKey = new Map<string, SshHostRecord>();
  for (const h of existing) {
    byKey.set(h.id, h);
  }

  for (const item of scanned) {
    const alias = (item.alias || item.host || '').trim();
    const host = (item.host || item.alias || '').trim();
    if (!alias || !host) continue;
    const id = `sshcfg-${normalizeHostId(alias)}`;
    const prev = byKey.get(id);
    if (prev && prev.source === 'manual') {
      continue;
    }
    byKey.set(id, {
      id,
      name: alias,
      host,
      port: Number(item.port) > 0 ? Number(item.port) : prev?.port || 22,
      username: (item.username || prev?.username || 'root').trim(),
      authType: item.identityFile ? 'key' : 'config',
      identityFile: item.identityFile?.trim() || prev?.identityFile,
      defaultRemoteDir: prev?.defaultRemoteDir || `/opt/apps/${normalizeHostId(alias)}`,
      preDeployCmd: prev?.preDeployCmd,
      postDeployCmd: prev?.postDeployCmd,
      excludePatterns: prev?.excludePatterns || [...DEFAULT_DEPLOY_EXCLUDES],
      tags: prev?.tags?.length ? prev.tags : ['~/.ssh/config'],
      source: 'ssh_config',
      lastTestedAt: prev?.lastTestedAt,
      lastTestOk: prev?.lastTestOk,
      updatedAt: nowIso(),
    });
  }

  return saveSshHosts(Array.from(byKey.values()), storage);
}

export function loadDeployHistory(storage?: StorageLike): SshDeployHistoryRecord[] {
  const store = resolveStorage(storage);
  try {
    const raw = store?.getItem(SSH_HISTORY_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export function appendDeployHistory(
  entry: Omit<SshDeployHistoryRecord, 'id' | 'createdAt'>,
  storage?: StorageLike,
): SshDeployHistoryRecord[] {
  const store = resolveStorage(storage);
  const current = loadDeployHistory(storage);
  const record: SshDeployHistoryRecord = {
    ...entry,
    id: `dep-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    createdAt: nowIso(),
  };
  const next = [record, ...current].slice(0, MAX_DEPLOY_HISTORY);
  try {
    store?.setItem(SSH_HISTORY_KEY, JSON.stringify(next));
  } catch {
    // ignore
  }
  return next;
}

export function buildSshDeployCommandPreview(
  host: Pick<SshHostRecord, 'host' | 'port' | 'username' | 'identityFile' | 'defaultRemoteDir' | 'excludePatterns' | 'postDeployCmd'>,
  localDir: string,
  remoteDirOverride?: string,
): string {
  const cleanLocal = (localDir || '<本地项目目录>').trim().replace(/\/+$/, '');
  const cleanRemote = (remoteDirOverride || host.defaultRemoteDir || '/opt/apps').trim();
  const port = Number(host.port) > 0 ? Number(host.port) : 22;
  const sshParts = [`ssh -p ${port} -o BatchMode=yes -o StrictHostKeyChecking=accept-new`];
  if (host.identityFile?.trim()) {
    sshParts.push(`-i ${host.identityFile.trim()}`);
  }
  const sshCmd = sshParts.join(' ');
  const excludes = (host.excludePatterns?.length ? host.excludePatterns : DEFAULT_DEPLOY_EXCLUDES)
    .map((p) => `--exclude '${p}'`)
    .join(' ');

  const target = `${host.username}@${host.host}:${cleanRemote}`;
  const lines = [
    `${sshCmd} ${host.username}@${host.host} "mkdir -p '${cleanRemote}'"`,
    `rsync -avz --delete ${excludes} -e "${sshCmd}" "${cleanLocal}/" "${target}"`,
  ];
  if (host.postDeployCmd?.trim()) {
    lines.push(
      `${sshCmd} ${host.username}@${host.host} "cd '${cleanRemote}' && ${host.postDeployCmd.trim()}"`,
    );
  }
  return lines.join('\n');
}

export function buildSshCatalogPrompt(hosts: SshHostRecord[]): string {
  if (!hosts.length) return '';
  const lines = hosts.slice(0, 12).map((h) => {
    const tagStr = h.tags?.length ? ` [${h.tags.join(',')}]` : '';
    return `- ${h.name}${tagStr}: ${h.username}@${h.host}:${h.port} -> 默认部署目录 ${h.defaultRemoteDir}`;
  });
  return `【已配置 SSH 部署主机（用户输入 /deploy 或 /ssh 可直接一键部署）】\n${lines.join('\n')}`;
}

export interface ParsedSshQuickInput {
  host: string;
  port?: number;
  username?: string;
  identityFile?: string;
}

export function parseSshQuickString(raw: string): ParsedSshQuickInput | null {
  const cleaned = raw.trim();
  if (!cleaned) return null;
  const tokens = cleaned.split(/\s+/).filter(Boolean);
  let port: number | undefined;
  let identityFile: string | undefined;
  let target = '';

  for (let i = 0; i < tokens.length; i++) {
    const t = tokens[i];
    if (i === 0 && t.toLowerCase() === 'ssh') continue;
    if ((t === '-p' || t === '-P') && tokens[i + 1]) {
      const p = Number(tokens[i + 1]);
      if (Number.isFinite(p) && p >= 1 && p <= 65535) port = Math.round(p);
      i++;
      continue;
    }
    if (t === '-i' && tokens[i + 1]) {
      identityFile = tokens[i + 1].replace(/^['"]|['"]$/g, '');
      i++;
      continue;
    }
    if (t.startsWith('-')) {
      if (t === '-o' || t === '-F' || t === '-J' || t === '-L' || t === '-R') {
        i++;
      }
      continue;
    }
    if (!target) {
      target = t;
    }
  }

  if (!target) return null;
  let username: string | undefined;
  let hostPart = target;
  const atIdx = hostPart.indexOf('@');
  if (atIdx > 0) {
    username = hostPart.slice(0, atIdx).trim() || undefined;
    hostPart = hostPart.slice(atIdx + 1).trim();
  }

  const colonIdx = hostPart.lastIndexOf(':');
  if (colonIdx > 0 && !hostPart.endsWith(']') && hostPart.indexOf(':') === colonIdx) {
    const maybePort = Number(hostPart.slice(colonIdx + 1));
    if (Number.isFinite(maybePort) && maybePort >= 1 && maybePort <= 65535) {
      if (!port) port = Math.round(maybePort);
      hostPart = hostPart.slice(0, colonIdx);
    }
  }

  if (!hostPart) return null;
  return {
    host: hostPart,
    port,
    username,
    identityFile,
  };
}

export const SSH_PWD_MARKER = '__DEVNOTE_SSH_PWD__:';

export interface SshTerminalEntry {
  id: string;
  kind: 'system' | 'command';
  prompt?: string;
  command?: string;
  stdout: string;
  stderr?: string;
  exitCode?: number;
  elapsedMs?: number;
  timestamp: string;
}

export function wrapInteractiveSshCommand(cwd: string, rawCmd: string): string {
  const cleanCmd = rawCmd.trim();
  const cleanCwd = cwd.trim();
  const safeCwd = cleanCwd.replace(/'/g, "'\\''");
  const cdPrefix = cleanCwd && cleanCwd !== '~' ? `cd -- '${safeCwd}' 2>/dev/null; ` : '';
  return `${cdPrefix}${cleanCmd}; __devnote_ec=$?; printf '\\n${SSH_PWD_MARKER}%s\\n' "$(pwd)"; exit $__devnote_ec`;
}

export function parseInteractiveSshOutput(
  stdout: string,
  fallbackCwd: string,
): { cleanStdout: string; nextCwd: string } {
  const lines = (stdout || '').split(/\r?\n/);
  let nextCwd = fallbackCwd || '~';
  const kept: string[] = [];

  for (const line of lines) {
    const idx = line.indexOf(SSH_PWD_MARKER);
    if (idx >= 0) {
      const before = line.slice(0, idx);
      if (before) kept.push(before);
      const parsedDir = line.slice(idx + SSH_PWD_MARKER.length).trim();
      if (parsedDir) nextCwd = parsedDir;
    } else {
      kept.push(line);
    }
  }

  while (kept.length > 0 && kept[kept.length - 1] === '') {
    kept.pop();
  }

  return {
    cleanStdout: kept.join('\n'),
    nextCwd,
  };
}
