<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ArrowDown,
  Check,
  Close,
  CopyDocument,
  Delete,
  Document,
  Download,
  Expand,
  FolderOpened,
  Lock,
  MagicStick,
  Paperclip,
  Picture,
  Plus,
  Position,
  RefreshRight,
  Setting,
  Upload,
} from '@element-plus/icons-vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { createAgentRunEvidence, type AgentRun } from '../utils/agentRunEvidence';
import MarkdownWithMermaid from '../components/MarkdownWithMermaid.vue';
import ToolActivityTimeline from '../components/ToolActivityTimeline.vue';
import ToolApprovalCard from '../components/ToolApprovalCard.vue';
import TaskRepoPicker from '../components/TaskRepoPicker.vue';
import type { AgentTarget } from '../api/tauri';
import ModelSwitcher from '../components/ModelSwitcher.vue';
import MemorySkillsModal from '../components/MemorySkillsModal.vue';
import MultiEngineTeamModal from '../components/MultiEngineTeamModal.vue';
import GitWorkspaceDrawer from '../components/GitWorkspaceDrawer.vue';
import BuiltinBrowserDrawer from '../components/BuiltinBrowserDrawer.vue';
import OfficeStudioModal from '../components/OfficeStudioModal.vue';
import PlanModeCard from '../components/PlanModeCard.vue';
import SddWorkflowDrawer from '../components/SddWorkflowDrawer.vue';
import ProjectCheckPanel from '../components/workspace/ProjectCheckPanel.vue';
import WorkspaceHeaderBar from '../components/workspace/WorkspaceHeaderBar.vue';
import WorkspaceMessageList from '../components/workspace/WorkspaceMessageList.vue';
import WorkspaceComposer from '../components/workspace/WorkspaceComposer.vue';
import WorkspaceRightCanvas from '../components/workspace/WorkspaceRightCanvas.vue';
import CodexWorkbenchPane, { type CodexWorkbenchTab } from '../components/workspace/CodexWorkbenchPane.vue';
import CodexTerminalDock from '../components/workspace/CodexTerminalDock.vue';
import { useWorkspaceAgentFeatures } from '../composables/useWorkspaceAgentFeatures';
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
import { classifyReplyVisual, keepStageVisualsAsSource, type ReplyVisualIntent } from '../utils/replyVisualPolicy';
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
  type ToolApprovalDecision,
  type ToolApprovalRequestPayload,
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
  getDefaultAssistantMode,
  getReplyBudgetHint,
  loadPermissionMode,
  normalizeAssistantMode,
  projectChatNamespace,
  savePermissionMode,
  shouldAutoApplyActions,
  type AssistantMode,
  type PermissionMode,
  type SlashCommandItem,
} from '../utils/assistantStore';
import {
  loadChatSessions,
  lockSessionMode,
  saveChatSessions,
  setSessionExecutionTarget,
  updateSessionCompaction,
  upsertSessionMessages,
  type ChatMessageRecord,
  type ChatSessionRecord,
} from '../utils/resumeChatHistory';
import {
  applyPlanProgress,
  buildActivePlanContextString,
  buildClarificationSubmitPrompt,
  buildPlanExecutionPrompt,
  buildResumeRemainingStepsPrompt,
  parseExecutionPlanBlock,
  parsePlanProgressTags,
  parsePlanQuestionsBlock,
  presentPlanQuestions,
  stripPlanProtocolBlocks,
  type PlanQuestionsBlock,
  type SessionPlanState,
} from '../utils/planModeStore';
import {
  computeContextMeter,
  type SessionTokenUsage,
} from '../utils/tokenBudgetStore';
import {
  buildBugfixSlashPrompt,
  buildSddPhaseHint,
  buildSddSlashPrompt,
  getNextSddPhase,
  type ProjectSddStateView,
} from '../utils/sddWorkflowStore';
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
    mobileSidebarOpen?: boolean;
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
  (e: 'thread-status', status: { key: string; state: 'running' | 'approval' } | null): void;
  (e: 'switch-project', projectId: string | null): void;
  (e: 'switch-session', sessionId: string): void;
  (e: 'new-session', title?: string): void;
  (e: 'fork-session', messageIndex: number): void;
  (e: 'browser-request-handled', nonce: number): void;
}>();

const { activeProvider, switchProviderOrModel } = useAiProviderStore();

// 核心面板与内置浏览器状态统一在所有 immediate watch 之前声明，彻底杜绝 TDZ 初始化崩溃
const rightPanelOpen = ref(false);
const codexPaneVisible = ref(false);
const codexPaneTab = ref<CodexWorkbenchTab>('review');
const terminalDockVisible = ref(false);
const worktreeChoices = ref<Array<{ path: string; branch: string; isMain: boolean }>>([]);
const composerToolsVisible = ref(false);
const composerToolsTrigger = ref<HTMLButtonElement | null>(null);
const composerToolsBody = ref<HTMLElement | null>(null);

function focusComposerTools() {
  if (composerToolsVisible.value) composerToolsBody.value?.querySelector('button')?.focus();
}

function closeComposerTools() {
  composerToolsVisible.value = false;
  composerToolsTrigger.value?.focus();
}
const rulesDialogVisible = ref(false);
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
const pendingImages = ref<Array<ChatImageInput & { previewUrl: string; sizeBytes: number }>>([]);
const imageInputRef = ref<HTMLInputElement | null>(null);

let imagePickerOrigin: (() => boolean) | undefined;

function triggerImagePicker() {
  if (!activeModelCapability.value.supportsVision) {
    ElMessage.warning('当前模型未开启图片视觉支持，可在右下角模型切换器中开启「视觉」或切换至视觉模型');
    return;
  }
  imagePickerOrigin = captureWorkspace();
  imageInputRef.value?.click();
}

async function addImageFiles(fileList: FileList | File[]) {
  const stillHere = captureWorkspace();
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
    if (!stillHere()) return;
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
  const origin = imagePickerOrigin;
  imagePickerOrigin = undefined;
  if (!input?.files?.length) return;
  const files = Array.from(input.files);
  input.value = '';
  if (origin?.()) await addImageFiles(files);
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
const contextInspectorOpen = ref(false);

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
  if (taskTarget.value) {
    pendingHandoffPacket.value = '';
    pendingHandoffNotice.value = '';
    return;
  }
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
  if (taskTarget.value) {
    ElMessage.info('多引擎流水线不能使用任务仓库，请先退出单仓任务');
    return;
  }
  const originalProviderId = activeProvider.value?.id ?? null;
  const originalModelName = activeProvider.value?.modelName || undefined;
  const proj = activeProject.value;
  const sid = currentSession.value?.id || props.sessionId || 'default';
  const namespace = currentNamespace.value;
  const sessionKey = `${namespace}:${sid}`;
  const teamMode = activeMode.value;
  const visualIntent = classifyReplyVisual(teamMode, payload.task);
  const teamDoc = activeDoc.value;
  const teamSummary = currentSession.value?.contextSummary || null;
  const teamDirs = [...new Set([proj?.projectDir || '', ...extraProjectDirs.value].filter(Boolean))];
  const frozenSnap = getOrCreateFrozenMemorySnapshot(sessionKey);
  const skillCatalog = buildSkillCatalogPrompt(loadedSkills.value);
  const mcpCatalog = buildMcpCatalogPrompt(loadMcpServers());

  if (!acceptUserTurn({
    role: 'user',
    content: `【多引擎协同任务】\n${payload.task}`,
    visualIntent,
  }, teamMode)) return;
  await scrollToBottom();

  let truncatedStages = 0;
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
          sessionId: sessionKey,
          stableSystemCore: '你是 ls-agent 多引擎协同流水线中的专家节点，请严格履行本阶段职责并输出清晰 Markdown。',
          frozenMemoryText: frozenSnap.combinedPrompt,
          skillCatalogText: [skillCatalog, mcpCatalog].filter(Boolean).join('\n\n'),
          frozenProjectAnchor: proj ? `项目：${proj.name}` : '',
          userMessage: stagePrompt,
        });
        cacheStats.value = getSessionCacheStats(sessionKey);
        const fullPrompt = [assembled.stablePrefix, assembled.dynamicTail].filter(Boolean).join('\n\n');
        const lastStage = _stage.id === payload.stages[payload.stages.length - 1]?.id;
        const reply = await tauriApi.projectChatWorkspaceWithOutcome({
          projectId: proj?.id || GENERAL_CHAT_NAMESPACE,
          sessionId: sessionKey,
          projectName: proj?.name || '个人 AI 助手',
          projectRole: proj?.role || '开发者',
          directoryTree: proj ? proj.docs.map((d) => formatDocFullPath(d)).join('\n') : '',
          activeDocPath: teamDoc ? formatDocFullPath(teamDoc) : '',
          activeDocContent: teamDoc?.content || '',
          docsSnapshot: proj ? proj.docs.slice(0, 8).map((d) => ({ path: formatDocFullPath(d), content: d.content })) : [],
          contextSummary: teamSummary,
          learningAnchor: proj ? buildLearningAnchorText(proj) : null,
          history: [],
          userMessage: fullPrompt,
          projectPaths: teamDirs.length ? teamDirs : null,
          attachments: null,
          assistantMode: teamMode,
          responseVisualIntent: lastStage ? visualIntent : 'none',
          permissionMode: 'plan',
        });
        if (reply.finishReason === 'length') {
          truncatedStages++;
          const note = '\n\n> 该协作阶段触及输出上限，以上为已收到的部分。';
          return (lastStage ? reply.text : keepStageVisualsAsSource(reply.text)) + note;
        }
        return lastStage ? reply.text : keepStageVisualsAsSource(reply.text);
      },
    });

    appendMessageToSession(namespace, sid, { role: 'assistant', content: result.combinedMarkdown });
    if (currentSessionKey.value === sessionKey) await scrollToBottom();
    if (truncatedStages) {
      const note = `${truncatedStages} 个协作阶段触及输出上限，已保留收到的内容`;
      emitPetTaskEvent({ type: 'error', taskId: teamTaskId, title: '多引擎协同任务', detail: note });
      ElMessage.warning(note);
    } else {
      emitPetTaskEvent({ type: 'complete', taskId: teamTaskId, title: '多引擎协同任务', detail: `${payload.stages.length} 个专家阶段全部完成` });
      ElMessage.success('多引擎协同任务已完成，已自动恢复原主引擎');
    }
  } catch (err) {
    emitPetTaskEvent({ type: 'error', taskId: teamTaskId, title: '多引擎协同任务', detail: String(err).slice(0, 60) });
    ElMessage.error(`多引擎协同执行失败：${String(err)}`);
  } finally {
    runningTeamPipeline.value = false;
  }
}

// ---- 三模式（聊天 / 工作 / 学习）与权限状态 ----
const activeMode = ref<AssistantMode>(getDefaultAssistantMode(Boolean(props.projectId)));
const permissionMode = ref<PermissionMode>(loadPermissionMode());
const taskTarget = ref<AgentTarget | null>(null);
const visiblePermissions = computed(() => PERMISSION_MODES.filter(p =>
  !taskTarget.value || p.id === 'ask' || p.id === 'plan',
));

const activeModeMeta = computed(
  () => ASSISTANT_MODES.find((m) => m.id === activeMode.value) || ASSISTANT_MODES[0],
);
const activePermissionMeta = computed(
  () => PERMISSION_MODES.find((p) => p.id === permissionMode.value) || PERMISSION_MODES[1],
);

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

const studyOutlineNodes = computed(() => activeProject.value?.learningState?.outline || []);
const studyProgressStats = computed(() => {
  const total = studyOutlineNodes.value.length;
  const mastered = studyOutlineNodes.value.filter((n) => n.status === 'mastered').length;
  return { total, mastered, percent: total > 0 ? Math.round((mastered / total) * 100) : 0 };
});
const studyOutlineExpanded = ref(false);

