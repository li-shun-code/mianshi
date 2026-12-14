<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ArrowLeft,
  ChatDotRound,
  Check,
  Clock,
  Close,
  Cpu,
  Delete,
  Document,
  EditPen,
  FolderOpened,
  Link,
  Notebook,
  Paperclip,
  Plus,
  RefreshLeft,
  Search,
  Top,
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
import { type ResumeContent } from '../utils/resumeTemplates';
import {
  appendProjectNote,
  createProject,
  deleteProject,
  loadProjects,
  markProjectLinkedResume,
  mergeProjectIntoResumeContent,
  updateProject,
  type ProjectRecord,
} from '../utils/projectStore';
import {
  createChatSession,
  deleteChatSession,
  loadChatSessions,
  renameChatSession,
  upsertSessionMessages,
  type ChatMessageRecord,
  type ChatSessionRecord,
} from '../utils/resumeChatHistory';
import ModelSwitcher from '../components/ModelSwitcher.vue';
import ToolActivityTimeline from '../components/ToolActivityTimeline.vue';

const supportedFileExts = ['txt', 'md', 'markdown', 'html', 'htm', 'docx', 'pdf'];

// 视图层级：list（项目卡片列表） / detail（项目学习双栏）
const viewMode = ref<'list' | 'detail'>('list');
const projects = ref<ProjectRecord[]>([]);
const resumes = ref<ResumeSummary[]>([]);
const listSearch = ref('');
const activeProjectId = ref<string | null>(null);
const leftTab = ref<'notes' | 'profile'>('notes');
const editingNotes = ref(false);

const activeProject = computed(() => projects.value.find((p) => p.id === activeProjectId.value) || null);

const filteredProjects = computed(() => {
  const kw = listSearch.value.trim().toLowerCase();
  if (!kw) return projects.value;
  return projects.value.filter(
    (p) =>
      p.name.toLowerCase().includes(kw) ||
      p.role.toLowerCase().includes(kw) ||
      p.techStack.toLowerCase().includes(kw) ||
      p.description.toLowerCase().includes(kw),
  );
});

const resumeTitleMap = computed(() => {
  const map = new Map<number, string>();
  for (const r of resumes.value) {
    map.set(r.id, r.title);
  }
  return map;
});

// 新建项目弹窗
const createDialogVisible = ref(false);
const createForm = ref({
  name: '',
  role: '',
  period: '',
  techStack: '',
  projectDir: '',
  description: '',
});

// 编辑态缓冲对象
const draft = ref({
  name: '',
  role: '',
  period: '',
  techStack: '',
  projectDir: '',
  description: '',
  highlights: [''] as string[],
  businessNotes: '',
});

// 同步到简历弹窗
const syncDialogVisible = ref(false);
const selectedResumeId = ref<number | null>(null);
const syncingResume = ref(false);

// 右侧项目专属 AI 学习助手状态
const initialProjectGreeting: ChatMessageRecord = {
  role: 'assistant',
  content:
    '你好！我是你的 **AI 项目学习助手**。你可以直接和我对话来梳理这个项目：\n- **业务与流程梳理**：例如「帮我梳理这个项目的核心业务链路和角色权限」；\n- **架构与源码深挖**：关联本机项目目录后，直接问我模块职责、核心表结构或关键实现；\n- **面试亮点提炼**：把讨论整理出的业务笔记一键「追加到业务笔记」，并同步到你的简历中。',
};

const chatHistoryDrawerVisible = ref(false);
const chatSessions = ref<ChatSessionRecord[]>([]);
const activeChatSessionId = ref('');
const chatMessages = ref<ChatMessageRecord[]>([{ ...initialProjectGreeting }]);
const chatInput = ref('');
const chatSending = ref(false);
const chatStreaming = ref('');
const chatActivities = ref<string[]>([]);
const chatAttachments = ref<ChatAttachmentInput[]>([]);
const chatScrollRef = ref<HTMLElement | null>(null);
const chatTextareaRef = ref<HTMLTextAreaElement | null>(null);

let unlistenStream: UnlistenFn | null = null;
let unlistenActivity: UnlistenFn | null = null;
let saveTimer: number | null = null;
let isHydrating = false;

const canSendChat = computed(
  () => !chatSending.value && (chatInput.value.trim().length > 0 || chatAttachments.value.length > 0),
);

function chatNamespace(projectId: string): string {
  return `project:${projectId}`;
}

function renderMd(md: string): string {
  return marked.parse(md || '', { async: false }) as string;
}

function basenameOfPath(p: string): string {
  const normalized = p.replace(/\\/g, '/').replace(/\/+$/, '');
  const idx = normalized.lastIndexOf('/');
  return idx >= 0 ? normalized.slice(idx + 1) : normalized;
}

function formatShortTime(iso: string): string {
  if (!iso) return '';
  return iso.replace('T', ' ').slice(0, 16);
}

function scrollChatToBottom() {
  nextTick(() => {
    if (chatScrollRef.value) {
      chatScrollRef.value.scrollTop = chatScrollRef.value.scrollHeight;
    }
  });
}

function autoResizeChatInput() {
  const el = chatTextareaRef.value;
  if (!el) return;
  el.style.height = 'auto';
  el.style.height = `${Math.min(Math.max(el.scrollHeight, 40), 160)}px`;
}

async function refreshResumes() {
  try {
    resumes.value = await tauriApi.listResumes();
  } catch {
    resumes.value = [];
  }
}

