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

test('Bug 1: Local CLI uses per-read idle timeout + generous total ceiling + headless claude --permission-mode + 1800s max', () => {
  const aiEngine = read('src-tauri/src/ai_engine.rs');
  const commands = read('src-tauri/src/commands.rs');
  const aiSettings = read('src/views/AiSettingsView.vue');

  // Per-read idle timeout instead of flat wall-clock timeout over whole stream
  assert.match(aiEngine, /idle_dur|idle_timeout/, 'ai_engine.rs must use per-read idle timeout in stream_local_cli');
  assert.match(aiEngine, /max_total_dur|total_deadline/, 'ai_engine.rs must enforce a generous total ceiling');
  assert.match(
    aiEngine,
    /"ask"\s*\|\s*"accept_edits"\s*=>[\s\S]*?acceptEdits/,
    'claude_code in ask/accept_edits write mode must pass --permission-mode acceptEdits so closed stdin never hangs'
  );

  // Higher default & clamp for local CLI timeouts
  assert.match(commands, /clamp\(15,\s*1800\)/, 'commands.rs save_ai_provider must allow timeout up to 1800s');
  assert.match(aiSettings, /:max="1800"/, 'AiSettingsView.vue must allow timeout up to 1800s');
});

test('Bug 2: Project & session switching persists activeSessionId and clicking expanded inactive project switches to it', () => {
  const chatHistory = read('src/utils/resumeChatHistory.ts');
  const appVue = read('src/App.vue');

  assert.match(
    chatHistory,
    /export function setActiveChatSession\(/,
    'resumeChatHistory.ts must export setActiveChatSession'
  );
  assert.match(
    appVue,
    /setActiveChatSession/,
    'App.vue must persist activeSessionId via setActiveChatSession when selecting sessions'
  );
  assert.match(
    appVue,
    /function handleProjectHeaderClick[\s\S]*?activeProjectId\.value\s*!==\s*project\.id/,
    'handleProjectHeaderClick must switch to inactive project even when already expanded'
  );
});

test('Bug 3: Session isolation pins streaming, activity, memory snapshots, and prompt cache to namespaced sessionKey', () => {
  const commands = read('src-tauri/src/commands.rs');
  const tauriTs = read('src/api/tauri.ts');
  const workspace = read('src/views/AssistantWorkspaceView.vue');

  assert.match(
    commands,
    /session_id:\s*Option<String>/,
    'project_chat_workspace must accept optional session_id'
  );
  assert.match(
    commands,
    /format!\("project-chat:\{[^}]+\}"/,
    'project_chat_workspace must register per-session stream key'
  );
  assert.match(
    tauriTs,
    /sessionId\?:\s*string\s*\|\s*null/,
    'tauri.ts projectChatWorkspace must accept sessionId'
  );
  assert.match(
    workspace,
    /activeStreamSessionKey/,
    'AssistantWorkspaceView.vue must track activeStreamSessionKey'
  );
  assert.match(
    workspace,
    /isCurrentSessionStreaming/,
    'AssistantWorkspaceView.vue must scope streaming UI to the active session'
  );
  assert.match(
    workspace,
    /appendMessageToSession/,
    'AssistantWorkspaceView.vue must write async replies into their originating session'
  );
  assert.match(
    workspace,
    /getOrCreateFrozenMemorySnapshot\(targetSessionKey\)|getOrCreateFrozenMemorySnapshot\(currentSessionKey/,
    'Frozen memory snapshot must use namespaced session key'
  );
});

test('Req 4: Legacy study/interview stealth switch removed; Codex tri-mode workspace enforces mode-gated write tools', () => {
  const settingsModal = read('src/components/SettingsModal.vue');
  const workspace = read('src/views/AssistantWorkspaceView.vue');
  const commands = read('src-tauri/src/commands.rs');

  assert.doesNotMatch(
    settingsModal,
    /label:\s*'使用模式'/,
    'SettingsModal.vue must not show legacy study/interview mode switcher tab'
  );
  assert.doesNotMatch(
    settingsModal,
    /handleAppModeChange/,
    'SettingsModal.vue must not contain legacy study/interview mode switch handler'
  );
  assert.match(
    workspace,
    /ASSISTANT_MODES/,
    'AssistantWorkspaceView.vue must render Codex tri-mode selector (chat/work/study)'
  );
  assert.match(
    workspace,
    /isModeLocked/,
    'AssistantWorkspaceView.vue must lock mode after first user turn'
  );
  assert.match(
    commands,
    /let allow_workspace_write\s*=\s*is_work_mode\s*&&\s*perm_norm\s*!=\s*"plan"\s*&&\s*!code_dirs\.is_empty\(\)/,
    'commands.rs must gate allow_workspace_write by work mode + non-plan permission + attached code dirs'
  );
  // Codex-style composer & zero purple
  assert.match(workspace, /codex-composer|codex-thread/, 'AssistantWorkspaceView.vue should use Codex-style layout classes');
  assert.doesNotMatch(workspace, /\b(indigo|purple|violet)-/i, 'AssistantWorkspaceView.vue must not use purple/indigo classes');
});

test('Req 5: "展开完整回复" collapse wrapper is completely removed', () => {
  const collapsible = read('src/components/CollapsibleAiMessage.vue');
  const workspace = read('src/views/AssistantWorkspaceView.vue');

  assert.doesNotMatch(collapsible, /展开完整回复/, 'CollapsibleAiMessage.vue must not render "展开完整回复"');
  assert.doesNotMatch(workspace, /CollapsibleAiMessage/, 'AssistantWorkspaceView.vue must not wrap AI replies in CollapsibleAiMessage');
});

test('Bug 5: README.md and GLOSSARY.md reflect current DevNote Studio architecture', () => {
  const readme = read('README.md');
  const glossary = read('GLOSSARY.md');

  assert.match(readme, /DevNote Studio/, 'README.md must title the app DevNote Studio');
  assert.match(readme, /ai_core/, 'README.md must document unified ai_core architecture');
  assert.match(readme, /空闲超时|Idle Timeout/i, 'README.md must document local CLI idle timeout');
  assert.doesNotMatch(readme, /--output-format text/, 'README.md must not describe obsolete non-streaming CLI flag');

  assert.match(glossary, /AI Core/, 'GLOSSARY.md must define AI Core');
  assert.match(glossary, /空闲超时|Idle Timeout/i, 'GLOSSARY.md must define Idle Timeout');
  assert.match(glossary, /会话命名空间隔离|Session Isolation/i, 'GLOSSARY.md must define session isolation');
});

test('Bug 7: Mermaid zoom preserves scrollability without left-edge clipping or wheel hijacking', () => {
  const mermaid = read('src/components/MarkdownWithMermaid.vue');
  assert.match(mermaid, /w-max min-w-full/, 'Mermaid viewport must allow full-width scrolling when zoomed');
  assert.match(mermaid, /!e\.ctrlKey && !e\.metaKey/, 'Mermaid wheel handler must only zoom with Ctrl/Meta so normal scrolling works');
  assert.match(mermaid, /preserveAspectRatio.*xMidYMid meet/, 'Mermaid SVG must preserve aspect ratio cleanly');

  const markmap = read('src/components/MarkmapBlock.vue');
  assert.match(markmap, /calc\(100vh-190px\)/, 'Markmap fullscreen viewport must fit within visible height');
});

test('Req 8: WeChat / QQ IM Bridge uses simplified onboarding with collapsed advanced config', () => {
  const imModal = read('src/components/ImBridgeModal.vue');
  assert.match(imModal, /AppID:AppSecret/, 'QQ Bot onboarding must support one-line AppID:AppSecret input');
  assert.match(imModal, /send_private_msg/, 'NapCat / OneBot preset must be available as a 1-click option');
  assert.match(imModal, /高级配置/, 'Advanced fields must be collapsed under 高级配置');
});

