import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-001 (AC-1): skills_runtime.rs discovers SKILL.md, embeds all 9 built-in SDD+TDD skills, enforces precedence & safe load_skill', () => {
  const src = read('src-tauri/src/ai_core/skills_runtime.rs');

  // Discovery paths: project .agents/skills, .claude/skills, global ~/.devnote/skills
  assert.match(src, /\.agents/);
  assert.match(src, /\.claude/);
  assert.match(src, /\.devnote/);
  assert.match(src, /SKILL\.md/);

  // Built-in 9 SDD+TDD skills (DEC-003)
  for (const slug of [
    '"sdd"',
    '"sdd-spec"',
    '"sdd-plan"',
    '"tdd-red"',
    '"tdd-green"',
    '"sdd-verify"',
    '"sdd-bugfix"',
    '"sdd-research"',
    '"sdd-retro"',
  ]) {
    assert.ok(src.includes(slug), `skills_runtime.rs must bundle built-in skill ${slug}`);
  }

  // Public APIs & path traversal guard
  assert.match(src, /pub\s+struct\s+RuntimeSkillMeta/);
  assert.match(src, /pub\s+fn\s+list_runtime_skills\s*\(/);
  assert.match(src, /pub\s+fn\s+build_runtime_skill_catalog_prompt\s*\(/);
  assert.match(src, /pub\s+fn\s+load_runtime_skill\s*\(/);
  assert.match(src, /Component::ParentDir/);
  assert.match(src, /#\[cfg\(test\)\]/);
});
