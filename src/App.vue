<script setup lang="ts">
import { computed, markRaw, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ArrowDown,
  ArrowRight,
  ChatDotRound,
  Connection,
  Cpu,
  Document,
  Expand,
  Fold,
  Folder,
  FolderOpened,
  Grid,
  MagicStick,
  Microphone,
  MoreFilled,
  Plus,
  Reading,
  Search,
  Setting,
  Star,
  Suitcase,
} from '@element-plus/icons-vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  tauriApi,
  type UpdateCheckResult,
  type UpdateDownloadProgress,
} from './api/tauri';
import { useAiProviderStore } from './utils/aiProviderStore';
import { useStealthStore } from './utils/stealthStore';
import { now } from './utils/training';
import {
  createProject,
  deleteProject,
  loadProjects,
  updateProject,
  type ProjectRecord,
} from './utils/projectStore';
import {
  createGeneralSession,
  createProjectSession,
  DEFAULT_ASSISTANT_GREETING,
  GENERAL_CHAT_NAMESPACE,
  loadGeneralSessions,
  loadProjectSessions,
  projectChatNamespace,
} from './utils/assistantStore';
import {
  deleteChatSession,
  renameChatSession,
  type ChatSessionRecord,
} from './utils/resumeChatHistory';
import { usePluginStore, type PluginId } from './utils/pluginStore';
import SettingsModal, { type SettingsTabKey } from './components/SettingsModal.vue';
import PluginCenterModal from './components/PluginCenterModal.vue';
import MemorySkillsModal from './components/MemorySkillsModal.vue';
import SshManagerModal from './components/SshManagerModal.vue';
import ThemeCustomizerModal from './components/ThemeCustomizerModal.vue';
import DesktopPet from './components/DesktopPet.vue';
import RemoteApprovalBar from './components/RemoteApprovalBar.vue';
import ImBridgeModal from './components/ImBridgeModal.vue';
import CommandPaletteModal from './components/CommandPaletteModal.vue';
import { loadPetConfig, savePetConfig } from './utils/petStore';
import AssistantWorkspaceView from './views/AssistantWorkspaceView.vue';
import KnowledgeView from './views/KnowledgeView.vue';
import ResumeView from './views/ResumeView.vue';
import InterviewHubView, { type InterviewSubTab } from './views/InterviewHubView.vue';
import QuestionHubView, { type QuestionSubTab } from './views/QuestionHubView.vue';
import JobsView from './views/JobsView.vue';
import InterviewView from './views/InterviewView.vue';

type AppViewKey = 'assistant' | 'knowledge' | 'resume' | 'hall' | 'jobs' | 'library' | 'interview';

const SIDEBAR_COLLAPSED_KEY = 'mianshi.sidebar.collapsed';
const EXPANDED_PROJECTS_KEY = 'mianshi.sidebar.expandedProjects';

function readInitialSidebarCollapsed(): boolean {
  try {
    return typeof localStorage !== 'undefined' && localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === '1';
  } catch {
    return false;
  }
}

