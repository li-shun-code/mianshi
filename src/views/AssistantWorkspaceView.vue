<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  Check,
  Close,
  CopyDocument,
  Delete,
  Document,
  Download,
  Expand,
  FolderOpened,
  Grid,
  MagicStick,
  Notebook,
  Paperclip,
  Picture,
  Plus,
  Position,
  RefreshRight,
  Right,
  Setting,
  Upload,
} from '@element-plus/icons-vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import MarkdownWithMermaid from '../components/MarkdownWithMermaid.vue';
import ToolActivityTimeline from '../components/ToolActivityTimeline.vue';
import CollapsibleAiMessage from '../components/CollapsibleAiMessage.vue';
import ModelSwitcher from '../components/ModelSwitcher.vue';
import MemorySkillsModal from '../components/MemorySkillsModal.vue';
import MultiEngineTeamModal from '../components/MultiEngineTeamModal.vue';
import GitWorkspaceDrawer from '../components/GitWorkspaceDrawer.vue';
import BuiltinBrowserDrawer from '../components/BuiltinBrowserDrawer.vue';
import OfficeStudioModal from '../components/OfficeStudioModal.vue';
import { useAiProviderStore } from '../utils/aiProviderStore';
import {
  applyMemoryUpdates,
  extractMemoryUpdates,
  getOrCreateFrozenMemorySnapshot,
} from '../utils/hermesMemoryStore';
import {
  buildCacheFriendlyPrompt,
  getSessionCacheStats,
  type PromptCacheMetrics,
} from '../utils/promptCacheOptimizer';
import {
  buildSkillCatalogPrompt,
  extractSkillDraftFromTurn,
  loadSkills,
  upsertSkill,
  type HermesSkillItem,
} from '../utils/skillStore';
import {
  computeContextBreakdown,
  extractTrailingAtQuery,
  filterMentionCandidates,
  formatMentionAttachmentsPrompt,
  type MentionAttachment,
  type MentionCandidate,
} from '../utils/contextInspector';
import { parseProjectSessionCommand } from '../utils/imBridgeStore';
import {
  REMOTE_APPROVALS_STORAGE_KEY,
  createApprovalRequest,
  loadRemoteApprovals,
  markApprovalExecuted,
  type RemoteApprovalItem,
} from '../utils/remoteApprovalStore';
import { buildMcpCatalogPrompt, loadMcpServers } from '../utils/mcpStore';
import { buildSshCatalogPrompt, loadSshHosts } from '../utils/sshStore';
import {
  buildSeamlessHandoffPacket,
  executeMultiEnginePipeline,
  type MultiEngineStageConfig,
  type StageRunSnapshot,
} from '../utils/multiEngineOrchestrator';
import {
  isStreamCancelled,
  isTauriRuntime,
  tauriApi,
  type ChatAttachmentInput,
  type ChatImageInput,
} from '../api/tauri';
import {
  THINKING_LEVEL_OPTIONS,
  getEffectiveModelCapability,
  type ThinkingLevel,
} from '../utils/modelCapabilitiesStore';
import {
  buildDocxBuffer,
  buildPptxBuffer,
  buildXlsxBuffer,
  downloadBinaryInBrowser,
  extractOfficeBlueprintsFromMarkdown,
  uint8ArrayToBase64,
  type OfficeBlueprint,
} from '../utils/officeSuiteEngine';
import { emitPetTaskEvent } from '../utils/petStore';
import {
  ASSISTANT_MODES,
  DEFAULT_ASSISTANT_GREETING,
  GENERAL_CHAT_NAMESPACE,
  PERMISSION_MODES,
  filterSlashCommands,
  getModePromptPrefix,
  loadAssistantMode,
  loadPermissionMode,
  projectChatNamespace,
  saveAssistantMode,
  savePermissionMode,
  shouldAutoApplyActions,
  type AssistantMode,
  type PermissionMode,
  type SlashCommandItem,
} from '../utils/assistantStore';
import {
  loadChatSessions,
  updateSessionCompaction,
  upsertSessionMessages,
  type ChatMessageRecord,
  type ChatSessionRecord,
} from '../utils/resumeChatHistory';
import {
  addProjectLearningSummary,
  applyProjectAiActions,
  buildLearningAnchorText,
  createProjectDoc,
  deleteLearningOutlineNode,
  deleteProjectDoc,
  formatDocFullPath,
  loadProjects,
  revertProjectChangeBatch,
  setLearningOutlineNodeStatus,
  updateProject,
  updateProjectDoc,
  upsertProjectLearningOutline,
  type LearningNodeStatus,
  type ProjectDocRecord,
  type ProjectRecord,
  type ProjectWorkspaceAction,
} from '../utils/projectStore';
import {
  parseWorkspaceReply,
  splitStreamingWorkspaceReply,
} from '../utils/projectAiActions';
import type { PluginId } from '../utils/pluginStore';

const props = withDefaults(
  defineProps<{
    projectId: string | null;
    sessionId: string;
    enabledPluginIds: PluginId[];
    pendingBrowserRequest?: { nonce: number; url?: string } | null;
  }>(),
  {
    projectId: null,
    enabledPluginIds: () => [],
    pendingBrowserRequest: null,
  },
);

const emit = defineEmits<{
  (e: 'sessions-updated'): void;
  (e: 'projects-updated'): void;
  (e: 'open-plugin', pluginId: PluginId): void;
  (e: 'open-knowledge'): void;
  (e: 'new-chat'): void;
  (e: 'open-ssh', payload?: { deploy?: boolean }): void;
  (e: 'open-im'): void;
  (e: 'open-theme'): void;
  (e: 'toggle-pet'): void;
  (e: 'open-settings'): void;
  (e: 'toggle-mobile-sidebar'): void;
  (e: 'switch-project', projectId: string | null): void;
  (e: 'switch-session', sessionId: string): void;
  (e: 'new-session', title?: string): void;
  (e: 'browser-request-handled', nonce: number): void;
}>();

const { activeProvider, switchProviderOrModel } = useAiProviderStore();

// 核心面板与内置浏览器状态统一在所有 immediate watch 之前声明，彻底杜绝 TDZ 初始化崩溃
const rightPanelOpen = ref(false);
const browserDrawerVisible = ref(false);
const browserInitialUrl = ref('');

// ---- 模型能力联动（上下文窗口上限、图片视觉上传、思考等级选择器） ----
const modelCapTick = ref(0);
function refreshModelCapTick() {
  modelCapTick.value += 1;
}
const activeModelCapability = computed(() => {
  void modelCapTick.value;
  const p = activeProvider.value;
  return getEffectiveModelCapability(p?.id ?? null, p?.modelName || p?.providerType || '');
});
const selectedThinkingLevel = ref<ThinkingLevel>('off');
watch(
  activeModelCapability,
  (cap) => {
    selectedThinkingLevel.value = cap.supportsThinking
      ? (cap.thinkingLevel === 'off' ? 'medium' : cap.thinkingLevel)
      : 'off';
  },
  { immediate: true }
);
const selectedThinkingLabel = computed(
  () => THINKING_LEVEL_OPTIONS.find((o) => o.value === selectedThinkingLevel.value)?.label || '关闭',
);
const pendingImages = ref<Array<ChatImageInput & { previewUrl: string; sizeBytes: number }>>([]);
const imageInputRef = ref<HTMLInputElement | null>(null);

function triggerImagePicker() {
  if (!activeModelCapability.value.supportsVision) {
    ElMessage.warning('当前模型未开启图片视觉支持，可在右下角模型切换器中开启「视觉」或切换至视觉模型');
    return;
  }
  imageInputRef.value?.click();
}

async function addImageFiles(fileList: FileList | File[]) {
  const files = Array.from(fileList).filter((f) => f.type.startsWith('image/'));
  if (!files.length) return;
  if (!activeModelCapability.value.supportsVision) {
    ElMessage.warning('当前模型未开启图片视觉支持，已拦截图片上传');
    return;
  }
  const MAX_IMAGES = 4;
  const MAX_BYTES = 10 * 1024 * 1024;
  for (const file of files) {
    if (pendingImages.value.length >= MAX_IMAGES) {
      ElMessage.warning(`单次最多上传 ${MAX_IMAGES} 张图片`);
      break;
    }
    if (file.size > MAX_BYTES) {
      ElMessage.warning(`图片「${file.name}」超过 10MB 限制，已跳过`);
      continue;
    }
    const dataUrl = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result || ''));
      reader.onerror = () => reject(new Error('读取图片失败'));
      reader.readAsDataURL(file);
    });
    const commaIdx = dataUrl.indexOf(',');
    const dataBase64 = commaIdx >= 0 ? dataUrl.slice(commaIdx + 1) : dataUrl;
    pendingImages.value.push({
      name: file.name || `image-${Date.now()}.png`,
      mimeType: file.type || 'image/png',
      dataBase64,
      previewUrl: dataUrl,
      sizeBytes: file.size,
    });
  }
}

async function handleImageFileChange(e: Event) {
  const input = e.target as HTMLInputElement | null;
  if (input?.files?.length) {
    await addImageFiles(input.files);
    input.value = '';
  }
}

async function handleComposerPaste(e: ClipboardEvent) {
  const items = e.clipboardData?.items;
  if (!items) return;
  const imgFiles: File[] = [];
  for (const item of Array.from(items)) {
    if (item.type.startsWith('image/')) {
      const f = item.getAsFile();
      if (f) imgFiles.push(f);
    }
  }
  if (imgFiles.length) {
    e.preventDefault();
    await addImageFiles(imgFiles);
  }
}

async function handleComposerDrop(e: DragEvent) {
  const files = e.dataTransfer?.files;
  if (!files?.length) return;
  const imgFiles = Array.from(files).filter((f) => f.type.startsWith('image/'));
  if (imgFiles.length) {
    await addImageFiles(imgFiles);
  }
}

// ---- 办公文档工坊（纯本地 PPT / Word / Excel 生成与互转） ----
const showOfficeStudio = ref(false);

function getMessageOfficeBlueprints(content: string): OfficeBlueprint[] {
  return extractOfficeBlueprintsFromMarkdown(content);
}

