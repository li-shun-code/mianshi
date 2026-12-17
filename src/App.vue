<script setup lang="ts">
import { computed, markRaw, nextTick, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ArrowDown,
  ArrowRight,
  ChatDotRound,
  Collection,
  Document,
  Expand,
  Fold,
  Folder,
  FolderOpened,
  Microphone,
  Moon,
  MoreFilled,
  Plus,
  Reading,
  Search,
  Setting,
  Suitcase,
  Sunny,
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
  forkChatSession,
  renameChatSession,
  setActiveChatSession,
  togglePinChatSession,
  type ChatSessionRecord,
} from './utils/resumeChatHistory';
import {
  applyThemeToDocument,
  getActiveTheme,
  toggleLightDarkTheme,
} from './utils/themeStore';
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
const sidebarMenuVisible = ref(false);
const sidebarNav = ref<HTMLElement | null>(null);
let mobileSidebarInvoker: HTMLElement | null = null;
const activeThreadStatus = ref<{ key: string; state: 'running' | 'approval' } | null>(null);
const settingsVisible = ref(false);
const settingsInitialTab = ref<SettingsTabKey>('model');
const pluginCenterVisible = ref(false);
const memoryHubVisible = ref(false);
const memoryHubInitialTab = ref<'memory' | 'skills' | 'mcp' | 'agents'>('memory');
const sshModalVisible = ref(false);
const sshModalInitialTab = ref<'hosts' | 'deploy' | 'exec' | 'files'>('hosts');
const themeModalVisible = ref(false);
const isDarkTheme = ref(getActiveTheme().isDark);
const imModalVisible = ref(false);

function handleToggleLightDark() {
  const next = toggleLightDarkTheme();
  applyThemeToDocument(next);
  isDarkTheme.value = next.isDark;
  ElMessage.success(next.isDark ? '已切换至 Codex 深色模式' : '已切换至 Codex 浅色模式');
}
const petVisible = ref(loadPetConfig().enabled);
const pendingBrowserRequest = ref<{ nonce: number; url?: string } | null>(null);

function handleGlobalKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape' && mobileSidebarOpen.value && !sidebarMenuVisible.value &&
      !commandPaletteVisible.value && !createProjectDialogVisible.value) {
    e.preventDefault();
    closeMobileSidebar();
    return;
  }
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
const activeConversationTitle = computed(() =>
  currentScopeSessions.value.find(s => s.id === activeChatSessionId.value)?.title || '新对话',
);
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

function closeMobileSidebar() {
  mobileSidebarOpen.value = false;
  sidebarMenuVisible.value = false;
  mobileSidebarInvoker?.focus();
  mobileSidebarInvoker = null;
}

async function toggleMobileSidebar() {
  if (mobileSidebarOpen.value) {
    closeMobileSidebar();
    return;
  }
  mobileSidebarInvoker = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  sidebarCollapsed.value = false;
  mobileSidebarOpen.value = true;
  await nextTick();
  sidebarNav.value?.querySelector<HTMLElement>('[aria-current="page"], [data-primary-chat]')?.focus();
}

function goToConversation() {
  activeView.value = 'assistant';
  closeMobileSidebar();
}

function openSidebarSearch() {
  closeMobileSidebar();
  commandPaletteVisible.value = true;
}

function threadStatusLabel(key: string): string {
  if (activeThreadStatus.value?.key !== key) return '';
  return activeThreadStatus.value.state === 'approval' ? '等确认' : '运行中';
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
  setActiveChatSession(GENERAL_CHAT_NAMESPACE, sessionId, DEFAULT_ASSISTANT_GREETING);
  activeProjectId.value = null;
  activeChatSessionId.value = sessionId;
  goToConversation();
}

function selectProjectSession(projectId: string, sessionId: string) {
  setActiveChatSession(projectChatNamespace(projectId), sessionId, DEFAULT_ASSISTANT_GREETING);
  activeProjectId.value = projectId;
  activeChatSessionId.value = sessionId;
  activeView.value = 'assistant';
  closeMobileSidebar();
  if (!isProjectExpanded(projectId)) {
    expandedProjectIds.value = [...expandedProjectIds.value, projectId];
    persistExpandedProjects();
  }
}