function readExpandedProjectIds(): string[] {
  try {
    const raw = typeof localStorage !== 'undefined' ? localStorage.getItem(EXPANDED_PROJECTS_KEY) : null;
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((x) => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

const sidebarCollapsed = ref(readInitialSidebarCollapsed());
const mobileSidebarOpen = ref(false);
const commandPaletteVisible = ref(false);
const toolboxPopoverVisible = ref(false);
const settingsVisible = ref(false);
const settingsInitialTab = ref<SettingsTabKey>('model');
const pluginCenterVisible = ref(false);
const memoryHubVisible = ref(false);
const memoryHubInitialTab = ref<'memory' | 'skills' | 'mcp' | 'agents'>('memory');
const sshModalVisible = ref(false);
const sshModalInitialTab = ref<'hosts' | 'deploy' | 'exec' | 'files'>('hosts');
const themeModalVisible = ref(false);
const imModalVisible = ref(false);
const petVisible = ref(loadPetConfig().enabled);
const pendingBrowserRequest = ref<{ nonce: number; url?: string } | null>(null);

function handleGlobalKeydown(e: KeyboardEvent) {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    commandPaletteVisible.value = !commandPaletteVisible.value;
  }
}

function handleOpenSsh(payload?: { deploy?: boolean }) {
  sshModalInitialTab.value = payload?.deploy ? 'deploy' : 'hosts';
  sshModalVisible.value = true;
}

function handleOpenIm() {
  imModalVisible.value = true;
}

function handleOpenBuiltinBrowser(url?: string) {
  pendingBrowserRequest.value = { nonce: Date.now() + Math.random(), url: url || '' };
  activeView.value = 'assistant';
}

function handleBrowserRequestHandled(nonce: number) {
  if (pendingBrowserRequest.value?.nonce === nonce) {
    pendingBrowserRequest.value = null;
  }
}

function handleOpenTheme() {
  themeModalVisible.value = true;
}

function handleTogglePet(force?: boolean) {
  const next = typeof force === 'boolean' ? force : !petVisible.value;
  petVisible.value = next;
  savePetConfig({ enabled: next });
}

function notifyCatalogsUpdated() {
  window.dispatchEvent(new CustomEvent('devnote:catalogs-updated'));
}

const { updateProxyMode, updateCustomProxy } = useStealthStore();
const { activeProvider, refreshProviders } = useAiProviderStore();
const { enabledPlugins, isEnabled: isPluginEnabled } = usePluginStore();

const enabledPluginIds = computed<PluginId[]>(() => enabledPlugins.value.map((p) => p.id));

// Active view & conversation state
const activeView = ref<AppViewKey>('assistant');
const projects = ref<ProjectRecord[]>([]);
const generalSessions = ref<ChatSessionRecord[]>([]);
const projectSessionsMap = ref<Record<string, ChatSessionRecord[]>>({});
const expandedProjectIds = ref<string[]>(readExpandedProjectIds());

const activeProjectId = ref<string | null>(null);
const activeChatSessionId = ref<string>('');
const activeProjectDir = computed(() => {
  if (!activeProjectId.value) return '';
  return projects.value.find((p) => p.id === activeProjectId.value)?.projectDir || '';
});
const activeProjectName = computed(() => {
  if (!activeProjectId.value) return '';
  return projects.value.find((p) => p.id === activeProjectId.value)?.name || '';
});
const currentScopeSessions = computed<ChatSessionRecord[]>(() => {
  if (activeProjectId.value) {
    return projectSessionsMap.value[activeProjectId.value] || [];
  }
  return generalSessions.value;
});

// Create project dialog state
const createProjectDialogVisible = ref(false);
const newProjectName = ref('');
const newProjectDir = ref('');
const newProjectDesc = ref('');

// Plugin-specific state (only active when corresponding plugin is enabled)
const focused = ref(false);
const interviewSubTab = ref<InterviewSubTab>('hall');
const questionSubTab = ref<QuestionSubTab>('practice');
const activeInterviewSessionId = ref<number | null>(null);
const finishedInterviewSessionId = ref<number | null>(null);
const incomingCard = ref<{ question: string; answer: string }>();
const focusQuestion = ref('');
const presetResumeText = ref('');
const presetCandidateName = ref('');

// Update check state
const appVersion = ref('1.1.0');
const checkingUpdate = ref(false);
const downloadingUpdate = ref(false);
const updateDialogVisible = ref(false);
const updateInfo = ref<UpdateCheckResult | null>(null);
const downloadProgress = ref<UpdateDownloadProgress>({ downloaded: 0, total: 0, percent: 0 });
let unlistenProgress: UnlistenFn | null = null;

function persistExpandedProjects() {
  try {
    localStorage.setItem(EXPANDED_PROJECTS_KEY, JSON.stringify(expandedProjectIds.value));
  } catch {
    // ignore
  }
}

function refreshSidebarData() {
  const loadedProjects = loadProjects();
  projects.value = loadedProjects;

  const map: Record<string, ChatSessionRecord[]> = {};
  for (const p of loadedProjects) {
    map[p.id] = loadProjectSessions(p.id).sessions;
  }
  projectSessionsMap.value = map;

  const genState = loadGeneralSessions();
  generalSessions.value = genState.sessions;

  // Ensure a valid active session exists
  if (activeProjectId.value) {
    const pSessions = map[activeProjectId.value] || [];
    if (!loadedProjects.some((p) => p.id === activeProjectId.value)) {
      activeProjectId.value = null;
      activeChatSessionId.value = genState.sessions[0]?.id || createGeneralSession().activeSessionId;
      generalSessions.value = loadGeneralSessions().sessions;
    } else if (!pSessions.some((s) => s.id === activeChatSessionId.value)) {
      const nextId = pSessions[0]?.id || createProjectSession(activeProjectId.value).activeSessionId;
      activeChatSessionId.value = nextId;
      projectSessionsMap.value = {
        ...projectSessionsMap.value,
        [activeProjectId.value]: loadProjectSessions(activeProjectId.value).sessions,
      };
    }
  } else {
    if (!genState.sessions.length) {
      const created = createGeneralSession();
      generalSessions.value = created.sessions;
      activeChatSessionId.value = created.activeSessionId;
    } else if (!genState.sessions.some((s) => s.id === activeChatSessionId.value)) {
      activeChatSessionId.value = genState.activeSessionId || genState.sessions[0].id;
    }
  }
}

function toggleSidebar() {
  sidebarCollapsed.value = !sidebarCollapsed.value;
  try {
    localStorage.setItem(SIDEBAR_COLLAPSED_KEY, sidebarCollapsed.value ? '1' : '0');
  } catch {
    // ignore
  }
}

function isProjectExpanded(projectId: string): boolean {
  return expandedProjectIds.value.includes(projectId);
}

function toggleProjectExpand(projectId: string) {
  if (isProjectExpanded(projectId)) {
    expandedProjectIds.value = expandedProjectIds.value.filter((id) => id !== projectId);
  } else {
    expandedProjectIds.value = [...expandedProjectIds.value, projectId];
  }
  persistExpandedProjects();
}

function selectGeneralSession(sessionId: string) {
  activeProjectId.value = null;
  activeChatSessionId.value = sessionId;
  activeView.value = 'assistant';
  mobileSidebarOpen.value = false;
}

function selectProjectSession(projectId: string, sessionId: string) {
  activeProjectId.value = projectId;
  activeChatSessionId.value = sessionId;
  activeView.value = 'assistant';
  mobileSidebarOpen.value = false;
  if (!isProjectExpanded(projectId)) {
    expandedProjectIds.value = [...expandedProjectIds.value, projectId];
    persistExpandedProjects();
  }
}

function handleProjectHeaderClick(project: ProjectRecord) {
  const wasExpanded = isProjectExpanded(project.id);
  toggleProjectExpand(project.id);
  if (!wasExpanded) {
    const list = projectSessionsMap.value[project.id] || loadProjectSessions(project.id).sessions;
    const nextId = list[0]?.id || createProjectSession(project.id).activeSessionId;
    projectSessionsMap.value = {
      ...projectSessionsMap.value,
      [project.id]: loadProjectSessions(project.id).sessions,
    };
    activeProjectId.value = project.id;
    activeChatSessionId.value = nextId;
    activeView.value = 'assistant';
  }
}

function handleNewGeneralChat() {
  const created = createGeneralSession();
  generalSessions.value = created.sessions;
  activeProjectId.value = null;
  activeChatSessionId.value = created.activeSessionId;
  activeView.value = 'assistant';
}

function handleNewProjectChat(projectId: string) {
  const created = createProjectSession(projectId);
  projectSessionsMap.value = {
    ...projectSessionsMap.value,
    [projectId]: created.sessions,
  };
  if (!isProjectExpanded(projectId)) {
    expandedProjectIds.value = [...expandedProjectIds.value, projectId];
    persistExpandedProjects();
  }
  activeProjectId.value = projectId;
  activeChatSessionId.value = created.activeSessionId;
  activeView.value = 'assistant';
}

function handleSwitchProjectByCommand(projectId: string | null) {
  if (!projectId) {
    activeProjectId.value = null;
    const list = loadGeneralSessions().sessions;
    generalSessions.value = list;
    activeChatSessionId.value = list[0]?.id || createGeneralSession().activeSessionId;
    activeView.value = 'assistant';
    return;
  }
  const list = projectSessionsMap.value[projectId] || loadProjectSessions(projectId).sessions;
  const nextId = list[0]?.id || createProjectSession(projectId).activeSessionId;
  projectSessionsMap.value = {
    ...projectSessionsMap.value,
    [projectId]: loadProjectSessions(projectId).sessions,
  };
  selectProjectSession(projectId, nextId);
}

function handleSwitchSessionByCommand(sessionId: string) {
  if (!sessionId) return;
  if (activeProjectId.value) {
    selectProjectSession(activeProjectId.value, sessionId);
  } else {
    selectGeneralSession(sessionId);
  }
}

function handleNewSessionByCommand(title?: string) {
  if (activeProjectId.value) {
    const created = createProjectSession(activeProjectId.value);
    if (title?.trim()) {
      renameChatSession(projectChatNamespace(activeProjectId.value), created.activeSessionId, title.trim(), DEFAULT_ASSISTANT_GREETING);
    }
    refreshSidebarData();
    selectProjectSession(activeProjectId.value, created.activeSessionId);
  } else {
    const created = createGeneralSession();
    if (title?.trim()) {
      renameChatSession(GENERAL_CHAT_NAMESPACE, created.activeSessionId, title.trim(), DEFAULT_ASSISTANT_GREETING);
    }
    refreshSidebarData();
    selectGeneralSession(created.activeSessionId);
  }
}

async function handleRenameSession(namespace: string, session: ChatSessionRecord) {
  try {
    const res = await ElMessageBox.prompt('请输入新的对话标题', '重命名对话', {
      inputValue: session.title,
      confirmButtonText: '保存',
      cancelButtonText: '取消',
      inputValidator: (v) => (v && v.trim() ? true : '标题不能为空'),
    });
    const nextTitle = (res as { value: string }).value.trim();
    renameChatSession(namespace, session.id, nextTitle, DEFAULT_ASSISTANT_GREETING);
    refreshSidebarData();
  } catch {
    // cancelled
  }
}

async function handleDeleteSession(namespace: string, session: ChatSessionRecord) {
  try {
    await ElMessageBox.confirm(`确定删除对话「${session.title}」吗？此操作不可撤销。`, '删除对话', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
    });
    deleteChatSession(namespace, session.id, DEFAULT_ASSISTANT_GREETING);
    refreshSidebarData();
    ElMessage.success('已删除对话');
  } catch {
    // cancelled
  }
}

function openCreateProjectDialog() {
  newProjectName.value = '';
  newProjectDir.value = '';
  newProjectDesc.value = '';
  createProjectDialogVisible.value = true;
}

async function handlePickNewProjectDir() {
  try {
    const dir = await tauriApi.pickDirectory();
    if (dir) {
      newProjectDir.value = dir;
      if (!newProjectName.value.trim()) {
        const seg = dir.replace(/\\/g, '/').split('/').filter(Boolean).pop();
        if (seg) newProjectName.value = seg;
      }
    }
  } catch {
    ElMessage.info('请直接手动粘贴本地项目绝对路径');
  }
}

function confirmCreateProject() {
  const name = newProjectName.value.trim();
  if (!name) {
    ElMessage.warning('请填写项目名称');
    return;
  }
  const created = createProject({
    name,
    projectDir: newProjectDir.value.trim(),
    description: newProjectDesc.value.trim(),
  });
  const firstState = createProjectSession(created.id);
  if (!expandedProjectIds.value.includes(created.id)) {
    expandedProjectIds.value = [created.id, ...expandedProjectIds.value];
    persistExpandedProjects();
  }
  createProjectDialogVisible.value = false;
  refreshSidebarData();
  activeProjectId.value = created.id;
  activeChatSessionId.value = firstState.activeSessionId;
  activeView.value = 'assistant';
  ElMessage.success(`已创建项目「${created.name}」`);
}

async function handleRenameProject(project: ProjectRecord) {
  try {
    const res = await ElMessageBox.prompt('请输入新的项目名称', '重命名项目', {
      inputValue: project.name,
      confirmButtonText: '保存',
      cancelButtonText: '取消',
      inputValidator: (v) => (v && v.trim() ? true : '项目名称不能为空'),
    });
    const nextName = (res as { value: string }).value.trim();
    updateProject(project.id, { name: nextName });
    refreshSidebarData();
  } catch {
    // cancelled
  }
}

async function handleDeleteProject(project: ProjectRecord) {
  try {
    await ElMessageBox.confirm(
      `确定删除项目「${project.name}」及其项目文档吗？已沉淀到资料库的副本不会受影响。`,
      '删除项目',
      {
        type: 'warning',
        confirmButtonText: '确认删除',
        cancelButtonText: '取消',
      },
    );
    deleteProject(project.id);
    expandedProjectIds.value = expandedProjectIds.value.filter((id) => id !== project.id);
    persistExpandedProjects();
    if (activeProjectId.value === project.id) {
      activeProjectId.value = null;
    }
    refreshSidebarData();
    ElMessage.success(`已删除项目「${project.name}」`);
  } catch {
    // cancelled
  }
}

// Plugin navigation & safe fallback on disable
const PLUGIN_NAV_META: Record<PluginId, { label: string; view: AppViewKey; icon: Component }> = {
  'resume-studio': { label: '简历中心', view: 'resume', icon: markRaw(Document) },
  'mock-interview': { label: '模拟面试', view: 'hall', icon: markRaw(Microphone) },
  'knowledge-review': { label: '知识巩固', view: 'library', icon: markRaw(Reading) },
};

function openPluginView(pluginId: PluginId) {
  if (!isPluginEnabled(pluginId)) {
    ElMessage.info('该插件尚未启用，可在左下角「插件中心」开启');
    pluginCenterVisible.value = true;
    return;
  }
  activeView.value = PLUGIN_NAV_META[pluginId].view;
}

function handlePluginToggled(payload: { id: PluginId; enabled: boolean }) {
  if (payload.enabled) return;
  if (payload.id === 'resume-studio' && activeView.value === 'resume') {
    activeView.value = 'assistant';
  } else if (
    payload.id === 'mock-interview' &&
    (activeView.value === 'hall' || activeView.value === 'jobs' || activeView.value === 'interview')
  ) {
    activeView.value = 'assistant';
  } else if (payload.id === 'knowledge-review' && activeView.value === 'library') {
    activeView.value = 'assistant';
  }
}

watch(
  enabledPluginIds,
  (ids) => {
    const set = new Set(ids);
    if (activeView.value === 'resume' && !set.has('resume-studio')) {
      activeView.value = 'assistant';
    } else if (
      (activeView.value === 'hall' || activeView.value === 'jobs' || activeView.value === 'interview') &&
      !set.has('mock-interview')
    ) {
      activeView.value = 'assistant';
    } else if (activeView.value === 'library' && !set.has('knowledge-review')) {
      activeView.value = 'assistant';
    }
  },
  { immediate: true },
);

function openSettings(tab: SettingsTabKey = 'model') {
  settingsInitialTab.value = tab;
  settingsVisible.value = true;
}

function handleGoTab(tab: string) {
  if (tab === 'ai-settings') {
    openSettings('model');
    return;
  }
  if (tab === 'resume' && isPluginEnabled('resume-studio')) {
    activeView.value = 'resume';
  } else if ((tab === 'hall' || tab === 'jobs') && isPluginEnabled('mock-interview')) {
    activeView.value = tab;
  } else if (tab === 'library' && isPluginEnabled('knowledge-review')) {
    activeView.value = 'library';
  } else if (tab === 'knowledge') {
    activeView.value = 'knowledge';
  } else {
    activeView.value = 'assistant';
  }
}

function collectCard(question: string, answer: string) {
  incomingCard.value = { question, answer };
  if (isPluginEnabled('knowledge-review')) {
    questionSubTab.value = 'practice';
    activeView.value = 'library';
  } else {
    ElMessage.success('已收藏要点（在「插件中心」启用「知识巩固」插件即可进入刷题复习）');
  }
}

function practiceFocus(text: string) {
  focusQuestion.value = text;
  if (isPluginEnabled('mock-interview')) {
    interviewSubTab.value = 'hall';
    activeView.value = 'hall';
  }
}

function showReport() {
  finishedInterviewSessionId.value = activeInterviewSessionId.value;
  activeInterviewSessionId.value = null;
  interviewSubTab.value = 'history';
  activeView.value = isPluginEnabled('mock-interview') ? 'hall' : 'assistant';
}

function openInterviewSession(sessionId: number) {
  activeInterviewSessionId.value = sessionId;
  activeView.value = 'interview';
}

function launchFromResume(payload: { candidateName: string; resumeText: string }) {
  focusQuestion.value = '';
  presetCandidateName.value = payload.candidateName;
  presetResumeText.value = payload.resumeText;
  if (isPluginEnabled('mock-interview')) {
    interviewSubTab.value = 'hall';
    activeView.value = 'hall';
  } else {
    ElMessage.info('请先在「插件中心」启用「模拟面试」插件');
    pluginCenterVisible.value = true;
  }
}

async function refreshActiveProvider() {
  try {
    await refreshProviders();
  } catch {
    // ignore
  }
}

function providerTypeLabel(t?: string): string {
  const map: Record<string, string> = {
    openai_api: '加密 API',
    claude_code: 'Claude Code',
    codex: 'Codex CLI',
    pi: 'Pi Agent',
    custom_cli: '自定义 CLI',
  };
  return (t && map[t]) || '未配置';
}

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return '未知大小';
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

async function checkForUpdates(silent = false) {
  if (checkingUpdate.value) return;
  checkingUpdate.value = true;
  try {
    const res = await tauriApi.checkGithubUpdate(
      updateProxyMode.value,
      updateCustomProxy.value.trim() || undefined,
    );
    updateInfo.value = res;
    if (res.hasUpdate) {
      updateDialogVisible.value = true;
    } else if (!silent) {
      ElMessage.success(`当前已是最新版本 v${res.currentVersion}`);
    }
  } catch (err) {
    if (!silent) {
      ElMessage.warning(String(err));
    }
  } finally {
    checkingUpdate.value = false;
  }
}

async function startDownloadUpdate() {
  if (!updateInfo.value || downloadingUpdate.value) return;
  if (!updateInfo.value.downloadUrl) {
    await openReleasePage();
    return;
  }
  downloadingUpdate.value = true;
  downloadProgress.value = { downloaded: 0, total: updateInfo.value.assetSize || 0, percent: 0 };
  try {
    const savedPath = await tauriApi.downloadAndInstallUpdate(
      updateInfo.value.downloadUrl,
      updateInfo.value.assetName || `DevNoteStudio-${updateInfo.value.latestVersion}`,
      updateProxyMode.value,
      updateCustomProxy.value.trim() || undefined,
    );
    ElMessage.success(`安装包已下载并启动安装：${savedPath}`);
    updateDialogVisible.value = false;
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    downloadingUpdate.value = false;
  }
}

async function openReleasePage() {
  const url = updateInfo.value?.releaseUrl;
  if (!url) return;
  try {
    await tauriApi.openExternalUrl(url);
  } catch (err) {
    ElMessage.error(String(err));
  }
}

let clockTimer: number;
let kvSyncTimer: number;

function collectWorkspaceKv(): Record<string, string> {
  const out: Record<string, string> = {};
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k && (k.startsWith('mianshi.') || k.startsWith('devnote.'))) {
        const v = localStorage.getItem(k);
        if (v !== null) out[k] = v;
      }
    }
  } catch {
    // ignore
  }
  return out;
}

