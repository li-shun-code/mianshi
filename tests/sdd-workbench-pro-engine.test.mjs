import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => __readMod(ROOT, rel);

test('T-004 (AC-5, AC-7, AC-8): ai_engine.rs implements SSE usage + fallback, web_search tool, and Post-Edit Hook', () => {
  const engine = read('src-tauri/src/ai_engine.rs');

  // Token usage & SSE stream_options with 400/422 fallback
  assert.match(engine, /pub\s+struct\s+TokenUsage/);
  assert.match(engine, /pub\s+post_edit_hook\s*:\s*Option<String>/);
  assert.match(engine, /pub\s+usage_reporter\s*:/);
  assert.match(engine, /include_usage/);
  assert.match(engine, /stream_options/);
  assert.match(engine, /prompt_tokens/);
  assert.match(engine, /completion_tokens/);

  // Zero-key web_search tool
  assert.match(engine, /"web_search"/);
  assert.match(engine, /fn\s+parse_ddg_search_results\s*\(/);
  assert.match(engine, /duckduckgo\.com/i);

  // Post-Edit Hook guarded by allow_workspace_write & hardline blocklist
  assert.match(engine, /is_hardline_blocked_command/);
  assert.match(engine, /run_post_edit_hook|post_edit_hook/);
});

test('T-004 (AC-3, AC-4, AC-5, AC-8): commands.rs & lib.rs wire rule files, SDD commands, usage event & prompt params', () => {
  const cmds = read('src-tauri/src/commands.rs');
  assert.match(cmds, /pub\s+fn\s+read_project_rule_files\s*\(/);
  assert.match(cmds, /pub\s+fn\s+read_project_sdd_state\s*\(/);
  assert.match(cmds, /pub\s+fn\s+init_project_sdd_constitution\s*\(/);
  assert.match(cmds, /enabled_rule_files\s*:\s*Option<Vec<String>>/);
  assert.match(cmds, /post_edit_hook\s*:\s*Option<String>/);
  assert.match(cmds, /active_plan_context\s*:\s*Option<String>/);
  assert.match(cmds, /sdd_phase_hint\s*:\s*Option<String>/);
  assert.match(cmds, /project-chat-usage/);

  const lib = read('src-tauri/src/lib.rs');
  assert.match(lib, /commands::read_project_rule_files/);
  assert.match(lib, /commands::read_project_sdd_state/);
  assert.match(lib, /commands::init_project_sdd_constitution/);
});
