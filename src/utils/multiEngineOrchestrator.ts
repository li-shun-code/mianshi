export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export interface MultiEngineStageConfig {
  id: string;
  roleName: string;
  providerId: number | null;
  modelName?: string;
  instruction: string;
}

export interface MultiEnginePreset {
  id: string;
  name: string;
  description: string;
  stages: MultiEngineStageConfig[];
}

export interface MultiEngineTeamConfig {
  presetId: string;
  stages: MultiEngineStageConfig[];
}

export interface HandoffPacketInput {
  fromEngine: string;
  toEngine: string;
  projectName?: string;
  projectDir?: string;
  contextSummary?: string;
  recentMessages: Array<{ role: 'user' | 'assistant'; content: string }>;
}

export interface StageRunSnapshot {
  id: string;
  roleName: string;
  engineLabel: string;
  status: 'pending' | 'running' | 'done' | 'error';
  output: string;
  elapsedMs: number;
  error?: string;
}

export interface PipelineRunInput {
  task: string;
  stages: MultiEngineStageConfig[];
  originalProviderId: number | null;
  originalModelName?: string;
  resolveEngineLabel?: (stage: MultiEngineStageConfig) => string;
  switchEngine: (providerId: number, modelName?: string) => Promise<void>;
  runStage: (stage: MultiEngineStageConfig, stagePrompt: string, stageIndex: number) => Promise<string>;
  onUpdate?: (snapshots: StageRunSnapshot[]) => void;
}

export interface PipelineRunResult {
  stages: StageRunSnapshot[];
  combinedMarkdown: string;
}

export const MULTI_ENGINE_TEAM_STORAGE_KEY = 'mianshi.multi_engine.team.v1';

