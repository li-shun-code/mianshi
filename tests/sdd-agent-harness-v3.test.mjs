import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));

test('T-001 (AC-4): ai_core/output_offload.rs exists, is registered in ai_core/mod.rs, and defines 12KB offload contract', () => {
  assert.equal(
    exists('src-tauri/src/ai_core/output_offload.rs'),
    true,
    'src-tauri/src/ai_core/output_offload.rs must exist',
  );
  const modRs = read('src-tauri/src/ai_core/mod.rs');
  assert.match(modRs, /\bpub\s+mod\s+output_offload\s*;/, 'ai_core/mod.rs must export pub mod output_offload');

  const src = read('src-tauri/src/ai_core/output_offload.rs');
  assert.match(src, /DEFAULT_OFFLOAD_THRESHOLD_BYTES\s*:\s*usize\s*=\s*12_000/, 'threshold must be 12_000 bytes');
  assert.match(src, /HEAD_PREVIEW_CHARS\s*:\s*usize\s*=\s*2_000/, 'head preview must be 2_000 chars');
  assert.match(src, /TAIL_PREVIEW_CHARS\s*:\s*usize\s*=\s*2_000/, 'tail preview must be 2_000 chars');
  assert.match(src, /pub\s+fn\s+offload_large_output\s*\(/, 'must expose pub fn offload_large_output');
  assert.match(src, /\.devnote/, 'must persist to .devnote/tool-outputs');
  assert.match(src, /tool-outputs/, 'must persist to tool-outputs directory');
  assert.match(src, /temp_dir\s*\(/, 'must fall back to OS temp_dir when project root is unavailable');
  assert.match(src, /#\[cfg\(test\)\]/, 'must include Rust unit tests');
});

test('T-002 (AC-1, AC-2): ai_core/mcp_pool.rs implements persistent stdio pool and resources/prompts JSON-RPC protocol', () => {
  assert.equal(
    exists('src-tauri/src/ai_core/mcp_pool.rs'),
    true,
    'src-tauri/src/ai_core/mcp_pool.rs must exist',
  );
  const src = read('src-tauri/src/ai_core/mcp_pool.rs');
  assert.match(src, /MAX_POOLED_MCP_SESSIONS\s*:\s*usize\s*=\s*16/, 'max pooled sessions must be 16');
  assert.match(src, /DEFAULT_MCP_IDLE_TTL_SECS\s*:\s*u64\s*=\s*600/, 'idle TTL must be 600s (10 min)');
  assert.match(src, /pub\s+fn\s+global_mcp_pool\s*\(/, 'must expose global_mcp_pool');
  assert.match(src, /kill_on_drop\s*\(\s*true\s*\)/, 'must set kill_on_drop(true)');
  assert.match(src, /0x0800_0000|0x08000000/, 'must set Windows CREATE_NO_WINDOW');
  assert.match(src, /resources\/list/, 'must support resources/list');
  assert.match(src, /resources\/read/, 'must support resources/read');
  assert.match(src, /prompts\/list/, 'must support prompts/list');
  assert.match(src, /prompts\/get/, 'must support prompts/get');
  assert.match(src, /pub\s+async\s+fn\s+list_sessions\s*\(/, 'must expose list_sessions');
  assert.match(src, /pub\s+async\s+fn\s+reset_session\s*\(/, 'must expose reset_session');
  assert.match(src, /pub\s+async\s+fn\s+reset_all\s*\(/, 'must expose reset_all');
  assert.match(src, /#\[cfg\(test\)\]/, 'must include Rust unit tests');
});

test('T-003 (AC-3, AC-4): ai_core/bg_process.rs implements bounded background process manager with offload', () => {
  assert.equal(
    exists('src-tauri/src/ai_core/bg_process.rs'),
    true,
    'src-tauri/src/ai_core/bg_process.rs must exist',
  );
  const src = read('src-tauri/src/ai_core/bg_process.rs');
  assert.match(src, /MAX_CONCURRENT_BG_PROCESSES\s*:\s*usize\s*=\s*8/, 'max concurrent bg processes must be 8');
  assert.match(src, /pub\s+fn\s+global_bg_manager\s*\(/, 'must expose global_bg_manager');
  assert.match(src, /pub\s+async\s+fn\s+bg_start\s*\(/, 'must expose bg_start');
  assert.match(src, /pub\s+async\s+fn\s+bg_status\s*\(/, 'must expose bg_status');
  assert.match(src, /pub\s+async\s+fn\s+bg_send_input\s*\(/, 'must expose bg_send_input');
  assert.match(src, /pub\s+async\s+fn\s+bg_kill\s*\(/, 'must expose bg_kill');
  assert.match(src, /pub\s+fn\s+list_processes\s*\(/, 'must expose list_processes');
  assert.match(src, /is_hardline_blocked_command/, 'must enforce hardline command blocklist');
  assert.match(src, /offload_large_output/, 'must integrate large output offload');
  assert.match(src, /kill_on_drop\s*\(\s*true\s*\)/, 'must set kill_on_drop(true)');
  assert.match(src, /0x0800_0000|0x08000000/, 'must set Windows CREATE_NO_WINDOW');
  assert.match(src, /#\[cfg\(test\)\]/, 'must include Rust unit tests');
});

test('T-004 (AC-5): ai_core/subagent.rs implements writable subagent prompt and Git Worktree isolation helpers', () => {
  const src = read('src-tauri/src/ai_core/subagent.rs');
  assert.match(src, /pub\s+fn\s+resolve_writable_subagent_prompt\s*\(/, 'must expose resolve_writable_subagent_prompt');
  assert.match(src, /pub\s+async\s+fn\s+prepare_subagent_worktree\s*\(/, 'must expose prepare_subagent_worktree');
  assert.match(src, /pub\s+async\s+fn\s+collect_worktree_summary\s*\(/, 'must expose collect_worktree_summary');
  assert.match(src, /agent\/sub-/, 'must use agent/sub-<short_id> worktree branch prefix');
  assert.match(src, /0x0800_0000|0x08000000/, 'must set Windows CREATE_NO_WINDOW for git worktree');
  assert.match(src, /git/, 'must invoke git rev-parse / worktree / status / diff');
});

test('T-005 (AC-1, AC-2, AC-3, AC-6): ai_core exports mcp_pool/bg_process, mcp_skills uses pool, commands/harness_v3.rs exposes 9 commands', () => {
  const aiMod = read('src-tauri/src/ai_core/mod.rs');
  assert.match(aiMod, /\bpub\s+mod\s+mcp_pool\s*;/, 'ai_core/mod.rs must export pub mod mcp_pool');
  assert.match(aiMod, /\bpub\s+mod\s+bg_process\s*;/, 'ai_core/mod.rs must export pub mod bg_process');

  const mcpSkills = read('src-tauri/src/commands/mcp_skills.rs');
  assert.match(mcpSkills, /global_mcp_pool\s*\(/, 'commands/mcp_skills.rs must route stdio calls through global_mcp_pool()');

  assert.equal(
    exists('src-tauri/src/commands/harness_v3.rs'),
    true,
    'src-tauri/src/commands/harness_v3.rs must exist',
  );
  const harnessV3 = read('src-tauri/src/commands/harness_v3.rs');
  const cmds = [
    'mcp_pool_status',
    'mcp_pool_reset',
    'mcp_list_resources',
    'mcp_read_resource',
    'mcp_list_prompts',
    'mcp_get_prompt',
    'bg_process_list',
    'bg_process_status',
    'bg_process_kill',
  ];
  for (const name of cmds) {
    assert.match(
      harnessV3,
      new RegExp(`pub\\s+async\\s+fn\\s+${name}\\b|pub\\s+fn\\s+${name}\\b`),
      `commands/harness_v3.rs must expose command ${name}`,
    );
  }

  const commandsRs = read('src-tauri/src/commands.rs');
  assert.match(commandsRs, /\bpub\s+mod\s+harness_v3\s*;/, 'commands.rs must declare pub mod harness_v3');
  assert.match(commandsRs, /\bpub\s+use\s+harness_v3::\*\s*;/, 'commands.rs must re-export harness_v3::*');
});

test('T-006 (AC-2, AC-3, AC-4, AC-5): ai_engine.rs registers v3 tools, large output offload, and writable worktree subagent', () => {
  const engine = read('src-tauri/src/ai_engine.rs');
  for (const tool of [
    'mcp_list_resources',
    'mcp_read_resource',
    'mcp_list_prompts',
    'mcp_get_prompt',
    'bg_start',
    'bg_status',
    'bg_send_input',
    'bg_kill',
  ]) {
    assert.match(engine, new RegExp(`"${tool}"`), `ai_engine.rs must define & dispatch ${tool}`);
  }
  assert.match(engine, /offload_large_output/, 'ai_engine.rs must offload >12KB tool outputs');
  assert.match(engine, /prepare_subagent_worktree/, 'ai_engine.rs must support Git Worktree isolation for writable subagents');
  assert.match(engine, /collect_worktree_summary/, 'ai_engine.rs must return worktree diff summary');
  assert.match(engine, /"writable"/, 'delegate_subagent schema must include writable parameter');
  assert.match(engine, /"worktree"/, 'delegate_subagent schema must include worktree parameter');
});

test('T-007 (AC-6, AC-8): all 9 harness_v3 commands have 4-file parity across lib.rs, web_server.rs, and src/api/tauri.ts', () => {
  const libRs = read('src-tauri/src/lib.rs');
  const webRs = read('src-tauri/src/web_server.rs');
  const tauriTs = read('src/api/tauri.ts');

  const cmds = [
    'mcp_pool_status',
    'mcp_pool_reset',
    'mcp_list_resources',
    'mcp_read_resource',
    'mcp_list_prompts',
    'mcp_get_prompt',
    'bg_process_list',
    'bg_process_status',
    'bg_process_kill',
  ];
  for (const name of cmds) {
    assert.match(libRs, new RegExp(`commands::${name}\\b`), `lib.rs must register commands::${name}`);
    assert.match(webRs, new RegExp(`"${name}"\\s*=>`), `web_server.rs must route "${name}"`);
    assert.match(tauriTs, new RegExp(`['"]${name}['"]`), `src/api/tauri.ts must invoke ${name}`);
  }
});

test('T-008 (AC-7): Harness Drawer UI exposes MCP pool & background process tabs with Slate palette and zero native popups', () => {
  const composable = read('src/composables/useWorkspaceAgentFeatures.ts');
  const drawer = read('src/components/workspace/WorkspaceRightCanvas.vue');
  const view = read('src/views/AssistantWorkspaceView.vue');

  assert.match(composable, /refreshMcpPool/, 'composable must expose refreshMcpPool');
  assert.match(composable, /resetMcpPool/, 'composable must expose resetMcpPool');
  assert.match(composable, /refreshBgProcesses/, 'composable must expose refreshBgProcesses');
  assert.match(composable, /inspectBgProcess/, 'composable must expose inspectBgProcess');
  assert.match(composable, /killBgProcess/, 'composable must expose killBgProcess');

  assert.match(drawer, /name="mcp"/, 'WorkspaceRightCanvas must include MCP pool tab');
  assert.match(drawer, /name="bg"/, 'WorkspaceRightCanvas must include background processes tab');
  assert.doesNotMatch(drawer, /\b(purple|violet|indigo|fuchsia)\b/i, 'Harness Drawer must stay strictly Slate (zero purple)');
  assert.doesNotMatch(drawer, /\b(alert|confirm|prompt)\s*\(/, 'Harness Drawer must not use native browser popups');

  assert.match(view, /:mcp-pool-sessions=/, 'AssistantWorkspaceView must bind mcp-pool-sessions');
  assert.match(view, /:bg-processes=/, 'AssistantWorkspaceView must bind bg-processes');
  assert.match(view, /@kill-bg-process=/, 'AssistantWorkspaceView must bind kill-bg-process');
});
