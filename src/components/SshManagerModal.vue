<script setup lang="ts">
import SshHostFormDialog from './ssh/SshHostFormDialog.vue';
import SshTerminalPane from './ssh/SshTerminalPane.vue';
import SshFileBrowserPane from './ssh/SshFileBrowserPane.vue';
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  Check,
  Connection,
  CopyDocument,
  Delete,
  Edit,
  FolderOpened,
  Plus,
  Refresh,
  Upload,
} from '@element-plus/icons-vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { tauriApi } from '../api/tauri';

interface SshRemoteEntry {
  name: string;
  isDir: boolean;
  size: string;
  permissions: string;
  modified: string;
}
import {
  DEFAULT_DEPLOY_EXCLUDES,
  appendDeployHistory,
  buildSshDeployCommandPreview,
  deleteSshHost,
  setSessionSshPassword,
  getSessionSshPassword,
  clearSessionSshPassword,
  loadDeployHistory,
  loadSshHosts,
  markSshHostTestResult,
  mergeScannedSshHosts,
  parseInteractiveSshOutput,
  parseSshQuickString,
  upsertSshHost,
  wrapInteractiveSshCommand,
  type SshAuthType,
  type SshDeployHistoryRecord,
  type SshHostRecord,
  type SshTerminalEntry,
} from '../utils/sshStore';
import { emitPetTaskEvent } from '../utils/petStore';
import {
  REMOTE_APPROVALS_STORAGE_KEY,
  createApprovalRequest,
  loadRemoteApprovals,
  markApprovalExecuted,
  type RemoteApprovalItem,
} from '../utils/remoteApprovalStore';

type SshTabKey = 'hosts' | 'exec' | 'deploy' | 'files';

const props = withDefaults(
  defineProps<{
    modelValue: boolean;
    initialTab?: SshTabKey;
    activeProjectDir?: string;
    activeProjectName?: string;
  }>(),
  {
    initialTab: 'hosts',
    activeProjectDir: '',
    activeProjectName: '',
  },
);

const emit = defineEmits<{
  (e: 'update:modelValue', v: boolean): void;
  (e: 'updated'): void;
}>();

const visible = computed({
  get: () => props.modelValue,
  set: (v: boolean) => emit('update:modelValue', v),
});

const activeTab = ref<SshTabKey>('hosts');
const hosts = ref<SshHostRecord[]>([]);
const deployHistory = ref<SshDeployHistoryRecord[]>([]);

// ---- Scan & Host Test State ----
const scanningConfig = ref(false);
const testingHostId = ref<string | null>(null);

// ---- Host CRUD Dialog ----
const hostEditorVisible = ref(false);
const quickParseInput = ref('');
const hostForm = reactive<{
  id?: string;
  name: string;
  host: string;
  port: number;
  username: string;
  authType: SshAuthType;
  identityFile: string;
  password: string;
  defaultRemoteDir: string;
  postDeployCmd: string;
  excludeText: string;
  tagsText: string;
}>({
  name: '',
  host: '',
  port: 22,
  username: 'root',
  authType: 'key',
  identityFile: '~/.ssh/id_ed25519',
  password: '',
  defaultRemoteDir: '/opt/apps',
  postDeployCmd: '',
  excludeText: DEFAULT_DEPLOY_EXCLUDES.join(', '),
  tagsText: 'prod',
});

// ---- Deploy Tab State ----
const selectedDeployHostId = ref('');
const deployLocalDir = ref('');
const deployRemoteDir = ref('');
const deployPostCmd = ref('');
const deployExcludesText = ref(DEFAULT_DEPLOY_EXCLUDES.join(', '));
const deploying = ref(false);
const deployOutput = ref('');
const deploySteps = ref<string[]>([]);

// ---- Interactive SSH Terminal Tab State ----
const selectedExecHostId = ref('');
const remoteCommand = ref('');

// ---- True POSIX PTY Interactive Terminal State ----
const terminalMode = ref<'command' | 'pty'>('command');
const ptySessionId = ref<string | null>(null);
const ptyOutput = ref('');
const ptyInput = ref('');
const ptyOpening = ref(false);
const ptyCols = ref(100);
const ptyRows = ref(28);
const ptyScrollRef = ref<HTMLElement | null>(null);
let unlistenPtyOutput: UnlistenFn | null = null;

function stripAnsiForDisplay(raw: string): string {
  return raw.replace(/\[[0-9;?]*[a-zA-Z]/g, '').replace(/\][^]*/g, '');
}

async function openPtySession() {
  const host = selectedExecHost.value;
  if (!host) {
    ElMessage.warning('请先选择一个 SSH 主机');
    return;
  }
  await closePtySession();
  ptyOpening.value = true;
  ptyOutput.value = `正在建立 ${host.username}@${host.host}:${host.port} 的真 PTY 交互会话…
`;
  try {
    if (!unlistenPtyOutput) {
      try {
        unlistenPtyOutput = await listen<{
          sessionId: string;
          data: string;
          closed: boolean;
          exitCode?: number | null;
        }>('ssh-pty-output', (ev) => {
          const payload = ev.payload;
          if (!payload || payload.sessionId !== ptySessionId.value) return;
          if (payload.data) {
            ptyOutput.value += stripAnsiForDisplay(payload.data);
            if (ptyOutput.value.length > 120000) {
              ptyOutput.value = ptyOutput.value.slice(-100000);
            }
            nextTick(() => {
              if (ptyScrollRef.value) {
                ptyScrollRef.value.scrollTop = ptyScrollRef.value.scrollHeight;
              }
            });
          }
          if (payload.closed) {
            ptyOutput.value += `
[PTY 会话已关闭${payload.exitCode != null ? `，退出码 ${payload.exitCode}` : ''}]
`;
            ptySessionId.value = null;
          }
        });
      } catch {
        // non-Tauri environment
      }
    }
    const res = await tauriApi.sshPtyOpen({
      host: host.host,
      port: host.port,
      username: host.username,
      identityFile: host.identityFile || null,
      password: getSessionSshPassword(host.id) || null,
      cols: ptyCols.value,
      rows: ptyRows.value,
    });
    ptySessionId.value = res.sessionId;
    ElMessage.success(`已建立真 PTY 交互终端 (${res.cols}x${res.rows})`);
  } catch (err) {
    ptyOutput.value += `
[启动 PTY 失败] ${String(err)}
`;
    ElMessage.error(`启动真 PTY 失败：${String(err)}`);
  } finally {
    ptyOpening.value = false;
  }
}

async function sendPtyLine() {
  if (!ptySessionId.value) return;
  const line = ptyInput.value;
  ptyInput.value = '';
  try {
    await tauriApi.sshPtyWrite(ptySessionId.value, `${line}
`);
  } catch (err) {
    ElMessage.error(String(err));
  }
}

async function sendPtyControl(seq: string) {
  if (!ptySessionId.value) return;
  try {
    await tauriApi.sshPtyWrite(ptySessionId.value, seq);
  } catch (err) {
    ElMessage.error(String(err));
  }
}

async function applyPtyResize() {
  if (!ptySessionId.value) return;
  try {
    await tauriApi.sshPtyResize(ptySessionId.value, ptyCols.value, ptyRows.value);
  } catch {
    // ignore
  }
}

async function closePtySession() {
  if (ptySessionId.value) {
    const sid = ptySessionId.value;
    ptySessionId.value = null;
    try {
      await tauriApi.sshPtyClose(sid);
    } catch {
      // ignore
    }
  }
}


// ---- Remote File Browser Tab State ----
const selectedFilesHostId = ref('');
const remoteBrowsePath = ref('~');
const remoteFilesLoading = ref(false);
const remoteFilesEntries = ref<SshRemoteEntry[]>([]);
const remotePreviewPath = ref('');
const remotePreviewContent = ref('');
const remotePreviewTruncated = ref(false);
const remotePreviewLoading = ref(false);
const uploadLocalPath = ref('');
const uploadingRemoteFile = ref(false);
const runningCommand = ref(false);
const connectingTerminal = ref(false);
const connectedHostId = ref<string | null>(null);
const terminalCwd = ref('~');
const terminalServerInfo = ref('');
const terminalEntries = ref<SshTerminalEntry[]>([]);
const commandHistory = ref<string[]>([]);
const historyCursor = ref(-1);
const terminalScrollRef = ref<HTMLElement | null>(null);
const terminalInputRef = ref<HTMLInputElement | null>(null);

