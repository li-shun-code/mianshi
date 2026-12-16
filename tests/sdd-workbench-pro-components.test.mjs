import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-005 (AC-3, AC-4, AC-5, AC-8): tauri.ts bridges new rule, SDD, usage event & workspace chat options', () => {
  const api = read('src/api/tauri.ts');
  assert.match(api, /readProjectRuleFiles\s*:/);
  assert.match(api, /readProjectSddState\s*:/);
  assert.match(api, /initProjectSddConstitution\s*:/);
  assert.match(api, /onProjectChatUsage\s*:/);
  assert.match(api, /project-chat-usage/);
  assert.match(api, /enabledRuleFiles\??:/);
  assert.match(api, /postEditHook\??:/);
  assert.match(api, /activePlanContext\??:/);
  assert.match(api, /sddPhaseHint\??:/);
});

test('T-005 (AC-1, AC-2): PlanModeCard.vue supports clarification Q&A, editable steps, dual approval & resume', () => {
  const cardPath = path.join(ROOT, 'src/components/PlanModeCard.vue');
  assert.ok(fs.existsSync(cardPath), 'src/components/PlanModeCard.vue must exist');
  const src = fs.readFileSync(cardPath, 'utf8');

  assert.match(src, /提交澄清并生成计划/);
  assert.match(src, /批准并自动改文件/);
  assert.match(src, /批准并逐步询问/);
  assert.match(src, /继续未完成步骤/);
  assert.match(src, /accept_edits/);
  assert.match(src, /'ask'|"ask"/);

  // Constitution compliance: zero purple accents, zero native popups
  assert.doesNotMatch(src, /purple-|violet-|indigo-|#7c3aed|#6366f1/i);
  assert.doesNotMatch(src, /\b(?:window\.)?(?:alert|confirm|prompt)\s*\(/);
});

test('T-005 (AC-3): SddWorkflowDrawer.vue renders phase stages, constitution preview & 1-click workflow actions', () => {
  const drawerPath = path.join(ROOT, 'src/components/SddWorkflowDrawer.vue');
  assert.ok(fs.existsSync(drawerPath), 'src/components/SddWorkflowDrawer.vue must exist');
  const src = fs.readFileSync(drawerPath, 'utf8');

  assert.match(src, /SDD_STAGE_STEPS/);
  assert.match(src, /初始化宪章/);
  assert.match(src, /启动新特性|发起新特性/);
  assert.match(src, /发起 Bugfix/);
  assert.match(src, /推进下一阶段/);

  // Constitution compliance
  assert.doesNotMatch(src, /purple-|violet-|indigo-|#7c3aed|#6366f1/i);
  assert.doesNotMatch(src, /\b(?:window\.)?(?:alert|confirm|prompt)\s*\(/);
});
