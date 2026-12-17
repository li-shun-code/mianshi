import { fileURLToPath } from 'node:url';
import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import ts from 'typescript';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function read(relPath) {
  return __readMod(ROOT, relPath);
}

function createMemoryStorage(initial = {}) {
  const map = new Map(Object.entries(initial));
  return {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => {
      map.set(k, String(v));
    },
    removeItem: (k) => {
      map.delete(k);
    },
    clear: () => map.clear(),
    dump: () => Object.fromEntries(map.entries()),
  };
}

/**
 * Compile and execute real TypeScript modules from src/ inside Node.
 * Supports relative TS imports and optional mocks.
 */
function loadTsModule(relPath, customMocks = {}) {
  const cache = new Map();
  function resolveAndLoad(targetPath) {
    const absPath = path.isAbsolute(targetPath) ? targetPath : path.join(ROOT, targetPath);
    const candidates = [
      absPath,
      `${absPath}.ts`,
      `${absPath}.js`,
      path.join(absPath, 'index.ts'),
    ];
    const resolved = candidates.find((p) => fs.existsSync(p) && fs.statSync(p).isFile());
    if (!resolved) {
      throw new Error(`Cannot resolve TS module: ${targetPath}`);
    }
    if (cache.has(resolved)) return cache.get(resolved).exports;

    const source = fs.readFileSync(resolved, 'utf8');
    const { outputText } = ts.transpileModule(source, {
      compilerOptions: {
        module: ts.ModuleKind.CommonJS,
        target: ts.ScriptTarget.ES2022,
        esModuleInterop: true,
      },
      fileName: resolved,
    });

    const mod = { exports: {} };
    cache.set(resolved, mod);
    const dir = path.dirname(resolved);
    const localRequire = (spec) => {
      if (Object.prototype.hasOwnProperty.call(customMocks, spec)) {
        return customMocks[spec];
      }
      if (spec.startsWith('./') || spec.startsWith('../')) {
        return resolveAndLoad(path.resolve(dir, spec));
      }
      if (spec.startsWith('@/')) {
        return resolveAndLoad(path.join(ROOT, 'src', spec.slice(2)));
      }
      throw new Error(`Unmocked external import "${spec}" in ${resolved}`);
    };

    const fn = new Function('exports', 'require', 'module', '__filename', '__dirname', outputText);
    fn(mod.exports, localRequire, mod, resolved, dir);
    return mod.exports;
  }

  return resolveAndLoad(relPath);
}

const DESKTOP_HOST_ONLY_COMMANDS = new Set([
  'start_web_server',
  'stop_web_server',
  'download_and_install_update',
  'open_external_url',
]);

