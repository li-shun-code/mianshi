import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

function extractScriptSetup(vueSource) {
  const m = vueSource.match(/<script\s+setup[^>]*>([\s\S]*?)<\/script>/);
  assert.ok(m, 'should contain <script setup> block');
  return m[1];
}

test('T-001 / AC-1: AssistantWorkspaceView declares rightPanelOpen before immediate watch to prevent TDZ crash', () => {
  const script = extractScriptSetup(read('src/views/AssistantWorkspaceView.vue'));
  const declIdx = script.search(/\bconst\s+rightPanelOpen\s*=\s*ref\(/);
  assert.ok(declIdx >= 0, 'rightPanelOpen ref declaration must exist');

  // Find every watch(..., { immediate: true }) that references rightPanelOpen
  const immediateWatchRegex = /watch\s*\([\s\S]*?\{\s*immediate\s*:\s*true\s*\}\s*\)/g;
  let match;
  let checked = 0;
  while ((match = immediateWatchRegex.exec(script)) !== null) {
    if (match[0].includes('rightPanelOpen')) {
      checked += 1;
      assert.ok(
        declIdx < match.index,
        `TDZ violation: rightPanelOpen declared at offset ${declIdx} after immediate watch at offset ${match.index}`,
      );
    }
  }
  assert.ok(checked > 0, 'should verify at least one immediate watch referencing rightPanelOpen');
});

test('T-001 / AC-1: All immediate watchers in AssistantWorkspaceView only touch already-declared refs', () => {
  const script = extractScriptSetup(read('src/views/AssistantWorkspaceView.vue'));
  const criticalRefs = [
    'rightPanelOpen',
    'browserDrawerOpen',
    'browserInitialUrl',
    'activeProject',
    'activeSession',
  ];

  const immediateWatchRegex = /watch\s*\([\s\S]*?\{\s*immediate\s*:\s*true\s*\}\s*\)/g;
  let match;
  while ((match = immediateWatchRegex.exec(script)) !== null) {
    for (const refName of criticalRefs) {
      const refUse = new RegExp(`\\b${refName}\\.value\\b`);
      if (refUse.test(match[0])) {
        const declRe = new RegExp(`\\b(?:const|let)\\s+${refName}\\s*=`);
        const declIdx = script.search(declRe);
        assert.ok(declIdx >= 0, `${refName} must be declared in script setup`);
        assert.ok(
          declIdx < match.index,
          `TDZ violation: ${refName} declared at ${declIdx} after immediate watch at ${match.index}`,
        );
      }
    }
  }
});

test('T-001 / AC-2: App.vue passes reactive pendingBrowserRequest prop to AssistantWorkspaceView for cross-view open', () => {
  const appVue = read('src/App.vue');
  const workspaceVue = read('src/views/AssistantWorkspaceView.vue');

  assert.match(
    appVue,
    /pendingBrowserRequest/,
    'App.vue must track pendingBrowserRequest reactive state',
  );
  assert.match(
    appVue,
    /:pending-browser-request="pendingBrowserRequest"/,
    'App.vue must bind :pending-browser-request to AssistantWorkspaceView',
  );
  assert.match(
    appVue,
    /@browser-request-handled=/,
    'App.vue must listen to @browser-request-handled to clear consumed request',
  );

  const wsScript = extractScriptSetup(workspaceVue);
  assert.match(
    wsScript,
    /pendingBrowserRequest\??\s*:/,
    'AssistantWorkspaceView must declare pendingBrowserRequest prop',
  );
  assert.match(
    wsScript,
    /browser-request-handled/,
    'AssistantWorkspaceView must emit browser-request-handled after opening drawer',
  );
});

test('T-001 / DEC-002: Unused legacy src/views/ProjectsView.vue is deleted with zero references', () => {
  const legacyPath = path.join(ROOT, 'src/views/ProjectsView.vue');
  assert.equal(fs.existsSync(legacyPath), false, 'src/views/ProjectsView.vue should be deleted');
});