async function exportOfficeBlueprint(bp: OfficeBlueprint) {
  try {
    const bytes =
      bp.kind === 'pptx'
        ? buildPptxBuffer(bp.spec)
        : bp.kind === 'docx'
          ? buildDocxBuffer(bp.spec)
          : buildXlsxBuffer(bp.spec);
    const safeTitle = (bp.title || 'office-document').replace(/[\\/:*?"<>|]+/g, '_').trim() || 'office-document';
    const fileName = `${safeTitle}.${bp.kind}`;
    const mimeMap = {
      pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
      docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
      xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    };
    if (isTauriRuntime()) {
      const savePath = await tauriApi.pickSavePath(fileName, bp.kind);
      if (!savePath) return;
      await tauriApi.saveBinaryFile(savePath, uint8ArrayToBase64(bytes));
      ElMessage.success(`已导出真实办公文件：${savePath}`);
    } else {
      downloadBinaryInBrowser(fileName, bytes, mimeMap[bp.kind]);
      ElMessage.success(`已触发下载：${fileName}`);
    }
  } catch (err) {
    ElMessage.error(`导出办公文件失败：${String(err)}`);
  }
}

function handleOfficeSendToChat(payload: { title: string; content: string }) {
  attachments.value.push({ name: payload.title, content: payload.content });
  ElMessage.success(`已将「${payload.title}」挂载到当前对话`);
}

// ---- M2/M3/M4: Hermes 记忆、技能/MCP、Git/Browser 抽屉、上下文透视与多引擎协同状态 ----
const memoryHubVisible = ref(false);
const memoryHubTab = ref<'memory' | 'skills' | 'mcp' | 'agents'>('memory');
const teamModalVisible = ref(false);
const gitDrawerVisible = ref(false);
const toolsPopoverVisible = ref(false);

// 消费来自 App.vue 的跨视图内置浏览器打开请求（组件首次挂载时也能立即生效）
watch(
  () => props.pendingBrowserRequest,
  (req) => {
    if (!req) return;
    if (req.url) {
      browserInitialUrl.value = req.url;
    }
    browserDrawerVisible.value = true;
    emit('browser-request-handled', req.nonce);
  },
  { immediate: true }
);
const skillDraftDialogVisible = ref(false);
const skillDraftForm = ref({ slug: '', name: '', description: '', instructions: '' });
const loadedSkills = ref<HermesSkillItem[]>(loadSkills());
const cacheStats = ref<PromptCacheMetrics | null>(null);
const pendingHandoffPacket = ref('');
const pendingHandoffNotice = ref('');
const runningTeamPipeline = ref(false);
const teamStageStatuses = ref<StageRunSnapshot[]>([]);

function refreshM2RuntimeCatalogs() {
  loadedSkills.value = loadSkills();
}

function openMemoryHub(tab: 'memory' | 'skills' | 'mcp' | 'agents') {
  memoryHubTab.value = tab;
  memoryHubVisible.value = true;
}

function handleEngineSwitched(payload: {
  fromName: string;
  toName: string;
  providerId: number;
  modelName?: string;
}) {
  if (!messages.value.length) return;
  const packet = buildSeamlessHandoffPacket({
    fromEngine: payload.fromName,
    toEngine: payload.toName,
    projectName: activeProject.value?.name || '个人 AI 助手',
    projectDir: activeProject.value?.projectDir || extraProjectDirs.value[0] || '',
    contextSummary: currentSession.value?.contextSummary || '',
    recentMessages: messages.value.slice(-6).map((m) => ({ role: m.role, content: m.content })),
  });
  pendingHandoffPacket.value = packet;
  pendingHandoffNotice.value = `${payload.fromName} → ${payload.toName}`;
  ElMessage.success(`已无感切换引擎：${payload.fromName} → ${payload.toName}（已自动挂载交接上下文）`);
}

async function handleLaunchTeam(payload: { task: string; stages: MultiEngineStageConfig[] }) {
  if (runningTeamPipeline.value || sending.value) return;
  const originalProviderId = activeProvider.value?.id ?? null;
  const originalModelName = activeProvider.value?.modelName || undefined;
  const proj = activeProject.value;
  const sid = currentSession.value?.id || props.sessionId || 'default';
  const frozenSnap = getOrCreateFrozenMemorySnapshot(sid);
  const skillCatalog = buildSkillCatalogPrompt(loadedSkills.value);
  const mcpCatalog = buildMcpCatalogPrompt(loadMcpServers());
  const sshCatalog = buildSshCatalogPrompt(loadSshHosts());

  messages.value.push({
    role: 'user',
    content: `【多引擎协同任务】\n${payload.task}`,
  });
  persistMessages();
  await scrollToBottom();

  const teamTaskId = `team-${Date.now()}`;
  emitPetTaskEvent({ type: 'start', taskId: teamTaskId, title: `多引擎协同（${payload.stages.length} 阶段）` });
  runningTeamPipeline.value = true;
  teamStageStatuses.value = payload.stages.map((s) => ({
    id: s.id,
    roleName: s.roleName,
    engineLabel: s.modelName || `引擎 #${s.providerId ?? '当前'}`,
    status: 'pending',
    output: '',
    elapsedMs: 0,
  }));

  try {
    const result = await executeMultiEnginePipeline({
      task: payload.task,
      stages: payload.stages,
      originalProviderId,
      originalModelName,
      switchEngine: async (providerId, modelName) => {
        await switchProviderOrModel(providerId, modelName);
      },
      onUpdate: (snapshots) => {
        teamStageStatuses.value = snapshots;
      },
      runStage: async (_stage, stagePrompt) => {
        const assembled = buildCacheFriendlyPrompt({
          sessionId: sid,
          stableSystemCore: '你是 DevNote Studio 多引擎协同流水线中的专家节点，请严格履行本阶段职责并输出清晰 Markdown。',
          frozenMemoryText: frozenSnap.combinedPrompt,
          skillCatalogText: [skillCatalog, mcpCatalog, sshCatalog].filter(Boolean).join('\n\n'),
          frozenProjectAnchor: proj ? `项目：${proj.name}` : '',
          dynamicModeText: getModePromptPrefix(activeMode.value, permissionMode.value),
          userMessage: stagePrompt,
        });
        cacheStats.value = getSessionCacheStats(sid);
        const dirs: string[] = [];
        if (proj?.projectDir) dirs.push(proj.projectDir);
        for (const d of extraProjectDirs.value) {
          if (!dirs.includes(d)) dirs.push(d);
        }
        const fullPrompt = [assembled.stablePrefix, assembled.dynamicTail].filter(Boolean).join('\n\n');
        return tauriApi.projectChatWorkspace({
          projectId: proj?.id || GENERAL_CHAT_NAMESPACE,
          projectName: proj?.name || '个人 AI 助手',
          projectRole: proj?.role || '开发者',
          directoryTree: proj ? proj.docs.map((d) => formatDocFullPath(d)).join('\n') : '',
          activeDocPath: activeDoc.value ? formatDocFullPath(activeDoc.value) : '',
          activeDocContent: activeDoc.value?.content || '',
          docsSnapshot: proj ? proj.docs.slice(0, 8).map((d) => ({ path: formatDocFullPath(d), content: d.content })) : [],
          contextSummary: currentSession.value?.contextSummary || null,
          learningAnchor: proj ? buildLearningAnchorText(proj) : null,
          history: [],
          userMessage: fullPrompt,
          projectPaths: dirs.length ? dirs : null,
          attachments: null,
        });
      },
    });

    messages.value.push({
      role: 'assistant',
      content: result.combinedMarkdown,
    });
    persistMessages();
    await scrollToBottom();
    emitPetTaskEvent({ type: 'complete', taskId: teamTaskId, title: '多引擎协同任务', detail: `${payload.stages.length} 个专家阶段全部完成` });
    ElMessage.success('多引擎协同任务已完成，已自动恢复原主引擎');
  } catch (err) {
    emitPetTaskEvent({ type: 'error', taskId: teamTaskId, title: '多引擎协同任务', detail: String(err).slice(0, 60) });
    ElMessage.error(`多引擎协同执行失败：${String(err)}`);
  } finally {
    runningTeamPipeline.value = false;
  }
}

// ---- 模式与权限状态 ----
const activeMode = ref<AssistantMode>(loadAssistantMode());
const permissionMode = ref<PermissionMode>(loadPermissionMode());

const activeModeMeta = computed(
  () => ASSISTANT_MODES.find((m) => m.id === activeMode.value) || ASSISTANT_MODES[0],
);
const activePermissionMeta = computed(
  () => PERMISSION_MODES.find((p) => p.id === permissionMode.value) || PERMISSION_MODES[1],
);

function selectMode(mode: AssistantMode) {
  activeMode.value = mode;
  saveAssistantMode(mode);
}

function selectPermission(mode: PermissionMode) {
  permissionMode.value = mode;
  savePermissionMode(mode);
  const meta = PERMISSION_MODES.find((p) => p.id === mode);
  if (meta) {
    ElMessage.success(`权限模式已切换为「${meta.shortLabel}」`);
  }
}

// ---- 当前项目与会话状态 ----
const projects = ref<ProjectRecord[]>(loadProjects());
const activeProject = computed<ProjectRecord | null>(() => {
  if (!props.projectId) return null;
  return projects.value.find((p) => p.id === props.projectId) || null;
});

const currentNamespace = computed(() =>
  props.projectId ? projectChatNamespace(props.projectId) : GENERAL_CHAT_NAMESPACE,
);

const currentSession = ref<ChatSessionRecord | null>(null);
const messages = ref<ChatMessageRecord[]>([]);

function refreshProjectData() {
  projects.value = loadProjects();
}

function loadActiveSession() {
  const state = loadChatSessions(currentNamespace.value, DEFAULT_ASSISTANT_GREETING);
  const found =
    state.sessions.find((s) => s.id === props.sessionId) ||
    state.sessions.find((s) => s.id === state.activeSessionId) ||
    state.sessions[0] ||
    null;
  currentSession.value = found;
  messages.value = found
    ? found.messages.filter((m) => !(m.role === 'assistant' && !m.content.trim() && !m.pendingActions?.length))
    : [];
}

function persistMessages() {
  const sid = currentSession.value?.id || props.sessionId;
  if (!sid) return;
  const toSave = messages.value.length ? messages.value : [DEFAULT_ASSISTANT_GREETING];
  const nextState = upsertSessionMessages(
    currentNamespace.value,
    sid,
    toSave,
    DEFAULT_ASSISTANT_GREETING,
  );
  currentSession.value = nextState.sessions.find((s) => s.id === sid) || nextState.sessions[0] || null;
  emit('sessions-updated');
}

watch(
  () => [props.projectId, props.sessionId],
  () => {
    refreshProjectData();
    loadActiveSession();
    // 切换会话/项目时清理上一会话遗留的引擎交接横幅，并刷新缓存遥测
    pendingHandoffNotice.value = '';
    pendingHandoffPacket.value = '';
    const sid = currentSession.value?.id || props.sessionId || '';
    cacheStats.value = sid ? getSessionCacheStats(sid) : null;
    // 切换项目或自由对话时，右侧画布默认保持收起
    if (!props.projectId) {
      rightPanelOpen.value = false;
    }
  },
  { immediate: true }
);

// ---- 聊天流式状态与附件 ----
const inputText = ref('');
const sending = ref(false);
const streamingReply = ref('');
const streamingActivities = ref<string[]>([]);
const attachments = ref<ChatAttachmentInput[]>([]);
const extraProjectDirs = ref<string[]>([]);
const scrollAreaRef = ref<HTMLElement | null>(null);
const textareaRef = ref<HTMLTextAreaElement | null>(null);

function autoResizeTextarea() {
  const el = textareaRef.value;
  if (!el) return;
  el.style.height = 'auto';
  const nextHeight = Math.min(Math.max(el.scrollHeight, 44), 180);
  el.style.height = `${nextHeight}px`;
}

watch(inputText, () => {
  void nextTick(autoResizeTextarea);
});

// ---- 模块 A: `@` 精准上下文引用 + Token 透视 ----
const activeRepoDir = computed(() => activeProject.value?.projectDir || extraProjectDirs.value[0] || '');
const workspaceFilesCache = ref<string[]>([]);
const mentionAttachments = ref<MentionAttachment[]>([]);
const mentionSelectedIndex = ref(0);

const activeAtState = computed(() => extractTrailingAtQuery(inputText.value));
const mentionCandidates = computed<MentionCandidate[]>(() => {
  if (!activeAtState.value.active) return [];
  return filterMentionCandidates(activeAtState.value.query, workspaceFilesCache.value, Boolean(activeRepoDir.value), 12);
});
const mentionMenuVisible = computed(
  () => activeAtState.value.active && mentionCandidates.value.length > 0,
);

watch(activeRepoDir, async (dir) => {
  if (!dir) {
    workspaceFilesCache.value = [];
    return;
  }
  try {
    const list = await tauriApi.listWorkspaceFilesForMention(dir, 500);
    workspaceFilesCache.value = list;
  } catch {
    workspaceFilesCache.value = [];
  }
}, { immediate: true });

watch(mentionCandidates, () => {
  mentionSelectedIndex.value = 0;
});

const contextBreakdown = computed(() => {
  const sid = currentSession.value?.id || props.sessionId || 'default';
  const snap = getOrCreateFrozenMemorySnapshot(sid);
  const skillText = buildSkillCatalogPrompt(loadedSkills.value);
  const mcpText = buildMcpCatalogPrompt(loadMcpServers());
  const mentionText = formatMentionAttachmentsPrompt(mentionAttachments.value);
  const historyText = messages.value.map((m) => m.content).join('\n');
  return computeContextBreakdown({
    systemText: getModePromptPrefix(activeMode.value, permissionMode.value),
    memoryText: snap.combinedPrompt,
    skillsText: `${skillText}\n${mcpText}`,
    mentionsText: mentionText,
    historyText,
    budgetTokens: activeModelCapability.value.contextWindow,
  });
});

async function selectMentionCandidate(cand: MentionCandidate) {
  const at = activeAtState.value;
  if (at.active) {
    inputText.value = `${inputText.value.slice(0, at.startIndex)} `;
  }
  const repo = activeRepoDir.value;
  if (cand.kind === 'git-diff') {
    if (!repo) {
      ElMessage.warning('请先关联本地源码目录后再引用 @git-diff');
      return;
    }
    try {
      const st = await tauriApi.gitWorkspaceStatus(repo);
      const diffs: string[] = [];
      for (const f of st.files.slice(0, 6)) {
        const d = await tauriApi.gitFileDiff(st.repoRoot, f.path);
        if (d) diffs.push(`### ${f.path}\n${d.slice(0, 2500)}`);
      }
      mentionAttachments.value = [
        ...mentionAttachments.value.filter((x) => x.id !== 'virtual:git-diff'),
        {
          id: 'virtual:git-diff',
          kind: 'git-diff',
          label: '@git-diff',
          path: 'git-diff',
          content: diffs.join('\n\n') || '当前工作区无未提交改动',
        },
      ];
    } catch (err) {
      ElMessage.warning(`读取 Git Diff 失败：${String(err)}`);
    }
    return;
  }
  if (cand.kind === 'git-status') {
    if (!repo) {
      ElMessage.warning('请先关联本地源码目录后再引用 @git-status');
      return;
    }
    try {
      const st = await tauriApi.gitWorkspaceStatus(repo);
      const text = `分支: ${st.branch}\n干净: ${st.clean}\n变更文件:\n${st.files.map((f) => `${f.status} ${f.path}`).join('\n') || '(无)'}`;
      mentionAttachments.value = [
        ...mentionAttachments.value.filter((x) => x.id !== 'virtual:git-status'),
        { id: 'virtual:git-status', kind: 'git-status', label: '@git-status', path: 'git-status', content: text },
      ];
    } catch (err) {
      ElMessage.warning(`读取 Git 状态失败：${String(err)}`);
    }
    return;
  }
  if (!repo || !cand.path) {
    ElMessage.warning('请先为当前项目绑定本地源码目录');
    return;
  }
  try {
    const read = await tauriApi.readWorkspaceFileForMention(repo, cand.path);
    mentionAttachments.value = [
      ...mentionAttachments.value.filter((x) => x.id !== cand.id),
      {
        id: cand.id,
        kind: 'file',
        label: `@${cand.path}`,
        path: cand.path,
        content: read,
      },
    ];
  } catch (err) {
    ElMessage.warning(`读取引用文件失败：${String(err)}`);
  }
}

function handleSwitchWorktreeDir(nextPath: string) {
  if (!nextPath) return;
  if (activeProject.value) {
    updateProject(activeProject.value.id, { projectDir: nextPath });
    refreshProjectData();
    emit('projects-updated');
  } else {
    extraProjectDirs.value = [nextPath, ...extraProjectDirs.value.filter((d) => d !== nextPath)];
  }
  gitDrawerVisible.value = false;
  ElMessage.success(`已切换当前工作目录至 Worktree：${nextPath}`);
}

function openSaveSkillDraft(msgIdx: number) {
  const assistantMsg = messages.value[msgIdx];
  if (!assistantMsg || assistantMsg.role !== 'assistant') return;
  const prevUser = [...messages.value.slice(0, msgIdx)].reverse().find((m) => m.role === 'user');
  const draft = extractSkillDraftFromTurn(prevUser?.content || '常用开发技巧', assistantMsg.content);
  skillDraftForm.value = { ...draft };
  skillDraftDialogVisible.value = true;
}

function confirmSaveSkillDraft() {
  if (!skillDraftForm.value.name.trim() || !skillDraftForm.value.instructions.trim()) {
    ElMessage.warning('请填写技能名称和执行指令');
    return;
  }
  upsertSkill({
    slug: skillDraftForm.value.slug.trim() || `custom-skill-${Date.now()}`,
    name: skillDraftForm.value.name.trim(),
    description: skillDraftForm.value.description.trim() || '从对话沉淀的可复用技能',
    instructions: skillDraftForm.value.instructions.trim(),
    enabled: true,
    source: 'user',
  });
  refreshM2RuntimeCatalogs();
  skillDraftDialogVisible.value = false;
  ElMessage.success(`已沉淀为可复用 Skill：「${skillDraftForm.value.name.trim()}」`);
}

// ---- `/` 命令与技能浮层 ----
const slashSelectedIndex = ref(0);
const enabledSkillCandidates = computed(() =>
  loadedSkills.value
    .filter((s) => s.enabled)
    .map((s) => ({ slug: s.slug, name: s.name, description: s.description, instructions: s.instructions })),
);
const slashCandidates = computed<SlashCommandItem[]>(() =>
  filterSlashCommands(inputText.value, props.enabledPluginIds, enabledSkillCandidates.value),
);
const slashMenuVisible = computed(() => {
  const trimmed = inputText.value.trim();
  return trimmed.startsWith('/') && !trimmed.includes('\n') && !trimmed.includes(' ') && slashCandidates.value.length > 0;
});

watch(slashCandidates, () => {
  slashSelectedIndex.value = 0;
});

function handleComposerKeydown(e: KeyboardEvent) {
  if (mentionMenuVisible.value) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      mentionSelectedIndex.value = (mentionSelectedIndex.value + 1) % mentionCandidates.value.length;
      return;
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault();
      mentionSelectedIndex.value =
        (mentionSelectedIndex.value - 1 + mentionCandidates.value.length) % mentionCandidates.value.length;
      return;
    }
    if (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey)) {
      e.preventDefault();
      const chosen = mentionCandidates.value[mentionSelectedIndex.value];
      if (chosen) void selectMentionCandidate(chosen);
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      inputText.value = inputText.value.slice(0, activeAtState.value.startIndex);
      return;
    }
  }

  if (slashMenuVisible.value) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      slashSelectedIndex.value = (slashSelectedIndex.value + 1) % slashCandidates.value.length;
      return;
    }
    if (e.key === 'ArrowUp') {
      e.preventDefault();
      slashSelectedIndex.value =
        (slashSelectedIndex.value - 1 + slashCandidates.value.length) % slashCandidates.value.length;
      return;
    }
    if (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey)) {
      e.preventDefault();
      const chosen = slashCandidates.value[slashSelectedIndex.value];
      if (chosen) {
        void executeSlashCommand(chosen);
      }
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      inputText.value = '';
      return;
    }
  }

  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    void handleSend();
  }
}

