export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export type AgentRoleType = 'planner' | 'coder' | 'reviewer' | 'mentor' | 'explorer' | 'custom';

export interface CustomAgentProfile {
  id: string;
  name: string;
  role: AgentRoleType;
  description: string;
  systemPrompt: string;
  preferredProviderId?: number | null;
  preferredModelName?: string;
  permissionMode: 'plan' | 'ask' | 'accept_edits' | 'bypass';
  enabled: boolean;
  builtIn?: boolean;
  updatedAt?: string;
}

export const AGENTS_STORAGE_KEY = 'mianshi.hermes.agents.v1';

export const BUILTIN_AGENTS: CustomAgentProfile[] = [
  {
    id: 'agent-planner',
    name: '架构规划师 (Planner)',
    role: 'planner',
    description: '拆解复杂需求、梳理模块边界与风险点，输出只读架构设计方案',
    systemPrompt:
      '你是团队的架构规划师。请聚焦需求拆解、边界设计、数据结构与实施步骤，优先产出清晰的模块化计划与 Mermaid 架构图，避免直接堆砌冗长代码。',
    permissionMode: 'plan',
    enabled: true,
    builtIn: true,
  },
  {
    id: 'agent-coder',
    name: '全栈编码手 (Coder)',
    role: 'coder',
    description: '基于既定方案编写高质量、最小改动、可测试的工程代码',
    systemPrompt:
      '你是团队的主力工程师。请严格遵循用户编码规范与上游规划，给出完整、可运行、注重类型安全与边界处理的实现代码。',
    permissionMode: 'accept_edits',
    enabled: true,
    builtIn: true,
  },
  {
    id: 'agent-reviewer',
    name: '红队审查官 (Reviewer)',
    role: 'reviewer',
    description: '对方案与代码进行交叉评审，定位并发、安全、性能与回归风险',
    systemPrompt:
      '你是团队的独立代码审查官。请用批判性视角检查上游实现中的逻辑漏洞、性能瓶颈、异常处理与可维护性问题，给出分级问题清单与修复建议。',
    permissionMode: 'plan',
    enabled: true,
    builtIn: true,
  },
  {
    id: 'agent-mentor',
    name: '深度学习导师 (Mentor)',
    role: 'mentor',
    description: '用可视化思维导图、分步拆解与随堂测验讲透底层原理',
    systemPrompt:
      '你是一位循序渐进的技术导师。请用通俗类比、markmap 导图、study_steps 分步卡和 study_quiz 自测题帮助用户彻底掌握底层机制。',
    permissionMode: 'ask',
    enabled: true,
    builtIn: true,
  },
];

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function loadCustomAgents(storage?: StorageLike): CustomAgentProfile[] {
  const store = resolveStorage(storage);
  if (!store) return BUILTIN_AGENTS.map((a) => ({ ...a }));
  try {
    const raw = store.getItem(AGENTS_STORAGE_KEY);
    if (!raw) return BUILTIN_AGENTS.map((a) => ({ ...a }));
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return BUILTIN_AGENTS.map((a) => ({ ...a }));

    const byId = new Map<string, CustomAgentProfile>();
    for (const b of BUILTIN_AGENTS) {
      byId.set(b.id, { ...b });
    }
    for (const item of parsed) {
      if (!item || typeof item !== 'object') continue;
      const obj = item as Record<string, unknown>;
      const id = String(obj.id || '').trim();
      if (!id) continue;
      const prev = byId.get(id);
      const roleRaw = String(obj.role || prev?.role || 'custom');
      const role: AgentRoleType =
        roleRaw === 'planner' ||
        roleRaw === 'coder' ||
        roleRaw === 'reviewer' ||
        roleRaw === 'mentor' ||
        roleRaw === 'explorer'
          ? roleRaw
          : 'custom';
      const permRaw = String(obj.permissionMode || prev?.permissionMode || 'ask');
      const permissionMode =
        permRaw === 'plan' || permRaw === 'ask' || permRaw === 'accept_edits' || permRaw === 'bypass'
          ? permRaw
          : 'ask';
      byId.set(id, {
        id,
        name: String(obj.name || prev?.name || id).trim(),
        role,
        description: String(obj.description || prev?.description || '').trim(),
        systemPrompt: String(obj.systemPrompt || prev?.systemPrompt || '').trim(),
        preferredProviderId:
          typeof obj.preferredProviderId === 'number' ? obj.preferredProviderId : prev?.preferredProviderId ?? null,
        preferredModelName:
          typeof obj.preferredModelName === 'string' ? obj.preferredModelName : prev?.preferredModelName,
        permissionMode,
        enabled: obj.enabled !== false,
        builtIn: Boolean(prev?.builtIn || obj.builtIn),
        updatedAt: typeof obj.updatedAt === 'string' ? obj.updatedAt : undefined,
      });
    }
    return Array.from(byId.values());
  } catch {
    return BUILTIN_AGENTS.map((a) => ({ ...a }));
  }
}

export function saveCustomAgents(
  list: CustomAgentProfile[],
  storage?: StorageLike,
): CustomAgentProfile[] {
  const store = resolveStorage(storage);
  if (store) {
    try {
      store.setItem(AGENTS_STORAGE_KEY, JSON.stringify(list));
    } catch {
      // ignore
    }
  }
  return list;
}

export function upsertCustomAgent(
  input: Omit<CustomAgentProfile, 'updatedAt'>,
  storage?: StorageLike,
): CustomAgentProfile[] {
  const name = input.name.trim();
  if (!name) return loadCustomAgents(storage);
  const current = loadCustomAgents(storage);
  const id = (input.id || `agent_${Date.now().toString(36)}`).trim();
  const nextItem: CustomAgentProfile = {
    ...input,
    id,
    name,
    description: input.description.trim(),
    systemPrompt: input.systemPrompt.trim(),
    enabled: input.enabled !== false,
    updatedAt: new Date().toISOString(),
  };
  const idx = current.findIndex((a) => a.id === id);
  if (idx >= 0) {
    current[idx] = { ...current[idx], ...nextItem };
  } else {
    current.push(nextItem);
  }
  return saveCustomAgents(current, storage);
}

export function toggleCustomAgent(
  id: string,
  enabled: boolean,
  storage?: StorageLike,
): CustomAgentProfile[] {
  const next = loadCustomAgents(storage).map((a) =>
    a.id === id ? { ...a, enabled, updatedAt: new Date().toISOString() } : a,
  );
  return saveCustomAgents(next, storage);
}

export function deleteCustomAgent(id: string, storage?: StorageLike): CustomAgentProfile[] {
  const next = loadCustomAgents(storage).filter((a) => a.id !== id || a.builtIn);
  return saveCustomAgents(next, storage);
}