function refreshProjects() {
  projects.value = loadProjects();
}

function loadProjectChatHistory(projectId: string) {
  const state = loadChatSessions(chatNamespace(projectId), initialProjectGreeting);
  chatSessions.value = state.sessions;
  activeChatSessionId.value = state.activeSessionId;
  const current = state.sessions.find((s) => s.id === state.activeSessionId) || state.sessions[0];
  chatMessages.value = current ? current.messages.map((m) => ({ ...m })) : [{ ...initialProjectGreeting }];
  chatInput.value = '';
  chatAttachments.value = [];
  chatStreaming.value = '';
  chatActivities.value = [];
  void nextTick(() => {
    autoResizeChatInput();
    scrollChatToBottom();
  });
}

function persistCurrentProjectChat() {
  if (!activeProjectId.value || !activeChatSessionId.value) return;
  const state = upsertSessionMessages(
    chatNamespace(activeProjectId.value),
    activeChatSessionId.value,
    chatMessages.value,
    initialProjectGreeting,
  );
  chatSessions.value = state.sessions;
  activeChatSessionId.value = state.activeSessionId;
}

function hydrateProject(p: ProjectRecord) {
  isHydrating = true;
  if (saveTimer) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  activeProjectId.value = p.id;
  draft.value = {
    name: p.name,
    role: p.role,
    period: p.period,
    techStack: p.techStack,
    projectDir: p.projectDir,
    description: p.description,
    highlights: p.highlights.length ? [...p.highlights] : [''],
    businessNotes: p.businessNotes,
  };
  editingNotes.value = !p.businessNotes.trim();
  loadProjectChatHistory(p.id);
  nextTick(() => {
    isHydrating = false;
  });
}

function openProjectDetail(p: ProjectRecord) {
  hydrateProject(p);
  leftTab.value = 'notes';
  viewMode.value = 'detail';
}

function backToList() {
  if (chatSending.value) {
    ElMessage.warning('AI 助手正在生成中，请先停止当前任务');
    return;
  }
  flushDraftSave();
  refreshProjects();
  viewMode.value = 'list';
}

function flushDraftSave() {
  if (!activeProjectId.value || isHydrating) return;
  if (saveTimer) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  updateProject(activeProjectId.value, {
    name: draft.value.name,
    role: draft.value.role,
    period: draft.value.period,
    techStack: draft.value.techStack,
    projectDir: draft.value.projectDir,
    description: draft.value.description,
    highlights: draft.value.highlights,
    businessNotes: draft.value.businessNotes,
  });
  refreshProjects();
}

watch(
  draft,
  () => {
    if (isHydrating || !activeProjectId.value || viewMode.value !== 'detail') return;
    if (saveTimer) window.clearTimeout(saveTimer);
    saveTimer = window.setTimeout(() => {
      flushDraftSave();
    }, 600);
  },
  { deep: true },
);

function openCreateDialog() {
  createForm.value = {
    name: '',
    role: '',
    period: '',
    techStack: '',
    projectDir: '',
    description: '',
  };
  createDialogVisible.value = true;
}

async function pickDirForCreate() {
  const dir = await tauriApi.pickDirectory();
  if (!dir) return;
  createForm.value.projectDir = dir;
  if (!createForm.value.name.trim()) {
    createForm.value.name = basenameOfPath(dir);
  }
}

async function pickDirForDraft() {
  const dir = await tauriApi.pickDirectory();
  if (!dir) return;
  draft.value.projectDir = dir;
  if (!draft.value.name.trim()) {
    draft.value.name = basenameOfPath(dir);
  }
  ElMessage.success(`已关联目录「${basenameOfPath(dir)}」，可直接和右侧 AI 对话梳理项目`);
}

function confirmCreateProject() {
  if (!createForm.value.name.trim()) {
    ElMessage.warning('请填写项目名称');
    return;
  }
  const created = createProject({
    name: createForm.value.name,
    role: createForm.value.role,
    period: createForm.value.period,
    techStack: createForm.value.techStack,
    projectDir: createForm.value.projectDir,
    description: createForm.value.description,
  });
  createDialogVisible.value = false;
  refreshProjects();
  openProjectDetail(created);
  ElMessage.success(`已创建项目「${created.name}」`);
}