async function executeSlashCommand(item: SlashCommandItem) {
  inputText.value = '';
  if (item.modeSwitch) {
    selectMode(item.modeSwitch);
    ElMessage.success(`已切换至「${ASSISTANT_MODES.find((m) => m.id === item.modeSwitch)?.label}」`);
    return;
  }
  if (item.actionType === 'new') {
    emit('new-chat');
    return;
  }
  if (item.actionType === 'compact') {
    await compactCurrentSession();
    return;
  }
  if (item.actionType === 'analyze') {
    await runProjectAnalysis();
    return;
  }
  if (item.actionType === 'open_memory') {
    openMemoryHub('memory');
    return;
  }
  if (item.actionType === 'open_skills') {
    openMemoryHub('skills');
    return;
  }
  if (item.actionType === 'open_mcp') {
    openMemoryHub('mcp');
    return;
  }
  if (item.actionType === 'open_agents') {
    openMemoryHub('agents');
    return;
  }
  if (item.actionType === 'open_team') {
    teamModalVisible.value = true;
    return;
  }
  if (item.actionType === 'open_ssh') {
    emit('open-ssh', { deploy: false });
    return;
  }
  if (item.actionType === 'deploy_project') {
    emit('open-ssh', { deploy: true });
    return;
  }
  if (item.actionType === 'open_theme') {
    emit('open-theme');
    return;
  }
  if (item.actionType === 'toggle_pet') {
    emit('toggle-pet');
    return;
  }
  if (item.actionType === 'open_git') {
    gitDrawerVisible.value = true;
    return;
  }
  if (item.actionType === 'open_browser') {
    browserDrawerVisible.value = true;
    return;
  }
  if (item.actionType === 'open_im') {
    emit('open-im');
    return;
  }
  if (item.actionType === 'switch_project_cmd') {
    await runProjectSessionCommand('/projects');
    return;
  }
  if (item.actionType === 'switch_session_cmd') {
    await runProjectSessionCommand('/sessions');
    return;
  }
  if (item.actionType === 'open_plugin' && item.pluginId) {
    emit('open-plugin', item.pluginId as PluginId);
    return;
  }
  if (item.promptTemplate) {
    await sendMessage(item.promptTemplate);
  }
}

async function runProjectSessionCommand(rawInput: string): Promise<boolean> {
  const state = loadChatSessions(currentNamespace.value, DEFAULT_ASSISTANT_GREETING);
  const parsed = parseProjectSessionCommand({
    input: rawInput,
    projects: projects.value.map((p) => ({ id: p.id, name: p.name, projectDir: p.projectDir })),
    currentProjectId: props.projectId,
    currentSessions: state.sessions.map((s) => ({ id: s.id, title: s.title, updatedAt: s.updatedAt })),
    currentSessionId: currentSession.value?.id || props.sessionId || null,
  });
  if (!parsed.matched) return false;

  if (parsed.action === 'switch_project') {
    emit('switch-project', parsed.projectId ?? null);
    ElMessage.success(parsed.replyText);
    return true;
  }
  if (parsed.action === 'switch_general') {
    emit('switch-project', null);
    ElMessage.success(parsed.replyText);
    return true;
  }
  if (parsed.action === 'switch_session' && parsed.sessionId) {
    emit('switch-session', parsed.sessionId);
    ElMessage.success(parsed.replyText);
    return true;
  }
  if (parsed.action === 'new_session') {
    emit('new-session', parsed.newSessionTitle);
    ElMessage.success(parsed.replyText);
    return true;
  }
  messages.value.push({ role: 'assistant', content: parsed.replyText });
  persistMessages();
  await scrollToBottom();
  return true;
}

// ---- 右侧按需画布（默认隐藏；rightPanelOpen 已在上方 immediate watch 前声明） ----
const rightTab = ref<'docs' | 'outline'>('docs');
const editingDocId = ref<string | null>(null);
const editingDocContent = ref('');
const analyzingProject = ref(false);
const analysisStreamPreview = ref('');

const activeDoc = computed<ProjectDocRecord | null>(() => {
  const proj = activeProject.value;
  if (!proj || !proj.docs.length) return null;
  return proj.docs.find((d) => d.id === proj.activeDocId) || proj.docs[0] || null;
});

function selectDoc(doc: ProjectDocRecord) {
  if (!activeProject.value) return;
  editingDocId.value = null;
  updateProject(activeProject.value.id, { activeDocId: doc.id });
  refreshProjectData();
}

function startEditDoc(doc: ProjectDocRecord) {
  editingDocId.value = doc.id;
  editingDocContent.value = doc.content;
}

async function saveEditedDoc(doc: ProjectDocRecord) {
  if (!activeProject.value) return;
  updateProjectDoc(activeProject.value.id, doc.id, { content: editingDocContent.value });
  editingDocId.value = null;
  refreshProjectData();
  emit('projects-updated');
  ElMessage.success(`已保存文档「${doc.title}」`);
  // 自动同步更新至资料库
  await syncDocToKnowledgeBase(activeProject.value.name, doc.title, editingDocContent.value, true);
}

async function createNewProjectDoc() {
  if (!activeProject.value) return;
  try {
    const { value } = await ElMessageBox.prompt('请输入新文档标题：', '新建项目文档', {
      confirmButtonText: '创建',
      cancelButtonText: '取消',
      inputPlaceholder: '例如：核心接口设计',
      inputValidator: (v) => (v && v.trim().length > 0 ? true : '文档标题不能为空'),
    });
    createProjectDoc(activeProject.value.id, value.trim(), `# ${value.trim()}\n\n`);
    refreshProjectData();
    emit('projects-updated');
    ElMessage.success('已创建项目文档');
  } catch {
    // cancelled
  }
}

