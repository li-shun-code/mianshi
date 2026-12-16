import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(import.meta.dirname, '..');

function readFile(relPath) {
  return __readMod(ROOT, relPath);
}

test('Embedded Rust Web/SSE server serves bundled assets, /api/invoke, /api/events, and /api/kv', () => {
  const webServer = readFile('src-tauri/src/web_server.rs');
  const libRs = readFile('src-tauri/src/lib.rs');
  const commandsRs = readFile('src-tauri/src/commands.rs');

  assert.match(webServer, /app\.asset_resolver\(\)/);
  assert.match(webServer, /\/api\/invoke\//);
  assert.match(webServer, /\/api\/events/);
  assert.match(webServer, /\/api\/kv/);
  assert.match(webServer, /text\/event-stream/);
  assert.match(webServer, /project_chat_workspace/);
  assert.match(commandsRs, /pub async fn start_web_server/);
  assert.match(commandsRs, /pub fn stop_web_server/);
  assert.match(commandsRs, /pub fn get_web_server_status/);
  assert.match(libRs, /commands::start_web_server/);
  assert.match(libRs, /commands::stop_web_server/);
  assert.match(libRs, /commands::get_web_server_status/);
});

test('Frontend tauri.ts transparently bridges invoke/listen to HTTP/SSE in browser runtime', () => {
  const tauriTs = readFile('src/api/tauri.ts');
  assert.match(tauriTs, /export function isTauriRuntime/);
  assert.match(tauriTs, /new EventSource\(/);
  assert.match(tauriTs, /\/api\/events/);
  assert.match(tauriTs, /\/api\/invoke\/\$\{encodeURIComponent\(cmd\)\}/);
  assert.match(tauriTs, /startWebServer/);
  assert.match(tauriTs, /syncWebKvGet/);
  assert.match(tauriTs, /syncWebKvSet/);
});

test('SettingsModal provides Web Access tab and App.vue syncs workspace KV & auto-starts Web server', () => {
  const modal = readFile('src/components/SettingsModal.vue');
  const app = readFile('src/App.vue');

  assert.match(modal, /key:\s*'web'/);
  assert.match(modal, /开启本地 Web 访问服务/);
  assert.match(modal, /在浏览器打开/);
  assert.match(modal, /允许局域网设备访问/);
  assert.match(app, /syncWebKvSet/);
  assert.match(app, /syncWebKvGet/);
  assert.match(app, /devnote\.web\.enabled/);
});
