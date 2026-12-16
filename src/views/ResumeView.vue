<script setup lang="ts">
import { target } from '../utils/training';
import { useStealthStore } from '../utils/stealthStore';
const { t } = useStealthStore();
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ArrowDown,
  ArrowLeft,
  ChatDotRound,
  Check,
  Clock,
  Close,
  CollectionTag,
  Cpu,
  Delete,
  Document,
  Download,
  EditPen,
  FolderOpened,
  MagicStick,
  Microphone,
  Notebook,
  Paperclip,
  Plus,
  Printer,
  RefreshLeft,
  Search,
  Top,
  View,
} from '@element-plus/icons-vue';
import { marked } from 'marked';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  tauriApi,
  isStreamCancelled,
  type ChatAttachmentInput,
  type ResumeSummary,
  type SimpleChatTurn,
} from '../api/tauri';
import { renderResumeHtml, resumeToPlainText, type ResumeContent } from '../utils/resumeTemplates';
import {
  createChatSession,
  deleteChatSession,
  loadChatSessions,
  renameChatSession,
  upsertSessionMessages,
  type ChatSessionRecord,
} from '../utils/resumeChatHistory';
import {
  loadProjects,
  markProjectLinkedResume,
  mergeProjectIntoResumeContent,
  type ProjectRecord,
} from '../utils/projectStore';
import CollapsibleAiMessage from '../components/CollapsibleAiMessage.vue';
import ModelSwitcher from '../components/ModelSwitcher.vue';
import ToolActivityTimeline from '../components/ToolActivityTimeline.vue';

const emit = defineEmits<{
  (e: 'launch-interview', payload: { candidateName: string; resumeText: string }): void;
}>();

type ResumeProjectItem = ResumeContent['projectExperiences'][number];

interface CoPilotMessage {
  role: 'user' | 'assistant';
  content: string;
  attachments?: string[];
  projectDirs?: string[];
  activities?: string[];
  updatedResumeJson?: string | null;
  applied?: boolean;
  autoApplied?: boolean;
  cancelled?: boolean;
}

// 左侧简历表单默认采用「类预览」排版展示，点击对应区块才进入手动编辑，避免长文本在输入框中被遮挡
const editingSection = ref<string | null>(null);

function isSectionEditing(key: string): boolean {
  return editingSection.value === 'all' || editingSection.value === key;
}

function openEditSection(key: string) {
  if (editingSection.value === 'all') return;
  editingSection.value = key;
}

function closeEditSection() {
  if (editingSection.value !== 'all') {
    editingSection.value = null;
  }
}

const colorPresets = ['#2563eb', '#0284c7', '#1d4ed8', '#0f766e', '#0891b2', '#1e293b'];
const templateOptions = [
  { code: 'modern-minimal', label: '现代极简' },
  { code: 'executive-two-col', label: '高管双栏' },
  { code: 'tech-dev', label: '技术极客' },
  { code: 'classic-clean', label: '经典名校' },
];
const supportedFileExts = ['txt', 'md', 'markdown', 'html', 'htm', 'docx', 'pdf'];

function emptyResumeContent(): ResumeContent {
  return {
    basicInfo: { name: '', title: '', yearsOfExp: '', location: '', phone: '', email: '', website: '' },
    summary: '',
    skillGroups: [],
    workExperiences: [],
    projectExperiences: [],
    educations: [],
    certifications: [],
  };
}

function normalizeResumeContent(raw: Partial<ResumeContent> | null | undefined): ResumeContent {
  const base = emptyResumeContent();
  if (!raw) return base;
  return {
    basicInfo: {
      name: raw.basicInfo?.name || '',
      title: raw.basicInfo?.title || '',
      yearsOfExp: raw.basicInfo?.yearsOfExp || '',
      location: raw.basicInfo?.location || '',
      phone: raw.basicInfo?.phone || '',
      email: raw.basicInfo?.email || '',
      website: raw.basicInfo?.website || '',
    },
    summary: raw.summary || '',
    skillGroups: Array.isArray(raw.skillGroups)
      ? raw.skillGroups.map((g) => ({
          category: g?.category || '',
          items: Array.isArray(g?.items) ? g.items.filter(Boolean) : [],
        }))
      : [],
    workExperiences: Array.isArray(raw.workExperiences)
      ? raw.workExperiences.map((w) => ({
          company: w?.company || '',
          role: w?.role || '',
          period: w?.period || '',
          highlights: Array.isArray(w?.highlights) && w.highlights.length ? w.highlights : [''],
        }))
      : [],
    projectExperiences: Array.isArray(raw.projectExperiences)
      ? raw.projectExperiences.map((p) => ({
          name: p?.name || '',
          role: p?.role || '',
          period: p?.period || '',
          techStack: p?.techStack || '',
          projectDir: p?.projectDir || '',
          description: p?.description || '',
          highlights: Array.isArray(p?.highlights) && p.highlights.length ? p.highlights : [''],
        }))
      : [],
    educations: Array.isArray(raw.educations)
      ? raw.educations.map((e) => ({
          school: e?.school || '',
          major: e?.major || '',
          degree: e?.degree || '',
          period: e?.period || '',
          honors: e?.honors || '',
        }))
      : [],
    certifications: Array.isArray(raw.certifications) ? raw.certifications : [],
  };
}

function parseResumeJsonSafe(rawJson: string | undefined): ResumeContent {
  if (!rawJson) return emptyResumeContent();
  try {
    return normalizeResumeContent(JSON.parse(rawJson) as Partial<ResumeContent>);
  } catch {
    return emptyResumeContent();
  }
}

// 视图层级：list（简历卡片列表） / detail（简历详情双栏）
const viewMode = ref<'list' | 'detail'>('list');
const resumes = ref<ResumeSummary[]>([]);
const listSearch = ref('');
const activeResumeId = ref<number | null>(null);
const activeTab = ref<'form' | 'versions'>('form');

const filteredResumes = computed(() => {
  const kw = listSearch.value.trim().toLowerCase();
  if (!kw) return resumes.value;
  return resumes.value.filter(
    (r) =>
      r.title.toLowerCase().includes(kw) ||
      r.targetRole.toLowerCase().includes(kw) ||
      (r.versions[0]?.contentJson || '').toLowerCase().includes(kw),
  );
});

const doc = ref({
  title: '',
  targetRole: '',
  targetJd: '',
  templateCode: 'modern-minimal',
  themeColor: '#2563eb',
  currentVersionId: null as number | null,
  currentVersionNo: 1,
});
const content = ref<ResumeContent>(emptyResumeContent());
const activeVersions = computed(() => resumes.value.find((r) => r.id === activeResumeId.value)?.versions || []);

// 新建简历极简弹窗
const createDialogVisible = ref(false);
const creatingResume = ref(false);
const createForm = ref({
  title: '',
  targetRole: '',
  uploadedFileName: '',
  uploadedFilePath: '',
  uploadedFileText: '',
});
const parsingUploadInCreate = ref(false);

// 预览弹窗（支持从列表卡片或详情页左侧打开）
const previewModalVisible = ref(false);
const previewTargetResumeId = ref<number | null>(null);
const previewScale = ref(0.84);
const modalPreviewContent = ref<ResumeContent>(emptyResumeContent());
const modalTemplateCode = ref('modern-minimal');
const modalThemeColor = ref('#2563eb');
const modalTitle = ref('简历预览');
const previewFrameRef = ref<HTMLIFrameElement | null>(null);
const hiddenPrintFrameRef = ref<HTMLIFrameElement | null>(null);
const hiddenPrintHtml = ref('');

const modalPreviewHtml = computed(() =>
  renderResumeHtml(modalPreviewContent.value, modalTemplateCode.value, modalThemeColor.value),
);

// 右侧 AI 助手状态与历史对话抽屉
const initialAssistantGreeting: CoPilotMessage = {
  role: 'assistant',
  content:
    '你好！我是你的 **AI 简历助手**。我可以直接：\n- **扫描指定项目生成简历**：在左侧项目经历中关联本机目录，点击「生成简历」，我会自动读取源码并提炼 STAR 亮点；\n- **润色与匹配岗位**：告诉我你的目标岗位或需求，我按 STAR 法则润色并一键同步到左侧表单；\n- **解析上传文件**：上传旧简历、JD 或参考文档，快速整理填充。',
};
const chatHistoryDrawerVisible = ref(false);
const chatSessions = ref<ChatSessionRecord[]>([]);
const activeChatSessionId = ref('');
const chatMessages = ref<CoPilotMessage[]>([{ ...initialAssistantGreeting }]);

// 从项目库导入弹窗
const projectImportDialogVisible = ref(false);
const availableProjects = ref<ProjectRecord[]>([]);

function chatNamespaceForResume(resumeId: number): string {
  return `resume:${resumeId}`;
}

function formatHistoryTime(iso: string): string {
  if (!iso) return '';
  return iso.replace('T', ' ').slice(0, 16);
}

function loadResumeChatHistory(resumeId: number) {
  const state = loadChatSessions(chatNamespaceForResume(resumeId), initialAssistantGreeting);
  chatSessions.value = state.sessions;
  activeChatSessionId.value = state.activeSessionId;
  const current = state.sessions.find((s) => s.id === state.activeSessionId) || state.sessions[0];
  chatMessages.value = current ? current.messages.map((m) => ({ ...m })) : [{ ...initialAssistantGreeting }];
}

function persistCurrentResumeChat() {
  if (!activeResumeId.value || !activeChatSessionId.value) return;
  const state = upsertSessionMessages(
    chatNamespaceForResume(activeResumeId.value),
    activeChatSessionId.value,
    chatMessages.value,
    initialAssistantGreeting,
  );
  chatSessions.value = state.sessions;
  activeChatSessionId.value = state.activeSessionId;
}

function handleCreateChatSession() {
  if (!activeResumeId.value) return;
  if (chatSending.value) {
    ElMessage.warning('AI 助手正在生成中，请先停止当前任务再新建对话');
    return;
  }
  const state = createChatSession(chatNamespaceForResume(activeResumeId.value), initialAssistantGreeting);
  chatSessions.value = state.sessions;
  activeChatSessionId.value = state.activeSessionId;
  chatMessages.value = [{ ...initialAssistantGreeting }];
  chatHistoryDrawerVisible.value = false;
  scrollChatToBottom();
}

function handleSwitchChatSession(session: ChatSessionRecord) {
  if (chatSending.value) {
    ElMessage.warning('AI 助手正在生成中，请先停止当前任务再切换对话');
    return;
  }
  activeChatSessionId.value = session.id;
  chatMessages.value = session.messages.map((m) => ({ ...m }));
  chatHistoryDrawerVisible.value = false;
  scrollChatToBottom();
}

async function handleRenameChatSession(session: ChatSessionRecord) {
  if (!activeResumeId.value) return;
  try {
    const { value } = await ElMessageBox.prompt('请输入新的对话标题', '重命名对话', {
      inputValue: session.title,
      confirmButtonText: '保存',
      cancelButtonText: '取消',
    });
    const state = renameChatSession(
      chatNamespaceForResume(activeResumeId.value),
      session.id,
      value,
      initialAssistantGreeting,
    );
    chatSessions.value = state.sessions;
  } catch {
    // cancelled
  }
}