function selectMode(mode: AssistantMode): boolean {
  const normalized = normalizeAssistantMode(mode);
  if (isModeLocked.value) {
    ElMessage.info(`当前会话已锁定为「${activeModeMeta.value.label}」，请点击「新建对话」以切换模式`);
    return false;
  }
  if (normalized === activeMode.value) return true;
  activeMode.value = normalized;
  if (currentSession.value) {
    persistSessionExtra(currentNamespace.value, currentSession.value.id, { draftMode: normalized });
  }
  return true;
}

function selectPermission(mode: PermissionMode) {
  if (taskTarget.value && mode !== 'ask' && mode !== 'plan') {
    ElMessage.info('单仓任务仅支持逐次审批或只读');
    return;
  }
  permissionMode.value = mode;
  savePermissionMode(mode);
  const meta = PERMISSION_MODES.find((p) => p.id === mode);
  if (meta) {
    ElMessage.success(`权限模式已切换为「${meta.shortLabel}」`);
  }
}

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
  if (found?.lockedMode) {
    activeMode.value = normalizeAssistantMode(found.lockedMode);
  } else {
    // Never inherit another thread's mode from the old global preference.
    activeMode.value = found?.draftMode ?? getDefaultAssistantMode(Boolean(props.projectId));
  }
}

function acceptUserTurn(turn: ChatMessageRecord, mode: AssistantMode): boolean {
  const sid = currentSession.value?.id || props.sessionId;
  if (!currentSession.value?.lockedMode && !messages.value.some(m => m.role === 'user')) {
    try {
      const state = lockSessionMode(
        currentNamespace.value, sid, mode, DEFAULT_ASSISTANT_GREETING, undefined, [...messages.value, turn],
      );
      currentSession.value = state.sessions.find(s => s.id === sid) || currentSession.value;
    } catch (error) {
      ElMessage.error(String(error));
      return false;
    }
    messages.value.push(turn);
    emit('sessions-updated');
  } else {
    messages.value.push(turn);
    persistMessages();
  }
  return true;
}

function persistMessages() {
  const sid = currentSession.value?.id || props.sessionId;
  if (!sid) return;
  const toSave = messages.value.length ? messages.value : [DEFAULT_ASSISTANT_GREETING];
  // Rewinding pre-lock history must not make a started conversation editable.
  const rewindLegacy = !currentSession.value?.lockedMode
    && currentSession.value?.messages.some(m => m.role === 'user')
    && !toSave.some(m => m.role === 'user');
  const nextState = rewindLegacy
    ? lockSessionMode(currentNamespace.value, sid, activeMode.value, DEFAULT_ASSISTANT_GREETING, undefined, toSave)
    : upsertSessionMessages(currentNamespace.value, sid, toSave, DEFAULT_ASSISTANT_GREETING);
  currentSession.value = nextState.sessions.find((s) => s.id === sid) || nextState.sessions[0] || null;
  emit('sessions-updated');
}

function appendMessageToSession(namespace: string, sessionId: string, msg: ChatMessageRecord) {
  const activeSid = currentSession.value?.id || props.sessionId || 'default';
  if (currentNamespace.value === namespace && activeSid === sessionId) {
    messages.value.push(msg);
    persistMessages();
    return;
  }
  const state = loadChatSessions(namespace, DEFAULT_ASSISTANT_GREETING);
  const target = state.sessions.find((s) => s.id === sessionId);
  if (!target) return;
  upsertSessionMessages(namespace, sessionId, [...target.messages, msg], DEFAULT_ASSISTANT_GREETING, undefined, {
    keepActiveSession: true,
  });
  emit('sessions-updated');
}

// ---- 聊天流式状态与附件（按命名空间 + 会话 ID 严格隔离） ----
const inputText = ref('');
const sending = ref(false);
const activeStreamSessionKey = ref<string | null>(null);
const streamingReply = ref('');
const streamingActivities = ref<string[]>([]);

const currentSessionKey = computed(
  () => `${currentNamespace.value}:${currentSession.value?.id || props.sessionId || 'default'}`,
);
const isCurrentSessionStreaming = computed(
  () => sending.value && activeStreamSessionKey.value === currentSessionKey.value,
);
// Freeze the control during the initial checkpoint, but persist only on acceptance.
const isModeLocked = computed(() =>
  isCurrentSessionStreaming.value || Boolean(currentSession.value?.lockedMode)
  || messages.value.some(m => m.role === 'user'),
);

watch(
  () => [props.projectId, props.sessionId],
  () => {
    refreshProjectData();
    loadActiveSession();
    // 切换会话/项目时清理上一会话遗留的引擎交接横幅，并刷新缓存遥测
    pendingHandoffNotice.value = '';
    pendingHandoffPacket.value = '';
    cacheStats.value = getSessionCacheStats(currentSessionKey.value);
    rightPanelOpen.value = false;
    composerToolsVisible.value = false;
    rulesDialogVisible.value = false;
    contextInspectorOpen.value = false;
  },
  { immediate: true }
);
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
const projectPanel = ref<InstanceType<typeof ProjectCheckPanel> | null>(null);
const sessionDrafts = new Map<string, string>();
// Invalidate reads even if the user comes back to A before A's dialog/IPC resolves.
let workspaceEpoch = 0;
const agentRuns = ref<AgentRun[]>([]);
let agentEvidence: ReturnType<typeof createAgentRunEvidence> | null = null;
let unlistenAgentEvidence: UnlistenFn | undefined;
let agentEvidenceDisposed = false;
const agentEvidenceReady = isTauriRuntime()
  ? listen<unknown>('workspace-task-event', ({ payload }) => {
      if (agentEvidence?.receive(payload)) agentRuns.value = agentEvidence.rows();
    }).then((off) => {
      if (agentEvidenceDisposed) off();
      else unlistenAgentEvidence = off;
    }).catch(() => { /* Local evidence is optional; never fall back to web events. */ })
  : Promise.resolve();

function clearAgentEvidence() {
  agentEvidence = null;
  agentRuns.value = [];
}
onBeforeUnmount(() => {
  agentEvidenceDisposed = true;
  clearAgentEvidence();
  unlistenAgentEvidence?.();
});
watch([currentSessionKey, activeRepoDir], () => {
  if (taskTarget.value && sending.value) void stopStreaming();
  taskTarget.value = null;
  workspaceEpoch++;
  clearAgentEvidence();
  attachments.value = [];
  pendingImages.value = [];
  mentionAttachments.value = [];
  workspaceFilesCache.value = [];
}, { flush: 'sync' });

function changeTaskRepo(target: AgentTarget | null) {
  if (sending.value || runningTeamPipeline.value) return;
  workspaceEpoch++;
  taskTarget.value = target;
  if (target) {
    pendingHandoffPacket.value = '';
    pendingHandoffNotice.value = '';
  }
  if (target && permissionMode.value !== 'plan') permissionMode.value = 'ask';
  clearAgentEvidence();
  // An old @file or @git-diff reference must not follow a repo switch.
  mentionAttachments.value = [];
  workspaceFilesCache.value = [];
}

function taskRouteReady() {
  if (!taskTarget.value) return true;
  if (isTauriRuntime() && activeProject.value?.projectDir && activeMode.value === 'work'
      && activeProvider.value?.providerType === 'openai_api') return true;
  ElMessage.warning('单仓任务仅支持内置编码引擎。请切回或明确退出单仓任务。');
  return false;
}

function captureWorkspace() {
  const epoch = workspaceEpoch;
  const session = currentSessionKey.value;
  const dir = activeRepoDir.value;
  return () => epoch === workspaceEpoch && session === currentSessionKey.value && dir === activeRepoDir.value;
}

watch(currentSessionKey, (session, previous) => {
  if (previous === session) return;
  sessionDrafts.set(previous, inputText.value);
  inputText.value = sessionDrafts.get(session) || '';
  extraProjectDirs.value = [];
  permissionMode.value = loadPermissionMode();
  gitDrawerVisible.value = false;
  rewindDialogVisible.value = false;
  if (sending.value && previous === activeStreamSessionKey.value) void stopStreaming();
});

const activeAtState = computed(() => extractTrailingAtQuery(inputText.value));
const mentionCandidates = computed<MentionCandidate[]>(() => {
  if (taskTarget.value || !activeAtState.value.active) return [];
  return filterMentionCandidates(activeAtState.value.query, workspaceFilesCache.value, Boolean(activeRepoDir.value), 12);
});
const mentionMenuVisible = computed(
  () => activeAtState.value.active && mentionCandidates.value.length > 0,
);

watch([activeRepoDir, currentSessionKey, taskTarget], async ([dir]) => {
  const stillHere = captureWorkspace();
  if (!dir || taskTarget.value) {
    workspaceFilesCache.value = [];
    return;
  }
  try {
    const list = await tauriApi.listWorkspaceFilesForMention(dir, 500);
    if (stillHere()) workspaceFilesCache.value = list;
  } catch {
    if (stillHere()) workspaceFilesCache.value = [];
  }
}, { immediate: true });

watch(mentionCandidates, () => {
  mentionSelectedIndex.value = 0;
});

const contextBreakdown = computed(() => {
  const snap = getOrCreateFrozenMemorySnapshot(currentSessionKey.value);
  const skillText = buildSkillCatalogPrompt(loadedSkills.value);
  const mcpText = buildMcpCatalogPrompt(loadMcpServers());
  const mentionText = formatMentionAttachmentsPrompt(mentionAttachments.value);
  const historyText = messages.value.map((m) => m.content).join('\n');
  return computeContextBreakdown({
    systemText: getReplyBudgetHint(activeMode.value),
    memoryText: snap.combinedPrompt,
    skillsText: `${skillText}\n${mcpText}`,
    mentionsText: mentionText,
    historyText,
    budgetTokens: activeModelCapability.value.contextWindow,
  });
});

