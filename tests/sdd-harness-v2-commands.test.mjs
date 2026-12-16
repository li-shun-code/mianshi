import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = '/Users/ls/code/mianshi';
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');

const NEW_PHASE2_COMMANDS = [
  'list_runtime_skills',
  'load_runtime_skill',
  'read_project_memory',
  'write_project_memory',
  'read_project_settings_and_hooks',
  'save_project_settings_and_hooks',
];

test('T-006 (AC-8): commands.rs is decomposed into Rust 2021 facade + domain submodules under src-tauri/src/commands/', () => {
  const facade = read('src-tauri/src/commands.rs');
  assert.ok(facade.split('\n').length < 400, `commands.rs facade should be concise (<400 lines), got ${facade.split('\n').length}`);
  assert.match(facade, /pub\s+mod\s+harness_v2;/, 'commands.rs must declare pub mod harness_v2');
  assert.match(facade, /pub\s+use\s+harness_v2::\*;/, 'commands.rs must re-export harness_v2::*');

  const subDir = path.join(root, 'src-tauri/src/commands');
  const subFiles = fs.readdirSync(subDir).filter((f) => f.endsWith('.rs'));
  assert.ok(subFiles.length >= 6, `expected >= 6 domain submodules under src-tauri/src/commands/, got ${subFiles.length}`);

  let totalTauriCommands = 0;
  for (const file of subFiles) {
    const content = fs.readFileSync(path.join(subDir, file), 'utf8');
    const matches = content.match(/#\[tauri::command\]/g) || [];
    totalTauriCommands += matches.length;
  }
  assert.ok(totalTauriCommands >= 103, `expected >= 103 #[tauri::command] functions (97 legacy + 6 Phase 2), got ${totalTauriCommands}`);
});

test('T-006 (AC-1, AC-4, AC-5, AC-7): all 6 new Phase 2 commands are synced across harness_v2.rs, lib.rs, web_server.rs, and src/api/tauri.ts', () => {
  const harnessV2 = read('src-tauri/src/commands/harness_v2.rs');
  const libRs = read('src-tauri/src/lib.rs');
  const webRs = read('src-tauri/src/web_server.rs');
  const tauriTs = read('src/api/tauri.ts');

  for (const cmd of NEW_PHASE2_COMMANDS) {
    assert.ok(harnessV2.includes(`pub async fn ${cmd}`) || harnessV2.includes(`pub fn ${cmd}`), `harness_v2.rs missing ${cmd}`);
    assert.ok(libRs.includes(`commands::${cmd}`), `lib.rs missing commands::${cmd}`);
    assert.ok(webRs.includes(`"${cmd}"`), `web_server.rs missing route "${cmd}"`);
    assert.ok(tauriTs.includes(`'${cmd}'`) || tauriTs.includes(`"${cmd}"`), `src/api/tauri.ts missing invoke for ${cmd}`);
  }
});