function handleStorageSync() {
  refreshSidebarData();
}

onMounted(async () => {
  refreshSidebarData();
  window.addEventListener('storage', handleStorageSync);
  window.addEventListener('keydown', handleGlobalKeydown);
  clockTimer = window.setInterval(() => (now.value = Date.now()), 30000);

  // 桌面端 <-> 浏览器工作区数据双向同步
  try {
    if (tauriApi.isTauriRuntime()) {
      await tauriApi.syncWebKvSet(collectWorkspaceKv());
      if (localStorage.getItem('devnote.web.enabled') === '1') {
        const savedPort = Number(localStorage.getItem('devnote.web.port') || 19420) || 19420;
        const savedLan = localStorage.getItem('devnote.web.allowLan') === '1';
        void tauriApi.startWebServer(savedPort, savedLan).catch(() => {});
      }
    } else {
      const remoteKv = await tauriApi.syncWebKvGet();
      let changed = false;
      for (const [k, v] of Object.entries(remoteKv)) {
        if (localStorage.getItem(k) !== v) {
          localStorage.setItem(k, v);
          changed = true;
        }
      }
      if (changed) {
        refreshSidebarData();
        window.dispatchEvent(new Event('storage'));
      }
    }
  } catch {
    // ignore sync errors
  }

  kvSyncTimer = window.setInterval(() => {
    void tauriApi.syncWebKvSet(collectWorkspaceKv()).catch(() => {});
  }, 15000);

  await refreshActiveProvider();
  try {
    appVersion.value = await tauriApi.getAppVersion();
    unlistenProgress = await tauriApi.onUpdateDownloadProgress((p) => {
      downloadProgress.value = p;
    });
  } catch {
    // 非 Tauri 环境忽略
  }
  if (tauriApi.isTauriRuntime()) {
    window.setTimeout(() => {
      void checkForUpdates(true);
    }, 2500);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener('storage', handleStorageSync);
  window.removeEventListener('keydown', handleGlobalKeydown);
  clearInterval(clockTimer);
  clearInterval(kvSyncTimer);
  if (unlistenProgress) {
    unlistenProgress();
    unlistenProgress = null;
  }
});
</script>

<template>
  <div class="h-screen w-screen flex overflow-hidden bg-[#F7F8FA] text-[#1F2937] select-none relative">
    <!-- 移动端抽屉遮罩 -->
    <div
      v-if="mobileSidebarOpen"
      class="fixed inset-0 bg-slate-900/35 z-30 md:hidden"
      @click="mobileSidebarOpen = false"
    />

    <!-- DeepSeek 风格左侧极简侧边栏（248px，支持一键收缩 & 移动端抽屉） -->
    <aside
      v-show="!focused || activeView !== 'library' || questionSubTab !== 'practice'"
      class="shrink-0 bg-[#F7F8FA] border-r border-slate-200/80 flex flex-col h-full transition-[width,transform] duration-200 fixed md:static inset-y-0 left-0 z-40 md:z-auto"
      :class="[
        sidebarCollapsed ? 'w-[64px]' : 'w-[248px]',
        mobileSidebarOpen ? 'translate-x-0 shadow-xl md:shadow-none' : '-translate-x-full md:translate-x-0',
      ]"
    >
      <!-- 顶部 Brand + 折叠 + 新建对话 + 快捷跳转 -->
      <div
        class="pt-3 pb-2.5 border-b border-slate-200/60 shrink-0"
        :class="sidebarCollapsed ? 'px-2 flex flex-col items-center gap-2' : 'px-3 space-y-2'"
      >
        <div
          class="flex items-center"
          :class="sidebarCollapsed ? 'flex-col gap-2' : 'justify-between gap-2'"
        >
          <button
            type="button"
            class="flex items-center gap-2 min-w-0 cursor-pointer text-left"
            @click="activeView = 'assistant'; mobileSidebarOpen = false"
          >
            <div class="w-7 h-7 rounded-lg bg-[#336699] text-white flex items-center justify-center font-semibold text-xs shrink-0">
              D
            </div>
            <span v-if="!sidebarCollapsed" class="font-semibold text-[14px] text-[#1F2937] tracking-tight truncate">
              DevNote Studio
            </span>
          </button>

          <el-tooltip :content="sidebarCollapsed ? '展开侧栏' : '收起侧栏'" placement="right">
            <button
              type="button"
              class="w-7 h-7 rounded-lg flex items-center justify-center text-slate-500 hover:text-[#1F2937] hover:bg-slate-200/60 transition cursor-pointer shrink-0"
              @click="toggleSidebar"
            >
              <el-icon :size="15">
                <Expand v-if="sidebarCollapsed" />
                <Fold v-else />
              </el-icon>
            </button>
          </el-tooltip>
        </div>

        <div :class="sidebarCollapsed ? 'w-full flex flex-col gap-1.5' : 'flex items-center gap-1.5'">
          <el-tooltip content="新建对话" placement="right" :disabled="!sidebarCollapsed">
            <button
              type="button"
              class="flex-1 flex items-center justify-center gap-1.5 rounded-xl border border-slate-200 bg-white text-[#1F2937] hover:border-[#336699]/50 hover:bg-slate-50 transition cursor-pointer font-medium text-[13px] shadow-2xs"
              :class="sidebarCollapsed ? 'h-9 px-0 w-full' : 'h-9 px-3'"
              @click="handleNewGeneralChat(); mobileSidebarOpen = false"
            >
              <el-icon :size="15" class="text-[#336699]"><Plus /></el-icon>
              <span v-if="!sidebarCollapsed">新建对话</span>
            </button>
          </el-tooltip>

          <el-tooltip content="快速搜索项目、对话或工具 (⌘K)" placement="right">
            <button
              type="button"
              class="h-9 rounded-xl border border-slate-200 bg-white text-slate-500 hover:border-[#336699]/50 hover:text-[#336699] transition cursor-pointer flex items-center justify-center shrink-0"
              :class="sidebarCollapsed ? 'w-full' : 'w-9'"
              @click="commandPaletteVisible = true"
            >
              <el-icon :size="15"><Search /></el-icon>
            </button>
          </el-tooltip>
        </div>
      </div>

      <!-- 中部可滚动区：项目（文件夹多对话）+ 自由对话 -->
      <div v-if="!sidebarCollapsed" class="flex-1 min-h-0 overflow-y-auto px-2.5 py-2.5 space-y-4">
        <!-- 项目（文件夹）分组 -->
        <div>
          <div class="px-2 pb-1.5 flex items-center justify-between">
            <span class="text-[11px] font-semibold tracking-wider text-slate-500">项目</span>
            <el-tooltip content="新建项目" placement="top">
              <button
                type="button"
                class="inline-flex items-center gap-0.5 text-[11px] text-slate-500 hover:text-[#336699] px-1.5 py-0.5 rounded hover:bg-slate-200/60 transition cursor-pointer"
                @click="openCreateProjectDialog"
              >
                <el-icon :size="12"><Plus /></el-icon>
                <span>新建项目</span>
              </button>
            </el-tooltip>
          </div>

          <div v-if="projects.length === 0" class="px-2 py-2 text-[12px] text-slate-400">
            暂无项目，点击右上角新建
          </div>

          <div v-else class="space-y-0.5">
            <div v-for="proj in projects" :key="proj.id" class="space-y-0.5">
              <!-- 项目文件夹行 -->
              <div
                class="group flex items-center gap-1 rounded-lg px-2 py-1.5 text-[13px] transition cursor-pointer"
                :class="
                  activeView === 'assistant' && activeProjectId === proj.id
                    ? 'bg-slate-200/70 text-[#1F2937] font-medium'
                    : 'text-slate-700 hover:bg-slate-200/50'
                "
                @click="handleProjectHeaderClick(proj)"
              >
                <el-icon :size="12" class="text-slate-400 shrink-0">
                  <ArrowDown v-if="isProjectExpanded(proj.id)" />
                  <ArrowRight v-else />
                </el-icon>
                <el-icon :size="14" class="text-[#336699] shrink-0">
                  <FolderOpened v-if="isProjectExpanded(proj.id)" />
                  <Folder v-else />
                </el-icon>
                <span class="flex-1 min-w-0 truncate">{{ proj.name }}</span>

                <div class="flex items-center gap-0.5 opacity-0 group-hover:opacity-100 transition shrink-0" @click.stop>
                  <el-tooltip content="在项目中新建对话" placement="top">
                    <button
                      type="button"
                      class="w-5 h-5 rounded flex items-center justify-center text-slate-500 hover:text-[#336699] hover:bg-white transition cursor-pointer"
                      @click="handleNewProjectChat(proj.id)"
                    >
                      <el-icon :size="12"><Plus /></el-icon>
                    </button>
                  </el-tooltip>

                  <el-dropdown trigger="click" placement="bottom-end">
                    <button
                      type="button"
                      class="w-5 h-5 rounded flex items-center justify-center text-slate-500 hover:text-[#1F2937] hover:bg-white transition cursor-pointer"
                    >
                      <el-icon :size="12"><MoreFilled /></el-icon>
                    </button>
                    <template #dropdown>
                      <el-dropdown-menu>
                        <el-dropdown-item @click="handleNewProjectChat(proj.id)">新建项目对话</el-dropdown-item>
                        <el-dropdown-item @click="handleRenameProject(proj)">重命名项目</el-dropdown-item>
                        <el-dropdown-item divided @click="handleDeleteProject(proj)">
                          <span class="text-rose-600">删除项目</span>
                        </el-dropdown-item>
                      </el-dropdown-menu>
                    </template>
                  </el-dropdown>
                </div>
              </div>

              <!-- 项目内的多对话列表 -->
              <div v-if="isProjectExpanded(proj.id)" class="pl-5 space-y-0.5">
                <div
                  v-for="sess in (projectSessionsMap[proj.id] || [])"
                  :key="sess.id"
                  class="group flex items-center gap-1.5 rounded-lg px-2 py-1.5 text-[12.5px] transition cursor-pointer"
                  :class="
                    activeView === 'assistant' && activeProjectId === proj.id && activeChatSessionId === sess.id
                      ? 'bg-white text-[#1F2937] font-medium shadow-2xs ring-1 ring-slate-200/80'
                      : 'text-slate-600 hover:bg-slate-200/50 hover:text-[#1F2937]'
                  "
                  @click="selectProjectSession(proj.id, sess.id)"
                >
                  <el-icon :size="12" class="text-slate-400 shrink-0"><ChatDotRound /></el-icon>
                  <span class="flex-1 min-w-0 truncate">{{ sess.title }}</span>

                  <div class="opacity-0 group-hover:opacity-100 transition shrink-0" @click.stop>
                    <el-dropdown trigger="click" placement="bottom-end">
                      <button
                        type="button"
                        class="w-5 h-5 rounded flex items-center justify-center text-slate-400 hover:text-[#1F2937] hover:bg-slate-100 cursor-pointer"
                      >
                        <el-icon :size="12"><MoreFilled /></el-icon>
                      </button>
                      <template #dropdown>
                        <el-dropdown-menu>
                          <el-dropdown-item @click="handleRenameSession(projectChatNamespace(proj.id), sess)">
                            重命名
                          </el-dropdown-item>
                          <el-dropdown-item divided @click="handleDeleteSession(projectChatNamespace(proj.id), sess)">
                            <span class="text-rose-600">删除</span>
                          </el-dropdown-item>
                        </el-dropdown-menu>
                      </template>
                    </el-dropdown>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>

        <!-- 自由对话分组 -->
        <div>
          <div class="px-2 pb-1.5 flex items-center justify-between">
            <span class="text-[11px] font-semibold tracking-wider text-slate-500">自由对话</span>
          </div>

          <div class="space-y-0.5">
            <div
              v-for="sess in generalSessions"
              :key="sess.id"
              class="group flex items-center gap-1.5 rounded-lg px-2 py-1.5 text-[13px] transition cursor-pointer"
              :class="
                activeView === 'assistant' && activeProjectId === null && activeChatSessionId === sess.id
                  ? 'bg-white text-[#1F2937] font-medium shadow-2xs ring-1 ring-slate-200/80'
                  : 'text-slate-600 hover:bg-slate-200/50 hover:text-[#1F2937]'
              "
              @click="selectGeneralSession(sess.id)"
            >
              <el-icon :size="13" class="text-slate-400 shrink-0"><ChatDotRound /></el-icon>
              <span class="flex-1 min-w-0 truncate">{{ sess.title }}</span>

              <div class="opacity-0 group-hover:opacity-100 transition shrink-0" @click.stop>
                <el-dropdown trigger="click" placement="bottom-end">
                  <button
                    type="button"
                    class="w-5 h-5 rounded flex items-center justify-center text-slate-400 hover:text-[#1F2937] hover:bg-slate-100 cursor-pointer"
                  >
                    <el-icon :size="12"><MoreFilled /></el-icon>
                  </button>
                  <template #dropdown>
                    <el-dropdown-menu>
                      <el-dropdown-item @click="handleRenameSession(GENERAL_CHAT_NAMESPACE, sess)">
                        重命名
                      </el-dropdown-item>
                      <el-dropdown-item divided @click="handleDeleteSession(GENERAL_CHAT_NAMESPACE, sess)">
                        <span class="text-rose-600">删除</span>
                      </el-dropdown-item>
                    </el-dropdown-menu>
                  </template>
                </el-dropdown>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- 折叠态占位撑开 -->
      <div v-else class="flex-1" />

      <!-- 底部固定功能区：内置「资料库」+「插件中心」+ 动态已启用插件 + 设置 -->
      <div class="p-2 border-t border-slate-200/70 shrink-0 space-y-1 bg-[#F7F8FA]">
        <!-- 已启用插件入口（未启用时不渲染） -->
        <template v-if="enabledPlugins.length > 0">
          <div
            v-if="!sidebarCollapsed"
            class="px-2 pt-0.5 pb-0.5 text-[10px] font-semibold tracking-wider text-slate-400"
          >
            已启用插件
          </div>
          <el-tooltip
            v-for="plugin in enabledPlugins"
            :key="plugin.id"
            :content="plugin.name"
            placement="right"
            :disabled="!sidebarCollapsed"
          >
            <button
              type="button"
              class="w-full flex items-center rounded-lg text-[13px] transition cursor-pointer"
              :class="[
                sidebarCollapsed ? 'justify-center h-9 px-0' : 'gap-2.5 px-2.5 py-2',
                activeView === PLUGIN_NAV_META[plugin.id].view ||
                (plugin.id === 'mock-interview' && (activeView === 'jobs' || activeView === 'interview'))
                  ? 'bg-white text-[#1F2937] font-medium shadow-2xs ring-1 ring-slate-200/80'
                  : 'text-slate-600 hover:bg-slate-200/60 hover:text-[#1F2937]',
              ]"
              @click="openPluginView(plugin.id)"
            >
              <el-icon :size="15" class="text-[#336699] shrink-0">
                <component :is="PLUGIN_NAV_META[plugin.id].icon" />
              </el-icon>
              <span v-if="!sidebarCollapsed" class="truncate">{{ plugin.name }}</span>
            </button>
          </el-tooltip>

          <!-- 进行中的面试间快捷入口 -->
          <el-tooltip
            v-if="activeInterviewSessionId && isPluginEnabled('mock-interview')"
            :content="`面试间 #${activeInterviewSessionId}`"
            placement="right"
            :disabled="!sidebarCollapsed"
          >
            <button
              type="button"
              class="w-full flex items-center rounded-lg text-[12.5px] transition cursor-pointer border border-emerald-200 bg-emerald-50/70 text-slate-700 hover:bg-emerald-50"
              :class="sidebarCollapsed ? 'justify-center h-8 px-0' : 'justify-between px-2.5 py-1.5'"
              @click="activeView = 'interview'"
            >
              <span class="flex items-center gap-2 min-w-0">
                <el-icon :size="14" class="text-emerald-600 shrink-0"><Microphone /></el-icon>
                <span v-if="!sidebarCollapsed" class="truncate">面试间 #{{ activeInterviewSessionId }}</span>
              </span>
              <span class="w-2 h-2 rounded-full bg-emerald-500 animate-pulse shrink-0" />
            </button>
          </el-tooltip>
        </template>

        <!-- 内置：资料库 -->
        <el-tooltip content="资料库（内置）" placement="right" :disabled="!sidebarCollapsed">
          <button
            type="button"
            class="w-full flex items-center rounded-lg text-[13px] transition cursor-pointer"
            :class="[
              sidebarCollapsed ? 'justify-center h-9 px-0' : 'gap-2.5 px-2.5 py-2',
              activeView === 'knowledge'
                ? 'bg-white text-[#1F2937] font-medium shadow-2xs ring-1 ring-slate-200/80'
                : 'text-slate-600 hover:bg-slate-200/60 hover:text-[#1F2937]',
            ]"
            @click="activeView = 'knowledge'; mobileSidebarOpen = false"
          >
            <el-icon :size="15" class="text-[#336699] shrink-0"><FolderOpened /></el-icon>
            <span v-if="!sidebarCollapsed" class="truncate">资料库</span>
          </button>
        </el-tooltip>

        <!-- 收拢低频工具：工具箱与扩展 Popover -->
        <el-popover
          v-model:visible="toolboxPopoverVisible"
          placement="right-end"
          :width="244"
          trigger="click"
        >
          <template #reference>
            <button
              type="button"
              class="w-full flex items-center rounded-lg text-[13px] text-slate-600 hover:bg-slate-200/60 hover:text-[#1F2937] transition cursor-pointer"
              :class="sidebarCollapsed ? 'justify-center h-9 px-0' : 'justify-between px-2.5 py-2'"
              title="工具箱与扩展（记忆、SSH、浏览器、微信/QQ、外观、插件）"
            >
              <span class="flex items-center gap-2.5 min-w-0">
                <el-icon :size="15" class="text-[#336699] shrink-0"><Grid /></el-icon>
                <span v-if="!sidebarCollapsed" class="truncate">工具箱与扩展</span>
              </span>
              <span
                v-if="!sidebarCollapsed && enabledPlugins.length > 0"
                class="text-[10.5px] px-1.5 py-0.2 rounded-full bg-slate-200/80 text-slate-600 font-medium"
              >
                {{ enabledPlugins.length }}
              </span>
            </button>
          </template>

          <div class="space-y-1 text-[13px]">
            <div class="px-2 py-1 text-[10.5px] font-semibold tracking-wider text-slate-400">开发与自动化</div>
            <button
              type="button"
              class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-slate-700 hover:bg-slate-100 transition cursor-pointer text-left"
              @click="toolboxPopoverVisible = false; mobileSidebarOpen = false; memoryHubInitialTab = 'memory'; memoryHubVisible = true"
            >
              <el-icon :size="15" class="text-[#336699] shrink-0"><Cpu /></el-icon>
              <span class="truncate">记忆 · 技能 · MCP</span>
            </button>
            <button
              type="button"
              class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-slate-700 hover:bg-slate-100 transition cursor-pointer text-left"
              @click="toolboxPopoverVisible = false; mobileSidebarOpen = false; handleOpenBuiltinBrowser()"
            >
              <el-icon :size="15" class="text-[#336699] shrink-0"><Expand /></el-icon>
              <span class="truncate">内置浏览器</span>
            </button>
            <button
              type="button"
              class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-slate-700 hover:bg-slate-100 transition cursor-pointer text-left"
              @click="toolboxPopoverVisible = false; mobileSidebarOpen = false; handleOpenSsh({ deploy: false })"
            >
              <el-icon :size="15" class="text-[#336699] shrink-0"><Connection /></el-icon>
              <span class="truncate">SSH 主机部署</span>
            </button>
            <button
              type="button"
              class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-slate-700 hover:bg-slate-100 transition cursor-pointer text-left"
              @click="toolboxPopoverVisible = false; mobileSidebarOpen = false; handleOpenIm()"
            >
              <el-icon :size="15" class="text-[#336699] shrink-0"><ChatDotRound /></el-icon>
              <span class="truncate">微信 / QQ 接入</span>
            </button>

            <div class="pt-1.5 mt-1 border-t border-slate-100 px-2 py-1 text-[10.5px] font-semibold tracking-wider text-slate-400">个性化与扩展</div>
            <button
              type="button"
              class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-slate-700 hover:bg-slate-100 transition cursor-pointer text-left"
              @click="toolboxPopoverVisible = false; mobileSidebarOpen = false; handleOpenTheme()"
            >
              <el-icon :size="15" class="text-[#336699] shrink-0"><MagicStick /></el-icon>
              <span class="truncate">主题与外观</span>
            </button>
            <button
              type="button"
              class="w-full flex items-center justify-between gap-2.5 px-2.5 py-2 rounded-lg text-slate-700 hover:bg-slate-100 transition cursor-pointer text-left"
              @click="toolboxPopoverVisible = false; handleTogglePet()"
            >
              <span class="flex items-center gap-2.5 min-w-0">
                <el-icon :size="15" class="text-[#336699] shrink-0"><Star /></el-icon>
                <span class="truncate">桌面宠物</span>
              </span>
              <span
                class="w-2 h-2 rounded-full shrink-0"
                :class="petVisible ? 'bg-emerald-500' : 'bg-slate-300'"
              />
            </button>
            <button
              type="button"
              class="w-full flex items-center justify-between gap-2.5 px-2.5 py-2 rounded-lg text-slate-700 hover:bg-slate-100 transition cursor-pointer text-left"
              @click="toolboxPopoverVisible = false; mobileSidebarOpen = false; pluginCenterVisible = true"
            >
              <span class="flex items-center gap-2.5 min-w-0">
                <el-icon :size="15" class="text-slate-500 shrink-0"><Grid /></el-icon>
                <span class="truncate">插件中心</span>
              </span>
              <span
                v-if="enabledPlugins.length > 0"
                class="text-[11px] px-1.5 py-0.2 rounded-full bg-slate-200/80 text-slate-600 font-medium"
              >
                {{ enabledPlugins.length }}
              </span>
            </button>
          </div>
        </el-popover>

        <!-- 底部设置入口 -->
        <el-tooltip
          v-if="sidebarCollapsed"
          :content="`设置 · ${activeProvider ? `${providerTypeLabel(activeProvider.providerType)} (${activeProvider.name})` : '未配置模型'}`"
          placement="right"
        >
          <button
            type="button"
            class="relative w-full h-9 rounded-lg border border-slate-200/80 bg-white flex items-center justify-center text-slate-600 hover:border-[#336699]/50 hover:text-[#1F2937] transition cursor-pointer"
            @click="openSettings('model')"
          >
            <el-icon :size="16"><Setting /></el-icon>
            <span
              class="absolute top-1.5 right-2 w-2 h-2 rounded-full"
              :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'"
            />
          </button>
        </el-tooltip>

        <button
          v-else
          type="button"
          class="w-full rounded-xl px-2.5 py-2 border transition text-left flex items-center justify-between gap-2 cursor-pointer"
          :class="
            activeProvider
              ? 'bg-white border-slate-200/80 hover:border-[#336699]/40'
              : 'bg-amber-50/80 border-amber-200 hover:bg-amber-50'
          "
          @click="openSettings('model')"
        >
          <div class="flex items-center gap-2 min-w-0">
            <div class="relative shrink-0">
              <el-icon :size="16" class="text-slate-600"><Setting /></el-icon>
              <span
                class="absolute -top-0.5 -right-0.5 w-2 h-2 rounded-full ring-2 ring-white"
                :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'"
              />
            </div>
            <div class="min-w-0">
              <div class="text-[12px] font-medium text-[#1F2937] flex items-center gap-1.5">
                <span>设置</span>
                <span
                  v-if="updateInfo?.hasUpdate"
                  class="px-1.5 py-0.2 rounded-full text-[9px] font-semibold bg-[#336699] text-white"
                >
                  NEW
                </span>
              </div>
              <div class="text-[10.5px] text-slate-500 truncate">
                {{ activeProvider ? activeProvider.name : '点击配置模型' }}
              </div>
            </div>
          </div>
          <span class="text-[10px] font-mono text-slate-400 shrink-0">v{{ appVersion }}</span>
        </button>
      </div>
    </aside>

    <!-- 主内容舞台 -->
    <main class="flex-1 min-w-0 h-full overflow-hidden flex flex-col bg-white select-text">
      <!-- 模拟面试插件子导航（仅在模拟面试/求职管理插件开启且处于该视图时显示） -->
      <div
        v-if="isPluginEnabled('mock-interview') && (activeView === 'hall' || activeView === 'jobs')"
        class="h-11 px-5 border-b border-slate-200/80 bg-white flex items-center gap-2 shrink-0"
      >
        <button
          type="button"
          class="px-3 py-1.5 rounded-lg text-xs font-medium transition cursor-pointer flex items-center gap-1.5"
          :class="
            activeView === 'hall'
              ? 'bg-[#336699]/10 text-[#1F2937]'
              : 'text-slate-500 hover:bg-slate-100 hover:text-[#1F2937]'
          "
          @click="activeView = 'hall'"
        >
          <el-icon :size="14"><Microphone /></el-icon>
          <span>模拟面试</span>
        </button>
        <button
          type="button"
          class="px-3 py-1.5 rounded-lg text-xs font-medium transition cursor-pointer flex items-center gap-1.5"
          :class="
            activeView === 'jobs'
              ? 'bg-[#336699]/10 text-[#1F2937]'
              : 'text-slate-500 hover:bg-slate-100 hover:text-[#1F2937]'
          "
          @click="activeView = 'jobs'"
        >
          <el-icon :size="14"><Suitcase /></el-icon>
          <span>求职管理</span>
        </button>
      </div>

      <div class="flex-1 min-h-0 overflow-y-auto">
        <AssistantWorkspaceView
          v-if="activeView === 'assistant'"
          :project-id="activeProjectId"
          :session-id="activeChatSessionId"
          :enabled-plugin-ids="enabledPluginIds"
          :pending-browser-request="pendingBrowserRequest"
          @browser-request-handled="handleBrowserRequestHandled"
          @sessions-updated="refreshSidebarData"
          @projects-updated="refreshSidebarData"
          @open-plugin="openPluginView"
          @open-knowledge="activeView = 'knowledge'"
          @new-chat="handleNewGeneralChat"
          @open-ssh="handleOpenSsh"
          @open-im="handleOpenIm"
          @open-theme="handleOpenTheme"
          @toggle-pet="handleTogglePet()"
          @open-settings="openSettings('model')"
          @toggle-mobile-sidebar="mobileSidebarOpen = !mobileSidebarOpen"
          @switch-project="handleSwitchProjectByCommand"
          @switch-session="handleSwitchSessionByCommand"
          @new-session="handleNewSessionByCommand"
        />

        <KeepAlive>
          <KnowledgeView v-if="activeView === 'knowledge'" />
          <ResumeView
            v-else-if="activeView === 'resume' && isPluginEnabled('resume-studio')"
            @launch-interview="launchFromResume"
          />
          <InterviewHubView
            v-else-if="activeView === 'hall' && isPluginEnabled('mock-interview')"
            v-model:sub-tab="interviewSubTab"
            v-model:focus="focusQuestion"
            :active-provider="activeProvider"
            :preset-candidate-name="presetCandidateName"
            :preset-resume-text="presetResumeText"
            :finished-id="finishedInterviewSessionId"
            @open-session="openInterviewSession"
            @go-tab="handleGoTab"
            @opened="finishedInterviewSessionId = null"
            @collect="collectCard"
          />
          <JobsView
            v-else-if="activeView === 'jobs' && isPluginEnabled('mock-interview')"
            @practice="practiceFocus"
            @collect="collectCard"
          />
          <QuestionHubView
            v-else-if="activeView === 'library' && isPluginEnabled('knowledge-review')"
            v-model:sub-tab="questionSubTab"
            v-model:focused="focused"
            :incoming="incomingCard"
            @practice="practiceFocus"
            @collect="collectCard"
            @open-history="() => { interviewSubTab = 'history'; activeView = 'hall'; }"
          />
        </KeepAlive>

        <InterviewView
          v-if="isPluginEnabled('mock-interview') && activeView === 'interview' && activeInterviewSessionId"
          :session-id="activeInterviewSessionId"
          @finished="showReport"
        />
      </div>
    </main>

    <!-- 新建项目（文件夹）弹窗 -->
    <el-dialog
      v-model="createProjectDialogVisible"
      title="新建项目"
      width="460px"
      destroy-on-close
    >
      <div class="space-y-3.5">
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">项目名称</label>
          <el-input
            v-model="newProjectName"
            placeholder="例如：订单微服务、Python LLM 学习"
            @keyup.enter="confirmCreateProject"
          />
        </div>
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">本地代码目录（可选，用于源码分析与自动沉淀资料库）</label>
          <div class="flex gap-2">
            <el-input
              v-model="newProjectDir"
              placeholder="/Users/yourname/code/project"
            />
            <el-button @click="handlePickNewProjectDir">选择目录</el-button>
          </div>
        </div>
        <div>
          <label class="block text-xs font-medium text-slate-600 mb-1">项目简介（可选）</label>
          <el-input
            v-model="newProjectDesc"
            type="textarea"
            :rows="2"
            placeholder="简述核心目标、技术栈或学习重点"
          />
        </div>
      </div>

      <template #footer>
        <div class="flex justify-end gap-2">
          <el-button @click="createProjectDialogVisible = false">取消</el-button>
          <el-button type="primary" @click="confirmCreateProject">创建并进入对话</el-button>
        </div>
      </template>
    </el-dialog>

    <!-- Hermes 记忆 · 技能 · MCP · Agent 控制中心弹窗 -->
    <MemorySkillsModal
      v-model="memoryHubVisible"
      :initial-tab="memoryHubInitialTab"
      :active-session-id="activeChatSessionId"
      :active-project-dir="activeProjectDir"
      @updated="notifyCatalogsUpdated"
    />

    <!-- 内置 SSH 主机管理与一键部署弹窗 -->
    <SshManagerModal
      v-model="sshModalVisible"
      :initial-tab="sshModalInitialTab"
      :active-project-dir="activeProjectDir"
      :active-project-name="activeProjectName"
      @updated="notifyCatalogsUpdated"
    />

    <!-- 主题切换与自定义外观弹窗 -->
    <ThemeCustomizerModal v-model="themeModalVisible" />

    <!-- 桌面伴侣宠物与任务状态通知 -->
    <DesktopPet v-model:visible="petVisible" @open-theme="handleOpenTheme" />

    <!-- 跨设备远程审批浮动条 -->
    <RemoteApprovalBar />

    <!-- 微信 / QQ 机器人与项目维度对话弹窗 -->
    <ImBridgeModal
      v-model="imModalVisible"
      :projects="projects"
      :active-project-id="activeProjectId"
      :current-sessions="currentScopeSessions"
      :active-session-id="activeChatSessionId"
      @switch-project="handleSwitchProjectByCommand"
      @switch-session="handleSwitchSessionByCommand"
      @new-session="handleNewSessionByCommand"
    />

    <!-- 全局快捷命令面板（Cmd/Ctrl + K） -->
    <CommandPaletteModal
      v-model="commandPaletteVisible"
      :projects="projects"
      :general-sessions="generalSessions"
      :active-project-id="activeProjectId"
      :pet-visible="petVisible"
      @new-chat="handleNewGeneralChat"
      @new-project="openCreateProjectDialog"
      @select-project="(id) => handleSwitchProjectByCommand(id)"
      @select-general-session="selectGeneralSession"
      @open-knowledge="activeView = 'knowledge'"
      @open-memory="memoryHubInitialTab = 'memory'; memoryHubVisible = true"
      @open-ssh="handleOpenSsh({ deploy: false })"
      @open-browser="handleOpenBuiltinBrowser()"
      @open-im="handleOpenIm"
      @open-theme="handleOpenTheme"
      @toggle-pet="handleTogglePet()"
      @open-plugins="pluginCenterVisible = true"
      @open-settings="openSettings('model')"
    />

    <!-- 插件中心弹窗（纯启用/禁用） -->
    <PluginCenterModal
      v-model="pluginCenterVisible"
      @plugin-toggled="handlePluginToggled"
    />

    <!-- 统一设置弹窗 -->
    <SettingsModal
      v-model="settingsVisible"
      :initial-tab="settingsInitialTab"
      :app-version="appVersion"
      :checking-update="checkingUpdate"
      :update-info="updateInfo"
      @ai-updated="refreshActiveProvider"
      @check-update="checkForUpdates(false)"
      @open-update-dialog="() => { settingsVisible = false; updateDialogVisible = true; }"
    />

    <!-- GitHub 自动更新弹窗 -->
    <el-dialog
      v-model="updateDialogVisible"
      title="发现新版本"
      width="480px"
      :close-on-click-modal="!downloadingUpdate"
      :show-close="!downloadingUpdate"
    >
      <div v-if="updateInfo" class="space-y-4">
        <div class="rounded-xl bg-slate-50 border border-slate-200 p-3.5 flex items-center justify-between">
          <div>
            <div class="text-xs text-slate-500">GitHub 最新正式版</div>
            <div class="text-base font-bold text-[#1F2937] mt-0.5">{{ updateInfo.releaseName }}</div>
          </div>
          <span class="inline-flex items-center px-2.5 py-1 rounded-full text-xs font-semibold bg-[#336699] text-white">
            v{{ updateInfo.currentVersion }} → v{{ updateInfo.latestVersion }}
          </span>
        </div>

        <div v-if="updateInfo.assetName" class="text-xs text-slate-600 flex items-center justify-between bg-slate-50 rounded-lg px-3 py-2 border border-slate-100">
          <span class="font-mono truncate mr-3">{{ updateInfo.assetName }}</span>
          <span class="shrink-0 text-slate-500">{{ formatBytes(updateInfo.assetSize) }}</span>
        </div>

        <div v-if="updateInfo.releaseNotes" class="max-h-44 overflow-y-auto rounded-lg border border-slate-200 bg-white p-3 text-xs text-slate-700 whitespace-pre-wrap leading-relaxed">
          {{ updateInfo.releaseNotes }}
        </div>

        <div v-if="downloadingUpdate" class="space-y-1.5">
          <div class="flex items-center justify-between text-xs text-slate-700 font-medium">
            <span>正在从 GitHub 下载安装包...</span>
            <span>{{ formatBytes(downloadProgress.downloaded) }} / {{ formatBytes(downloadProgress.total) }}</span>
          </div>
          <el-progress :percentage="downloadProgress.percent" :stroke-width="10" status="success" />
        </div>
      </div>

      <template #footer>
        <div class="flex items-center justify-between w-full">
          <el-button v-if="updateInfo?.releaseUrl" text type="primary" :disabled="downloadingUpdate" @click="openReleasePage">
            前往 GitHub Release
          </el-button>
          <span v-else />
          <div class="flex gap-2">
            <el-button :disabled="downloadingUpdate" @click="updateDialogVisible = false">稍后再说</el-button>
            <el-button type="primary" :loading="downloadingUpdate" @click="startDownloadUpdate">
              {{ downloadingUpdate ? '下载中...' : '立即下载并安装' }}
            </el-button>
          </div>
        </div>
      </template>
    </el-dialog>
  </div>
</template>
