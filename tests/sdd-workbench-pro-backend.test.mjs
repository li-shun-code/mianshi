import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-001 (AC-3, AC-4): ai_core exports project_rules module with rule detection, SDD state & constitution init', () => {
  const modRs = read('src-tauri/src/ai_core/mod.rs');
  assert.match(modRs, /pub\s+mod\s+project_rules\s*;/, 'ai_core/mod.rs must export project_rules');

  const rulesPath = path.join(ROOT, 'src-tauri/src/ai_core/project_rules.rs');
  assert.ok(fs.existsSync(rulesPath), 'src-tauri/src/ai_core/project_rules.rs must exist');
  const rulesRs = fs.readFileSync(rulesPath, 'utf8');

  assert.match(rulesRs, /pub\s+struct\s+ProjectRuleFileInfo/);
  assert.match(rulesRs, /pub\s+struct\s+ProjectSddState/);
  assert.match(rulesRs, /pub\s+fn\s+read_project_rule_files\s*\(/);
  assert.match(rulesRs, /pub\s+fn\s+build_enabled_project_rules_prompt\s*\(/);
  assert.match(rulesRs, /pub\s+fn\s+read_project_sdd_state\s*\(/);
  assert.match(rulesRs, /pub\s+fn\s+init_project_sdd_constitution\s*\(/);

  // Rule file policy: AGENTS.md, CLAUDE.md, .sdd/constitution.md default enabled; .cursorrules optional default disabled
  assert.match(rulesRs, /AGENTS\.md/);
  assert.match(rulesRs, /CLAUDE\.md/);
  assert.match(rulesRs, /\.sdd\/constitution\.md/);
  assert.match(rulesRs, /\.cursorrules/);
  assert.match(rulesRs, /6_000|6000/);
  assert.match(rulesRs, /12_000|12000/);

  // Security guards & Rust unit tests
  assert.match(rulesRs, /#\[cfg\(test\)\]/, 'project_rules.rs must include Rust unit tests');
  assert.match(rulesRs, /canonicalize|ParentDir|\.\./, 'project_rules.rs must prevent path traversal');
});

test('T-001 (AC-1, AC-2, AC-3, AC-4): prompts.rs extends WorkspacePromptParams with Plan, SDD & Project Rules', () => {
  const promptsRs = read('src-tauri/src/ai_core/prompts.rs');
  assert.match(promptsRs, /pub\s+project_rules_text\s*:\s*Option<&'a str>/);
  assert.match(promptsRs, /pub\s+active_plan_context\s*:\s*Option<&'a str>/);
  assert.match(promptsRs, /pub\s+sdd_phase_hint\s*:\s*Option<&'a str>/);

  // Structured Plan Mode contracts
  assert.match(promptsRs, /plan_questions/);
  assert.match(promptsRs, /execution_plan/);
  assert.match(promptsRs, /<plan_progress/);
});
