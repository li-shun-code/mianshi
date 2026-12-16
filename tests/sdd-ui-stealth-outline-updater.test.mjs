import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(import.meta.dirname, '..');

function readFile(relPath) {
  return __readMod(ROOT, relPath);
}

test('Req 1: App title & brand use neutral English name DevNote Studio without 面试', () => {
  const indexHtml = readFile('index.html');
  const tauriConf = readFile('src-tauri/tauri.conf.json');
  const appVue = readFile('src/App.vue');

  assert.match(indexHtml, /<title>DevNote Studio<\/title>/);
  assert.doesNotMatch(indexHtml, /面试/);
  assert.match(tauriConf, /"title":\s*"DevNote Studio"/);
  assert.match(appVue, /DevNote Studio/);
});

test('Req 2 & 3: Bottom-left Settings button opens SettingsModal with AI, Web Access, and Update tabs (legacy mode switcher removed)', () => {
  const appVue = readFile('src/App.vue');
  const settingsModal = readFile('src/components/SettingsModal.vue');
  const stealthStore = readFile('src/utils/stealthStore.ts');

  assert.match(appVue, /openSettings\('model'\)/);
  assert.match(appVue, /SettingsModal/);
  assert.match(settingsModal, /AiSettingsView\s+embedded/);
  assert.doesNotMatch(settingsModal, /label:\s*'使用模式'/);
  assert.match(settingsModal, /Web 访问/);
  assert.match(settingsModal, /更新网络连接方式/);
  assert.match(stealthStore, /STEALTH_WORD_PAIRS/);
  assert.match(stealthStore, /技术复盘/);
  assert.match(stealthStore, /个人档案/);
});

test('Req 3b & 6: AssistantWorkspaceView replaces legacy ProjectsView with compact toolbar and on-demand project canvas', () => {
  const wsVue = readFile('src/views/AssistantWorkspaceView.vue');

  assert.doesNotMatch(wsVue, /工作台工具/);
  assert.match(wsVue, /rightPanelOpen/);
  assert.match(wsVue, /show_canvas/);
  assert.match(wsVue, /MarkdownWithMermaid/);
});

test('Req 4: MarkdownWithMermaid zoom modal supports crisp vector scaling up to 400%, wheel zoom, fit, and drag pan', () => {
  const mmd = readFile('src/components/MarkdownWithMermaid.vue');

  assert.match(mmd, /prepareZoomSvg/);
  assert.match(mmd, /extractSvgDimensions/);
  assert.match(mmd, /fitZoomToViewport/);
  assert.match(mmd, /handleZoomWheel/);
  assert.match(mmd, /startPan/);
  assert.match(mmd, /Math\.min\(400/);
});

test('Req 5: KnowledgeView supports full document preview drawer with Markdown/Mermaid rendering and FTS5 chunks tab', () => {
  const kb = readFile('src/views/KnowledgeView.vue');

  assert.match(kb, /MarkdownWithMermaid/);
  assert.match(kb, /openDocPreview/);
  assert.match(kb, /原文预览/);
  assert.match(kb, /FTS5 切片/);
  assert.match(kb, /copyPreviewContent/);
});

test('Req 7: Rust updater supports TUN mode fallback (no_proxy + IPv4 + http1_only) and custom proxy modes', () => {
  const updater = readFile('src-tauri/src/updater.rs');
  const commands = readFile('src-tauri/src/commands.rs');
  const tauriApi = readFile('src/api/tauri.ts');

  assert.match(updater, /no_proxy\(\)/);
  assert.match(updater, /Ipv4Addr::UNSPECIFIED/);
  assert.match(updater, /http1_only\(\)/);
  assert.match(updater, /send_get_resilient/);
  assert.match(commands, /proxy_mode:\s*Option<String>/);
  assert.match(tauriApi, /proxyMode:\s*proxyMode\s*\?\?\s*'auto'/);
});