async function handleDeleteChatSession(session: ChatSessionRecord) {
  if (!activeResumeId.value) return;
  if (chatSending.value && session.id === activeChatSessionId.value) {
    ElMessage.warning('当前对话正在生成中，请先停止后再删除');
    return;
  }
  try {
    await ElMessageBox.confirm(`确认删除历史对话「${session.title}」吗？`, '删除历史对话', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    const state = deleteChatSession(
      chatNamespaceForResume(activeResumeId.value),
      session.id,
      initialAssistantGreeting,
    );
    chatSessions.value = state.sessions;
    activeChatSessionId.value = state.activeSessionId;
    const current = state.sessions.find((s) => s.id === state.activeSessionId) || state.sessions[0];
    chatMessages.value = current ? current.messages.map((m) => ({ ...m })) : [{ ...initialAssistantGreeting }];
  } catch {
    // cancelled
  }
}

function openProjectImportDialog() {
  availableProjects.value = loadProjects();
  projectImportDialogVisible.value = true;
}

function importProjectToCurrentResume(project: ProjectRecord) {
  content.value = mergeProjectIntoResumeContent(content.value, project);
  if (activeResumeId.value) {
    markProjectLinkedResume(project.id, activeResumeId.value);
  }
  projectImportDialogVisible.value = false;
  ElMessage.success(`已从项目库导入「${project.name}」到当前简历`);
}
const chatInput = ref('');
const chatSending = ref(false);
const chatStreaming = ref('');
const chatActivities = ref<string[]>([]);
const chatAttachments = ref<ChatAttachmentInput[]>([]);
const chatCustomDirs = ref<string[]>([]);
const chatScrollRef = ref<HTMLElement | null>(null);
const chatTextareaRef = ref<HTMLTextAreaElement | null>(null);
const lastAppliedBackup = ref<ResumeContent | null>(null);

const canSendChat = computed(
  () => !chatSending.value && (chatInput.value.trim().length > 0 || chatAttachments.value.length > 0),
);

const formBoundDirs = computed(() => {
  const seen = new Set<string>();
  const dirs: string[] = [];
  for (const p of content.value.projectExperiences) {
    const d = (p.projectDir || '').trim();
    if (d && !seen.has(d)) {
      seen.add(d);
      dirs.push(d);
    }
  }
  return dirs;
});

const effectiveAssistantDirs = computed(() => {
  const seen = new Set<string>();
  const all: string[] = [];
  for (const d of [...formBoundDirs.value, ...chatCustomDirs.value]) {
    const clean = d.trim();
    if (clean && !seen.has(clean)) {
      seen.add(clean);
      all.push(clean);
    }
  }
  return all;
});

const streamingView = computed(() => {
  const raw = chatStreaming.value;
  if (!raw) return { text: '', generatingJson: false };
  const jsonIdx = raw.indexOf('```resume_json');
  if (jsonIdx !== -1) {
    return { text: raw.slice(0, jsonIdx).trim(), generatingJson: true };
  }
  return { text: raw, generatingJson: false };
});

// 自动保存（1.5s 防抖静默保存）
const autoSaveState = ref<'idle' | 'dirty' | 'saving' | 'saved' | 'error'>('idle');
const lastSavedTime = ref('');
let isHydratingResume = false;
let autoSaveTimer: number | null = null;

let unlistenResumeChat: UnlistenFn | null = null;
let unlistenResumeChatActivity: UnlistenFn | null = null;

function renderMd(md: string): string {
  return marked.parse(md || '', { async: false }) as string;
}

function templateLabel(code: string): string {
  return templateOptions.find((t) => t.code === code)?.label || '现代极简';
}

function basenameOfPath(p: string): string {
  const normalized = p.replace(/\\/g, '/').replace(/\/+$/, '');
  const idx = normalized.lastIndexOf('/');
  return idx >= 0 ? normalized.slice(idx + 1) : normalized;
}

function nowTimeLabel(): string {
  const d = new Date();
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}:${String(d.getSeconds()).padStart(2, '0')}`;
}

function scrollChatToBottom() {
  nextTick(() => {
    if (chatScrollRef.value) {
      chatScrollRef.value.scrollTop = chatScrollRef.value.scrollHeight;
    }
  });
}

function renderCardPreviewHtml(r: ResumeSummary): string {
  const parsed = parseResumeJsonSafe(r.versions[0]?.contentJson);
  return renderResumeHtml(parsed, r.templateCode, r.themeColor);
}

async function refreshList(selectId?: number) {
  resumes.value = await tauriApi.listResumes();
  if (selectId) {
    const found = resumes.value.find((r) => r.id === selectId);
    if (found) hydrateDetail(found);
  } else if (activeResumeId.value) {
    const found = resumes.value.find((r) => r.id === activeResumeId.value);
    if (found) {
      hydrateDetail(found);
    } else {
      activeResumeId.value = null;
      viewMode.value = 'list';
    }
  }
}

function hydrateDetail(r: ResumeSummary, resetChat = false) {
  isHydratingResume = true;
  if (autoSaveTimer) {
    window.clearTimeout(autoSaveTimer);
    autoSaveTimer = null;
  }
  activeResumeId.value = r.id;
  doc.value = {
    title: r.title,
    targetRole: r.targetRole,
    targetJd: r.targetJd,
    templateCode: r.templateCode,
    themeColor: r.themeColor,
    currentVersionId: r.currentVersionId,
    currentVersionNo: r.currentVersionNo,
  };
  content.value = parseResumeJsonSafe(r.versions[0]?.contentJson);
  editingSection.value = null;
  autoSaveState.value = 'idle';
  if (resetChat) {
    loadResumeChatHistory(r.id);
    chatInput.value = '';
    chatAttachments.value = [];
    chatCustomDirs.value = [];
    chatStreaming.value = '';
    chatActivities.value = [];
    lastAppliedBackup.value = null;
    void nextTick(() => {
      autoResizeChatInput();
      scrollChatToBottom();
    });
  }
  nextTick(() => {
    isHydratingResume = false;
  });
}

function openResumeDetail(r: ResumeSummary) {
  const switched = activeResumeId.value !== r.id;
  hydrateDetail(r, switched);
  activeTab.value = 'form';
  viewMode.value = 'detail';
}

async function backToResumeList() {
  if (autoSaveTimer) {
    window.clearTimeout(autoSaveTimer);
    autoSaveTimer = null;
    await performSilentAutoSave();
  } else if (autoSaveState.value === 'dirty') {
    await performSilentAutoSave();
  }
  await refreshList();
  viewMode.value = 'list';
}

async function performSilentAutoSave() {
  if (!activeResumeId.value || isHydratingResume) return;
  autoSaveState.value = 'saving';
  try {
    const serialized = JSON.stringify(content.value);
    await tauriApi.saveResumeVersion({
      resumeId: activeResumeId.value,
      title: doc.value.title,
      targetRole: doc.value.targetRole,
      targetJd: doc.value.targetJd,
      templateCode: doc.value.templateCode,
      themeColor: doc.value.themeColor,
      versionTag: '',
      changeSummary: '',
      sourceType: 'MANUAL_SAVE',
      contentJson: serialized,
      createNewVersion: false,
    });
    const idx = resumes.value.findIndex((x) => x.id === activeResumeId.value);
    if (idx !== -1) {
      const target = resumes.value[idx];
      target.title = doc.value.title;
      target.targetRole = doc.value.targetRole;
      target.targetJd = doc.value.targetJd;
      target.templateCode = doc.value.templateCode;
      target.themeColor = doc.value.themeColor;
      if (target.versions[0]) {
        target.versions[0].contentJson = serialized;
      }
    }
    autoSaveState.value = 'saved';
    lastSavedTime.value = nowTimeLabel();
  } catch {
    autoSaveState.value = 'error';
  }
}

watch(
  [doc, content],
  () => {
    if (isHydratingResume || !activeResumeId.value || viewMode.value !== 'detail') return;
    autoSaveState.value = 'dirty';
    if (autoSaveTimer) window.clearTimeout(autoSaveTimer);
    autoSaveTimer = window.setTimeout(() => {
      void performSilentAutoSave();
    }, 1500);
  },
  { deep: true },
);

// 新建简历极简弹窗逻辑
function openCreateDialog() {
  createForm.value = {
    title: '',
    targetRole: target.value.role,
    uploadedFileName: '',
    uploadedFilePath: '',
    uploadedFileText: '',
  };
  createDialogVisible.value = true;
}

async function pickResumeFileForCreate() {
  const files = await tauriApi.pickFiles(false, supportedFileExts);
  if (!files.length) return;
  const path = files[0];
  parsingUploadInCreate.value = true;
  try {
    const text = await tauriApi.extractResumeAttachmentText(path);
    const fname = basenameOfPath(path);
    createForm.value.uploadedFilePath = path;
    createForm.value.uploadedFileName = fname;
    createForm.value.uploadedFileText = text;
    if (!createForm.value.title.trim()) {
      createForm.value.title = fname.replace(/\.[^.]+$/, '');
    }
    ElMessage.success(`已读取文件「${fname}」（${text.length} 字符）`);
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    parsingUploadInCreate.value = false;
  }
}

function clearCreateUploadedFile() {
  createForm.value.uploadedFileName = '';
  createForm.value.uploadedFilePath = '';
  createForm.value.uploadedFileText = '';
}

async function confirmCreateResume() {
  creatingResume.value = true;
  try {
    const title = createForm.value.title.trim() || '我的专业简历';
    const targetRole = createForm.value.targetRole.trim() || '高级软件开发工程师';
    const hasUploaded = Boolean(createForm.value.uploadedFileText.trim());
    const uploadedName = createForm.value.uploadedFileName;
    const uploadedText = createForm.value.uploadedFileText;

    const id = await tauriApi.createResume(
      title,
      targetRole,
      undefined,
      hasUploaded ? 'UPLOAD_IMPORT' : 'TEMPLATE_INIT',
    );

    createDialogVisible.value = false;
    await refreshList();
    const created = resumes.value.find((r) => r.id === id);
    if (created) {
      hydrateDetail(created, true);
      activeTab.value = 'form';
      viewMode.value = 'detail';
    }

    if (hasUploaded) {
      ElMessage.info(`已创建简历，正在交由右侧 AI 助手解析「${uploadedName}」并填充表单...`);
      await sendResumeChat({
        presetMessage: `我刚新建了简历并上传了我的已有简历文件「${uploadedName}」，请完整解析这份文件的所有信息（姓名、求职头衔、工作年限、城市、联系方式、个人简介、技能分组、工作经历、项目经历、教育背景、证书等），整理并输出完整标准的 \`\`\`resume_json 以生成左侧可编辑表单。`,
        extraAttachments: [{ name: uploadedName, content: uploadedText }],
        autoApplyResult: true,
      });
    } else {
      ElMessage.success('已按默认简历模板创建，可在左侧直接增删改查');
    }
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    creatingResume.value = false;
  }
}

async function saveDraft(createNewVersion = false) {
  if (!activeResumeId.value) return;
  let versionTag = '';
  let changeSummary = '';
  if (createNewVersion) {
    try {
      const { value } = await ElMessageBox.prompt('请输入新版本标签（将保留历史版本快照）：', '存为新版本', {
        inputValue: `v${doc.value.currentVersionNo + 1} 修订版`,
        confirmButtonText: '保存新版本',
        cancelButtonText: '取消',
      });
      versionTag = value;
      changeSummary = '手动保存版本快照';
    } catch {
      return;
    }
  }

  if (autoSaveTimer) {
    window.clearTimeout(autoSaveTimer);
    autoSaveTimer = null;
  }
  await tauriApi.saveResumeVersion({
    resumeId: activeResumeId.value,
    title: doc.value.title,
    targetRole: doc.value.targetRole,
    targetJd: doc.value.targetJd,
    templateCode: doc.value.templateCode,
    themeColor: doc.value.themeColor,
    versionTag,
    changeSummary,
    sourceType: 'MANUAL_SAVE',
    contentJson: JSON.stringify(content.value),
    createNewVersion,
  });
  await refreshList(activeResumeId.value);
  autoSaveState.value = 'saved';
  lastSavedTime.value = nowTimeLabel();
  ElMessage.success(createNewVersion ? '已生成全新不可变版本快照' : '草稿已保存');
}

async function rollbackVersion(versionId: number, versionNo: number) {
  if (!activeResumeId.value) return;
  try {
    await ElMessageBox.confirm(`确认基于 v${versionNo} 生成一个新的回滚版本吗？历史版本仍完整保留。`, '版本回滚', {
      confirmButtonText: '确认回滚',
      cancelButtonText: '取消',
    });
    await tauriApi.rollbackResumeVersion(activeResumeId.value, versionId);
    await refreshList(activeResumeId.value);
    ElMessage.success(`已回滚并生成基于 v${versionNo} 的新版本`);
  } catch {
    // cancelled
  }
}