const QUICK_REMOTE_COMMANDS = [
  { label: 'ls -la', cmd: 'ls -la' },
  { label: '系统状态', cmd: 'uname -a && uptime && free -h && df -h /' },
  { label: 'Docker 容器', cmd: 'docker ps --format "table {{.Names}}\\t{{.Status}}\\t{{.Ports}}"' },
  { label: 'PM2 进程', cmd: 'pm2 status' },
  { label: '监听端口', cmd: 'ss -tulnp | head -n 25 || netstat -tulnp | head -n 25' },
  { label: 'Git 状态', cmd: 'git status -sb' },
];

const selectedDeployHost = computed(
  () => hosts.value.find((h) => h.id === selectedDeployHostId.value) || null,
);
const selectedExecHost = computed(
  () => hosts.value.find((h) => h.id === selectedExecHostId.value) || null,
);
const selectedFilesHost = computed(
  () => hosts.value.find((h) => h.id === selectedFilesHostId.value) || null,
);
const isTerminalConnected = computed(
  () => Boolean(connectedHostId.value && selectedExecHost.value && connectedHostId.value === selectedExecHost.value.id),
);
const terminalPromptLabel = computed(() => {
  const h = selectedExecHost.value;
  if (!h) return 'ssh $';
  const shortCwd = terminalCwd.value.length > 32
    ? `…${terminalCwd.value.slice(-30)}`
    : terminalCwd.value;
  return `${h.username}@${h.name}:${shortCwd} $`;
});

const deployCommandPreview = computed(() => {
  if (!selectedDeployHost.value) return '请先选择目标 SSH 主机';
  const excludes = deployExcludesText.value
    .split(/[,，\n]/)
    .map((s) => s.trim())
    .filter(Boolean);
  return buildSshDeployCommandPreview(
    {
      ...selectedDeployHost.value,
      excludePatterns: excludes.length ? excludes : DEFAULT_DEPLOY_EXCLUDES,
      postDeployCmd: deployPostCmd.value.trim() || undefined,
    },
    deployLocalDir.value,
    deployRemoteDir.value,
  );
});

function formatNowTime(): string {
  const d = new Date();
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}:${String(d.getSeconds()).padStart(2, '0')}`;
}

function scrollTerminalToBottom() {
  void nextTick(() => {
    const el = terminalScrollRef.value;
    if (el) el.scrollTop = el.scrollHeight;
  });
}

function focusTerminalInput() {
  void nextTick(() => {
    terminalInputRef.value?.focus();
  });
}

function pushTerminalEntry(entry: Omit<SshTerminalEntry, 'id' | 'timestamp'>) {
  terminalEntries.value = [
    ...terminalEntries.value.slice(-150),
    {
      ...entry,
      id: `term-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      timestamp: formatNowTime(),
    },
  ];
  scrollTerminalToBottom();
}

function refreshData() {
  hosts.value = loadSshHosts();
  deployHistory.value = loadDeployHistory();
  if (!selectedDeployHostId.value && hosts.value.length > 0) {
    selectedDeployHostId.value = hosts.value[0].id;
    syncDeployFieldsFromHost(hosts.value[0]);
  }
  if (!selectedExecHostId.value && hosts.value.length > 0) {
    selectedExecHostId.value = hosts.value[0].id;
  }
  if (!selectedFilesHostId.value && hosts.value.length > 0) {
    selectedFilesHostId.value = hosts.value[0].id;
  }
}

function syncDeployFieldsFromHost(host: SshHostRecord) {
  deployRemoteDir.value = host.defaultRemoteDir || '/opt/apps';
  deployPostCmd.value = host.postDeployCmd || '';
  deployExcludesText.value = (host.excludePatterns?.length
    ? host.excludePatterns
    : DEFAULT_DEPLOY_EXCLUDES
  ).join(', ');
}

watch(selectedDeployHostId, (id) => {
  const found = hosts.value.find((h) => h.id === id);
  if (found) syncDeployFieldsFromHost(found);
});

watch(selectedExecHostId, (nextId, prevId) => {
  if (prevId && nextId !== prevId && connectedHostId.value && connectedHostId.value !== nextId) {
    connectedHostId.value = null;
    terminalCwd.value = '~';
    terminalServerInfo.value = '';
  }
});

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      activeTab.value = props.initialTab || 'hosts';
      refreshData();
      if (props.activeProjectDir) {
        deployLocalDir.value = props.activeProjectDir;
      }
    }
  },
);

function openCreateHost() {
  quickParseInput.value = '';
  hostForm.id = undefined;
  hostForm.name = '';
  hostForm.host = '';
  hostForm.port = 22;
  hostForm.username = 'root';
  hostForm.authType = 'key';
  hostForm.identityFile = '~/.ssh/id_ed25519';
  hostForm.password = '';
  hostForm.defaultRemoteDir = props.activeProjectName
    ? `/opt/apps/${props.activeProjectName.toLowerCase().replace(/[^a-z0-9_-]+/g, '-')}`
    : '/opt/apps';
  hostForm.postDeployCmd = '';
  hostForm.excludeText = DEFAULT_DEPLOY_EXCLUDES.join(', ');
  hostForm.tagsText = 'prod';
  hostEditorVisible.value = true;
}

function openEditHost(h: SshHostRecord) {
  quickParseInput.value = '';
  hostForm.id = h.id;
  hostForm.name = h.name;
  hostForm.host = h.host;
  hostForm.port = h.port;
  hostForm.username = h.username;
  hostForm.authType = h.authType;
  hostForm.identityFile = h.identityFile || '';
  hostForm.password = getSessionSshPassword(h.id) || '';
  hostForm.defaultRemoteDir = h.defaultRemoteDir;
  hostForm.postDeployCmd = h.postDeployCmd || '';
  hostForm.excludeText = (h.excludePatterns || DEFAULT_DEPLOY_EXCLUDES).join(', ');
  hostForm.tagsText = (h.tags || []).join(', ');
  hostEditorVisible.value = true;
}

function applyQuickParse() {
  const parsed = parseSshQuickString(quickParseInput.value);
  if (!parsed) {
    ElMessage.warning('未能识别连接串，示例：ssh -p 2222 ubuntu@10.0.1.88 -i ~/.ssh/id_ed25519');
    return;
  }
  hostForm.host = parsed.host;
  if (parsed.port) hostForm.port = parsed.port;
  if (parsed.username) hostForm.username = parsed.username;
  if (parsed.identityFile) {
    hostForm.authType = 'key';
    hostForm.identityFile = parsed.identityFile;
  }
  if (!hostForm.name.trim()) {
    hostForm.name = parsed.host;
  }
  ElMessage.success('已自动解析主机地址、端口与认证信息');
}

function saveHost(connectAfterSave = false) {
  if (!hostForm.host.trim()) {
    ElMessage.warning('请填写主机地址（IP 或域名）');
    return;
  }
  const excludes = hostForm.excludeText
    .split(/[,，\n]/)
    .map((s) => s.trim())
    .filter(Boolean);
  const tags = hostForm.tagsText
    .split(/[,，]/)
    .map((s) => s.trim())
    .filter(Boolean);

  const prevIds = new Set(hosts.value.map((h) => h.id));
  hosts.value = upsertSshHost({
    id: hostForm.id,
    name: hostForm.name.trim() || hostForm.host.trim(),
    host: hostForm.host.trim(),
    port: Number(hostForm.port) || 22,
    username: hostForm.username.trim() || 'root',
    authType: hostForm.authType,
    identityFile: hostForm.authType === 'key' ? hostForm.identityFile.trim() : undefined,
    defaultRemoteDir: hostForm.defaultRemoteDir.trim() || '/opt/apps',
    postDeployCmd: hostForm.postDeployCmd.trim() || undefined,
    excludePatterns: excludes.length ? excludes : DEFAULT_DEPLOY_EXCLUDES,
    tags,
    source: 'manual',
  });
  const savedHost = hostForm.id
    ? hosts.value.find((h) => h.id === hostForm.id)
    : hosts.value.find((h) => !prevIds.has(h.id)) || hosts.value[0];

  hostEditorVisible.value = false;
  if (!selectedDeployHostId.value && hosts.value.length) {
    selectedDeployHostId.value = hosts.value[0].id;
  }
  if (!selectedExecHostId.value && hosts.value.length) {
    selectedExecHostId.value = hosts.value[0].id;
  }
  emit('updated');
  ElMessage.success('已保存 SSH 主机配置');

  if (connectAfterSave && savedHost) {
    void connectAndOpenTerminal(savedHost);
  }
}

