import test from 'node:test';
import assert from 'node:assert/strict';

test('T-002 (AC-1, AC-2): planModeStore parses plan_questions, execution_plan, plan_progress and builds prompts safely', async () => {
  const mod = await import('../src/utils/planModeStore.ts');

  const qRaw = [
    '先确认两个问题：',
    '```plan_questions',
    JSON.stringify({
      title: '需求澄清',
      questions: [
        {
          id: 'q1',
          title: '持久化方式？',
          multiSelect: false,
          options: [
            { label: '本地 SQLite', value: 'sqlite', recommended: true },
            { label: '仅内存', value: 'memory' },
          ],
        },
      ],
    }),
    '```',
  ].join('\n');

  const parsedQ = mod.parsePlanQuestionsBlock(qRaw);
  assert.ok(parsedQ);
  assert.equal(parsedQ.questions.length, 1);
  assert.equal(parsedQ.questions[0].options[0].recommended, true);

  // Truncated streaming JSON must return null without throwing
  assert.equal(mod.parsePlanQuestionsBlock('```plan_questions\n{"questions":[{"id":"q1"'), null);

  const pRaw = [
    '方案如下：',
    '```execution_plan',
    JSON.stringify({
      planId: 'plan-1',
      title: '实现 Token 计量',
      summary: '后端透传 usage，前端展示进度条',
      steps: [
        { id: 's1', title: '解析 SSE usage', detail: '支持降级重试', files: ['src-tauri/src/ai_engine.rs'] },
        { id: 's2', title: '前端状态胶囊', detail: '超过 80% 提示压缩' },
      ],
    }),
    '```',
  ].join('\n');

  const parsedPlan = mod.parseExecutionPlanBlock(pRaw);
  assert.ok(parsedPlan);
  assert.equal(parsedPlan.planId, 'plan-1');
  assert.equal(parsedPlan.status, 'draft');
  assert.equal(parsedPlan.steps.length, 2);
  assert.equal(parsedPlan.steps[0].enabled, true);
  assert.equal(parsedPlan.steps[0].status, 'pending');

  assert.equal(mod.parseExecutionPlanBlock('```execution_plan\n{"planId":"broken"'), null);

  const progressText =
    '已完成第一步 <plan_progress id="s1" status="done" note="已通过单测" />\n开始第二步 <plan_progress id="s2" status="in_progress" />';
  const updates = mod.parsePlanProgressTags(progressText);
  assert.equal(updates.length, 2);
  assert.deepEqual(updates[0], { id: 's1', status: 'done', note: '已通过单测' });
  assert.equal(updates[1].status, 'in_progress');

  const updated1 = mod.applyPlanProgress({ ...parsedPlan, status: 'approved' }, updates);
  assert.equal(updated1.steps[0].status, 'done');
  assert.equal(updated1.steps[1].status, 'in_progress');
  assert.equal(updated1.status, 'approved');

  const updated2 = mod.applyPlanProgress(updated1, [{ id: 's2', status: 'done' }]);
  assert.equal(updated2.status, 'completed');

  const clarifyPrompt = mod.buildClarificationSubmitPrompt(parsedQ.questions, { q1: ['sqlite'] }, '尽量轻量');
  assert.match(clarifyPrompt, /持久化方式/);
  assert.match(clarifyPrompt, /本地 SQLite|sqlite/);
  assert.match(clarifyPrompt, /尽量轻量/);

  const execPrompt = mod.buildPlanExecutionPrompt(parsedPlan, 'accept_edits');
  assert.match(execPrompt, /解析 SSE usage/);
  assert.match(execPrompt, /<plan_progress/);

  const resumePrompt = mod.buildResumeRemainingStepsPrompt(updated1);
  assert.doesNotMatch(resumePrompt, /解析 SSE usage/);
  assert.match(resumePrompt, /前端状态胶囊/);
});

test('T-002 (AC-5): tokenBudgetStore maps model limits, estimates mixed tokens, and triggers >=80% compact warning', async () => {
  const mod = await import('../src/utils/tokenBudgetStore.ts');

  assert.equal(mod.getModelContextLimit('deepseek-chat'), 64000);
  assert.equal(mod.getModelContextLimit('claude-3-7-sonnet'), 200000);
  assert.equal(mod.getModelContextLimit('gpt-4o'), 128000);
  assert.equal(mod.getModelContextLimit('unknown-custom-model'), 128000);

  const est = mod.estimateTextTokens('你好世界 hello world 12345');
  assert.ok(est > 4 && est < 30);

  const apiMeter = mod.computeContextMeter({
    modelName: 'deepseek-chat',
    apiUsage: { promptTokens: 52000, completionTokens: 2000, totalTokens: 54000, source: 'api', updatedAt: '' },
    messages: [],
    contextSummary: '',
  });
  assert.equal(apiMeter.source, 'api');
  assert.equal(apiMeter.usedTokens, 54000);
  assert.equal(apiMeter.limitTokens, 64000);
  assert.ok(apiMeter.percent >= 84);
  assert.equal(apiMeter.shouldWarnCompact, true);

  const fallbackMeter = mod.computeContextMeter({
    modelName: 'gpt-4o',
    apiUsage: null,
    messages: [{ role: 'user', content: '测试估算上下文长度'.repeat(50) }],
    contextSummary: '历史摘要',
  });
  assert.equal(fallbackMeter.source, 'estimated');
  assert.ok(fallbackMeter.usedTokens > 0);
  assert.equal(fallbackMeter.shouldWarnCompact, false);

  assert.equal(mod.formatTokenCount(18400), '18.4k');
  assert.equal(mod.formatTokenCount(850), '850');
});

test('T-002 (AC-3): sddWorkflowStore defines ordered phases, badge labels, default constitution & slash prompts', async () => {
  const mod = await import('../src/utils/sddWorkflowStore.ts');

  assert.ok(Array.isArray(mod.SDD_PHASES));
  assert.equal(mod.SDD_PHASES[0], 'SPEC_DRAFTING');
  assert.equal(mod.getNextSddPhase('SPEC_DRAFTING'), 'SPEC_REVIEW');
  assert.equal(mod.getNextSddPhase('TDD_RED'), 'TDD_GREEN');

  assert.equal(
    mod.formatSddBadgeLabel({
      initialized: false,
      hasConstitution: false,
      constitutionPreview: '',
      activeFeature: null,
      phase: 'UNINITIALIZED',
      specApproved: false,
      planApproved: false,
      tasksCompleted: 0,
      tasksTotal: 0,
      updatedAt: '',
    }),
    'SDD · 初始化',
  );

  assert.equal(
    mod.formatSddBadgeLabel({
      initialized: true,
      hasConstitution: true,
      constitutionPreview: '# Constitution',
      activeFeature: 'demo',
      phase: 'TDD_GREEN',
      specApproved: true,
      planApproved: true,
      tasksCompleted: 2,
      tasksTotal: 4,
      updatedAt: '',
    }),
    'SDD · TDD_GREEN 2/4',
  );

  assert.match(mod.DEFAULT_CONSTITUTION_TEMPLATE, /Project Constitution/);
  const sddPrompt = mod.buildSddSlashPrompt(null, '做个导出功能');
  assert.match(sddPrompt, /plan_questions|SDD/);
  assert.match(sddPrompt, /做个导出功能/);

  const bugPrompt = mod.buildBugfixSlashPrompt('登录偶发空指针');
  assert.match(bugPrompt, /复现|根因|红测|复盘/);
  assert.match(bugPrompt, /登录偶发空指针/);
});
