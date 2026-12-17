import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import ts from 'typescript';

const root = process.cwd();

function loadTsModule(relPath) {
  const fullPath = path.join(root, relPath);
  const src = fs.readFileSync(fullPath, 'utf8');
  const transpiled = ts.transpileModule(src, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
    },
  });
  const mod = { exports: {} };
  const fn = new Function('exports', 'require', 'module', transpiled.outputText);
  fn(mod.exports, () => {
    throw new Error('unexpected require');
  }, mod);
  return mod.exports;
}

test('AC-3: sshStore keeps passwords strictly in memory and NEVER persists password to localStorage', () => {
  const sshStore = loadTsModule('src/utils/sshStore.ts');
  const backing = new Map();
  const fakeStorage = {
    getItem: (k) => (backing.has(k) ? backing.get(k) : null),
    setItem: (k, v) => backing.set(k, String(v)),
    removeItem: (k) => backing.delete(k),
  };

  const secretPw = 'TopSecret_SSH_Password_#2026!';
  const hosts = sshStore.upsertSshHost(
    {
      name: 'prod-pw-node',
      host: '10.0.0.99',
      port: 2222,
      username: 'deploy',
      authType: 'password',
      defaultRemoteDir: '/opt/app',
      source: 'manual',
      password: secretPw,
    },
    fakeStorage,
  );

  assert.equal(hosts.length, 1);
  assert.equal(hosts[0].authType, 'password');

  const persistedRaw = fakeStorage.getItem('mianshi.ssh.hosts.v1') || '';
  assert.equal(persistedRaw.includes(secretPw), false, 'Password MUST NOT appear in localStorage');
  assert.equal(persistedRaw.includes('"password":'), false, 'password key MUST be stripped');

  sshStore.setSessionSshPassword(hosts[0].id, secretPw);
  assert.equal(sshStore.getSessionSshPassword(hosts[0].id), secretPw);
  sshStore.clearSessionSshPassword(hosts[0].id);
  assert.equal(sshStore.getSessionSshPassword(hosts[0].id), undefined);
});

test('AC-3: SSH UI and Rust backend wire optional password auth and true POSIX PTY terminal', () => {
  const formSrc = fs.readFileSync(path.join(root, 'src/components/ssh/SshHostFormDialog.vue'), 'utf8');
  assert.match(formSrc, /value="password"/);
  assert.match(formSrc, /v-model="hostForm\.password"/);
  assert.match(formSrc, /type="password"/);

  const modalSrc = fs.readFileSync(path.join(root, 'src/components/SshManagerModal.vue'), 'utf8');
  assert.match(modalSrc, /sshPtyOpen/);
  assert.match(modalSrc, /sshPtyWrite/);
  assert.match(modalSrc, /sshPtyResize/);
  assert.match(modalSrc, /sshPtyClose/);
  assert.match(modalSrc, /ssh-pty-output/);
  assert.match(modalSrc, /真 PTY 交互终端/);

  const ptyRust = fs.readFileSync(path.join(root, 'src-tauri/src/ai_core/pty_ssh.rs'), 'utf8');
  assert.match(ptyRust, /SSH_ASKPASS_REQUIRE/);
  assert.match(ptyRust, /libc::openpty/);
  assert.match(ptyRust, /TIOCSWINSZ/);
  assert.match(ptyRust, /kill_on_drop\(true\)/);
});
