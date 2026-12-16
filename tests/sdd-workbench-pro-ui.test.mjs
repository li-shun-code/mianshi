import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-006 (AC-1, AC-2): AssistantWorkspaceView integrates PlanModeCard, <plan_progress> sync, dual approval & resume', () => {
  const view = read('src/views/AssistantWorkspaceView.vue');
  assert.match(view, /PlanModeCard/);
  assert.match(view, /parsePlanQuestionsBlock/);
  assert.match(view, /parseExecutionPlanBlock/);
  assert.match(view, /applyPlanProgress/);
  assert.match(view, /buildActivePlanContextString/);
  assert.match(view, /activePlanContext/);
  assert.match(view, /handleApprovePlan/);
  assert.match(view, /handleResumePlan/);
});

test('T-006 (AC-3, AC-4): AssistantWorkspaceView integrates SddWorkflowDrawer, SDD pill, rule badge & toggles', () => {
  const view = read('src/views/AssistantWorkspaceView.vue');
  assert.match(view, /SddWorkflowDrawer/);
  assert.match(view, /readProjectSddState/);
  assert.match(view, /initProjectSddConstitution/);
  assert.match(view, /sddPhaseHint/);
  assert.match(view, /readProjectRuleFiles/);
  assert.match(view, /enabledRuleFiles/);
  assert.match(view, /show_rules/);
});

test('T-006 (AC-5, AC-6, AC-8): AssistantWorkspaceView integrates Token meter, auto-checkpoint rewind/fork & Post-Edit Hook', () => {
  const view = read('src/views/AssistantWorkspaceView.vue');
  // Token live metering + 80% compact prompt
  assert.match(view, /onProjectChatUsage/);
  assert.match(view, /computeContextMeter/);
  assert.match(view, /tokenMeter/);

  // Turn-level auto checkpoint, rewind modal & edit/resend fork
  assert.match(view, /gitCreateCheckpoint/);
  // Rewinding conversation history must never write into the user's working tree.
  assert.doesNotMatch(view, /gitRestoreCheckpoint|rewindRestoreCode/);
  assert.doesNotMatch(read('src/components/GitWorkspaceDrawer.vue'), /gitRestoreCheckpoint|handleRestoreCheckpoint/);
  assert.match(view, /只回滚对话，不会修改项目文件/);
  assert.match(view, /messages\.value = messages\.value\.slice\(0, idx\)/);
  assert.match(view, /checkpointRef/);
  assert.match(view, /编辑重发/);
  assert.match(view, /回滚到此轮/);

  // Post-Edit Hook config & forwarding
  assert.match(view, /postEditHook/);
  assert.match(view, /postEditHookEnabled/);
});

test('T-006 (AC-9): AssistantWorkspaceView obeys constitution red lines (no purple accents, no native popups)', () => {
  const view = read('src/views/AssistantWorkspaceView.vue');
  assert.doesNotMatch(view, /\bwindow\.(alert|confirm|prompt)\s*\(/);
  assert.doesNotMatch(view, /(?:bg|text|border)-(?:purple|violet|indigo|fuchsia)-/);
});
