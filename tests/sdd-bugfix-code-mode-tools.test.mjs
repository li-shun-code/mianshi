import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => {
  const full = path.join(ROOT, rel);
  return fs.existsSync(full) ? __readMod(ROOT, rel) : '';
};

test('Pillar 1: Modular unified AI core exists under src-tauri/src/ai_core/', () => {
  for (const rel of [
    'src-tauri/src/ai_core/mod.rs',
    'src-tauri/src/ai_core/sampling.rs',
    'src-tauri/src/ai_core/prompts.rs',
    'src-tauri/src/ai_core/approval.rs',
    'src-tauri/src/ai_core/workspace_tools.rs',
  ]) {
    assert.ok(fs.existsSync(path.join(ROOT, rel)), `Expected modular AI core file: ${rel}`);
  }
  const libRs = read('src-tauri/src/lib.rs');
  assert.match(libRs, /mod\s+ai_core\s*;/, 'lib.rs must register mod ai_core');
});

test('Pillar 2: Code mode exposes Hermes-style write/exec tools with real-time approval gate & hardline safety', () => {
  const aiEngine = read('src-tauri/src/ai_engine.rs');
  const workspaceTools = read('src-tauri/src/ai_core/workspace_tools.rs');
  const approval = read('src-tauri/src/ai_core/approval.rs');
  const commands = read('src-tauri/src/commands.rs');
  const libRs = read('src-tauri/src/lib.rs');
  const webServer = read('src-tauri/src/web_server.rs');
  const tauriTs = read('src/api/tauri.ts');

  const backendToolsCombined = `${aiEngine}\n${workspaceTools}`;
  assert.match(backendToolsCombined, /run_workspace_command/, 'Must expose run_workspace_command tool');
  assert.match(backendToolsCombined, /patch_file/, 'Must expose patch_file tool');
  assert.match(backendToolsCombined, /write_file/, 'Must expose write_file tool');
  assert.match(aiEngine, /allow_workspace_write/, 'StreamOptions must gate write/exec tools via allow_workspace_write');
  assert.match(aiEngine, /writable_dirs/, 'StreamOptions must scope write/exec tools strictly to writable_dirs');

  // Hardline security & env sanitization
  assert.match(approval, /ToolApprovalState/, 'approval.rs must define ToolApprovalState');
  assert.match(approval, /is_hardline_blocked_command/, 'approval.rs must enforce hardline command blocklist');
  assert.match(approval, /is_sensitive_file/, 'approval.rs must block sensitive files (.env, *.key, *.pem, etc.)');
  assert.match(approval, /sanitized_child_env/, 'approval.rs must strip secret env vars for child processes');
  assert.match(workspaceTools, /CREATE_NO_WINDOW/, 'workspace_tools.rs must hide Windows console windows');

  // Real-time approval command & SSE event bridge
  assert.match(commands, /pub fn respond_tool_approval/, 'commands.rs must expose respond_tool_approval');
  assert.match(commands, /tool-approval-request/, 'commands.rs must emit tool-approval-request events');
  assert.match(libRs, /ToolApprovalState/, 'lib.rs must manage ToolApprovalState');
  assert.match(libRs, /commands::respond_tool_approval/, 'lib.rs must register respond_tool_approval');
  assert.match(webServer, /"tool-approval-request"/, 'web_server.rs STREAM_EVENTS must include tool-approval-request');
  assert.match(webServer, /"respond_tool_approval"/, 'web_server.rs must route respond_tool_approval');
  assert.match(tauriTs, /respondToolApproval/, 'tauri.ts must expose respondToolApproval');
  assert.match(tauriTs, /onToolApprovalRequest/, 'tauri.ts must expose onToolApprovalRequest');
  assert.ok(
    fs.existsSync(path.join(ROOT, 'src/components/ToolApprovalCard.vue')),
    'ToolApprovalCard.vue must exist as a dedicated reusable component'
  );
});

test('Pillar 3: Unified prompt assembly prevents unsolicited flowcharts/options in code & chat modes', () => {
  const prompts = read('src-tauri/src/ai_core/prompts.rs');
  const commands = read('src-tauri/src/commands.rs');
  const assistantStore = read('src/utils/assistantStore.ts');

  assert.match(prompts, /pub fn build_workspace_system_prompt/, 'prompts.rs must define build_workspace_system_prompt');
  assert.match(prompts, /不要主动输出.*流程图|不要.*主动.*Mermaid|禁止.*无故.*流程图/i, 'code/chat prompt must explicitly forbid unsolicited diagrams/options');
  assert.match(commands, /build_workspace_system_prompt/, 'commands.rs must delegate workspace prompt assembly to unified ai_core::prompts');
  assert.doesNotMatch(
    assistantStore,
    /默认优先画流程图|必须附带.*选项/,
    'assistantStore.ts must not force flowcharts or option menus'
  );
});

test('Pillar 4: Unified sampling parameter routing handles mode x model temperature and OMIT_TEMPERATURE', () => {
  const sampling = read('src-tauri/src/ai_core/sampling.rs');
  const aiEngine = read('src-tauri/src/ai_engine.rs');

  assert.match(sampling, /pub fn resolve_sampling_params/, 'sampling.rs must define resolve_sampling_params');
  assert.match(sampling, /should_omit_temperature/, 'sampling.rs must protect reasoning/restricted models from HTTP 400');
  assert.match(sampling, /deepseek-reasoner|gpt-5|claude-4-7|gemini-3/, 'sampling.rs must cover modern reasoning model families');
  assert.match(aiEngine, /apply_openai_sampling_params|resolve_sampling_params/, 'ai_engine.rs must route OpenAI sampling params through unified sampling.rs');
});

test('Pillar 5: Codex-desktop style first-turn mode lock persists per session and passes activeMode + permissionMode', () => {
  const chatHistory = read('src/utils/resumeChatHistory.ts');
  const workspaceView = read('src/views/AssistantWorkspaceView.vue');

  assert.match(chatHistory, /lockedMode\??:/, 'ChatSessionRecord must persist lockedMode');
  assert.match(chatHistory, /export function lockSessionMode/, 'resumeChatHistory.ts must export lockSessionMode');
  assert.match(workspaceView, /isModeLocked/, 'AssistantWorkspaceView.vue must track isModeLocked');
  assert.match(workspaceView, /lockSessionMode/, 'AssistantWorkspaceView.vue must lock mode on first user message');
  assert.match(workspaceView, /ToolApprovalCard/, 'AssistantWorkspaceView.vue must mount ToolApprovalCard');
  assert.match(workspaceView, /assistantMode:\s*targetMode/, 'AssistantWorkspaceView.vue must pass targetMode to projectChatWorkspace');
  assert.match(workspaceView, /permissionMode:\s*permissionMode\.value/, 'AssistantWorkspaceView.vue must pass permissionMode to projectChatWorkspace');
});