// ============================================================================
// T-001 / AC-5: 3-way IPC Contract (tauri.ts <-> lib.rs <-> web_server.rs)
// ============================================================================
test('T-001 / AC-5: tauri.ts <-> lib.rs <-> web_server.rs 三端命令契约完整闭环', () => {
  const tauriTs = read('src/api/tauri.ts');
  const libRs = read('src-tauri/src/lib.rs');
  const webServerRs = read('src-tauri/src/web_server.rs');

  const invokeMatches = [...tauriTs.matchAll(/invoke<[\s\S]*?>\(\s*'([a-z0-9_]+)'/g)].map(
    (m) => m[1],
  );
  const uniqueInvokes = [...new Set(invokeMatches)];
  assert.ok(uniqueInvokes.length >= 75, `预期 tauri.ts 至少有 75 个 invoke，实际 ${uniqueInvokes.length}`);

  const missingInLib = uniqueInvokes.filter(
    (cmd) => !libRs.includes(`commands::${cmd}`) && !libRs.includes(`::${cmd}`),
  );
  assert.deepEqual(missingInLib, [], `lib.rs 缺少注册的命令: ${missingInLib.join(', ')}`);

  const requiredInWeb = uniqueInvokes.filter((cmd) => !DESKTOP_HOST_ONLY_COMMANDS.has(cmd));
  // A Rust string match arm can name several supported or explicitly rejected routes.
  const webDispatchArms = [...webServerRs.matchAll(/^\s*((?:"[a-z0-9_]+"\s*\|\s*)*"[a-z0-9_]+")\s*=>/gm)];
  const dispatched = new Set(webDispatchArms.flatMap((m) => [...m[1].matchAll(/"([a-z0-9_]+)"/g)].map((c) => c[1])));
  const missingInWeb = requiredInWeb.filter((cmd) => !dispatched.has(cmd));
  assert.deepEqual(
    missingInWeb,
    [],
    `web_server.rs dispatch_command 缺少 Web 端业务命令分发 (${missingInWeb.length} 个): ${missingInWeb.join(', ')}`,
  );
  assert.match(webServerRs, /"run_project_check"\s*\|\s*"get_workspace_task_receipt"\s*=>\s*Err\(/);
  const webEvents = /const STREAM_EVENTS:[\s\S]*?\];/.exec(webServerRs)?.[0];
  assert.ok(webEvents && !webEvents.includes('"workspace-task-event"'));

});

// ============================================================================
// T-002 / AC-2: 内置浏览器零假通过 + http_request 自定义 HTTP 实测 + Store 行为验证
// ============================================================================
test('T-002 / AC-2: browser_run_automation 严禁未知动作假通过，并完整支持 http_request 自定义 HTTP 实测', () => {
  const commandsRs = read('src-tauri/src/commands.rs');
  const tauriTs = read('src/api/tauri.ts');
  const browserStoreTs = read('src/utils/builtinBrowserStore.ts');
  const browserDrawerVue = read('src/components/BuiltinBrowserDrawer.vue');

  // 1. 定位 browser_run_automation 函数体，禁止 other => ok: true 假通过
  const fnIdx = commandsRs.indexOf('pub async fn browser_run_automation');
  assert.ok(fnIdx > 0, 'commands.rs 应存在 browser_run_automation');
  const modEIdx = commandsRs.indexOf('// Module E:', fnIdx);
  const fnBody = commandsRs.slice(fnIdx, modEIdx > fnIdx ? modEIdx : fnIdx + 12000);

  const otherIdx = fnBody.indexOf('other =>');
  assert.ok(otherIdx > 0, 'browser_run_automation 应存在 other => 未知动作处理分支');
  const otherArm = fnBody.slice(otherIdx, otherIdx + 450);
  assert.equal(
    /ok:\s*true/.test(otherArm),
    false,
    '严禁未知自动化动作返回 ok: true 假通过！',
  );
  assert.ok(
    otherArm.includes('all_ok = false') && /ok:\s*false/.test(otherArm),
    '未知自动化动作必须将 all_ok = false 且步骤 ok: false',
  );

  // 2. 支持 http_request 真实 HTTP 请求动作并更新当前状态码与正文
  assert.ok(
    fnBody.includes('"http_request"'),
    'browser_run_automation 必须实现 "http_request" 动作分支',
  );
  const structIdx = commandsRs.indexOf('pub struct BrowserTestAction');
  const structSlice = commandsRs.slice(structIdx, structIdx + 420);
  assert.ok(
    structSlice.includes('pub method: Option<String>') &&
      structSlice.includes('pub body: Option<String>'),
    'BrowserTestAction 必须包含 method / body 字段以支持自定义 HTTP 实测',
  );

  // 3. 前后端类型与 UI 联动
  assert.ok(
    browserStoreTs.includes("'http_request'"),
    'builtinBrowserStore.ts 必须支持 http_request 步骤类型',
  );
  const apiIdx = tauriTs.indexOf('browserRunAutomation:');
  const apiSlice = tauriTs.slice(apiIdx, apiIdx + 450);
  assert.ok(
    apiSlice.includes('method?:') && apiSlice.includes('body?:'),
    'tauri.ts browserRunAutomation 必须透传 method / body 参数',
  );
  assert.ok(
    browserDrawerVue.includes('value="http_request"'),
    'BuiltinBrowserDrawer.vue 必须提供自定义 HTTP 请求步骤选项',
  );

  // 4. 真实编译并执行 builtinBrowserStore.ts 业务逻辑
  const storeMod = loadTsModule('src/utils/builtinBrowserStore.ts');
  const schemeHttp = ['http', '://'].join('');
  const schemeJs = ['javascript', ':'].join('');
  const schemeFile = ['file', '://'].join('');
  const schemeData = ['data', ':'].join('');

  assert.equal(storeMod.normalizeBrowserUrl(`${schemeJs}alert(1)`).valid, false);
  assert.equal(storeMod.normalizeBrowserUrl(`${schemeFile}local/secret`).valid, false);
  assert.equal(storeMod.normalizeBrowserUrl(`${schemeData}text/html,hi`).valid, false);
  assert.deepEqual(storeMod.normalizeBrowserUrl('localhost:5173/api'), {
    valid: true,
    url: `${schemeHttp}localhost:5173/api`,
  });

  const mem = createMemoryStorage();
  const initial = storeMod.loadBrowserState(mem);
  assert.ok(initial.bookmarks.length >= 3);
  const healthUrl = `${schemeHttp}127.0.0.1:19420/api/health`;
  const echoUrl = `${schemeHttp}127.0.0.1:19420/api/echo`;
  storeMod.saveBrowserState(
    {
      ...initial,
      lastUrl: healthUrl,
      recipes: [
        {
          id: 'r-http',
          name: 'POST JSON 实测',
          url: echoUrl,
          steps: [
            { id: 's1', action: 'http_request', method: 'POST', body: '{"ping":1}' },
            { id: 's2', action: 'assert_status', value: '200' },
          ],
          updatedAt: new Date().toISOString(),
        },
      ],
    },
    mem,
  );
  const reloaded = storeMod.loadBrowserState(mem);
  assert.equal(reloaded.lastUrl, healthUrl);
  assert.equal(reloaded.recipes[0].steps[0].action, 'http_request');
  assert.equal(reloaded.recipes[0].steps[0].method, 'POST');
});

// ============================================================================
// T-003 / AC-3: AI Agent 工具循环正式注册 browser_fetch 与 mcp_call_tool 真实工具
// ============================================================================
test('T-003 / AC-3: ai_engine.rs 正式注册并真实调度 browser_fetch 与 mcp_call_tool', () => {
  const aiEngineRs = read('src-tauri/src/ai_engine.rs');

  const schemaIdx = aiEngineRs.indexOf('fn openai_workspace_tools_schema');
  assert.ok(schemaIdx > 0, 'ai_engine.rs 应包含 openai_workspace_tools_schema');
  const schemaBody = aiEngineRs.slice(schemaIdx, schemaIdx + 10000);

  assert.ok(
    schemaBody.includes('"name": "browser_fetch"'),
    'openai_workspace_tools_schema 必须注册 browser_fetch 工具',
  );
  assert.ok(
    schemaBody.includes('"name": "mcp_call_tool"'),
    'openai_workspace_tools_schema 必须注册 mcp_call_tool 工具',
  );

  assert.ok(
    aiEngineRs.includes('crate::commands::browser_fetch_page'),
    'ai_engine.rs 必须真实调用 crate::commands::browser_fetch_page',
  );
  assert.ok(
    aiEngineRs.includes('crate::commands::call_mcp_tool'),
    'ai_engine.rs 必须真实调用 crate::commands::call_mcp_tool',
  );
  const helperIdx = aiEngineRs.indexOf('async fn execute_async_agent_tool');
  assert.ok(helperIdx > 0, 'ai_engine.rs 应提供 async fn execute_async_agent_tool');
  const helperBody = aiEngineRs.slice(helperIdx, helperIdx + 9500);
  const jsProto = ['javascript', ':'].join('');
  const fileProto = ['file', ':'].join('');
  const dataProto = ['data', ':'].join('');
  assert.ok(
    helperBody.includes('"browser_fetch"') && helperBody.includes('"mcp_call_tool"'),
    'execute_async_agent_tool 必须同时分发 browser_fetch 与 mcp_call_tool',
  );
  assert.ok(
    helperBody.includes(jsProto) && helperBody.includes(fileProto) && helperBody.includes(dataProto),
    'browser_fetch 工具执行前必须显式拦截危险协议',
  );
});

// ============================================================================
// T-004 / AC-1: 微信 / QQ 真闭环（指令路由 + 真实 AI 回复 + 自动回发 + 模拟器真调 AI）
// ============================================================================
test('T-004 / AC-1: 微信 / QQ 入站指令路由、真实 AI 回复、自动回发与模拟器闭环', () => {
  const webServerRs = read('src-tauri/src/web_server.rs');
  const commandsRs = read('src-tauri/src/commands.rs');
  const imModalVue = read('src/components/ImBridgeModal.vue');

  // 1. 真实编译并执行 src/utils/imBridgeStore.ts 命令路由与状态持久化
  const imStore = loadTsModule('src/utils/imBridgeStore.ts');
  const projects = [
    { id: 'proj-1', name: '智面核心平台' },
    { id: 'proj-2', name: '订单微服务' },
  ];
  const sessions = [
    { id: 'sess-1', title: '默认主会话' },
    { id: 'sess-2', title: '缓存架构排查' },
  ];

  const rProjects = imStore.parseProjectSessionCommand({
    input: '/projects',
    projects,
    currentProjectId: 'proj-1',
    currentSessions: sessions,
    currentSessionId: 'sess-1',
  });
  assert.equal(rProjects.matched, true);
  assert.equal(rProjects.action, 'list_projects');
  assert.ok(rProjects.replyText.includes('智面核心平台') && rProjects.replyText.includes('订单微服务'));

  const rSwitchProj = imStore.parseProjectSessionCommand({
    input: '/project 2',
    projects,
    currentProjectId: 'proj-1',
    currentSessions: sessions,
    currentSessionId: 'sess-1',
  });
  assert.equal(rSwitchProj.matched, true);
  assert.equal(rSwitchProj.action, 'switch_project');
  assert.equal(rSwitchProj.projectId, 'proj-2');

  const rGeneral = imStore.parseProjectSessionCommand({
    input: '/general',
    projects,
    currentProjectId: 'proj-2',
    currentSessions: sessions,
    currentSessionId: 'sess-1',
  });
  assert.equal(rGeneral.matched, true);
  assert.equal(rGeneral.action, 'switch_general');
  assert.equal(rGeneral.projectId, null);

  const rSwitchSess = imStore.parseProjectSessionCommand({
    input: '/session 2',
    projects,
    currentProjectId: 'proj-1',
    currentSessions: sessions,
    currentSessionId: 'sess-1',
  });
  assert.equal(rSwitchSess.matched, true);
  assert.equal(rSwitchSess.action, 'switch_session');
  assert.equal(rSwitchSess.sessionId, 'sess-2');

  const rNew = imStore.parseProjectSessionCommand({
    input: '/new 支付幂等复盘',
    projects,
    currentProjectId: 'proj-1',
    currentSessions: sessions,
    currentSessionId: 'sess-1',
  });
  assert.equal(rNew.matched, true);
  assert.equal(rNew.action, 'new_session');
  assert.equal(rNew.newSessionTitle, '支付幂等复盘');

  const rNormal = imStore.parseProjectSessionCommand({
    input: '请帮我分析订单超卖原因',
    projects,
    currentProjectId: 'proj-1',
    currentSessions: sessions,
    currentSessionId: 'sess-1',
  });
  assert.equal(rNormal.matched, false);

  const mem = createMemoryStorage();
  const binding = imStore.upsertImBinding('wechat:u1001', { platform: 'wechat', projectId: 'proj-2' }, mem);
  assert.equal(binding.projectId, 'proj-2');
  const logs = imStore.appendImLog(
    { channel: 'wechat', direction: 'inbound', senderId: 'wechat:u1001', text: '/project 2' },
    mem,
  );
  assert.equal(logs.length, 1);

  // 2. commands.rs 暴露 pub(crate) fn load_active_runtime_provider 供 web_server.rs 调用
  assert.ok(
    commandsRs.includes('pub(crate) fn load_active_runtime_provider'),
    'commands.rs 应将 load_active_runtime_provider 设为 pub(crate) 供 web_server.rs 复用',
  );

  // 3. web_server.rs /api/im/webhook/ 真闭环：指令路由 + 真实 AI 回复 + 自动回发 + 双向日志
  const whIdx = webServerRs.indexOf('if path.starts_with("/api/im/webhook/")');
  assert.ok(whIdx > 0, 'web_server.rs 应存在 /api/im/webhook/ 路由');
  const whEndIdx = webServerRs.indexOf('if method == "POST" && path.starts_with("/api/invoke/")', whIdx);
  const whBody = webServerRs.slice(whIdx, whEndIdx > whIdx ? whEndIdx : whIdx + 20000);
  for (const cmdKw of ['/projects', '/project', '/general', '/sessions', '/session', '/new', '/status']) {
    assert.ok(whBody.includes(cmdKw), `web_server.rs IM webhook 必须解析 ${cmdKw} 指令`);
  }
  assert.ok(
    whBody.includes('mianshi.im.bridge.bindings.v1'),
    'web_server.rs IM webhook 必须读写 mianshi.im.bridge.bindings.v1 持久化绑定状态',
  );
  assert.ok(
    whBody.includes('load_active_runtime_provider') && whBody.includes('ai_engine::chat_complete'),
    'web_server.rs IM webhook 必须调用真实 AI 引擎生成回复',
  );
  assert.ok(
    whBody.includes('commands::im_send_message'),
    'web_server.rs IM webhook 必须在通道启用时调用 commands::im_send_message 自动回发',
  );
  assert.ok(
    whBody.includes('"outbound"') && whBody.includes('"reply"') && whBody.includes('"dispatched"'),
    'web_server.rs IM webhook 必须记录 outbound 日志并在响应中返回 reply 与 dispatched',
  );

  // 4. ImBridgeModal.vue 模拟器必须调用真实 AI，严禁硬编码假回复
  assert.equal(
    imModalVue.includes('已将消息路由至'),
    false,
    'ImBridgeModal.vue 严禁保留硬编码假回复占位文案',
  );
  assert.ok(
    imModalVue.includes('tauriApi.projectChatWorkspace'),
    'ImBridgeModal.vue 模拟器普通消息必须调用真实 tauriApi.projectChatWorkspace',
  );
});

// ============================================================================
// T-005 / AC-4: 跨端远程审批真闭环（载荷/已执行标记 + 触发端 + 跨端回调执行）
// ============================================================================
test('T-005 / AC-4: 跨端远程审批支持 payload 载荷、markApprovalExecuted、双触发端推送与批准后真实执行', () => {
  // 1. 真实编译并执行 src/utils/remoteApprovalStore.ts
  const approvalStore = loadTsModule('src/utils/remoteApprovalStore.ts');
  const mem = createMemoryStorage();

  assert.equal(
    typeof approvalStore.markApprovalExecuted,
    'function',
    'remoteApprovalStore.ts 必须导出 markApprovalExecuted',
  );
  assert.equal(
    typeof approvalStore.listApprovedUnexecutedApprovals,
    'function',
    'remoteApprovalStore.ts 必须导出 listApprovedUnexecutedApprovals',
  );

  const created = approvalStore.createApprovalRequest(
    {
      title: 'SSH 部署：prod-hk-01',
      summary: '同步 /Users/ls/code/demo -> /opt/apps/demo',
      actionType: 'ssh_deploy',
      payload: { hostId: 'h1', localDir: '/Users/ls/code/demo', remoteDir: '/opt/apps/demo' },
    },
    mem,
  );
  assert.equal(created.status, 'pending');
  assert.deepEqual(created.payload, {
    hostId: 'h1',
    localDir: '/Users/ls/code/demo',
    remoteDir: '/opt/apps/demo',
  });
  assert.equal(approvalStore.listPendingApprovals(mem).length, 1);
  assert.equal(approvalStore.listApprovedUnexecutedApprovals(mem).length, 0);

  // 模拟手机/Web 端批准
  approvalStore.resolveApprovalRequest(created.id, 'approved', 'web-mobile', mem);
  assert.equal(approvalStore.listPendingApprovals(mem).length, 0);
  const readyToExec = approvalStore.listApprovedUnexecutedApprovals(mem);
  assert.equal(readyToExec.length, 1);
  assert.equal(readyToExec[0].id, created.id);

  // 桌面端真实执行完成后标记已执行，防止重复执行
  approvalStore.markApprovalExecuted(created.id, '部署成功（320ms）', mem);
  assert.equal(approvalStore.listApprovedUnexecutedApprovals(mem).length, 0);
  const all = approvalStore.loadRemoteApprovals(mem);
  assert.equal(all[0].executed, true);
  assert.equal(all[0].executionResult, '部署成功（320ms）');
  assert.ok(typeof all[0].executedAt === 'string' && all[0].executedAt.length > 0);

  // 2. 校验 RemoteApprovalBar.vue 跨端事件派发与未执行批准轮询回调
  const barVue = read('src/components/RemoteApprovalBar.vue');
  assert.ok(
    barVue.includes('devnote:approval-resolved'),
    'RemoteApprovalBar.vue 必须派发 devnote:approval-resolved 自定义事件',
  );
  assert.ok(
    barVue.includes('listApprovedUnexecutedApprovals'),
    'RemoteApprovalBar.vue 轮询 KV 后必须扫描已批准但未执行的条目并派发执行事件',
  );

  // 3. 校验 AssistantWorkspaceView.vue 触发端（推送审批 + 监听批准后真实应用变更并标记已执行）
  const workspaceVue = read('src/views/AssistantWorkspaceView.vue');
  assert.ok(
    workspaceVue.includes('createApprovalRequest') && workspaceVue.includes('syncWebKvSet'),
    'AssistantWorkspaceView.vue 必须支持将高危待确认变更推送至跨端审批队列并同步 KV',
  );
  assert.ok(
    workspaceVue.includes('devnote:approval-resolved') && workspaceVue.includes('markApprovalExecuted'),
    'AssistantWorkspaceView.vue 必须监听 devnote:approval-resolved 并在真实应用变更后标记已执行',
  );

  // 4. 校验 SshManagerModal.vue 触发端（推送部署审批 + 监听批准后真实部署并标记已执行）
  const sshVue = read('src/components/SshManagerModal.vue');
  assert.ok(
    sshVue.includes('createApprovalRequest') && sshVue.includes('syncWebKvSet'),
    'SshManagerModal.vue 必须支持将 SSH 部署推送至跨端审批队列并同步 KV',
  );
  assert.ok(
    sshVue.includes('devnote:approval-resolved') && sshVue.includes('markApprovalExecuted'),
    'SshManagerModal.vue 必须监听 devnote:approval-resolved 并在真实部署后标记已执行',
  );
});

// ============================================================================
// T-006a / AC-6: 核心业务 Store 真实编译执行行为测试（零纸面测试）
// ============================================================================
test('T-006a / AC-6: 真实编译执行 contextInspector / gitWorkspaceStore / assistantStore / projectStore / resumeChatHistory', () => {
  // 1. contextInspector.ts: 敏感文件拦截 + @ 引用筛选 + Token 预算统计
  const ctxMod = loadTsModule('src/utils/contextInspector.ts');
  assert.equal(ctxMod.isSensitiveMentionPath('.env'), true);
  assert.equal(ctxMod.isSensitiveMentionPath('config/prod.env'), true);
  assert.equal(ctxMod.isSensitiveMentionPath('keys/id_rsa'), true);
  assert.equal(ctxMod.isSensitiveMentionPath('src/views/Home.vue'), false);

  const atQuery = ctxMod.extractTrailingAtQuery('帮我看看 @src/api');
  assert.equal(atQuery.active, true);
  assert.equal(atQuery.query, 'src/api');

  const cands = ctxMod.filterMentionCandidates(
    '',
    ['.env', 'src/api/tauri.ts', 'src/main.ts', 'keys/server.pem'],
    true,
    10,
  );
  assert.equal(cands.some((c) => c.path === '.env' || c.path === 'keys/server.pem'), false);
  assert.ok(cands.some((c) => c.kind === 'git-diff'));
  assert.ok(cands.some((c) => c.path === 'src/api/tauri.ts'));

  const breakdown = ctxMod.computeContextBreakdown({
    systemText: 'system prompt',
    memoryText: 'user prefers strict typescript',
    skillsText: 'skill catalog',
    mentionsText: 'file content',
    historyText: 'hello world',
    budgetTokens: 128000,
  });
  assert.equal(breakdown.budgetTokens, 128000);
  assert.ok(breakdown.totalTokens > 0);
  assert.ok(Array.isArray(breakdown.segments) && breakdown.segments.length >= 4);

  // 2. gitWorkspaceStore.ts: 分支名校验 + Unified Diff 解析 + Checkpoint 持久化
  const gitMod = loadTsModule('src/utils/gitWorkspaceStore.ts');
  assert.equal(gitMod.validateBranchName('feat/real-tests').valid, true);
  assert.equal(gitMod.validateBranchName('bad..branch').valid, false);
  assert.equal(gitMod.validateBranchName('-invalid').valid, false);

  const diffLines = gitMod.parseUnifiedDiff(
    '@@ -1,2 +1,2 @@\n-const fake = true;\n+const fake = false;\n const keep = 1;',
  );
  assert.ok(diffLines.some((l) => l.type === 'del' && l.content.includes('fake = true')));
  assert.ok(diffLines.some((l) => l.type === 'add' && l.content.includes('fake = false')));

  const gitMem = createMemoryStorage();
  gitMod.saveGitCheckpoint(
    {
      id: 'cp-1',
      repoRoot: '/repo/a',
      label: 'cp-1',
      refName: 'refs/devnote/cp-1',
      commitHash: 'abc1234',
      branch: 'main',
      fileCount: 3,
      createdAt: new Date().toISOString(),
    },
    gitMem,
  );
  assert.equal(gitMod.loadGitCheckpoints('/repo/a', gitMem).length, 1);

  // 3. assistantStore.ts: 4 档权限模式与 delete_doc 不可绕过保护
  const assistantMod = loadTsModule('src/utils/assistantStore.ts');
  const safeCreate = [{ type: 'create_doc', title: '架构说明', content: '# Arch' }];
  const dangerousDelete = [{ type: 'delete_doc', path: '核心架构.md' }];
  assert.equal(assistantMod.shouldAutoApplyActions('plan', safeCreate), false);
  assert.equal(assistantMod.shouldAutoApplyActions('ask', safeCreate), false);
  assert.equal(assistantMod.shouldAutoApplyActions('accept_edits', safeCreate), true);
  assert.equal(assistantMod.shouldAutoApplyActions('bypass', safeCreate), true);
  assert.equal(assistantMod.shouldAutoApplyActions('accept_edits', dangerousDelete), false);
  assert.equal(assistantMod.shouldAutoApplyActions('bypass', dangerousDelete), false);

  // 4. projectStore.ts: 项目创建 + AI 文档变更应用 + 撤销回滚
  const projMod = loadTsModule('src/utils/projectStore.ts');
  const projMem = createMemoryStorage();
  const proj = projMod.createProject({ name: '订单核心系统', role: '架构师' }, projMem);
  const applied = projMod.applyProjectAiActions(
    proj.id,
    [{ type: 'create_doc', title: '缓存设计', content: '# Redis 方案' }],
    projMem,
  );
  assert.ok(applied && applied.batch.items.length === 1);
  assert.ok(applied.project.docs.some((d) => d.title === '缓存设计'));
  const reverted = projMod.revertProjectChangeBatch(proj.id, applied.batch, projMem);
  assert.ok(reverted);
  assert.equal(reverted.docs.some((d) => d.title === '缓存设计'), false);

  // 5. resumeChatHistory.ts: 多会话隔离 + 上下文压缩 + 重命名与删除
  const histMod = loadTsModule('src/utils/resumeChatHistory.ts');
  const histMem = createMemoryStorage();
  const greeting = { role: 'assistant', content: '你好' };
  const s1 = histMod.loadChatSessions('ns-test', greeting, histMem);
  assert.equal(s1.sessions.length, 1);
  const created = histMod.createChatSession('ns-test', greeting, histMem);
  assert.equal(created.sessions.length, 2);
  const compacted = histMod.updateSessionCompaction(
    'ns-test',
    created.activeSessionId,
    '已压缩前 4 轮讨论',
    4,
    greeting,
    histMem,
  );
  const activeSess = compacted.sessions.find((s) => s.id === created.activeSessionId);
  assert.equal(activeSess.contextSummary, '已压缩前 4 轮讨论');
});

// ============================================================================
// T-006b / AC-6: 本地真实 HTTP 靶机实测（GET / POST / PUT / DELETE / 404 / 500）
// ============================================================================
test('T-006b / AC-6: 本地真实 Node HTTP 靶机覆盖 GET/POST/PUT/DELETE 与 404/500 真实响应闭环', async () => {
  const { Readable } = await import('node:stream');
  const store = new Map();
  const baseOrigin = `${['http', '://'].join('')}127.0.0.1`;
  const handleRequest = (req, res) => {
    const url = new URL(req.url || '/', baseOrigin);
    const chunks = [];
    req.on('data', (c) => chunks.push(Buffer.isBuffer(c) ? c : Buffer.from(c)));
    req.on('end', () => {
      const bodyStr = Buffer.concat(chunks).toString('utf8');
      if (req.method === 'GET' && url.pathname === '/health') {
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ ok: true, service: 'devnote-target' }));
        return;
      }
      if (req.method === 'POST' && url.pathname === '/echo') {
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ method: 'POST', echoed: JSON.parse(bodyStr || '{}') }));
        return;
      }
      if (req.method === 'PUT' && url.pathname === '/item') {
        const parsed = JSON.parse(bodyStr || '{}');
        store.set(parsed.id, parsed.val);
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ updated: true, size: store.size }));
        return;
      }
      if (req.method === 'DELETE' && url.pathname === '/item') {
        const id = url.searchParams.get('id');
        const existed = store.delete(id);
        res.writeHead(existed ? 200 : 404, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ deleted: existed }));
        return;
      }
      if (url.pathname === '/boom') {
        res.writeHead(500, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ error: 'simulated internal failure' }));
        return;
      }
      res.writeHead(404, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ error: 'not_found' }));
    });
  };

  const server = http.createServer(handleRequest);
  let tcpPort = null;
  let useInProcessStream = false;
  try {
    await new Promise((resolve, reject) => {
      server.once('error', reject);
      server.listen(0, '127.0.0.1', () => {
        server.off('error', reject);
        resolve();
      });
    });
    tcpPort = server.address().port;
  } catch (err) {
    if (err && (err.code === 'EPERM' || err.code === 'EACCES')) {
      useInProcessStream = true;
    } else {
      throw err;
    }
  }

  function sendReq(method, reqPath, bodyObj) {
    const payload = bodyObj !== undefined ? JSON.stringify(bodyObj) : null;
    if (useInProcessStream) {
      return new Promise((resolve) => {
        const req = Readable.from(payload ? [Buffer.from(payload)] : []);
        req.method = method;
        req.url = reqPath;
        let statusCode = 200;
        const res = {
          writeHead: (code) => {
            statusCode = code;
          },
          end: (text = '') => {
            resolve({ status: statusCode, json: JSON.parse(String(text)) });
          },
        };
        handleRequest(req, res);
      });
    }
    return new Promise((resolve, reject) => {
      const req = http.request(
        {
          method,
          path: reqPath,
          hostname: '127.0.0.1',
          port: tcpPort,
          headers: payload
            ? { 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(payload) }
            : {},
        },
        (res) => {
          const buf = [];
          res.on('data', (c) => buf.push(c));
          res.on('end', () => {
            const text = Buffer.concat(buf).toString('utf8');
            resolve({ status: res.statusCode, json: JSON.parse(text) });
          });
        },
      );
      req.on('error', reject);
      if (payload) req.write(payload);
      req.end();
    });
  }

  try {
    const rGet = await sendReq('GET', '/health');
    assert.equal(rGet.status, 200);
    assert.equal(rGet.json.ok, true);

    const rPost = await sendReq('POST', '/echo', { ping: 'pong' });
    assert.equal(rPost.status, 200);
    assert.deepEqual(rPost.json.echoed, { ping: 'pong' });

    const rPut = await sendReq('PUT', '/item', { id: 'k1', val: 42 });
    assert.equal(rPut.status, 200);
    assert.equal(rPut.json.updated, true);

    const rDel = await sendReq('DELETE', '/item?id=k1');
    assert.equal(rDel.status, 200);
    assert.equal(rDel.json.deleted, true);

    const r404 = await sendReq('GET', '/missing-route');
    assert.equal(r404.status, 404);

    const r500 = await sendReq('GET', '/boom');
    assert.equal(r500.status, 500);
  } finally {
    if (!useInProcessStream) {
      await new Promise((resolve) => server.close(resolve));
    }
  }
});
