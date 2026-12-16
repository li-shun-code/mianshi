export interface ProjectSddStateView {
  initialized: boolean;
  hasConstitution: boolean;
  constitutionPreview: string;
  activeFeature: string | null;
  phase: string;
  specApproved: boolean;
  planApproved: boolean;
  tasksCompleted: number;
  tasksTotal: number;
  updatedAt: string;
}

export const SDD_PHASES = [
  'SPEC_DRAFTING',
  'SPEC_REVIEW',
  'PLAN_DRAFTING',
  'PLAN_REVIEW',
  'TDD_RED',
  'TDD_GREEN',
  'VERIFY_DONE',
  'DONE',
] as const;

export type SddPhase = (typeof SDD_PHASES)[number] | 'UNINITIALIZED' | 'IDLE';

export const SDD_STAGE_STEPS = [
  { key: 'SPEC', label: 'Spec 规格', phases: ['SPEC_DRAFTING', 'SPEC_REVIEW'] },
  { key: 'PLAN', label: 'Plan 设计', phases: ['PLAN_DRAFTING', 'PLAN_REVIEW'] },
  { key: 'RED', label: 'TDD Red', phases: ['TDD_RED'] },
  { key: 'GREEN', label: 'TDD Green', phases: ['TDD_GREEN'] },
  { key: 'VERIFY', label: 'Verify 验收', phases: ['VERIFY_DONE', 'DONE'] },
] as const;

export const DEFAULT_CONSTITUTION_TEMPLATE = `# Project Constitution

## 1. Tech Stack & Boundaries
- 明确项目核心语言、框架、数据库与禁止引入的重型依赖。

## 2. Coding & UI Standards
- 保持清晰模块边界与类型安全，严禁无意义桩代码、TODO 占位与空 catch 吞异常。
- 所有破坏性或删除类操作必须经过显式二次确认。

## 3. Security Red Lines
- 严禁将密钥、Token 或 \`.env*\` 等敏感文件暴露至日志或 AI 上下文。
- 文件读写与命令执行严格限定在授权项目根目录内。

## 4. Verification Gates
- 每次改动交付前必须通过对应自动化测试与构建门禁。
`;

export function getNextSddPhase(phase?: string | null): string {
  const norm = String(phase || '').trim().toUpperCase();
  const idx = (SDD_PHASES as readonly string[]).indexOf(norm);
  if (idx < 0) return 'SPEC_DRAFTING';
  if (idx >= SDD_PHASES.length - 1) return 'DONE';
  return SDD_PHASES[idx + 1];
}

export function formatSddBadgeLabel(state?: ProjectSddStateView | null): string {
  if (!state || !state.initialized) {
    return 'SDD · 初始化';
  }
  const phase = state.phase && state.phase !== 'UNINITIALIZED' ? state.phase : 'IDLE';
  if (state.tasksTotal > 0) {
    return `SDD · ${phase} ${state.tasksCompleted}/${state.tasksTotal}`;
  }
  return `SDD · ${phase}`;
}

export function buildSddPhaseHint(state?: ProjectSddStateView | null): string {
  if (!state || !state.initialized) {
    return '当前项目尚未初始化 .sdd/ 工程工作流；若用户使用 /sdd，请引导先建立项目宪章与 Spec 规格。';
  }
  const feat = state.activeFeature || '（尚无活跃特性）';
  const progress = state.tasksTotal > 0 ? `${state.tasksCompleted}/${state.tasksTotal}` : '未拆解';
  return `当前项目内置 SDD+TDD 状态：活跃特性=${feat}，阶段=${state.phase}，spec_approved=${state.specApproved}，plan_approved=${state.planApproved}，任务进度=${progress}。请严格遵循 Spec -> Plan -> TDD Red -> TDD Green -> Verify 门禁推进，不要跳过红测或需求确认。`;
}

export function buildSddSlashPrompt(
  state?: ProjectSddStateView | null,
  userInput = '',
): string {
  const goal = userInput.trim();
  const phase = state?.initialized ? state.phase : 'SPEC_DRAFTING';
  const stageGuide =
    phase === 'PLAN_DRAFTING' || phase === 'PLAN_REVIEW'
      ? '请进入 SDD Plan 阶段：基于已确认规格输出结构化的 ```execution_plan 执行计划与任务拆解，待我批准后再进入 TDD Red。'
      : phase === 'TDD_RED' || phase === 'TDD_GREEN'
        ? '请按 SDD TDD 阶段推进：先写失败红测再写最小真实实现，并在每完成一步时输出 `<plan_progress id="..." status="done" note="..." />`。'
        : '请进入 SDD Spec 阶段：先识别核心需求歧义，输出结构化 ```plan_questions 澄清问答卡（每题标明推荐项），待我确认后再锁定 spec.md 并给出 ```execution_plan。';

  return [
    `【内置 SDD+TDD 工作流 · 当前阶段：${phase}】`,
    stageGuide,
    goal ? `\n本次需求：${goal}` : '\n请结合当前项目状态告诉我下一步要确认或推进的内容。',
  ].join('\n');
}

export function buildBugfixSlashPrompt(userInput = ''): string {
  const symptom = userInput.trim();
  return [
    '【内置 SDD Bugfix 根因修复工作流】',
    '请严格按以下 5 步执行，禁止表面兜底或吞异常：',
    '1. 复现与定界：先只读定位精确出错文件、行号与调用链；',
    '2. 根因分析：明确根因机制及同类代码影响面；',
    '3. 回归红测（TDD Red）：先写能稳定复现该缺陷的失败测试；',
    '4. 最小根因修复与验证（TDD Green）：完成最小修复并跑通测试与构建；',
    '5. 简要复盘：提炼 1 条可沉淀到 `.sdd/constitution.md` 的防呆规则。',
    symptom ? `\n缺陷描述：${symptom}` : '\n请先向我确认需要排查的具体报错现象与复现路径。',
  ].join('\n');
}