async function handleDeleteProject(p: ProjectRecord) {
  try {
    await ElMessageBox.confirm(`确认删除项目「${p.name}」及其业务学习笔记吗？`, '删除项目', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    deleteProject(p.id);
    if (activeProjectId.value === p.id) {
      activeProjectId.value = null;
      viewMode.value = 'list';
    }
    refreshProjects();
    ElMessage.success('已删除项目');
  } catch {
    // cancelled
  }
}

// 历史对话抽屉操作
function handleCreateChatSession() {
  if (!activeProjectId.value) return;
  if (chatSending.value) {
    ElMessage.warning('AI 正在回复中，请稍候或先停止生成');
    return;
  }
  const state = createChatSession(chatNamespace(activeProjectId.value), initialProjectGreeting);
  chatSessions.value = state.sessions;
  activeChatSessionId.value = state.activeSessionId;
  chatMessages.value = [{ ...initialProjectGreeting }];
  chatHistoryDrawerVisible.value = false;
  scrollChatToBottom();
}

function handleSwitchChatSession(session: ChatSessionRecord) {
  if (chatSending.value) {
    ElMessage.warning('AI 正在回复中，请先停止当前生成再切换对话');
    return;
  }
  activeChatSessionId.value = session.id;
  chatMessages.value = session.messages.map((m) => ({ ...m }));
  chatHistoryDrawerVisible.value = false;
  scrollChatToBottom();
}

async function handleRenameChatSession(session: ChatSessionRecord) {
  if (!activeProjectId.value) return;
  try {
    const { value } = await ElMessageBox.prompt('请输入新的对话标题', '重命名对话', {
      inputValue: session.title,
      confirmButtonText: '保存',
      cancelButtonText: '取消',
    });
    const state = renameChatSession(
      chatNamespace(activeProjectId.value),
      session.id,
      value,
      initialProjectGreeting,
    );
    chatSessions.value = state.sessions;
  } catch {
    // cancelled
  }
}

async function handleDeleteChatSession(session: ChatSessionRecord) {
  if (!activeProjectId.value) return;
  if (chatSending.value && session.id === activeChatSessionId.value) {
    ElMessage.warning('当前对话正在生成中，请先停止后再删除');
    return;
  }
  try {
    await ElMessageBox.confirm(`确认删除对话「${session.title}」吗？`, '删除历史对话', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    const state = deleteChatSession(
      chatNamespace(activeProjectId.value),
      session.id,
      initialProjectGreeting,
    );
    chatSessions.value = state.sessions;
    activeChatSessionId.value = state.activeSessionId;
    const current = state.sessions.find((s) => s.id === state.activeSessionId) || state.sessions[0];
    chatMessages.value = current ? current.messages.map((m) => ({ ...m })) : [{ ...initialProjectGreeting }];
  } catch {
    // cancelled
  }
}

// 业务笔记保存
function appendReplyToBusinessNotes(replyText: string) {
  if (!activeProjectId.value) return;
  flushDraftSave();
  const updated = appendProjectNote(activeProjectId.value, replyText);
  if (updated) {
    isHydrating = true;
    draft.value.businessNotes = updated.businessNotes;
    refreshProjects();
    nextTick(() => {
      isHydrating = false;
    });
    leftTab.value = 'notes';
    editingNotes.value = false;
    ElMessage.success('已追加到左侧业务学习笔记');
  }
}

// 同步到简历
async function openSyncResumeDialog() {
  flushDraftSave();
  await refreshResumes();
  if (!resumes.value.length) {
    ElMessage.warning('还没有可关联的简历，请先在「简历中心」新建一份简历');
    return;
  }
  const linked = activeProject.value?.linkedResumeIds?.[0];
  selectedResumeId.value = resumes.value.some((r) => r.id === linked) ? linked! : resumes.value[0].id;
  syncDialogVisible.value = true;
}

function parseResumeJsonSafe(rawJson: string | undefined): ResumeContent {
  const empty: ResumeContent = {
    basicInfo: { name: '', title: '', yearsOfExp: '', location: '', phone: '', email: '', website: '' },
    summary: '',
    skillGroups: [],
    workExperiences: [],
    projectExperiences: [],
    educations: [],
    certifications: [],
  };
  if (!rawJson) return empty;
  try {
    const parsed = JSON.parse(rawJson) as Partial<ResumeContent>;
    return {
      basicInfo: { ...empty.basicInfo, ...(parsed.basicInfo || {}) },
      summary: parsed.summary || '',
      skillGroups: Array.isArray(parsed.skillGroups) ? parsed.skillGroups : [],
      workExperiences: Array.isArray(parsed.workExperiences) ? parsed.workExperiences : [],
      projectExperiences: Array.isArray(parsed.projectExperiences) ? parsed.projectExperiences : [],
      educations: Array.isArray(parsed.educations) ? parsed.educations : [],
      certifications: Array.isArray(parsed.certifications) ? parsed.certifications : [],
    };
  } catch {
    return empty;
  }
}

async function confirmSyncToResume() {
  if (!activeProjectId.value || !selectedResumeId.value) return;
  const targetResume = resumes.value.find((r) => r.id === selectedResumeId.value);
  const currentProject = projects.value.find((p) => p.id === activeProjectId.value);
  if (!targetResume || !currentProject) return;

  syncingResume.value = true;
  try {
    const existingContent = parseResumeJsonSafe(targetResume.versions[0]?.contentJson);
    const mergedContent = mergeProjectIntoResumeContent(existingContent, currentProject);
    await tauriApi.saveResumeVersion({
      resumeId: targetResume.id,
      title: targetResume.title,
      targetRole: targetResume.targetRole,
      targetJd: targetResume.targetJd,
      templateCode: targetResume.templateCode,
      themeColor: targetResume.themeColor,
      versionTag: '',
      changeSummary: `从项目管理同步项目「${currentProject.name}」`,
      sourceType: 'MANUAL_SAVE',
      contentJson: JSON.stringify(mergedContent),
      createNewVersion: false,
    });
    markProjectLinkedResume(currentProject.id, targetResume.id);
    refreshProjects();
    await refreshResumes();
    syncDialogVisible.value = false;
    ElMessage.success(`已同步到简历「${targetResume.title}」的项目经历中`);
  } catch (e: unknown) {
    ElMessage.error(`同步简历失败：${String(e)}`);
  } finally {
    syncingResume.value = false;
  }
}

// AI 对话逻辑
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
      ElMessage.success(`已添加参考文件「${fname}」`);
    } catch (e: unknown) {
      ElMessage.error(`${fname}: ${String(e)}`);
    }
  }
}

