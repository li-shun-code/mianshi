import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = process.cwd();

test('AC-5: BuiltinBrowserDrawer supports readable snapshot preview toggle and Chrome detection banner', () => {
  const drawerSrc = fs.readFileSync(path.join(root, 'src/components/BuiltinBrowserDrawer.vue'), 'utf8');
  assert.match(drawerSrc, /previewMode/);
  assert.match(drawerSrc, /可读快照预览/);
  assert.match(drawerSrc, /tauriApi\.browserDetectChrome/);
  assert.match(drawerSrc, /chromeStatus/);
  assert.match(drawerSrc, /本机 Chrome Headless 已就绪/);
});

test('AC-5: ImBridgeModal clearly distinguishes one-way Webhook push vs two-way remote control with Web Server status', () => {
  const imSrc = fs.readFileSync(path.join(root, 'src/components/ImBridgeModal.vue'), 'utf8');
  assert.match(imSrc, /单向 Webhook 推送/);
  assert.match(imSrc, /双向反向控制/);
  assert.match(imSrc, /webServerRunning/);
  assert.match(imSrc, /Web 服务运行中/);
  assert.match(imSrc, /Web 服务未启动/);
});
