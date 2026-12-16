import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import ts from 'typescript';

const ROOT = process.cwd();

function loadTsModule(relPath) {
  const abs = path.join(ROOT, relPath);
  const src = fs.readFileSync(abs, 'utf8');
  const transpiled = ts.transpileModule(src, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
      esModuleInterop: true,
    },
  }).outputText;

  const mod = { exports: {} };
  const localRequire = (spec) => {
    if (spec.startsWith('./') || spec.startsWith('../')) {
      const resolved = path.resolve(path.dirname(abs), spec);
      const candidates = [resolved, `${resolved}.ts`, path.join(resolved, 'index.ts')];
      for (const c of candidates) {
        if (fs.existsSync(c) && fs.statSync(c).isFile()) {
          return loadTsModule(path.relative(ROOT, c));
        }
      }
    }
    return {};
  };
  const fn = new Function('require', 'module', 'exports', transpiled);
  fn(localRequire, mod, mod.exports);
  return mod.exports;
}

function createMemoryStorage() {
  const map = new Map();
  return {
    getItem(k) {
      return map.has(k) ? map.get(k) : null;
    },
    setItem(k, v) {
      map.set(k, String(v));
    },
  };
}

test('Module A: gitWorkspaceStore validates branch names, parses unified diff, and persists checkpoints', () => {
  const mod = loadTsModule('src/utils/gitWorkspaceStore.ts');
  assert.equal(mod.validateBranchName('feat/git-diff').valid, true);
  assert.equal(mod.validateBranchName('bad..branch').valid, false);
  assert.equal(mod.validateBranchName('-leading-dash').valid, false);

  const lines = mod.parseUnifiedDiff(
    'diff --git a/a.ts b/a.ts\n@@ -1,2 +1,2 @@\n-const a = 1;\n+const a = 2;\n const b = 3;',
  );
  assert.equal(lines.some((l) => l.type === 'del' && l.content.includes('const a = 1')), true);
  assert.equal(lines.some((l) => l.type === 'add' && l.content.includes('const a = 2')), true);
  assert.equal(lines.some((l) => l.type === 'hunk'), true);

  const storage = createMemoryStorage();
  mod.saveGitCheckpoint(
    {
      id: 'cp-1',
      label: '重构前快照',
      refName: 'refs/devnote/checkpoints/cp-1',
      commitHash: 'abc1234567',
      branch: 'main',
      fileCount: 3,
      createdAt: new Date().toISOString(),
      repoRoot: '/tmp/repo',
    },
    storage,
  );
  assert.equal(mod.loadGitCheckpoints('/tmp/repo', storage).length, 1);
  mod.deleteGitCheckpoint('cp-1', '/tmp/repo', storage);
  assert.equal(mod.loadGitCheckpoints('/tmp/repo', storage).length, 0);
});

test('Module A: contextInspector blocks sensitive files, extracts @ mentions, and computes token breakdown', () => {
  const mod = loadTsModule('src/utils/contextInspector.ts');
  assert.equal(mod.isSensitiveMentionPath('.env.production'), true);
  assert.equal(mod.isSensitiveMentionPath('certs/server.pem'), true);
  assert.equal(mod.isSensitiveMentionPath('src/App.vue'), false);

  const at = mod.extractTrailingAtQuery('请帮我审查 @src/App');
  assert.equal(at.active, true);
  assert.equal(at.query, 'src/App');

  const cands = mod.filterMentionCandidates('app', ['src/App.vue', '.env', 'id_rsa', 'src/main.ts'], true, 10);
  assert.equal(cands.some((c) => c.path === 'src/App.vue'), true);
  assert.equal(cands.some((c) => c.path === '.env'), false);

  const breakdown = mod.computeContextBreakdown({
    systemText: 'System prompt',
    memoryText: 'User prefers TypeScript',
    skillsText: 'Skill catalog',
    mentionsText: 'File content',
    historyText: 'Hello world',
  });
  assert.equal(breakdown.totalTokens > 0, true);
  assert.equal(breakdown.segments.length, 5);
});

test('Module B & C: mcpStore probe persistence, skill self-learning draft, and remote approval queue', () => {
  const mcp = loadTsModule('src/utils/mcpStore.ts');
  const storage = createMemoryStorage();
  const list = mcp.upsertMcpServer(
    { name: 'Local FS MCP', transport: 'stdio', command: 'npx', args: ['-y', 'fs-mcp'] },
    storage,
  );
  const updated = mcp.saveMcpProbeResult(
    list[0].id,
    {
      ok: true,
      tools: [{ name: 'read_file', description: 'Read a file' }],
      checkedAt: new Date().toISOString(),
    },
    storage,
  );
  assert.equal(updated[0].discoveredTools.length, 1);
  assert.equal(mcp.buildMcpCatalogPrompt(updated).includes('read_file'), true);

  const skill = loadTsModule('src/utils/skillStore.ts');
  const draft = skill.extractSkillDraftFromTurn('如何排查 Rust 死锁', '1. 使用 tokio-console\n2. 检查 await 持锁');
  assert.equal(draft.name.length > 0, true);
  assert.equal(draft.instructions.includes('tokio-console'), true);

  const approval = loadTsModule('src/utils/remoteApprovalStore.ts');
  const req = approval.createApprovalRequest(
    { title: '执行 SSH 部署', summary: '部署到 prod-01', sourceDevice: 'desktop' },
    storage,
  );
  assert.equal(approval.listPendingApprovals(storage).length, 1);
  approval.resolveApprovalRequest(req.id, 'approved', 'web-mobile', storage);
  assert.equal(approval.listPendingApprovals(storage).length, 0);
});

