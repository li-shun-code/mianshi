import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = '/Users/ls/code/mianshi';
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');

const NINE_SDD_SLUGS = [
  'sdd',
  'sdd-spec',
  'sdd-plan',
  'tdd-red',
  'tdd-green',
  'sdd-verify',
  'sdd-bugfix',
  'sdd-research',
  'sdd-retro',
];

test('T-007 (AC-1): skillStore.ts embeds all 9 built-in SDD+TDD skills as standard SKILL.md entries', () => {
  const store = read('src/utils/skillStore.ts');
  for (const slug of NINE_SDD_SLUGS) {
    assert.ok(
      store.includes(`'${slug}'`) || store.includes(`"${slug}"`),
      `skillStore.ts must include built-in SDD+TDD skill "${slug}"`,
    );
  }
});

test('T-007 (AC-4, AC-5, AC-7, AC-9): useWorkspaceAgentFeatures.ts manages runtime skills, project memory, hooks & layered settings', () => {
  const composable = read('src/composables/useWorkspaceAgentFeatures.ts');
  assert.match(composable, /export\s+function\s+useWorkspaceAgentFeatures\s*\(/);
  assert.match(composable, /listRuntimeSkills/);
  assert.match(composable, /loadRuntimeSkill/);
  assert.match(composable, /readProjectMemory/);
  assert.match(composable, /writeProjectMemory/);
  assert.match(composable, /readProjectSettingsAndHooks/);
  assert.match(composable, /saveProjectSettingsAndHooks/);
});