async function removeHost(h: SshHostRecord) {
  try {
    await ElMessageBox.confirm(`确认删除 SSH 主机「${h.name}」（${h.username}@${h.host}）吗？`, '删除主机', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    clearSessionSshPassword(h.id);
  hosts.value = deleteSshHost(h.id);
    if (connectedHostId.value === h.id) {
      connectedHostId.value = null;
      terminalCwd.value = '~';
      terminalServerInfo.value = '';
    }
    if (selectedDeployHostId.value === h.id) {
      selectedDeployHostId.value = hosts.value[0]?.id || '';
    }
    if (selectedExecHostId.value === h.id) {
      selectedExecHostId.value = hosts.value[0]?.id || '';
    }
    emit('updated');
    ElMessage.success('已删除 SSH 主机');
  } catch {
    // cancelled
  }
}

async function handleScanSshConfig() {
  scanningConfig.value = true;
  try {
    const scanned = await tauriApi.scanLocalSshHosts();
    if (!scanned.length) {
      ElMessage.info('未在 ~/.ssh/config 中发现可导入的主机配置');
      return;
    }
    hosts.value = mergeScannedSshHosts(scanned);
    refreshData();
    emit('updated');
    ElMessage.success(`已从 ~/.ssh/config 扫描并导入 ${scanned.length} 台主机`);
  } catch (err) {
    ElMessage.error(`扫描 ~/.ssh/config 失败：${String(err)}`);
  } finally {
    scanningConfig.value = false;
  }
}

async function handleTestHost(h: SshHostRecord) {
  testingHostId.value = h.id;
  try {
    const res = await tauriApi.testSshHost({
      host: h.host,
      port: h.port,
      username: h.username,
      identityFile: h.identityFile || null,
      password: getSessionSshPassword(h.id) || null,
    });
    hosts.value = markSshHostTestResult(h.id, res.success);
    if (res.success) {
      ElMessage.success(`连接成功（${res.elapsedMs}ms）：${res.message}`);
    } else {
      ElMessage.warning(`连接失败：${res.message || res.stderr}`);
    }
  } catch (err) {
    hosts.value = markSshHostTestResult(h.id, false);
    ElMessage.error(`SSH 连通性测试失败：${String(err)}`);
  } finally {
    testingHostId.value = null;
  }
}

function jumpToDeploy(h: SshHostRecord) {
  selectedDeployHostId.value = h.id;
  syncDeployFieldsFromHost(h);
  if (props.activeProjectDir && !deployLocalDir.value) {
    deployLocalDir.value = props.activeProjectDir;
  }
  activeTab.value = 'deploy';
}

async function connectAndOpenTerminal(h: SshHostRecord) {
  selectedExecHostId.value = h.id;
  activeTab.value = 'exec';
  await handleConnectTerminal();
}

async function handleConnectTerminal() {
  const host = selectedExecHost.value;
  if (!host) {
    ElMessage.warning('请先添加或选择一个 SSH 主机');
    return;
  }
  connectingTerminal.value = true;
  pushTerminalEntry({
    kind: 'system',
    stdout: `正在连接 ${host.username}@${host.host}:${host.port} …`,
  });

  try {
    const initCmd = wrapInteractiveSshCommand('~', 'uname -srm && whoami && hostname');
    const res = await tauriApi.runSshCommand({
      host: host.host,
      port: host.port,
      username: host.username,
      identityFile: host.identityFile || null,
      password: getSessionSshPassword(host.id) || null,
      remoteCommand: initCmd,
      timeoutSeconds: 15,
    });
    const parsed = parseInteractiveSshOutput(res.stdout, '~');
    hosts.value = markSshHostTestResult(host.id, res.success);

    if (res.success) {
      connectedHostId.value = host.id;
      terminalCwd.value = parsed.nextCwd || '~';
      const lines = parsed.cleanStdout.split(/\r?\n/).filter(Boolean);
      terminalServerInfo.value = lines[0] || 'SSH 已连通';
      pushTerminalEntry({
        kind: 'system',
        stdout: `✓ 已连接 ${host.name} (${host.username}@${host.host}:${host.port}) · ${terminalServerInfo.value} · 工作目录: ${terminalCwd.value} (${res.elapsedMs}ms)\n提示：支持 cd 跨命令保持目录、↑/↓ 切换历史命令、输入 clear 清屏。`,
      });
      ElMessage.success(`已连接 SSH 终端：${host.name}`);
      focusTerminalInput();
    } else {
      connectedHostId.value = null;
      pushTerminalEntry({
        kind: 'system',
        stdout: `✗ 连接失败（退出码 ${res.exitCode}）`,
        stderr: res.stderr || parsed.cleanStdout || '请检查主机地址、端口或本机免密密钥权限',
      });
      ElMessage.error(`连接失败：${res.stderr || 'SSH 握手未通过'}`);
    }
  } catch (err) {
    connectedHostId.value = null;
    hosts.value = markSshHostTestResult(host.id, false);
    pushTerminalEntry({
      kind: 'system',
      stdout: '✗ 连接异常',
      stderr: String(err),
    });
    ElMessage.error(`SSH 连接异常：${String(err)}`);
  } finally {
    connectingTerminal.value = false;
  }
}

function handleDisconnectTerminal() {
  const host = selectedExecHost.value;
  connectedHostId.value = null;
  terminalCwd.value = '~';
  terminalServerInfo.value = '';
  pushTerminalEntry({
    kind: 'system',
    stdout: `已断开与 ${host ? `${host.username}@${host.host}` : '远程主机'} 的终端会话。`,
  });
}

function clearTerminalScreen() {
  terminalEntries.value = [];
  focusTerminalInput();
}

async function copyTerminalTranscript() {
  if (!terminalEntries.value.length) {
    ElMessage.info('当前终端暂无输出内容');
    return;
  }
  const text = terminalEntries.value
    .map((e) => {
      if (e.kind === 'system') {
        return [e.stdout, e.stderr].filter(Boolean).join('\n');
      }
      return [
        `${e.prompt || '$'} ${e.command || ''}`,
        e.stdout,
        e.stderr ? `[stderr]\n${e.stderr}` : '',
      ]
        .filter(Boolean)
        .join('\n');
    })
    .join('\n\n');
  try {
    await navigator.clipboard.writeText(text);
    ElMessage.success('已复制终端全部输出');
  } catch {
    ElMessage.warning('复制失败，请检查剪贴板权限');
  }
}

function handleTerminalKeydown(e: KeyboardEvent) {
  if (e.key === 'ArrowUp') {
    if (!commandHistory.value.length) return;
    e.preventDefault();
    if (historyCursor.value < commandHistory.value.length - 1) {
      historyCursor.value += 1;
    }
    remoteCommand.value = commandHistory.value[commandHistory.value.length - 1 - historyCursor.value] || '';
  } else if (e.key === 'ArrowDown') {
    if (historyCursor.value < 0) return;
    e.preventDefault();
    historyCursor.value -= 1;
    if (historyCursor.value < 0) {
      remoteCommand.value = '';
    } else {
      remoteCommand.value = commandHistory.value[commandHistory.value.length - 1 - historyCursor.value] || '';
    }
  } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l') {
    e.preventDefault();
    clearTerminalScreen();
  }
}

async function runQuickTerminalCommand(cmd: string) {
  remoteCommand.value = cmd;
  await handleRunRemoteCommand();
}

