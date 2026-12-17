import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('Bugfix 1: Study mode allows binding and reading local project directories without forcing Work mode', () => {
  const view = read('src/views/AssistantWorkspaceView.vue');

  // 1. Composer "+" menu must allow picking a project directory in study mode (not restricted to activeMode === 'work')
  assert.doesNotMatch(
    view,
    /v-if="isTauriRuntime\(\)\s*&&\s*activeMode === 'work'"[^>]*@click="closeComposerTools\(\);\s*bindLocalProjectDir\(\)"/,
    '选择项目目录按钮不应仅限 work 模式显示，学习模式必须也能挂载项目目录',
  );

  // 2. bindLocalProjectDir must NOT forcibly switch study/chat mode into work mode
  const bindFnMatch = view.match(/async function bindLocalProjectDir\(\)\s*\{[\s\S]*?\n\}/);
  assert.ok(bindFnMatch, 'bindLocalProjectDir 函数必须存在');
  assert.doesNotMatch(
    bindFnMatch[0],
    /selectMode\(['"]work['"]\)/,
    'bindLocalProjectDir 不应强行把学习模式切回工作模式',
  );

  // 3. Study companion bar must display bound repo status or a direct directory picker trigger
  const studyBarIdx = view.indexOf('study-companion-bar');
  assert.ok(studyBarIdx > 0, 'study-companion-bar 必须存在');
  const studyBarSlice = view.slice(studyBarIdx, studyBarIdx + 3500);
  assert.match(
    studyBarSlice,
    /bindLocalProjectDir/,
    '学习模式伴学栏必须提供直接挂载/切换本地项目目录的入口',
  );
});

test('Bugfix 2: Full-Auto (bypass) permission mode is exposed, persisted, and auto-approves non-hardline commands', () => {
  const view = read('src/views/AssistantWorkspaceView.vue');
  const store = read('src/utils/assistantStore.ts');
  const approval = read('src-tauri/src/ai_core/approval.rs');
  const approvalCard = read('src/components/ToolApprovalCard.vue');
  const tauriApi = read('src/api/tauri.ts');

  // 1. Frontend must expose bypass in visiblePermissions (not filter out p.id !== 'bypass')
  assert.doesNotMatch(
    view,
    /p\.id\s*!==\s*['"]bypass['"]/,
    'visiblePermissions 不应隐藏 bypass（完全自主）权限档位',
  );

  // 2. Frontend must persist selected permission mode without downgrading accept_edits/bypass back to ask
  assert.doesNotMatch(
    view,
    /savePermissionMode\(mode === 'plan' \? 'plan' : 'ask'\)/,
    'selectPermission 不应把 accept_edits/bypass 强行降级为 ask 持久化',
  );
  assert.doesNotMatch(
    view,
    /loadPermissionMode\(\) === 'plan' \? 'plan' : 'ask'/,
    '初始化/切换会话不应把已保存的 accept_edits/bypass 权限强行重置为 ask',
  );

  // 3. Store metadata for bypass must reflect real Full Auto semantics (not "不自动运行命令")
  const bypassMetaIdx = store.indexOf("id: 'bypass'");
  assert.ok(bypassMetaIdx > 0, 'PERMISSION_MODES 必须包含 bypass');
  const bypassSlice = store.slice(bypassMetaIdx, bypassMetaIdx + 300);
  assert.doesNotMatch(
    bypassSlice,
    /不自动运行命令/,
    'bypass 权限说明不应写为"不自动运行命令"',
  );

  // 4. Backend approval.rs must support AllowSession, permissions.allow, smart command classification, and bypass AutoApprove
  assert.match(approval, /AllowSession/, 'approval.rs 必须支持 AllowSession 会话级授权');
  assert.match(approval, /classify_command_risk/, 'approval.rs 必须实现 Hermes 风格命令风险分级');
  assert.match(approval, /Some\(true\)[\s\S]*explicitly_allowed[\s\S]*ApprovalPolicyResult::AutoApprove/, 'permissions.allow 规则必须真正生效');
  assert.match(approval, /"bypass"\s*=>\s*ApprovalPolicyResult::AutoApprove/, 'bypass 模式下非红线/非deny命令必须自动放行');

  // 5. Frontend approval card & API must support allow_session
  assert.match(tauriApi, /'allow_session'/, 'tauri.ts ToolApprovalDecision 必须包含 allow_session');
  assert.match(approvalCard, /tool-approval-allow-session/, 'ToolApprovalCard 必须提供本会话允许按钮');
});

test('Bugfix 3: Read-only web_search is not blocked by write-permission guard in study/plan modes', () => {
  const engine = read('src-tauri/src/ai_engine.rs');
  assert.doesNotMatch(
    engine,
    /if matches!\(fn_name,\s*"web_search"\s*\|/,
    '只读 web_search 不应被写权限审批守卫拦截（否则学习/规划模式无法联网检索）',
  );
});

test('Bugfix 4: Hermes rule chain (.hermes.md/HERMES.md), CLI write routing in smart/bypass, and subagent session allowlist inheritance', () => {
  const rules = read('src-tauri/src/ai_core/project_rules.rs');
  assert.match(rules, /"\.hermes\.md"/, 'project_rules.rs 必须支持 .hermes.md 项目规则文件');
  assert.match(rules, /"HERMES\.md"/, 'project_rules.rs 必须支持 HERMES.md 项目规则文件');

  const chat = read('src-tauri/src/commands/workspace_chat.rs');
  assert.match(chat, /cli_write_allowed/, 'workspace_chat.rs 必须允许 claude_code/codex 在 accept_edits/bypass 下获得写权限');

  const engine = read('src-tauri/src/ai_engine.rs');
  assert.match(engine, /parent_approval_state:\s*Option<ToolApprovalState>/, '可写子代理必须继承父会话 ToolApprovalState');
  assert.match(engine, /parent_approval_session_scope:\s*Option<String>/, '可写子代理必须继承父会话 approval_session_scope');
});
