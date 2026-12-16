import assert from 'node:assert/strict';
import test from 'node:test';
import { createAgentRunEvidence } from '../src/utils/agentRunEvidence.ts';

const threadId = 'project:chat';
const turnId = threadId + ':run:t1';
const owner = (toolCallId, turn = turnId, thread = threadId) => ({ threadId: thread, turnId: turn, toolCallId });
const first = 'a'.repeat(32), second = 'b'.repeat(32), processId = '1'.repeat(32);
const root = { workspaceKey: 'e'.repeat(64), workspaceRoot: '/tmp/billing-api', preset: 'maven-test' };
function event(kind, runId, seq, props = {}) {
  return { kind, engine: 'native', runId, seq, owner: owner(runId === first ? 'before' : 'after'), ...props };
}
function start(phase, runId, scope = {}, extra = {}) {
  return event('started', runId, 1, { agentScope: { ...root, phase, ...(phase === 'after_edit' ? { baselineRunId: first } : {}), ...scope }, ...extra });
}
function launch(run, id) {
  assert.equal(run.receive(event('process_starting', id, 2, { processId })), true);
}
function finish(run, id, seq, status, exitCode) {
  return run.receive(event('finished', id, seq, { status, exitCode, truncated: false }));
}
const asBytes = s => Array.from(new TextEncoder().encode(s));

test('a confirmed failed baseline and separately detected retest are preserved and logs remain in their own run', () => {
  const run = createAgentRunEvidence(threadId, turnId);
  assert.equal(run.receive(start('baseline', first)), true);
  launch(run, first);
  const multibyte = asBytes('错');
  assert.equal(run.receive(event('process_output', first, 3, { processId, stderr: true, bytes: multibyte.slice(0, 1) })), true);
  assert.equal(run.receive(event('process_output', first, 4, { processId, stderr: true, bytes: multibyte.slice(1) })), true);
  assert.equal(finish(run, first, 5, 'failed', 1), true);
  assert.equal(run.receive(start('after_edit', second)), true);
  launch(run, second);
  assert.equal(run.receive(event('process_output', second, 3, { processId, bytes: asBytes('green') })), true);
  assert.equal(finish(run, second, 4, 'succeeded', 0), true);
  assert.equal(run.receive(start('baseline', first)), false, 'duplicate marker must not reset decoder or result');
  assert.equal(run.receive(event('process_output', second, 5, { processId, bytes: asBytes('late') })), false);
  assert.deepEqual(run.rows().map(r => [r.phase, r.status, r.exitCode, r.stdout, r.stderr]), [
    ['baseline', 'failed', 1, '', '错'], ['after_edit', 'succeeded', 0, 'green', ''],
  ]);
});

test('only exact thread, turn, source and sibling run are admitted; a recreated A ignores late A events', () => {
  const run = createAgentRunEvidence(threadId, turnId);
  assert.equal(run.receive(event('started', first, 1, { owner: undefined })), false);
  assert.equal(run.receive(event('started', first, 1)), false, 'untyped legacy events must not guess a phase');
  assert.equal(run.receive(start('baseline', first, {}, { owner: owner('before', 'stale-turn') })), false);
  assert.equal(run.receive(start('baseline', first, {}, { owner: owner('before', turnId, 'wrong-thread') })), false);
  assert.equal(run.receive(start('baseline', first, {}, { engine: 'remote' })), false);
  assert.equal(run.receive(start('after_edit', second)), false);
  assert.equal(run.receive(start('baseline', first)), true);
  launch(run, first);
  assert.equal(run.receive(event('process_output', first, 3, { processId: '2'.repeat(32), bytes: asBytes('wrong process') })), false);
  assert.equal(finish(run, first, 4, 'failed', 1), true);
  for (const scope of [
    { workspaceKey: 'f'.repeat(64) },
    { workspaceRoot: '/tmp/other-checkout' },
    { preset: 'npm-test' },
    { baselineRunId: 'f'.repeat(32) },
    { phase: 'future' },
  ]) assert.equal(run.receive(start('after_edit', second, scope)), false);
  assert.equal(run.receive(start('after_edit', second, {}, { owner: owner('before') })), false, 'duplicate tool call');
  const returnedToA = createAgentRunEvidence(threadId, threadId + ':run:fresh');
  assert.equal(returnedToA.receive(start('baseline', first)), false);
  assert.equal(returnedToA.receive(start('after_edit', second)), false);
  assert.equal(returnedToA.rows().length, 0);
});

test('a single cancelled, denied, missing or inconsistent result never becomes passed', () => {
  for (const status of ['cancelled', 'denied', 'timeout', 'rejected', 'unconfirmed']) {
    const run = createAgentRunEvidence(threadId, turnId);
    run.receive(start('baseline', first));
    assert.equal(finish(run, first, 2, status, null), true);
    assert.equal(run.rows()[0].status, status);
    assert.equal(run.receive(start('after_edit', second)), false);
  }
  const run = createAgentRunEvidence(threadId, turnId);
  run.receive(start('baseline', first));
  run.endTurn();
  assert.equal(run.rows()[0].status, 'unconfirmed');
  assert.equal(finish(run, first, 3, 'cancelled', null), true, 'late finished event of the same turn is authoritative');
  assert.equal(run.rows()[0].status, 'cancelled');

  const mismatched = createAgentRunEvidence(threadId, turnId);
  mismatched.receive(start('baseline', first));
  assert.equal(finish(mismatched, first, 3, 'succeeded', 0), true);
  assert.equal(mismatched.rows()[0].status, 'unconfirmed', 'a confirmed pass requires a real process start and exit 0');
});