async function handleRunRemoteCommand() {
  const host = selectedExecHost.value;
  if (!host) {
    ElMessage.warning('请先选择目标 SSH 主机');
    return;
  }
  const rawCmd = remoteCommand.value.trim();
  if (!rawCmd) {
    return;
  }

  if (rawCmd === 'clear' || rawCmd === 'cls') {
    remoteCommand.value = '';
    clearTerminalScreen();
    return;
  }

  if (rawCmd === 'exit' || rawCmd === 'logout') {
    remoteCommand.value = '';
    handleDisconnectTerminal();
    return;
  }

  // 记录历史命令
  if (commandHistory.value[commandHistory.value.length - 1] !== rawCmd) {
    commandHistory.value = [...commandHistory.value.slice(-79), rawCmd];
  }
  historyCursor.value = -1;

  const promptSnapshot = terminalPromptLabel.value;
  remoteCommand.value = '';
  runningCommand.value = true;

  const cmdTaskId = `ssh-exec-${Date.now()}`;
  emitPetTaskEvent({
    type: 'start',
    taskId: cmdTaskId,
    title: `SSH 终端 (${host.name})`,
    detail: rawCmd.slice(0, 36),
  });

  try {
    const wrapped = wrapInteractiveSshCommand(terminalCwd.value, rawCmd);
    const res = await tauriApi.runSshCommand({
      host: host.host,
      port: host.port,
      username: host.username,
      identityFile: host.identityFile || null,
      password: getSessionSshPassword(host.id) || null,
      remoteCommand: wrapped,
      timeoutSeconds: 60,
    });
    const parsed = parseInteractiveSshOutput(res.stdout, terminalCwd.value);
    terminalCwd.value = parsed.nextCwd;
    if (!connectedHostId.value && res.success) {
      connectedHostId.value = host.id;
    }

    pushTerminalEntry({
      kind: 'command',
      prompt: promptSnapshot,
      command: rawCmd,
      stdout: parsed.cleanStdout,
      stderr: res.stderr || undefined,
      exitCode: res.exitCode,
      elapsedMs: res.elapsedMs,
    });

    if (res.success) {
      emitPetTaskEvent({
        type: 'complete',
        taskId: cmdTaskId,
        title: `SSH 终端 (${host.name})`,
        detail: `耗时 ${res.elapsedMs}ms`,
      });
    } else {
      emitPetTaskEvent({
        type: 'error',
        taskId: cmdTaskId,
        title: `SSH 终端 (${host.name})`,
        detail: `退出码 ${res.exitCode}`,
      });
    }
  } catch (err) {
    pushTerminalEntry({
      kind: 'command',
      prompt: promptSnapshot,
      command: rawCmd,
      stdout: '',
      stderr: String(err),
      exitCode: -1,
    });
    emitPetTaskEvent({
      type: 'error',
      taskId: cmdTaskId,
      title: `SSH 终端 (${host.name})`,
      detail: String(err).slice(0, 60),
    });
    ElMessage.error(`远程命令执行失败：${String(err)}`);
  } finally {
    runningCommand.value = false;
    focusTerminalInput();
  }
}

async function pickDeployLocalDir() {
  try {
    const dir = await tauriApi.pickDirectory();
    if (dir) deployLocalDir.value = dir;
  } catch {
    ElMessage.info('请直接手动输入本地项目绝对路径');
  }
}

async function loadRemoteDirectory(targetPath?: string) {
  const host = selectedFilesHost.value;
  if (!host) {
    ElMessage.warning('请先选择目标 SSH 主机');
    return;
  }
  if (targetPath !== undefined) {
    remoteBrowsePath.value = targetPath;
  }
  remoteFilesLoading.value = true;
  try {
    const res = await tauriApi.listSshDir({
      host: host.host,
      port: host.port,
      username: host.username,
      identityFile: host.identityFile || null,
      remotePath: remoteBrowsePath.value.trim() || '~',
    });
    remoteFilesEntries.value = res || [];
  } catch (err) {
    ElMessage.error(`读取远程目录失败：${String(err)}`);
  } finally {
    remoteFilesLoading.value = false;
  }
}

function goRemoteParentDir() {
  const cur = remoteBrowsePath.value.trim() || '/';
  if (cur === '/' || cur === '~') return;
  const parts = cur.replace(/\/+$/, '').split('/');
  parts.pop();
  const parent = parts.length <= 1 ? '/' : parts.join('/');
  void loadRemoteDirectory(parent);
}

async function openRemoteEntry(entry: SshRemoteEntry) {
  const base = remoteBrowsePath.value.replace(/\/+$/, '');
  const nextPath = base === '' || base === '/' ? `/${entry.name}` : `${base}/${entry.name}`;
  if (entry.isDir) {
    await loadRemoteDirectory(nextPath);
    return;
  }
  const host = selectedFilesHost.value;
  if (!host) return;
  remotePreviewPath.value = nextPath;
  remotePreviewLoading.value = true;
  try {
    const content = await tauriApi.readSshFile({
      host: host.host,
      port: host.port,
      username: host.username,
      identityFile: host.identityFile || null,
      remotePath: nextPath,
    });
    remotePreviewContent.value = content || '';
    remotePreviewTruncated.value = content.length >= 65500;
  } catch (err) {
    remotePreviewContent.value = `读取失败：${String(err)}`;
    remotePreviewTruncated.value = false;
  } finally {
    remotePreviewLoading.value = false;
  }
}

async function handleUploadSingleFile() {
  const host = selectedFilesHost.value;
  if (!host) {
    ElMessage.warning('请先选择目标 SSH 主机');
    return;
  }
  if (!uploadLocalPath.value.trim()) {
    ElMessage.warning('请填写要上传的本地文件绝对路径');
    return;
  }
  uploadingRemoteFile.value = true;
  try {
    const msg = await tauriApi.uploadFileViaSsh({
      host: host.host,
      port: host.port,
      username: host.username,
      identityFile: host.identityFile || null,
      localFile: uploadLocalPath.value.trim(),
      remoteDir: remoteBrowsePath.value.trim() || '~',
    });
    ElMessage.success(msg || '上传成功');
    uploadLocalPath.value = '';
    await loadRemoteDirectory();
  } catch (err) {
    ElMessage.error(`上传异常：${String(err)}`);
  } finally {
    uploadingRemoteFile.value = false;
  }
}

async function executeSshDeploy(params: {
  hostId: string;
  hostName: string;
  host: string;
  port: number;
  username: string;
  identityFile: string | null;
  localDir: string;
  remoteDir: string;
  excludePatterns: string[];
  postDeployCmd: string | null;
}): Promise<{ success: boolean; message: string }> {
  deploying.value = true;
  deployOutput.value = '';
  deploySteps.value = [];
  const deployTaskId = `ssh-deploy-${Date.now()}`;
  emitPetTaskEvent({
    type: 'start',
    taskId: deployTaskId,
    title: `SSH 部署至 ${params.hostName}`,
    detail: params.remoteDir,
  });

  try {
    const res = await tauriApi.deployProjectViaSsh({
      host: params.host,
      port: params.port,
      username: params.username,
      identityFile: params.identityFile,
      localDir: params.localDir,
      remoteDir: params.remoteDir,
      excludePatterns: params.excludePatterns.length ? params.excludePatterns : DEFAULT_DEPLOY_EXCLUDES,
      postDeployCmd: params.postDeployCmd,
    });

    deploySteps.value = res.steps || [];
    deployOutput.value = [res.stdout, res.stderr].filter(Boolean).join('\n--- STDERR ---\n');
    deployHistory.value = appendDeployHistory({
      hostId: params.hostId,
      hostName: params.hostName,
      localDir: params.localDir,
      remoteDir: params.remoteDir,
      success: res.success,
      summary: res.message,
      elapsedMs: res.elapsedMs,
    });

    if (res.success) {
      emitPetTaskEvent({
        type: 'complete',
        taskId: deployTaskId,
        title: `SSH 部署至 ${params.hostName}`,
        detail: `耗时 ${res.elapsedMs}ms`,
      });
      ElMessage.success(`部署成功（${res.elapsedMs}ms）`);
      return { success: true, message: `部署成功（${res.elapsedMs}ms）` };
    } else {
      emitPetTaskEvent({
        type: 'error',
        taskId: deployTaskId,
        title: `SSH 部署至 ${params.hostName}`,
        detail: res.message,
      });
      ElMessage.error(`部署失败：${res.message}`);
      return { success: false, message: res.message };
    }
  } catch (err) {
    deployOutput.value = String(err);
    deployHistory.value = appendDeployHistory({
      hostId: params.hostId,
      hostName: params.hostName,
      localDir: params.localDir,
      remoteDir: params.remoteDir,
      success: false,
      summary: String(err),
      elapsedMs: 0,
    });
    emitPetTaskEvent({
      type: 'error',
      taskId: deployTaskId,
      title: `SSH 部署至 ${params.hostName}`,
      detail: String(err).slice(0, 60),
    });
    ElMessage.error(`部署异常：${String(err)}`);
    return { success: false, message: String(err) };
  } finally {
    deploying.value = false;
  }
}

