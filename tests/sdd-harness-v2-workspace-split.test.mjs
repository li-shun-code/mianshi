import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = '/Users/ls/code/mianshi';
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');

test('T-008 (AC-9): AssistantWorkspaceView.vue is decomposed into modular workspace components and composable', () => {
  const view = read('src/views/AssistantWorkspaceView.vue');
  const comps = [
    'WorkspaceHeaderBar',
    'WorkspaceMessageList',
    'WorkspaceComposer',
    'WorkspaceRightCanvas',
  ];
  for (const name of comps) {
    const compPath = path.join(root, `src/components/workspace/${name}.vue`);
    assert.ok(fs.existsSync(compPath), `missing extracted component src/components/workspace/${name}.vue`);
    assert.ok(view.includes(name), `AssistantWorkspaceView.vue must import and mount ${name}`);
  }
  assert.ok(
    view.includes('useWorkspaceAgentFeatures'),
    'AssistantWorkspaceView.vue must integrate useWorkspaceAgentFeatures composable',
  );
  // Constitution: zero native popups in extracted components
  for (const name of comps) {
    const content = read(`src/components/workspace/${name}.vue`);
    assert.doesNotMatch(content, /\bwindow\.(alert|confirm|prompt)\s*\(/, `${name}.vue must not use native popups`);
  }
});
