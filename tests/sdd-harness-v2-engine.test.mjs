import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = '/Users/ls/code/mianshi';
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');

test('T-005 (AC-1, AC-2, AC-4, AC-6): ai_engine.rs wires load_skill, search_mcp_tools, auto-routed mcp_call_tool, memory_read/write & concurrent delegate_subagent', () => {
  const engine = read('src-tauri/src/ai_engine.rs');
  for (const tool of [
    '"load_skill"',
    '"search_mcp_tools"',
    '"mcp_call_tool"',
    '"memory_read"',
    '"memory_write"',
    '"delegate_subagent"',
  ]) {
    assert.ok(engine.includes(tool), `ai_engine.rs must register and handle ${tool}`);
  }
  assert.match(engine, /\.mcp\.json/, 'ai_engine.rs must auto-discover .mcp.json');
  assert.match(engine, /join_all/, 'ai_engine.rs must execute parallel read-only subagent calls concurrently via join_all');
  assert.match(engine, /resolve_subagent_role_prompt/, 'ai_engine.rs must resolve role prompts for delegate_subagent');
});

test('T-005 (AC-3, AC-5, AC-7): ai_engine.rs wires prompt_cache_key, Anthropic cache_control, PreToolUse/PostToolUse/Stop hooks & layered policy', () => {
  const engine = read('src-tauri/src/ai_engine.rs');
  assert.match(engine, /prompt_cache_key/, 'ai_engine.rs must send prompt_cache_key on OpenAI-compatible requests');
  assert.match(engine, /cache_control/, 'ai_engine.rs must attach ephemeral cache_control on Anthropic requests');
  assert.match(engine, /build_volatile_turn_context/, 'ai_engine.rs must separate volatile <turn_context> from stable system prompt');
  assert.match(engine, /run_lifecycle_hooks/, 'ai_engine.rs must invoke PreToolUse/PostToolUse/Stop lifecycle hooks');
  assert.match(engine, /MAX_VERIFY_REPAIR_ROUNDS/, 'ai_engine.rs must bound Stop hook verify-fix loop');
  assert.match(engine, /evaluate_tool_policy_with_rules/, 'ai_engine.rs must evaluate layered glob permission rules');
});
