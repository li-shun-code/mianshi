import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = process.cwd();
const aiEngineRs = readFileSync(resolve(root, 'src-tauri/src/ai_engine.rs'), 'utf8');
const commandsRs = readFileSync(resolve(root, 'src-tauri/src/commands.rs'), 'utf8');
const systemWebRs = readFileSync(resolve(root, 'src-tauri/src/commands/system_web.rs'), 'utf8');
const workspaceView = readFileSync(resolve(root, 'src/views/AssistantWorkspaceView.vue'), 'utf8');

test('wait_cancelled checks *rx.borrow() even after watch::Sender drops (no infinite hang)', () => {
  const fnIdx = aiEngineRs.indexOf('async fn wait_cancelled(');
  assert.ok(fnIdx > 0, 'wait_cancelled must exist in ai_engine.rs');
  const fnBlock = aiEngineRs.slice(fnIdx, fnIdx + 650);
  // Must explicitly handle Err(_) from rx.changed().await by checking *rx.borrow()
  assert.match(
    fnBlock,
    /match\s+rx\.changed\(\)\.await[\s\S]*?Err\(_\)[\s\S]*?\*rx\.borrow\(\)/,
    'wait_cancelled must inspect *rx.borrow() on Err(_) instead of falling through to pending()',
  );
});

test('cancel_ai_stream does not drop watch::Sender prematurely and records pending cancel before register_stream', () => {
  // commands.rs must track pending_cancels for pre-registration race
  assert.match(
    commandsRs,
    /pending_cancels/,
    'ActiveStreamsState must track pending_cancels to handle Stop clicked before register_stream',
  );
  assert.match(
    commandsRs,
    /same_channel/,
    'StreamSlotGuard::drop must verify same_channel before removing active stream slot',
  );
  // system_web.rs cancel_ai_stream must NOT remove/drop tx directly via guard.remove(&stream_key)
  const cancelIdx = systemWebRs.indexOf('pub fn cancel_ai_stream(');
  assert.ok(cancelIdx > 0, 'cancel_ai_stream must exist in system_web.rs');
  const cancelBlock = systemWebRs.slice(cancelIdx, cancelIdx + 450);
  assert.doesNotMatch(
    cancelBlock,
    /guard\.remove\(&stream_key\)/,
    'cancel_ai_stream must not immediately remove & drop watch::Sender before wait_cancelled observes true',
  );
});

test('run_openai_tool_agent wraps async tool execution and subagent join_all in tokio::select! with wait_cancelled', () => {
  const agentIdx = aiEngineRs.indexOf('async fn run_openai_tool_agent<');
  assert.ok(agentIdx > 0, 'run_openai_tool_agent must exist');
  const agentEnd = aiEngineRs.indexOf('async fn stream_local_cli<', agentIdx);
  assert.ok(agentEnd > agentIdx, 'read exactly the native tool agent body, not an arbitrary byte window');
  const agentBlock = aiEngineRs.slice(agentIdx, agentEnd);
  assert.match(
    agentBlock,
    /tokio::select!\s*\{[\s\S]{0,220}wait_cancelled\(&mut cancel_rx\)[\s\S]{0,260}execute_async_agent_tool_with_edit_proof\(/,
    'execute_async_agent_tool_with_edit_proof must be cancellable via tokio::select! + wait_cancelled',
  );
  assert.match(
    agentBlock,
    /tokio::select!\s*\{[\s\S]{0,220}wait_cancelled\(&mut cancel_rx\)[\s\S]{0,220}join_all\(futs\)/,
    'subagent join_all(futs) must be cancellable via tokio::select! + wait_cancelled',
  );
});

test('AssistantWorkspaceView stopStreaming handles pre-invoke race, denies pending tool approval, and ignores late deltas', () => {
  const stopIdx = workspaceView.indexOf('async function stopStreaming(');
  assert.ok(stopIdx > 0, 'stopStreaming must exist in AssistantWorkspaceView.vue');
  const stopBlock = workspaceView.slice(stopIdx, stopIdx + 950);
  assert.match(
    stopBlock,
    /respondToolApproval\([^)]*'deny'/,
    'stopStreaming must auto-deny pendingToolApproval to unblock backend approval wait',
  );
  assert.match(
    stopBlock,
    /cancelledTurnTokens\.add\(/,
    'stopStreaming must mark the active turn token cancelled locally',
  );
  const sendIdx = workspaceView.indexOf('async function sendMessage(');
  const sendBlock = workspaceView.slice(sendIdx, sendIdx + 4800);
  assert.match(
    sendBlock,
    /cancelledTurnTokens\.has\(turnToken\)/,
    'sendMessage must check cancelledTurnTokens before invoking backend and when receiving stream deltas',
  );
});