async function handleRunDeploy() {
  const host = selectedDeployHost.value;
  if (!host) {
    ElMessage.warning('请先选择目标 SSH 主机');
    return;
  }
  if (!deployLocalDir.value.trim()) {
    ElMessage.warning('请选择或填写本地项目目录');
    return;
  }
  if (!deployRemoteDir.value.trim()) {
    ElMessage.warning('请填写远程部署目录');
    return;
  }

  try {
    await ElMessageBox.confirm(
      `确认将本地目录「${deployLocalDir.value.trim()}」同步部署到 ${host.username}@${host.host}:${deployRemoteDir.value.trim()} 吗？`,
      '确认执行 SSH 部署',
      {
        type: 'info',
        confirmButtonText: '开始部署',
        cancelButtonText: '取消',
      },
    );
  } catch {
    return;
  }

  const excludes = deployExcludesText.value
    .split(/[,，\n]/)
    .map((s) => s.trim())
    .filter(Boolean);

  await executeSshDeploy({
    hostId: host.id,
    hostName: host.name,
    host: host.host,
    port: host.port,
    username: host.username,
    identityFile: host.identityFile || null,
    localDir: deployLocalDir.value.trim(),
    remoteDir: deployRemoteDir.value.trim(),
    excludePatterns: excludes.length ? excludes : DEFAULT_DEPLOY_EXCLUDES,
    postDeployCmd: deployPostCmd.value.trim() || null,
  });
}

