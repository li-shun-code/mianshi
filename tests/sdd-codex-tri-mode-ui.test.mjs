import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-003 / AC-1 & AC-2: AssistantWorkspaceView integrates tri-mode selector, first-turn lock, and default mode routing', () => {
  const src = read('src/views/AssistantWorkspaceView.vue');

  assert.match(src, /ASSISTANT_MODES/, 'Must import and render ASSISTANT_MODES');
  assert.match(src, /getDefaultAssistantMode/, 'Must use getDefaultAssistantMode for fresh sessions');
  assert.match(src, /normalizeAssistantMode/, 'Must normalize lockedMode including legacy code -> work');
  assert.match(src, /isModeLocked/, 'Must compute isModeLocked from lockedMode or first user message');
  assert.match(src, /lockSessionMode\(/, 'Must call lockSessionMode on first user turn');
  assert.match(src, /activeModeMeta/, 'Must bind empty state and placeholder to activeModeMeta');
});

test('T-003 / AC-5: AssistantWorkspaceView differentiates controls and renders Study Companion Bar in study mode', () => {
  const src = read('src/views/AssistantWorkspaceView.vue');

  assert.match(src, /activeMode === 'work'/, 'Permission dropdown and repo Diff must be scoped to work mode');
  assert.match(src, /activeMode === 'study'/, 'Must conditionally render study mode UI');
  assert.match(src, /study-companion-bar/, 'Must render dedicated study-companion-bar in study mode');
  assert.match(src, /生成学习大纲/, 'Study bar must provide quick outline action');
  assert.match(src, /生成思维导图/, 'Study bar must provide quick mindmap action');
  assert.match(src, /随堂自测/, 'Study bar must provide quick quiz action');
  assert.doesNotMatch(src, /CollapsibleAiMessage/, 'Must NOT re-introduce CollapsibleAiMessage');
  assert.doesNotMatch(src, /\b(indigo|purple|violet)-/i, 'Must maintain zero purple/indigo theme compliance');
});