async function removeProjectDocWithConfirm(doc: ProjectDocRecord) {
  if (!activeProject.value) return;
  try {
    await ElMessageBox.confirm(`确认删除项目文档「${doc.title}」吗？`, '删除文档', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    deleteProjectDoc(activeProject.value.id, doc.id);
    refreshProjectData();
    emit('projects-updated');
    ElMessage.success('已删除文档');
  } catch {
    // cancelled
  }
}

async function syncDocToKnowledgeBase(
  projectName: string,
  docTitle: string,
  content: string,
  silent = false,
) {
  if (!content.trim()) return;
  try {
    await tauriApi.syncProjectDocToKnowledge(projectName, docTitle, content);
    if (!silent) {
      ElMessage.success(`已自动沉淀至资料库「项目知识库/${projectName}/${docTitle}.md」`);
    }
  } catch (err) {
    if (!silent) {
      ElMessage.warning(`同步资料库失败：${String(err)}`);
    }
  }
}

// ---- 保留项目源码分析并自动沉淀至内置「资料库」 ----
async function runProjectAnalysis() {
  if (analyzingProject.value) return;
  let targetDir = activeProject.value?.projectDir?.trim() || extraProjectDirs.value[0] || '';
  if (!targetDir) {
    try {
      const picked = await tauriApi.pickDirectory();
      if (!picked) return;
      targetDir = picked;
      if (activeProject.value) {
        updateProject(activeProject.value.id, { projectDir: picked });
        refreshProjectData();
        emit('projects-updated');
      } else if (!extraProjectDirs.value.includes(picked)) {
        extraProjectDirs.value.push(picked);
      }
    } catch (err) {
      ElMessage.error(`选择本地项目目录失败：${String(err)}`);
      return;
    }
  }

  const projectName =
    activeProject.value?.name ||
    targetDir.split(/[\\/]/).filter(Boolean).pop() ||
    '未命名项目';
  const targetRole = activeProject.value?.role || '全栈架构师';

  const analyzeTaskId = `analyze-${Date.now()}`;
  emitPetTaskEvent({ type: 'start', taskId: analyzeTaskId, title: `源码分析：${projectName}` });
  analyzingProject.value = true;
  analysisStreamPreview.value = '';
  if (activeProject.value) {
    rightPanelOpen.value = true;
    rightTab.value = 'docs';
  }

  let unlistenScan: UnlistenFn | null = null;
  try {
    unlistenScan = await tauriApi.onProjectAiScanStream((p) => {
      if (p?.delta) analysisStreamPreview.value += p.delta;
    });
    let report = '';
    try {
      report = await tauriApi.aiScanProjectDirectory(targetDir, targetRole);
    } catch {
      const summary = await tauriApi.scanLocalProject(targetDir);
      report = await tauriApi.analyzeProjectArchitecture(summary.promptContext, targetRole);
    }

    const finalReport = (report || analysisStreamPreview.value).trim();
    if (!finalReport) {
      ElMessage.warning('项目分析未生成有效内容，请检查 AI 引擎配置');
      return;
    }

    const docTitle = '项目源码架构分析';
    if (activeProject.value) {
      const existing = activeProject.value.docs.find((d) => d.title === docTitle);
      if (existing) {
        updateProjectDoc(activeProject.value.id, existing.id, { content: finalReport });
        updateProject(activeProject.value.id, { activeDocId: existing.id });
      } else {
        createProjectDoc(activeProject.value.id, docTitle, finalReport, '项目分析');
      }
      refreshProjectData();
      emit('projects-updated');
    }

    // 自动沉淀到内置「资料库」并建立 SQLite FTS5 索引
    await syncDocToKnowledgeBase(projectName, docTitle, finalReport, false);

    // 同步追加一条简洁助手消息，方便在对话流中直接阅读和追问
    messages.value.push({
      role: 'assistant',
      content: `已完成项目「${projectName}」源码分析，并自动沉淀至内置资料库 \`项目知识库/${projectName}/${docTitle}.md\`。\n\n${finalReport}`,
    });
    persistMessages();
    await scrollToBottom();
    emitPetTaskEvent({ type: 'complete', taskId: analyzeTaskId, title: `源码分析：${projectName}`, detail: '已沉淀至内置资料库' });
  } catch (err) {
    if (!isStreamCancelled(err)) {
      emitPetTaskEvent({ type: 'error', taskId: analyzeTaskId, title: `源码分析：${projectName}`, detail: String(err).slice(0, 60) });
      ElMessage.error(`项目源码分析失败：${String(err)}`);
    }
  } finally {
    if (unlistenScan) unlistenScan();
    analyzingProject.value = false;
  }
}

// ---- 附件与目录挂载（含 PPT / Word / Excel / CSV / PDF 本地解析） ----
async function attachLocalFile() {
  try {
    const paths = await tauriApi.pickFiles(true, [
      'pptx',
      'docx',
      'xlsx',
      'csv',
      'pdf',
      'md',
      'markdown',
      'txt',
      'json',
      'html',
      'ts',
      'java',
      'rs',
      'py',
    ]);
    const officeExts = new Set(['pptx', 'docx', 'xlsx', 'csv', 'pdf']);
    for (const p of paths) {
      const name = p.split(/[\\/]/).pop() || p;
      const ext = (name.split('.').pop() || '').toLowerCase();
      const content = officeExts.has(ext)
        ? await tauriApi.parseOfficeDocument(p)
        : await tauriApi.extractResumeAttachmentText(p);
      attachments.value.push({ name, content });
    }
    if (paths.length) {
      ElMessage.success(`已挂载并解析 ${paths.length} 个参考文件`);
    }
  } catch (err) {
    ElMessage.error(`读取附件失败：${String(err)}`);
  }
}

async function bindLocalProjectDir() {
  try {
    const dir = await tauriApi.pickDirectory();
    if (!dir) return;
    if (activeProject.value) {
      updateProject(activeProject.value.id, { projectDir: dir });
      refreshProjectData();
      emit('projects-updated');
      ElMessage.success(`已绑定本地源码目录：${dir}`);
    } else if (!extraProjectDirs.value.includes(dir)) {
      extraProjectDirs.value.push(dir);
      ElMessage.success(`已挂载只读源码目录：${dir}`);
    }
  } catch (err) {
    ElMessage.error(`选择目录失败：${String(err)}`);
  }
}

// ---- 压缩上下文 (/compact) ----
async function compactCurrentSession() {
  if (messages.value.length < 4) {
    ElMessage.info('当前对话较短，暂无需压缩上下文');
    return;
  }
  try {
    const summary = await tauriApi.compactProjectChat({
      projectName: activeProject.value?.name || '日常对话',
      existingSummary: currentSession.value?.contextSummary || null,
      history: messages.value.slice(0, -2).map((m) => ({ role: m.role, content: m.content })),
    });
    if (currentSession.value) {
      updateSessionCompaction(
        currentNamespace.value,
        currentSession.value.id,
        summary,
        messages.value.length - 2,
        DEFAULT_ASSISTANT_GREETING,
      );
      loadActiveSession();
      ElMessage.success('已压缩早期对话上下文以节省 Token');
    }
  } catch (err) {
    ElMessage.error(`上下文压缩失败：${String(err)}`);
  }
}

// ---- 发送消息与流式响应 ----
const streamingView = computed(() => splitStreamingWorkspaceReply(streamingReply.value));

async function scrollToBottom() {
  await nextTick();
  if (scrollAreaRef.value) {
    scrollAreaRef.value.scrollTop = scrollAreaRef.value.scrollHeight;
  }
}

async function handleSend() {
  const raw = inputText.value.trim();
  if ((!raw && pendingImages.value.length === 0) || sending.value) return;

  if (raw.startsWith('/')) {
    // 支持 /browser <url> 直接打开内置浏览器
    const browserMatch = raw.match(/^\/browser\s+(.+)$/i);
    if (browserMatch) {
      inputText.value = '';
      browserInitialUrl.value = browserMatch[1].trim();
      browserDrawerVisible.value = true;
      return;
    }
    // 支持项目/会话切换命令（/projects, /project <arg>, /general, /sessions, /session <arg>, /new [title], /status）
    if (await runProjectSessionCommand(raw)) {
      inputText.value = '';
      return;
    }
    const exact = filterSlashCommands(raw, props.enabledPluginIds, enabledSkillCandidates.value).find(
      (c) => c.command.toLowerCase() === raw.split(/\s+/)[0].toLowerCase(),
    );
    if (exact && !raw.includes(' ')) {
      await executeSlashCommand(exact);
      return;
    }
  }

  inputText.value = '';
  await sendMessage(raw || '请分析我上传的图片内容。');
}

async function sendMessage(text: string) {
  if ((!text.trim() && pendingImages.value.length === 0) || sending.value) return;
  const attachedNames = [
    ...attachments.value.map((a) => a.name),
    ...pendingImages.value.map((img) => `[图片] ${img.name}`),
  ];
  const userTurn: ChatMessageRecord = {
    role: 'user',
    content: text.trim(),
    ...(attachedNames.length ? { attachments: attachedNames } : {}),
  };
  messages.value.push(userTurn);
  persistMessages();
  await scrollToBottom();

  const payloadAttachments = [...attachments.value];
  attachments.value = [];
  const payloadImages: ChatImageInput[] = pendingImages.value.map(({ name, mimeType, dataBase64 }) => ({
    name,
    mimeType,
    dataBase64,
  }));
  pendingImages.value = [];
  const mentionPromptBlock = formatMentionAttachmentsPrompt(mentionAttachments.value);
  mentionAttachments.value = [];

  const chatTaskId = `chat-${Date.now()}`;
  const taskLabel = text.trim().length > 18 ? `${text.trim().slice(0, 18)}…` : text.trim();
  emitPetTaskEvent({ type: 'start', taskId: chatTaskId, title: `AI 对话：${taskLabel}` });
  sending.value = true;
  streamingReply.value = '';
  streamingActivities.value = [];

  let unlistenStream: UnlistenFn | null = null;
  let unlistenAct: UnlistenFn | null = null;
  try {
    unlistenStream = await tauriApi.onProjectChatStream((p) => {
      if (p?.delta) {
        streamingReply.value += p.delta;
        void scrollToBottom();
      }
    });
    unlistenAct = await tauriApi.onProjectChatActivity((p) => {
      if (p?.delta) {
        streamingActivities.value = [...streamingActivities.value, p.delta];
      }
    });

    const proj = activeProject.value;
    const sid = currentSession.value?.id || props.sessionId || 'default';
    const frozenSnap = getOrCreateFrozenMemorySnapshot(sid);
    const skillCatalog = buildSkillCatalogPrompt(loadedSkills.value);
    const mcpCatalog = buildMcpCatalogPrompt(loadMcpServers());
    const sshCatalog = buildSshCatalogPrompt(loadSshHosts());
    const modePrefix = getModePromptPrefix(activeMode.value, permissionMode.value);
    const handoffBlock = pendingHandoffPacket.value ? `${pendingHandoffPacket.value}\n\n` : '';
    const assembled = buildCacheFriendlyPrompt({
      sessionId: sid,
      stableSystemCore:
        '你是 DevNote Studio 助手。当用户明确告知个人习惯/编码规范或长期事实时，可在回复末尾附带 <memory_update target="user|memory" op="add">简洁要点</memory_update> 沉淀记忆。',
      frozenMemoryText: frozenSnap.combinedPrompt,
      skillCatalogText: [skillCatalog, mcpCatalog, sshCatalog].filter(Boolean).join('\n\n'),
      frozenProjectAnchor: proj ? `项目：${proj.name}` : '',
      dynamicModeText: `${modePrefix}${handoffBlock ? `\n${handoffBlock}` : ''}${mentionPromptBlock ? `\n${mentionPromptBlock}` : ''}`,
      userMessage: text.trim(),
    });
    cacheStats.value = getSessionCacheStats(sid);
    pendingHandoffPacket.value = '';
    pendingHandoffNotice.value = '';

    const historyTurns = messages.value
      .slice(0, -1)
      .slice(-12)
      .map((m) => ({ role: m.role, content: m.content }));

    const dirs: string[] = [];
    if (proj?.projectDir) dirs.push(proj.projectDir);
    for (const d of extraProjectDirs.value) {
      if (!dirs.includes(d)) dirs.push(d);
    }

    const rawReply = await tauriApi.projectChatWorkspace({
      projectId: proj?.id || GENERAL_CHAT_NAMESPACE,
      projectName: proj?.name || '个人 AI 助手',
      projectRole: proj?.role || '开发者',
      directoryTree: proj
        ? proj.docs.map((d) => formatDocFullPath(d)).join('\n')
        : '',
      activeDocPath: activeDoc.value ? formatDocFullPath(activeDoc.value) : '',
      activeDocContent: activeDoc.value?.content || '',
      docsSnapshot: proj
        ? proj.docs.slice(0, 12).map((d) => ({ path: formatDocFullPath(d), content: d.content }))
        : [],
      contextSummary: currentSession.value?.contextSummary || null,
      learningAnchor: proj ? buildLearningAnchorText(proj) : null,
      history: historyTurns,
      userMessage: [assembled.stablePrefix, assembled.dynamicTail].filter(Boolean).join('\n\n'),
      projectPaths: dirs.length ? dirs : null,
      attachments: payloadAttachments.length ? payloadAttachments : null,
      thinkingLevel: activeModelCapability.value.supportsThinking ? selectedThinkingLevel.value : 'off',
      maxOutputTokens: activeModelCapability.value.maxOutputTokens,
      images: payloadImages.length ? payloadImages : null,
    });

    const memExtracted = extractMemoryUpdates(rawReply || streamingReply.value);
    if (memExtracted.updates.length > 0) {
      applyMemoryUpdates(memExtracted.updates);
      ElMessage.success(`Hermes 已自动沉淀 ${memExtracted.updates.length} 条长期记忆（新会话生效以保护缓存）`);
    }

    const parsed = parseWorkspaceReply(memExtracted.cleanText);

    // 同步 Hermes 学习大纲与阶段小结（仅在项目文件夹内持久化）
    if (proj && parsed.learningOutline?.length) {
      upsertProjectLearningOutline(proj.id, parsed.learningOutline, parsed.learningOutlineReplace);
      refreshProjectData();
      emit('projects-updated');
    }
    if (proj && parsed.learningSummary) {
      addProjectLearningSummary(proj.id, parsed.learningSummary);
      refreshProjectData();
      emit('projects-updated');
    }

    const assistantMsg: ChatMessageRecord = {
      role: 'assistant',
      content: parsed.displayMarkdown || rawReply.trim(),
      ...(streamingActivities.value.length ? { activities: [...streamingActivities.value] } : {}),
    };

    // 依据 4 档权限模式决定动作预览 vs 自动应用（delete_doc 永远不自动放行）
    if (proj && parsed.actions.length > 0 && permissionMode.value !== 'plan') {
      if (shouldAutoApplyActions(permissionMode.value, parsed.actions)) {
        const applied = applyProjectAiActions(proj.id, parsed.actions);
        if (applied) {
          assistantMsg.changeBatch = applied.batch;
          assistantMsg.autoApplied = true;
          refreshProjectData();
          emit('projects-updated');
          // 同步新建/更新的文档到资料库
          for (const item of applied.batch.items) {
            if (item.docId && (item.kind === 'create_doc' || item.kind === 'update_doc' || item.kind === 'append_doc')) {
              const target = applied.project.docs.find((d) => d.id === item.docId);
              if (target) {
                void syncDocToKnowledgeBase(applied.project.name, target.title, target.content, true);
              }
            }
          }
        }
      } else {
        assistantMsg.pendingActions = parsed.actions;
        assistantMsg.pendingStatus = 'pending';
      }
    }

    messages.value.push(assistantMsg);
    persistMessages();
    await scrollToBottom();
    emitPetTaskEvent({ type: 'complete', taskId: chatTaskId, title: `AI 对话：${taskLabel}` });
  } catch (err) {
    if (isStreamCancelled(err)) {
      emitPetTaskEvent({ type: 'complete', taskId: chatTaskId, title: `AI 对话：${taskLabel}`, detail: '已手动停止' });
      if (streamingReply.value.trim()) {
        messages.value.push({
          role: 'assistant',
          content: streamingReply.value.trim(),
          cancelled: true,
        });
        persistMessages();
      }
    } else {
      emitPetTaskEvent({ type: 'error', taskId: chatTaskId, title: `AI 对话：${taskLabel}`, detail: String(err).slice(0, 60) });
      ElMessage.error(String(err));
    }
  } finally {
    if (unlistenStream) unlistenStream();
    if (unlistenAct) unlistenAct();
    sending.value = false;
    streamingReply.value = '';
    streamingActivities.value = [];
  }
}

async function stopStreaming() {
  try {
    await tauriApi.cancelAiStream('project-chat');
  } catch {
    // ignore
  }
}

// ---- DEC-005 变更确认与不可绕过删除保护 ----
async function confirmPendingActions(msgIdx: number) {
  const proj = activeProject.value;
  const msg = messages.value[msgIdx];
  if (!proj || !msg?.pendingActions?.length) return;

  const hasDelete = msg.pendingActions.some((a) => a.type === 'delete_doc');
  if (hasDelete) {
    const targets = msg.pendingActions
      .filter((a) => a.type === 'delete_doc')
      .map((a) => (a.type === 'delete_doc' ? a.path : ''))
      .filter(Boolean)
      .join('、');
    try {
      await ElMessageBox.confirm(
        `本次变更包含删除项目文档操作（${targets}），删除后文档将移出项目目录。确认执行吗？`,
        '二次确认删除文档',
        {
          type: 'warning',
          confirmButtonText: '确认删除并应用',
          cancelButtonText: '取消',
          confirmButtonClass: 'el-button--danger',
        },
      );
    } catch {
      return;
    }
  }

  const applied = applyProjectAiActions(proj.id, msg.pendingActions);
  if (!applied) {
    ElMessage.warning('没有可应用的有效文档变更');
    return;
  }

  messages.value[msgIdx] = {
    ...msg,
    pendingStatus: 'applied',
    changeBatch: applied.batch,
  };
  persistMessages();
  refreshProjectData();
  emit('projects-updated');
  ElMessage.success(`已应用 ${applied.batch.items.length} 项文档变更`);

  for (const item of applied.batch.items) {
    if (item.docId && (item.kind === 'create_doc' || item.kind === 'update_doc' || item.kind === 'append_doc')) {
      const target = applied.project.docs.find((d) => d.id === item.docId);
      if (target) {
        void syncDocToKnowledgeBase(applied.project.name, target.title, target.content, true);
      }
    }
  }
}

function dismissPendingActions(msgIdx: number) {
  const msg = messages.value[msgIdx];
  if (!msg) return;
  messages.value[msgIdx] = { ...msg, pendingStatus: 'dismissed' };
  persistMessages();
}

async function pushPendingActionsToRemoteApproval(msgIdx: number) {
  const proj = activeProject.value;
  const msg = messages.value[msgIdx];
  if (!proj || !msg?.pendingActions?.length) return;
  const summary = msg.pendingActions.map((a) => describeAction(a)).join('；').slice(0, 180);
  createApprovalRequest({
    title: `项目文档变更：${proj.name}（${msg.pendingActions.length} 项）`,
    summary,
    actionType: 'workspace_write',
    payload: {
      projectId: proj.id,
      sessionId: currentSession.value?.id || props.sessionId,
      msgIdx,
      actions: msg.pendingActions,
    },
  });
  try {
    await tauriApi.syncWebKvSet({
      [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(loadRemoteApprovals()),
    });
  } catch {
    // local approval queue already updated
  }
  window.dispatchEvent(new CustomEvent('devnote:approvals-updated'));
  ElMessage.success('已推送至跨端远程审批队列，可在手机/局域网页面远程批准执行');
}

async function handleRemoteApprovalResolved(e: Event) {
  const custom = e as CustomEvent<{ id?: string; decision?: 'approved' | 'rejected'; item?: RemoteApprovalItem }>;
  const item = custom.detail?.item;
  const decision = custom.detail?.decision;
  if (!item || item.actionType !== 'workspace_write' || item.executed) return;
  const payload = item.payload || {};
  const targetProjectId = typeof payload.projectId === 'string' ? payload.projectId : activeProject.value?.id;
  const actions = Array.isArray(payload.actions) ? (payload.actions as ProjectWorkspaceAction[]) : [];
  const msgIdx = typeof payload.msgIdx === 'number' ? payload.msgIdx : -1;

  if (decision === 'rejected') {
    if (msgIdx >= 0 && messages.value[msgIdx]?.pendingStatus === 'pending') {
      dismissPendingActions(msgIdx);
    }
    const next = markApprovalExecuted(item.id, '已远程拒绝文档变更');
    try {
      await tauriApi.syncWebKvSet({ [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(next) });
    } catch {
      // ignore
    }
    return;
  }

  if (!targetProjectId || !actions.length) {
    const next = markApprovalExecuted(item.id, '缺少有效的项目或变更载荷');
    try {
      await tauriApi.syncWebKvSet({ [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(next) });
    } catch {
      // ignore
    }
    return;
  }

  const applied = applyProjectAiActions(targetProjectId, actions);
  if (applied) {
    if (msgIdx >= 0 && messages.value[msgIdx]) {
      messages.value[msgIdx] = {
        ...messages.value[msgIdx],
        pendingStatus: 'applied',
        changeBatch: applied.batch,
      };
      persistMessages();
    }
    refreshProjectData();
    emit('projects-updated');
    for (const batchItem of applied.batch.items) {
      if (
        batchItem.docId &&
        (batchItem.kind === 'create_doc' || batchItem.kind === 'update_doc' || batchItem.kind === 'append_doc')
      ) {
        const target = applied.project.docs.find((d) => d.id === batchItem.docId);
        if (target) {
          void syncDocToKnowledgeBase(applied.project.name, target.title, target.content, true);
        }
      }
    }
    const next = markApprovalExecuted(item.id, `已远程批准并应用 ${applied.batch.items.length} 项文档变更`);
    try {
      await tauriApi.syncWebKvSet({ [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(next) });
    } catch {
      // ignore
    }
    ElMessage.success(`远程审批通过：已应用 ${applied.batch.items.length} 项文档变更`);
  } else {
    const next = markApprovalExecuted(item.id, '无可应用的有效文档变更');
    try {
      await tauriApi.syncWebKvSet({ [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(next) });
    } catch {
      // ignore
    }
  }
}

function undoChangeBatch(msgIdx: number) {
  const proj = activeProject.value;
  const msg = messages.value[msgIdx];
  if (!proj || !msg?.changeBatch || msg.changeBatch.reverted) return;
  const restored = revertProjectChangeBatch(proj.id, msg.changeBatch);
  if (restored) {
    messages.value[msgIdx] = {
      ...msg,
      changeBatch: { ...msg.changeBatch, reverted: true },
    };
    persistMessages();
    refreshProjectData();
    emit('projects-updated');
    ElMessage.success('已撤销本次文档变更');
  }
}

function describeAction(act: ProjectWorkspaceAction): string {
  switch (act.type) {
    case 'create_dir':
      return `创建目录：${act.path}`;
    case 'create_doc':
      return `新建文档：${act.path || act.title}`;
    case 'update_doc':
      return `更新文档：${act.path || act.title}`;
    case 'append_doc':
      return `追加文档：${act.path || act.title}`;
    case 'move_doc':
      return `移动文档：${act.fromPath} → ${act.toPath || act.toTitle || ''}`;
    case 'rename_dir':
      return `重命名目录：${act.fromPath} → ${act.toPath}`;
    case 'delete_doc':
      return `删除文档（需确认）：${act.path}`;
  }
}

async function copyMessage(content: string) {
  try {
    await navigator.clipboard.writeText(content);
    ElMessage.success('已复制到剪贴板');
  } catch {
    ElMessage.warning('复制失败');
  }
}

async function regenerateLastReply() {
  if (sending.value) return;
  const lastUserIdx = [...messages.value].reverse().findIndex((m) => m.role === 'user');
  if (lastUserIdx < 0) return;
  const realIdx = messages.value.length - 1 - lastUserIdx;
  const prompt = messages.value[realIdx].content;
  messages.value = messages.value.slice(0, realIdx);
  persistMessages();
  await sendMessage(prompt);
}

function cycleOutlineStatus(nodeId: string, current: LearningNodeStatus) {
  if (!activeProject.value) return;
  const next: LearningNodeStatus =
    current === 'pending' ? 'in_progress' : current === 'in_progress' ? 'mastered' : 'pending';
  setLearningOutlineNodeStatus(activeProject.value.id, nodeId, next);
  refreshProjectData();
  emit('projects-updated');
}

function removeOutlineNode(nodeId: string) {
  if (!activeProject.value) return;
  deleteLearningOutlineNode(activeProject.value.id, nodeId);
  refreshProjectData();
  emit('projects-updated');
}

function handleOpenBrowserEvent(e: Event) {
  const custom = e as CustomEvent<{ url?: string }>;
  if (custom.detail?.url) {
    browserInitialUrl.value = custom.detail.url;
  }
  browserDrawerVisible.value = true;
}

onMounted(() => {
  void scrollToBottom();
  window.addEventListener('devnote:catalogs-updated', refreshM2RuntimeCatalogs);
  window.addEventListener('devnote:open-browser', handleOpenBrowserEvent);
  window.addEventListener('devnote:model-capabilities-updated', refreshModelCapTick);
  window.addEventListener('devnote:approval-resolved', handleRemoteApprovalResolved);
});

onBeforeUnmount(() => {
  window.removeEventListener('devnote:catalogs-updated', refreshM2RuntimeCatalogs);
  window.removeEventListener('devnote:open-browser', handleOpenBrowserEvent);
  window.removeEventListener('devnote:model-capabilities-updated', refreshModelCapTick);
  window.removeEventListener('devnote:approval-resolved', handleRemoteApprovalResolved);
});
</script>

<template>
  <div class="h-full flex bg-[#F7F8FA] overflow-hidden">
    <!-- 中央主对话舞台 -->
    <div class="flex-1 min-w-0 flex flex-col h-full">
      <!-- 极简 48px 顶栏（无毛玻璃、高信噪比收纳） -->
      <header class="h-12 shrink-0 px-4 sm:px-5 border-b border-slate-200/80 bg-white flex items-center justify-between gap-3">
        <div class="min-w-0 flex items-center gap-2 text-sm">
          <!-- 移动端竖屏抽屉呼出按钮 -->
          <button
            type="button"
            class="md:hidden w-8 h-8 rounded-lg flex items-center justify-center text-slate-600 hover:bg-slate-100 shrink-0 cursor-pointer"
            title="展开导航侧边栏"
            @click="emit('toggle-mobile-sidebar')"
          >
            <el-icon :size="16"><Expand /></el-icon>
          </button>

          <span
            v-if="activeProject"
            class="inline-flex items-center gap-1.5 text-xs font-medium text-slate-500 shrink-0"
          >
            <el-icon :size="14"><FolderOpened /></el-icon>
            <span class="max-w-[140px] sm:max-w-[180px] truncate">{{ activeProject.name }}</span>
            <span class="text-slate-300">/</span>
          </span>
          <span class="font-semibold text-slate-800 truncate">
            {{ currentSession?.title || '新对话' }}
          </span>
          <span class="hidden sm:inline-flex text-[11px] px-2 py-0.5 rounded-full bg-slate-100 text-slate-600 font-medium shrink-0">
            {{ activeModeMeta.shortLabel }}
          </span>
        </div>

        <div class="flex items-center gap-2 shrink-0">
          <!-- 右侧按需项目画布开关（仅项目视图显示） -->
          <el-button
            v-if="activeProject"
            size="small"
            :type="rightPanelOpen ? 'primary' : 'default'"
            :plain="!rightPanelOpen"
            @click="rightPanelOpen = !rightPanelOpen"
          >
            <el-icon class="mr-1"><Notebook /></el-icon>
            {{ rightPanelOpen ? '收起画布' : '项目画布' }}
          </el-button>

          <!-- 收纳工作台工具与上下文透视（释放顶栏视觉噪音） -->
          <el-popover v-model:visible="toolsPopoverVisible" placement="bottom-end" :width="308" trigger="click">
            <template #reference>
              <button
                type="button"
                class="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 text-xs text-slate-700 font-medium transition cursor-pointer"
                title="工作台工具与上下文窗口"
              >
                <span
                  class="w-1.5 h-1.5 rounded-full shrink-0"
                  :class="contextBreakdown.usagePercent > 75 ? 'bg-rose-500' : contextBreakdown.usagePercent > 45 ? 'bg-amber-500' : 'bg-emerald-500'"
                />
                <el-icon :size="13"><Grid /></el-icon>
                <span>工作台工具</span>
              </button>
            </template>

            <div class="space-y-3 text-xs">
              <!-- 上下文窗口透视区 -->
              <div class="rounded-xl bg-slate-50 border border-slate-200/80 p-2.5 space-y-2">
                <div class="flex items-center justify-between font-semibold text-slate-800">
                  <span>上下文窗口透视</span>
                  <span class="tabular-nums text-[11px] text-slate-500">
                    {{ contextBreakdown.totalTokens }} / {{ contextBreakdown.budgetTokens }} ({{ contextBreakdown.usagePercent }}%)
                  </span>
                </div>
                <div class="w-full h-1.5 rounded-full bg-slate-200 overflow-hidden">
                  <div
                    class="h-full rounded-full transition-all"
                    :class="contextBreakdown.usagePercent > 75 ? 'bg-rose-500' : contextBreakdown.usagePercent > 45 ? 'bg-amber-500' : 'bg-[#336699]'"
                    :style="{ width: `${Math.min(contextBreakdown.usagePercent, 100)}%` }"
                  />
                </div>
                <div class="space-y-1">
                  <div v-for="seg in contextBreakdown.segments" :key="seg.key" class="flex items-center justify-between text-[11px] text-slate-600">
                    <span>{{ seg.label }}</span>
                    <span class="font-mono tabular-nums">{{ seg.tokens }} tok ({{ seg.percent }}%)</span>
                  </div>
                </div>
                <div class="pt-1.5 border-t border-slate-200/70 flex items-center justify-between gap-2">
                  <button
                    type="button"
                    class="text-[11px] text-[#336699] hover:underline cursor-pointer"
                    @click="toolsPopoverVisible = false; openMemoryHub('memory')"
                  >
                    管理记忆快照
                  </button>
                  <el-button size="small" type="primary" @click="toolsPopoverVisible = false; compactCurrentSession()">
                    一键 /compact
                  </el-button>
                </div>
              </div>

              <!-- 工程与扩展工具区 -->
              <div class="space-y-1.5">
                <div class="text-[11px] font-medium text-slate-400 px-0.5">当前会话工具</div>
                <div class="grid grid-cols-2 gap-1.5">
                  <button
                    v-if="activeRepoDir"
                    type="button"
                    class="px-2.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 hover:border-slate-300 text-left text-xs text-slate-700 font-medium transition cursor-pointer"
                    @click="toolsPopoverVisible = false; gitDrawerVisible = true"
                  >
                    Git Diff
                  </button>
                  <button
                    type="button"
                    class="px-2.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 hover:border-slate-300 text-left text-xs text-slate-700 font-medium transition cursor-pointer"
                    @click="toolsPopoverVisible = false; browserDrawerVisible = true"
                  >
                    内置浏览器
                  </button>
                  <button
                    v-if="activeProject"
                    type="button"
                    :disabled="analyzingProject"
                    class="px-2.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 hover:border-slate-300 text-left text-xs text-slate-700 font-medium transition cursor-pointer disabled:opacity-50"
                    @click="toolsPopoverVisible = false; runProjectAnalysis()"
                  >
                    {{ analyzingProject ? '源码分析中…' : '项目源码分析' }}
                  </button>
                  <button
                    type="button"
                    class="px-2.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 hover:border-slate-300 text-left text-xs text-slate-700 font-medium transition cursor-pointer"
                    @click="toolsPopoverVisible = false; showOfficeStudio = true"
                  >
                    办公文档工坊
                  </button>
                  <button
                    type="button"
                    :disabled="runningTeamPipeline"
                    class="px-2.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 hover:border-slate-300 text-left text-xs text-slate-700 font-medium transition cursor-pointer disabled:opacity-50"
                    @click="toolsPopoverVisible = false; teamModalVisible = true"
                  >
                    多引擎协同
                  </button>
                  <button
                    v-if="activeMode === 'code' || activeProject"
                    type="button"
                    class="px-2.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 hover:border-slate-300 text-left text-xs text-slate-700 font-medium transition cursor-pointer"
                    @click="toolsPopoverVisible = false; emit('open-ssh', { deploy: true })"
                  >
                    SSH 部署
                  </button>
                  <button
                    type="button"
                    class="px-2.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 hover:border-slate-300 text-left text-xs text-slate-700 font-medium transition cursor-pointer"
                    @click="toolsPopoverVisible = false; emit('open-im')"
                  >
                    微信/QQ
                  </button>
                </div>
              </div>
            </div>
          </el-popover>
        </div>
      </header>

      <!-- 无感引擎切换交接提示条 -->
      <div
        v-if="pendingHandoffNotice"
        class="px-5 py-1.5 bg-[#336699]/8 border-b border-[#336699]/20 flex items-center justify-between text-xs text-slate-700 shrink-0"
      >
        <span>已无感切换引擎：<strong>{{ pendingHandoffNotice }}</strong>，下条消息将自动附带紧凑交接上下文。</span>
        <button type="button" class="text-slate-400 hover:text-slate-700 cursor-pointer" @click="pendingHandoffNotice = ''; pendingHandoffPacket = ''">×</button>
      </div>

      <!-- 对话滚动区 -->
      <div ref="scrollAreaRef" class="flex-1 overflow-y-auto px-4 sm:px-6 py-6">
        <div class="max-w-3xl mx-auto">
          <!-- 空状态：DeepSeek 风格居中引导 + 未配置模型首屏引导 + 4 个对称卡片 -->
          <div v-if="messages.length === 0 && !sending" class="pt-8 pb-6 space-y-6">
            <div class="text-center space-y-2">
              <h2 class="text-2xl font-bold text-slate-900 tracking-tight">
                {{ activeProject ? `在「${activeProject.name}」中开始协作` : '有什么我可以帮你的？' }}
              </h2>
              <p class="text-sm text-slate-500">
                {{ activeModeMeta.description }}
              </p>

              <!-- 当前已绑定源码目录轻量提示 -->
              <div v-if="activeRepoDir" class="pt-1 flex justify-center">
                <button
                  type="button"
                  class="inline-flex items-center gap-1.5 px-3 py-1 rounded-full bg-white border border-slate-200 text-xs text-slate-600 hover:border-[#336699]/50 hover:text-[#336699] transition cursor-pointer max-w-full"
                  :title="activeRepoDir"
                  @click="gitDrawerVisible = true"
                >
                  <el-icon :size="13"><FolderOpened /></el-icon>
                  <span class="truncate max-w-[260px] sm:max-w-[380px] font-mono text-[11px]">{{ activeRepoDir }}</span>
                  <span class="text-[11px] text-[#336699] shrink-0">查看 Diff</span>
                </button>
              </div>
            </div>

            <!-- 未配置 AI 引擎时的首屏引导卡 -->
            <div
              v-if="!activeProvider"
              class="rounded-2xl border border-[#336699]/30 bg-white px-5 py-4 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
            >
              <div class="space-y-1">
                <div class="text-sm font-semibold text-slate-800">尚未配置 AI 模型</div>
                <p class="text-xs text-slate-500 m-0 leading-relaxed">
                  配置 API Key（DeepSeek / OpenAI / Anthropic / Gemini 等）或启用本地 Claude / Codex CLI 后即可立即开始对话。
                </p>
              </div>
              <el-button type="primary" size="small" class="shrink-0" @click="emit('open-settings')">
                去配置模型
              </el-button>
            </div>

            <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <button
                v-for="card in activeModeMeta.starters"
                :key="card.title"
                type="button"
                class="text-left rounded-2xl border border-slate-200/90 bg-white px-4 py-3.5 hover:border-slate-300 hover:shadow-xs transition cursor-pointer group"
                @click="card.prompt === '/analyze' ? runProjectAnalysis() : sendMessage(card.prompt)"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="text-sm font-semibold text-slate-800 group-hover:text-[#336699] transition">
                    {{ card.title }}
                  </span>
                  <el-icon class="text-slate-300 group-hover:text-slate-500 transition" :size="14">
                    <Right />
                  </el-icon>
                </div>
                <p class="text-xs text-slate-500 mt-1 leading-relaxed m-0">
                  {{ card.desc }}
                </p>
              </button>
            </div>
          </div>

          <!-- 对话消息流 -->
          <div v-else class="space-y-6 pb-4">
            <div
              v-for="(msg, idx) in messages"
              :key="idx"
              class="group"
            >
              <!-- 用户消息：右侧柔和石墨灰气泡 -->
              <div v-if="msg.role === 'user'" class="flex justify-end">
                <div class="max-w-[85%] rounded-2xl bg-[#EEF2F6] text-slate-800 px-4 py-3 text-sm leading-relaxed whitespace-pre-wrap">
                  <div v-if="msg.attachments?.length" class="flex flex-wrap gap-1.5 mb-2">
                    <span
                      v-for="att in msg.attachments"
                      :key="att"
                      class="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-white/90 border border-slate-200 text-[11px] text-slate-600"
                    >
                      <el-icon :size="12"><Document /></el-icon>
                      {{ att }}
                    </span>
                  </div>
                  {{ msg.content }}
                </div>
              </div>

              <!-- 助手消息：无边框通栏 Markdown + 内置可视化回答引擎 -->
              <div v-else class="space-y-2.5">
                <ToolActivityTimeline
                  v-if="msg.activities?.length"
                  :activities="msg.activities"
                  :running="false"
                />

                <div class="rounded-2xl bg-white border border-slate-200/75 px-5 py-4">
                  <CollapsibleAiMessage>
                    <MarkdownWithMermaid
                      :content="msg.content"
                      :heading-id-prefix="`chat-msg-${idx}-`"
                      @ask-node="(prompt) => sendMessage(prompt)"
                    />
                  </CollapsibleAiMessage>
                </div>

                <!-- 内联 AI 办公文档蓝图一键导出卡片 -->
                <div
                  v-if="getMessageOfficeBlueprints(msg.content).length"
                  class="space-y-2"
                >
                  <div
                    v-for="(bp, bpIdx) in getMessageOfficeBlueprints(msg.content)"
                    :key="bpIdx"
                    class="rounded-xl border border-[#336699]/30 bg-white px-4 py-3 flex flex-wrap items-center justify-between gap-2.5"
                  >
                    <div class="min-w-0">
                      <div class="flex items-center gap-2">
                        <span class="px-1.5 py-0.5 rounded bg-[#336699]/10 text-[#336699] font-mono text-[11px] font-semibold uppercase">
                          .{{ bp.kind }}
                        </span>
                        <span class="text-xs font-semibold text-slate-800 truncate">{{ bp.title }}</span>
                      </div>
                      <div class="text-[11px] text-slate-500 mt-0.5">
                        纯本地生成标准 OOXML 文件（PowerPoint / Word / Excel / WPS 可直接编辑）
                      </div>
                    </div>
                    <el-button size="small" type="primary" :icon="Download" @click="exportOfficeBlueprint(bp)">
                      一键导出 .{{ bp.kind }}
                    </el-button>
                  </div>
                </div>

                <!-- DEC-005 待确认文档变更预览卡片 -->
                <div
                  v-if="msg.pendingActions?.length && msg.pendingStatus === 'pending'"
                  class="rounded-xl border border-slate-200 bg-slate-50 p-3.5 space-y-2.5"
                >
                  <div class="flex items-center justify-between gap-2">
                    <span class="text-xs font-semibold text-slate-800">
                      待确认项目文档变更（{{ msg.pendingActions.length }} 项）
                    </span>
                    <span class="text-[11px] text-slate-500">当前权限：{{ activePermissionMeta.shortLabel }}</span>
                  </div>
                  <ul class="space-y-1 text-xs text-slate-600 m-0 pl-4 list-disc">
                    <li v-for="(act, aIdx) in msg.pendingActions" :key="aIdx">
                      {{ describeAction(act) }}
                    </li>
                  </ul>
                  <div class="flex flex-wrap items-center gap-2 pt-1">
                    <el-button size="small" type="primary" :icon="Check" @click="confirmPendingActions(idx)">
                      确认应用
                    </el-button>
                    <el-button size="small" plain @click="pushPendingActionsToRemoteApproval(idx)">
                      推送至跨端审批
                    </el-button>
                    <el-button size="small" plain :icon="Close" @click="dismissPendingActions(idx)">
                      忽略
                    </el-button>
                  </div>
                </div>

                <!-- 已应用变更回滚条 -->
                <div
                  v-if="msg.changeBatch?.items?.length"
                  class="rounded-xl border border-slate-200/80 bg-white px-3.5 py-2 flex items-center justify-between gap-2 text-xs text-slate-600"
                >
                  <span class="truncate">
                    {{ msg.changeBatch.reverted ? '已撤销变更：' : '已应用文档变更并同步至资料库：' }}
                    {{ msg.changeBatch.items.map((i) => i.label).join('、') }}
                  </span>
                  <button
                    v-if="!msg.changeBatch.reverted"
                    type="button"
                    class="text-xs font-medium text-[#336699] hover:underline shrink-0 cursor-pointer"
                    @click="undoChangeBatch(idx)"
                  >
                    撤销
                  </button>
                </div>

                <!-- 消息操作栏 -->
                <div
                  class="flex items-center gap-1 transition"
                  :class="idx === messages.length - 1 ? 'opacity-65 group-hover:opacity-100' : 'opacity-0 group-hover:opacity-100'"
                >
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] text-slate-500 hover:text-slate-800 hover:bg-slate-200/60 transition cursor-pointer"
                    @click="copyMessage(msg.content)"
                  >
                    <el-icon :size="12"><CopyDocument /></el-icon>
                    复制
                  </button>
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] text-[#336699] hover:bg-slate-200/60 transition cursor-pointer"
                    @click="openSaveSkillDraft(idx)"
                  >
                    <el-icon :size="12"><MagicStick /></el-icon>
                    沉淀为 Skill
                  </button>
                  <button
                    v-if="idx === messages.length - 1"
                    type="button"
                    class="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] text-slate-500 hover:text-slate-800 hover:bg-slate-200/60 transition cursor-pointer"
                    @click="regenerateLastReply"
                  >
                    <el-icon :size="12"><RefreshRight /></el-icon>
                    重新生成
                  </button>
                </div>
              </div>
            </div>

            <!-- 正在流式生成中 -->
            <div v-if="sending" class="space-y-2.5">
              <ToolActivityTimeline
                v-if="streamingActivities.length"
                :activities="streamingActivities"
                :running="true"
              />
              <div class="rounded-2xl bg-white border border-slate-200/75 px-5 py-4">
                <MarkdownWithMermaid
                  v-if="streamingView.visibleMarkdown"
                  :content="streamingView.visibleMarkdown"
                  heading-id-prefix="chat-stream-"
                />
                <div v-else class="text-xs text-slate-400">正在思考并组织回答…</div>
                <div v-if="streamingView.liveHints.length" class="mt-3 pt-2 border-t border-slate-100 flex flex-wrap gap-1.5">
                  <span
                    v-for="hint in streamingView.liveHints"
                    :key="hint"
                    class="text-[11px] px-2 py-0.5 rounded-md bg-slate-100 text-slate-600"
                  >
                    {{ hint }}
                  </span>
                </div>
              </div>
            </div>

            <!-- 多引擎角色分工实时进度卡 -->
            <div
              v-if="runningTeamPipeline && teamStageStatuses.length"
              class="rounded-2xl bg-white border border-slate-200/85 px-5 py-4 space-y-2.5"
            >
              <div class="flex items-center justify-between text-xs">
                <span class="font-semibold text-[#1F2937]">多引擎协同流水线执行中</span>
                <span class="text-slate-400">完成后自动恢复原主引擎</span>
              </div>
              <div class="grid grid-cols-1 sm:grid-cols-3 gap-2">
                <div
                  v-for="st in teamStageStatuses"
                  :key="st.id"
                  class="rounded-xl border px-3 py-2 text-xs"
                  :class="
                    st.status === 'done'
                      ? 'border-emerald-200 bg-emerald-50/50 text-slate-800'
                      : st.status === 'running'
                        ? 'border-[#336699]/40 bg-[#336699]/5 text-slate-900'
                        : 'border-slate-200 bg-slate-50 text-slate-500'
                  "
                >
                  <div class="font-semibold truncate">{{ st.roleName }}</div>
                  <div class="text-[11px] text-slate-500 truncate mt-0.5">{{ st.engineLabel }}</div>
                  <div class="text-[10.5px] mt-1 font-medium">
                    {{ st.status === 'done' ? '已完成' : st.status === 'running' ? '执行中…' : st.status === 'error' ? '异常' : '等待接力' }}
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- 底部超级输入框 -->
      <div class="shrink-0 px-4 sm:px-6 pb-4 pt-2 bg-gradient-to-t from-[#F7F8FA] via-[#F7F8FA] to-transparent">
        <div class="max-w-3xl mx-auto relative">
          <!-- `/` 键盘导航命令与技能浮层 -->
          <div
            v-if="slashMenuVisible"
            class="absolute bottom-full left-0 right-0 mb-2 rounded-2xl border border-slate-200 bg-white shadow-lg overflow-hidden z-20"
          >
            <div class="px-3.5 py-2 bg-slate-50 border-b border-slate-100 flex items-center justify-between text-[11px] text-slate-500">
              <span>命令与技能（↑↓ 选择 · Enter / Tab 执行 · Esc 关闭）</span>
              <span class="font-mono">{{ slashCandidates.length }} 项</span>
            </div>
            <div class="max-h-60 overflow-y-auto py-1">
              <button
                v-for="(cmd, idx) in slashCandidates"
                :key="cmd.command"
                type="button"
                class="w-full px-3.5 py-2 text-left flex items-center justify-between gap-3 transition cursor-pointer"
                :class="idx === slashSelectedIndex ? 'bg-slate-100 text-slate-900' : 'text-slate-700 hover:bg-slate-50'"
                @mouseenter="slashSelectedIndex = idx"
                @click="executeSlashCommand(cmd)"
              >
                <div class="min-w-0 flex items-center gap-2.5">
                  <span class="font-mono text-xs font-semibold text-[#336699] shrink-0">
                    {{ cmd.command }}
                  </span>
                  <span class="text-xs font-medium text-slate-800 shrink-0">{{ cmd.label }}</span>
                  <span class="text-xs text-slate-400 truncate">{{ cmd.description }}</span>
                </div>
                <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-100 text-slate-500 shrink-0">
                  {{ cmd.category === 'plugin' ? '插件' : cmd.category === 'skill' ? '技能' : '命令' }}
                </span>
              </button>
            </div>
          </div>

          <!-- `@` 精准文件与 Git 上下文引用浮层 -->
          <div
            v-if="mentionMenuVisible"
            class="absolute bottom-full left-0 right-0 mb-2 rounded-2xl border border-slate-200 bg-white shadow-lg overflow-hidden z-20"
          >
            <div class="px-3.5 py-2 bg-slate-50 border-b border-slate-100 flex items-center justify-between text-[11px] text-slate-500">
              <span>@ 精准上下文引用（↑↓ 选择 · Enter / Tab 插入 · 敏感文件已自动拦截）</span>
              <span class="font-mono">{{ mentionCandidates.length }} 项</span>
            </div>
            <div class="max-h-56 overflow-y-auto py-1">
              <button
                v-for="(cand, idx) in mentionCandidates"
                :key="cand.id"
                type="button"
                class="w-full px-3.5 py-2 text-left flex items-center justify-between gap-3 transition cursor-pointer"
                :class="idx === mentionSelectedIndex ? 'bg-slate-100 text-slate-900' : 'text-slate-700 hover:bg-slate-50'"
                @mouseenter="mentionSelectedIndex = idx"
                @click="selectMentionCandidate(cand)"
              >
                <div class="min-w-0 flex items-center gap-2">
                  <span class="font-mono text-xs font-semibold text-[#336699] truncate">{{ cand.label }}</span>
                  <span class="text-[11px] text-slate-400 truncate">{{ cand.description }}</span>
                </div>
                <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-100 text-slate-500 shrink-0">
                  {{ cand.kind === 'file' ? '文件' : 'Git' }}
                </span>
              </button>
            </div>
          </div>

          <!-- 已挂载附件 / @ 引用 / 目录条 -->
          <div v-if="attachments.length || mentionAttachments.length || extraProjectDirs.length" class="flex flex-wrap gap-1.5 mb-2">
            <span
              v-for="(m, idx) in mentionAttachments"
              :key="`men-${m.id}`"
              class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[#336699]/8 border border-[#336699]/30 text-xs text-[#336699]"
            >
              <span class="max-w-[200px] truncate font-mono text-[11px]">{{ m.label }}</span>
              <button type="button" class="text-slate-400 hover:text-slate-700 cursor-pointer" @click="mentionAttachments.splice(idx, 1)">×</button>
            </span>
            <span
              v-for="(att, idx) in attachments"
              :key="`att-${idx}`"
              class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-white border border-slate-200 text-xs text-slate-700"
            >
              <el-icon :size="12"><Document /></el-icon>
              <span class="max-w-[180px] truncate">{{ att.name }}</span>
              <button type="button" class="text-slate-400 hover:text-slate-700 cursor-pointer" @click="attachments.splice(idx, 1)">×</button>
            </span>
            <span
              v-for="(dir, idx) in extraProjectDirs"
              :key="`dir-${idx}`"
              class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-white border border-slate-200 text-xs text-slate-700"
            >
              <el-icon :size="12"><FolderOpened /></el-icon>
              <span class="max-w-[200px] truncate font-mono text-[11px]">{{ dir }}</span>
              <button type="button" class="text-slate-400 hover:text-slate-700 cursor-pointer" @click="extraProjectDirs.splice(idx, 1)">×</button>
            </span>
          </div>

          <!-- 待发送图片缩略图预览条 -->
          <div v-if="pendingImages.length" class="flex flex-wrap gap-2 mb-2">
            <div
              v-for="(img, idx) in pendingImages"
              :key="`img-${idx}`"
              class="relative group rounded-xl border border-slate-200 bg-white p-1 flex items-center gap-2 pr-6"
            >
              <img :src="img.previewUrl" :alt="img.name" class="w-10 h-10 rounded-lg object-cover border border-slate-100" />
              <div class="text-[11px] text-slate-600 max-w-[120px] truncate">{{ img.name }}</div>
              <button
                type="button"
                class="absolute top-1 right-1 w-4 h-4 rounded-full bg-slate-100 hover:bg-slate-200 text-slate-500 hover:text-slate-800 text-[11px] flex items-center justify-center cursor-pointer"
                @click="pendingImages.splice(idx, 1)"
              >
                ×
              </button>
            </div>
          </div>

          <!-- 隐藏图片文件选择器 -->
          <input
            ref="imageInputRef"
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            multiple
            class="hidden"
            @change="handleImageFileChange"
          />

          <!-- 超级输入框卡片 -->
          <div
            class="rounded-2xl border border-slate-200/95 bg-white shadow-xs focus-within:border-[#336699]/50 transition"
            @dragover.prevent
            @drop.prevent="handleComposerDrop"
          >
            <textarea
              ref="textareaRef"
              v-model="inputText"
              rows="2"
              :placeholder="activeModeMeta.placeholder"
              class="w-full resize-none border-0 bg-transparent px-4 pt-3.5 pb-2 text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none max-h-44"
              @input="autoResizeTextarea"
              @keydown="handleComposerKeydown"
              @paste="handleComposerPaste"
            />

            <div class="px-3 pb-2.5 pt-1 flex flex-wrap items-center justify-between gap-2 border-t border-slate-100/80">
              <!-- 左下角：三模式药丸 + 四档权限选择器 + 挂载/图片/思考按钮 -->
              <div class="flex flex-wrap items-center gap-1.5">
                <div class="inline-flex items-center bg-slate-100/90 p-0.5 rounded-lg">
                  <button
                    v-for="m in ASSISTANT_MODES"
                    :key="m.id"
                    type="button"
                    class="px-2.5 py-1 rounded-md text-xs font-medium transition cursor-pointer"
                    :class="
                      activeMode === m.id
                        ? 'bg-white text-slate-900 shadow-2xs font-semibold'
                        : 'text-slate-500 hover:text-slate-800'
                    "
                    @click="selectMode(m.id)"
                  >
                    {{ m.shortLabel }}
                  </button>
                </div>

                <!-- 四档标准权限模式选择 -->
                <el-dropdown trigger="click" @command="(cmd: PermissionMode) => selectPermission(cmd)">
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 text-xs text-slate-600 transition cursor-pointer"
                  >
                    <el-icon :size="12"><Setting /></el-icon>
                    <span>{{ activePermissionMeta.shortLabel }}</span>
                  </button>
                  <template #dropdown>
                    <el-dropdown-menu>
                      <el-dropdown-item
                        v-for="p in PERMISSION_MODES"
                        :key="p.id"
                        :command="p.id"
                      >
                        <div class="py-0.5 max-w-[260px]">
                          <div class="flex items-center justify-between gap-2">
                            <span class="text-xs font-semibold text-slate-800">{{ p.label }}</span>
                            <el-icon v-if="permissionMode === p.id" class="text-[#336699]" :size="12"><Check /></el-icon>
                          </div>
                          <div class="text-[11px] text-slate-500 leading-snug mt-0.5 whitespace-normal">
                            {{ p.description }}
                          </div>
                        </div>
                      </el-dropdown-item>
                    </el-dropdown-menu>
                  </template>
                </el-dropdown>

                <!-- 思考等级选择器（仅当前模型支持思考时展示） -->
                <el-dropdown
                  v-if="activeModelCapability.supportsThinking"
                  trigger="click"
                  @command="(lvl: ThinkingLevel) => { selectedThinkingLevel = lvl; }"
                >
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 px-2 py-1 rounded-lg border text-xs transition cursor-pointer"
                    :class="
                      selectedThinkingLevel !== 'off'
                        ? 'border-[#336699]/40 bg-[#336699]/8 text-[#336699] font-medium'
                        : 'border-slate-200 bg-white text-slate-600 hover:bg-slate-50'
                    "
                    title="选择当前回复的深度思考等级（reasoning_effort）"
                  >
                    <span>思考·{{ selectedThinkingLabel }}</span>
                  </button>
                  <template #dropdown>
                    <el-dropdown-menu>
                      <el-dropdown-item
                        v-for="opt in THINKING_LEVEL_OPTIONS"
                        :key="opt.value"
                        :command="opt.value"
                      >
                        <div class="py-0.5 max-w-[220px]">
                          <div class="flex items-center justify-between gap-2">
                            <span class="text-xs font-semibold text-slate-800">{{ opt.label }}</span>
                            <el-icon v-if="selectedThinkingLevel === opt.value" class="text-[#336699]" :size="12"><Check /></el-icon>
                          </div>
                          <div class="text-[11px] text-slate-500 mt-0.5">{{ opt.hint }}</div>
                        </div>
                      </el-dropdown-item>
                    </el-dropdown-menu>
                  </template>
                </el-dropdown>

                <!-- 图片上传按钮（受当前模型 supportsVision 联动控制） -->
                <el-tooltip
                  :content="activeModelCapability.supportsVision ? '上传/粘贴/拖拽图片（最多 4 张，单张 ≤ 10MB）' : '当前模型未开启图片视觉支持（点击模型切换器可配置）'"
                  placement="top"
                >
                  <button
                    type="button"
                    class="w-7 h-7 rounded-lg flex items-center justify-center transition cursor-pointer"
                    :class="
                      activeModelCapability.supportsVision
                        ? 'text-slate-600 hover:text-[#336699] hover:bg-slate-100'
                        : 'text-slate-300 hover:bg-slate-50'
                    "
                    @click="triggerImagePicker"
                  >
                    <el-icon :size="15"><Picture /></el-icon>
                  </button>
                </el-tooltip>

                <el-tooltip content="挂载本地文件（PPTX/DOCX/XLSX/CSV/PDF/MD/代码）" placement="top">
                  <button
                    type="button"
                    class="w-7 h-7 rounded-lg flex items-center justify-center text-slate-500 hover:text-slate-800 hover:bg-slate-100 transition cursor-pointer"
                    @click="attachLocalFile"
                  >
                    <el-icon :size="15"><Paperclip /></el-icon>
                  </button>
                </el-tooltip>

                <el-tooltip content="打开纯本地办公文档工坊（生成/处理/互转 PPT·Word·Excel）" placement="top">
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 px-2 py-1 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 hover:border-[#336699]/40 text-xs text-slate-600 hover:text-[#336699] transition cursor-pointer"
                    @click="showOfficeStudio = true"
                  >
                    <el-icon :size="13"><Document /></el-icon>
                    <span>办公工坊</span>
                  </button>
                </el-tooltip>

                <el-tooltip content="绑定/挂载本地源码目录（只读）" placement="top">
                  <button
                    type="button"
                    class="w-7 h-7 rounded-lg flex items-center justify-center text-slate-500 hover:text-slate-800 hover:bg-slate-100 transition cursor-pointer"
                    @click="bindLocalProjectDir"
                  >
                    <el-icon :size="15"><FolderOpened /></el-icon>
                  </button>
                </el-tooltip>
              </div>

              <!-- 右下角：模型切换器 + 发送/停止 -->
              <div class="flex items-center gap-2">
                <ModelSwitcher compact @engine-switched="handleEngineSwitched" />
                <button
                  v-if="sending"
                  type="button"
                  class="inline-flex items-center gap-1 px-3 py-1.5 rounded-xl bg-slate-800 text-white text-xs font-medium hover:bg-slate-900 transition cursor-pointer"
                  @click="stopStreaming"
                >
                  停止
                </button>
                <button
                  v-else
                  type="button"
                  :disabled="!inputText.trim() && pendingImages.length === 0"
                  class="inline-flex items-center gap-1 px-3.5 py-1.5 rounded-xl bg-[#336699] text-white text-xs font-medium hover:bg-[#2a547d] disabled:opacity-40 disabled:cursor-not-allowed transition cursor-pointer"
                  @click="handleSend"
                >
                  <el-icon :size="13"><Position /></el-icon>
                  发送
                </button>
              </div>
            </div>
          </div>

          <div class="hidden sm:flex items-center justify-between px-1 pt-1.5 text-[11px] text-slate-400">
            <span>输入 <kbd class="font-mono text-slate-500">/</kbd> 调用命令或技能 · 输入 <kbd class="font-mono text-slate-500">@</kbd> 引用代码或 Git Diff · <kbd class="font-mono text-slate-500">⌘K</kbd> 快速跳转</span>
            <span>Enter 发送 · Shift+Enter 换行</span>
          </div>
        </div>
      </div>
    </div>

    <!-- 右侧按需画布（项目文档 + 学习大纲，默认收起） -->
    <aside
      v-if="rightPanelOpen && activeProject"
      class="w-[380px] xl:w-[440px] shrink-0 border-l border-slate-200/80 bg-white flex flex-col h-full"
    >
      <div class="h-12 shrink-0 px-4 border-b border-slate-200/70 flex items-center justify-between gap-2">
        <div class="flex items-center gap-1 bg-slate-100 p-0.5 rounded-lg">
          <button
            type="button"
            class="px-2.5 py-1 rounded-md text-xs font-medium transition cursor-pointer"
            :class="rightTab === 'docs' ? 'bg-white text-slate-900 shadow-2xs font-semibold' : 'text-slate-500 hover:text-slate-800'"
            @click="rightTab = 'docs'"
          >
            项目文档 ({{ activeProject.docs.length }})
          </button>
          <button
            type="button"
            class="px-2.5 py-1 rounded-md text-xs font-medium transition cursor-pointer"
            :class="rightTab === 'outline' ? 'bg-white text-slate-900 shadow-2xs font-semibold' : 'text-slate-500 hover:text-slate-800'"
            @click="rightTab = 'outline'"
          >
            学习大纲 ({{ activeProject.learningState?.outline?.length || 0 }})
          </button>
        </div>
        <button
          type="button"
          class="w-7 h-7 rounded-lg flex items-center justify-center text-slate-400 hover:text-slate-700 hover:bg-slate-100 cursor-pointer"
          @click="rightPanelOpen = false"
        >
          <el-icon :size="14"><Close /></el-icon>
        </button>
      </div>

      <!-- Tab 1: 项目文档 -->
      <div v-if="rightTab === 'docs'" class="flex-1 min-h-0 flex flex-col overflow-hidden">
        <div class="px-4 py-2.5 border-b border-slate-100 flex items-center justify-between gap-2 bg-slate-50/60">
          <div class="text-[11px] text-slate-500 truncate" :title="activeProject.projectDir || '未绑定本地目录'">
            {{ activeProject.projectDir ? `源码：${activeProject.projectDir}` : '尚未绑定本地源码目录' }}
          </div>
          <div class="flex items-center gap-1 shrink-0">
            <el-button size="small" text :icon="Plus" @click="createNewProjectDoc">新建</el-button>
            <el-button size="small" text :icon="Upload" :loading="analyzingProject" @click="runProjectAnalysis">
              分析并同步
            </el-button>
          </div>
        </div>

        <!-- 文档标签列表 -->
        <div class="px-3 py-2 border-b border-slate-100 flex flex-wrap gap-1.5 max-h-28 overflow-y-auto">
          <button
            v-for="doc in activeProject.docs"
            :key="doc.id"
            type="button"
            class="px-2.5 py-1 rounded-lg text-xs border transition cursor-pointer truncate max-w-[160px]"
            :class="
              activeDoc?.id === doc.id
                ? 'bg-slate-900 text-white border-slate-900 font-medium'
                : 'bg-slate-50 text-slate-600 border-slate-200 hover:bg-slate-100'
            "
            @click="selectDoc(doc)"
          >
            {{ doc.title }}
          </button>
        </div>

        <!-- 当前文档阅读 / 编辑区 -->
        <div class="flex-1 overflow-y-auto px-4 py-4">
          <div v-if="analyzingProject && analysisStreamPreview" class="space-y-2">
            <div class="text-xs font-semibold text-slate-600">正在深度分析项目源码并沉淀到资料库…</div>
            <MarkdownWithMermaid :content="analysisStreamPreview" compact />
          </div>

          <template v-else-if="activeDoc">
            <div class="flex items-center justify-between gap-2 mb-3 pb-2 border-b border-slate-100">
              <span class="text-sm font-semibold text-slate-900 truncate">{{ activeDoc.title }}</span>
              <div class="flex items-center gap-1 shrink-0">
                <el-button
                  v-if="editingDocId !== activeDoc.id"
                  size="small"
                  text
                  @click="startEditDoc(activeDoc)"
                >
                  编辑
                </el-button>
                <el-button
                  v-else
                  size="small"
                  type="primary"
                  @click="saveEditedDoc(activeDoc)"
                >
                  保存
                </el-button>
                <el-button
                  size="small"
                  text
                  @click="syncDocToKnowledgeBase(activeProject.name, activeDoc.title, activeDoc.content, false)"
                >
                  同步资料库
                </el-button>
                <el-button
                  size="small"
                  text
                  type="danger"
                  :icon="Delete"
                  @click="removeProjectDocWithConfirm(activeDoc)"
                />
              </div>
            </div>

            <textarea
              v-if="editingDocId === activeDoc.id"
              v-model="editingDocContent"
              class="w-full h-[60vh] rounded-xl border border-slate-200 p-3 text-xs font-mono text-slate-800 focus:outline-none focus:border-slate-400"
            />
            <MarkdownWithMermaid
              v-else-if="activeDoc.content.trim()"
              :content="activeDoc.content"
              compact
              @ask-node="(prompt) => sendMessage(prompt)"
            />
            <el-empty v-else description="当前文档为空，可点击编辑或运行项目源码分析" :image-size="56" />
          </template>
        </div>
      </div>

      <!-- Tab 2: Hermes 持久化学习大纲与阶段小结 -->
      <div v-else class="flex-1 overflow-y-auto px-4 py-4 space-y-4">
        <div v-if="activeProject.learningState?.outline?.length" class="space-y-2">
          <div class="text-xs font-semibold text-slate-700">学习进度大纲（点击状态可切换）</div>
          <div
            v-for="node in activeProject.learningState.outline"
            :key="node.id"
            class="rounded-xl border border-slate-200/80 bg-slate-50/60 px-3 py-2.5 flex items-start justify-between gap-2"
          >
            <div class="min-w-0 space-y-0.5">
              <div class="text-xs font-semibold text-slate-800">{{ node.title }}</div>
              <div v-if="node.goal" class="text-[11px] text-slate-500 leading-relaxed">{{ node.goal }}</div>
            </div>
            <div class="flex items-center gap-1 shrink-0">
              <button
                type="button"
                class="px-2 py-0.5 rounded-md text-[11px] font-medium cursor-pointer border transition"
                :class="
                  node.status === 'mastered'
                    ? 'bg-emerald-50 text-emerald-700 border-emerald-200'
                    : node.status === 'in_progress'
                      ? 'bg-amber-50 text-amber-700 border-amber-200'
                      : 'bg-white text-slate-500 border-slate-200'
                "
                @click="cycleOutlineStatus(node.id, node.status)"
              >
                {{ node.status === 'mastered' ? '已掌握' : node.status === 'in_progress' ? '学习中' : '待学习' }}
              </button>
              <button
                type="button"
                class="text-slate-400 hover:text-rose-600 px-1 cursor-pointer"
                @click="removeOutlineNode(node.id)"
              >
                ×
              </button>
            </div>
          </div>
        </div>
        <el-empty v-else description="在学习模式下输入 /outline 即可自动生成项目学习大纲" :image-size="56" />

        <div v-if="activeProject.learningState?.summaries?.length" class="space-y-2 pt-2 border-t border-slate-100">
          <div class="text-xs font-semibold text-slate-700">跨会话阶段小结</div>
          <div
            v-for="sum in activeProject.learningState.summaries"
            :key="sum.id"
            class="rounded-xl border border-slate-200/80 bg-white px-3 py-2.5 space-y-1"
          >
            <div class="text-xs font-semibold text-slate-800">{{ sum.title }}</div>
            <p class="text-[11px] text-slate-600 leading-relaxed whitespace-pre-wrap m-0">{{ sum.takeaways }}</p>
          </div>
        </div>
      </div>
    </aside>

    <!-- Hermes 记忆 · 技能 · MCP · Agent 控制中心弹窗 -->
    <MemorySkillsModal
      v-model="memoryHubVisible"
      :initial-tab="memoryHubTab"
      :active-session-id="currentSession?.id || sessionId"
      :active-project-dir="activeProject?.projectDir || extraProjectDirs[0] || ''"
      @updated="refreshM2RuntimeCatalogs"
    />

    <!-- 多引擎角色分工协同弹窗 -->
    <MultiEngineTeamModal
      v-model="teamModalVisible"
      @launch-team="handleLaunchTeam"
    />

    <!-- Git Diff / Checkpoint / Worktree 侧抽屉 -->
    <GitWorkspaceDrawer
      v-model="gitDrawerVisible"
      :repo-dir="activeRepoDir"
      @switch-worktree="handleSwitchWorktreeDir"
    />

    <!-- 内置浏览器与真实自动化测试抽屉 -->
    <BuiltinBrowserDrawer
      v-model="browserDrawerVisible"
      :initial-url="browserInitialUrl"
      @send-to-chat="(md) => sendMessage(md)"
    />

    <!-- 纯本地办公文档工坊（PPT / Word / Excel 生成与互转） -->
    <OfficeStudioModal
      v-model="showOfficeStudio"
      :project-id="activeProject?.id"
      :project-name="activeProject?.name"
      :thinking-level="activeModelCapability.supportsThinking ? selectedThinkingLevel : 'off'"
      :max-output-tokens="activeModelCapability.maxOutputTokens"
      @send-to-chat="handleOfficeSendToChat"
    />

    <!-- 一键沉淀为可复用 Skill 弹窗 -->
    <el-dialog v-model="skillDraftDialogVisible" title="沉淀为可复用 Skill" width="520px" destroy-on-close>
      <div class="space-y-3 text-xs">
        <div>
          <label class="block font-medium text-slate-600 mb-1">技能名称</label>
          <el-input v-model="skillDraftForm.name" placeholder="例如：排查 Rust 异步死锁" />
        </div>
        <div>
          <label class="block font-medium text-slate-600 mb-1">简短描述</label>
          <el-input v-model="skillDraftForm.description" placeholder="说明适用场景与输出规范" />
        </div>
        <div>
          <label class="block font-medium text-slate-600 mb-1">技能指令内容</label>
          <el-input v-model="skillDraftForm.instructions" type="textarea" :rows="6" />
        </div>
      </div>
      <template #footer>
        <div class="flex justify-end gap-2">
          <el-button @click="skillDraftDialogVisible = false">取消</el-button>
          <el-button type="primary" @click="confirmSaveSkillDraft">保存为 Skill</el-button>
        </div>
      </template>
    </el-dialog>
  </div>
</template>