function removeChatAttachment(idx: number) {
  chatAttachments.value.splice(idx, 1);
}

async function stopProjectChat() {
  await tauriApi.cancelAiStream('resume-chat');
}

async function retryLastChat() {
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
  await sendProjectChat(lastUser.content);
}

async function sendProjectChat(presetText?: string) {
  if (!activeProjectId.value || chatSending.value) return;
  const msg = (presetText ?? chatInput.value).trim();
  const pendingAtts = [...chatAttachments.value];
  if (!msg && pendingAtts.length === 0) return;

  const finalMsg = msg || '请结合我上传的文档和关联的项目目录，帮我梳理这个项目的核心业务与架构。';
  const dir = draft.value.projectDir.trim();
  const dirsSnapshot = dir ? [dir] : [];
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
  persistCurrentProjectChat();

  if (!presetText) {
    chatInput.value = '';
    void nextTick(() => autoResizeChatInput());
  }
  chatAttachments.value = [];
  chatSending.value = true;
  chatStreaming.value = '';
  chatActivities.value = [];
  scrollChatToBottom();

  const projectContextSummary = [
    `【当前学习项目档案】`,
    `- 项目名称：${draft.value.name || '未命名项目'}`,
    `- 担任角色：${draft.value.role || '未填写'}`,
    `- 起止时间：${draft.value.period || '未填写'}`,
    `- 技术栈：${draft.value.techStack || '未填写'}`,
    `- 项目背景：${draft.value.description || '未填写'}`,
    `- 已有亮点：${draft.value.highlights.filter((x) => x.trim()).join('；') || '暂无'}`,
    draft.value.businessNotes.trim()
      ? `- 已有业务学习笔记：\n${draft.value.businessNotes.slice(0, 4000)}`
      : '',
    `\n请以资深技术导师身份，围绕本项目帮我梳理业务流程、系统架构、源码细节或面试深挖问答（本次是项目业务学习对话，无需输出 resume_json 代码块）。`,
  ]
    .filter(Boolean)
    .join('\n');

  try {
    const res = await tauriApi.resumeChatRefine({
      resumeJson: JSON.stringify({
        projectExperiences: [
          {
            name: draft.value.name,
            role: draft.value.role,
            period: draft.value.period,
            techStack: draft.value.techStack,
            projectDir: draft.value.projectDir,
            description: draft.value.description,
            highlights: draft.value.highlights.filter((x) => x.trim()),
          },
        ],
      }),
      targetRole: draft.value.role || '项目架构与业务学习',
      history,
      userMessage: finalMsg,
      projectContext: projectContextSummary,
      projectPaths: dirsSnapshot,
      attachments: pendingAtts.length ? pendingAtts : null,
    });

    chatMessages.value.push({
      role: 'assistant',
      content: res.reply,
      activities: chatActivities.value.length ? [...chatActivities.value] : undefined,
    });
    persistCurrentProjectChat();
    scrollChatToBottom();
  } catch (e: unknown) {
    if (isStreamCancelled(e)) {
      chatMessages.value.push({
        role: 'assistant',
        content: chatStreaming.value.trim() || '（已手动停止生成）',
        activities: chatActivities.value.length ? [...chatActivities.value] : undefined,
        cancelled: true,
      });
      persistCurrentProjectChat();
      scrollChatToBottom();
    } else {
      ElMessage.error(String(e));
    }
  } finally {
    chatSending.value = false;
    chatStreaming.value = '';
  }
}

function handleChatKeydown(e: KeyboardEvent) {
  if (e.isComposing) return;
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    if (canSendChat.value) {
      void sendProjectChat();
    }
  }
}

onMounted(async () => {
  refreshProjects();
  await refreshResumes();
  unlistenStream = await tauriApi.onResumeChatStream((payload) => {
    if (chatSending.value) {
      chatStreaming.value += payload.delta;
      scrollChatToBottom();
    }
  });
  unlistenActivity = await tauriApi.onResumeChatActivity((payload) => {
    if (chatSending.value) {
      chatActivities.value.push(payload.delta);
      if (chatActivities.value.length > 24) {
        chatActivities.value.shift();
      }
      scrollChatToBottom();
    }
  });
});

onBeforeUnmount(() => {
  flushDraftSave();
  unlistenStream?.();
  unlistenActivity?.();
});
</script>

