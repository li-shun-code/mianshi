import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = '/Users/ls/code/mianshi';
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');

test('T-009 (AC-10): ResumeView.vue is decomposed into modular resume dialog components', () => {
  const view = read('src/views/ResumeView.vue');
  const comps = ['ResumePreviewDialog', 'ResumeImportModal', 'ResumeHighlightDialog'];
  for (const name of comps) {
    const compPath = path.join(root, `src/components/resume/${name}.vue`);
    assert.ok(fs.existsSync(compPath), `missing extracted component src/components/resume/${name}.vue`);
    assert.ok(view.includes(name), `ResumeView.vue must import and mount ${name}`);
  }
});

test('T-009 (AC-10): SshManagerModal.vue is decomposed into modular SSH components', () => {
  const modal = read('src/components/SshManagerModal.vue');
  const comps = ['SshHostFormDialog', 'SshTerminalPane', 'SshFileBrowserPane'];
  for (const name of comps) {
    const compPath = path.join(root, `src/components/ssh/${name}.vue`);
    assert.ok(fs.existsSync(compPath), `missing extracted component src/components/ssh/${name}.vue`);
    assert.ok(modal.includes(name), `SshManagerModal.vue must import and mount ${name}`);
  }
});
