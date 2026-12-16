import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { splitPatch, reviewKey, reviewRoots } from '../src/utils/gitReview.ts';

test('paired hunks preserve context and true line numbers, including header-like content and missing final newline', () => {
  const patch = [
    'diff --git a/a.ts b/a.ts', '--- a/a.ts', '+++ b/a.ts',
    '@@ -5,4 +5,3 @@ class Example {', ' context', '-first', '--- literal', '+++ literal', ' end',
    '@@ -22 +21,2 @@', '-before', '+after', '+extra', '\\ No newline at end of file', '',
  ].join('\r\n');
  const [first, second, ...rest] = splitPatch(patch);
  assert.equal(rest.length, 0);
  assert.deepEqual(first.rows.map(row => [row.left?.n, row.right?.n]), [[5, 5], [6, 6], [7, undefined], [8, 7]]);
  assert.equal(first.rows[1].right.text, '++ literal');
  assert.equal(first.rows[2].left.text, '-- literal');
  assert.equal(first.rows[3].change, false);
  assert.deepEqual(second.rows[1].right, { n: 22, text: 'extra', noNewline: true });
  assert.equal(second.rows[1].left, undefined);
  assert.equal(splitPatch('Binary files a/test and b/test differ').length, 0);
  assert.equal(splitPatch('@@ -0,0 +1 @@\n+<img src="x">\n')[0].rows[0].right.text, '<img src="x">');
});

test('project-bound review roots and keys never cross repositories or stages', () => {
  const map = new Map();
  const memory = { getItem: k => map.get(k), setItem: (k, v) => map.set(k, v) };
  const store = reviewRoots('project-a', '/repo', memory);
  store.save(['/a', '/a', '/repo', '/b']);
  assert.deepEqual(store.load(), ['/a', '/b']);
  assert.deepEqual(reviewRoots('project-b', '/repo', memory).load(), []);
  assert.deepEqual(reviewRoots('project-a', '/new-project', memory).load(), []);
  assert.deepEqual(reviewRoots('', '/repo', memory).load(), []);
  assert.ok([...map.keys()].every(key => !/^(mianshi|devnote)\./.test(key)));
  const file = { path: 'src/a.ts', side: 'staged', previous: null, status: 'M' };
  assert.notEqual(reviewKey('/api', file), reviewKey('/web', file));
  assert.notEqual(reviewKey('/api', file), reviewKey('/api', { ...file, side: 'unstaged' }));
});

test('desktop review stays outside AI chat, legacy write actions, and web dispatch', () => {
  const source = n => readFileSync(n, 'utf8');
  const ui = source('src/components/GitReview.vue');
  assert.doesNotMatch(ui, /gitCommitAll|gitDiscardFile|gitRestoreCheckpoint|projectChatWorkspace|v-html|updateProject\(/);
  assert.doesNotMatch(source('src-tauri/src/web_server.rs'), /"git_review_(?:index|patch)"/);
  assert.doesNotMatch(source('src-tauri/src/ai_engine.rs'), /"git_review_(?:index|patch)"/);
  assert.match(source('src/api/tauri.ts'), /tauriInvoke<ReviewPatch>\('git_review_patch', \{ ticket, row \}\)/);
});

test('inline replacement highlights never split emoji or render markup', () => {
  const [block] = splitPatch('@@ -1 +1 @@\n-状态: 🟦 已保存\n+状态: 🟩 已保存\n');
  assert.deepEqual(block.rows[0].left.emphasis, ['状态: ', '🟦', ' 已保存']);
  assert.deepEqual(block.rows[0].right.emphasis, ['状态: ', '🟩', ' 已保存']);
});