async function removeResumeById(r: ResumeSummary) {
  try {
    await ElMessageBox.confirm(`确认删除简历「${r.title}」及全部历史版本吗？删除后无法恢复。`, '删除简历', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteResume(r.id);
    if (activeResumeId.value === r.id) {
      activeResumeId.value = null;
      viewMode.value = 'list';
    }
    await refreshList();
    ElMessage.success('已删除简历');
  } catch {
    // cancelled
  }
}

// 预览弹窗（支持详情页按钮 & 外部卡片按钮）
function openPreviewFromDetail() {
  previewTargetResumeId.value = activeResumeId.value;
  modalTitle.value = doc.value.title || '简历预览';
  modalTemplateCode.value = doc.value.templateCode;
  modalThemeColor.value = doc.value.themeColor;
  modalPreviewContent.value = JSON.parse(JSON.stringify(content.value)) as ResumeContent;
  previewModalVisible.value = true;
}

function openPreviewForCard(r: ResumeSummary) {
  previewTargetResumeId.value = r.id;
  modalTitle.value = r.title;
  modalTemplateCode.value = r.templateCode;
  modalThemeColor.value = r.themeColor;
  modalPreviewContent.value = parseResumeJsonSafe(r.versions[0]?.contentJson);
  previewModalVisible.value = true;
}

function applyModalStyleChange() {
  if (viewMode.value === 'detail' && previewTargetResumeId.value === activeResumeId.value) {
    doc.value.templateCode = modalTemplateCode.value;
    doc.value.themeColor = modalThemeColor.value;
  } else if (previewTargetResumeId.value) {
    const target = resumes.value.find((r) => r.id === previewTargetResumeId.value);
    if (target) {
      target.templateCode = modalTemplateCode.value;
      target.themeColor = modalThemeColor.value;
      void tauriApi.saveResumeVersion({
        resumeId: target.id,
        title: target.title,
        targetRole: target.targetRole,
        targetJd: target.targetJd,
        templateCode: modalTemplateCode.value,
        themeColor: modalThemeColor.value,
        versionTag: '',
        changeSummary: '',
        sourceType: 'MANUAL_SAVE',
        contentJson: target.versions[0]?.contentJson || JSON.stringify(modalPreviewContent.value),
        createNewVersion: false,
      });
    }
  }
}

// 导出能力（支持详情页与外部列表卡片直接导出）
async function exportResumeFormat(
  format: 'pdf' | 'html' | 'md',
  source?: { title: string; contentData: ResumeContent; templateCode: string; themeColor: string },
) {
  const title = source?.title || doc.value.title || 'resume';
  const data = source?.contentData || content.value;
  const tpl = source?.templateCode || doc.value.templateCode;
  const color = source?.themeColor || doc.value.themeColor;

  if (format === 'html') {
    const path = await tauriApi.pickSavePath(`${title}.html`, 'html');
    if (!path) return;
    await tauriApi.saveTextFile(path, renderResumeHtml(data, tpl, color));
    ElMessage.success('已导出 HTML 简历');
  } else if (format === 'md') {
    const path = await tauriApi.pickSavePath(`${title}.md`, 'md');
    if (!path) return;
    await tauriApi.saveTextFile(path, resumeToPlainText(data));
    ElMessage.success('已导出 Markdown 简历');
  } else {
    if (previewModalVisible.value && previewFrameRef.value?.contentWindow) {
      previewFrameRef.value.contentWindow.print();
      return;
    }
    hiddenPrintHtml.value = renderResumeHtml(data, tpl, color);
    await nextTick();
    window.setTimeout(() => {
      hiddenPrintFrameRef.value?.contentWindow?.print();
    }, 180);
  }
}

function handleCardExportCommand(cmd: string, r: ResumeSummary) {
  const data = parseResumeJsonSafe(r.versions[0]?.contentJson);
  void exportResumeFormat(cmd as 'pdf' | 'html' | 'md', {
    title: r.title,
    contentData: data,
    templateCode: r.templateCode,
    themeColor: r.themeColor,
  });
}

const highlightProject = ref<ResumeProjectItem>();
const challenge = ref('');
const action = ref('');
const result = ref('');
const highlight = computed(() => `针对${challenge.value.trim()}，${action.value.trim()}，${result.value.trim()}。`);

function writeHighlight() {
  const project = highlightProject.value;
  if (!project) return;
  const empty = project.highlights.findIndex(line => !line.trim());
  project.highlights[empty < 0 ? project.highlights.length : empty] = highlight.value;
  highlightProject.value = undefined;
}

function launchInterviewFor(r?: ResumeSummary) {
  const data = r ? parseResumeJsonSafe(r.versions[0]?.contentJson) : content.value;
  emit('launch-interview', {
    candidateName: data.basicInfo?.name || '候选人',
    resumeText: resumeToPlainText(data),
  });
}

// 表单内单条项目仅负责关联/解绑本机目录；扫描统一交由右侧 AI 助手对话流完成
async function bindProjectDirectory(idx: number) {
  const selected = await tauriApi.pickDirectory();
  if (!selected) return;
  const item = content.value.projectExperiences[idx];
  if (!item) return;
  item.projectDir = selected;
  if (!item.name.trim()) {
    item.name = basenameOfPath(selected);
  }
  ElMessage.success(`已关联目录「${basenameOfPath(selected)}」，点击「生成简历」即可由右侧 AI 助手扫描生成`);
}

function unbindProjectDirectory(idx: number) {
  const item = content.value.projectExperiences[idx];
  if (!item) return;
  item.projectDir = '';
}

async function generateResumeWithAssistant() {
  if (!activeResumeId.value) return;
  if (chatSending.value) {
    ElMessage.warning('右侧 AI 助手正在生成中，请稍候或先停止当前任务');
    return;
  }
  const boundProjects = content.value.projectExperiences
    .map((p, idx) => ({ idx, name: p.name.trim(), dir: (p.projectDir || '').trim() }))
    .filter((p) => p.dir.length > 0);
  const targetRole = doc.value.targetRole.trim() || '高级软件开发工程师';

  if (boundProjects.length > 0) {
    const dirLines = boundProjects
      .map((p, i) => `${i + 1}. ${p.name || basenameOfPath(p.dir)}：${p.dir}`)
      .join('\n');
    const targetDirs = Array.from(new Set(boundProjects.map((p) => p.dir)));
    const presetMessage = `请主动扫描我表单中关联的以下本地项目目录，结合目标岗位「${targetRole}」${doc.value.targetJd.trim() ? '与目标 JD' : ''}，从真实源码中提炼架构设计、核心技术栈与 STAR 工程亮点，生成/完善我的完整简历（保留我已手写的基本信息与工作经历，严禁编造虚构技术），并在回复末尾输出完整 \`\`\`resume_json：\n${dirLines}`;
    await sendResumeChat({
      presetMessage,
      overrideProjectDirs: targetDirs,
    });
  } else {
    const presetMessage = `请结合我当前左侧表单中的已有信息与目标岗位「${targetRole}」${doc.value.targetJd.trim() ? '及目标 JD' : ''}，帮我生成并润色一份结构完整、亮点突出的简历（严禁编造虚构经历），并在回复末尾输出完整 \`\`\`resume_json。`;
    await sendResumeChat({ presetMessage });
  }
}

async function generateSingleProjectWithAssistant(idx: number) {
  if (!activeResumeId.value) return;
  if (chatSending.value) {
    ElMessage.warning('右侧 AI 助手正在生成中，请稍候或先停止当前任务');
    return;
  }
  const item = content.value.projectExperiences[idx];
  const dir = (item?.projectDir || '').trim();
  if (!item || !dir) {
    ElMessage.warning('请先为该项目关联本机目录');
    return;
  }
  const projectLabel = item.name.trim() || basenameOfPath(dir);
  const targetRole = doc.value.targetRole.trim() || '高级软件开发工程师';
  const presetMessage = `请仅扫描指定目录「${dir}」（项目：${projectLabel}），结合目标岗位「${targetRole}」提炼真实技术栈、项目背景与 STAR 工程亮点，更新左侧表单中对应的这条项目经历（其余基本信息、工作经历和其他项目保持原样不改动，严禁编造虚构技术），并在回复末尾输出完整 \`\`\`resume_json。`;
  await sendResumeChat({
    presetMessage,
    overrideProjectDirs: [dir],
  });
}

// 右侧 AI 助手：上传文件 / 提供目录 / 分析 / 改写 / 对话
async function pickFilesForChat() {
  const files = await tauriApi.pickFiles(true, supportedFileExts);
  if (!files.length) return;
  for (const path of files) {
    const fname = basenameOfPath(path);
    try {
      const text = await tauriApi.extractResumeAttachmentText(path);
      const existsIdx = chatAttachments.value.findIndex((a) => a.name === fname);
      if (existsIdx >= 0) {
        chatAttachments.value[existsIdx].content = text;
      } else {
        chatAttachments.value.push({ name: fname, content: text });
      }
      ElMessage.success(`已添加附件「${fname}」`);
    } catch (e: unknown) {
      ElMessage.error(`${fname}: ${String(e)}`);
    }
  }
}

async function pickDirectoryForChat() {
  const dir = await tauriApi.pickDirectory();
  if (!dir) return;
  if (!chatCustomDirs.value.includes(dir)) {
    chatCustomDirs.value.push(dir);
  }
  ElMessage.success(`已为 AI 助手挂载目录「${basenameOfPath(dir)}」`);
}

function removeChatAttachment(idx: number) {
  chatAttachments.value.splice(idx, 1);
}

function removeChatCustomDir(idx: number) {
  chatCustomDirs.value.splice(idx, 1);
}

async function stopResumeChat() {
  await tauriApi.cancelAiStream('resume-chat');
}

async function retryLastResumeChat() {
  if (chatSending.value) return;
  const lastUser = [...chatMessages.value].reverse().find((m) => m.role === 'user');
  if (!lastUser) return;
  const lastMsg = chatMessages.value[chatMessages.value.length - 1];
  if (lastMsg && lastMsg.role === 'assistant') {
    chatMessages.value.pop();
  }
  const lastUserIdx = chatMessages.value.map((m) => m.role).lastIndexOf('user');
  if (lastUserIdx !== -1 && lastUserIdx === chatMessages.value.length - 1) {
    chatMessages.value.pop();
  }
  await sendResumeChat({ presetMessage: lastUser.content });
}

async function sendResumeChat(options?: {
  presetMessage?: string;
  extraAttachments?: ChatAttachmentInput[];
  autoApplyResult?: boolean;
  overrideProjectDirs?: string[];
}) {
  if (!activeResumeId.value || chatSending.value) return;
  const msg = (options?.presetMessage ?? chatInput.value).trim();
  const pendingAtts = [...chatAttachments.value, ...(options?.extraAttachments || [])];
  if (!msg && pendingAtts.length === 0) return;

  const finalMsg = msg || '请结合我上传的参考文件分析并完善我的简历。';
  const dirsSnapshot = options?.overrideProjectDirs
    ? [...options.overrideProjectDirs]
    : [...effectiveAssistantDirs.value];
  const history: SimpleChatTurn[] = chatMessages.value.map((m) => ({
    role: m.role,
    content: m.content,
  }));

  chatMessages.value.push({
    role: 'user',
    content: finalMsg,
    attachments: pendingAtts.map((a) => a.name),
    projectDirs: dirsSnapshot.length ? dirsSnapshot : undefined,
  });
  persistCurrentResumeChat();

  if (!options?.presetMessage) {
    chatInput.value = '';
    void nextTick(() => autoResizeChatInput());
  }
  chatAttachments.value = [];
  chatSending.value = true;
  chatStreaming.value = '';
  chatActivities.value = [];
  scrollChatToBottom();

  try {
    const res = await tauriApi.resumeChatRefine({
      resumeJson: JSON.stringify(content.value),
      targetRole: doc.value.targetRole || '高级软件开发工程师',
      history,
      userMessage: finalMsg,
      projectPaths: dirsSnapshot,
      attachments: pendingAtts.length ? pendingAtts : null,
    });

    const msgObj: CoPilotMessage = {
      role: 'assistant',
      content: res.reply,
      activities: chatActivities.value.length ? [...chatActivities.value] : undefined,
      updatedResumeJson: res.updatedResumeJson,
      applied: false,
      autoApplied: false,
    };
    chatMessages.value.push(msgObj);

    if (options?.autoApplyResult && res.updatedResumeJson) {
      applyChatResumeUpdate(msgObj, true);
    }
    persistCurrentResumeChat();
    scrollChatToBottom();
  } catch (e: unknown) {
    if (isStreamCancelled(e)) {
      const partial = streamingView.value.text || '（已手动停止生成）';
      chatMessages.value.push({
        role: 'assistant',
        content: partial,
        activities: chatActivities.value.length ? [...chatActivities.value] : undefined,
        cancelled: true,
      });
      persistCurrentResumeChat();
      scrollChatToBottom();
    } else {
      ElMessage.error(String(e));
    }
  } finally {
    chatSending.value = false;
    chatStreaming.value = '';
  }
}

function applyChatResumeUpdate(msg: CoPilotMessage, isAuto = false) {
  if (!msg.updatedResumeJson) return;
  try {
    const parsed = JSON.parse(msg.updatedResumeJson) as Partial<ResumeContent>;
    const normalized = normalizeResumeContent(parsed);
    // 如果新生成的项目列表没保留原有的 projectDir，尽量按索引/项目名回填已有绑定目录
    normalized.projectExperiences = normalized.projectExperiences.map((np, i) => {
      if (np.projectDir) return np;
      const byName = content.value.projectExperiences.find(
        (op) => op.name && op.name.trim() === np.name.trim() && op.projectDir,
      );
      const byIdx = content.value.projectExperiences[i];
      return {
        ...np,
        projectDir: byName?.projectDir || (!isAuto ? byIdx?.projectDir || '' : ''),
      };
    });
    if (!isAuto) {
      lastAppliedBackup.value = JSON.parse(JSON.stringify(content.value)) as ResumeContent;
    }
    content.value = normalized;
    msg.applied = true;
    msg.autoApplied = isAuto;
    persistCurrentResumeChat();
    if (isAuto) {
      if (autoSaveTimer) {
        window.clearTimeout(autoSaveTimer);
        autoSaveTimer = null;
      }
      void nextTick().then(() => performSilentAutoSave());
    }
    ElMessage.success(isAuto ? 'AI 已解析上传简历并自动填充左侧表单' : '已将 AI 方案同步到左侧表单（支持一键撤销）');
  } catch (e: unknown) {
    ElMessage.error(`应用简历 JSON 失败：${String(e)}`);
  }
}

function undoLastAppliedResume() {
  if (!lastAppliedBackup.value) return;
  content.value = lastAppliedBackup.value;
  lastAppliedBackup.value = null;
  ElMessage.success('已撤销上次 AI 应用，恢复原有表单内容');
}

function autoResizeChatInput() {
  const el = chatTextareaRef.value;
  if (!el) return;
  el.style.height = 'auto';
  el.style.height = `${Math.min(Math.max(el.scrollHeight, 40), 160)}px`;
}

function handleChatKeydown(e: KeyboardEvent) {
  if (e.isComposing) return;
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    if (canSendChat.value) {
      void sendResumeChat();
    }
  }
}

