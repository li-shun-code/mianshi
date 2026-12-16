export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export interface HermesSkillItem {
  slug: string;
  name: string;
  description: string;
  instructions: string;
  enabled: boolean;
  builtIn?: boolean;
  source?: string;
  filePath?: string;
  updatedAt?: string;
}

export interface ScannedSkillPayload {
  slug: string;
  name: string;
  description: string;
  instructions: string;
  source?: string;
  filePath?: string;
}

export const SKILLS_STORAGE_KEY = 'mianshi.hermes.skills.v1';

export const BUILTIN_SKILLS: HermesSkillItem[] = [
  {
    slug: 'code-review',
    name: '深度代码审查',
    description: '审查并发安全、异常处理、SQL 性能与边界条件，给出最小改动方案',
    instructions:
      '请以资深架构师视角审查代码：1. 先列出高危缺陷（并发竞态、空指针、事务边界、安全漏洞）；2. 检查性能与内存隐患；3. 给出可直接落地的最小修改代码片段与测试建议。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'sql-tuning',
    name: 'SQL 与索引调优',
    description: '分析慢查询、EXPLAIN 执行计划与联合索引最左前缀设计',
    instructions:
      '请分析当前 SQL 与表结构：1. 指出全表扫描/回表/隐式转换/索引失效原因；2. 给出最优联合索引 DDL；3. 给出改写后的高效 SQL 与预期执行计划变化。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'arch-design',
    name: '架构方案设计',
    description: '输出包含 Mermaid 架构图、表结构、接口契约与权衡分析的设计方案',
    instructions:
      '请输出一份工程级技术方案：1. 背景与核心约束；2. 用 Mermaid 绘制核心架构/时序图；3. 关键数据模型与接口定义；4. 高可用/幂等/降级策略与方案权衡。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'bug-rca',
    name: '故障根因定位',
    description: '按假设-验证清单逐步定位线上超时、OOM、死锁或偶发异常',
    instructions:
      '请按系统性排障方法分析问题：1. 复现条件与关键现象梳理；2. 列出最可能的 3 个根因假设及优先级；3. 给出每个假设对应的排查命令/日志关键字；4. 给出止血措施与长期防复发方案。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'weekly-summary',
    name: '工程周报提炼',
    description: '把零散提交与工作记录整理成量化、有重点的周报与下周计划',
    instructions:
      '请将提供的工作记录整理成清晰简洁的工程周报：1. 核心交付（突出业务价值与量化结果）；2. 关键技术攻关与风险解决；3. 下周重点计划（按优先级排序）。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
];

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

function normalizeSlug(raw: string): string {
  return String(raw || '')
    .trim()
    .replace(/^\/+/, '')
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

export function loadSkills(storage?: StorageLike): HermesSkillItem[] {
  const store = resolveStorage(storage);
  if (!store) return BUILTIN_SKILLS.map((s) => ({ ...s }));

  try {
    const raw = store.getItem(SKILLS_STORAGE_KEY);
    if (!raw) return BUILTIN_SKILLS.map((s) => ({ ...s }));
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return BUILTIN_SKILLS.map((s) => ({ ...s }));

    const bySlug = new Map<string, HermesSkillItem>();
    for (const b of BUILTIN_SKILLS) {
      bySlug.set(b.slug, { ...b });
    }
    for (const item of parsed) {
      if (!item || typeof item !== 'object') continue;
      const slug = normalizeSlug(String((item as Record<string, unknown>).slug || ''));
      if (!slug) continue;
      const existing = bySlug.get(slug);
      bySlug.set(slug, {
        slug,
        name: String((item as Record<string, unknown>).name || existing?.name || slug).trim(),
        description: String((item as Record<string, unknown>).description || existing?.description || '').trim(),
        instructions: String((item as Record<string, unknown>).instructions || existing?.instructions || '').trim(),
        enabled: (item as Record<string, unknown>).enabled !== false,
        builtIn: Boolean(existing?.builtIn || (item as Record<string, unknown>).builtIn),
        source: String((item as Record<string, unknown>).source || existing?.source || 'custom'),
        filePath:
          typeof (item as Record<string, unknown>).filePath === 'string'
            ? String((item as Record<string, unknown>).filePath)
            : existing?.filePath,
        updatedAt:
          typeof (item as Record<string, unknown>).updatedAt === 'string'
            ? String((item as Record<string, unknown>).updatedAt)
            : undefined,
      });
    }
    return Array.from(bySlug.values());
  } catch {
    return BUILTIN_SKILLS.map((s) => ({ ...s }));
  }
}

export function saveSkills(skills: HermesSkillItem[], storage?: StorageLike): HermesSkillItem[] {
  const store = resolveStorage(storage);
  if (store) {
    try {
      store.setItem(SKILLS_STORAGE_KEY, JSON.stringify(skills));
    } catch {
      // ignore quota
    }
  }
  return skills;
}

export function upsertSkill(
  input: Omit<HermesSkillItem, 'updatedAt'>,
  storage?: StorageLike,
): HermesSkillItem[] {
  const slug = normalizeSlug(input.slug || input.name);
  if (!slug) return loadSkills(storage);
  const current = loadSkills(storage);
  const ts = new Date().toISOString();
  const nextItem: HermesSkillItem = {
    slug,
    name: input.name.trim() || slug,
    description: input.description.trim(),
    instructions: input.instructions.trim(),
    enabled: input.enabled !== false,
    builtIn: Boolean(input.builtIn),
    source: input.source || 'custom',
    filePath: input.filePath,
    updatedAt: ts,
  };
  const idx = current.findIndex((s) => s.slug === slug);
  if (idx >= 0) {
    current[idx] = { ...current[idx], ...nextItem };
  } else {
    current.push(nextItem);
  }
  return saveSkills(current, storage);
}

export function toggleSkillEnabled(
  slug: string,
  enabled: boolean,
  storage?: StorageLike,
): HermesSkillItem[] {
  const clean = normalizeSlug(slug);
  const next = loadSkills(storage).map((s) =>
    s.slug === clean ? { ...s, enabled, updatedAt: new Date().toISOString() } : s,
  );
  return saveSkills(next, storage);
}

export function deleteSkill(slug: string, storage?: StorageLike): HermesSkillItem[] {
  const clean = normalizeSlug(slug);
  const next = loadSkills(storage).filter((s) => s.slug !== clean || s.builtIn);
  return saveSkills(next, storage);
}

export function mergeScannedSkills(
  scanned: ScannedSkillPayload[],
  storage?: StorageLike,
): HermesSkillItem[] {
  const current = loadSkills(storage);
  const bySlug = new Map(current.map((s) => [s.slug, s]));
  const ts = new Date().toISOString();

  for (const raw of scanned || []) {
    const slug = normalizeSlug(raw.slug || raw.name);
    if (!slug) continue;
    const prev = bySlug.get(slug);
    bySlug.set(slug, {
      slug,
      name: (raw.name || slug).trim(),
      description: (raw.description || prev?.description || '本机扫描导入的 Skill').trim(),
      instructions: (raw.instructions || prev?.instructions || '').trim(),
      enabled: prev ? prev.enabled : true,
      builtIn: Boolean(prev?.builtIn),
      source: raw.source || 'local-scan',
      filePath: raw.filePath || prev?.filePath,
      updatedAt: ts,
    });
  }

  return saveSkills(Array.from(bySlug.values()), storage);
}

/**
 * Progressive Disclosure（渐进式披露）：
 * 常驻前缀只放极简 Skill 目录（名称 + 一句话描述），绝不塞入完整 instructions 正文，
 * 节省 80%+ 无关 Token，仅在用户通过 /<slug> 命中该技能时展开正文。
 */
export function buildSkillCatalogPrompt(skills: HermesSkillItem[]): string {
  const enabled = (skills || []).filter((s) => s.enabled);
  if (!enabled.length) return '';
  const lines = enabled.map(
    (s) => `- /${s.slug} (${s.name}): ${s.description.slice(0, 80)}`,
  );
  return `【已启用技能目录（Progressive Disclosure，仅在触发时展开详规）】\n${lines.join('\n')}`;
}

export function extractSkillDraftFromTurn(
  userPrompt: string,
  assistantReply: string,
): { slug: string; name: string; description: string; instructions: string } {
  const cleanPrompt = String(userPrompt || '').trim();
  const cleanReply = String(assistantReply || '').trim();
  const firstHeading = cleanReply
    .split('\n')
    .map((l) => l.trim())
    .find((l) => /^#{1,3}\s+/.test(l))
    ?.replace(/^#{1,3}\s+/, '')
    .trim();

  const rawTitle = firstHeading || cleanPrompt.split('\n')[0].slice(0, 28) || '复盘沉淀技能';
  const name = rawTitle.slice(0, 28);
  const asciiSlug = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
  const slug = asciiSlug.length >= 3 ? asciiSlug.slice(0, 28) : `skill-${Date.now().toString(36).slice(-5)}`;

  const description = (cleanPrompt || firstHeading || '从高质量对话提炼的工程流程技能')
    .replace(/\s+/g, ' ')
    .slice(0, 96);

  const instructions = [
    cleanPrompt ? `适用场景：${cleanPrompt.slice(0, 200)}` : '',
    '执行规范与关键步骤：',
    cleanReply.slice(0, 2400),
  ]
    .filter(Boolean)
    .join('\n\n');

  return { slug, name, description, instructions };
}
