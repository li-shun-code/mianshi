import { safeSliceUnicode, sanitizeLoneSurrogates } from './unicodeSanitizer.ts';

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
  {
    slug: 'sdd',
    name: 'SDD+TDD 工程总控路由',
    description: '按 Spec -> Plan -> TDD Red -> TDD Green -> Verify 推进新功能、重构与复杂改码',
    instructions:
      '按 Pragmatic Enhanced SDD+TDD 4 阶段工作流推进：先校验 .sdd/constitution.md 与 .sdd/state.json；Bug 走 sdd-bugfix，调研走 sdd-research，复盘走 sdd-retro；新功能与重构严格执行 sdd-spec -> sdd-plan -> tdd-red -> tdd-green -> sdd-verify，严禁跳过红测或留存占位实现。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'sdd-spec',
    name: 'SDD Phase 1 · 规格与基线',
    description: '初始化项目宪章、建立量化基线 (baseline.md)、记录决策并编写可测试 spec.md',
    instructions:
      '执行 SDD Phase 1：检查或生成 .sdd/constitution.md；重构任务先扫描现有代码产出量化 baseline.md；识别关键歧义并给出带推荐默认项的选项，落盘 decisions.md；撰写纯 What/Why 可测试 spec.md（含 AC-1..N），获批前禁止编码。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'sdd-plan',
    name: 'SDD Phase 2 · 设计与波次任务',
    description: '将已批准 spec.md 转化为技术设计 (plan.md) 与文件互斥的波次任务清单 (tasks.md)',
    instructions:
      '执行 SDD Phase 2：基于已批准 spec.md 与 baseline.md 编写 plan.md，明确模块边界与接口契约；生成按 Wave 分组的 tasks.md，确保同波次文件归属严格互斥且 100% 映射所有 AC 与基线项。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'tdd-red',
    name: 'SDD Phase 3a · 测试先行 (Red)',
    description: '为当前波次编写真实路径失败自动化测试并确认 RED，禁止纸面测试与全量 Mock',
    instructions:
      '执行 TDD Red：针对当前波次任务编写 1:1 映射 spec.md AC 的真实路径自动化测试，覆盖正常与关键异常分支，运行测试真实观察到 FAIL (RED) 后再进入实现阶段。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'tdd-green',
    name: 'SDD Phase 3b · 零占位实现 (Green)',
    description: '编写零 stub/TODO 的真实生产代码通过当前波次红测，并执行只读代码审查',
    instructions:
      '执行 TDD Green：编写最小且完整的真实生产代码使当前波次红测 100% PASS；严禁 TODO/FIXME/stub/空函数；完成后做只读审查并勾选 tasks.md 推进下一波次。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'sdd-verify',
    name: 'SDD Phase 4 · 独立验收审计',
    description: '运行反敷衍扫描、基线对账、宪章审计与全量构建/测试，生成 verify.md 并收口',
    instructions:
      '执行 SDD Phase 4：运行机械反敷衍扫描（0 stub/TODO）、对照 baseline.md 核验 100% 功能与断言保留、执行全量回归测试与生产构建（0 报错），写入 verify.md 并更新 state.json 为 DONE。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'sdd-bugfix',
    name: 'SDD Bugfix · 根因修复闭环',
    description: '遵循「复现 -> 根因定位 -> 回归红测 -> 最小修复验证 -> 自动复盘」修 Bug 闭环',
    instructions:
      '执行根因修复闭环：1. 稳定复现问题；2. 定位根本原因而非表面兜底；3. 先补回归红测并确认失败；4. 施加最小修复并通过全量测试；5. 立即调用 sdd-retro 沉淀复盘规则。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'sdd-research',
    name: 'SDD Research · 技术调研与可行性评估',
    description: '编码前的代码库探索、技术方案对比与可行性评估，输出结构化调研结论',
    instructions:
      '使用只读工具或并发 explorer 子 Agent 盘点相关模块、依赖与约束，对比 2~3 个方案的改动面、性能与风险，给出明确推荐方案，不修改生产代码。',
    enabled: true,
    builtIn: true,
    source: 'builtin',
  },
  {
    slug: 'sdd-retro',
    name: 'SDD Retro · 复盘与规则沉淀',
    description: '提取根因与可复用工程经验，写入 retro.md 并提议宪章改进',
    instructions:
      '提炼本次交付或 Bug 修复中最核心的 1~3 条根因与防呆规则，写入 .sdd/<feature>/retro.md 或 .devnote/memory/，必要时提出具体的 .sdd/constitution.md 增补建议。',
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
    (s) =>
      `- /${sanitizeLoneSurrogates(s.slug)} (${sanitizeLoneSurrogates(s.name)}): ${safeSliceUnicode(s.description, 80)}`,
  );
  return `【已启用技能目录（Progressive Disclosure，仅在触发时展开详规）】\n${lines.join('\n')}`;
}

export function extractSkillDraftFromTurn(
  userPrompt: string,
  assistantReply: string,
): { slug: string; name: string; description: string; instructions: string } {
  const cleanPrompt = sanitizeLoneSurrogates(String(userPrompt || '').trim());
  const cleanReply = sanitizeLoneSurrogates(String(assistantReply || '').trim());
  const firstHeading = cleanReply
    .split('\n')
    .map((l) => l.trim())
    .find((l) => /^#{1,3}\s+/.test(l))
    ?.replace(/^#{1,3}\s+/, '')
    .trim();

  const rawTitle = firstHeading || safeSliceUnicode(cleanPrompt.split('\n')[0], 28) || '复盘沉淀技能';
  const name = safeSliceUnicode(rawTitle, 28);
  const asciiSlug = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
  const slug = asciiSlug.length >= 3 ? asciiSlug.slice(0, 28) : `skill-${Date.now().toString(36).slice(-5)}`;

  const description = safeSliceUnicode(
    (cleanPrompt || firstHeading || '从高质量对话提炼的工程流程技能').replace(/\s+/g, ' '),
    96,
  );

  const instructions = [
    cleanPrompt ? `适用场景：${safeSliceUnicode(cleanPrompt, 200)}` : '',
    '执行规范与关键步骤：',
    safeSliceUnicode(cleanReply, 2400),
  ]
    .filter(Boolean)
    .join('\n\n');

  return { slug, name, description, instructions };
}
