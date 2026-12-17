import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => __readMod(ROOT, rel);

test('T-001 / AC-3: commands.rs enforces allow_workspace_write ONLY in work/code mode with non-plan permission', () => {
  const commands = read('src-tauri/src/commands.rs');

  assert.match(
    commands,
    /let\s+is_work_(?:mode|intent)\s*=\s*matches!\(mode_norm\.as_str\(\),\s*"work"\s*\|\s*"code"\)/,
    'commands.rs must normalize both work and legacy code into is_work_mode'
  );
  assert.match(
    commands,
    /let\s+allow_workspace_write\s*=\s*is_work_mode\s*&&\s*perm_norm\s*!=\s*"plan"\s*&&\s*!code_dirs\.is_empty\(\)/,
    'commands.rs must forbid allow_workspace_write in chat and study modes regardless of permissionMode'
  );
  assert.match(
    commands,
    /let\s+effective_perm\s*=\s*if\s+is_work_mode\s*\{\s*perm_norm\.as_str\(\)\s*\}\s*else\s*\{\s*"plan"\s*\}/,
    'commands.rs must pass effective_perm = "plan" to ai_core / CLI when mode is chat or study'
  );
});

test('T-001 / AC-4: ai_core prompts.rs & sampling.rs support work/code/study/chat differentiation', () => {
  const prompts = read('src-tauri/src/ai_core/prompts.rs');
  const sampling = read('src-tauri/src/ai_core/sampling.rs');

  assert.match(
    prompts,
    /"work"\s*\|\s*"code"\s*=>\s*build_code_mode_tier/,
    'prompts.rs must route both work and legacy code to work/engineering prompt tier'
  );
  assert.match(
    prompts,
    /源码绝对只读|严禁修改或写入任何本地源码/,
    'prompts.rs study mode tier must explicitly enforce read-only source access'
  );
  assert.match(
    sampling,
    /"work"\s*\|\s*"code"\s*=>/,
    'sampling.rs must route both work and legacy code to low engineering temperature'
  );
});