function handleProjectHeaderClick(project: ProjectRecord) {
  if (activeProjectId.value !== project.id) {
    if (!isProjectExpanded(project.id)) {
      expandedProjectIds.value = [...expandedProjectIds.value, project.id];
      persistExpandedProjects();
    }
    const loaded = loadProjectSessions(project.id);
    const list = loaded.sessions;
    const nextId =
      (loaded.activeSessionId && list.some((s) => s.id === loaded.activeSessionId)
        ? loaded.activeSessionId
        : list[0]?.id) || createProjectSession(project.id).activeSessionId;
    projectSessionsMap.value = {
      ...projectSessionsMap.value,
      [project.id]: loadProjectSessions(project.id).sessions,
    };
    setActiveChatSession(projectChatNamespace(project.id), nextId, DEFAULT_ASSISTANT_GREETING);
    activeProjectId.value = project.id;
    activeChatSessionId.value = nextId;
  }
  if (!isProjectExpanded(project.id)) toggleProjectExpand(project.id);
  goToConversation();
}

function handleNewGeneralChat() {
  const created = createGeneralSession();
  generalSessions.value = created.sessions;
  activeProjectId.value = null;
  activeChatSessionId.value = created.activeSessionId;
  goToConversation();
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
  goToConversation();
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

function handleTogglePinSession(namespace: string, session: ChatSessionRecord) {
  togglePinChatSession(namespace, session.id, DEFAULT_ASSISTANT_GREETING);
  refreshSidebarData();
  ElMessage.success(session.pinned ? '已取消置顶' : '已置顶对话');
}

function handleForkSession(
  namespace: string,
  session: ChatSessionRecord,
  projectId: string | null,
  uptoMessageIndex?: number,
) {
  const { forkedSessionId } = forkChatSession(namespace, session.id, uptoMessageIndex, DEFAULT_ASSISTANT_GREETING);
  refreshSidebarData();
  if (forkedSessionId) {
    if (projectId) {
      selectProjectSession(projectId, forkedSessionId);
    } else {
      selectGeneralSession(forkedSessionId);
    }
    ElMessage.success('已分叉创建新线程');
  }
}

function handleForkFromWorkspace(messageIndex: number) {
  const ns = activeProjectId.value ? projectChatNamespace(activeProjectId.value) : GENERAL_CHAT_NAMESPACE;
  const target = currentScopeSessions.value.find((s) => s.id === activeChatSessionId.value);
  if (!target) return;
  handleForkSession(ns, target, activeProjectId.value, messageIndex);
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
  // Loading a fresh project's namespace already creates its first conversation.
  const firstState = loadProjectSessions(created.id);
  if (!expandedProjectIds.value.includes(created.id)) {
    expandedProjectIds.value = [created.id, ...expandedProjectIds.value];
    persistExpandedProjects();
  }
  createProjectDialogVisible.value = false;
  mobileSidebarOpen.value = false;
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
    ElMessage.info('请先在「更多 → 管理扩展」启用此功能');
    pluginCenterVisible.value = true;
    return;
  }
  activeView.value = PLUGIN_NAV_META[pluginId].view;
  closeMobileSidebar();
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
  const initialTheme = getActiveTheme();
  applyThemeToDocument(initialTheme);
  isDarkTheme.value = initialTheme.isDark;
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
  <div class="h-dvh w-full flex overflow-hidden bg-[var(--cx-bg,#F7F8FA)] text-[var(--cx-text,#1F2937)] select-none relative">
    <!-- 移动端抽屉遮罩 -->
    <div
      v-if="mobileSidebarOpen"
      class="fixed inset-0 bg-slate-900/35 z-30 md:hidden"
      @click="closeMobileSidebar"
    />

    <!-- Project and conversation navigation -->
    <aside
      ref="sidebarNav"
      id="workspace-sidebar"
      aria-label="项目与对话"
      v-show="!focused || activeView !== 'library' || questionSubTab !== 'practice'"
      class="shrink-0 bg-[var(--cx-sidebar,#f8f9fb)] border-r border-[var(--cx-border,#e2e8f0)] flex flex-col h-full transition-[width,transform] duration-200 fixed md:static inset-y-0 left-0 z-40 md:z-auto"
      :class="[
        sidebarCollapsed ? 'w-[64px]' : 'w-[228px]',
        mobileSidebarOpen ? 'translate-x-0 shadow-xl md:shadow-none' : 'invisible md:visible -translate-x-full md:translate-x-0',
      ]"
    >
      <!-- 工作区、搜索、新建当前项目对话 -->
      <div
        class="pt-3 pb-2.5 shrink-0"
        :class="sidebarCollapsed ? 'px-2 flex flex-col items-center gap-2' : 'px-3 space-y-2'"
      >
        <div
          class="flex items-center"
          :class="sidebarCollapsed ? 'flex-col gap-2' : 'justify-between gap-2'"
        >
          <button
            type="button"
            class="flex items-center gap-2 min-w-0 cursor-pointer text-left"
            aria-label="返回当前对话"
            @click="goToConversation"
          >
            <el-icon class="w-7 h-7 shrink-0 rounded-md bg-slate-200/70 text-slate-700" :size="15"><ChatDotRound /></el-icon>
            <span v-if="!sidebarCollapsed" class="font-semibold text-[14px] text-[#1F2937] tracking-tight truncate">
              ls-agent
            </span>
          </button>

          <button
            type="button"
            class="w-7 h-7 rounded-lg flex items-center justify-center text-slate-500 hover:text-[#1F2937] hover:bg-slate-200/60 transition cursor-pointer shrink-0"
            :aria-label="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
            :title="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
            :aria-expanded="!sidebarCollapsed"
            @click="mobileSidebarOpen ? closeMobileSidebar() : toggleSidebar()"
          >
            <el-icon :size="15">
              <Expand v-if="sidebarCollapsed" />
              <Fold v-else />
            </el-icon>
          </button>
        </div>

        <div :class="sidebarCollapsed ? 'w-full flex flex-col gap-1.5' : 'flex items-center gap-1.5'">
          <button
            type="button"
            class="flex-1 flex items-center gap-2 rounded-lg text-slate-800 hover:bg-slate-200/65 transition cursor-pointer font-medium text-[13px]"
            :class="sidebarCollapsed ? 'h-9 justify-center w-full' : 'h-9 px-2.5'"
            aria-label="新建对话"
            data-primary-chat
            title="新建对话"
            @click="handleNewSessionByCommand()"
          >
            <el-icon :size="15" class="text-[#336699]"><Plus /></el-icon>
            <span v-if="!sidebarCollapsed">新建对话</span>
          </button>

          <button
            type="button"
            class="h-9 rounded-lg text-slate-600 hover:bg-slate-200/65 transition cursor-pointer flex items-center justify-center shrink-0"
            :class="sidebarCollapsed ? 'w-full' : 'w-9'"
            aria-label="搜索项目与对话"
            title="搜索项目与对话 (⌘K / Ctrl+K)"
            @click="openSidebarSearch"
          >
            <el-icon :size="15"><Search /></el-icon>
          </button>
        </div>
      </div>

      <!-- 中部可滚动区：项目（文件夹多对话）+ 自由对话 -->
      <nav v-if="!sidebarCollapsed" aria-label="会话列表" class="flex-1 min-h-0 overflow-y-auto px-2.5 py-2.5 space-y-4">
        <!-- 项目（文件夹）分组 -->
        <div>
          <div class="px-2 pb-1.5 flex items-center justify-between">
            <span class="text-[11px] font-semibold tracking-wider text-slate-500">项目</span>
            <el-tooltip content="新建项目" placement="top">
              <button
                type="button"
                class="inline-flex items-center gap-0.5 text-[11px] text-slate-500 hover:text-[#336699] px-1.5 py-0.5 rounded hover:bg-slate-200/60 transition cursor-pointer"
                aria-label="新建项目"
                @click="openCreateProjectDialog"
              >
                <el-icon :size="12"><Plus /></el-icon>
              </button>
            </el-tooltip>
          </div>

          <div v-if="projects.length === 0" class="px-2 py-2 text-[12px] text-slate-400">
            暂无项目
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
              >
                <button
                  type="button"
                  class="w-4 h-4 rounded flex items-center justify-center text-slate-400 hover:text-slate-700 hover:bg-slate-200/70 transition shrink-0 cursor-pointer"
                  :title="isProjectExpanded(proj.id) ? '折叠项目会话' : '展开项目会话'"
                  :aria-label="(isProjectExpanded(proj.id) ? '折叠 ' : '展开 ') + proj.name"
                  :aria-expanded="isProjectExpanded(proj.id)"
                  @click.stop="toggleProjectExpand(proj.id)"
                >
                  <el-icon :size="12">
                    <ArrowDown v-if="isProjectExpanded(proj.id)" />
                    <ArrowRight v-else />
                  </el-icon>
                </button>
                <button type="button" class="flex-1 min-w-0 flex items-center gap-1.5 text-left" @click="handleProjectHeaderClick(proj)">
                  <el-icon :size="14" class="text-slate-500 shrink-0">
                    <FolderOpened v-if="isProjectExpanded(proj.id)" />
                    <Folder v-else />
                  </el-icon>
                  <span class="truncate">{{ proj.name }}</span>
                </button>

                <div class="flex items-center gap-0.5 md:opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 transition shrink-0">
                  <el-tooltip content="在项目中新建对话" placement="top">
                    <button
                      type="button"
                      class="w-5 h-5 rounded flex items-center justify-center text-slate-500 hover:text-[#336699] hover:bg-white transition cursor-pointer"
                      :aria-label="'在 ' + proj.name + ' 新建对话'"
                      @click="handleNewProjectChat(proj.id)"
                    >
                      <el-icon :size="12"><Plus /></el-icon>
                    </button>
                  </el-tooltip>

                  <el-dropdown trigger="click" placement="bottom-end">
                    <button
                      type="button"
                      class="w-6 h-6 rounded flex items-center justify-center text-slate-500 hover:text-[#1F2937] hover:bg-white transition cursor-pointer"
                      :aria-label="proj.name + ' 项目选项'"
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
              <div v-if="isProjectExpanded(proj.id)" class="pl-5 space-y-0.5" data-testid="project-sessions">
                <div
                  v-for="sess in (projectSessionsMap[proj.id] || [])"
                  :key="sess.id"
                  class="group flex items-center gap-1.5 rounded-lg px-2 py-1.5 text-[12.5px] transition cursor-pointer"
                  :class="
                    activeView === 'assistant' && activeProjectId === proj.id && activeChatSessionId === sess.id
                      ? 'bg-white text-[#1F2937] font-medium shadow-2xs ring-1 ring-slate-200/80'
                      : 'text-slate-600 hover:bg-slate-200/50 hover:text-[#1F2937]'
                  "
                >
                  <button type="button" class="flex-1 min-w-0 truncate text-left py-0.5 flex items-center gap-1" :title="sess.title"
                    :aria-current="activeView === 'assistant' && activeProjectId === proj.id && activeChatSessionId === sess.id ? 'page' : undefined"
                    @click="selectProjectSession(proj.id, sess.id)"
                  >
                    <span v-if="sess.pinned" class="shrink-0 text-[10px] px-1 rounded bg-[#336699]/12 text-[#336699] font-semibold">顶</span>
                    <span class="truncate">{{ sess.title }}</span>
                  </button>
                  <span
                    v-if="sess.executionTarget?.mode === 'worktree'"
                    class="shrink-0 max-w-[64px] truncate text-[10px] font-mono px-1 py-0.5 rounded bg-[#336699]/10 text-[#336699]"
                    :title="'Worktree: ' + (sess.executionTarget.branch || sess.executionTarget.worktreePath || '')"
                  >{{ sess.executionTarget.branch || 'wt' }}</span>
                  <span v-if="threadStatusLabel(projectChatNamespace(proj.id) + ':' + sess.id)" role="status" class="thread-state"
                    :data-state="activeThreadStatus?.state">{{ threadStatusLabel(projectChatNamespace(proj.id) + ':' + sess.id) }}</span>

                  <div class="md:opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 transition shrink-0">
                    <el-dropdown trigger="click" placement="bottom-end">
                      <button
                        type="button"
                        class="w-6 h-6 rounded flex items-center justify-center text-slate-500 hover:text-[#1F2937] hover:bg-slate-100 cursor-pointer"
                        :aria-label="sess.title + ' 对话选项'"
                      >
                        <el-icon :size="12"><MoreFilled /></el-icon>
                      </button>
                      <template #dropdown>
                        <el-dropdown-menu>
                          <el-dropdown-item @click="handleTogglePinSession(projectChatNamespace(proj.id), sess)">
                            {{ sess.pinned ? '取消置顶' : '置顶对话' }}
                          </el-dropdown-item>
                          <el-dropdown-item @click="handleForkSession(projectChatNamespace(proj.id), sess, proj.id)">
                            分叉新线程
                          </el-dropdown-item>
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
            <button type="button" aria-label="新建自由对话" title="新建自由对话" class="w-6 h-6 flex items-center justify-center rounded text-slate-500 hover:bg-slate-200" @click="handleNewGeneralChat">
              <el-icon :size="13"><Plus /></el-icon>
            </button>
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
            >
              <button type="button" class="flex-1 min-w-0 truncate text-left py-0.5 flex items-center gap-1" :title="sess.title"
                :aria-current="activeView === 'assistant' && activeProjectId === null && activeChatSessionId === sess.id ? 'page' : undefined"
                @click="selectGeneralSession(sess.id)"
              >
                <span v-if="sess.pinned" class="shrink-0 text-[10px] px-1 rounded bg-[#336699]/12 text-[#336699] font-semibold">顶</span>
                <span class="truncate">{{ sess.title }}</span>
              </button>
              <span
                v-if="sess.executionTarget?.mode === 'worktree'"
                class="shrink-0 max-w-[64px] truncate text-[10px] font-mono px-1 py-0.5 rounded bg-[#336699]/10 text-[#336699]"
                :title="'Worktree: ' + (sess.executionTarget.branch || sess.executionTarget.worktreePath || '')"
              >{{ sess.executionTarget.branch || 'wt' }}</span>
              <span v-if="threadStatusLabel(GENERAL_CHAT_NAMESPACE + ':' + sess.id)" role="status" class="thread-state"
                :data-state="activeThreadStatus?.state">{{ threadStatusLabel(GENERAL_CHAT_NAMESPACE + ':' + sess.id) }}</span>

              <div class="md:opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 transition shrink-0">
                <el-dropdown trigger="click" placement="bottom-end">
                  <button
                    type="button"
                    class="w-6 h-6 rounded flex items-center justify-center text-slate-500 hover:text-[#1F2937] hover:bg-slate-100 cursor-pointer"
                    :aria-label="sess.title + ' 对话选项'"
                  >
                    <el-icon :size="12"><MoreFilled /></el-icon>
                  </button>
                  <template #dropdown>
                    <el-dropdown-menu>
                      <el-dropdown-item @click="handleTogglePinSession(GENERAL_CHAT_NAMESPACE, sess)">
                        {{ sess.pinned ? '取消置顶' : '置顶对话' }}
                      </el-dropdown-item>
                      <el-dropdown-item @click="handleForkSession(GENERAL_CHAT_NAMESPACE, sess, null)">
                        分叉新线程
                      </el-dropdown-item>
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
      </nav>

      <!-- 折叠态占位撑开 -->
      <div v-else class="flex-1" />

      <div class="p-2 border-t border-[var(--cx-border,#e2e8f0)] shrink-0 flex gap-1" :class="sidebarCollapsed ? 'flex-col' : 'items-center'">
        <el-dropdown trigger="click" placement="top-start" class="flex-1 min-w-0" @visible-change="sidebarMenuVisible = $event">
          <button type="button" aria-label="更多" title="更多" class="w-full flex gap-2 items-center h-9 px-2 rounded-lg text-slate-600 text-[13px] hover:bg-slate-200/60"
            :class="sidebarCollapsed ? 'justify-center' : ''">
            <el-icon :size="15"><MoreFilled /></el-icon>
            <span v-if="!sidebarCollapsed">更多</span>
          </button>
          <template #dropdown>
            <el-dropdown-menu>
              <el-dropdown-item @click="activeView = 'knowledge'; closeMobileSidebar()">资料库</el-dropdown-item>
              <el-dropdown-item v-for="plugin in enabledPlugins" :key="plugin.id" @click="openPluginView(plugin.id)">
                <el-icon :size="15"><component :is="PLUGIN_NAV_META[plugin.id].icon" /></el-icon>{{ plugin.name }}
              </el-dropdown-item>
              <el-dropdown-item v-if="activeInterviewSessionId && isPluginEnabled('mock-interview')"
                @click="activeView = 'interview'; closeMobileSidebar()">继续面试</el-dropdown-item>
              <el-dropdown-item divided @click="closeMobileSidebar(); pluginCenterVisible = true">管理扩展</el-dropdown-item>
            </el-dropdown-menu>
          </template>
        </el-dropdown>
        <button
          type="button"
          class="h-9 w-9 rounded-lg flex items-center justify-center text-slate-600 hover:bg-slate-200/60 cursor-pointer"
          :class="activeView === 'knowledge' ? 'bg-[#336699]/12 text-[#336699]' : ''"
          title="资料库"
          aria-label="资料库"
          @click="activeView = 'knowledge'; closeMobileSidebar()"
        >
          <el-icon :size="15"><Collection /></el-icon>
        </button>
        <button
          type="button"
          data-testid="codex-theme-toggle"
          class="h-9 w-9 rounded-lg flex items-center justify-center text-slate-600 hover:bg-slate-200/60 cursor-pointer"
          :title="isDarkTheme ? '切换至 Codex 浅色模式' : '切换至 Codex 深色模式'"
          :aria-label="isDarkTheme ? '切换至浅色模式' : '切换至深色模式'"
          @click="handleToggleLightDark"
        >
          <el-icon :size="15">
            <Sunny v-if="isDarkTheme" />
            <Moon v-else />
          </el-icon>
        </button>
        <button type="button" class="h-9 w-9 rounded-lg flex items-center justify-center text-slate-600 hover:bg-slate-200/60 cursor-pointer"
          :title="updateInfo?.hasUpdate ? '设置（有可用更新）' : '设置'" aria-label="设置"
          @click="closeMobileSidebar(); openSettings('model')">
          <el-icon :size="15"><Setting /></el-icon>
        </button>
      </div>
    </aside>

    <!-- 主内容舞台 -->
    <main class="flex-1 min-w-0 h-full overflow-hidden flex flex-col bg-[var(--cx-surface,#ffffff)] select-text">
      <div v-if="activeView !== 'assistant'" class="shrink-0 border-b border-slate-200/70 px-3 h-11 flex items-center">
        <button type="button" class="flex min-w-0 items-center gap-1.5 min-h-9 rounded-lg px-2 text-sm text-slate-700 hover:bg-slate-100"
          :title="activeConversationTitle" @click="goToConversation">
          <el-icon class="rotate-180"><ArrowRight /></el-icon>
          返回对话
        </button>
      </div>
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
          v-show="activeView === 'assistant'"
          :mobile-sidebar-open="mobileSidebarOpen"
          :project-id="activeProjectId"
          :session-id="activeChatSessionId"
          :enabled-plugin-ids="enabledPluginIds"
          :pending-browser-request="pendingBrowserRequest"
          @browser-request-handled="handleBrowserRequestHandled"
          @sessions-updated="refreshSidebarData"
          @projects-updated="refreshSidebarData"
          @open-plugin="openPluginView"
          @open-knowledge="activeView = 'knowledge'"
          @new-chat="handleNewSessionByCommand()"
          @thread-status="activeThreadStatus = $event"
          @open-ssh="handleOpenSsh"
          @open-im="handleOpenIm"
          @open-theme="handleOpenTheme"
          @toggle-pet="handleTogglePet()"
          @open-settings="openSettings('model')"
          @toggle-mobile-sidebar="toggleMobileSidebar"
          @switch-project="handleSwitchProjectByCommand"
          @switch-session="handleSwitchSessionByCommand"
          @new-session="handleNewSessionByCommand"
          @fork-session="handleForkFromWorkspace"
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
      :project-sessions="projectSessionsMap"
      :active-project-id="activeProjectId"
      :pet-visible="petVisible"
      @new-chat="handleNewSessionByCommand()"
      @new-project="openCreateProjectDialog"
      @select-project="(id) => handleSwitchProjectByCommand(id)"
      @select-general-session="selectGeneralSession"
      @select-project-session="selectProjectSession"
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

<style scoped>
.thread-state { flex: none; color: #475569; font-size: 10px; white-space: nowrap; }
.thread-state[data-state="approval"] { color: #92400e; }
aside button:focus-visible { outline: 2px solid #336699; outline-offset: 1px; }
</style>
