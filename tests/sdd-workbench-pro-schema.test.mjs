import test from 'node:test';
import assert from 'node:assert/strict';
import {
  loadChatSessions,
  saveChatSessions,
  createChatSession,
} from '../src/utils/resumeChatHistory.ts';
import {
  createProject,
  updateProject,
  loadProjects,
} from '../src/utils/projectStore.ts';
import {
  listSlashCommands,
  filterSlashCommands,
} from '../src/utils/assistantStore.ts';

function createMemoryStorage() {
  const map = new Map();
  return {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, String(v)),
    removeItem: (k) => map.delete(k),
  };
}

test('T-003 (AC-2, AC-5, AC-6): resumeChatHistory persists checkpointRef, activePlan & tokenUsage with namespace isolation', () => {
  const storage = createMemoryStorage();
  const nsA = 'proj:alpha';
  const nsB = 'proj:beta';

  const stateA = createChatSession(nsA, { role: 'assistant', content: '' }, storage);
  const sessA = stateA.sessions[0];
  sessA.messages.push({
    role: 'user',
    content: '帮我重构登录模块',
    checkpointRef: 'refs/devnote/checkpoints/cp-001',
    checkpointLabel: 'turn-1',
  });
  sessA.activePlan = {
    planId: 'plan-alpha',
    title: '重构登录模块',
    summary: '两步完成',
    status: 'approved',
    approvedPermission: 'accept_edits',
    steps: [
      { id: 's1', title: '抽离 authStore', status: 'done', enabled: true },
      { id: 's2', title: '补充单测', status: 'in_progress', enabled: true },
    ],
    updatedAt: '2026-12-16T10:00:00Z',
  };
  sessA.tokenUsage = {
    promptTokens: 12000,
    completionTokens: 1500,
    totalTokens: 13500,
    source: 'api',
    updatedAt: '2026-12-16T10:00:00Z',
  };
  saveChatSessions(nsA, stateA, storage);

  const reloadedA = loadChatSessions(nsA, { role: 'assistant', content: '' }, storage);
  const msg = reloadedA.sessions[0].messages.find((m) => m.role === 'user');
  assert.equal(msg?.checkpointRef, 'refs/devnote/checkpoints/cp-001');
  assert.equal(msg?.checkpointLabel, 'turn-1');
  assert.equal(reloadedA.sessions[0].activePlan?.planId, 'plan-alpha');
  assert.equal(reloadedA.sessions[0].activePlan?.steps.length, 2);
  assert.equal(reloadedA.sessions[0].tokenUsage?.totalTokens, 13500);
  assert.equal(reloadedA.sessions[0].tokenUsage?.source, 'api');

  const reloadedB = loadChatSessions(nsB, { role: 'assistant', content: '' }, storage);
  assert.equal(reloadedB.sessions[0].activePlan, undefined);
  assert.equal(reloadedB.sessions[0].tokenUsage, undefined);
});

test('T-003 (AC-8): projectStore persists postEditHookEnabled and postEditHookCommand', () => {
  const storage = createMemoryStorage();
  const created = createProject(
    {
      name: 'HookTest',
      role: '后端',
      postEditHookEnabled: true,
      postEditHookCommand: 'npm run build',
    },
    storage,
  );
  assert.equal(created.postEditHookEnabled, true);
  assert.equal(created.postEditHookCommand, 'npm run build');

  const loaded = loadProjects(storage).find((p) => p.id === created.id);
  assert.equal(loaded?.postEditHookEnabled, true);
  assert.equal(loaded?.postEditHookCommand, 'npm run build');

  const updated = updateProject(
    created.id,
    { postEditHookEnabled: false, postEditHookCommand: 'cargo check' },
    storage,
  );
  assert.equal(updated?.postEditHookEnabled, false);
  assert.equal(updated?.postEditHookCommand, 'cargo check');
});

test('T-003 (AC-3): assistantStore exposes built-in /sdd and /bugfix slash commands', () => {
  const all = listSlashCommands([]);
  const sddCmd = all.find((c) => c.command === '/sdd');
  const bugfixCmd = all.find((c) => c.command === '/bugfix');
  assert.ok(sddCmd, '/sdd slash command must be registered');
  assert.ok(bugfixCmd, '/bugfix slash command must be registered');
  assert.ok(filterSlashCommands('/sdd', []).some((c) => c.command === '/sdd'));
  assert.ok(filterSlashCommands('/bugfix', []).some((c) => c.command === '/bugfix'));
});
