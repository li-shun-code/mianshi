import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => __readMod(ROOT, rel);

test('T-001: Eye-friendly slate text & muted steel-blue (#336699) theme across main.css and visual components', () => {
  const css = read('src/styles/main.css');
  assert.match(css, /--el-color-primary:\s*#336699/i);
  assert.match(css, /#f7f8fa/i);
  assert.doesNotMatch(css, /\.md-body code\s*\{[^}]*#1d4ed8/i);

  const constitution = read('.sdd/constitution.md');
  assert.match(constitution, /#336699/i);

  const mmd = read('src/components/MarkdownWithMermaid.vue');
  assert.doesNotMatch(mmd, /color:\s*#1d4ed8/i);
  assert.doesNotMatch(mmd, /color:\s*#1e3a8a/i);
  assert.doesNotMatch(mmd, /text-blue-700/);

  for (const rel of [
    'src/components/MarkmapBlock.vue',
    'src/components/EchartsBlock.vue',
    'src/components/InteractiveStudyBlock.vue',
  ]) {
    const src = read(rel);
    assert.doesNotMatch(src, /text-blue-700/, `${rel} should not use harsh text-blue-700`);
    assert.doesNotMatch(src, /bg-blue-50\/70/, `${rel} should use neutral slate card header`);
  }
});

test('T-002: assistantStore supports 3 modes, 4 standard permission modes, project/general namespaces, and dynamic slash commands', () => {
  const storePath = path.join(ROOT, 'src/utils/assistantStore.ts');
  assert.ok(fs.existsSync(storePath), 'src/utils/assistantStore.ts must exist');
  const src = read('src/utils/assistantStore.ts');

  // Namespaces
  assert.match(src, /export const GENERAL_CHAT_NAMESPACE\s*=\s*['"]general['"]/);
  assert.match(src, /export function projectChatNamespace\(/);
  assert.match(src, /`proj:\$\{/);

  // 3 Modes (chat / work / study)
  assert.match(src, /export type AssistantMode\s*=\s*['"]chat['"]\s*\|\s*['"]work['"]\s*\|\s*['"]study['"]/);
  assert.match(src, /export const ASSISTANT_MODES/);

  // 4 Standard Permission Modes (DEC-009)
  assert.match(
    src,
    /export type PermissionMode\s*=\s*['"]plan['"]\s*\|\s*['"]ask['"]\s*\|\s*['"]accept_edits['"]\s*\|\s*['"]bypass['"]/,
  );
  assert.match(src, /export const PERMISSION_MODES/);

  // Persistence & prompt prefix & action guard
  assert.match(src, /export function loadAssistantMode\(/);
  assert.match(src, /export function saveAssistantMode\(/);
  assert.match(src, /export function loadPermissionMode\(/);
  assert.match(src, /export function savePermissionMode\(/);
  assert.match(src, /export function getReplyBudgetHint\(/);
  assert.match(src, /export function shouldAutoApplyActions\(/);
  assert.match(src, /delete_doc/);

  // Slash commands & dynamic plugin filtering
  assert.match(src, /export function listSlashCommands\(/);
  assert.match(src, /export function filterSlashCommands\(/);
  assert.match(src, /\/analyze/);
  assert.match(src, /\/compact/);
  assert.match(src, /\/work/);
  assert.match(src, /\/learn/);
  assert.match(src, /\/mindmap/);
  assert.match(src, /\/quiz/);
  assert.match(src, /\/resume/);
  assert.match(src, /\/interview/);
  assert.match(src, /\/review/);

  // Session wrappers
  assert.match(src, /export function loadGeneralSessions\(/);
  assert.match(src, /export function createGeneralSession\(/);
  assert.match(src, /export function loadProjectSessions\(/);
  assert.match(src, /export function createProjectSession\(/);
});

test('T-003: pluginStore (enable/disable), PluginCenterModal, built-in 资料库 rename & noise reduction, and sync_project_doc_to_knowledge backend', () => {
  // 1. pluginStore.ts
  assert.ok(fs.existsSync(path.join(ROOT, 'src/utils/pluginStore.ts')), 'src/utils/pluginStore.ts must exist');
  const pStore = read('src/utils/pluginStore.ts');
  assert.match(pStore, /resume-studio/);
  assert.match(pStore, /mock-interview/);
  assert.match(pStore, /knowledge-review/);
  assert.match(pStore, /defaultEnabled:\s*false/);
  assert.match(pStore, /export function usePluginStore\(/);
  assert.match(pStore, /export function setPluginEnabled\(/);
  assert.match(pStore, /export function isPluginEnabled\(/);

  // 2. PluginCenterModal.vue
  assert.ok(
    fs.existsSync(path.join(ROOT, 'src/components/PluginCenterModal.vue')),
    'src/components/PluginCenterModal.vue must exist',
  );
  const modal = read('src/components/PluginCenterModal.vue');
  assert.match(modal, /插件中心/);
  assert.match(modal, /el-switch/);
  assert.match(modal, /usePluginStore/);

  // 3. KnowledgeView.vue renamed to 资料库 with low-noise dropdown and eye-friendly palette
  const kb = read('src/views/KnowledgeView.vue');
  assert.match(kb, /<h1[^>]*>资料库<\/h1>/);
  assert.match(kb, /el-dropdown/);
  assert.doesNotMatch(kb, /text-blue-700/);

  // 4. Rust + tauri.ts sync_project_doc_to_knowledge
  const cmds = read('src-tauri/src/commands.rs');
  assert.match(cmds, /pub fn sync_project_doc_to_knowledge\(/);
  assert.match(cmds, /项目知识库/);

  const libRs = read('src-tauri/src/lib.rs');
  assert.match(libRs, /commands::sync_project_doc_to_knowledge/);

  const webRs = read('src-tauri/src/web_server.rs');
  assert.match(webRs, /"sync_project_doc_to_knowledge"/);

  const tauriTs = read('src/api/tauri.ts');
  assert.match(tauriTs, /syncProjectDocToKnowledge:\s*\(/);
});

test('T-004: AssistantWorkspaceView implements Codex-style centered chat, 4 permission modes, / command popover, on-demand right canvas, and project analysis auto-sync to 资料库', () => {
  const viewPath = path.join(ROOT, 'src/views/AssistantWorkspaceView.vue');
  assert.ok(fs.existsSync(viewPath), 'src/views/AssistantWorkspaceView.vue must exist');
  const src = read('src/views/AssistantWorkspaceView.vue');

  // Codex-style layout + 4 permission modes
  assert.match(src, /codex-composer/);
  assert.match(src, /PERMISSION_MODES/);
  assert.match(src, /shouldAutoApplyActions/);
  assert.match(src, /getReplyBudgetHint/);

  // Slash command keyboard popover
  assert.match(src, /filterSlashCommands/);
  assert.match(src, /ArrowDown/);
  assert.match(src, /ArrowUp/);

  // Built-in visual answer engine + activity + collapsible + model switcher
  assert.match(src, /MarkdownWithMermaid/);
  assert.match(src, /ToolActivityTimeline/);
  assert.match(src, /ModelSwitcher/);
  assert.match(src, /@ask-node/);

  // Non-bypassable delete_doc confirmation modal
  assert.match(src, /ElMessageBox\.confirm/);
  assert.match(src, /delete_doc/);

  // On-demand right canvas (default hidden) + retained project analysis auto-sync to 资料库
  assert.match(src, /rightPanelOpen\s*=\s*ref\(false\)/);
  assert.match(src, /aiScanProjectDirectory/);
  assert.match(src, /syncProjectDocToKnowledge/);
  assert.match(src, /项目源码分析/);

  // Eye-friendly palette (no harsh blue heading/body text or purple)
  assert.doesNotMatch(src, /text-blue-700/);
  assert.doesNotMatch(src, /\b(indigo|purple|violet)-/);
});

test('T-005: App.vue refactored into DeepSeek-style minimalist shell with project-folder multi-chat sidebar, built-in 资料库 & 插件中心, and dynamic enabled plugins', () => {
  const src = read('src/App.vue');

  // Default main assistant workspace
  assert.match(src, /AssistantWorkspaceView/);
  assert.match(src, /PluginCenterModal/);
  assert.match(src, /usePluginStore/);

  // DeepSeek-style sidebar controls: + 新建对话, 项目文件夹多对话, 自由对话
  assert.match(src, /新建对话/);
  assert.match(src, /新建项目/);
  assert.match(src, /loadProjectSessions/);
  assert.match(src, /createProjectSession/);
  assert.match(src, /loadGeneralSessions/);
  assert.match(src, /createGeneralSession/);

  // Built-in 资料库 & 插件中心 & dynamic plugin fallback
  assert.match(src, /资料库/);
  assert.match(src, /管理扩展/);
  assert.match(src, /enabledPlugins/);
  assert.match(src, /resume-studio/);
  assert.match(src, /mock-interview/);
  assert.match(src, /knowledge-review/);

  // No harsh blue text or purple
  assert.doesNotMatch(src, /text-blue-700/);
  assert.doesNotMatch(src, /\b(indigo|purple|violet)-/);
  assert.doesNotMatch(src, /\bwindow\.(alert|confirm|prompt)\b/);
});

test('T-006: M1 constitution audit — zero purple, zero native browser popups, and zero harsh blue text across all M1 files', () => {
  const m1Files = [
    'src/App.vue',
    'src/views/AssistantWorkspaceView.vue',
    'src/views/KnowledgeView.vue',
    'src/components/PluginCenterModal.vue',
    'src/components/MarkdownWithMermaid.vue',
    'src/components/MarkmapBlock.vue',
    'src/components/EchartsBlock.vue',
    'src/components/InteractiveStudyBlock.vue',
    'src/utils/assistantStore.ts',
    'src/utils/pluginStore.ts',
  ];

  for (const rel of m1Files) {
    const content = read(rel);
    assert.doesNotMatch(content, /\b(indigo|purple|violet)-/i, `${rel} must not contain purple/indigo classes`);
    assert.doesNotMatch(content, /\bwindow\.(alert|confirm|prompt)\b/, `${rel} must not use native browser popups`);
    assert.doesNotMatch(content, /text-blue-700/, `${rel} must not use harsh text-blue-700`);
  }
});
