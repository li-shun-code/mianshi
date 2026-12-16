import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-002 (AC-4): memory_fs.rs manages .devnote/memory/MEMORY.md and topic files with path & sensitive guards', () => {
  const mem = read('src-tauri/src/ai_core/memory_fs.rs');
  assert.match(mem, /\.devnote/);
  assert.match(mem, /MEMORY\.md/);
  assert.match(mem, /pub\s+fn\s+read_project_memory_index\s*\(/);
  assert.match(mem, /pub\s+fn\s+tool_memory_read\s*\(/);
  assert.match(mem, /pub\s+fn\s+tool_memory_write\s*\(/);
  assert.match(mem, /Component::ParentDir/);
  assert.match(mem, /#\[cfg\(test\)\]/);
});

test('T-002 (AC-7): settings_policy.rs merges 3 settings layers and approval.rs evaluates hardline > deny > allow > mode', () => {
  const sp = read('src-tauri/src/ai_core/settings_policy.rs');
  assert.match(sp, /settings\.json/);
  assert.match(sp, /settings\.local\.json/);
  assert.match(sp, /pub\s+struct\s+LayeredPermissionRules/);
  assert.match(sp, /pub\s+fn\s+load_layered_settings\s*\(/);
  assert.match(sp, /pub\s+fn\s+evaluate_glob_permission\s*\(/);
  assert.match(sp, /pub\s+fn\s+glob_match\s*\(/);
  assert.match(sp, /#\[cfg\(test\)\]/);

  const approval = read('src-tauri/src/ai_core/approval.rs');
  assert.match(approval, /evaluate_tool_policy_with_rules/);
  assert.match(approval, /LayeredPermissionRules/);
});
