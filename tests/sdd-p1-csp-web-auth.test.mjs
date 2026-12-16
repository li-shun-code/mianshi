import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-002 / AC-3: tauri.conf.json CSP explicitly permits frame-src for BuiltinBrowserDrawer iframe without weakening script-src', () => {
  const conf = JSON.parse(read('src-tauri/tauri.conf.json'));
  const csp = conf?.app?.security?.csp || '';
  assert.ok(csp.length > 0, 'CSP must be configured');
  assert.match(csp, /frame-src[^;]*'self'/, 'CSP must explicitly declare frame-src including self');
  assert.match(csp, /frame-src[^;]*https:/, 'CSP frame-src must allow https: preview URLs');
  assert.match(csp, /frame-src[^;]*http:/, 'CSP frame-src must allow http: local dev server URLs');
  assert.match(csp, /script-src\s+'self'/, 'CSP script-src must remain strictly self');
});

test('T-002 / AC-4 / DEC-001: web_server.rs enforces random access_token auth and removes wildcard CORS *', () => {
  const rs = read('src-tauri/src/web_server.rs');

  assert.match(rs, /pub\s+access_token:\s*String/, 'WebServerStatus must expose access_token');
  assert.equal(
    rs.includes('Access-Control-Allow-Origin: *'),
    false,
    'web_server.rs must NOT hardcode wildcard Access-Control-Allow-Origin: *',
  );
  assert.match(rs, /fn\s+extract_request_token\b/, 'web_server.rs must implement extract_request_token');
  assert.match(rs, /fn\s+is_token_authorized\b/, 'web_server.rs must implement is_token_authorized');
  assert.match(rs, /fn\s+resolve_allowed_cors_origin\b/, 'web_server.rs must implement resolve_allowed_cors_origin');
  assert.match(rs, /401/, 'web_server.rs must return 401 Unauthorized when token is missing/invalid');
  assert.match(rs, /X-DevNote-Token/i, 'web_server.rs must support X-DevNote-Token header');
  assert.match(rs, /#\[cfg\(test\)\]/, 'web_server.rs must include Rust unit tests for auth and CORS');
});

test('T-002 / AC-4 / DEC-001: Frontend tauri.ts captures, persists, and attaches Web Access token to invoke, kv, and SSE', () => {
  const ts = read('src/api/tauri.ts');

  assert.match(ts, /accessToken\??\s*:\s*string/, 'WebServerStatus interface must include accessToken');
  assert.match(ts, /devnote\.web\.accessToken/, 'tauri.ts must persist token in localStorage');
  assert.match(ts, /captureWebAccessTokenFromLocation/, 'tauri.ts must capture ?token= from URL');
  assert.match(ts, /X-DevNote-Token/, 'tauri.ts must attach X-DevNote-Token header on web API requests');
  assert.match(ts, /\/api\/events\?token=/, 'tauri.ts SSE EventSource must attach ?token= query parameter');
});

test('T-002 / AC-4 / DEC-001: SettingsModal.vue surfaces accessToken and appends ?token= to copied/opened Web Access URLs', () => {
  const modal = read('src/components/SettingsModal.vue');
  assert.match(modal, /accessToken/, 'SettingsModal.vue must reference webStatus.accessToken');
  assert.match(modal, /\?token=/, 'SettingsModal.vue must build tokenized Web Access URLs with ?token=');
});