test('Module D: builtinBrowserStore normalizes URLs and blocks unsafe schemes', () => {
  const mod = loadTsModule('src/utils/builtinBrowserStore.ts');
  const local = mod.normalizeBrowserUrl('localhost:5173');
  assert.equal(local.valid, true);
  assert.equal(local.url.startsWith('http://localhost:5173'), true);

  const badJs = mod.normalizeBrowserUrl('javascript:alert(1)');
  assert.equal(badJs.valid, false);

  const badFile = mod.normalizeBrowserUrl('file:///etc/passwd');
  assert.equal(badFile.valid, false);
});

test('Module E: imBridgeStore parses project and session switching commands', () => {
  const mod = loadTsModule('src/utils/imBridgeStore.ts');
  const projects = [
    { id: 'p-1', name: 'DevNote Studio', projectDir: '/Users/ls/code/mianshi' },
    { id: 'p-2', name: '算控智擎', projectDir: '/Users/ls/code/sk' },
  ];
  const sessions = [
    { id: 's-1', title: '架构讨论' },
    { id: 's-2', title: 'Bug 排查' },
  ];

  const listProj = mod.parseProjectSessionCommand({
    input: '/projects',
    projects,
    currentProjectId: 'p-1',
    currentSessions: sessions,
    currentSessionId: 's-1',
  });
  assert.equal(listProj.matched, true);
  assert.equal(listProj.action, 'list_projects');
  assert.equal(listProj.replyText.includes('DevNote Studio'), true);

  const swProj = mod.parseProjectSessionCommand({
    input: '/project 2',
    projects,
    currentProjectId: 'p-1',
    currentSessions: sessions,
    currentSessionId: 's-1',
  });
  assert.equal(swProj.action, 'switch_project');
  assert.equal(swProj.projectId, 'p-2');

  const swSess = mod.parseProjectSessionCommand({
    input: '/session 2',
    projects,
    currentProjectId: 'p-1',
    currentSessions: sessions,
    currentSessionId: 's-1',
  });
  assert.equal(swSess.action, 'switch_session');
  assert.equal(swSess.sessionId, 's-2');

  const newSess = mod.parseProjectSessionCommand({
    input: '/new 接口压测',
    projects,
    currentProjectId: 'p-1',
    currentSessions: sessions,
    currentSessionId: 's-1',
  });
  assert.equal(newSess.action, 'new_session');
  assert.equal(newSess.newSessionTitle, '接口压测');

  const gen = mod.parseProjectSessionCommand({
    input: '/general',
    projects,
    currentProjectId: 'p-1',
    currentSessions: sessions,
    currentSessionId: 's-1',
  });
  assert.equal(gen.action, 'switch_general');
  assert.equal(gen.projectId, null);
});

test('Backend & Constitution Contract: all 20 Rust commands, webhook route, and zero forbidden UI tokens', () => {
  const commandsRs = fs.readFileSync(path.join(ROOT, 'src-tauri/src/commands.rs'), 'utf8');
  const libRs = fs.readFileSync(path.join(ROOT, 'src-tauri/src/lib.rs'), 'utf8');
  const webRs = fs.readFileSync(path.join(ROOT, 'src-tauri/src/web_server.rs'), 'utf8');
  const tauriTs = fs.readFileSync(path.join(ROOT, 'src/api/tauri.ts'), 'utf8');

  const expectedRustCommands = [
    'git_workspace_status',
    'git_file_diff',
    'git_create_checkpoint',
    'git_restore_checkpoint',
    'git_list_worktrees',
    'git_create_worktree',
    'git_remove_worktree',
    'git_commit_all',
    'git_discard_file',
    'list_workspace_files_for_mention',
    'read_workspace_file_for_mention',
    'probe_mcp_server',
    'call_mcp_tool',
    'list_ssh_dir',
    'read_ssh_file',
    'upload_file_via_ssh',
    'browser_fetch_page',
    'browser_run_automation',
    'im_send_message',
    'im_test_connection',
  ];

  for (const cmd of expectedRustCommands) {
    assert.equal(
      commandsRs.includes(`pub async fn ${cmd}`) || commandsRs.includes(`pub fn ${cmd}`),
      true,
      `commands.rs missing ${cmd}`,
    );
    assert.equal(libRs.includes(`commands::${cmd}`), true, `lib.rs missing ${cmd}`);
    assert.equal(webRs.includes(`"${cmd}"`), true, `web_server.rs missing ${cmd}`);
    assert.equal(tauriTs.includes(`'${cmd}'`), true, `tauri.ts missing ${cmd}`);
  }
  assert.equal(webRs.includes('/api/im/webhook/'), true, 'web_server.rs missing IM inbound webhook route');

  // Constitution check: zero purple, zero text-blue-700, zero window.alert/confirm/prompt
  const uiFiles = [
    'src/components/GitWorkspaceDrawer.vue',
    'src/components/RemoteApprovalBar.vue',
    'src/components/BuiltinBrowserDrawer.vue',
    'src/components/ImBridgeModal.vue',
    'src/components/MemorySkillsModal.vue',
    'src/components/SshManagerModal.vue',
    'src/views/AssistantWorkspaceView.vue',
    'src/App.vue',
  ];
  for (const rel of uiFiles) {
    const content = fs.readFileSync(path.join(ROOT, rel), 'utf8');
    assert.equal(/\b(indigo|purple|violet)-/.test(content), false, `Forbidden purple class in ${rel}`);
    assert.equal(content.includes('text-blue-700'), false, `Forbidden text-blue-700 in ${rel}`);
    assert.equal(/\bwindow\.(alert|confirm|prompt)\s*\(/.test(content), false, `Forbidden native popup in ${rel}`);
  }
});