async function pushDeployToRemoteApproval() {
  const host = selectedDeployHost.value;
  if (!host) {
    ElMessage.warning('请先选择目标 SSH 主机');
    return;
  }
  if (!deployLocalDir.value.trim() || !deployRemoteDir.value.trim()) {
    ElMessage.warning('请先填写本地项目目录与远程部署目录');
    return;
  }
  const excludes = deployExcludesText.value
    .split(/[,，\n]/)
    .map((s) => s.trim())
    .filter(Boolean);
  createApprovalRequest({
    title: `SSH 部署：${host.name}`,
    summary: `${deployLocalDir.value.trim()} → ${host.username}@${host.host}:${deployRemoteDir.value.trim()}`,
    actionType: 'ssh_deploy',
    payload: {
      hostId: host.id,
      hostName: host.name,
      host: host.host,
      port: host.port,
      username: host.username,
      identityFile: host.identityFile || null,
      localDir: deployLocalDir.value.trim(),
      remoteDir: deployRemoteDir.value.trim(),
      excludePatterns: excludes.length ? excludes : DEFAULT_DEPLOY_EXCLUDES,
      postDeployCmd: deployPostCmd.value.trim() || null,
    },
  });
  try {
    await tauriApi.syncWebKvSet({
      [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(loadRemoteApprovals()),
    });
  } catch {
    // local queue already updated
  }
  window.dispatchEvent(new CustomEvent('devnote:approvals-updated'));
  ElMessage.success('已推送 SSH 部署至跨端审批队列，可在手机/局域网页面远程批准');
}

async function handleRemoteDeployApproval(e: Event) {
  const custom = e as CustomEvent<{ id?: string; decision?: 'approved' | 'rejected'; item?: RemoteApprovalItem }>;
  const item = custom.detail?.item;
  const decision = custom.detail?.decision;
  if (!item || item.actionType !== 'ssh_deploy' || item.executed) return;
  if (decision === 'rejected') {
    const next = markApprovalExecuted(item.id, '已远程拒绝 SSH 部署');
    try {
      await tauriApi.syncWebKvSet({ [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(next) });
    } catch {
      // ignore
    }
    return;
  }
  const p = item.payload || {};
  const host = typeof p.host === 'string' ? p.host : '';
  const localDir = typeof p.localDir === 'string' ? p.localDir : '';
  const remoteDir = typeof p.remoteDir === 'string' ? p.remoteDir : '';
  if (!host || !localDir || !remoteDir) {
    const next = markApprovalExecuted(item.id, '部署参数不完整，已跳过');
    try {
      await tauriApi.syncWebKvSet({ [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(next) });
    } catch {
      // ignore
    }
    return;
  }
  const result = await executeSshDeploy({
    hostId: typeof p.hostId === 'string' ? p.hostId : 'remote',
    hostName: typeof p.hostName === 'string' ? p.hostName : host,
    host,
    port: typeof p.port === 'number' ? p.port : 22,
    username: typeof p.username === 'string' ? p.username : 'root',
    identityFile: typeof p.identityFile === 'string' ? p.identityFile : null,
    localDir,
    remoteDir,
    excludePatterns: Array.isArray(p.excludePatterns) ? (p.excludePatterns as string[]) : DEFAULT_DEPLOY_EXCLUDES,
    postDeployCmd: typeof p.postDeployCmd === 'string' ? p.postDeployCmd : null,
  });
  const next = markApprovalExecuted(item.id, result.message);
  try {
    await tauriApi.syncWebKvSet({ [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(next) });
  } catch {
    // ignore
  }
}

onMounted(() => {
  window.addEventListener('devnote:approval-resolved', handleRemoteDeployApproval);
});

onBeforeUnmount(() => {
  void closePtySession();
  unlistenPtyOutput?.();
  unlistenPtyOutput = null;
  window.removeEventListener('devnote:approval-resolved', handleRemoteDeployApproval);
});
</script>

<template>
  <el-dialog
    v-model="visible"
    title="SSH 主机管理 · 交互终端 · 一键部署"
    width="900px"
    top="4vh"
    destroy-on-close
  >
    <div class="space-y-4">
      <!-- 顶部 Tab 切换 -->
      <div class="flex items-center justify-between gap-3 border-b border-slate-200 pb-3">
        <div class="inline-flex items-center bg-slate-100 p-0.5 rounded-xl">
          <button
            type="button"
            class="px-3.5 py-1.5 rounded-lg text-xs font-medium transition cursor-pointer"
            :class="activeTab === 'hosts' ? 'bg-white text-[#1F2937] shadow-2xs font-semibold' : 'text-slate-500 hover:text-[#1F2937]'"
            @click="activeTab = 'hosts'"
          >
            主机列表 ({{ hosts.length }})
          </button>
          <button
            type="button"
            class="px-3.5 py-1.5 rounded-lg text-xs font-medium transition cursor-pointer flex items-center gap-1.5"
            :class="activeTab === 'exec' ? 'bg-white text-[#1F2937] shadow-2xs font-semibold' : 'text-slate-500 hover:text-[#1F2937]'"
            @click="activeTab = 'exec'"
          >
            <span>SSH 交互终端</span>
            <span
              v-if="isTerminalConnected"
              class="w-1.5 h-1.5 rounded-full bg-emerald-500"
              title="终端已连接"
            />
          </button>
          <button
            type="button"
            class="px-3.5 py-1.5 rounded-lg text-xs font-medium transition cursor-pointer"
            :class="activeTab === 'deploy' ? 'bg-white text-[#1F2937] shadow-2xs font-semibold' : 'text-slate-500 hover:text-[#1F2937]'"
            @click="activeTab = 'deploy'"
          >
            一键部署项目
          </button>
          <button
            type="button"
            class="px-3.5 py-1.5 rounded-lg text-xs font-medium transition cursor-pointer"
            :class="activeTab === 'files' ? 'bg-white text-[#1F2937] shadow-2xs font-semibold' : 'text-slate-500 hover:text-[#1F2937]'"
            @click="activeTab = 'files'; if (selectedFilesHost && !remoteFilesEntries.length) loadRemoteDirectory();"
          >
            远程文件
          </button>
        </div>

        <div class="flex items-center gap-2">
          <el-button size="small" :loading="scanningConfig" :icon="Refresh" @click="handleScanSshConfig">
            扫描 ~/.ssh/config
          </el-button>
          <el-button size="small" type="primary" :icon="Plus" @click="openCreateHost">
            手动添加主机
          </el-button>
        </div>
      </div>

      <!-- Tab 1: 主机列表 -->
      <div v-if="activeTab === 'hosts'" class="space-y-3 max-h-[62vh] overflow-y-auto pr-1">
        <div class="rounded-xl bg-slate-50 border border-slate-200/80 px-3.5 py-2.5 text-xs text-slate-600">
          支持<strong>手动添加主机</strong>（支持直接粘贴 <code class="font-mono">ssh -p 2222 user@host</code> 自动解析）或一键扫描 <code class="font-mono">~/.ssh/config</code>；点击卡片上的<strong>连接终端</strong>即可直接敲命令并实时回显。
        </div>

        <el-empty v-if="hosts.length === 0" description="暂无 SSH 主机，点击右上角「手动添加主机」或「扫描 ~/.ssh/config」" :image-size="64">
          <el-button type="primary" size="small" :icon="Plus" @click="openCreateHost">
            立即添加第一台主机
          </el-button>
        </el-empty>

        <div v-else class="grid grid-cols-1 md:grid-cols-2 gap-3">
          <div
            v-for="h in hosts"
            :key="h.id"
            class="rounded-xl border border-slate-200/90 bg-white p-3.5 space-y-2.5 hover:border-[#336699]/40 transition"
          >
            <div class="flex items-start justify-between gap-2">
              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <span class="font-semibold text-sm text-[#1F2937] truncate">{{ h.name }}</span>
                  <span
                    v-if="connectedHostId === h.id"
                    class="px-1.5 py-0.5 rounded-full text-[10px] font-medium bg-emerald-50 text-emerald-700 border border-emerald-200"
                  >
                    终端在线
                  </span>
                  <span
                    v-else-if="h.lastTestOk === true"
                    class="px-1.5 py-0.5 rounded-full text-[10px] font-medium bg-emerald-50 text-emerald-700 border border-emerald-200"
                  >
                    已连通
                  </span>
                  <span
                    v-else-if="h.lastTestOk === false"
                    class="px-1.5 py-0.5 rounded-full text-[10px] font-medium bg-rose-50 text-rose-700 border border-rose-200"
                  >
                    连接异常
                  </span>
                </div>
                <div class="text-xs font-mono text-slate-500 mt-0.5 truncate">
                  {{ h.username }}@{{ h.host }}:{{ h.port }}
                </div>
              </div>

              <div class="flex items-center gap-1 shrink-0">
                <el-button size="small" text :icon="Edit" @click="openEditHost(h)" />
                <el-button size="small" text type="danger" :icon="Delete" @click="removeHost(h)" />
              </div>
            </div>

            <div class="text-[11px] text-slate-500 space-y-0.5">
              <div class="truncate">默认部署目录：<span class="font-mono text-slate-700">{{ h.defaultRemoteDir }}</span></div>
              <div v-if="h.identityFile" class="truncate">私钥：<span class="font-mono text-slate-600">{{ h.identityFile }}</span></div>
              <div v-if="h.postDeployCmd" class="truncate">部署后命令：<span class="font-mono text-slate-600">{{ h.postDeployCmd }}</span></div>
            </div>

            <div v-if="h.tags?.length" class="flex flex-wrap gap-1">
              <span
                v-for="tag in h.tags"
                :key="tag"
                class="px-2 py-0.5 rounded-md bg-slate-100 text-[10.5px] text-slate-600"
              >
                {{ tag }}
              </span>
            </div>

            <div class="pt-2 border-t border-slate-100 flex items-center justify-between gap-2">
              <el-button
                size="small"
                plain
                :loading="testingHostId === h.id"
                @click="handleTestHost(h)"
              >
                测速
              </el-button>
              <div class="flex items-center gap-1.5">
                <el-button size="small" type="primary" :icon="Connection" @click="connectAndOpenTerminal(h)">
                  连接终端
                </el-button>
                <el-button size="small" plain :icon="Upload" @click="jumpToDeploy(h)">
                  部署
                </el-button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- Tab 2: SSH 交互终端 -->
      <SshTerminalPane v-else-if="activeTab === 'exec'" container-class="space-y-3">
        <!-- 顶部连接控制栏 -->
        <div class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-200 bg-slate-50 px-3 py-2">
          <div class="flex items-center gap-2 flex-1 min-w-[240px]">
            <el-select
              v-model="selectedExecHostId"
              placeholder="选择要连接的 SSH 主机"
              size="small"
              class="w-64"
            >
              <el-option
                v-for="h in hosts"
                :key="h.id"
                :label="`${h.name} (${h.username}@${h.host}:${h.port})`"
                :value="h.id"
              />
            </el-select>

            <el-button
              v-if="!isTerminalConnected"
              size="small"
              type="primary"
              :loading="connectingTerminal"
              :icon="Connection"
              :disabled="!selectedExecHost"
              @click="handleConnectTerminal"
            >
              {{ connectingTerminal ? '连接中…' : '连接主机' }}
            </el-button>
            <el-button
              v-else
              size="small"
              type="danger"
              plain
              @click="handleDisconnectTerminal"
            >
              断开连接
            </el-button>

            <span
              class="inline-flex items-center gap-1.5 text-[11.5px] px-2 py-0.5 rounded-full border"
              :class="
                isTerminalConnected
                  ? 'bg-emerald-50 text-emerald-700 border-emerald-200'
                  : 'bg-white text-slate-500 border-slate-200'
              "
            >
              <span
                class="w-1.5 h-1.5 rounded-full"
                :class="isTerminalConnected ? 'bg-emerald-500' : 'bg-slate-400'"
              />
              {{ isTerminalConnected ? `已连接 · ${terminalServerInfo || '在线'}` : '未连接' }}
            </span>
          </div>

          <div class="flex items-center gap-1.5">
            <div class="inline-flex items-center rounded-lg border border-slate-200 bg-white p-0.5 text-[11px]">
              <button
                type="button"
                class="rounded px-2 py-0.5 transition cursor-pointer"
                :class="terminalMode === 'command' ? 'bg-[#336699] text-white' : 'text-slate-600 hover:bg-slate-100'"
                @click="terminalMode = 'command'"
              >
                命令模式
              </button>
              <button
                type="button"
                class="rounded px-2 py-0.5 transition cursor-pointer"
                :class="terminalMode === 'pty' ? 'bg-[#336699] text-white' : 'text-slate-600 hover:bg-slate-100'"
                @click="terminalMode = 'pty'"
              >
                真 PTY 交互终端
              </button>
            </div>
            <el-button size="small" plain :icon="CopyDocument" @click="copyTerminalTranscript">
              复制输出
            </el-button>
            <el-button size="small" plain @click="terminalMode === 'pty' ? (ptyOutput = '') : clearTerminalScreen()">清屏</el-button>
          </div>
        </div>

        <!-- 快捷运维命令栏 -->
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="text-[11px] text-slate-500 mr-1">快捷命令：</span>
          <button
            v-for="q in QUICK_REMOTE_COMMANDS"
            :key="q.label"
            type="button"
            class="px-2.5 py-1 rounded-lg border border-slate-200 bg-white hover:border-[#336699]/60 text-[11.5px] text-slate-700 transition cursor-pointer disabled:opacity-50"
            :disabled="!selectedExecHost || runningCommand"
            @click="runQuickTerminalCommand(q.cmd)"
          >
            {{ q.label }}
          </button>
        </div>

        <!-- 真 PTY 交互式终端面板（支持 vim / top / 交互式 Shell） -->
        <div
          v-if="terminalMode === 'pty'"
          class="rounded-xl border border-slate-800 bg-[#0F172A] text-slate-100 overflow-hidden shadow-inner flex flex-col"
        >
          <div class="px-3.5 py-2 bg-slate-900/90 border-b border-slate-800 flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-300">
            <div class="flex items-center gap-2">
              <span class="w-2 h-2 rounded-full" :class="ptySessionId ? 'bg-emerald-400' : 'bg-slate-500'" />
              <span>{{ ptySessionId ? `PTY 会话活跃 (${ptyCols}x${ptyRows})` : 'PTY 未连接' }}</span>
            </div>
            <div class="flex items-center gap-1.5">
              <el-button
                v-if="!ptySessionId"
                size="small"
                type="primary"
                :loading="ptyOpening"
                :disabled="!selectedExecHost"
                @click="openPtySession"
              >
                启动真 PTY Shell
              </el-button>
              <template v-else>
                <button
                  type="button"
                  class="rounded border border-slate-700 bg-slate-800 px-2 py-0.5 text-[10.5px] text-slate-200 hover:bg-slate-700 cursor-pointer"
                  @click="sendPtyControl('\x03')"
                >
                  Ctrl+C
                </button>
                <button
                  type="button"
                  class="rounded border border-slate-700 bg-slate-800 px-2 py-0.5 text-[10.5px] text-slate-200 hover:bg-slate-700 cursor-pointer"
                  @click="sendPtyControl('\x1b')"
                >
                  ESC
                </button>
                <button
                  type="button"
                  class="rounded border border-slate-700 bg-slate-800 px-2 py-0.5 text-[10.5px] text-slate-200 hover:bg-slate-700 cursor-pointer"
                  @click="ptyCols = ptyCols === 100 ? 132 : 100; applyPtyResize()"
                >
                  调整列宽 ({{ ptyCols }})
                </button>
                <el-button size="small" type="danger" plain @click="closePtySession">关闭 PTY</el-button>
              </template>
            </div>
          </div>
          <pre
            ref="ptyScrollRef"
            class="h-[310px] overflow-y-auto px-4 py-3 font-mono text-[12px] leading-relaxed whitespace-pre-wrap text-slate-100 m-0"
          >{{ ptyOutput || '点击右上角「启动真 PTY Shell」即可运行 vim / top / 交互式 bash。' }}</pre>
          <div class="border-t border-slate-800 bg-slate-900/80 px-3 py-2 flex items-center gap-2">
            <input
              v-model="ptyInput"
              type="text"
              :disabled="!ptySessionId"
              placeholder="输入命令或交互文本后按 Enter 发送至 PTY（支持上方 Ctrl+C / ESC 控制键）"
              class="flex-1 bg-transparent font-mono text-xs text-slate-100 placeholder:text-slate-500 outline-none"
              @keyup.enter="sendPtyLine"
            />
            <el-button size="small" type="primary" :disabled="!ptySessionId" @click="sendPtyLine">发送</el-button>
          </div>
        </div>

        <!-- 交互终端显示与输入区 -->
        <div
          v-else
          class="rounded-xl border border-slate-800 bg-[#0F172A] text-slate-100 overflow-hidden shadow-inner flex flex-col"
          @click="focusTerminalInput"
        >
          <!-- 终端状态顶栏 -->
          <div class="px-3.5 py-2 bg-slate-900/90 border-b border-slate-800 flex items-center justify-between text-[11px] text-slate-400 font-mono">
            <div class="flex items-center gap-2 truncate">
              <span class="w-2.5 h-2.5 rounded-full bg-rose-500/80" />
              <span class="w-2.5 h-2.5 rounded-full bg-amber-400/80" />
              <span class="w-2.5 h-2.5 rounded-full bg-emerald-500/80" />
              <span class="ml-1 truncate text-slate-300">
                {{ selectedExecHost ? `${selectedExecHost.username}@${selectedExecHost.host}:${selectedExecHost.port}` : '未选择主机' }}
              </span>
            </div>
            <span class="truncate max-w-[260px] text-slate-400">cwd: {{ terminalCwd }}</span>
          </div>

          <!-- 滚动历史输出 -->
          <div
            ref="terminalScrollRef"
            class="h-[310px] overflow-y-auto px-4 py-3 font-mono text-[12px] leading-relaxed space-y-3"
          >
            <div v-if="terminalEntries.length === 0" class="text-slate-400 space-y-1">
              <div>选择上方主机后点击「连接主机」，或在下方提示符直接敲命令回车执行。</div>
              <div class="text-slate-500 text-[11px]">
                支持 cd 持久化目录、↑ / ↓ 浏览历史命令、Ctrl+L 或 clear 清屏。
              </div>
            </div>

            <div v-for="entry in terminalEntries" :key="entry.id" class="space-y-1">
              <template v-if="entry.kind === 'system'">
                <div class="text-sky-300 whitespace-pre-wrap break-words">{{ entry.stdout }}</div>
                <div v-if="entry.stderr" class="text-rose-300 whitespace-pre-wrap break-words">{{ entry.stderr }}</div>
              </template>
              <template v-else>
                <div class="flex items-center justify-between gap-2">
                  <div class="break-all">
                    <span class="text-emerald-400 font-semibold">{{ entry.prompt }}</span>
                    <span class="text-slate-100 ml-1.5">{{ entry.command }}</span>
                  </div>
                  <div class="flex items-center gap-1.5 shrink-0 text-[10.5px]">
                    <span
                      v-if="typeof entry.exitCode === 'number' && entry.exitCode !== 0"
                      class="px-1.5 py-0.5 rounded bg-rose-500/20 text-rose-300 border border-rose-500/30"
                    >
                      exit {{ entry.exitCode }}
                    </span>
                    <span v-if="typeof entry.elapsedMs === 'number'" class="text-slate-500">
                      {{ entry.elapsedMs }}ms
                    </span>
                    <span class="text-slate-600">{{ entry.timestamp }}</span>
                  </div>
                </div>
                <pre v-if="entry.stdout" class="m-0 text-slate-200 whitespace-pre-wrap break-words pl-0">{{ entry.stdout }}</pre>
                <pre v-if="entry.stderr" class="m-0 text-rose-300 whitespace-pre-wrap break-words pl-0">{{ entry.stderr }}</pre>
                <div v-if="!entry.stdout && !entry.stderr" class="text-slate-500 text-[11px]">(无输出)</div>
              </template>
            </div>

            <div v-if="runningCommand" class="text-amber-300 text-[11.5px] animate-pulse">
              正在执行远程命令…
            </div>
          </div>

          <!-- 底部命令输入提示行 -->
          <div
            class="px-3.5 py-2.5 bg-slate-900 border-t border-slate-800 flex items-center gap-2 font-mono text-xs"
            @click.stop
          >
            <span class="text-emerald-400 font-semibold shrink-0 select-none">{{ terminalPromptLabel }}</span>
            <input
              ref="terminalInputRef"
              v-model="remoteCommand"
              type="text"
              class="flex-1 bg-transparent border-0 outline-none text-slate-100 placeholder-slate-500 text-xs font-mono"
              placeholder="输入 Linux 命令按回车执行（如 ls -la、cd /opt、docker ps、clear）"
              :disabled="!selectedExecHost || runningCommand"
              @keyup.enter="handleRunRemoteCommand"
              @keydown="handleTerminalKeydown"
            />
            <el-button
              size="small"
              type="primary"
              :loading="runningCommand"
              :icon="Check"
              :disabled="!selectedExecHost || !remoteCommand.trim()"
              @click="handleRunRemoteCommand"
            >
              发送
            </el-button>
          </div>
        </div>
      </SshTerminalPane>

      <!-- Tab 3: 一键部署项目 -->
      <div v-else-if="activeTab === 'deploy'" class="space-y-3.5 max-h-[62vh] overflow-y-auto pr-1">
        <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
          <div>
            <label class="block text-xs font-medium text-slate-600 mb-1">目标 SSH 主机</label>
            <el-select v-model="selectedDeployHostId" placeholder="请选择目标服务器" class="w-full">
              <el-option
                v-for="h in hosts"
                :key="h.id"
                :label="`${h.name} (${h.username}@${h.host}:${h.port})`"
                :value="h.id"
              />
            </el-select>
          </div>
          <div>
            <label class="block text-xs font-medium text-slate-600 mb-1">远程部署目录</label>
            <el-input v-model="deployRemoteDir" placeholder="/opt/apps/my-project" />
          </div>
        </div>

        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">本地项目目录</label>
          <div class="flex gap-2">
            <el-input v-model="deployLocalDir" placeholder="/Users/ls/code/my-project" />
            <el-button :icon="FolderOpened" @click="pickDeployLocalDir">选择目录</el-button>
          </div>
        </div>

        <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
          <div>
            <label class="block text-xs font-medium text-slate-600 mb-1">排除规则（逗号分隔，自动跳过大目录）</label>
            <el-input v-model="deployExcludesText" placeholder="node_modules, .git, target" />
          </div>
          <div>
            <label class="block text-xs font-medium text-slate-600 mb-1">部署后远程执行命令（可选）</label>
            <el-input v-model="deployPostCmd" placeholder="例如：docker compose up -d --build 或 pm2 reload all" />
          </div>
        </div>

        <div class="rounded-xl bg-slate-900 text-slate-100 p-3 space-y-1.5">
          <div class="text-[11px] text-slate-400 flex flex-wrap items-center justify-between gap-2">
            <span>执行命令预览（Unix 使用 rsync+ssh，Windows 自动切换 tar+ssh）</span>
            <div class="flex items-center gap-1.5">
              <el-button size="small" plain :disabled="deploying" @click="pushDeployToRemoteApproval">
                推送跨端审批
              </el-button>
              <el-button size="small" type="primary" :loading="deploying" :icon="Upload" @click="handleRunDeploy">
                {{ deploying ? '部署中…' : '立即执行部署' }}
              </el-button>
            </div>
          </div>
          <pre class="text-[11.5px] font-mono whitespace-pre-wrap break-all m-0 leading-relaxed text-slate-200">{{ deployCommandPreview }}</pre>
        </div>

        <div v-if="deploySteps.length || deployOutput" class="rounded-xl border border-slate-200 bg-slate-50 p-3 space-y-2">
          <div class="text-xs font-semibold text-[#1F2937]">部署输出日志</div>
          <ul v-if="deploySteps.length" class="space-y-1 text-xs text-slate-700 m-0 pl-4 list-disc">
            <li v-for="(s, idx) in deploySteps" :key="idx">{{ s }}</li>
          </ul>
          <pre v-if="deployOutput" class="max-h-44 overflow-y-auto rounded-lg bg-white border border-slate-200 p-2.5 text-[11px] font-mono text-slate-700 whitespace-pre-wrap m-0">{{ deployOutput }}</pre>
        </div>

        <div v-if="deployHistory.length" class="space-y-1.5 pt-2 border-t border-slate-100">
          <div class="text-xs font-semibold text-slate-700">最近部署记录</div>
          <div class="space-y-1.5">
            <div
              v-for="item in deployHistory.slice(0, 6)"
              :key="item.id"
              class="rounded-lg border border-slate-200/80 bg-white px-3 py-2 flex items-center justify-between gap-2 text-xs"
            >
              <div class="min-w-0 truncate">
                <span class="font-semibold text-[#1F2937]">{{ item.hostName }}</span>
                <span class="text-slate-400 mx-1.5">→</span>
                <span class="font-mono text-slate-600">{{ item.remoteDir }}</span>
              </div>
              <div class="flex items-center gap-2 shrink-0">
                <span
                  class="px-1.5 py-0.5 rounded text-[10.5px] font-medium"
                  :class="item.success ? 'bg-emerald-50 text-emerald-700' : 'bg-rose-50 text-rose-700'"
                >
                  {{ item.success ? '成功' : '失败' }}
                </span>
                <span class="text-[11px] text-slate-400">{{ item.elapsedMs }}ms</span>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- Tab 4: 远程文件浏览与单文件上传 -->
      <SshFileBrowserPane v-else container-class="space-y-3">
        <div class="flex flex-wrap items-center gap-2 rounded-xl border border-slate-200 bg-slate-50 px-3 py-2">
          <el-select v-model="selectedFilesHostId" placeholder="选择 SSH 主机" size="small" class="w-56">
            <el-option
              v-for="h in hosts"
              :key="h.id"
              :label="`${h.name} (${h.username}@${h.host})`"
              :value="h.id"
            />
          </el-select>
          <el-input
            v-model="remoteBrowsePath"
            size="small"
            class="flex-1 min-w-[200px]"
            placeholder="远程路径，如 /opt/apps 或 ~"
            @keyup.enter="loadRemoteDirectory()"
          />
          <el-button size="small" plain @click="goRemoteParentDir">上级目录</el-button>
          <el-button size="small" type="primary" :loading="remoteFilesLoading" @click="loadRemoteDirectory()">
            加载目录
          </el-button>
        </div>

        <div class="flex items-center gap-2">
          <el-input
            v-model="uploadLocalPath"
            size="small"
            placeholder="输入本地文件绝对路径，点击右侧上传到当前远程目录"
          />
          <el-button
            size="small"
            plain
            :icon="Upload"
            :loading="uploadingRemoteFile"
            :disabled="!selectedFilesHost || !uploadLocalPath.trim()"
            @click="handleUploadSingleFile"
          >
            上传单文件
          </el-button>
        </div>

        <div class="grid grid-cols-1 md:grid-cols-2 gap-3 h-[340px]">
          <div class="rounded-xl border border-slate-200 bg-white overflow-hidden flex flex-col">
            <div class="px-3 py-2 bg-slate-50 border-b border-slate-200 text-xs font-semibold text-slate-700 flex items-center justify-between">
              <span class="truncate font-mono">{{ remoteBrowsePath || '~' }}</span>
              <span class="text-[11px] font-normal text-slate-500">{{ remoteFilesEntries.length }} 项</span>
            </div>
            <div class="flex-1 overflow-y-auto divide-y divide-slate-100">
              <div v-if="remoteFilesEntries.length === 0" class="p-6 text-center text-xs text-slate-400">
                点击「加载目录」查看远程服务器文件
              </div>
              <button
                v-for="entry in remoteFilesEntries"
                :key="entry.name"
                type="button"
                class="w-full px-3 py-2 text-left flex items-center justify-between gap-2 text-xs hover:bg-slate-50 transition cursor-pointer"
                @click="openRemoteEntry(entry)"
              >
                <div class="flex items-center gap-2 min-w-0">
                  <span class="text-[10.5px] px-1.5 py-0.5 rounded" :class="entry.isDir ? 'bg-sky-50 text-sky-700' : 'bg-slate-100 text-slate-600'">
                    {{ entry.isDir ? 'DIR' : 'FILE' }}
                  </span>
                  <span class="font-mono text-slate-800 truncate">{{ entry.name }}</span>
                </div>
                <span class="text-[10.5px] font-mono text-slate-400 shrink-0">{{ entry.isDir ? '' : `${entry.size} B` }}</span>
              </button>
            </div>
          </div>

          <div class="rounded-xl border border-slate-200 bg-white overflow-hidden flex flex-col">
            <div class="px-3 py-2 bg-slate-50 border-b border-slate-200 text-xs font-semibold text-slate-700 flex items-center justify-between gap-2">
              <span class="truncate font-mono">{{ remotePreviewPath || '文件内容预览' }}</span>
              <span v-if="remotePreviewTruncated" class="text-[10.5px] text-amber-700 shrink-0">已截断</span>
            </div>
            <div class="flex-1 overflow-auto p-3 bg-[#0F172A] text-slate-200 font-mono text-[11.5px] leading-relaxed">
              <div v-if="remotePreviewLoading" class="text-slate-400">读取远程文件中…</div>
              <pre v-else-if="remotePreviewContent" class="m-0 whitespace-pre-wrap break-words">{{ remotePreviewContent }}</pre>
              <div v-else class="text-slate-400">点击左侧任意文本文件即可安全预览（敏感密钥文件自动拦截）</div>
            </div>
          </div>
        </div>
      </SshFileBrowserPane>
    </div>

    <!-- 新增/编辑主机子弹窗 -->
    <SshHostFormDialog
      v-model:visible="hostEditorVisible"
      :host-form="hostForm"
      v-model:quick-parse-input="quickParseInput"
      @apply-quick-parse="applyQuickParse"
      @save="saveHost"
    />
  </el-dialog>
</template>
