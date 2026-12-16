import test from 'node:test';
import { classifyReplyVisual } from '../src/utils/replyVisualPolicy.ts';
import assert from 'node:assert/strict';
import {
  ASSISTANT_MODES,
  getDefaultAssistantMode,
  normalizeAssistantMode,
} from '../src/utils/assistantStore.ts';
import {
  loadChatSessions,
  lockSessionMode,
  createChatSession,
} from '../src/utils/resumeChatHistory.ts';

function createMemoryStorage() {
  const map = new Map();
  return {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, String(v)),
    removeItem: (k) => map.delete(k),
  };
}

test('T-002 / AC-1: assistantStore defines chat, work, study modes and default routing', () => {
  const ids = ASSISTANT_MODES.map((m) => m.id);
  assert.deepEqual(ids, ['chat', 'work', 'study'], 'ASSISTANT_MODES must expose chat, work, study');

  assert.equal(getDefaultAssistantMode(true), 'work', 'Project chats default to work mode');
  assert.equal(getDefaultAssistantMode(false), 'chat', 'General chats default to chat mode');

  assert.equal(normalizeAssistantMode('work'), 'work');
  assert.equal(normalizeAssistantMode('code'), 'work', 'Legacy code mode normalizes to work');
  assert.equal(normalizeAssistantMode('study'), 'study');
  assert.equal(normalizeAssistantMode('chat'), 'chat');
  assert.equal(normalizeAssistantMode(undefined), 'chat');

  assert.equal(classifyReplyVisual('work', '怎么排查？'), 'none');
  assert.equal(classifyReplyVisual('study', '怎么理解？'), 'auto');
  assert.equal(classifyReplyVisual('chat', '这是什么？'), 'none');
});

test('T-002 / AC-2: lockSessionMode persists mode per session and normalizes legacy code mode', () => {
  const storage = createMemoryStorage();
  const greeting = { role: 'assistant', content: '' };
  const created = createChatSession('proj:demo', greeting, storage);
  const sid = created.activeSessionId;

  lockSessionMode('proj:demo', sid, 'study', greeting, storage);
  const reloaded = loadChatSessions('proj:demo', greeting, storage);
  const target = reloaded.sessions.find((s) => s.id === sid);
  assert.equal(target?.lockedMode, 'study');
  assert.equal(normalizeAssistantMode(target?.lockedMode), 'study');
  assert.equal(normalizeAssistantMode('code'), 'work');
});

test('first user turn and mode persist in one write; a later turn cannot replace the lock', () => {
  const storage = createMemoryStorage();
  const ns = 'general';
  const greeting = { role: 'assistant', content: '' };
  const sid = createChatSession(ns, greeting, storage).activeSessionId;
  const writes = [];
  const save = storage.setItem;
  storage.setItem = (key, value) => {
    save(key, value);
    writes.push(JSON.parse(value).sessions.find(s => s.id === sid));
  };

  const first = { role: 'user', content: '解释依赖倒置' };
  lockSessionMode(ns, sid, 'study', greeting, storage, [first]);
  assert.equal(writes.length, 1);
  assert.equal(writes[0].lockedMode, 'study');
  assert.deepEqual(writes[0].messages, [first]);
  assert.equal(writes[0].title, first.content);

  assert.throws(() => lockSessionMode(ns, sid, 'work', greeting, storage, [{ role: 'user', content: '不同窗口' }]));
  lockSessionMode(ns, sid, 'work', greeting, storage);
  const saved = loadChatSessions(ns, greeting, storage).sessions.find(s => s.id === sid);
  assert.equal(saved.lockedMode, 'study');
  assert.deepEqual(saved.messages, [first]);
});

test('locked threads persist the original per-turn visual intent, not assistant-supplied metadata', () => {
  const storage = createMemoryStorage();
  const greeting = { role: 'assistant', content: '' };
  const created = createChatSession('policy:demo', greeting, storage);
  lockSessionMode('policy:demo', created.activeSessionId, 'study', greeting, storage, [
    { role: 'user', content: '先别画图', visualIntent: 'none' },
    { role: 'assistant', content: '解释', visualIntent: 'explicit' },
  ]);
  const saved = loadChatSessions('policy:demo', greeting, storage).sessions[0];
  assert.equal(saved.lockedMode, 'study');
  assert.equal(saved.messages[0].visualIntent, 'none');
  assert.equal(saved.messages[1].visualIntent, undefined);
});
