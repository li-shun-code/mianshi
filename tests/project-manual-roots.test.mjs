import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initialTestRoot, historySummary, lastTests } from '../src/utils/projectChecks.ts';

test('a single detected child is never authorized by discovery or a remembered path', () => {
  const root = { root: '/project', primary: true };
  const child = { root: '/project/api', primary: false };
  assert.equal(initialTestRoot([]), '');
  assert.equal(initialTestRoot([root]), root.root);
  assert.equal(initialTestRoot([child]), '');
  assert.equal(initialTestRoot([root, child]), '');
});
test('history and read-only review separate canonical roots and discard raw Maven logs', () => {
  const row = { root: '/A/api', preset: 'maven-test', command: 'mvn -o test', status: 'failed', exitCode: 1, runId: '1', at: 'yesterday', stdout: 'stdout-marker', stderr:'stderr-marker' };
  const other = { ...row, root: '/B/api', runId: '2' };
  const newer = { ...row, runId: '3', status: 'succeeded', exitCode: 0, at: 'today' };
  const rows = [ { ...newer, preset: 'history' }, newer, other, row, { ...newer, root: '/C/api', runId: null }];
  const map = lastTests(rows);
  assert.equal(map.size, 2);
  assert.equal(map.get('/A/api').exitCode, 0);
  assert.equal(map.get('/B/api').exitCode, 1);
  assert.equal(map.get('/C/api'), undefined);
  assert.doesNotMatch(JSON.stringify([...map]), /marker/);
  assert.doesNotMatch(JSON.stringify(historySummary(row)), /marker/);
  assert.equal(row.stdout, 'stdout-marker');
});
test('test target discovery is desktop-only and independent of manual review directories', () => {
  const read = n => readFileSync(n, 'utf8');
  assert.match(read('src/api/tauri.ts'), /tauriInvoke<TargetList>\('project_test_targets'/);
  for (const n of ['web_server','ai_engine']) assert.doesNotMatch(read('src-tauri/src/'+n+'.rs'), /"project_test_targets"/);
  assert.doesNotMatch(read('src/components/workspace/ProjectCheckPanel.vue'), /reviewRoots|extraProjectDirs|updateProject\(/);
});