async function selectMentionCandidate(cand: MentionCandidate) {
  if (taskTarget.value) return;
  const stillHere = captureWorkspace();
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
      if (!stillHere()) return;
      const diffs: string[] = [];
      for (const f of st.files.slice(0, 6)) {
        const d = await tauriApi.gitFileDiff(st.repoRoot, f.path);
        if (!stillHere()) return;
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
      if (!stillHere()) return;
      const text = `分支: ${st.branch}\n干净: ${st.clean}\n变更文件:\n${st.files.map((f) => `${f.status} ${f.path}`).join('\n') || '(无)'}`;
      mentionAttachments.value = [
        ...mentionAttachments.value.filter((x) => x.id !== 'virtual:git-status'),
        { id: 'virtual:git-status', kind: 'git-status', label: '@git-status', path: 'git-status', content: text },
      ];
    } catch (err) {
      if (stillHere()) ElMessage.warning(`读取 Git 状态失败：${String(err)}`);
    }
    return;
  }
  if (!repo || !cand.path) {
    ElMessage.warning('请先为当前项目绑定本地源码目录');
    return;
  }
  try {
    const read = await tauriApi.readWorkspaceFileForMention(repo, cand.path);
    if (!stillHere()) return;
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
    if (stillHere()) ElMessage.warning(`读取引用文件失败：${String(err)}`);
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
const slashCandidates = computed<SlashCommandItem[]>(() => {
  const items = filterSlashCommands(inputText.value, props.enabledPluginIds, enabledSkillCandidates.value);
  const raw = inputText.value.trim().toLowerCase();
  // Exact commands must reach handleSend, not a fuzzy description match (e.g. /work → /diff).
  if (raw === '/check' || (isModeLocked.value && items.some(item => item.modeSwitch && item.command === raw))) {
    return [];
  }
  return items.filter(item => !item.modeSwitch || !isModeLocked.value);
});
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
    const changed = selectMode(item.modeSwitch);
    if (changed) {
      const label = ASSISTANT_MODES.find((m) => m.id === item.modeSwitch)?.label || item.modeSwitch;
      ElMessage.success(`已切换至「${label}」`);
    }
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
  if (item.actionType === 'show_canvas') {
    if (activeProject.value) openCodexPane('docs');
    else ElMessage.info('请先打开一个项目');
    return;
  }
  if (item.actionType === 'show_rules' || item.actionType === 'show_harness') {
    if (!activeRepoDir.value) {
      ElMessage.info('请先选择本地项目目录');
      return;
    }
    if (item.actionType === 'show_harness') {
      openCodexPane('harness');
    } else {
      rulesDialogVisible.value = true;
      void refreshProjectRuleFiles();
    }
    return;
  }
  if (item.actionType === 'show_context') {
    contextInspectorOpen.value = true;
    return;
  }
  if (item.actionType === 'open_office') {
    showOfficeStudio.value = true;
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
  if (item.actionType === 'sdd_workflow' || item.command === '/sdd') {
    sddDrawerVisible.value = true;
    void refreshProjectSddState();
    return;
  }
  if (item.actionType === 'bugfix_workflow' || item.command === '/bugfix') {
    await sendMessage(buildBugfixSlashPrompt());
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
  const stillHere = captureWorkspace();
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
    if (!stillHere()) return;
    const officeExts = new Set(['pptx', 'docx', 'xlsx', 'csv', 'pdf']);
    for (const p of paths) {
      const name = p.split(/[\\/]/).pop() || p;
      const ext = (name.split('.').pop() || '').toLowerCase();
      const content = officeExts.has(ext)
        ? await tauriApi.parseOfficeDocument(p)
        : await tauriApi.extractResumeAttachmentText(p);
      if (!stillHere()) return;
      attachments.value.push({ name, content });
    }
    if (paths.length) {
      ElMessage.success(`已挂载并解析 ${paths.length} 个参考文件`);
    }
  } catch (err) {
    if (stillHere()) ElMessage.error(`读取附件失败：${String(err)}`);
  }
}

async function bindLocalProjectDir() {
  if (sending.value) { ElMessage.info('请先停止当前任务再切换目录'); return; }
  const stillHere = captureWorkspace();
  try {
    const dir = await tauriApi.pickDirectory();
    if (!dir || !stillHere() || sending.value) return;
    const modeHint = activeMode.value === 'study' ? '（学习模式只读访问）' : activeMode.value === 'chat' ? '（只读检索）' : '';
    if (activeProject.value) {
      updateProject(activeProject.value.id, { projectDir: dir });
      refreshProjectData();
      emit('projects-updated');
      ElMessage.success(`已绑定本地源码目录${modeHint}：${dir}`);
    } else if (!extraProjectDirs.value.includes(dir)) {
      extraProjectDirs.value.push(dir);
      ElMessage.success(`已挂载本地目录${modeHint}：${dir}`);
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

// ---- 项目规则文件智能注入 / Post-Edit Hook / 内置 SDD+TDD / Plan Mode / Token 实时计量 / 轮次快照回滚 ----
interface ProjectRuleFileView {
  fileName: string;
  relativePath: string;
  byteSize: number;
  defaultEnabled: boolean;
  truncated: boolean;
  preview: string;
  content: string;
}

const projectRuleFiles = ref<ProjectRuleFileView[]>([]);
const enabledRuleFileNames = ref<string[]>([]);
const sddDrawerVisible = ref(false);
const projectSddState = ref<ProjectSddStateView | null>(null);
const sddInitializing = ref(false);

const postEditHookEnabled = computed({
  get: () => Boolean(activeProject.value?.postEditHookEnabled),
  set: (val: boolean) => {
    if (!activeProject.value) return;
    updateProject(activeProject.value.id, { postEditHookEnabled: val });
    refreshProjectData();
    emit('projects-updated');
  },
});

const postEditHookCommand = computed({
  get: () => activeProject.value?.postEditHookCommand || '',
  set: (val: string) => {
    if (!activeProject.value) return;
    updateProject(activeProject.value.id, { postEditHookCommand: val });
    refreshProjectData();
    emit('projects-updated');
  },
});

async function refreshProjectRuleFiles() {
  const dir = activeRepoDir.value;
  if (!dir || !isTauriRuntime()) {
    projectRuleFiles.value = [];
    enabledRuleFileNames.value = [];
    return;
  }
  try {
    const list = await tauriApi.readProjectRuleFiles(dir);
    if (activeRepoDir.value !== dir) return;
    projectRuleFiles.value = list;
    const validNames = new Set(list.map((r) => r.relativePath));
    const preserved = enabledRuleFileNames.value.filter((n) => validNames.has(n));
    enabledRuleFileNames.value = preserved.length
      ? preserved
      : list.filter((r) => r.defaultEnabled).map((r) => r.relativePath);
  } catch {
    projectRuleFiles.value = [];
    enabledRuleFileNames.value = [];
  }
}

function toggleRuleFile(relPath: string) {
  if (enabledRuleFileNames.value.includes(relPath)) {
    enabledRuleFileNames.value = enabledRuleFileNames.value.filter((p) => p !== relPath);
  } else {
    enabledRuleFileNames.value = [...enabledRuleFileNames.value, relPath];
  }
}

async function refreshProjectSddState() {
  const dir = activeRepoDir.value;
  if (!dir || !isTauriRuntime()) {
    projectSddState.value = null;
    return;
  }
  try {
    projectSddState.value = await tauriApi.readProjectSddState(dir);
  } catch {
    projectSddState.value = null;
  }
}

async function handleInitSddConstitution(content: string) {
  const dir = activeRepoDir.value;
  if (!dir) {
    ElMessage.warning('请先为当前项目绑定本地源码目录');
    return;
  }
  sddInitializing.value = true;
  try {
    projectSddState.value = await tauriApi.initProjectSddConstitution(dir, content);
    await refreshProjectRuleFiles();
    ElMessage.success('已初始化 .sdd/constitution.md 与 state.json');
  } catch (err) {
    ElMessage.error(`初始化宪章失败：${String(err)}`);
  } finally {
    sddInitializing.value = false;
  }
}

function handleTriggerSddNewFeature() {
  sddDrawerVisible.value = false;
  void sendMessage(buildSddSlashPrompt(projectSddState.value, '开始一个新特性（先进入 SPEC 阶段）'));
}

function handleTriggerSddBugfix() {
  sddDrawerVisible.value = false;
  void sendMessage(buildBugfixSlashPrompt(''));
}

function handleTriggerSddAdvancePhase() {
  sddDrawerVisible.value = false;
  const nextPhase = getNextSddPhase(projectSddState.value?.phase);
  void sendMessage(buildSddSlashPrompt(projectSddState.value, `推进到下一阶段：${nextPhase}`));
}

watch(
  () => activeRepoDir.value,
  () => {
    projectRuleFiles.value = [];
    enabledRuleFileNames.value = [];
    void refreshProjectRuleFiles();
    void refreshProjectSddState();
    void refreshWorktreeChoices();
  },
  { immediate: true },
);

function persistSessionExtra(
  namespaceKey: string,
  sessionId: string,
  patch: Partial<Pick<ChatSessionRecord, 'activePlan' | 'tokenUsage' | 'draftMode'>>,
) {
  if (!sessionId) return;
  const state = loadChatSessions(namespaceKey, DEFAULT_ASSISTANT_GREETING);
  let changed = false;
  const nextSessions = state.sessions.map((s) => {
    if (s.id !== sessionId) return s;
    changed = true;
    return { ...s, ...patch, updatedAt: new Date().toISOString() };
  });
  if (!changed) return;
  saveChatSessions(namespaceKey, { ...state, sessions: nextSessions });
  if (currentNamespace.value === namespaceKey && currentSession.value?.id === sessionId) {
    currentSession.value = { ...currentSession.value, ...patch };
  }
}

const activeSessionPlan = computed<SessionPlanState | null>(
  () => taskTarget.value ? null : currentSession.value?.activePlan || null,
);

const hasUnfinishedActivePlan = computed(() => {
  const plan = activeSessionPlan.value;
  if (!plan || plan.status !== 'approved') return false;
  return plan.steps.some((s) => s.enabled && s.status !== 'done' && s.status !== 'skipped');
});

function getMessagePlanQuestions(content: string): PlanQuestionsBlock | null {
  return parsePlanQuestionsBlock(content);
}

function getMessageExecutionPlan(content: string): SessionPlanState | null {
  const parsed = parseExecutionPlanBlock(content);
  if (!parsed) return null;
  if (activeSessionPlan.value && activeSessionPlan.value.planId === parsed.planId) {
    return activeSessionPlan.value;
  }
  return parsed;
}

// Migrated histories do not have a decision; inspect only the preceding user message.
function replyVisualIntentAt(index: number): ReplyVisualIntent {
  for (let i = index - 1; i >= 0; i--) {
    const user = messages.value[i];
    if (user.role === 'user') return user.visualIntent ?? classifyReplyVisual(activeMode.value, user.content);
  }
  return 'none';
}

function getDisplayMessageMarkdown(content: string): string {
  return stripPlanProtocolBlocks(content);
}

async function handleSubmitClarification(
  block: PlanQuestionsBlock,
  payload: { answers: Record<string, string[]>; note: string },
) {
  if (taskTarget.value) return;
  const prompt = buildClarificationSubmitPrompt(block.questions, payload.answers, payload.note);
  await sendMessage(prompt);
}

function handleUpdateSessionPlan(plan: SessionPlanState) {
  if (taskTarget.value || !currentSession.value) return;
  persistSessionExtra(currentNamespace.value, currentSession.value.id, { activePlan: plan });
}

async function handleApprovePlan(payload: { plan: SessionPlanState; permission: 'accept_edits' | 'ask' }) {
  if (taskTarget.value) return;
  if (currentSession.value) {
    persistSessionExtra(currentNamespace.value, currentSession.value.id, { activePlan: payload.plan });
  }
  selectPermission(payload.permission);
  ElMessage.success(
    payload.permission === 'accept_edits'
      ? '已批准计划并切换为「自动改文件」'
      : '已批准计划并切换为「逐步询问」',
  );
  await sendMessage(buildPlanExecutionPrompt(payload.plan, payload.permission));
}

async function handleResumePlan(plan: SessionPlanState) {
  if (taskTarget.value) return;
  if (permissionMode.value === 'plan') {
    selectPermission(plan.approvedPermission || 'accept_edits');
  }
  await sendMessage(buildResumeRemainingStepsPrompt(plan));
}

const sessionTokenUsage = computed<SessionTokenUsage | null>(
  () => currentSession.value?.tokenUsage || null,
);

const tokenMeter = computed(() =>
  computeContextMeter({
    modelName: activeProvider.value?.modelName || activeProvider.value?.providerType,
    apiUsage: sessionTokenUsage.value,
    messages: messages.value,
    contextSummary: currentSession.value?.contextSummary || null,
  }),
);

// ---- 轮次快照回滚与编辑重发分叉 ----
const rewindDialogVisible = ref(false);
const rewindTargetIdx = ref<number | null>(null);
const rewinding = ref(false);

const rewindTargetMessage = computed<ChatMessageRecord | null>(() => {
  if (rewindTargetIdx.value === null) return null;
  return messages.value[rewindTargetIdx.value] || null;
});

function openRewindDialog(idx: number) {
  rewindTargetIdx.value = idx;
  rewindDialogVisible.value = true;
}

async function confirmRewindTurn() {
  const idx = rewindTargetIdx.value;
  if (idx === null) return;
  rewinding.value = true;
  try {
    messages.value = messages.value.slice(0, idx);
    persistMessages();
    rewindDialogVisible.value = false;
    ElMessage.success('已回滚到此轮对话之前');
  } catch (err) {
    if (err !== 'cancel' && err !== 'close') ElMessage.error(`回滚失败：${String(err)}`);
  } finally {
    rewinding.value = false;
  }
}

function handleEditResendTurn(idx: number) {
  const target = messages.value[idx];
  if (!target || target.role !== 'user') return;
  inputText.value = target.content;
  messages.value = messages.value.slice(0, idx);
  persistMessages();
  ElMessage.info('已加载到输入框并截断后续轮次，修改后按回车即可分叉重发');
}

// ---- 实时工具审批状态 ----
const pendingToolApproval = ref<ToolApprovalRequestPayload | null>(null);
watch([activeStreamSessionKey, pendingToolApproval], ([key, approval]) => {
  emit('thread-status', key ? { key, state: approval ? 'approval' : 'running' } : null);
});
const submittingToolApproval = ref(false);
const activeTurnToken = ref('');
const cancelledTurnTokens = new Set<string>();
const stopping = ref(false);

async function handleToolApprovalDecision(decision: ToolApprovalDecision) {
  const req = pendingToolApproval.value;
  if (!req || submittingToolApproval.value || stopping.value || req.sessionId !== activeTurnToken.value || !isCurrentSessionStreaming.value) return;
  submittingToolApproval.value = true;
  try {
    const accepted = await tauriApi.respondToolApproval(req.approvalId, decision, req.sessionId);
    if (pendingToolApproval.value?.approvalId === req.approvalId) pendingToolApproval.value = null;
    if (!accepted) ElMessage.warning('该操作已结束或失效，未执行新的授权');
  } catch (err) {
    ElMessage.error(`提交审批结果失败：${String(err)}`);
  } finally {
    submittingToolApproval.value = false;
  }
}

// ---- 发送消息与流式响应 ----
const streamingView = computed(() => splitStreamingWorkspaceReply(streamingReply.value));
const streamingPlan = computed(() => presentPlanQuestions(streamingView.value.visibleMarkdown, true));

async function scrollToBottom() {
  await nextTick();
  if (scrollAreaRef.value) {
    scrollAreaRef.value.scrollTop = scrollAreaRef.value.scrollHeight;
  }
}

async function handleSend() {
  const raw = inputText.value.trim();
  if ((!raw && pendingImages.value.length === 0) || sending.value) return;

  if (raw.toLowerCase() === '/check') {
    inputText.value = '';
    if (activeMode.value !== 'work' && !selectMode('work')) return;
    await nextTick();
    projectPanel.value?.open();
    return;
  }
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

  if (!taskRouteReady()) return;
  inputText.value = '';
  await sendMessage(raw || '请分析我上传的图片内容。', raw);
}

async function sendMessage(text: string, directVisualRequest = '') {
  if ((!text.trim() && pendingImages.value.length === 0) || sending.value || runningTeamPipeline.value) return;
  if (!taskRouteReady()) return;
  const selectedRepo = taskTarget.value ? { ...taskTarget.value } : null;
  const targetNamespace = currentNamespace.value;
  const targetSessionId = currentSession.value?.id || props.sessionId || 'default';
  const targetSessionKey = `${targetNamespace}:${targetSessionId}`;
  const targetProject = activeProject.value;
  const targetMode = activeMode.value;
  const visualIntent = classifyReplyVisual(targetMode, directVisualRequest);
  const turn = { permissionMode: permissionMode.value, mode: targetMode, directory: activeRepoDir.value };
  const targetPermission = turn.permissionMode;
  const turnToken = targetSessionKey + ':run:' + Array.from(crypto.getRandomValues(new Uint32Array(4)), n => n.toString(16).padStart(8, '0')).join('');
  const targetDir = turn.directory;
  const turnWorkspaceEpoch = workspaceEpoch;
  const interrupted = () => turnWorkspaceEpoch !== workspaceEpoch || cancelledTurnTokens.has(turnToken) || currentSessionKey.value !== targetSessionKey || activeRepoDir.value !== targetDir;
  sending.value = true;
  stopping.value = false;
  activeTurnToken.value = turnToken;
  activeStreamSessionKey.value = targetSessionKey;
  const attachedNames = [
    ...attachments.value.map((a) => a.name),
    ...pendingImages.value.map((img) => `[图片] ${img.name}`),
  ];
  let turnCheckpointRef: string | undefined;
  let turnCheckpointAt: string | undefined;
  if (
    isTauriRuntime() &&
    targetMode === 'work' &&
    targetPermission === 'accept_edits' && activeProvider.value?.providerType === 'openai_api' &&
    activeRepoDir.value
  ) {
    try {
      const cp = await tauriApi.gitCreateCheckpoint(
        activeRepoDir.value,
        `turn-${Date.now().toString(36)}`,
      );
      if (cp?.refName) {
        turnCheckpointRef = cp.refName;
        turnCheckpointAt = new Date().toISOString();
      }
    } catch {
      // 非 Git 目录或无变更时静默跳过
    }
  }
  const userTurn: ChatMessageRecord = {
    role: 'user',
    content: text.trim(),
    visualIntent,
    ...(attachedNames.length ? { attachments: attachedNames } : {}),
    ...(turnCheckpointRef ? { checkpointRef: turnCheckpointRef, checkpointAt: turnCheckpointAt } : {}),
  };
  if (interrupted() || !acceptUserTurn(userTurn, targetMode)) {
    if (currentSessionKey.value === targetSessionKey) inputText.value = text;
    else sessionDrafts.set(targetSessionKey, text);
    sending.value = false;
    activeStreamSessionKey.value = null;
    activeTurnToken.value = '';
    stopping.value = false;
    cancelledTurnTokens.delete(turnToken);
    return;
  }
  clearAgentEvidence();
  void scrollToBottom();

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
  streamingReply.value = '';
  streamingActivities.value = [];
  pendingToolApproval.value = null;

  let unlistenStream: UnlistenFn | null = null;
  let unlistenAct: UnlistenFn | null = null;
  let unlistenApproval: UnlistenFn | null = null;
  let unlistenUsage: UnlistenFn | null = null;
  try {
    unlistenStream = await tauriApi.onProjectChatStream((p) => {
      if (cancelledTurnTokens.has(turnToken) || p?.sessionId !== turnToken) return;
      if (p?.delta) {
        streamingReply.value += p.delta;
        if (currentSessionKey.value === targetSessionKey) {
          void scrollToBottom();
        }
      }
    });
    unlistenAct = await tauriApi.onProjectChatActivity((p) => {
      if (cancelledTurnTokens.has(turnToken) || p?.sessionId !== turnToken) return;
      if (p?.delta) {
        streamingActivities.value = [...streamingActivities.value, p.delta];
      }
    });
    unlistenApproval = await tauriApi.onToolApprovalRequest((req) => {
      if (req?.sessionId !== turnToken || !req.approvalId) return;
      if (interrupted()) {
        void tauriApi.respondToolApproval(req.approvalId, 'deny', turnToken).catch(() => {});
        return;
      }
      if (req.approvalId) {
        pendingToolApproval.value = req;
        if (currentSessionKey.value === targetSessionKey) {
          void scrollToBottom();
        }
      }
    });
    unlistenUsage = await tauriApi.onProjectChatUsage((u) => {
      if (interrupted() || u?.sessionId !== turnToken) return;
      if (u && (u.totalTokens > 0 || u.promptTokens > 0)) {
        persistSessionExtra(targetNamespace, targetSessionId, {
          tokenUsage: {
            promptTokens: u.promptTokens,
            completionTokens: u.completionTokens,
            totalTokens: u.totalTokens,
            source: 'api',
            updatedAt: new Date().toISOString(),
          },
        });
      }
    });

    if (interrupted()) throw new Error('__STREAM_CANCELLED__');
    const proj = targetProject;
    const frozenSnap = getOrCreateFrozenMemorySnapshot(targetSessionKey);
    const skillCatalog = buildSkillCatalogPrompt(loadedSkills.value);
    const mcpCatalog = buildMcpCatalogPrompt(loadMcpServers());
    const handoffBlock = pendingHandoffPacket.value ? `${pendingHandoffPacket.value}\n\n` : '';
    const assembled = buildCacheFriendlyPrompt({
      sessionId: targetSessionKey,
      stableSystemCore:
        '你是 ls-agent 助手。当用户明确告知个人习惯/编码规范或长期事实时，可在回复末尾附带 <memory_update target="user|memory" op="add">简洁要点</memory_update> 沉淀记忆。',
      frozenMemoryText: frozenSnap.combinedPrompt,
      skillCatalogText: [skillCatalog, mcpCatalog].filter(Boolean).join('\n\n'),
      frozenProjectAnchor: proj ? `项目：${proj.name}` : '',
      dynamicModeText: [handoffBlock, mentionPromptBlock].filter(Boolean).join('\n\n'),
      userMessage: text.trim(),
    });
    if (currentSessionKey.value === targetSessionKey) {
      cacheStats.value = getSessionCacheStats(targetSessionKey);
    }
    pendingHandoffPacket.value = '';
    pendingHandoffNotice.value = '';

    const historyTurns = messages.value
      .slice(0, -1)
      .slice(-12)
      .map((m) => ({ role: m.role, content: m.content }));

    const dirs: string[] = [];
    if (proj?.projectDir) dirs.push(proj.projectDir);
    for (const d of selectedRepo ? [] : extraProjectDirs.value) {
      if (!dirs.includes(d)) dirs.push(d);
    }

    if (isTauriRuntime() && targetMode === 'work' && targetPermission !== 'plan' && dirs.length) {
      await agentEvidenceReady;
      if (interrupted()) throw new Error('__STREAM_CANCELLED__');
      if (!agentEvidenceDisposed && turnWorkspaceEpoch === workspaceEpoch) {
        agentEvidence = createAgentRunEvidence(targetSessionKey, turnToken);
      }
    }
    const reply = await tauriApi.projectChatWorkspaceWithOutcome({
      projectId: proj?.id || GENERAL_CHAT_NAMESPACE,
      sessionId: turnToken,
      projectName: proj?.name || '个人 AI 助手',
      projectRole: proj?.role || '开发者',
      directoryTree: !selectedRepo && proj
        ? proj.docs.map((d) => formatDocFullPath(d)).join('\n')
        : '',
      activeDocPath: !selectedRepo && activeDoc.value ? formatDocFullPath(activeDoc.value) : '',
      activeDocContent: selectedRepo ? '' : activeDoc.value?.content || '',
      docsSnapshot: !selectedRepo && proj
        ? proj.docs.slice(0, 12).map((d) => ({ path: formatDocFullPath(d), content: d.content }))
        : [],
      contextSummary: selectedRepo ? null : currentSession.value?.contextSummary || null,
      learningAnchor: !selectedRepo && proj ? buildLearningAnchorText(proj) : null,
      // The conversation remains visible, but old results and plans from another
      // repository are not automatically replayed in a newly scoped task.
      history: selectedRepo ? [] : historyTurns,
      userMessage: selectedRepo ? text.trim() : [assembled.stablePrefix, assembled.dynamicTail].filter(Boolean).join('\n\n'),
      projectPaths: dirs.length ? dirs : null,
      agentTarget: selectedRepo,
      attachments: payloadAttachments.length ? payloadAttachments : null,
      thinkingLevel: activeModelCapability.value.supportsThinking ? selectedThinkingLevel.value : 'off',
      maxOutputTokens: activeModelCapability.value.maxOutputTokens,
      images: payloadImages.length ? payloadImages : null,
      assistantMode: targetMode,
      responseVisualIntent: visualIntent,
      permissionMode: targetPermission,
      enabledRuleFiles: !selectedRepo && projectRuleFiles.value.length ? enabledRuleFileNames.value : null,
      postEditHook:
        !selectedRepo && proj?.postEditHookEnabled && proj?.postEditHookCommand?.trim()
          ? proj.postEditHookCommand.trim()
          : null,
      activePlanContext: selectedRepo ? null : buildActivePlanContextString(currentSession.value?.activePlan) || null,
      sddPhaseHint: selectedRepo ? null : buildSddPhaseHint(projectSddState.value) || null,
    });

    if (interrupted()) throw new Error('__STREAM_CANCELLED__');
    const rawReply = reply.text;
    const truncated = reply.finishReason === 'length';
    const memExtracted = extractMemoryUpdates(rawReply || streamingReply.value);
    if (!selectedRepo && !truncated && memExtracted.updates.length > 0) {
      applyMemoryUpdates(memExtracted.updates);
      ElMessage.success(`Hermes 已自动沉淀 ${memExtracted.updates.length} 条长期记忆（新会话生效以保护缓存）`);
    }

    const parsed = parseWorkspaceReply(memExtracted.cleanText);

    // 同步学习大纲与阶段小结（仅在项目文件夹内持久化）
    if (!selectedRepo && !truncated && proj && parsed.learningOutline?.length) {
      upsertProjectLearningOutline(proj.id, parsed.learningOutline, parsed.learningOutlineReplace);
      refreshProjectData();
      emit('projects-updated');
    }
    if (!selectedRepo && !truncated && proj && parsed.learningSummary) {
      addProjectLearningSummary(proj.id, parsed.learningSummary);
      refreshProjectData();
      emit('projects-updated');
    }

    const finalRawText = rawReply || streamingReply.value || '';
    const parsedPlan = selectedRepo || truncated ? null : parseExecutionPlanBlock(finalRawText);
    if (parsedPlan) {
      persistSessionExtra(targetNamespace, targetSessionId, { activePlan: parsedPlan });
    } else if (!selectedRepo && !truncated) {
      const progressUpdates = parsePlanProgressTags(finalRawText);
      const latestSession = loadChatSessions(targetNamespace, DEFAULT_ASSISTANT_GREETING).sessions.find(
        (s) => s.id === targetSessionId,
      );
      if (progressUpdates.length && latestSession?.activePlan) {
        const updatedPlan = applyPlanProgress(latestSession.activePlan, progressUpdates);
        persistSessionExtra(targetNamespace, targetSessionId, { activePlan: updatedPlan });
      }
    }
    if (!selectedRepo && activeRepoDir.value) {
      void refreshProjectSddState();
    }

    const assistantMsg: ChatMessageRecord = {
      role: 'assistant',
      content: parsed.displayMarkdown || rawReply.trim(),
      ...(truncated ? { finishReason: 'length' as const } : {}),
      ...(streamingActivities.value.length ? { activities: [...streamingActivities.value] } : {}),
    };

    // 依据 4 档权限模式决定动作预览 vs 自动应用（delete_doc 永远不自动放行）
    if (!selectedRepo && !truncated && targetMode === 'work' && proj && parsed.actions.length > 0 && targetPermission !== 'plan') {
      if (shouldAutoApplyActions(targetPermission, parsed.actions)) {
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

    // Don't show the same Plan card in the transient and saved messages at once.
    activeStreamSessionKey.value = null;
    streamingReply.value = '';
    appendMessageToSession(targetNamespace, targetSessionId, assistantMsg);
    if (currentSessionKey.value === targetSessionKey) {
      await scrollToBottom();
    }
    emitPetTaskEvent({ type: truncated ? 'error' : 'complete', taskId: chatTaskId, title: `AI 对话：${taskLabel}`,
      ...(truncated ? { detail: '触及输出上限，已保留部分回复' } : {}) });
  } catch (err) {
    const cancelled = isStreamCancelled(err) || cancelledTurnTokens.has(turnToken);
    const failure = String(err).slice(0, 240);
    const notice = cancelled ? '已停止本轮任务。已执行的操作不会自动撤销。' : '本轮未完成：' + failure;
    appendMessageToSession(targetNamespace, targetSessionId, {
      role: 'assistant',
      content: [streamingReply.value.trim(), notice].filter(Boolean).join('\n\n'),
      cancelled,
      ...(streamingActivities.value.length ? { activities: [...streamingActivities.value] } : {}),
    });
    emitPetTaskEvent({ type: cancelled ? 'complete' : 'error', taskId: chatTaskId, title: 'AI 对话：' + taskLabel, detail: notice });
    if (!cancelled) ElMessage.error(failure);
  } finally {
    if (unlistenStream) unlistenStream();
    if (unlistenAct) unlistenAct();
    if (unlistenApproval) unlistenApproval();
    if (unlistenUsage) unlistenUsage();
    if (agentEvidence && turnWorkspaceEpoch === workspaceEpoch && activeTurnToken.value === turnToken) {
      agentEvidence.endTurn();
      agentRuns.value = agentEvidence.rows();
    }
    pendingToolApproval.value = null;
    sending.value = false;
    activeStreamSessionKey.value = null;
    activeTurnToken.value = '';
    cancelledTurnTokens.delete(turnToken);
    stopping.value = false;
    streamingReply.value = '';
    streamingActivities.value = [];
  }
}

async function stopStreaming() {
  const turnToken = activeTurnToken.value;
  if (!turnToken || stopping.value) return;
  stopping.value = true;
  cancelledTurnTokens.add(turnToken);
  const req = pendingToolApproval.value;
  pendingToolApproval.value = null;
  try {
    const sent = await tauriApi.cancelAiStream('project-chat:' + turnToken);
    if (!sent && activeTurnToken.value === turnToken) throw new Error('未确认任务已停止');
  } catch (err) {
    if (activeTurnToken.value === turnToken) {
      stopping.value = false;
      ElMessage.warning('尚未确认进程退出，可再次停止：' + String(err));
    }
  } finally {
    if (req) void tauriApi.respondToolApproval(req.approvalId, 'deny', turnToken).catch(() => {});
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
  await sendMessage(prompt, prompt);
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

function handleWorkspaceShortcut(e: KeyboardEvent) {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'j') {
    e.preventDefault();
    terminalDockVisible.value = !terminalDockVisible.value;
  }
}

async function refreshWorktreeChoices() {
  const dir = activeRepoDir.value;
  if (!dir) {
    worktreeChoices.value = [];
    return;
  }
  try {
    const list = await tauriApi.gitListWorktrees(dir);
    worktreeChoices.value = list.map((w) => ({
      path: w.path,
      branch: w.branch || 'detached',
      isMain: w.isMain,
    }));
  } catch {
    worktreeChoices.value = [];
  }
}

function openCodexPane(tab: CodexWorkbenchTab) {
  if (codexPaneVisible.value && codexPaneTab.value === tab) {
    codexPaneVisible.value = false;
    rightPanelOpen.value = false;
    return;
  }
  codexPaneTab.value = tab;
  codexPaneVisible.value = true;
  if (tab === 'docs') {
    rightPanelOpen.value = true;
  }
  if (tab === 'harness') {
    void openHarnessDataRefresh();
  }
  if (tab === 'worktree') {
    void refreshWorktreeChoices();
  }
}

function handleSwitchCodexWorktree(payload: { path: string; branch: string; isMain: boolean }) {
  if (!payload.path) return;
  if (activeProject.value) {
    updateProject(activeProject.value.id, { projectDir: payload.path });
    refreshProjectData();
    emit('projects-updated');
  } else {
    extraProjectDirs.value = [payload.path, ...extraProjectDirs.value.filter((d) => d !== payload.path)];
  }
  const sid = currentSession.value?.id || props.sessionId;
  if (sid) {
    setSessionExecutionTarget(
      currentNamespace.value,
      sid,
      payload.isMain
        ? { mode: 'local', branch: payload.branch, worktreePath: payload.path }
        : { mode: 'worktree', branch: payload.branch, worktreePath: payload.path },
      DEFAULT_ASSISTANT_GREETING,
    );
    loadActiveSession();
    emit('sessions-updated');
  }
  ElMessage.success(
    payload.isMain
      ? `已切回本地主目录（${payload.branch || 'main'}）`
      : `已切换线程执行目标至 Worktree（${payload.branch}）`,
  );
}

function handleResetLocalTarget() {
  const mainWt = worktreeChoices.value.find((w) => w.isMain);
  if (mainWt) {
    handleSwitchCodexWorktree(mainWt);
    return;
  }
  const sid = currentSession.value?.id || props.sessionId;
  if (sid) {
    setSessionExecutionTarget(currentNamespace.value, sid, { mode: 'local' }, DEFAULT_ASSISTANT_GREETING);
    loadActiveSession();
    emit('sessions-updated');
  }
  ElMessage.success('已切回 Local 本地执行模式');
}

onMounted(() => {
  void scrollToBottom();
  window.addEventListener('keydown', handleWorkspaceShortcut);
  window.addEventListener('devnote:catalogs-updated', refreshM2RuntimeCatalogs);
  window.addEventListener('devnote:open-browser', handleOpenBrowserEvent);
  window.addEventListener('devnote:model-capabilities-updated', refreshModelCapTick);
  window.addEventListener('devnote:approval-resolved', handleRemoteApprovalResolved);
});

onBeforeUnmount(() => {
  workspaceEpoch++;
  void stopStreaming();
  emit('thread-status', null);
  window.removeEventListener('keydown', handleWorkspaceShortcut);
  window.removeEventListener('devnote:catalogs-updated', refreshM2RuntimeCatalogs);
  window.removeEventListener('devnote:open-browser', handleOpenBrowserEvent);
  window.removeEventListener('devnote:model-capabilities-updated', refreshModelCapTick);
  window.removeEventListener('devnote:approval-resolved', handleRemoteApprovalResolved);
});
const harnessFeatures = useWorkspaceAgentFeatures(() => activeRepoDir.value);

async function openHarnessDataRefresh() {
  await Promise.all([
    harnessFeatures.refreshRuntimeSkills(),
    harnessFeatures.refreshProjectMemory(),
    harnessFeatures.refreshSettingsAndHooks(),
    harnessFeatures.refreshMcpPool(),
    harnessFeatures.refreshBgProcesses(),
  ]);
}

async function openHarnessDrawer() {
  harnessFeatures.harnessPanelVisible.value = true;
  await openHarnessDataRefresh();
}

async function handleSaveHarnessMemory(payload: { topic: string; content: string; summary: string }) {
  try {
    const msg = await harnessFeatures.saveProjectMemoryTopic(payload.topic, payload.content, payload.summary);
    ElMessage.success(msg);
  } catch (err) {
    ElMessage.error(String(err));
  }
}

async function handleSaveHarnessPolicy(payload: { settingsJson: string; hooksJson: string }) {
  try {
    await harnessFeatures.saveSettingsAndHooks(payload.settingsJson, payload.hooksJson);
    ElMessage.success('已保存 .devnote/settings.json 与 .devnote/hooks.json');
  } catch (err) {
    ElMessage.error(String(err));
  }
}
</script>

<template>
  <div class="relative h-full flex bg-[var(--cx-surface,#ffffff)] overflow-hidden">
    <!-- 中央主对话舞台 -->
    <div class="flex-1 min-w-0 flex flex-col h-full" :class="{ 'workspace-starting': messages.length === 0 && !isCurrentSessionStreaming && activeMode !== 'study' }">
      <!-- 极简 48px 顶栏（Codex 风格高信噪比顶栏） -->
      <WorkspaceHeaderBar class="h-12 shrink-0 px-3 sm:px-5 border-b border-[var(--cx-border,#e2e8f0)] bg-[var(--cx-surface,#ffffff)] flex items-center justify-between gap-2">
        <div class="min-w-0 flex items-center gap-2 text-sm">
          <!-- 移动端竖屏抽屉呼出按钮 -->
          <button
            type="button"
            class="md:hidden w-8 h-8 rounded-lg flex items-center justify-center text-slate-600 hover:bg-slate-100 shrink-0 cursor-pointer"
            title="展开导航侧边栏"
            aria-label="展开导航侧边栏"
            aria-controls="workspace-sidebar"
            :aria-expanded="mobileSidebarOpen"
            @click="emit('toggle-mobile-sidebar')"
          >
            <el-icon :size="16"><Expand /></el-icon>
          </button>

          <span
            v-if="isModeLocked"
            data-testid="workspace-mode-locked"
            class="inline-flex shrink-0 items-center gap-1 px-2 h-8 text-[13px] font-medium text-slate-600"
            :title="activeModeMeta.label + '已锁定，新建对话可切换模式'"
          >
            {{ activeModeMeta.shortLabel }}
            <el-icon :size="12" aria-hidden="true"><Lock /></el-icon>
            <span class="sr-only">模式已锁定，新建对话可切换模式</span>
          </span>
          <el-dropdown v-else :key="currentSessionKey" class="shrink-0" trigger="click" placement="bottom-start" @command="selectMode">
            <button
              type="button"
              class="workspace-action font-medium"
              data-testid="workspace-mode"
              :aria-label="'对话模式：' + activeModeMeta.shortLabel"
              title="发送首条消息后锁定模式"
            >
              {{ activeModeMeta.shortLabel }}
              <el-icon :size="12" aria-hidden="true"><ArrowDown /></el-icon>
            </button>
            <template #dropdown>
              <el-dropdown-menu>
                <el-dropdown-item v-for="m in ASSISTANT_MODES" :key="m.id" :command="m.id">
                  {{ m.shortLabel }}
                  <el-icon v-if="activeMode === m.id"><Check /></el-icon>
                </el-dropdown-item>
              </el-dropdown-menu>
            </template>
          </el-dropdown>

          <span
            v-if="activeProject"
            class="hidden sm:inline-flex items-center gap-1.5 text-xs text-slate-500 shrink-0"
          >
            <el-icon :size="14"><FolderOpened /></el-icon>
            <span class="max-w-[140px] sm:max-w-[180px] truncate">{{ activeProject.name }}</span>
            <span class="text-slate-300">/</span>
          </span>
          <span class="font-semibold text-slate-800 truncate">
            {{ currentSession?.title || '新对话' }}
          </span>
          <span
            v-if="currentSession?.executionTarget?.mode === 'worktree'"
            data-testid="header-worktree-badge"
            class="hidden sm:inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-[#336699]/10 text-[#336699] font-mono text-[11px] shrink-0"
            :title="currentSession.executionTarget.worktreePath || ''"
          >
            WT · {{ currentSession.executionTarget.branch || 'worktree' }}
          </span>
          <span
            v-if="currentSession?.forkedFrom"
            class="hidden sm:inline-flex items-center px-1.5 py-0.5 rounded-md bg-slate-100 text-slate-500 text-[10.5px] shrink-0"
            :title="'分叉自：' + (currentSession.forkedFrom.title || '原线程')"
          >
            分叉
          </span>
        </div>

        <div class="flex items-center gap-1 shrink-0">
          <button
            v-if="activeMode === 'work'"
            type="button"
            class="workspace-action"
            @click="projectPanel?.open()"
          >本地检查</button>
          <button
            type="button"
            data-testid="header-terminal-toggle"
            class="workspace-action"
            :class="terminalDockVisible ? 'bg-[#336699]/12 text-[#336699] font-medium' : ''"
            title="底部集成终端 (⌘J / Ctrl+J)"
            @click="terminalDockVisible = !terminalDockVisible"
          >终端</button>
          <button
            v-if="activeRepoDir"
            type="button"
            data-testid="header-review-toggle"
            class="workspace-action"
            :class="codexPaneVisible && codexPaneTab === 'review' ? 'bg-[#336699]/12 text-[#336699] font-medium' : ''"
            aria-label="查看工作区改动"
            @click="openCodexPane('review')"
          >审查</button>
          <button
            v-if="activeRepoDir"
            type="button"
            data-testid="header-harness-toggle"
            class="workspace-action hidden sm:inline-flex"
            :class="codexPaneVisible && codexPaneTab === 'harness' ? 'bg-[#336699]/12 text-[#336699] font-medium' : ''"
            @click="openCodexPane('harness')"
          >运行时</button>
          <button
            v-if="activeProject"
            type="button"
            data-testid="header-docs-toggle"
            class="workspace-action hidden sm:inline-flex"
            :class="codexPaneVisible && codexPaneTab === 'docs' ? 'bg-[#336699]/12 text-[#336699] font-medium' : ''"
            @click="openCodexPane('docs')"
          >文档</button>
        </div>
      </WorkspaceHeaderBar>

      <ProjectCheckPanel
        v-if="activeMode === 'work'"
        :key="JSON.stringify([currentSessionKey, activeRepoDir])"
        ref="projectPanel"
        :directory="activeRepoDir"
        :session-key="currentSessionKey"
        :agent-runs="agentRuns"
        :disabled="permissionMode === 'plan'"
        @pick="bindLocalProjectDir"
      />

      <WorkspaceMessageList container-class="flex-1 min-h-0 flex flex-col">
      <!-- 无感引擎切换交接提示条 -->
      <div
        v-if="!taskTarget && pendingHandoffNotice"
        class="px-5 py-1.5 bg-[#336699]/8 border-b border-[#336699]/20 flex items-center justify-between text-xs text-slate-700 shrink-0"
      >
        <span>已无感切换引擎：<strong>{{ pendingHandoffNotice }}</strong>，下条消息将自动附带紧凑交接上下文。</span>
        <button type="button" class="text-slate-400 hover:text-slate-700 cursor-pointer" @click="pendingHandoffNotice = ''; pendingHandoffPacket = ''">×</button>
      </div>

      <!-- 对话滚动区 -->
      <div ref="scrollAreaRef" class="workspace-scroll flex-1 overflow-y-auto px-4 sm:px-6 py-4">
        <div class="workspace-thread mx-auto max-w-3xl">
          <!-- 学习模式专属伴学栏：快速动作 + 项目学习大纲进度 -->
          <div
            v-if="activeMode === 'study'"
            class="study-companion-bar mb-5 rounded-2xl border border-slate-200/90 bg-white px-4 py-3 space-y-2.5"
          >
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="flex flex-wrap items-center gap-2 text-xs text-slate-700 font-medium min-w-0">
                <span class="inline-block w-2 h-2 rounded-full bg-[#336699] shrink-0" />
                <span>学习模式 · 源码只读伴学</span>
                <span
                  v-if="activeRepoDir"
                  class="inline-flex items-center gap-1 max-w-[240px] truncate rounded-md bg-slate-100 px-2 py-0.5 text-[11px] font-mono font-normal text-slate-600"
                  :title="activeRepoDir"
                >
                  {{ activeRepoDir }}
                </span>
                <span v-if="studyProgressStats.total > 0" class="text-[11px] text-slate-500 font-normal">
                  · 已掌握 {{ studyProgressStats.mastered }}/{{ studyProgressStats.total }} 节（{{ studyProgressStats.percent }}%）
                </span>
              </div>
              <div class="flex flex-wrap items-center gap-1.5">
                <button
                  v-if="isTauriRuntime()"
                  type="button"
                  class="px-2.5 py-1 rounded-lg border border-slate-200 bg-slate-50/70 hover:border-[#336699]/50 hover:text-[#336699] text-[11px] text-slate-700 transition cursor-pointer"
                  @click="bindLocalProjectDir"
                >
                  {{ activeRepoDir ? '切换项目目录' : '挂载项目目录' }}
                </button>
                <button
                  type="button"
                  class="px-2.5 py-1 rounded-lg border border-slate-200 bg-slate-50/70 hover:border-[#336699]/50 hover:text-[#336699] text-[11px] text-slate-700 transition cursor-pointer"
                  @click="sendMessage('请针对当前项目或主题，为我制定一份循序渐进的学习大纲（用 <learning_outline> 输出阶段节点）。')"
                >
                  生成学习大纲
                </button>
                <button
                  type="button"
                  class="px-2.5 py-1 rounded-lg border border-slate-200 bg-slate-50/70 hover:border-[#336699]/50 hover:text-[#336699] text-[11px] text-slate-700 transition cursor-pointer"
                  @click="sendMessage('请用 markmap 思维导图梳理当前核心知识架构。', '用思维导图')"
                >
                  生成思维导图
                </button>
                <button
                  type="button"
                  class="px-2.5 py-1 rounded-lg border border-slate-200 bg-slate-50/70 hover:border-[#336699]/50 hover:text-[#336699] text-[11px] text-slate-700 transition cursor-pointer"
                  @click="sendMessage('请基于当前讨论的核心知识点，用 study_quiz 出 1 道随堂自测题检验我的理解。', '出 1 道随堂自测题')"
                >
                  随堂自测
                </button>
                <button
                  v-if="studyOutlineNodes.length > 0"
                  type="button"
                  class="px-2 py-1 rounded-lg text-[11px] text-[#336699] hover:bg-slate-100 transition cursor-pointer"
                  @click="studyOutlineExpanded = !studyOutlineExpanded"
                >
                  {{ studyOutlineExpanded ? '收起大纲' : '查看大纲' }}
                </button>
              </div>
            </div>
            <div v-if="studyOutlineExpanded && studyOutlineNodes.length > 0" class="pt-1 border-t border-slate-100 flex flex-wrap gap-1.5">
              <button
                v-for="node in studyOutlineNodes"
                :key="node.id"
                type="button"
                class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg border text-[11px] transition cursor-pointer"
                :class="
                  node.status === 'mastered'
                    ? 'border-emerald-200 bg-emerald-50/60 text-emerald-700'
                    : node.status === 'in_progress'
                      ? 'border-[#336699]/40 bg-[#336699]/8 text-[#336699] font-medium'
                      : 'border-slate-200 bg-slate-50 text-slate-600 hover:border-[#336699]/40'
                "
                @click="sendMessage(`请带我深入学习「${node.title}」这一节：${node.summary || '讲透原理与核心代码链路'}`)"
              >
                <span>{{ node.status === 'mastered' ? '✓' : node.status === 'in_progress' ? '●' : '○' }}</span>
                <span>{{ node.title }}</span>
              </button>
            </div>
          </div>

          <div v-if="messages.length === 0 && !isCurrentSessionStreaming" class="workspace-empty text-center">
            <h2 class="text-2xl font-semibold tracking-tight text-slate-900 break-words">
              {{ activeMode === 'work' ? '今天想改什么？' : activeMode === 'study' ? '今天想学什么？' : '有什么我可以帮你的？' }}
            </h2>
            <p v-if="!activeProvider" class="mt-2 text-sm text-slate-500">
              尚未配置 AI 模型。<button type="button" class="text-[#336699] underline underline-offset-4" @click="emit('open-settings')">去配置模型</button>
            </p>
            <p v-else-if="(activeMode === 'work' || activeMode === 'study') && !activeRepoDir && isTauriRuntime()" class="mt-2 text-sm text-slate-500">
              <button type="button" class="text-[#336699] underline underline-offset-4" @click="bindLocalProjectDir">打开本地项目</button>{{ activeMode === 'study' ? '后，即可只读查阅源码、梳理架构并交互伴学。' : '后，可以检查文件、运行测试。' }}
            </p>
          </div>

          <!-- 对话消息流（Codex 风格清爽通栏） -->
          <div v-else class="codex-thread space-y-6 pb-4">
            <div
              v-for="(msg, idx) in messages"
              :key="idx"
              class="group"
            >
              <!-- 用户消息：右侧柔和石墨灰气泡 -->
              <div v-if="msg.role === 'user'" class="flex flex-col items-end gap-1">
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
                <div class="flex items-center gap-1.5 text-[11px] text-slate-400 opacity-0 group-hover:opacity-100 transition">
                  <span
                    v-if="msg.checkpointRef"
                    class="px-1.5 py-0.5 rounded bg-slate-100 text-slate-500 font-mono text-[10px]"
                    :title="`已自动创建 Git 快照：${msg.checkpointRef}`"
                  >快照</span>
                  <button
                    type="button"
                    class="px-1.5 py-0.5 rounded hover:bg-slate-200/70 hover:text-slate-700 transition cursor-pointer"
                    @click="handleEditResendTurn(idx)"
                  >编辑重发</button>
                  <button
                    type="button"
                    class="px-1.5 py-0.5 rounded hover:bg-slate-200/70 hover:text-slate-700 transition cursor-pointer"
                    @click="openRewindDialog(idx)"
                  >回滚到此轮</button>
                </div>
              </div>

              <!-- 助手消息：无边框通栏 Markdown + 内置可视化回答引擎 -->
              <div v-else class="space-y-2.5">
                <ToolActivityTimeline
                  v-if="msg.activities?.length"
                  :activities="msg.activities"
                  :running="false"
                />

                <div class="px-1 py-0.5 text-slate-800">
                  <MarkdownWithMermaid
                    :content="getDisplayMessageMarkdown(msg.content)"
                    :visual-intent="replyVisualIntentAt(idx)"
                    :heading-id-prefix="`chat-msg-${idx}-`"
                    @ask-node="(prompt) => sendMessage(prompt)"
                  />
                </div>

                <p v-if="msg.finishReason === 'length'" role="status" class="text-xs text-amber-800" data-reply-incomplete>
                  回复达到输出上限，已保留收到的内容。你可以让我从中断处继续。
                </p>

                <PlanModeCard
                  v-if="!taskTarget && (getMessagePlanQuestions(msg.content) || getMessageExecutionPlan(msg.content))"
                  :questions-block="getMessagePlanQuestions(msg.content)"
                  :plan="getMessageExecutionPlan(msg.content)"
                  :disabled="sending || msg.cancelled || msg.finishReason === 'length'"
                  @submit-clarification="(p) => { const blk = getMessagePlanQuestions(msg.content); if (blk) handleSubmitClarification(blk, p); }"
                  @update-plan="handleUpdateSessionPlan"
                  @approve-plan="handleApprovePlan"
                  @resume-plan="handleResumePlan"
                />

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
                    type="button"
                    data-testid="turn-fork-btn"
                    class="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] text-slate-500 hover:text-[#336699] hover:bg-slate-200/60 transition cursor-pointer"
                    @click="emit('fork-session', idx)"
                  >
                    从此分叉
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

            <!-- 正在流式生成中（严格绑定当前会话） -->
            <div v-if="isCurrentSessionStreaming" class="space-y-2.5">
              <ToolActivityTimeline
                v-if="streamingActivities.length"
                :activities="streamingActivities"
                :running="true"
              />
              <ToolApprovalCard
                v-if="pendingToolApproval"
                :approval="pendingToolApproval"
                :submitting="submittingToolApproval"
                @decide="handleToolApprovalDecision"
              />
              <div class="px-1 py-0.5 text-slate-800">
                <MarkdownWithMermaid
                  v-if="streamingPlan.markdown"
                  :content="streamingPlan.markdown"
                  :visual-intent="replyVisualIntentAt(messages.length)"
                  streaming
                  heading-id-prefix="chat-stream-"
                />
                <div v-else-if="!streamingPlan.questions" class="text-xs text-slate-400">
                  {{ streamingPlan.pending ? '正在整理需要确认的选项…' : '正在思考并组织回答…' }}
                </div>
                <PlanModeCard v-if="!taskTarget && streamingPlan.questions" :questions-block="streamingPlan.questions" disabled />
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

      </WorkspaceMessageList>

      <!-- Codex 底部集成终端与快捷命令 Dock (⌘J / Ctrl+J) -->
      <CodexTerminalDock
        v-model:visible="terminalDockVisible"
        :directory="activeRepoDir"
        :disabled="permissionMode === 'plan'"
        :bg-processes="harnessFeatures.bgProcesses.value"
        :bg-process-detail="harnessFeatures.bgProcessDetail.value"
        @send-to-ai="(p) => sendMessage(p)"
        @refresh-bg-processes="harnessFeatures.refreshBgProcesses"
        @inspect-bg-process="harnessFeatures.inspectBgProcess"
        @kill-bg-process="harnessFeatures.killBgProcess"
      />

      <!-- 底部超级输入框 -->
      <WorkspaceComposer container-class="workspace-composer-shell shrink-0 px-3 sm:px-6 pb-4 pt-1 bg-[var(--cx-surface,#ffffff)]">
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

          <TaskRepoPicker
            v-if="isTauriRuntime() && activeProject?.projectDir && taskTarget"
            :key="JSON.stringify([currentSessionKey, activeRepoDir])"
            :project="activeProject.projectDir"
            :selected="taskTarget"
            :read-only="permissionMode === 'plan'"
            :disabled="sending || runningTeamPipeline"
            @choose="changeTaskRepo"
          />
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
              v-for="(dir, idx) in taskTarget ? [] : extraProjectDirs"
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

          <!-- Codex 风格输入框卡片 -->
          <div
            class="codex-composer rounded-2xl border border-slate-200/95 bg-white shadow-xs focus-within:border-[#336699]/60 focus-within:ring-2 focus-within:ring-[#336699]/10 transition"
            @dragover.prevent
            @drop.prevent="handleComposerDrop"
          >
            <textarea
              ref="textareaRef"
              v-model="inputText"
              rows="2"
              :placeholder="activeMode === 'work' ? '描述要做的改动…' : activeMode === 'study' ? '输入想学习的内容…' : '发条消息…'"
              aria-label="消息"
              class="w-full resize-none border-0 bg-transparent px-4 pt-3 pb-1 text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none max-h-44"
              @input="autoResizeTextarea"
              @keydown="handleComposerKeydown"
              @paste="handleComposerPaste"
            />

            <div class="px-2.5 pb-2.5 pt-0.5 flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
              <div class="flex flex-wrap items-center gap-1">
                <el-popover v-model:visible="composerToolsVisible" placement="top-start" :width="212" trigger="click" @after-enter="focusComposerTools">
                  <template #reference>
                    <button ref="composerToolsTrigger" type="button" class="workspace-action" aria-label="添加或设置" :aria-expanded="composerToolsVisible" aria-controls="composer-tools" title="附件与回复设置" @keydown.esc.stop="closeComposerTools">

                      <el-icon :size="17"><Plus /></el-icon>
                    </button>
                  </template>
                  <div id="composer-tools" ref="composerToolsBody" class="space-y-1" role="group" aria-label="附件与回复设置" @keydown.esc.stop.prevent="closeComposerTools">
                    <button type="button" class="workspace-menu-item" @click="closeComposerTools(); attachLocalFile()">
                      <el-icon><Paperclip /></el-icon>添加文件
                    </button>
                    <button v-if="activeModelCapability.supportsVision" type="button" class="workspace-menu-item" @click="closeComposerTools(); triggerImagePicker()">
                      <el-icon><Picture /></el-icon>添加图片
                    </button>
                    <button v-if="isTauriRuntime()" type="button" class="workspace-menu-item" @click="closeComposerTools(); bindLocalProjectDir()">
                      <el-icon><FolderOpened /></el-icon>选择项目目录
                    </button>
                    <label v-if="activeModelCapability.supportsThinking" class="workspace-menu-item justify-between">
                      思考深度
                      <select v-model="selectedThinkingLevel" class="p-1 rounded border border-slate-200" aria-label="思考深度">
                        <option v-for="lvl in THINKING_LEVEL_OPTIONS" :key="lvl.value" :value="lvl.value">{{ lvl.label }}</option>
                      </select>
                    </label>
                    <p class="pt-1.5 px-2 text-[11px] text-slate-500 border-t border-slate-100" title="⌘K 或 Ctrl+K 快速跳转">
                      <kbd>/</kbd> 命令 · <kbd>@</kbd> 引用
                    </p>
                  </div>
                </el-popover>
                <!-- 四档标准权限模式选择（仅工作模式可写，聊天/学习模式自动只读隐藏） -->
                <el-dropdown v-if="activeMode === 'work'" trigger="click" @command="(cmd: PermissionMode) => selectPermission(cmd)">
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
                        v-for="p in visiblePermissions"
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

                <!-- 线程级 Worktree 执行环境切换器（仅在已启用或存在额外 Worktree 时按需显示） -->
                <el-dropdown v-if="activeMode === 'work' && activeRepoDir && (currentSession?.executionTarget?.mode === 'worktree' || worktreeChoices.some((w) => !w.isMain))" trigger="click" @visible-change="(v: boolean) => v && refreshWorktreeChoices()">
                  <button
                    type="button"
                    data-testid="composer-execution-target"
                    class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg border text-xs transition cursor-pointer"
                    :class="
                      currentSession?.executionTarget?.mode === 'worktree'
                        ? 'border-[#336699]/40 bg-[#336699]/8 text-[#336699] font-medium'
                        : 'border-slate-200 bg-white hover:bg-slate-50 text-slate-600'
                    "
                  >
                    <span class="font-mono text-[11px] max-w-[120px] truncate">
                      {{ currentSession?.executionTarget?.mode === 'worktree' ? 'Worktree · ' + (currentSession.executionTarget.branch || 'wt') : 'Local' }}
                    </span>
                    <el-icon :size="11"><ArrowDown /></el-icon>
                  </button>
                  <template #dropdown>
                    <el-dropdown-menu>
                      <el-dropdown-item @click="handleResetLocalTarget">
                        Local（主目录）
                      </el-dropdown-item>
                      <el-dropdown-item
                        v-for="wt in worktreeChoices.filter((w) => !w.isMain)"
                        :key="wt.path"
                        @click="handleSwitchCodexWorktree(wt)"
                      >
                        Worktree · {{ wt.branch }}
                      </el-dropdown-item>
                      <el-dropdown-item divided @click="openCodexPane('worktree')">
                        管理 / 新建 Worktree…
                      </el-dropdown-item>
                    </el-dropdown-menu>
                  </template>
                </el-dropdown>

                <!-- 未完成已批准计划续跑按钮 -->
                <button
                  v-if="hasUnfinishedActivePlan && activeSessionPlan"
                  type="button"
                  :disabled="sending"
                  class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg border border-[#336699]/40 bg-[#336699]/8 text-[#336699] text-xs font-medium hover:bg-[#336699]/15 disabled:opacity-50 transition cursor-pointer"
                  @click="handleResumePlan(activeSessionPlan)"
                >
                  继续未完成步骤
                </button>

              </div>

              <!-- 右下角：模型切换器 + 发送/停止 -->
              <div class="flex items-center gap-2">
                <ModelSwitcher compact @engine-switched="handleEngineSwitched" />
                <button
                  v-if="isCurrentSessionStreaming"
                  type="button"
                  class="inline-flex items-center gap-1 px-3 py-1.5 rounded-xl bg-slate-800 text-white text-xs font-medium hover:bg-slate-900 transition cursor-pointer"
                  :disabled="stopping"
                  @click="stopStreaming"
                >
                  {{ stopping ? '正在停止…' : '停止' }}
                </button>
                <button
                  v-else
                  type="button"
                  :disabled="sending || (!inputText.trim() && pendingImages.length === 0)"
                  class="inline-flex items-center gap-1 px-3.5 py-1.5 rounded-xl bg-[#336699] text-white text-xs font-medium hover:bg-[#2a547d] disabled:opacity-40 disabled:cursor-not-allowed transition cursor-pointer"
                  @click="handleSend"
                >
                  <el-icon :size="13"><Position /></el-icon>
                  发送
                </button>
              </div>
            </div>
          </div>

          <div v-if="tokenMeter.shouldWarnCompact || (activeMode === 'work' && activeProvider && activeProvider.providerType !== 'openai_api' && permissionMode === 'ask')" class="px-1 pt-2 text-[11px] text-slate-600 flex flex-wrap gap-3">
            <span v-if="activeMode === 'work' && activeProvider && activeProvider.providerType !== 'openai_api' && permissionMode === 'ask'">外部 CLI 引擎在「逐项审批」下保持只读，切换为「智能放行」或「完全自主」即可开放编辑。</span>
            <button v-if="tokenMeter.shouldWarnCompact" type="button" class="text-amber-800 hover:underline" @click="compactCurrentSession">上下文已用 {{ tokenMeter.percent }}%，压缩上下文</button>
          </div>
        </div>
      </WorkspaceComposer>
    </div>

    <!-- 右侧按需画布（项目文档 + 学习大纲 + Phase 2 Harness 抽屉） -->
    <WorkspaceRightCanvas
      v-model:drawer-visible="harnessFeatures.harnessPanelVisible.value"
      :project-dir="activeProject?.projectDir || ''"
      :runtime-skills="harnessFeatures.runtimeSkills.value"
      :loaded-skill-preview="harnessFeatures.loadedSkillPreview.value"
      :project-memory="harnessFeatures.projectMemory.value"
      :settings-and-hooks="harnessFeatures.settingsAndHooks.value"
      :mcp-pool-sessions="harnessFeatures.mcpPoolSessions.value"
      :bg-processes="harnessFeatures.bgProcesses.value"
      :bg-process-detail="harnessFeatures.bgProcessDetail.value"
      :loading="harnessFeatures.settingsHooksLoading.value"
      @refresh-all="openHarnessDrawer"
      @inspect-skill="harnessFeatures.inspectRuntimeSkill"
      @select-memory-topic="harnessFeatures.refreshProjectMemory"
      @save-memory="handleSaveHarnessMemory"
      @save-settings-hooks="handleSaveHarnessPolicy"
      @refresh-mcp-pool="harnessFeatures.refreshMcpPool"
      @reset-mcp-pool="harnessFeatures.resetMcpPool"
      @refresh-bg-processes="harnessFeatures.refreshBgProcesses"
      @inspect-bg-process="harnessFeatures.inspectBgProcess"
      @kill-bg-process="harnessFeatures.killBgProcess"
    >
    <CodexWorkbenchPane
      v-model:visible="codexPaneVisible"
      v-model:active-tab="codexPaneTab"
      :repo-dir="activeRepoDir"
      :session-key="currentSessionKey"
      :has-project="Boolean(activeProject)"
      :runtime-skills="harnessFeatures.runtimeSkills.value"
      :loaded-skill-preview="harnessFeatures.loadedSkillPreview.value"
      :project-memory="harnessFeatures.projectMemory.value"
      :settings-and-hooks="harnessFeatures.settingsAndHooks.value"
      :mcp-pool-sessions="harnessFeatures.mcpPoolSessions.value"
      :bg-processes="harnessFeatures.bgProcesses.value"
      :bg-process-detail="harnessFeatures.bgProcessDetail.value"
      :harness-loading="harnessFeatures.settingsHooksLoading.value"
      @send-review-comments="(p) => sendMessage(p)"
      @open-full-git-review="gitDrawerVisible = true"
      @switch-worktree="handleSwitchCodexWorktree"
      @refresh-harness="openHarnessDataRefresh"
      @inspect-skill="harnessFeatures.inspectRuntimeSkill"
      @select-memory-topic="harnessFeatures.refreshProjectMemory"
      @save-memory="handleSaveHarnessMemory"
      @save-settings-hooks="handleSaveHarnessPolicy"
      @refresh-mcp-pool="harnessFeatures.refreshMcpPool"
      @reset-mcp-pool="harnessFeatures.resetMcpPool"
      @refresh-bg-processes="harnessFeatures.refreshBgProcesses"
      @inspect-bg-process="harnessFeatures.inspectBgProcess"
      @kill-bg-process="harnessFeatures.killBgProcess"
    >
      <template #docs>
        <div v-if="activeProject" class="flex-1 min-h-0 flex flex-col h-full">
          <div class="px-3 py-2 border-b border-slate-200/70 flex items-center justify-between gap-2">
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
        </div>
      </template>
    </CodexWorkbenchPane>
    </WorkspaceRightCanvas>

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

    <el-dialog v-model="rulesDialogVisible" title="项目规则" width="min(26rem, calc(100vw - 24px))" destroy-on-close>
      <div class="space-y-3 text-xs text-slate-700">
        <div>
          <div class="flex items-center justify-between mb-1.5">
            <span class="font-semibold text-slate-800">项目规则文件注入</span>
            <span class="text-[11px] text-slate-400">单文件 ≤6k / 总 ≤12k</span>
          </div>
          <div v-if="projectRuleFiles.length" class="space-y-1.5">
            <label
              v-for="rf in projectRuleFiles"
              :key="rf.relativePath"
              class="flex items-center justify-between gap-2 px-2 py-1.5 rounded-lg border border-slate-200 bg-[#F7F8FA] cursor-pointer"
            >
              <span class="flex items-center gap-2 min-w-0">
                <input
                  type="checkbox"
                  :checked="enabledRuleFileNames.includes(rf.relativePath)"
                  class="rounded border-slate-300 text-[#336699]"
                  @change="toggleRuleFile(rf.relativePath)"
                />
                <span class="font-mono text-[11px] text-slate-800 truncate">{{ rf.relativePath }}</span>
              </span>
              <span class="text-[10px] text-slate-400 shrink-0">{{ Math.ceil(rf.byteSize / 1024) }}KB</span>
            </label>
          </div>
          <div v-else class="text-[11px] text-slate-400 py-1">
            未检测到 AGENTS.md / CLAUDE.md / .sdd/constitution.md / .cursorrules
          </div>
        </div>

        <div v-if="activeProject" class="pt-2 border-t border-slate-200 space-y-1.5">
          <label class="flex items-center justify-between cursor-pointer">
            <span class="font-semibold text-slate-800">Post-Edit Hook（改文件后自动校验）</span>
            <input
              v-model="postEditHookEnabled"
              type="checkbox"
              class="rounded border-slate-300 text-[#336699]"
            />
          </label>
          <input
            v-model="postEditHookCommand"
            type="text"
            placeholder="例如：npm run lint 或 npm test"
            class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-[11px] font-mono text-slate-800 placeholder:text-slate-400 focus:outline-none focus:border-[#336699]"
          />
        </div>
      </div>
    </el-dialog>

    <!-- Git Diff / Checkpoint / Worktree 侧抽屉 -->
    <GitWorkspaceDrawer
      :key="JSON.stringify([currentSessionKey, activeRepoDir])"
      v-model="gitDrawerVisible"
      :project-id="activeProject?.id || ''"
      :repo-dir="activeRepoDir"
      :test-summaries="projectPanel?.testSummaries"
      @switch-worktree="handleSwitchWorktreeDir"
    />

    <!-- 内置 SDD+TDD 工程工作流侧抽屉 -->
    <SddWorkflowDrawer
      v-model:visible="sddDrawerVisible"
      :state="projectSddState"
      :initializing="sddInitializing"
      @init-constitution="handleInitSddConstitution"
      @trigger-new-feature="handleTriggerSddNewFeature"
      @trigger-bugfix="handleTriggerSddBugfix"
      @trigger-advance-phase="handleTriggerSddAdvancePhase"
      @refresh="refreshProjectSddState"
    />

    <!-- 轮次回滚只影响对话。Git 快照不能完整表示本地未跟踪内容。 -->
    <el-dialog v-model="rewindDialogVisible" title="回滚到此轮" width="440px" destroy-on-close>
      <div class="space-y-3 text-xs text-slate-700">
        <p class="m-0 leading-relaxed">
          确认删除本轮及之后的所有对话记录吗？
        </p>
        <p class="m-0 text-xs text-slate-600">只回滚对话，不会修改项目文件。</p>
        <div v-if="rewindTargetMessage?.checkpointRef" class="text-[11px] text-slate-500">
          该轮 Git 快照只记录已跟踪文件：<code>{{ rewindTargetMessage.checkpointRef }}</code>
        </div>
      </div>
      <template #footer>
        <div class="flex justify-end gap-2">
          <el-button size="small" @click="rewindDialogVisible = false">取消</el-button>
          <el-button size="small" type="primary" :loading="rewinding" @click="confirmRewindTurn">
            只回滚对话
          </el-button>
        </div>
      </template>
    </el-dialog>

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

    <el-dialog v-model="contextInspectorOpen" title="会话上下文" width="min(460px, 94vw)" destroy-on-close>
      <p class="mb-3 text-sm text-slate-600">估计使用 {{ contextBreakdown.totalTokens }} / {{ contextBreakdown.budgetTokens }} tokens</p>
      <dl class="space-y-2 text-sm text-slate-600">
        <div v-for="part in contextBreakdown.segments" :key="part.key" class="flex justify-between">
          <dt>{{ part.label }}</dt><dd>{{ part.tokens }} tokens ({{ part.percent }}%)</dd>
        </div>
      </dl>
      <template #footer>
        <el-button @click="contextInspectorOpen = false; openMemoryHub('memory')">管理记忆</el-button>
        <el-button @click="contextInspectorOpen = false; compactCurrentSession()">压缩上下文</el-button>
      </template>
    </el-dialog>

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

<style scoped>
.workspace-action {
  display: inline-flex; align-items: center; justify-content: center; gap: .25rem;
  min-height: 32px; padding: .25rem .5rem; border-radius: .5rem;
  color: #48586a; font-size: .8125rem; white-space: nowrap; cursor: pointer;
}
.workspace-menu-item {
  display: flex; width: 100%; gap: .5rem; align-items: center;
  padding: .45rem .55rem; border-radius: .5rem; color: #334155;
  text-align: left; font-size: .8125rem; cursor: pointer;
}
.workspace-action:hover, .workspace-menu-item:hover { background: #f1f4f7; }
.workspace-action:focus-visible, .workspace-menu-item:focus-visible {
  outline: 2px solid #336699; outline-offset: 2px;
}
.workspace-empty { padding: 1rem 0 .4rem; }
.workspace-starting .workspace-thread { min-height: 100%; display: flex; flex-direction: column; justify-content: flex-end; }
.workspace-starting :deep(.workspace-composer-shell) { margin-bottom: clamp(1rem, 40dvh - 2rem, 22rem); }
.workspace-starting:has(:deep(.checks .body)) :deep(.workspace-composer-shell) { margin-bottom: 0; }
@media (max-height: 650px) {
  .workspace-starting :deep(.workspace-composer-shell) { margin-bottom: .5rem; }
}
</style>
