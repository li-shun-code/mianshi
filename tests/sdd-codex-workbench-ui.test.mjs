import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();

function makeMemoryStorage() {
  const map = new Map();
  return {
    getItem(k) {
      return map.has(k) ? map.get(k) : null;
    },
    setItem(k, v) {
      map.set(k, String(v));
    },
    removeItem(k) {
      map.delete(k);
    },
  };
}

test('AC-2: resumeChatHistory supports Pin, Fork (by turn), and Worktree executionTarget with backward compatibility', async () => {
  const mod = await import('../src/utils/resumeChatHistory.ts');
  assert.equal(typeof mod.togglePinChatSession, 'function', 'togglePinChatSession must be exported');
  assert.equal(typeof mod.forkChatSession, 'function', 'forkChatSession must be exported');
  assert.equal(typeof mod.setSessionExecutionTarget, 'function', 'setSessionExecutionTarget must be exported');

  const storage = makeMemoryStorage();
  const greeting = { role: 'assistant', content: 'hello' };
  const ns = 'project:demo';

  // Legacy session without new fields loads cleanly
  storage.setItem(
    mod.storageKeyFor(ns),
    JSON.stringify({
      activeSessionId: 'legacy_1',
      sessions: [
        {
          id: 'legacy_1',
          title: '旧会话',
          createdAt: '2026-12-01T00:00:00Z',
          updatedAt: '2026-12-01T00:00:00Z',
          messages: [
            { role: 'user', content: '第一轮问题' },
            { role: 'assistant', content: '第一轮回答' },
            { role: 'user', content: '第二轮问题' },
            { role: 'assistant', content: '第二轮回答' },
          ],
        },
      ],
    }),
  );

  const loaded = mod.loadChatSessions(ns, greeting, storage);
  assert.equal(loaded.sessions.length, 1);
  assert.equal(loaded.sessions[0].id, 'legacy_1');

  // Create a newer session, then pin legacy_1 -> legacy_1 must sort first
  const withSecond = mod.createChatSession(ns, greeting, storage);
  assert.equal(withSecond.sessions[0].id, withSecond.activeSessionId);

  const pinned = mod.togglePinChatSession(ns, 'legacy_1', greeting, storage);
  assert.equal(pinned.sessions[0].id, 'legacy_1', 'pinned session must sort to the top');
  assert.equal(pinned.sessions[0].pinned, true);

  // Set Worktree execution target
  const withWt = mod.setSessionExecutionTarget(
    ns,
    'legacy_1',
    { mode: 'worktree', worktreePath: '/tmp/wt-feat', branch: 'feat/codex-ui' },
    greeting,
    storage,
  );
  const wtSession = withWt.sessions.find((s) => s.id === 'legacy_1');
  assert.deepEqual(wtSession?.executionTarget, {
    mode: 'worktree',
    worktreePath: '/tmp/wt-feat',
    branch: 'feat/codex-ui',
  });

  // Fork legacy_1 up to messageIndex 1 (first user + first assistant only)
  const forked = mod.forkChatSession(ns, 'legacy_1', 1, greeting, storage);
  assert.ok(forked.forkedSessionId, 'forkChatSession must return new forkedSessionId');
  const forkedRec = forked.state.sessions.find((s) => s.id === forked.forkedSessionId);
  assert.ok(forkedRec, 'forked session must exist in state');
  assert.equal(forkedRec.messages.length, 2, 'forked session must keep messages 0..1');
  assert.equal(forkedRec.forkedFrom?.sessionId, 'legacy_1');
  assert.equal(forkedRec.forkedFrom?.messageIndex, 1);
  assert.equal(forked.state.activeSessionId, forked.forkedSessionId);
});

test('AC-1: themeStore provides toggleLightDarkTheme and main.css defines Codex Light/Dark tokens with zero purple', async () => {
  const themeMod = await import('../src/utils/themeStore.ts');
  assert.equal(typeof themeMod.toggleLightDarkTheme, 'function', 'toggleLightDarkTheme must be exported');

  const storage = makeMemoryStorage();
  const initial = themeMod.getActiveTheme(storage);
  assert.equal(initial.isDark, false);

  const dark = themeMod.toggleLightDarkTheme(storage);
  assert.equal(dark.isDark, true, 'toggling from light must switch to dark theme');

  const backToLight = themeMod.toggleLightDarkTheme(storage);
  assert.equal(backToLight.isDark, false, 'toggling from dark must restore light theme');
  assert.equal(backToLight.id, initial.id);

  const css = fs.readFileSync(path.join(ROOT, 'src/styles/main.css'), 'utf8');
  assert.match(css, /--cx-bg:/, 'main.css must define --cx-bg Codex token');
  assert.match(css, /--cx-surface:/, 'main.css must define --cx-surface Codex token');
  assert.match(css, /--cx-border:/, 'main.css must define --cx-border Codex token');
  assert.match(css, /--cx-diff-add-bg:/, 'main.css must define --cx-diff-add-bg token');
  assert.match(css, /html\.devnote-dark/, 'main.css must define dark theme token overrides');
});

test('AC-3, AC-5, AC-7: Codex components & views exist and strictly follow zero-purple / zero-native-popup constitution', () => {
  const requiredFiles = [
    'src/components/workspace/CodexWorkbenchPane.vue',
    'src/components/workspace/CodexTerminalDock.vue',
    'src/views/AssistantWorkspaceView.vue',
    'src/views/KnowledgeView.vue',
    'src/components/SettingsModal.vue',
    'src/App.vue',
  ];

  for (const rel of requiredFiles) {
    const abs = path.join(ROOT, rel);
    assert.ok(fs.existsSync(abs), `Required Codex UI file missing: ${rel}`);
    const content = fs.readFileSync(abs, 'utf8');
    assert.doesNotMatch(
      content,
      /\b(?:bg|text|border|ring)-(?:purple|violet|indigo)-\d{2,3}\b/,
      `${rel} must not use purple/violet/indigo accent classes`,
    );
    assert.doesNotMatch(
      content,
      /\bwindow\.(?:alert|confirm|prompt)\s*\(/,
      `${rel} must not use native browser popups`,
    );
  }

  // SettingsModal must not use harsh bg-blue-50 text-blue-700 active nav states
  const settingsContent = fs.readFileSync(path.join(ROOT, 'src/components/SettingsModal.vue'), 'utf8');
  assert.doesNotMatch(
    settingsContent,
    /bg-blue-50\s+text-blue-700/,
    'SettingsModal active tab should use Codex Slate neutral styling rather than bright blue-50/700',
  );
});