<template>
  <div class="h-full flex flex-col gap-3 min-h-0" :class="viewMode === 'list' ? 'p-6' : 'p-3'">
    <!-- ==================== 一级页面：项目卡片列表 ==================== -->
    <template v-if="viewMode === 'list'">
      <div class="app-card px-5 py-4 flex flex-wrap items-center justify-between gap-3 shrink-0">
        <div>
          <h1 class="text-2xl font-bold text-slate-900">项目管理</h1>
          <p class="text-xs text-slate-500 mt-1">
            共 {{ projects.length }} 个项目 · 通过与 AI 对话梳理业务与架构，并一键关联同步到简历
          </p>
        </div>

        <div class="flex items-center gap-2.5">
          <el-input
            v-model="listSearch"
            placeholder="搜索项目名称、角色或技术栈..."
            :prefix-icon="Search"
            clearable
            style="width: 240px"
          />
          <el-button type="primary" :icon="Plus" @click="openCreateDialog">新建项目</el-button>
        </div>
      </div>

      <div class="flex-1 min-h-0 overflow-y-auto pr-1">
        <div v-if="filteredProjects.length === 0" class="app-card p-12 text-center space-y-3">
          <div class="w-12 h-12 rounded-2xl bg-blue-50 text-blue-600 flex items-center justify-center mx-auto">
            <Notebook class="w-6 h-6" />
          </div>
          <div class="text-sm font-semibold text-slate-800">
            {{ projects.length === 0 ? '还没有管理中的项目' : '没有匹配关键词的项目' }}
          </div>
          <p class="text-xs text-slate-500 max-w-md mx-auto leading-6">
            {{
              projects.length === 0
                ? '点击右上角「新建项目」，关联本机代码目录后，即可在详情页与 AI 对话梳理业务、沉淀笔记，并一键同步到简历。'
                : '请尝试调整筛选关键词。'
            }}
          </p>
          <el-button v-if="projects.length === 0" type="primary" :icon="Plus" @click="openCreateDialog">
            新建第一个项目
          </el-button>
        </div>

        <div v-else class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4 pb-2">
          <div
            v-for="p in filteredProjects"
            :key="p.id"
            class="app-card app-card-hover p-5 flex flex-col justify-between gap-4 cursor-pointer"
            @click="openProjectDetail(p)"
          >
            <div class="space-y-2.5">
              <div class="flex items-start justify-between gap-2">
                <div class="min-w-0">
                  <div class="font-bold text-base text-slate-900 truncate">{{ p.name }}</div>
                  <div class="text-xs text-blue-700 font-medium mt-0.5 truncate">
                    {{ p.role || '未填写担任角色' }}
                    <span v-if="p.period" class="text-slate-400 font-normal ml-1.5">· {{ p.period }}</span>
                  </div>
                </div>
                <span
                  v-if="p.linkedResumeIds.length"
                  class="px-2 py-0.5 rounded-full text-[11px] font-medium bg-blue-50 text-blue-700 border border-blue-200/80 shrink-0"
                >
                  已关联 {{ p.linkedResumeIds.length }} 份简历
                </span>
              </div>

              <p class="text-xs text-slate-600 leading-5 line-clamp-2 min-h-[40px]">
                {{ p.description || '点击进入项目学习工作台，通过与 AI 对话梳理项目业务与架构要点...' }}
              </p>

              <div v-if="p.techStack" class="flex flex-wrap gap-1.5">
                <span
                  v-for="tag in p.techStack.split(/[/,，、]/).map((s) => s.trim()).filter(Boolean).slice(0, 5)"
                  :key="tag"
                  class="px-2 py-0.5 rounded-md bg-slate-100 text-slate-700 text-[11px]"
                >
                  {{ tag }}
                </span>
              </div>

              <div class="flex items-center gap-1.5 text-[11px] text-slate-500 pt-1">
                <FolderOpened class="w-3.5 h-3.5 shrink-0" :class="p.projectDir ? 'text-blue-600' : 'text-slate-400'" />
                <span class="truncate font-mono" :title="p.projectDir">
                  {{ p.projectDir || '未关联本机目录' }}
                </span>
              </div>
            </div>

            <div class="flex items-center justify-between gap-2 pt-3 border-t border-slate-100" @click.stop>
              <span class="text-[11px] font-mono text-slate-400">{{ formatShortTime(p.updatedAt) }}</span>
              <div class="flex items-center gap-1.5">
                <el-button size="small" type="primary" plain :icon="ChatDotRound" @click="openProjectDetail(p)">
                  进入学习
                </el-button>
                <el-button size="small" type="danger" text :icon="Delete" @click="handleDeleteProject(p)" />
              </div>
            </div>
          </div>
        </div>
      </div>
    </template>

    <!-- ==================== 二级页面：项目学习双栏工作台 ==================== -->
    <template v-else-if="activeProject">
      <div class="app-card px-4 py-2.5 flex flex-wrap items-center justify-between gap-2.5 shrink-0">
        <div class="flex items-center gap-2.5 min-w-0">
          <el-button size="small" :icon="ArrowLeft" @click="backToList">返回项目列表</el-button>
          <div class="h-4 w-px bg-slate-200" />
          <div class="min-w-0 flex items-center gap-2 flex-wrap">
            <span class="font-bold text-sm text-slate-900 truncate max-w-[260px]">{{ draft.name || '未命名项目' }}</span>
            <span v-if="draft.role" class="text-xs text-blue-700 font-medium">{{ draft.role }}</span>
            <span
              v-for="rid in activeProject.linkedResumeIds"
              :key="rid"
              class="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] bg-blue-50 text-blue-700 border border-blue-200/80"
            >
              <Document class="w-3 h-3" />
              {{ resumeTitleMap.get(rid) || `简历 #${rid}` }}
            </span>
          </div>
        </div>

        <div class="flex items-center gap-2">
          <el-button size="small" type="primary" :icon="Link" @click="openSyncResumeDialog">
            同步到简历
          </el-button>
        </div>
      </div>

      <div class="grid grid-cols-1 lg:grid-cols-12 gap-4 flex-1 min-h-0 overflow-hidden">
        <!-- 左侧：业务学习笔记 + 项目档案 -->
        <div class="lg:col-span-7 app-card p-4 flex flex-col gap-3 min-h-0 overflow-hidden">
          <div class="flex items-center justify-between gap-2 pb-2.5 border-b border-slate-100 shrink-0">
            <div class="flex items-center gap-1 bg-slate-100/85 p-1 rounded-xl">
              <button
                type="button"
                class="px-3 py-1.5 rounded-lg text-xs font-semibold transition cursor-pointer flex items-center gap-1.5"
                :class="leftTab === 'notes' ? 'bg-white text-blue-700 shadow-sm' : 'text-slate-600 hover:text-slate-900'"
                @click="leftTab = 'notes'"
              >
                <Notebook class="w-3.5 h-3.5" />
                业务学习笔记
              </button>
              <button
                type="button"
                class="px-3 py-1.5 rounded-lg text-xs font-semibold transition cursor-pointer flex items-center gap-1.5"
                :class="leftTab === 'profile' ? 'bg-white text-blue-700 shadow-sm' : 'text-slate-600 hover:text-slate-900'"
                @click="leftTab = 'profile'"
              >
                <EditPen class="w-3.5 h-3.5" />
                项目档案与亮点
              </button>
            </div>

            <div class="flex items-center gap-1.5">
              <el-button
                v-if="leftTab === 'notes'"
                size="small"
                :type="editingNotes ? 'primary' : 'default'"
                :plain="editingNotes"
                :icon="editingNotes ? Check : EditPen"
                @click="editingNotes = !editingNotes"
              >
                {{ editingNotes ? '完成编辑' : '编辑笔记' }}
              </el-button>
              <el-button size="small" plain :icon="FolderOpened" @click="pickDirForDraft">
                {{ draft.projectDir ? '更换目录' : '关联本机目录' }}
              </el-button>
            </div>
          </div>

          <!-- 目录条 -->
          <div
            class="px-3 py-2 rounded-xl border text-xs flex items-center justify-between gap-2 shrink-0"
            :class="draft.projectDir ? 'bg-blue-50/70 border-blue-200/80 text-blue-800' : 'bg-slate-50 border-dashed border-slate-300 text-slate-500'"
          >
            <div class="flex items-center gap-2 min-w-0">
              <FolderOpened class="w-3.5 h-3.5 shrink-0" :class="draft.projectDir ? 'text-blue-600' : 'text-slate-400'" />
              <span class="truncate font-mono text-[11px]" :title="draft.projectDir">
                {{ draft.projectDir || '未关联本机项目目录（关联后可在右侧直接让 AI 读源码梳理业务）' }}
              </span>
            </div>
            <el-button v-if="draft.projectDir" size="small" text type="info" @click="draft.projectDir = ''">
              解绑
            </el-button>
          </div>

          <!-- Tab 1: 业务学习笔记 -->
          <div v-if="leftTab === 'notes'" class="flex-1 min-h-0 overflow-y-auto pr-1">
            <el-input
              v-if="editingNotes"
              v-model="draft.businessNotes"
              type="textarea"
              :autosize="{ minRows: 16, maxRows: 40 }"
              placeholder="记录由 AI 梳理出的业务背景、核心业务流程、系统架构、技术难点与高频面试问答（支持 Markdown）..."
            />
            <div
              v-else-if="draft.businessNotes.trim()"
              class="rounded-2xl bg-white border border-slate-200/80 p-5 md-body text-sm leading-7"
              v-html="renderMd(draft.businessNotes)"
            />
            <div v-else class="rounded-2xl border border-dashed border-slate-200 bg-slate-50/50 p-10 text-center space-y-2">
              <div class="text-sm font-semibold text-slate-700">还没有沉淀业务学习笔记</div>
              <p class="text-xs text-slate-500">
                在右侧直接向 AI 提问（例如「帮我梳理核心业务流程与模块划分」），收到回复后点击「追加到业务笔记」即可保存。
              </p>
            </div>
          </div>

          <!-- Tab 2: 项目档案与亮点（同步到简历的数据源） -->
          <div v-else class="flex-1 min-h-0 overflow-y-auto space-y-3 pr-1 text-xs">
            <div class="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
              <div class="space-y-1">
                <label class="text-[11px] font-medium text-slate-500">项目名称</label>
                <el-input v-model="draft.name" size="small" placeholder="项目名称" />
              </div>
              <div class="space-y-1">
                <label class="text-[11px] font-medium text-slate-500">担任角色</label>
                <el-input v-model="draft.role" size="small" placeholder="例如：核心开发 / 负责人" />
              </div>
              <div class="space-y-1">
                <label class="text-[11px] font-medium text-slate-500">起止时间</label>
                <el-input v-model="draft.period" size="small" placeholder="例如：2025.03 - 2026.02" />
              </div>
            </div>

            <div class="space-y-1">
              <label class="text-[11px] font-medium text-slate-500">技术栈</label>
              <el-input v-model="draft.techStack" size="small" placeholder="例如：Java 21 / Spring Boot / Redis / MySQL" />
            </div>

            <div class="space-y-1">
              <label class="text-[11px] font-medium text-slate-500">项目背景与定位</label>
              <el-input
                v-model="draft.description"
                type="textarea"
                :autosize="{ minRows: 3, maxRows: 8 }"
                size="small"
                placeholder="简要描述项目的业务目标、用户规模与核心定位..."
              />
            </div>

            <div class="space-y-2">
              <div class="flex items-center justify-between">
                <label class="text-[11px] font-medium text-slate-500">STAR 核心亮点（同步到简历时自动带入）</label>
                <el-button size="small" type="primary" text :icon="Plus" @click="draft.highlights.push('')">
                  添加亮点
                </el-button>
              </div>
              <div v-for="(_, idx) in draft.highlights" :key="idx" class="flex items-start gap-1.5">
                <el-input
                  v-model="draft.highlights[idx]"
                  type="textarea"
                  :autosize="{ minRows: 2, maxRows: 6 }"
                  size="small"
                  placeholder="描述你解决的关键问题、技术方案与量化结果..."
                  class="flex-1"
                />
                <el-button
                  v-if="draft.highlights.length > 1"
                  size="small"
                  type="danger"
                  text
                  :icon="Delete"
                  @click="draft.highlights.splice(idx, 1)"
                />
              </div>
            </div>
          </div>
        </div>

        <!-- 右侧：纯对话式 AI 项目学习助手 -->
        <div class="lg:col-span-5 app-card p-4 flex flex-col gap-3 min-h-0 overflow-hidden">
          <div class="flex items-center justify-between gap-2 pb-2.5 border-b border-slate-100 shrink-0">
            <div class="flex items-center gap-2.5 min-w-0 flex-1">
              <div class="w-8 h-8 rounded-xl bg-gradient-to-br from-blue-600 to-sky-500 text-white flex items-center justify-center shrink-0 shadow-sm">
                <ChatDotRound class="w-4 h-4" />
              </div>
              <div class="min-w-0">
                <div class="text-sm font-bold text-slate-900 truncate">AI 项目学习助手</div>
                <div class="text-[11px] text-slate-500 truncate">通过对话梳理业务、源码架构与面试亮点</div>
              </div>
            </div>

            <el-button size="small" plain :icon="Clock" @click="chatHistoryDrawerVisible = true">
              历史对话 ({{ chatSessions.length }})
            </el-button>
          </div>

          <div
            v-if="draft.projectDir.trim()"
            class="px-3 py-1.5 rounded-xl bg-blue-50/75 border border-blue-100 text-[11px] text-blue-800 flex items-center gap-1.5 shrink-0"
          >
            <Cpu class="w-3.5 h-3.5 text-blue-600 shrink-0" />
            <span class="truncate">对话时 AI 可自动只读查阅项目目录：{{ basenameOfPath(draft.projectDir) }}</span>
          </div>

          <div ref="chatScrollRef" class="flex-1 min-h-0 overflow-y-auto space-y-3 pr-1">
            <div
              v-for="(m, idx) in chatMessages"
              :key="idx"
              class="flex flex-col"
              :class="m.role === 'user' ? 'items-end' : 'items-start'"
            >
              <div
                class="max-w-[92%] rounded-2xl px-4 py-3 text-[13px] leading-relaxed"
                :class="
                  m.role === 'user'
                    ? 'bg-blue-600 text-white rounded-br-md shadow-sm'
                    : 'bg-slate-50/90 border border-slate-200/80 text-slate-800 rounded-bl-md'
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
                <div v-else class="md-body text-[13px]" v-html="renderMd(m.content)" />

                <div v-if="m.cancelled" class="mt-1.5 text-[10px] text-amber-600">（本次回复已手动停止）</div>

                <div
                  v-if="m.role === 'assistant' && idx > 0 && m.content.trim()"
                  class="mt-2.5 pt-2 border-t border-slate-200/75 flex items-center justify-end"
                >
                  <el-button size="small" type="primary" plain :icon="Notebook" @click="appendReplyToBusinessNotes(m.content)">
                    追加到业务笔记
                  </el-button>
                </div>
              </div>
            </div>

            <div v-if="chatSending" class="flex flex-col items-start">
              <div class="max-w-[92%] min-w-[200px] rounded-2xl rounded-bl-md px-4 py-3 text-[13px] bg-white border border-slate-200/90 shadow-2xs text-slate-800 space-y-2.5">
                <ToolActivityTimeline v-if="chatActivities.length > 0" :activities="chatActivities" :running="true" />
                <div v-if="!chatStreaming && chatActivities.length === 0" class="flex items-center gap-2 text-slate-500 py-0.5">
                  <span class="typing-dots"><span /><span /><span /></span>
                  <span>正在梳理项目上下文...</span>
                </div>
                <div v-if="chatStreaming" class="md-body text-[13px]" v-html="renderMd(chatStreaming)" />
              </div>
            </div>
          </div>

          <div class="pt-1 shrink-0">
            <div class="rounded-2xl border border-slate-200/90 bg-slate-50/60 shadow-sm focus-within:bg-white focus-within:border-blue-400 focus-within:ring-2 focus-within:ring-blue-100/80 transition-all px-3.5 pt-2.5 pb-2">
              <div v-if="chatAttachments.length" class="flex flex-wrap gap-1.5 mb-2">
                <span
                  v-for="(att, idx) in chatAttachments"
                  :key="'patt-' + idx"
                  class="inline-flex items-center gap-1 pl-2 pr-1 py-0.5 rounded-full text-[11px] bg-white border border-slate-200 text-slate-700 max-w-[200px]"
                >
                  <span class="truncate">📎 {{ att.name }}</span>
                  <button
                    type="button"
                    class="w-4 h-4 rounded-full hover:bg-slate-100 flex items-center justify-center text-slate-400 hover:text-slate-700 cursor-pointer shrink-0"
                    @click="removeChatAttachment(idx)"
                  >
                    <Close class="w-2.5 h-2.5" />
                  </button>
                </span>
              </div>

              <textarea
                ref="chatTextareaRef"
                v-model="chatInput"
                rows="1"
                class="w-full min-h-[42px] max-h-[160px] overflow-y-auto resize-none border-0 outline-none bg-transparent text-[13px] leading-6 text-slate-800 placeholder:text-slate-400 disabled:opacity-60"
                placeholder="让 AI 梳理核心业务流程、系统架构、模块职责，或提炼面试亮点..."
                :disabled="chatSending"
                @input="autoResizeChatInput"
                @keydown="handleChatKeydown"
              />

              <div class="flex items-center justify-between gap-2 pt-1.5 mt-1 border-t border-slate-100/80">
                <div class="flex items-center gap-1 min-w-0">
                  <ModelSwitcher :disabled="chatSending" placement="top-start" compact />
                  <el-tooltip content="上传参考文档（需求文档 / 设计稿 / 笔记）" placement="top">
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-slate-500 hover:text-blue-600 hover:bg-blue-50 transition cursor-pointer disabled:opacity-40"
                      :disabled="chatSending"
                      @click="pickFilesForChat"
                    >
                      <Paperclip class="w-4 h-4" />
                    </button>
                  </el-tooltip>
                  <el-tooltip v-if="!chatSending && chatMessages.some((m) => m.role === 'user')" content="重试上一轮" placement="top">
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-slate-500 hover:text-blue-600 hover:bg-blue-50 transition cursor-pointer"
                      @click="retryLastChat"
                    >
                      <RefreshLeft class="w-4 h-4" />
                    </button>
                  </el-tooltip>
                </div>

                <div class="flex items-center gap-2">
                  <span class="hidden xl:inline text-[10px] text-slate-400 select-none">Enter 发送 · Shift+Enter 换行</span>
                  <el-tooltip v-if="chatSending" content="停止生成" placement="top">
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full bg-slate-800 hover:bg-rose-600 text-white flex items-center justify-center transition shadow-sm cursor-pointer"
                      @click="stopProjectChat"
                    >
                      <span class="w-2.5 h-2.5 rounded-[2px] bg-white" />
                    </button>
                  </el-tooltip>
                  <el-tooltip v-else content="发送消息" placement="top">
                    <button
                      type="button"
                      class="w-8 h-8 rounded-full flex items-center justify-center transition cursor-pointer"
                      :class="canSendChat ? 'bg-blue-600 hover:bg-blue-700 text-white shadow-sm' : 'bg-slate-200/90 text-slate-400 cursor-not-allowed'"
                      :disabled="!canSendChat"
                      @click="() => sendProjectChat()"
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

    <!-- 左侧历史对话抽屉 -->
    <el-drawer
      v-model="chatHistoryDrawerVisible"
      title="项目学习历史对话"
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
              <span class="font-mono">{{ formatShortTime(s.updatedAt) }}</span>
            </div>
          </div>
        </div>
      </div>
    </el-drawer>

    <!-- 新建项目弹窗 -->
    <el-dialog v-model="createDialogVisible" title="新建项目" width="520px" :close-on-click-modal="false">
      <el-form label-position="top">
        <div class="grid grid-cols-2 gap-3">
          <el-form-item label="项目名称">
            <el-input v-model="createForm.name" placeholder="例如：算控智擎 AI 运维平台" />
          </el-form-item>
          <el-form-item label="担任角色">
            <el-input v-model="createForm.role" placeholder="例如：后端架构师 / 负责人" />
          </el-form-item>
        </div>
        <div class="grid grid-cols-2 gap-3">
          <el-form-item label="起止时间">
            <el-input v-model="createForm.period" placeholder="例如：2025.06 - 2026.12" />
          </el-form-item>
          <el-form-item label="核心技术栈">
            <el-input v-model="createForm.techStack" placeholder="Spring Boot / Vue 3 / MySQL" />
          </el-form-item>
        </div>
        <el-form-item label="关联本机代码目录（可选）">
          <div class="w-full flex items-center gap-2">
            <el-input v-model="createForm.projectDir" placeholder="选择目录后，AI 对话可直接查阅源码梳理业务" readonly class="flex-1" />
            <el-button :icon="FolderOpened" @click="pickDirForCreate">选择目录</el-button>
          </div>
        </el-form-item>
        <el-form-item label="项目简介（可选）">
          <el-input v-model="createForm.description" type="textarea" :rows="3" placeholder="简述业务背景或待学习梳理的方向..." />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="createDialogVisible = false">取消</el-button>
        <el-button type="primary" @click="confirmCreateProject">创建项目</el-button>
      </template>
    </el-dialog>

    <!-- 同步到简历弹窗 -->
    <el-dialog v-model="syncDialogVisible" title="同步项目到简历" width="460px">
      <div class="space-y-3">
        <p class="text-xs text-slate-600 leading-5">
          将当前项目的名称、角色、时间、技术栈、本机目录、背景与 STAR 亮点同步到所选简历的「项目经历」中（同名或同目录将自动更新，不会重复添加）。
        </p>
        <el-select v-model="selectedResumeId" placeholder="请选择目标简历" class="w-full">
          <el-option
            v-for="r in resumes"
            :key="r.id"
            :label="`${r.title}（${r.targetRole || '未设岗位'} · v${r.currentVersionNo}）`"
            :value="r.id"
          />
        </el-select>
      </div>
      <template #footer>
        <el-button @click="syncDialogVisible = false">取消</el-button>
        <el-button type="primary" :loading="syncingResume" :disabled="!selectedResumeId" @click="confirmSyncToResume">
          确认同步到简历
        </el-button>
      </template>
    </el-dialog>
  </div>
</template>