export const ORCHESTRATION_PRESETS: MultiEnginePreset[] = [
  {
    id: 'dev-triad',
    name: '研发铁三角（规划 → 编码 → 审查）',
    description: 'Claude 擅长架构规划、Codex/Pi 擅长快速编码、另一模型交叉审查，分工接力输出高质量方案',
    stages: [
      {
        id: 'plan',
        roleName: '架构规划师 (Planner)',
        providerId: null,
        instruction: '负责拆解需求、明确边界与核心数据结构/模块划分，输出精炼实施计划（避免冗长代码）。',
      },
      {
        id: 'code',
        roleName: '全栈编码手 (Coder)',
        providerId: null,
        instruction: '严格依据上游架构规划，编写完整、清晰、类型安全的最小工程实现代码与关键测试点。',
      },
      {
        id: 'review',
        roleName: '红队审查官 (Reviewer)',
        providerId: null,
        instruction: '对上游方案与代码做独立红队评审，指出潜在并发/边界/安全/性能隐患，并给出最终整合建议。',
      },
    ],
  },
  {
    id: 'arch-review',
    name: '架构双人评审（方案设计 → 红队挑刺）',
    description: '由主引擎输出完整设计方案，再切换至另一模型做反向压测与选型权衡',
    stages: [
      {
        id: 'architect',
        roleName: '主架构师 (Architect)',
        providerId: null,
        instruction: '提出完整的系统架构设计、Mermaid 流程图、存储与高可用方案。',
      },
      {
        id: 'critic',
        roleName: '红队评审官 (Critic)',
        providerId: null,
        instruction: '挑战上述架构假设，识别单点故障、扩展性瓶颈与成本陷阱，给出改进后的最终推荐架构。',
      },
    ],
  },
  {
    id: 'study-duo',
    name: '深度学习双师（原理导学 → 实战出题）',
    description: '一位导师负责可视化讲透底层原理，另一位考官针对薄弱点出交互式自测题',
    stages: [
      {
        id: 'mentor',
        roleName: '可视化导师 (Mentor)',
        providerId: null,
        instruction: '用通俗类比与 markmap / mermaid 图解讲透核心机制与工程实践。',
      },
      {
        id: 'examiner',
        roleName: '实战出题官 (Examiner)',
        providerId: null,
        instruction: '基于上述讲解内容，提炼 3 条核心记忆锚点，并用 ```study_quiz 代码块出一道高质量随堂自测题。',
      },
    ],
  },
];

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function loadMultiEngineTeamConfig(storage?: StorageLike): MultiEngineTeamConfig {
  const fallback: MultiEngineTeamConfig = {
    presetId: ORCHESTRATION_PRESETS[0].id,
    stages: ORCHESTRATION_PRESETS[0].stages.map((s) => ({ ...s })),
  };
  const store = resolveStorage(storage);
  if (!store) return fallback;
  try {
    const raw = store.getItem(MULTI_ENGINE_TEAM_STORAGE_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<MultiEngineTeamConfig> | null;
    if (!parsed || !Array.isArray(parsed.stages) || !parsed.stages.length) return fallback;
    return {
      presetId: typeof parsed.presetId === 'string' ? parsed.presetId : fallback.presetId,
      stages: parsed.stages.map((s, idx) => ({
        id: String(s.id || `stage_${idx + 1}`),
        roleName: String(s.roleName || `角色 ${idx + 1}`),
        providerId: typeof s.providerId === 'number' ? s.providerId : null,
        modelName: typeof s.modelName === 'string' ? s.modelName : undefined,
        instruction: String(s.instruction || ''),
      })),
    };
  } catch {
    return fallback;
  }
}

export function saveMultiEngineTeamConfig(
  config: MultiEngineTeamConfig,
  storage?: StorageLike,
): MultiEngineTeamConfig {
  const clean: MultiEngineTeamConfig = {
    presetId: config.presetId || 'custom',
    stages: config.stages.map((s) => ({ ...s })),
  };
  const store = resolveStorage(storage);
  if (store) {
    try {
      store.setItem(MULTI_ENGINE_TEAM_STORAGE_KEY, JSON.stringify(clean));
    } catch {
      // ignore
    }
  }
  return clean;
}

/**
 * 参考 T3 Code 统一控制面协议：在单会话中途热切换引擎（如 Claude Code -> Codex / Pi / API）时，
 * 生成紧凑的 Handoff Context Packet，确保新引擎无缝接管且不丢上下文。
 */
export function buildSeamlessHandoffPacket(input: HandoffPacketInput): string {
  const lines: string[] = [
    `【无感引擎切换交接包 (Handoff: ${input.fromEngine} → ${input.toEngine})】`,
    '你正在无缝接管当前同一对话线程，请直接延续前序语境作答，不要向用户重复自我介绍或询问已给出的背景。',
  ];
  if (input.projectName) {
    lines.push(`- 当前项目：${input.projectName}${input.projectDir ? ` (${input.projectDir})` : ''}`);
  }
  if (input.contextSummary?.trim()) {
    lines.push(`- 历史压缩摘要：${input.contextSummary.trim().slice(0, 600)}`);
  }
  const recent = (input.recentMessages || []).slice(-6);
  if (recent.length) {
    lines.push('- 最近对话脉络：');
    for (const msg of recent) {
      const label = msg.role === 'user' ? '用户' : '前序引擎';
      const excerpt = msg.content.replace(/\s+/g, ' ').trim().slice(0, 260);
      if (excerpt) lines.push(`  * [${label}] ${excerpt}`);
    }
  }
  return lines.join('\n');
}

/**
 * 多引擎分工协同执行管线：
 * 依次将各阶段切换至绑定引擎（未绑定则沿用当前引擎），把上游接力产出精炼传入下一阶段，
 * 全部结束后在 finally 中无感恢复用户原来的主引擎。
 */
export async function executeMultiEnginePipeline(
  input: PipelineRunInput,
): Promise<PipelineRunResult> {
  const snapshots: StageRunSnapshot[] = input.stages.map((s) => ({
    id: s.id,
    roleName: s.roleName,
    engineLabel: input.resolveEngineLabel ? input.resolveEngineLabel(s) : s.modelName || '当前主引擎',
    status: 'pending',
    output: '',
    elapsedMs: 0,
  }));

  const emitUpdate = () => {
    input.onUpdate?.(snapshots.map((s) => ({ ...s })));
  };
  emitUpdate();

  let currentProviderId = input.originalProviderId;
  let currentModelName = input.originalModelName;
  const priorOutputs: Array<{ roleName: string; output: string }> = [];

  try {
    for (let i = 0; i < input.stages.length; i++) {
      const stage = input.stages[i];
      snapshots[i].status = 'running';
      emitUpdate();

      const started = Date.now();
      try {
        if (
          stage.providerId !== null &&
          (stage.providerId !== currentProviderId || (stage.modelName && stage.modelName !== currentModelName))
        ) {
          await input.switchEngine(stage.providerId, stage.modelName);
          currentProviderId = stage.providerId;
          currentModelName = stage.modelName;
        }

        const handoffSections = priorOutputs
          .map(
            (p, idx) =>
              `### 前序阶段 ${idx + 1}：${p.roleName} 产出\n${p.output.slice(0, 3500)}`,
          )
          .join('\n\n');

        const stagePrompt = [
          `【多引擎分工协同 · 第 ${i + 1}/${input.stages.length} 阶段】`,
          `你的角色：${stage.roleName}`,
          `职责要求：${stage.instruction}`,
          `【用户总任务】\n${input.task}`,
          handoffSections ? `【上游接力上下文】\n${handoffSections}` : '',
          '请直接输出本阶段高质量交付内容，清晰结构化，方便下游角色或用户直接使用。',
        ]
          .filter(Boolean)
          .join('\n\n');

        const output = await input.runStage(stage, stagePrompt, i);
        snapshots[i].status = 'done';
        snapshots[i].output = output.trim();
        snapshots[i].elapsedMs = Date.now() - started;
        priorOutputs.push({ roleName: stage.roleName, output: snapshots[i].output });
        emitUpdate();
      } catch (err: unknown) {
        snapshots[i].status = 'error';
        snapshots[i].error = String(err);
        snapshots[i].elapsedMs = Date.now() - started;
        emitUpdate();
        break;
      }
    }
  } finally {
    if (
      input.originalProviderId !== null &&
      (currentProviderId !== input.originalProviderId || currentModelName !== input.originalModelName)
    ) {
      try {
        await input.switchEngine(input.originalProviderId, input.originalModelName);
      } catch {
        // ignore restore error
      }
    }
  }

  const combinedMarkdown = snapshots
    .filter((s) => s.output || s.error)
    .map((s, idx) => {
      const dur = s.elapsedMs ? ` · ${(s.elapsedMs / 1000).toFixed(1)}s` : '';
      const header = `## 阶段 ${idx + 1}：${s.roleName}（${s.engineLabel}${dur}）`;
      return s.error ? `${header}\n\n> 执行异常：${s.error}` : `${header}\n\n${s.output}`;
    })
    .join('\n\n');

  return {
    stages: snapshots,
    combinedMarkdown,
  };
}
