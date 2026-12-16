import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-003 (AC-5): hooks.rs parses .devnote/hooks.json for PreToolUse, PostToolUse & Stop with hardline guard', () => {
  const hooks = read('src-tauri/src/ai_core/hooks.rs');
  assert.match(hooks, /hooks\.json/);
  assert.match(hooks, /PreToolUse/);
  assert.match(hooks, /PostToolUse/);
  assert.match(hooks, /Stop/);
  assert.match(hooks, /pub\s+struct\s+HookOutcome/);
  assert.match(hooks, /pub\s+fn\s+load_project_hooks\s*\(/);
  assert.match(hooks, /pub\s+async\s+fn\s+run_lifecycle_hooks\s*\(/);
  assert.match(hooks, /is_hardline_blocked_command/);
  assert.match(hooks, /MAX_VERIFY_REPAIR_ROUNDS/);
  assert.match(hooks, /#\[cfg\(test\)\]/);
});

test('T-003 (AC-3): prompts.rs separates cache-stable system prompt from volatile <turn_context> block', () => {
  const prompts = read('src-tauri/src/ai_core/prompts.rs');
  assert.match(prompts, /pub\s+fn\s+build_volatile_turn_context\s*\(/);
  assert.match(prompts, /<turn_context>/);
  assert.match(prompts, /skill_catalog_text/);
  assert.match(prompts, /memory_index_text/);
  assert.match(prompts, /mcp_catalog_text/);

  const modRs = read('src-tauri/src/ai_core/mod.rs');
  assert.match(modRs, /pub\s+mod\s+skills_runtime;/);
  assert.match(modRs, /pub\s+mod\s+memory_fs;/);
  assert.match(modRs, /pub\s+mod\s+settings_policy;/);
  assert.match(modRs, /pub\s+mod\s+hooks;/);
});
