export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export type McpTransport = 'stdio' | 'http' | 'sse';

export interface McpDiscoveredTool {
  name: string;
  description: string;
  inputSchema?: Record<string, unknown>;
}

export interface McpServerConfig {
  id: string;
  name: string;
  transport: McpTransport;
  command?: string;
  args?: string[];
  url?: string;
  envKeys?: string[];
  enabled: boolean;
  source?: string;
  description?: string;
  discoveredTools?: McpDiscoveredTool[];
  lastProbedAt?: string;
  lastProbeOk?: boolean;
  lastProbeMessage?: string;
  updatedAt?: string;
}

export interface ScannedMcpPayload {
  id: string;
  name: string;
  transport: McpTransport;
  command?: string;
  args?: string[];
  url?: string;
  envKeys?: string[];
  source: string;
}

export const MCP_STORAGE_KEY = 'mianshi.hermes.mcp.v1';

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function loadMcpServers(storage?: StorageLike): McpServerConfig[] {
  const store = resolveStorage(storage);
  if (!store) return [];
  try {
    const raw = store.getItem(MCP_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((x) => x && typeof x === 'object' && typeof (x as Record<string, unknown>).name === 'string')
      .map((x) => {
        const obj = x as Record<string, unknown>;
        const transport: McpTransport =
          obj.transport === 'http' || obj.transport === 'sse' ? obj.transport : 'stdio';
        return {
          id: String(obj.id || `mcp_${obj.name}`),
          name: String(obj.name).trim(),
          transport,
          command: typeof obj.command === 'string' ? obj.command : undefined,
          args: Array.isArray(obj.args) ? obj.args.map((a) => String(a)) : [],
          url: typeof obj.url === 'string' ? obj.url : undefined,
          envKeys: Array.isArray(obj.envKeys) ? obj.envKeys.map((k) => String(k)) : [],
          enabled: obj.enabled !== false,
          source: typeof obj.source === 'string' ? obj.source : 'manual',
          description: typeof obj.description === 'string' ? obj.description : '',
          discoveredTools: Array.isArray(obj.discoveredTools)
            ? (obj.discoveredTools as McpDiscoveredTool[])
            : [],
          lastProbedAt: typeof obj.lastProbedAt === 'string' ? obj.lastProbedAt : undefined,
          lastProbeOk: typeof obj.lastProbeOk === 'boolean' ? obj.lastProbeOk : undefined,
          lastProbeMessage: typeof obj.lastProbeMessage === 'string' ? obj.lastProbeMessage : undefined,
          updatedAt: typeof obj.updatedAt === 'string' ? obj.updatedAt : undefined,
        };
      });
  } catch {
    return [];
  }
}

export function saveMcpServers(list: McpServerConfig[], storage?: StorageLike): McpServerConfig[] {
  const store = resolveStorage(storage);
  if (store) {
    try {
      store.setItem(MCP_STORAGE_KEY, JSON.stringify(list));
    } catch {
      // ignore
    }
  }
  return list;
}

export function upsertMcpServer(
  input: Omit<McpServerConfig, 'updatedAt'>,
  storage?: StorageLike,
): McpServerConfig[] {
  const name = input.name.trim();
  if (!name) return loadMcpServers(storage);
  const current = loadMcpServers(storage);
  const id = (input.id || `mcp_${name.toLowerCase().replace(/[^a-z0-9_-]+/g, '_')}`).trim();
  const next: McpServerConfig = {
    ...input,
    id,
    name,
    args: Array.isArray(input.args) ? input.args.filter(Boolean) : [],
    envKeys: Array.isArray(input.envKeys) ? input.envKeys.filter(Boolean) : [],
    enabled: input.enabled !== false,
    updatedAt: new Date().toISOString(),
  };
  const idx = current.findIndex((s) => s.id === id || s.name.toLowerCase() === name.toLowerCase());
  if (idx >= 0) {
    current[idx] = { ...current[idx], ...next };
  } else {
    current.push(next);
  }
  return saveMcpServers(current, storage);
}

export function toggleMcpServer(
  id: string,
  enabled: boolean,
  storage?: StorageLike,
): McpServerConfig[] {
  const next = loadMcpServers(storage).map((s) =>
    s.id === id ? { ...s, enabled, updatedAt: new Date().toISOString() } : s,
  );
  return saveMcpServers(next, storage);
}

export function deleteMcpServer(id: string, storage?: StorageLike): McpServerConfig[] {
  const next = loadMcpServers(storage).filter((s) => s.id !== id);
  return saveMcpServers(next, storage);
}

export function mergeScannedMcpServers(
  scanned: ScannedMcpPayload[],
  storage?: StorageLike,
): McpServerConfig[] {
  const current = loadMcpServers(storage);
  const byKey = new Map<string, McpServerConfig>();
  for (const s of current) {
    byKey.set(s.name.toLowerCase(), s);
  }
  const ts = new Date().toISOString();

  for (const item of scanned || []) {
    const cleanName = (item.name || '').trim();
    if (!cleanName) continue;
    const key = cleanName.toLowerCase();
    const prev = byKey.get(key);
    byKey.set(key, {
      id: prev?.id || item.id || `mcp_${key}`,
      name: cleanName,
      transport: item.transport || 'stdio',
      command: item.command || prev?.command,
      args: Array.isArray(item.args) && item.args.length ? item.args : prev?.args || [],
      url: item.url || prev?.url,
      envKeys: Array.isArray(item.envKeys) ? item.envKeys : prev?.envKeys || [],
      enabled: prev ? prev.enabled : true,
      source: item.source || prev?.source || 'local-scan',
      description: prev?.description || '',
      updatedAt: ts,
    });
  }

  return saveMcpServers(Array.from(byKey.values()), storage);
}

export function saveMcpProbeResult(
  id: string,
  probe: { success: boolean; tools: McpDiscoveredTool[]; message: string },
  storage?: StorageLike,
): McpServerConfig[] {
  const ts = new Date().toISOString();
  const next = loadMcpServers(storage).map((s) =>
    s.id === id
      ? {
          ...s,
          discoveredTools: probe.tools || [],
          lastProbedAt: ts,
          lastProbeOk: probe.success,
          lastProbeMessage: probe.message,
          updatedAt: ts,
        }
      : s,
  );
  return saveMcpServers(next, storage);
}

export function buildMcpCatalogPrompt(servers: McpServerConfig[]): string {
  const active = (servers || []).filter((s) => s.enabled);
  if (!active.length) return '';
  const lines = active.map((s) => {
    const endpoint =
      s.transport === 'stdio'
        ? `${s.command || 'stdio'} ${(s.args || []).slice(0, 3).join(' ')}`.trim()
        : s.url || s.transport;
    const toolNames = (s.discoveredTools || []).map((t) => t.name).slice(0, 8);
    const toolsHint = toolNames.length ? ` | 已探测工具: ${toolNames.join(', ')}` : '';
    return `- ${s.name} [${s.transport}] (${endpoint})${toolsHint}`;
  });
  return `【已启用 MCP 服务清单】\n${lines.join('\n')}`;
}