onMounted(async () => {
  unlistenResumeChat = await tauriApi.onResumeChatStream((payload) => {
    if (chatSending.value) {
      chatStreaming.value += payload.delta;
      scrollChatToBottom();
    }
  });
  unlistenResumeChatActivity = await tauriApi.onResumeChatActivity((payload) => {
    if (chatSending.value) {
      chatActivities.value.push(payload.delta);
      if (chatActivities.value.length > 24) {
        chatActivities.value.shift();
      }
      scrollChatToBottom();
    }
  });

  await refreshList();
});

onBeforeUnmount(() => {
  unlistenResumeChat?.();
  unlistenResumeChatActivity?.();
  if (autoSaveTimer) window.clearTimeout(autoSaveTimer);
});
</script>

<template>
  <div class="h-full flex flex-col gap-3 min-h-0" :class="viewMode === 'list' ? 'p-6' : 'p-3'">
    <!-- ==================== 一级页面：简历中心卡片列表页 ==================== -->
    <template v-if="viewMode === 'list'">
      <div class="app-card px-5 py-4 flex flex-wrap items-center justify-between gap-3 shrink-0">
        <div>
          <h1 class="text-2xl font-bold text-slate-900">{{ t('简历中心', '个人档案') }}</h1>
          <p class="text-xs text-slate-500 mt-0.5">
            {{ t(`共 ${resumes.length} 份简历 · 选择一份简历继续编辑，或带入模拟面试`, `共 ${resumes.length} 份档案 · 选择一份继续编辑与整理`) }}
          </p>
        </div>

        <div class="flex items-center gap-2.5">
          <el-input
            v-model="listSearch"
            placeholder="搜索简历标题或岗位..."
            :prefix-icon="Search"
            clearable
            style="width: 220px"
          />
          <el-button type="primary" :icon="Plus" @click="openCreateDialog">新建简历</el-button>
        </div>
      </div>

      <div class="flex-1 min-h-0 overflow-y-auto pr-1">
        <div v-if="filteredResumes.length === 0" class="app-card p-12 text-center space-y-3">
          <div class="w-12 h-12 rounded-2xl bg-blue-50 text-blue-600 flex items-center justify-center mx-auto">
            <Document class="w-6 h-6" />
          </div>
          <div class="text-sm font-semibold text-slate-800">
            {{ resumes.length === 0 ? '还没有简历档案' : '没有匹配关键词的简历' }}
          </div>
          <p class="text-xs text-slate-500 max-w-md mx-auto">
            {{ resumes.length === 0 ? '点击右上角「新建简历」，可基于预设模板快速编辑，或直接上传旧简历交由 AI 解析生成结构化表单。' : '请尝试调整筛选关键词。' }}
          </p>
          <el-button v-if="resumes.length === 0" type="primary" :icon="Plus" @click="openCreateDialog">
            新建第一份简历
          </el-button>
        </div>

        <div v-else class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4 pb-2">
          <div
            v-for="r in filteredResumes"
            :key="r.id"
            class="app-card overflow-hidden flex flex-col hover:shadow-md hover:border-blue-300/80 transition group"
          >
            <!-- 简历卡片缩略视觉预览区 -->
            <div
              class="relative h-[200px] bg-slate-100/90 border-b border-slate-200/80 overflow-hidden cursor-pointer select-none"
              @click="openResumeDetail(r)"
            >
              <div class="absolute inset-0 flex justify-center pt-3">
                <div class="w-[270px] h-[382px] bg-white shadow-sm border border-slate-200/80 overflow-hidden rounded-t">
                  <iframe
                    :srcdoc="renderCardPreviewHtml(r)"
                    sandbox=""
                    tabindex="-1"
                    class="w-[794px] h-[1123px] pointer-events-none border-0"
                    style="transform: scale(0.34); transform-origin: top left"
                  />
                </div>
              </div>

              <!-- 悬浮蒙层快捷入口 -->
              <div
                class="absolute inset-0 bg-slate-900/0 group-hover:bg-slate-900/20 transition flex items-center justify-center gap-2 opacity-0 group-hover:opacity-100"
              >
                <el-button size="small" type="primary" :icon="EditPen" @click.stop="openResumeDetail(r)">
                  进入编辑
                </el-button>
                <el-button size="small" :icon="View" @click.stop="openPreviewForCard(r)">预览</el-button>
              </div>

              <!-- 右上角版本与模板角标 -->
              <div class="absolute top-2.5 right-2.5 flex items-center gap-1.5">
                <span class="px-2 py-0.5 rounded-full text-[10px] font-semibold bg-white/95 text-slate-700 border border-slate-200/80 shadow-sm">
                  {{ templateLabel(r.templateCode) }}
                </span>
                <span class="px-2 py-0.5 rounded-full text-[10px] font-bold bg-blue-600 text-white shadow-sm">
                  v{{ r.currentVersionNo }}
                </span>
              </div>
            </div>

            <!-- 卡片信息主体 -->
            <div class="p-4 flex-1 flex flex-col justify-between gap-3">
              <div class="cursor-pointer space-y-1" @click="openResumeDetail(r)">
                <div class="font-bold text-sm text-slate-900 truncate">{{ r.title }}</div>
                <div class="flex items-center justify-between gap-2 text-xs text-slate-500">
                  <span class="truncate text-blue-700 font-medium">{{ r.targetRole || '未设置目标岗位' }}</span>
                  <span class="text-[11px] font-mono text-slate-400 shrink-0">{{ r.updatedAt.slice(0, 16) }}</span>
                </div>
              </div>

              <!-- 列表外部导出与操作区 -->
              <div class="flex items-center justify-between gap-1.5 pt-2.5 border-t border-slate-100">
                <div class="flex items-center gap-1.5">
                  <el-button size="small" type="primary" plain :icon="EditPen" @click="openResumeDetail(r)">
                    详情编辑
                  </el-button>
                  <el-button size="small" :icon="View" @click="openPreviewForCard(r)">预览</el-button>
                </div>

                <div class="flex items-center gap-1">
                  <el-dropdown trigger="click" @command="(cmd: string) => handleCardExportCommand(cmd, r)">
                    <el-button size="small" :icon="Download">
                      导出<el-icon class="el-icon--right"><ArrowDown /></el-icon>
                    </el-button>
                    <template #dropdown>
                      <el-dropdown-menu>
                        <el-dropdown-item command="pdf">导出 PDF（打印）</el-dropdown-item>
                        <el-dropdown-item command="html">导出 HTML 网页</el-dropdown-item>
                        <el-dropdown-item command="md">导出 Markdown</el-dropdown-item>
                      </el-dropdown-menu>
                    </template>
                  </el-dropdown>
                  <el-button
                    size="small"
                    type="success"
                    plain
                    title="基于此简历发起 AI 模拟面试"
                    :icon="Microphone"
                    @click="launchInterviewFor(r)"
                  />
                  <el-button
                    size="small"
                    type="danger"
                    text
                    title="删除简历"
                    :icon="Delete"
                    @click="removeResumeById(r)"
                  />
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </template>

    <!-- ==================== 二级页面：简历详情双栏页 ==================== -->
    <template v-else>
      <!-- 详情页顶部栏 -->
      <div class="app-card px-4 py-2.5 flex flex-wrap items-center justify-between gap-2.5 shrink-0">
        <div class="flex items-center gap-2.5 min-w-0">
          <el-button size="small" :icon="ArrowLeft" @click="backToResumeList">返回简历列表</el-button>
          <div class="h-4 w-px bg-slate-200" />
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <span class="font-bold text-sm text-slate-900 truncate max-w-[260px]">{{ doc.title || '未命名简历' }}</span>
              <el-tag size="small" type="primary" effect="light">v{{ doc.currentVersionNo }}</el-tag>
              <span class="text-xs text-slate-500 truncate max-w-[200px]">{{ doc.targetRole }}</span>
            </div>
          </div>
        </div>

        <div class="flex items-center gap-2 flex-wrap">
          <span
            v-if="activeResumeId && autoSaveState !== 'idle'"
            class="text-[11px] px-2.5 py-1 rounded-full border"
            :class="
              autoSaveState === 'saving'
                ? 'bg-amber-50 text-amber-700 border-amber-200'
                : autoSaveState === 'dirty'
                  ? 'bg-slate-50 text-slate-600 border-slate-200'
                  : autoSaveState === 'error'
                    ? 'bg-rose-50 text-rose-700 border-rose-200'
                    : 'bg-emerald-50 text-emerald-700 border-emerald-200'
            "
          >
            {{
              autoSaveState === 'saving'
                ? '自动保存中...'
                : autoSaveState === 'dirty'
                  ? '待保存变更'
                  : autoSaveState === 'error'
                    ? '自动保存失败'
                    : `已自动保存 ${lastSavedTime}`
            }}
          </span>

          <el-button size="small" :icon="CollectionTag" @click="saveDraft(true)">存为新版本</el-button>
          <el-button size="small" type="success" plain :icon="Microphone" @click="launchInterviewFor()">
            {{ t('发起模拟面试', '发起技术复盘') }}
          </el-button>
        </div>
      </div>

      <!-- 双栏主体：左（简历表单 + 版本历史 + 预览按钮） | 右（常驻 AI 助手） -->
      <div class="grid grid-cols-1 lg:grid-cols-12 gap-4 flex-1 min-h-0 overflow-hidden">
        <!-- 左侧主区：仅保留 简历表单 & 版本历史 -->
        <div class="lg:col-span-7 app-card p-3.5 flex flex-col gap-3 min-h-0 overflow-hidden">
          <div class="flex items-center justify-between gap-2 pb-2 border-b border-slate-100 shrink-0">
            <div class="flex items-center gap-1.5 bg-slate-100/80 p-1 rounded-xl">
              <button
                type="button"
                class="px-3 py-1.5 rounded-lg text-xs font-semibold transition cursor-pointer flex items-center gap-1.5"
                :class="activeTab === 'form' ? 'bg-white text-blue-700 shadow-sm' : 'text-slate-600 hover:text-slate-900'"
                @click="activeTab = 'form'"
              >
                <EditPen class="w-3.5 h-3.5" />
                简历表单
              </button>
              <button
                type="button"
                class="px-3 py-1.5 rounded-lg text-xs font-semibold transition cursor-pointer flex items-center gap-1.5"
                :class="activeTab === 'versions' ? 'bg-white text-blue-700 shadow-sm' : 'text-slate-600 hover:text-slate-900'"
                @click="activeTab = 'versions'"
              >
                <Clock class="w-3.5 h-3.5" />
                版本历史 ({{ activeVersions.length }})
              </button>
            </div>

            <div class="flex items-center gap-1.5">
              <el-button
                v-if="lastAppliedBackup"
                size="small"
                type="warning"
                plain
                :icon="RefreshLeft"
                @click="undoLastAppliedResume"
              >
                撤销应用
              </el-button>
              <el-button
                v-if="activeTab === 'form'"
                size="small"
                :type="editingSection === 'all' ? 'success' : 'default'"
                :plain="editingSection === 'all'"
                :icon="editingSection === 'all' ? Check : EditPen"
                @click="editingSection = editingSection === 'all' ? null : 'all'"
              >
                {{ editingSection === 'all' ? '完成编辑' : '编辑全部' }}
              </el-button>
              <el-button
                type="primary"
                size="small"
                :icon="MagicStick"
                :loading="chatSending"
                @click="generateResumeWithAssistant"
              >
                生成简历
              </el-button>
              <el-button type="primary" plain size="small" :icon="View" @click="openPreviewFromDetail">
                预览简历
              </el-button>
            </div>
          </div>

          <!-- 左侧 Tab 1：类预览所见即所得简历画布（默认完整排版展示，点击任意区块再进入编辑） -->
          <div v-if="activeTab === 'form'" class="flex-1 min-h-0 overflow-y-auto space-y-3 pr-1 text-xs">
            <!-- 顶部档位设置条（简历标题 / 目标岗位 / 目标 JD） -->
            <div
              v-if="!isSectionEditing('meta')"
              class="group rounded-xl px-3.5 py-2.5 bg-slate-50/80 border border-slate-200/70 hover:border-blue-300 hover:bg-blue-50/30 transition cursor-pointer flex flex-wrap items-center justify-between gap-2"
              @click="openEditSection('meta')"
            >
              <div class="flex flex-wrap items-center gap-x-3 gap-y-1 min-w-0 text-[11px]">
                <span class="text-slate-500">
                  档案：<strong class="text-slate-800 font-semibold">{{ doc.title || '未命名简历' }}</strong>
                </span>
                <span class="text-slate-300">|</span>
                <span class="text-slate-500">
                  目标岗位：<strong class="text-blue-700 font-semibold">{{ doc.targetRole || '点击设置' }}</strong>
                </span>
                <span
                  class="px-1.5 py-0.5 rounded text-[10px]"
                  :class="doc.targetJd.trim() ? 'bg-blue-100/80 text-blue-700' : 'bg-slate-200/70 text-slate-500'"
                >
                  {{ doc.targetJd.trim() ? '已配置目标 JD' : '未填目标 JD' }}
                </span>
              </div>
              <span class="text-[11px] text-slate-400 group-hover:text-blue-600 transition flex items-center gap-1 shrink-0">
                <EditPen class="w-3 h-3" />
                点击修改
              </span>
            </div>

            <div v-else class="p-3.5 rounded-xl bg-blue-50/35 border border-blue-200/90 space-y-2.5">
              <div class="flex items-center justify-between">
                <span class="text-xs font-bold text-blue-800">编辑简历档案与目标 JD</span>
                <el-button v-if="editingSection !== 'all'" size="small" type="primary" plain :icon="Check" @click="closeEditSection">
                  完成
                </el-button>
              </div>
              <div class="grid grid-cols-2 gap-2.5">
                <div class="space-y-1">
                  <label class="text-[11px] font-medium text-slate-500">简历标题</label>
                  <el-input v-model="doc.title" size="small" placeholder="例如：Java后端工程师-2026" />
                </div>
                <div class="space-y-1">
                  <label class="text-[11px] font-medium text-slate-500">目标岗位</label>
                  <el-input v-model="doc.targetRole" size="small" placeholder="例如：高级后端开发工程师" />
                </div>
              </div>
              <div class="space-y-1">
                <label class="text-[11px] font-medium text-slate-500">目标岗位 JD（可选，方便右侧 AI 助手针对性改写匹配）</label>
                <el-input
                  v-model="doc.targetJd"
                  type="textarea"
                  :autosize="{ minRows: 2, maxRows: 8 }"
                  size="small"
                  placeholder="粘贴目标岗位职责与任职要求..."
                />
              </div>
            </div>

            <!-- 纸面类预览主体 -->
            <div class="rounded-2xl bg-white border border-slate-200/80 shadow-2xs p-5 space-y-5">
              <!-- 1. 基本信息（页眉区） -->
              <div
                v-if="!isSectionEditing('basic')"
                class="group relative rounded-xl p-3 -m-3 border border-transparent hover:border-blue-200 hover:bg-blue-50/20 transition cursor-pointer"
                @click="openEditSection('basic')"
              >
                <span class="absolute top-2.5 right-2.5 px-2 py-0.5 rounded-full bg-white border border-blue-200 text-[10px] font-medium text-blue-600 opacity-0 group-hover:opacity-100 transition shadow-2xs flex items-center gap-1">
                  <EditPen class="w-3 h-3" />
                  点击编辑
                </span>
                <div class="pb-3 border-b-2" :style="{ borderColor: doc.themeColor || '#2563eb' }">
                  <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
                    <span class="text-xl font-bold text-slate-900 tracking-tight">
                      {{ content.basicInfo.name || '点击填写姓名' }}
                    </span>
                    <span class="text-sm font-semibold" :style="{ color: doc.themeColor || '#2563eb' }">
                      {{ content.basicInfo.title || doc.targetRole || '求职头衔' }}
                    </span>
                  </div>
                  <div class="mt-2 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-xs text-slate-600">
                    <span v-if="content.basicInfo.yearsOfExp">{{ content.basicInfo.yearsOfExp }}</span>
                    <span v-if="content.basicInfo.location">{{ content.basicInfo.location }}</span>
                    <span v-if="content.basicInfo.phone">{{ content.basicInfo.phone }}</span>
                    <span v-if="content.basicInfo.email">{{ content.basicInfo.email }}</span>
                    <span v-if="content.basicInfo.website" class="text-blue-600 break-all">{{ content.basicInfo.website }}</span>
                    <span
                      v-if="!content.basicInfo.yearsOfExp && !content.basicInfo.location && !content.basicInfo.phone && !content.basicInfo.email && !content.basicInfo.website"
                      class="text-slate-400"
                    >
                      点击补充工作年限、城市、电话、邮箱与技术主页...
                    </span>
                  </div>
                </div>
              </div>

              <div v-else class="p-3.5 rounded-xl bg-blue-50/35 border border-blue-200/90 space-y-2.5">
                <div class="flex items-center justify-between">
                  <span class="font-bold text-blue-800">编辑基本信息</span>
                  <el-button v-if="editingSection !== 'all'" size="small" type="primary" plain :icon="Check" @click="closeEditSection">
                    完成
                  </el-button>
                </div>
                <div class="grid grid-cols-2 md:grid-cols-3 gap-2">
                  <div class="space-y-1">
                    <label class="text-[11px] text-slate-500">姓名</label>
                    <el-input v-model="content.basicInfo.name" size="small" />
                  </div>
                  <div class="space-y-1">
                    <label class="text-[11px] text-slate-500">求职头衔</label>
                    <el-input v-model="content.basicInfo.title" size="small" />
                  </div>
                  <div class="space-y-1">
                    <label class="text-[11px] text-slate-500">工作年限</label>
                    <el-input v-model="content.basicInfo.yearsOfExp" size="small" />
                  </div>
                  <div class="space-y-1">
                    <label class="text-[11px] text-slate-500">所在城市</label>
                    <el-input v-model="content.basicInfo.location" size="small" />
                  </div>
                  <div class="space-y-1">
                    <label class="text-[11px] text-slate-500">联系电话</label>
                    <el-input v-model="content.basicInfo.phone" size="small" />
                  </div>
                  <div class="space-y-1">
                    <label class="text-[11px] text-slate-500">电子邮箱</label>
                    <el-input v-model="content.basicInfo.email" size="small" />
                  </div>
                </div>
                <div class="space-y-1">
                  <label class="text-[11px] text-slate-500">个人技术主页 / GitHub / 博客（可选）</label>
                  <el-input v-model="content.basicInfo.website" size="small" />
                </div>
              </div>

              <!-- 2. 个人简介 -->
              <div
                v-if="!isSectionEditing('summary')"
                class="group relative rounded-xl p-3 -mx-3 border border-transparent hover:border-blue-200 hover:bg-blue-50/20 transition cursor-pointer space-y-1.5"
                @click="openEditSection('summary')"
              >
                <div class="flex items-center justify-between">
                  <div class="flex items-center gap-2">
                    <span class="w-1 h-4 rounded-full" :style="{ background: doc.themeColor || '#2563eb' }" />
                    <span class="text-[13px] font-bold text-slate-900">个人简介</span>
                  </div>
                  <span class="px-2 py-0.5 rounded-full bg-white border border-blue-200 text-[10px] font-medium text-blue-600 opacity-0 group-hover:opacity-100 transition shadow-2xs flex items-center gap-1">
                    <EditPen class="w-3 h-3" />
                    点击编辑
                  </span>
                </div>
                <p v-if="content.summary.trim()" class="text-xs text-slate-700 leading-6 whitespace-pre-wrap break-words">
                  {{ content.summary }}
                </p>
                <p v-else class="text-xs text-slate-400 italic">点击填写个人核心优势与职业定位...</p>
              </div>

              <div v-else class="p-3.5 rounded-xl bg-blue-50/35 border border-blue-200/90 space-y-2">
                <div class="flex items-center justify-between">
                  <span class="font-bold text-blue-800">编辑个人简介</span>
                  <el-button v-if="editingSection !== 'all'" size="small" type="primary" plain :icon="Check" @click="closeEditSection">
                    完成
                  </el-button>
                </div>
                <el-input
                  v-model="content.summary"
                  type="textarea"
                  :autosize="{ minRows: 3, maxRows: 12 }"
                  size="small"
                  placeholder="概括你的核心技术专长、行业经验与代表成果..."
                />
              </div>

              <!-- 3. 项目经历（默认类预览完整展示，单项点击即改，目录绑定与 AI 扫描随时可用） -->
              <div class="space-y-2.5">
                <div class="flex items-center justify-between">
                  <div class="flex items-center gap-2">
                    <span class="w-1 h-4 rounded-full" :style="{ background: doc.themeColor || '#2563eb' }" />
                    <span class="text-[13px] font-bold text-slate-900">项目经历</span>
                    <span class="text-[11px] text-slate-400 hidden sm:inline">点击单条项目修改 · 关联目录可由 AI 扫描生成</span>
                  </div>
                  <div class="flex items-center gap-1">
                    <el-button size="small" type="primary" plain :icon="Notebook" @click="openProjectImportDialog">
                      从项目库导入
                    </el-button>
                    <el-button
                      size="small"
                      type="primary"
                      text
                      :icon="Plus"
                      @click="
                        content.projectExperiences.push({
                          name: '',
                          role: '',
                          period: '',
                          techStack: '',
                          projectDir: '',
                          description: '',
                          highlights: [''],
                        });
                        openEditSection('project-' + (content.projectExperiences.length - 1));
                      "
                    >
                      添加项目
                    </el-button>
                  </div>
                </div>

                <div v-if="content.projectExperiences.length === 0" class="rounded-xl border border-dashed border-slate-200 p-4 text-center text-slate-400">
                  暂无项目经历，点击右上角「添加项目」并关联本机目录即可由 AI 扫描源码生成
                </div>

                <div v-for="(p, pi) in content.projectExperiences" :key="pi">
                  <!-- 预览态单条项目 -->
                  <div
                    v-if="!isSectionEditing('project-' + pi)"
                    class="group relative rounded-xl p-3.5 border border-slate-200/70 hover:border-blue-300 hover:bg-blue-50/15 transition cursor-pointer space-y-2"
                    @click="openEditSection('project-' + pi)"
                  >
                    <div class="flex flex-wrap items-baseline justify-between gap-2">
                      <div class="flex flex-wrap items-baseline gap-2 min-w-0">
                        <span class="text-[13px] font-bold text-slate-900 break-words">
                          {{ p.name || '未命名项目（点击编辑）' }}
                        </span>
                        <span v-if="p.role" class="text-xs font-medium" :style="{ color: doc.themeColor || '#2563eb' }">
                          {{ p.role }}
                        </span>
                      </div>
                      <div class="flex items-center gap-2 shrink-0">
                        <span v-if="p.period" class="text-[11px] font-mono text-slate-500">{{ p.period }}</span>
                        <span class="px-2 py-0.5 rounded-full bg-white border border-blue-200 text-[10px] font-medium text-blue-600 opacity-0 group-hover:opacity-100 transition flex items-center gap-1">
                          <EditPen class="w-3 h-3" />
                          编辑
                        </span>
                      </div>
                    </div>

                    <div v-if="p.techStack" class="text-[11px] text-slate-600 leading-5 break-words">
                      <span class="font-semibold text-slate-700">技术栈：</span>{{ p.techStack }}
                    </div>

                    <p v-if="p.description" class="text-xs text-slate-700 leading-6 whitespace-pre-wrap break-words">
                      {{ p.description }}
                    </p>

                    <ul v-if="p.highlights.some((h) => h.trim())" class="list-disc pl-4 space-y-1 text-xs text-slate-700 leading-6">
                      <li v-for="(h, hi) in p.highlights.filter((x) => x.trim())" :key="hi" class="whitespace-pre-wrap break-words">
                        {{ h }}
                      </li>
                    </ul>

                    <!-- 目录绑定快捷栏（阻止冒泡，不误触编辑） -->
                    <div
                      class="pt-2 mt-1 border-t border-slate-100 flex flex-wrap items-center justify-between gap-2"
                      @click.stop
                    >
                      <div class="min-w-0 flex-1 flex items-center gap-1.5 text-[11px]">
                        <FolderOpened class="w-3.5 h-3.5 shrink-0" :class="p.projectDir ? 'text-blue-600' : 'text-slate-400'" />
                        <span v-if="p.projectDir" class="font-mono text-blue-700 truncate" :title="p.projectDir">
                          {{ p.projectDir }}
                        </span>
                        <span v-else class="text-slate-400">未关联本机项目目录</span>
                      </div>
                      <div class="flex items-center gap-1 shrink-0">
                        <el-button
                          v-if="p.projectDir"
                          size="small"
                          type="primary"
                          plain
                          :disabled="chatSending"
                          :icon="MagicStick"
                          @click="generateSingleProjectWithAssistant(pi)"
                        >
                          AI 扫描此项目
                        </el-button>
                        <el-button
                          size="small"
                          :type="p.projectDir ? 'default' : 'primary'"
                          :plain="!p.projectDir"
                          :icon="FolderOpened"
                          @click="bindProjectDirectory(pi)"
                        >
                          {{ p.projectDir ? '换目录' : '关联目录' }}
                        </el-button>
                        <el-button v-if="p.projectDir" size="small" text type="info" @click="unbindProjectDirectory(pi)">
                          解绑
                        </el-button>
                      </div>
                    </div>
                  </div>

                  <!-- 编辑态单条项目（所有多行框 autosize，长文本不遮挡） -->
                  <div v-else class="p-3.5 rounded-xl bg-blue-50/35 border border-blue-200/90 space-y-2.5">
                    <div class="flex items-center justify-between">
                      <span class="font-bold text-blue-800">编辑项目经历 #{{ pi + 1 }}</span>
                      <el-button v-if="editingSection !== 'all'" size="small" type="primary" plain :icon="Check" @click="closeEditSection">
                        完成
                      </el-button>
                    </div>

                    <div
                      class="rounded-lg px-2.5 py-2 border flex flex-wrap items-center justify-between gap-2"
                      :class="p.projectDir ? 'bg-blue-50/60 border-blue-200/80' : 'bg-white border-dashed border-slate-300'"
                    >
                      <div class="min-w-0 flex-1 flex items-center gap-1.5">
                        <FolderOpened class="w-3.5 h-3.5 shrink-0" :class="p.projectDir ? 'text-blue-600' : 'text-slate-400'" />
                        <span v-if="p.projectDir" class="font-mono text-[11px] text-blue-800 truncate" :title="p.projectDir">
                          已关联：{{ p.projectDir }}
                        </span>
                        <span v-else class="text-[11px] text-slate-500">
                          关联本机项目目录，供右侧 AI 助手读取源码提炼 STAR 亮点
                        </span>
                      </div>
                      <div class="flex items-center gap-1.5 shrink-0">
                        <el-button
                          v-if="p.projectDir"
                          size="small"
                          type="primary"
                          plain
                          :disabled="chatSending"
                          :icon="MagicStick"
                          @click="generateSingleProjectWithAssistant(pi)"
                        >
                          AI 扫描此项目
                        </el-button>
                        <el-button
                          size="small"
                          :type="p.projectDir ? 'default' : 'primary'"
                          :plain="!p.projectDir"
                          :icon="FolderOpened"
                          @click="bindProjectDirectory(pi)"
                        >
                          {{ p.projectDir ? '换目录' : '关联项目目录' }}
                        </el-button>
                        <el-button v-if="p.projectDir" size="small" text type="info" @click="unbindProjectDirectory(pi)">
                          解绑
                        </el-button>
                      </div>
                    </div>

                    <div class="grid grid-cols-3 gap-1.5">
                      <el-input v-model="p.name" placeholder="项目名称" size="small" />
                      <el-input v-model="p.role" placeholder="担任角色" size="small" />
                      <el-input v-model="p.period" placeholder="起止时间" size="small" />
                    </div>
                    <el-input v-model="p.techStack" placeholder="技术栈（如：Java 21 / Spring Boot / Redis）" size="small" />
                    <el-input
                      v-model="p.description"
                      type="textarea"
                      :autosize="{ minRows: 2, maxRows: 8 }"
                      placeholder="项目定位与核心背景"
                      size="small"
                    />
                    <div class="space-y-1.5">
                      <div v-for="(_, hi) in p.highlights" :key="hi" class="flex items-start gap-1.5">
                        <el-input
                          v-model="p.highlights[hi]"
                          type="textarea"
                          :autosize="{ minRows: 2, maxRows: 10 }"
                          size="small"
                          placeholder="STAR 工程亮点"
                          class="flex-1"
                        />
                        <el-button
                          v-if="p.highlights.length > 1"
                          size="small"
                          type="danger"
                          text
                          :icon="Delete"
                          @click="p.highlights.splice(hi, 1)"
                        />
                      </div>
                    </div>
                    <div class="flex items-center justify-between">
                      <el-button size="small" plain @click="challenge = action = result = ''; highlightProject = p">引导写亮点</el-button>
                      <el-button size="small" type="primary" text @click="p.highlights.push('')">+ 添加亮点</el-button>
                      <el-button
                        size="small"
                        type="danger"
                        text
                        @click="
                          content.projectExperiences.splice(pi, 1);
                          closeEditSection();
                        "
                      >
                        删除此项目
                      </el-button>
                    </div>
                  </div>
                </div>
              </div>

              <!-- 4. 工作经历 -->
              <div class="space-y-2.5">
                <div class="flex items-center justify-between">
                  <div class="flex items-center gap-2">
                    <span class="w-1 h-4 rounded-full" :style="{ background: doc.themeColor || '#2563eb' }" />
                    <span class="text-[13px] font-bold text-slate-900">工作经历</span>
                  </div>
                  <el-button
                    size="small"
                    type="primary"
                    text
                    :icon="Plus"
                    @click="
                      content.workExperiences.push({ company: '', role: '', period: '', highlights: [''] });
                      openEditSection('work-' + (content.workExperiences.length - 1));
                    "
                  >
                    添加工作经历
                  </el-button>
                </div>

                <div v-if="content.workExperiences.length === 0" class="rounded-xl border border-dashed border-slate-200 p-4 text-center text-slate-400">
                  暂无工作经历，点击右上角「添加工作经历」补充
                </div>

                <div v-for="(w, wi) in content.workExperiences" :key="wi">
                  <div
                    v-if="!isSectionEditing('work-' + wi)"
                    class="group relative rounded-xl p-3.5 border border-slate-200/70 hover:border-blue-300 hover:bg-blue-50/15 transition cursor-pointer space-y-1.5"
                    @click="openEditSection('work-' + wi)"
                  >
                    <div class="flex flex-wrap items-baseline justify-between gap-2">
                      <div class="flex flex-wrap items-baseline gap-2 min-w-0">
                        <span class="text-[13px] font-bold text-slate-900 break-words">
                          {{ w.company || '未填写公司（点击编辑）' }}
                        </span>
                        <span v-if="w.role" class="text-xs font-medium" :style="{ color: doc.themeColor || '#2563eb' }">
                          {{ w.role }}
                        </span>
                      </div>
                      <div class="flex items-center gap-2 shrink-0">
                        <span v-if="w.period" class="text-[11px] font-mono text-slate-500">{{ w.period }}</span>
                        <span class="px-2 py-0.5 rounded-full bg-white border border-blue-200 text-[10px] font-medium text-blue-600 opacity-0 group-hover:opacity-100 transition flex items-center gap-1">
                          <EditPen class="w-3 h-3" />
                          编辑
                        </span>
                      </div>
                    </div>
                    <ul v-if="w.highlights.some((h) => h.trim())" class="list-disc pl-4 space-y-1 text-xs text-slate-700 leading-6">
                      <li v-for="(h, hi) in w.highlights.filter((x) => x.trim())" :key="hi" class="whitespace-pre-wrap break-words">
                        {{ h }}
                      </li>
                    </ul>
                    <p v-else class="text-xs text-slate-400 italic">点击补充职责与量化成果...</p>
                  </div>

                  <div v-else class="p-3.5 rounded-xl bg-blue-50/35 border border-blue-200/90 space-y-2">
                    <div class="flex items-center justify-between">
                      <span class="font-bold text-blue-800">编辑工作经历 #{{ wi + 1 }}</span>
                      <el-button v-if="editingSection !== 'all'" size="small" type="primary" plain :icon="Check" @click="closeEditSection">
                        完成
                      </el-button>
                    </div>
                    <div class="grid grid-cols-3 gap-1.5">
                      <el-input v-model="w.company" placeholder="公司名称" size="small" />
                      <el-input v-model="w.role" placeholder="职位头衔" size="small" />
                      <el-input v-model="w.period" placeholder="时间段" size="small" />
                    </div>
                    <div v-for="(_, hi) in w.highlights" :key="hi" class="flex items-start gap-1.5">
                      <el-input
                        v-model="w.highlights[hi]"
                        type="textarea"
                        :autosize="{ minRows: 2, maxRows: 10 }"
                        size="small"
                        placeholder="职责与量化成果"
                        class="flex-1"
                      />
                      <el-button
                        v-if="w.highlights.length > 1"
                        size="small"
                        type="danger"
                        text
                        :icon="Delete"
                        @click="w.highlights.splice(hi, 1)"
                      />
                    </div>
                    <div class="flex items-center justify-between">
                      <el-button size="small" type="primary" text @click="w.highlights.push('')">+ 添加亮点</el-button>
                      <el-button
                        size="small"
                        type="danger"
                        text
                        @click="
                          content.workExperiences.splice(wi, 1);
                          closeEditSection();
                        "
                      >
                        删除此段
                      </el-button>
                    </div>
                  </div>
                </div>
              </div>

              <!-- 5. 专业技能 -->
              <div
                v-if="!isSectionEditing('skills')"
                class="group relative rounded-xl p-3 -mx-3 border border-transparent hover:border-blue-200 hover:bg-blue-50/20 transition cursor-pointer space-y-2"
                @click="openEditSection('skills')"
              >
                <div class="flex items-center justify-between">
                  <div class="flex items-center gap-2">
                    <span class="w-1 h-4 rounded-full" :style="{ background: doc.themeColor || '#2563eb' }" />
                    <span class="text-[13px] font-bold text-slate-900">专业技能</span>
                  </div>
                  <span class="px-2 py-0.5 rounded-full bg-white border border-blue-200 text-[10px] font-medium text-blue-600 opacity-0 group-hover:opacity-100 transition shadow-2xs flex items-center gap-1">
                    <EditPen class="w-3 h-3" />
                    点击编辑
                  </span>
                </div>
                <div v-if="content.skillGroups.length" class="space-y-1.5">
                  <div v-for="(sg, si) in content.skillGroups" :key="si" class="text-xs leading-6 break-words">
                    <span class="font-semibold text-slate-800">{{ sg.category || '技能' }}：</span>
                    <span class="text-slate-700">{{ (sg.items || []).join(' · ') || '（待补充）' }}</span>
                  </div>
                </div>
                <p v-else class="text-xs text-slate-400 italic">点击添加专业技能分组...</p>
              </div>

              <div v-else class="p-3.5 rounded-xl bg-blue-50/35 border border-blue-200/90 space-y-2">
                <div class="flex items-center justify-between">
                  <span class="font-bold text-blue-800">编辑专业技能分组</span>
                  <div class="flex items-center gap-1.5">
                    <el-button
                      size="small"
                      type="primary"
                      text
                      :icon="Plus"
                      @click="content.skillGroups.push({ category: '核心技能', items: [] })"
                    >
                      添加分组
                    </el-button>
                    <el-button v-if="editingSection !== 'all'" size="small" type="primary" plain :icon="Check" @click="closeEditSection">
                      完成
                    </el-button>
                  </div>
                </div>
                <div v-for="(sg, si) in content.skillGroups" :key="si" class="p-2.5 rounded-lg bg-white border border-slate-200/80 space-y-2">
                  <div class="flex items-center gap-2">
                    <el-input v-model="sg.category" placeholder="分组名称（如：后端架构）" size="small" class="flex-1" />
                    <el-button size="small" type="danger" text @click="content.skillGroups.splice(si, 1)">删除</el-button>
                  </div>
                  <el-input
                    :model-value="(sg.items || []).join(', ')"
                    type="textarea"
                    :autosize="{ minRows: 1, maxRows: 4 }"
                    placeholder="技能标签（用逗号分隔，如：Java 21, Spring Boot, Redis）"
                    size="small"
                    @update:model-value="(val: string) => { sg.items = val.split(/[,，]/).map((x) => x.trim()).filter(Boolean); }"
                  />
                </div>
              </div>

              <!-- 6. 教育背景 -->
              <div
                v-if="!isSectionEditing('education')"
                class="group relative rounded-xl p-3 -mx-3 border border-transparent hover:border-blue-200 hover:bg-blue-50/20 transition cursor-pointer space-y-2"
                @click="openEditSection('education')"
              >
                <div class="flex items-center justify-between">
                  <div class="flex items-center gap-2">
                    <span class="w-1 h-4 rounded-full" :style="{ background: doc.themeColor || '#2563eb' }" />
                    <span class="text-[13px] font-bold text-slate-900">教育背景</span>
                  </div>
                  <span class="px-2 py-0.5 rounded-full bg-white border border-blue-200 text-[10px] font-medium text-blue-600 opacity-0 group-hover:opacity-100 transition shadow-2xs flex items-center gap-1">
                    <EditPen class="w-3 h-3" />
                    点击编辑
                  </span>
                </div>
                <div v-if="content.educations.length" class="space-y-2">
                  <div v-for="(edu, ei) in content.educations" :key="ei" class="space-y-0.5">
                    <div class="flex flex-wrap items-baseline justify-between gap-2">
                      <div class="text-xs text-slate-800">
                        <strong class="font-bold">{{ edu.school || '学校名称' }}</strong>
                        <span v-if="edu.major" class="ml-2">{{ edu.major }}</span>
                        <span v-if="edu.degree" class="ml-1.5 text-slate-500">({{ edu.degree }})</span>
                      </div>
                      <span v-if="edu.period" class="text-[11px] font-mono text-slate-500">{{ edu.period }}</span>
                    </div>
                    <div v-if="edu.honors" class="text-[11px] text-slate-600 whitespace-pre-wrap break-words">{{ edu.honors }}</div>
                  </div>
                </div>
                <p v-else class="text-xs text-slate-400 italic">点击添加教育背景...</p>
              </div>

              <div v-else class="p-3.5 rounded-xl bg-blue-50/35 border border-blue-200/90 space-y-2">
                <div class="flex items-center justify-between">
                  <span class="font-bold text-blue-800">编辑教育背景</span>
                  <div class="flex items-center gap-1.5">
                    <el-button
                      size="small"
                      type="primary"
                      text
                      :icon="Plus"
                      @click="content.educations.push({ school: '', major: '', degree: '本科', period: '', honors: '' })"
                    >
                      添加学历
                    </el-button>
                    <el-button v-if="editingSection !== 'all'" size="small" type="primary" plain :icon="Check" @click="closeEditSection">
                      完成
                    </el-button>
                  </div>
                </div>
                <div v-for="(edu, ei) in content.educations" :key="ei" class="p-2.5 rounded-lg bg-white border border-slate-200/80 space-y-2">
                  <div class="grid grid-cols-2 gap-1.5">
                    <el-input v-model="edu.school" placeholder="学校名称" size="small" />
                    <el-input v-model="edu.major" placeholder="专业" size="small" />
                    <el-input v-model="edu.degree" placeholder="学历（本科/硕士）" size="small" />
                    <el-input v-model="edu.period" placeholder="在校时间" size="small" />
                  </div>
                  <div class="flex items-center gap-2">
                    <el-input v-model="edu.honors" placeholder="荣誉/奖项/GPA（可选）" size="small" class="flex-1" />
                    <el-button size="small" type="danger" text @click="content.educations.splice(ei, 1)">删除</el-button>
                  </div>
                </div>
              </div>

              <!-- 7. 证书与荣誉 -->
              <div
                v-if="!isSectionEditing('certs')"
                class="group relative rounded-xl p-3 -mx-3 border border-transparent hover:border-blue-200 hover:bg-blue-50/20 transition cursor-pointer space-y-1.5"
                @click="openEditSection('certs')"
              >
                <div class="flex items-center justify-between">
                  <div class="flex items-center gap-2">
                    <span class="w-1 h-4 rounded-full" :style="{ background: doc.themeColor || '#2563eb' }" />
                    <span class="text-[13px] font-bold text-slate-900">证书与荣誉</span>
                  </div>
                  <span class="px-2 py-0.5 rounded-full bg-white border border-blue-200 text-[10px] font-medium text-blue-600 opacity-0 group-hover:opacity-100 transition shadow-2xs flex items-center gap-1">
                    <EditPen class="w-3 h-3" />
                    点击编辑
                  </span>
                </div>
                <ul v-if="content.certifications.some((c) => c.trim())" class="list-disc pl-4 space-y-1 text-xs text-slate-700 leading-6">
                  <li v-for="(c, ci) in content.certifications.filter((x) => x.trim())" :key="ci" class="break-words">
                    {{ c }}
                  </li>
                </ul>
                <p v-else class="text-xs text-slate-400 italic">点击添加证书与荣誉（可选）...</p>
              </div>

              <div v-else class="p-3.5 rounded-xl bg-blue-50/35 border border-blue-200/90 space-y-2">
                <div class="flex items-center justify-between">
                  <span class="font-bold text-blue-800">编辑证书与荣誉</span>
                  <div class="flex items-center gap-1.5">
                    <el-button size="small" type="primary" text :icon="Plus" @click="content.certifications.push('')">
                      添加证书
                    </el-button>
                    <el-button v-if="editingSection !== 'all'" size="small" type="primary" plain :icon="Check" @click="closeEditSection">
                      完成
                    </el-button>
                  </div>
                </div>
                <div v-for="(_, ci) in content.certifications" :key="ci" class="flex items-center gap-2">
                  <el-input v-model="content.certifications[ci]" placeholder="如：系统架构设计师（软考高级）" size="small" class="flex-1" />
                  <el-button size="small" type="danger" text @click="content.certifications.splice(ci, 1)">删除</el-button>
                </div>
              </div>
            </div>
          </div>

          <!-- 左侧 Tab 2：版本历史 -->
          <div v-else class="flex-1 min-h-0 overflow-y-auto space-y-2.5 pr-1">
            <div
              v-for="v in activeVersions"
              :key="v.id"
              class="p-3 rounded-xl border border-slate-200/80 bg-white flex items-center justify-between gap-2 text-xs"
            >
              <div class="min-w-0">
                <div class="font-bold text-blue-700 flex items-center gap-1.5">
                  <span>v{{ v.versionNo }} · {{ v.versionTag || '快照' }}</span>
                  <el-tag v-if="v.id === doc.currentVersionId" size="small" type="primary" effect="light">当前</el-tag>
                </div>
                <div class="text-slate-500 mt-0.5 truncate">{{ v.changeSummary || '自动/手动保存版本' }}</div>
                <div class="text-[10px] text-slate-400 font-mono mt-0.5">{{ v.createdAt }}</div>
              </div>
              <div class="flex gap-1.5 shrink-0">
                <el-button
                  size="small"
                  @click="
                    modalPreviewContent = parseResumeJsonSafe(v.contentJson);
                    modalTitle = `${doc.title} (v${v.versionNo})`;
                    modalTemplateCode = v.templateCode || doc.templateCode;
                    modalThemeColor = v.themeColor || doc.themeColor;
                    previewTargetResumeId = null;
                    previewModalVisible = true;
                  "
                >
                  预览
                </el-button>
                <el-button
                  v-if="v.id !== doc.currentVersionId"
                  size="small"
                  type="primary"
                  plain
                  :icon="RefreshLeft"
                  @click="rollbackVersion(v.id, v.versionNo)"
                >
                  回滚
                </el-button>
              </div>
            </div>
          </div>
        </div>

        <!-- 右侧常驻区：AI 助手（历史对话 / 上传文件 / 主动扫描用户提供目录） -->
        <div class="lg:col-span-5 app-card p-4 flex flex-col gap-3 min-h-0 overflow-hidden">
          <div class="flex items-center justify-between gap-2 pb-2.5 border-b border-slate-100 shrink-0">
            <div class="flex items-center gap-2.5 min-w-0 flex-1">
              <div class="w-8 h-8 rounded-xl bg-gradient-to-br from-blue-600 to-sky-500 text-white flex items-center justify-center shrink-0 shadow-sm">
                <ChatDotRound class="w-4 h-4" />
              </div>
              <div class="min-w-0">
                <div class="text-sm font-bold whitespace-nowrap text-slate-900">AI 简历助手</div>
                <div class="hidden xl:block text-[11px] text-slate-500 truncate">
                  对话式简历润色、文件解析与本机项目源码查阅
                </div>
              </div>
            </div>

            <div class="flex items-center gap-1.5 shrink-0">
              <el-button size="small" plain :icon="Clock" @click="chatHistoryDrawerVisible = true">
                历史对话 ({{ chatSessions.length }})
              </el-button>
            </div>
          </div>

          <!-- 可挂载上下文状态提示（表单关联目录 + 对话新增目录） -->
          <div
            v-if="effectiveAssistantDirs.length"
            class="px-2.5 py-1.5 rounded-lg bg-blue-50/70 border border-blue-100 text-[11px] text-blue-800 flex items-center gap-1.5 shrink-0"
          >
            <Cpu class="w-3.5 h-3.5 text-blue-600 shrink-0" />
            <span class="truncate">
              AI 可主动只读扫描 {{ effectiveAssistantDirs.length }} 个本机目录：{{
                effectiveAssistantDirs.map(basenameOfPath).join('、')
              }}
            </span>
          </div>

          <!-- 对话历史流 -->
          <div ref="chatScrollRef" class="flex-1 min-h-0 overflow-y-auto space-y-2.5 pr-1">
            <div
              v-for="(m, idx) in chatMessages"
              :key="idx"
              class="flex flex-col"
              :class="m.role === 'user' ? 'items-end' : 'items-start'"
            >
              <div
                class="max-w-[92%] rounded-2xl px-3.5 py-2.5 text-xs leading-relaxed"
                :class="
                  m.role === 'user'
                    ? 'bg-blue-600 text-white rounded-br-md shadow-sm'
                    : 'bg-slate-50 border border-slate-200/80 text-slate-800 rounded-bl-md'
                "
              >
                <div v-if="m.attachments?.length || m.projectDirs?.length" class="flex flex-wrap gap-1 mb-1.5">
                  <span
                    v-for="fname in m.attachments"
                    :key="fname"
                    class="px-1.5 py-0.5 rounded text-[10px]"
                    :class="m.role === 'user' ? 'bg-blue-500/80 text-white' : 'bg-white border border-slate-200 text-slate-600'"
                  >
                    📎 {{ fname }}
                  </span>
                  <span
                    v-for="dpath in m.projectDirs"
                    :key="dpath"
                    class="px-1.5 py-0.5 rounded text-[10px] font-mono"
                    :class="m.role === 'user' ? 'bg-sky-500/70 text-white' : 'bg-white border border-slate-200 text-slate-600'"
                  >
                    📁 {{ basenameOfPath(dpath) }}
                  </span>
                </div>

                <ToolActivityTimeline
                  v-if="m.role === 'assistant' && m.activities?.length"
                  :activities="m.activities"
                  :running="false"
                  class="mb-2"
                />

                <div v-if="m.role === 'user'" class="whitespace-pre-wrap">{{ m.content }}</div>
                <CollapsibleAiMessage v-else :streaming="false">
                  <div class="md-body text-xs" v-html="renderMd(m.content)" />
                </CollapsibleAiMessage>

                <div v-if="m.cancelled" class="mt-1.5 text-[10px] text-amber-600">（本次回复已手动停止）</div>

                <div
                  v-if="m.updatedResumeJson"
                  class="mt-2.5 pt-2 border-t border-slate-200/80 flex items-center justify-between gap-2"
                >
                  <span class="text-[11px] font-medium" :class="m.autoApplied ? 'text-emerald-700' : 'text-blue-700'">
                    {{ m.autoApplied ? '已自动解析填充到左侧表单' : '✨ 已生成更新后的表单方案' }}
                  </span>
                  <el-button
                    size="small"
                    :type="m.applied ? 'success' : 'primary'"
                    :plain="Boolean(m.applied)"
                    :icon="Check"
                    @click="applyChatResumeUpdate(m, false)"
                  >
                    {{ m.applied ? '再次应用到表单' : '一键应用到表单' }}
                  </el-button>
                </div>
              </div>
            </div>

            <!-- 正在生成 / 主动扫描代码状态（主流折叠时间线 + 清爽流式气泡） -->
            <div v-if="chatSending" class="flex flex-col items-start">
              <div class="max-w-[92%] min-w-[200px] rounded-2xl rounded-bl-md px-3.5 py-2.5 text-xs bg-white border border-slate-200/90 shadow-2xs text-slate-800 space-y-2.5">
                <ToolActivityTimeline
                  v-if="chatActivities.length > 0"
                  :activities="chatActivities"
                  :running="true"
                />

                <div
                  v-if="!streamingView.text && chatActivities.length === 0"
                  class="flex items-center gap-2 text-slate-500 py-0.5"
                >
                  <span class="typing-dots"><span /><span /><span /></span>
                  <span>正在思考...</span>
                </div>

                <div v-if="streamingView.text" class="md-body text-xs" v-html="renderMd(streamingView.text)" />

                <div
                  v-if="streamingView.generatingJson"
                  class="inline-flex items-center gap-2 px-2.5 py-1.5 rounded-lg bg-blue-50 border border-blue-200/80 text-blue-700 text-[11px] font-medium"
                >
                  <span class="w-2 h-2 rounded-full bg-blue-500 animate-pulse" />
                  <span>正在整理结构化简历方案，马上即可一键应用...</span>
                </div>
              </div>
            </div>
          </div>

          <!-- 底部 ChatGPT 风格一体化输入框 -->
          <div class="pt-1.5 shrink-0">
            <div
              class="rounded-2xl border border-slate-200/90 bg-slate-50/60 shadow-sm focus-within:bg-white focus-within:border-blue-400 focus-within:ring-2 focus-within:ring-blue-100/80 transition-all px-3 pt-2.5 pb-2"
            >
              <!-- 已挂载文件与项目目录芯片 -->
              <div v-if="chatAttachments.length || chatCustomDirs.length" class="flex flex-wrap gap-1.5 mb-2">
                <span
                  v-for="(att, idx) in chatAttachments"
                  :key="'att-' + idx"
                  class="inline-flex items-center gap-1 pl-2 pr-1 py-0.5 rounded-full text-[11px] bg-white border border-slate-200 text-slate-700 shadow-2xs max-w-[200px]"
                >
                  <span class="truncate">📎 {{ att.name }}</span>
                  <button
                    type="button"
                    class="w-4 h-4 rounded-full hover:bg-slate-100 flex items-center justify-center text-slate-400 hover:text-slate-700 cursor-pointer shrink-0"
                    title="移除附件"
                    @click="removeChatAttachment(idx)"
                  >
                    <Close class="w-2.5 h-2.5" />
                  </button>
                </span>
                <span
                  v-for="(dir, idx) in chatCustomDirs"
                  :key="'dir-' + idx"
                  class="inline-flex items-center gap-1 pl-2 pr-1 py-0.5 rounded-full text-[11px] bg-blue-50 border border-blue-200/80 text-blue-700 max-w-[200px]"
                  :title="dir"
                >
                  <span class="truncate font-mono">📁 {{ basenameOfPath(dir) }}</span>
                  <button
                    type="button"
                    class="w-4 h-4 rounded-full hover:bg-blue-100 flex items-center justify-center text-blue-400 hover:text-blue-700 cursor-pointer shrink-0"
                    title="移除目录"
                    @click="removeChatCustomDir(idx)"
                  >
                    <Close class="w-2.5 h-2.5" />
                  </button>
                </span>
              </div>

              <!-- 自适应高度文本输入域 -->
              <textarea
                ref="chatTextareaRef"
                v-model="chatInput"
                rows="1"
                class="w-full min-h-[40px] max-h-[160px] overflow-y-auto resize-none border-0 outline-none bg-transparent text-xs leading-6 text-slate-800 placeholder:text-slate-400 disabled:opacity-60"
                placeholder="给 AI 简历助手发消息，或粘贴本机项目目录路径..."
                :disabled="chatSending"
                @input="autoResizeChatInput"
                @keydown="handleChatKeydown"
              />

              <!-- 底部一体化操作栏 -->
              <div class="flex items-center justify-between gap-2 pt-1.5 mt-1 border-t border-slate-100/80">
                <div class="flex items-center gap-1 min-w-0">
                  <ModelSwitcher :disabled="chatSending" placement="top-start" compact />
                  <el-tooltip content="上传参考文件（旧简历 / JD / 文档）" placement="top">
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-slate-500 hover:text-blue-600 hover:bg-blue-50 transition cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
                      :disabled="chatSending"
                      @click="pickFilesForChat"
                    >
                      <Paperclip class="w-4 h-4" />
                    </button>
                  </el-tooltip>
                  <el-tooltip content="挂载本机项目目录供 AI 扫描" placement="top">
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-slate-500 hover:text-blue-600 hover:bg-blue-50 transition cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
                      :disabled="chatSending"
                      @click="pickDirectoryForChat"
                    >
                      <FolderOpened class="w-4 h-4" />
                    </button>
                  </el-tooltip>
                  <el-tooltip
                    v-if="!chatSending && chatMessages.some((m) => m.role === 'user')"
                    content="重试上一轮"
                    placement="top"
                  >
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-slate-500 hover:text-blue-600 hover:bg-blue-50 transition cursor-pointer"
                      @click="retryLastResumeChat"
                    >
                      <RefreshLeft class="w-4 h-4" />
                    </button>
                  </el-tooltip>
                </div>

                <div class="flex items-center gap-2">
                  <span class="hidden xl:inline text-[10px] text-slate-400 select-none">
                    Enter 发送 · Shift+Enter 换行
                  </span>
                  <el-tooltip v-if="chatSending" content="停止生成" placement="top">
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full bg-slate-800 hover:bg-rose-600 text-white flex items-center justify-center transition shadow-sm cursor-pointer"
                      @click="stopResumeChat"
                    >
                      <span class="w-2.5 h-2.5 rounded-[2px] bg-white" />
                    </button>
                  </el-tooltip>
                  <el-tooltip v-else content="发送消息" placement="top">
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full flex items-center justify-center transition cursor-pointer"
                      :class="
                        canSendChat
                          ? 'bg-blue-600 hover:bg-blue-700 text-white shadow-sm'
                          : 'bg-slate-200/90 text-slate-400 cursor-not-allowed'
                      "
                      :disabled="!canSendChat"
                      @click="() => sendResumeChat()"
                    >
                      <Top class="w-4 h-4" />
                    </button>
                  </el-tooltip>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </template>

    <!-- ==================== 极简「新建简历」弹窗 ==================== -->
    <el-dialog :model-value="!!highlightProject" title="写一条项目亮点" width="480px" @close="highlightProject = undefined">
      <div class="space-y-3">
        <p>围绕岗位要求，写清个人贡献。没有统计数据时，可写验收结果。</p>
        <el-input v-model="challenge" placeholder="遇到了什么问题？" />
        <el-input v-model="action" placeholder="你具体做了什么？" />
        <el-input v-model="result" placeholder="效果如何验证？" />
        <p v-if="challenge.trim() && action.trim() && result.trim()" class="p-3 bg-blue-50 rounded-lg break-words">{{ highlight }}</p>
      </div>
      <template #footer>
        <el-button type="primary" :disabled="!challenge.trim() || !action.trim() || !result.trim()" @click="writeHighlight">写入项目亮点</el-button>
      </template>
    </el-dialog>

    <el-dialog v-model="createDialogVisible" title="新建简历" width="480px" :close-on-click-modal="false">
      <el-form label-position="top">
        <el-form-item label="简历名称">
          <el-input v-model="createForm.title" placeholder="例如：Java后端工程师-2026（留空使用默认名称）" />
        </el-form-item>
        <el-form-item label="目标岗位">
          <el-input v-model="createForm.targetRole" placeholder="例如：高级后端开发工程师" />
        </el-form-item>
        <el-form-item label="上传已有简历（可选，支持 .txt / .md / .html / .docx / .pdf）">
          <div
            class="w-full rounded-xl border border-dashed p-3.5 flex items-center justify-between gap-2 transition"
            :class="createForm.uploadedFileName ? 'bg-blue-50/70 border-blue-300' : 'bg-slate-50 border-slate-300'"
          >
            <div class="min-w-0 flex-1">
              <div v-if="createForm.uploadedFileName" class="space-y-0.5">
                <div class="text-xs font-semibold text-blue-800 truncate">📎 {{ createForm.uploadedFileName }}</div>
                <div class="text-[11px] text-slate-500">
                  已读取 {{ createForm.uploadedFileText.length }} 字符 · 创建后将自动交由右侧 AI 助手解析生成表单
                </div>
              </div>
              <div v-else class="text-xs text-slate-500">
                不上传文件将直接生成预设简历模板，可在左侧手动编辑
              </div>
            </div>
            <div class="flex items-center gap-1.5 shrink-0">
              <el-button
                size="small"
                :loading="parsingUploadInCreate"
                :icon="Paperclip"
                @click="pickResumeFileForCreate"
              >
                {{ createForm.uploadedFileName ? '重新选择' : '选择文件' }}
              </el-button>
              <el-button
                v-if="createForm.uploadedFileName"
                size="small"
                type="danger"
                text
                @click="clearCreateUploadedFile"
              >
                清除
              </el-button>
            </div>
          </div>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="createDialogVisible = false">取消</el-button>
        <el-button type="primary" :loading="creatingResume" @click="confirmCreateResume">
          {{ createForm.uploadedFileName ? '创建并交给 AI 解析填充' : '使用默认模板创建' }}
        </el-button>
      </template>
    </el-dialog>

    <!-- ==================== 全功能「预览简历」弹窗 ==================== -->
    <el-dialog
      v-model="previewModalVisible"
      :title="`预览简历 · ${modalTitle}`"
      width="920px"
      top="4vh"
    >
      <div class="space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-2 pb-2.5 border-b border-slate-100">
          <div class="flex items-center gap-1.5 flex-wrap">
            <el-button
              v-for="t in templateOptions"
              :key="t.code"
              size="small"
              :type="modalTemplateCode === t.code ? 'primary' : 'default'"
              @click="
                modalTemplateCode = t.code;
                applyModalStyleChange();
              "
            >
              {{ t.label }}
            </el-button>
            <div class="flex items-center gap-1.5 ml-2">
              <button
                v-for="c in colorPresets"
                :key="c"
                type="button"
                :style="{ background: c }"
                class="w-4 h-4 rounded-full cursor-pointer transition"
                :class="modalThemeColor === c ? 'ring-2 ring-offset-2 ring-blue-600 scale-110' : ''"
                @click="
                  modalThemeColor = c;
                  applyModalStyleChange();
                "
              />
            </div>
          </div>

          <div class="flex items-center gap-1.5">
            <el-button size="small" :type="previewScale === 0.72 ? 'primary' : 'default'" plain @click="previewScale = 0.72">72%</el-button>
            <el-button size="small" :type="previewScale === 0.84 ? 'primary' : 'default'" plain @click="previewScale = 0.84">84%</el-button>
            <el-button size="small" :type="previewScale === 0.96 ? 'primary' : 'default'" plain @click="previewScale = 0.96">96%</el-button>
            <el-button
              size="small"
              type="primary"
              :icon="Printer"
              @click="
                exportResumeFormat('pdf', {
                  title: modalTitle,
                  contentData: modalPreviewContent,
                  templateCode: modalTemplateCode,
                  themeColor: modalThemeColor,
                })
              "
            >
              导出 PDF
            </el-button>
            <el-button
              size="small"
              :icon="Download"
              @click="
                exportResumeFormat('html', {
                  title: modalTitle,
                  contentData: modalPreviewContent,
                  templateCode: modalTemplateCode,
                  themeColor: modalThemeColor,
                })
              "
            >
              HTML
            </el-button>
            <el-button
              size="small"
              :icon="Download"
              @click="
                exportResumeFormat('md', {
                  title: modalTitle,
                  contentData: modalPreviewContent,
                  templateCode: modalTemplateCode,
                  themeColor: modalThemeColor,
                })
              "
            >
              Markdown
            </el-button>
          </div>
        </div>

        <div class="canvas-dots rounded-2xl p-4 flex justify-center overflow-auto max-h-[70vh] border border-slate-200/80">
          <div
            class="relative shrink-0"
            :style="{
              width: `${Math.round(794 * previewScale)}px`,
              height: `${Math.round(1123 * previewScale)}px`,
            }"
          >
            <iframe
              ref="previewFrameRef"
              :srcdoc="modalPreviewHtml"
              :style="{
                transform: `scale(${previewScale})`,
                transformOrigin: 'top left',
              }"
              class="w-[794px] h-[1123px] bg-white shadow-lg rounded-sm border border-slate-200"
            />
          </div>
        </div>
      </div>
    </el-dialog>

    <!-- 左侧弹出：AI 简历助手历史对话抽屉 -->
    <el-drawer
      v-model="chatHistoryDrawerVisible"
      title="历史对话"
      direction="ltr"
      size="340px"
    >
      <div class="h-full flex flex-col gap-3">
        <el-button type="primary" :icon="Plus" class="w-full" :disabled="chatSending" @click="handleCreateChatSession">
          新建对话
        </el-button>

        <div class="flex-1 min-h-0 overflow-y-auto space-y-2 pr-0.5">
          <div
            v-for="s in chatSessions"
            :key="s.id"
            class="group rounded-xl p-3 border transition cursor-pointer"
            :class="
              s.id === activeChatSessionId
                ? 'bg-blue-50/85 border-blue-300 text-blue-900'
                : 'bg-white border-slate-200/80 hover:border-blue-200 hover:bg-slate-50/70'
            "
            @click="handleSwitchChatSession(s)"
          >
            <div class="flex items-start justify-between gap-2">
              <div class="font-semibold text-xs truncate flex-1">{{ s.title }}</div>
              <div class="flex items-center gap-0.5 opacity-80 group-hover:opacity-100 shrink-0" @click.stop>
                <el-button size="small" text type="primary" :icon="EditPen" title="重命名" @click="handleRenameChatSession(s)" />
                <el-button size="small" text type="danger" :icon="Delete" title="删除" @click="handleDeleteChatSession(s)" />
              </div>
            </div>
            <div class="mt-1 flex items-center justify-between text-[11px] text-slate-400">
              <span>{{ Math.max(0, s.messages.length - 1) }} 条记录</span>
              <span class="font-mono">{{ formatHistoryTime(s.updatedAt) }}</span>
            </div>
          </div>
        </div>
      </div>
    </el-drawer>

    <!-- 从项目库导入项目经历弹窗 -->
    <el-dialog v-model="projectImportDialogVisible" title="从项目库导入项目经历" width="560px">
      <div v-if="availableProjects.length === 0" class="py-8 text-center space-y-2">
        <div class="text-sm font-semibold text-slate-700">项目库中还没有项目</div>
        <p class="text-xs text-slate-500">请先在左侧菜单「项目管理」中新建并梳理项目，再回到这里一键导入。</p>
      </div>
      <div v-else class="space-y-2.5 max-h-[55vh] overflow-y-auto pr-1">
        <div
          v-for="proj in availableProjects"
          :key="proj.id"
          class="p-3.5 rounded-xl border border-slate-200/85 hover:border-blue-300 hover:bg-blue-50/30 transition flex items-start justify-between gap-3"
        >
          <div class="min-w-0 space-y-1">
            <div class="flex items-center gap-2 flex-wrap">
              <span class="font-bold text-sm text-slate-900">{{ proj.name }}</span>
              <span v-if="proj.role" class="text-xs text-blue-700 font-medium">{{ proj.role }}</span>
              <span v-if="proj.period" class="text-[11px] font-mono text-slate-400">{{ proj.period }}</span>
            </div>
            <div v-if="proj.techStack" class="text-[11px] text-slate-600 truncate">技术栈：{{ proj.techStack }}</div>
            <div v-if="proj.projectDir" class="text-[11px] font-mono text-blue-600 truncate">📁 {{ proj.projectDir }}</div>
          </div>
          <el-button size="small" type="primary" plain class="shrink-0" @click="importProjectToCurrentResume(proj)">
            导入
          </el-button>
        </div>
      </div>
    </el-dialog>

    <!-- 隐藏打印专用 iframe（用于外侧简历卡片直接点导出 PDF） -->
    <iframe
      ref="hiddenPrintFrameRef"
      :srcdoc="hiddenPrintHtml"
      class="fixed -left-[9999px] top-0 w-[794px] h-[1123px] opacity-0 pointer-events-none"
    />
  </div>
</template>
