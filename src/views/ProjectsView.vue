<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  Brush,
  ChatDotRound,
  Check,
  Clock,
  Close,
  Cpu,
  Delete,
  Document,
  DocumentCopy,
  Download,
  EditPen,
  Expand,
  Fold,
  Folder,
  FolderAdd,
  FolderOpened,
  FullScreen,
  Grid,
  Link,
  List,
  Notebook,
  Paperclip,
  Plus,
  Reading,
  RefreshLeft,
  Search,
  Share,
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
  addProjectLearningSummary,
  applyProjectAiActions,
  buildLearningAnchorText,
  createProject,
  createProjectDirectory,
  createProjectDoc,
  deleteLearningOutlineNode,
  deleteProject,
  deleteProjectDirectory,
  deleteProjectDoc,
  exportProjectDocsToMarkdown,
  formatDocFullPath,
  listProjectDocGroups,
  loadProjects,
  markProjectLinkedResume,
  mergeProjectIntoResumeContent,
  renameProjectDirectory,
  renameProjectDocGroup,
  restoreProjectDocSnapshot,
  revertProjectChangeBatch,
  setLearningOutlineNodeStatus,
  updateProject,
  updateProjectDoc,
  upsertProjectLearningOutline,
  type LearningNodeStatus,
  type ProjectChangeBatch,
  type ProjectDocRecord,
  type ProjectDocSnapshot,
  type ProjectRecord,
  type ProjectWorkspaceAction,
} from '../utils/projectStore';
import {
  createChatSession,
  deleteChatSession,
  loadChatSessions,
  renameChatSession,
  updateSessionCompaction,
  upsertSessionMessages,
  type ChatMessageRecord,
  type ChatSessionRecord,
} from '../utils/resumeChatHistory';
import { parseWorkspaceReply, splitStreamingWorkspaceReply } from '../utils/projectAiActions';
import {
  buildLocalCompactionSummary,
  computeContextUsage,
  formatTokenCount,
  KEEP_RECENT_MESSAGES,
  selectActiveMessages,
} from '../utils/chatContextCompactor';
import CollapsibleAiMessage from '../components/CollapsibleAiMessage.vue';
import MarkdownWithMermaid from '../components/MarkdownWithMermaid.vue';
import ModelSwitcher from '../components/ModelSwitcher.vue';
import ToolActivityTimeline from '../components/ToolActivityTimeline.vue';
import { useStealthStore } from '../utils/stealthStore';

const { t, isStudyMode } = useStealthStore();

const supportedFileExts = ['txt', 'md', 'markdown', 'html', 'htm', 'docx', 'pdf'];

const FLOWCHART_TEMPLATE = [
  '```mermaid',
  'flowchart TD',
  '  A[用户发起请求] --> B{参数与权限校验}',
  '  B -- 通过 --> C[核心业务处理]',
  '  B -- 失败 --> D[返回错误提示]',
  '  C --> E[(写入业务数据库)]',
  '  E --> F[发送异步事件 / 返回结果]',
  '```',
].join('\n');

const ER_DIAGRAM_TEMPLATE = [
  '```mermaid',
  'erDiagram',
  '  ORDER ||--o{ ORDER_ITEM : contains',
  '  ORDER {',
  '    bigint id PK',
  '    varchar order_no UK',
  '    bigint user_id',
  '    decimal total_amount',
  '    varchar status',
  '    datetime created_at',
  '  }',
  '  ORDER_ITEM {',
  '    bigint id PK',
  '    bigint order_id FK',
  '    bigint sku_id',
  '    int quantity',
  '    decimal unit_price',
  '  }',
  '```',
].join('\n');

// 视图层级：list（项目卡片列表） / detail（最多两栏大阅读区工作台）
const viewMode = ref<'list' | 'detail'>('list');
const projects = ref<ProjectRecord[]>([]);
const resumes = ref<ResumeSummary[]>([]);
const listSearch = ref('');
const activeProjectId = ref<string | null>(null);
const leftTab = ref<'notes' | 'profile'>('notes');
const editingDoc = ref(false);

// 最多两栏布局控制：默认「目录/大纲/学习 + 超宽正文」，AI 助手按需一键呼出（打开 AI 时自动收起目录）
const docTreeOpen = ref(true);
const sidebarMode = ref<'files' | 'outline' | 'learning'>('files');
const aiPanelOpen = ref(false);
const focusReading = ref(false);
const readingFontSize = ref<'normal' | 'large'>('normal');
const readingProgress = ref(0);
const docScrollRef = ref<HTMLElement | null>(null);

const VISUAL_STUDY_CHIPS = [
  { label: '思维导图梳理', prompt: '请用 ```markmap 交互式思维导图帮我梳理当前主题的知识体系与核心脉络。' },
  { label: '架构与数据流图', prompt: '请用 ```mermaid 流程图/架构图直观拆解核心业务链路与组件交互。' },
  { label: '对比图表', prompt: '请用 ```echarts 图表对比关键技术方案的优缺点、性能或适用场景。' },
  { label: '分步拆解', prompt: '请用 ```study_steps 分步交互卡片带我一步步理解核心实现原理。' },
  { label: '随堂测验', prompt: '请出 2-3 道 ```study_quiz 随堂检验题考察我对当前内容的掌握程度，并在最后给出阶段小结。' },
];
const activeOutlineIndex = ref<number>(0);
const collapsedOutlineMap = ref<Record<number, boolean>>({});

interface OutlineHeading {
  index: number;
  id: string;
  level: number;
  text: string;
  hasChildren: boolean;
  parentIndex: number;
}

const outlineHeadings = computed<OutlineHeading[]>(() => {
  const src = activeDocContent.value || '';
  const lines = src.split(/\r?\n/);
  const raw: Array<{ level: number; text: string }> = [];
  let inFence = false;
  let fenceChar = '';

  for (const line of lines) {
    const trimmed = line.trim();
    const fenceMatch = trimmed.match(/^(`{3,}|~{3,})/);
    if (fenceMatch) {
      const ch = fenceMatch[1][0];
      if (!inFence) {
        inFence = true;
        fenceChar = ch;
      } else if (ch === fenceChar) {
        inFence = false;
        fenceChar = '';
      }
      continue;
    }
    if (inFence) continue;
    const hMatch = line.match(/^\s{0,3}(#{1,6})\s+(.+?)\s*#*\s*$/);
    if (hMatch) {
      const level = hMatch[1].length;
      const cleanText = hMatch[2]
        .replace(/`([^`]+)`/g, '$1')
        .replace(/\*\*([^*]+)\*\*/g, '$1')
        .replace(/\*([^*]+)\*/g, '$1')
        .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
        .trim();
      if (cleanText) {
        raw.push({ level, text: cleanText });
      }
    }
  }

  const stack: Array<{ index: number; level: number }> = [];
  const items: OutlineHeading[] = raw.map((h, index) => {
    while (stack.length > 0 && stack[stack.length - 1].level >= h.level) {
      stack.pop();
    }
    const parentIndex = stack.length > 0 ? stack[stack.length - 1].index : -1;
    stack.push({ index, level: h.level });
    return {
      index,
      id: `proj-heading-${index}`,
      level: h.level,
      text: h.text,
      hasChildren: false,
      parentIndex,
    };
  });

  for (const item of items) {
    if (item.parentIndex >= 0 && items[item.parentIndex]) {
      items[item.parentIndex].hasChildren = true;
    }
  }
  return items;
});

const minOutlineLevel = computed(() => {
  if (!outlineHeadings.value.length) return 1;
  return Math.min(...outlineHeadings.value.map((h) => h.level));
});

const visibleOutlineHeadings = computed(() => {
  const all = outlineHeadings.value;
  return all.filter((item) => {
    let p = item.parentIndex;
    while (p >= 0) {
      if (collapsedOutlineMap.value[p]) return false;
      p = all[p]?.parentIndex ?? -1;
    }
    return true;
  });
});

const allOutlineCollapsed = computed(() => {
  const parents = outlineHeadings.value.filter((h) => h.hasChildren);
  if (!parents.length) return false;
  return parents.every((h) => Boolean(collapsedOutlineMap.value[h.index]));
});

function toggleOutlineNode(index: number) {
  collapsedOutlineMap.value = {
    ...collapsedOutlineMap.value,
    [index]: !collapsedOutlineMap.value[index],
  };
}

function toggleAllOutlineNodes() {
  const nextCollapsed = !allOutlineCollapsed.value;
  const map: Record<number, boolean> = {};
  if (nextCollapsed) {
    for (const h of outlineHeadings.value) {
      if (h.hasChildren) map[h.index] = true;
    }
  }
  collapsedOutlineMap.value = map;
}

function scrollToOutlineHeading(item: OutlineHeading) {
  activeOutlineIndex.value = item.index;
  if (editingDoc.value) {
    editingDoc.value = false;
    void nextTick(() => {
      window.setTimeout(() => {
        const el = document.getElementById(item.id);
        el?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }, 60);
    });
    return;
  }
  const el = document.getElementById(item.id);
  el?.scrollIntoView({ behavior: 'smooth', block: 'start' });
}

function handleDocScroll() {
  const container = docScrollRef.value;
  if (!container) return;
  const maxScroll = container.scrollHeight - container.clientHeight;
  readingProgress.value =
    maxScroll > 0 ? Math.min(100, Math.round((container.scrollTop / maxScroll) * 100)) : 0;
  if (!outlineHeadings.value.length) return;
  const containerTop = container.getBoundingClientRect().top;
  let current = 0;
  for (const h of outlineHeadings.value) {
    const el = document.getElementById(h.id);
    if (!el) continue;
    if (el.getBoundingClientRect().top - containerTop <= 72) {
      current = h.index;
    } else {
      break;
    }
  }
  activeOutlineIndex.value = current;
}

function scrollDocToTop() {
  docScrollRef.value?.scrollTo({ top: 0, behavior: 'smooth' });
}

function toggleFocusReading() {
  focusReading.value = !focusReading.value;
}

function toggleReadingFontSize() {
  readingFontSize.value = readingFontSize.value === 'normal' ? 'large' : 'normal';
}

// 历史版本快照弹窗
const snapshotDialogVisible = ref(false);

// 多文档与自定义分组状态
const activeDocId = ref<string>('');
const activeDocContent = ref<string>('');
const docSearch = ref('');
const collapsedGroups = ref<Record<string, boolean>>({});

const activeProject = computed(() => projects.value.find((p) => p.id === activeProjectId.value) || null);

const activeDoc = computed<ProjectDocRecord | null>(() => {
  if (!activeProject.value) return null;
  return (
    activeProject.value.docs.find((d) => d.id === activeDocId.value) ||
    activeProject.value.docs[0] ||
    null
  );
});

const activeDocSnapshots = computed<ProjectDocSnapshot[]>(() => activeDoc.value?.snapshots || []);

const existingGroups = computed<string[]>(() => {
  if (!activeProject.value) return [];
  return listProjectDocGroups(activeProject.value);
});

const filteredDocs = computed<ProjectDocRecord[]>(() => {
  if (!activeProject.value) return [];
  const kw = docSearch.value.trim().toLowerCase();
  if (!kw) return activeProject.value.docs;
  return activeProject.value.docs.filter(
    (d) =>
      d.title.toLowerCase().includes(kw) ||
      d.group.toLowerCase().includes(kw) ||
      d.content.toLowerCase().includes(kw),
  );
});

interface TreeNode {
  kind: 'dir' | 'doc';
  key: string;
  depth: number;
  dirPath?: string;
  dirName?: string;
  docCount?: number;
  doc?: ProjectDocRecord;
}

const visibleTreeNodes = computed<TreeNode[]>(() => {
  if (!activeProject.value) return [];
  const kw = docSearch.value.trim().toLowerCase();
  const docs = filteredDocs.value;

  // 汇总所有目录（包含显式空目录）
  const allDirs = listProjectDocGroups(activeProject.value).filter((d) => {
    if (!kw) return true;
    return (
      d.toLowerCase().includes(kw) ||
      docs.some((doc) => doc.group === d || doc.group.startsWith(`${d}/`))
    );
  });

  const dirSet = new Set(allDirs);
  const childDirsMap = new Map<string, string[]>();
  const docsInDirMap = new Map<string, ProjectDocRecord[]>();

  for (const d of allDirs) {
    const parent = d.includes('/') ? d.slice(0, d.lastIndexOf('/')) : '';
    if (!childDirsMap.has(parent)) childDirsMap.set(parent, []);
    childDirsMap.get(parent)!.push(d);
  }
  for (const doc of docs) {
    const g = doc.group.trim();
    if (!docsInDirMap.has(g)) docsInDirMap.set(g, []);
    docsInDirMap.get(g)!.push(doc);
  }

  const countDocsUnder = (dirPath: string): number =>
    docs.filter((d) => d.group === dirPath || d.group.startsWith(`${dirPath}/`)).length;

  const out: TreeNode[] = [];
  // 先输出顶层文档（如「项目总览」）
  for (const doc of docsInDirMap.get('') || []) {
    out.push({ kind: 'doc', key: `doc:${doc.id}`, depth: 0, doc });
  }

  const walkDir = (parent: string, depth: number) => {
    const children = (childDirsMap.get(parent) || []).sort((a, b) => a.localeCompare(b, 'zh-CN'));
    for (const dirPath of children) {
      if (!dirSet.has(dirPath)) continue;
      const dirName = dirPath.includes('/') ? dirPath.slice(dirPath.lastIndexOf('/') + 1) : dirPath;
      out.push({
        kind: 'dir',
        key: `dir:${dirPath}`,
        depth,
        dirPath,
        dirName,
        docCount: countDocsUnder(dirPath),
      });
      if (!collapsedGroups.value[dirPath] || kw) {
        walkDir(dirPath, depth + 1);
        for (const doc of docsInDirMap.get(dirPath) || []) {
          out.push({ kind: 'doc', key: `doc:${doc.id}`, depth: depth + 1, doc });
        }
      }
    }
  };

  walkDir('', 0);
  return out;
});

async function handleCreateDirectory(parentDir = '') {
  if (!activeProjectId.value) return;
  try {
    const { value } = await ElMessageBox.prompt(
      parentDir
        ? `在「${parentDir}」下新建子目录（支持多级路径如 订单域/支付）：`
        : '请输入目录名称（支持多级路径，如 核心架构/订单域）：',
      '新建目录',
      {
        confirmButtonText: '创建',
        cancelButtonText: '取消',
        inputPlaceholder: '例如：核心架构/订单域',
        inputValidator: (v) => (v && v.trim().length > 0 ? true : '目录名称不能为空'),
      },
    );
    const fullPath = parentDir ? `${parentDir}/${value.trim()}` : value.trim();
    const updated = createProjectDirectory(activeProjectId.value, fullPath);
    if (updated) {
      refreshProjects();
      ElMessage.success(`已创建目录「${fullPath}」`);
    }
  } catch {
    // cancelled
  }
}

async function handleDeleteDirectory(dirPath: string) {
  if (!activeProjectId.value) return;
  try {
    await ElMessageBox.confirm(
      `确认删除目录「${dirPath}」吗？其下文档会自动移至上级目录，不会丢失内容。`,
      '删除目录',
      {
        type: 'warning',
        confirmButtonText: '确认删除',
        cancelButtonText: '取消',
        confirmButtonClass: 'el-button--danger',
      },
    );
    const updated = deleteProjectDirectory(activeProjectId.value, dirPath);
    if (updated) {
      refreshProjects();
      ElMessage.success(`已删除目录「${dirPath}」`);
    }
  } catch {
    // cancelled
  }
}

function jumpToDocById(docId?: string) {
  if (!docId || !activeProject.value) return;
  const target = activeProject.value.docs.find((d) => d.id === docId);
  if (target) {
    leftTab.value = 'notes';
    selectDoc(target);
  }
}

function handleRevertChangeBatch(msg: ChatMessageRecord) {
  if (!activeProjectId.value || !msg.changeBatch || msg.changeBatch.reverted) return;
  const restored = revertProjectChangeBatch(activeProjectId.value, msg.changeBatch);
  if (restored) {
    msg.changeBatch = { ...msg.changeBatch, reverted: true };
    persistCurrentProjectChat();
    const cur = restored.docs.find((d) => d.id === restored.activeDocId) || restored.docs[0];
    isHydrating = true;
    activeDocId.value = cur?.id || '';
    activeDocContent.value = cur?.content || '';
    refreshProjects();
    nextTick(() => {
      isHydrating = false;
    });
    ElMessage.success('已一键撤回本次 AI 全部目录与文档变更');
  }
}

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

// 新建 / 编辑文档弹窗（也复用于 AI 回复「另存为新文档」）
const docModalVisible = ref(false);
const docModalMode = ref<'create' | 'edit' | 'save-from-ai'>('create');
const docModalEditingId = ref<string>('');
const docModalForm = ref({
  title: '',
  group: '',
  content: '',
});

// 项目档案编辑态缓冲对象
const draft = ref({
  name: '',
  role: '',
  period: '',
  techStack: '',
  projectDir: '',
  description: '',
  highlights: [''] as string[],
});

// 同步到简历弹窗
const syncDialogVisible = ref(false);
const selectedResumeId = ref<number | null>(null);
const syncingResume = ref(false);

// 右侧项目专属 AI 学习助手状态
const initialProjectGreeting: ChatMessageRecord = {
  role: 'assistant',
  content:
    '你好！我是你的 **AI 可视化学习与文档助手**。你可以直接让我：\n- **可视化引导学习**：用交互式思维导图（Markmap）、架构图（Mermaid）、对比图表（ECharts）、分步卡片与随堂测验带你学透项目；\n- **持久化学习大纲与小结**：自动记录已掌握章节与阶段结论，上下文压缩后也不会重复讲学过的内容；\n- **确认后再变更文档**：我会先与你确认需求，再生成待确认变更清单（删除文档前会弹窗二次确认），已执行变更也支持一键撤回。',
};

const chatHistoryDrawerVisible = ref(false);
const chatSessions = ref<ChatSessionRecord[]>([]);
const activeChatSessionId = ref('');
const chatMessages = ref<ChatMessageRecord[]>([{ ...initialProjectGreeting }]);
const chatInput = ref('');
const chatSending = ref(false);
const compactingChat = ref(false);
const chatStreaming = ref('');
const chatActivities = ref<string[]>([]);
const chatAttachments = ref<ChatAttachmentInput[]>([]);

const activeChatSession = computed<ChatSessionRecord | null>(
  () => chatSessions.value.find((s) => s.id === activeChatSessionId.value) || null,
);

const contextUsage = computed(() =>
  computeContextUsage({
    baseContextTokens: 1600,
    contextSummary: activeChatSession.value?.contextSummary || '',
    messages: chatMessages.value,
    compactedCount: activeChatSession.value?.compactedCount || 0,
  }),
);

const streamingView = computed(() => splitStreamingWorkspaceReply(chatStreaming.value));
const chatScrollRef = ref<HTMLElement | null>(null);
const chatTextareaRef = ref<HTMLTextAreaElement | null>(null);

let unlistenStream: UnlistenFn | null = null;
let unlistenActivity: UnlistenFn | null = null;
let saveTimer: number | null = null;
let docSaveTimer: number | null = null;
let isHydrating = false;

const canSendChat = computed(
  () => !chatSending.value && (chatInput.value.trim().length > 0 || chatAttachments.value.length > 0),
);

function toggleAiPanel() {
  aiPanelOpen.value = !aiPanelOpen.value;
  if (aiPanelOpen.value) {
    // 打开 AI 助手时自动收起左侧目录，保证屏幕最多两栏、正文宽敞
    docTreeOpen.value = false;
    scrollChatToBottom();
  } else {
    docTreeOpen.value = true;
  }
}

function toggleDocTree() {
  docTreeOpen.value = !docTreeOpen.value;
}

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

function selectDoc(doc: ProjectDocRecord, autoEditIfEmpty = false) {
  flushActiveDocSave();
  isHydrating = true;
  activeDocId.value = doc.id;
  activeDocContent.value = doc.content;
  editingDoc.value = autoEditIfEmpty ? !doc.content.trim() : false;
  readingProgress.value = 0;
  if (activeProjectId.value) {
    updateProject(activeProjectId.value, { activeDocId: doc.id });
    refreshProjects();
  }
  nextTick(() => {
    isHydrating = false;
    if (docScrollRef.value) {
      docScrollRef.value.scrollTop = 0;
    }
  });
}

function hydrateProject(p: ProjectRecord) {
  isHydrating = true;
  if (saveTimer) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  if (docSaveTimer) {
    window.clearTimeout(docSaveTimer);
    docSaveTimer = null;
  }
  activeProjectId.value = p.id;
  docSearch.value = '';
  collapsedGroups.value = {};
  docTreeOpen.value = true;
  aiPanelOpen.value = false;
  focusReading.value = false;
  readingProgress.value = 0;
  draft.value = {
    name: p.name,
    role: p.role,
    period: p.period,
    techStack: p.techStack,
    projectDir: p.projectDir,
    description: p.description,
    highlights: p.highlights.length ? [...p.highlights] : [''],
  };
  const targetDoc = p.docs.find((d) => d.id === p.activeDocId) || p.docs[0];
  activeDocId.value = targetDoc?.id || '';
  activeDocContent.value = targetDoc?.content || '';
  editingDoc.value = false;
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
  flushActiveDocSave();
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
  });
  refreshProjects();
}

function flushActiveDocSave() {
  if (!activeProjectId.value || !activeDocId.value || isHydrating) return;
  if (docSaveTimer) {
    window.clearTimeout(docSaveTimer);
    docSaveTimer = null;
  }
  updateProjectDoc(activeProjectId.value, activeDocId.value, {
    content: activeDocContent.value,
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

watch(activeDocContent, () => {
  if (isHydrating || !activeProjectId.value || !activeDocId.value || viewMode.value !== 'detail') return;
  if (docSaveTimer) window.clearTimeout(docSaveTimer);
  docSaveTimer = window.setTimeout(() => {
    flushActiveDocSave();
  }, 500);
});

// ==================== 多文档与分组操作 ====================
function toggleGroupCollapse(group: string) {
  collapsedGroups.value = {
    ...collapsedGroups.value,
    [group]: !collapsedGroups.value[group],
  };
}

function openCreateDocModal(presetGroup = '') {
  docModalMode.value = 'create';
  docModalEditingId.value = '';
  docModalForm.value = {
    title: '',
    group: presetGroup,
    content: '',
  };
  docModalVisible.value = true;
}

function openEditDocModal(doc: ProjectDocRecord) {
  docModalMode.value = 'edit';
  docModalEditingId.value = doc.id;
  docModalForm.value = {
    title: doc.title,
    group: doc.group,
    content: doc.content,
  };
  docModalVisible.value = true;
}

function confirmDocModal() {
  if (!activeProjectId.value) return;
  const cleanTitle = docModalForm.value.title.trim();
  if (!cleanTitle) {
    ElMessage.warning('请填写文档标题');
    return;
  }
  const cleanGroup = (docModalForm.value.group || '').trim();

  if (docModalMode.value === 'edit' && docModalEditingId.value) {
    flushActiveDocSave();
    updateProjectDoc(activeProjectId.value, docModalEditingId.value, {
      title: cleanTitle,
      group: cleanGroup,
    });
    refreshProjects();
    docModalVisible.value = false;
    ElMessage.success('已更新文档信息');
    return;
  }

  flushActiveDocSave();
  const updated = createProjectDoc(
    activeProjectId.value,
    cleanTitle,
    docModalForm.value.content,
    cleanGroup,
  );
  if (updated) {
    refreshProjects();
    const newDoc = updated.docs.find((d) => d.id === updated.activeDocId) || updated.docs[updated.docs.length - 1];
    if (newDoc) {
      isHydrating = true;
      activeDocId.value = newDoc.id;
      activeDocContent.value = newDoc.content;
      editingDoc.value = docModalMode.value === 'create';
      leftTab.value = 'notes';
      nextTick(() => {
        isHydrating = false;
      });
    }
    docModalVisible.value = false;
    ElMessage.success(
      cleanGroup ? `已保存到分组「${cleanGroup}」/「${cleanTitle}」` : `已新建顶层文档「${cleanTitle}」`,
    );
  }
}

async function handleDeleteDoc(doc: ProjectDocRecord) {
  if (!activeProjectId.value) return;
  try {
    await ElMessageBox.confirm(`确认删除文档「${doc.title}」吗？删除后无法恢复。`, '删除文档', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    flushActiveDocSave();
    const updated = deleteProjectDoc(activeProjectId.value, doc.id);
    if (updated) {
      refreshProjects();
      const nextDoc = updated.docs.find((d) => d.id === updated.activeDocId) || updated.docs[0];
      if (nextDoc) {
        isHydrating = true;
        activeDocId.value = nextDoc.id;
        activeDocContent.value = nextDoc.content;
        editingDoc.value = false;
        nextTick(() => {
          isHydrating = false;
        });
      }
      ElMessage.success('已删除文档');
    }
  } catch {
    // cancelled
  }
}

async function handleRenameGroup(oldGroup: string) {
  if (!activeProjectId.value) return;
  try {
    const { value } = await ElMessageBox.prompt(
      '请输入新的分组名称（留空则将该分组下文档移回顶层）',
      `重命名分组「${oldGroup}」`,
      {
        inputValue: oldGroup,
        confirmButtonText: '保存',
        cancelButtonText: '取消',
      },
    );
    flushActiveDocSave();
    const nextGroup = (value || '').trim();
    renameProjectDocGroup(activeProjectId.value, oldGroup, nextGroup);
    refreshProjects();
    ElMessage.success(nextGroup ? `分组已重命名为「${nextGroup}」` : '已将文档移回顶层');
  } catch {
    // cancelled
  }
}

function insertMermaidTemplate(kind: 'flowchart' | 'er') {
  const snippet = kind === 'flowchart' ? FLOWCHART_TEMPLATE : ER_DIAGRAM_TEMPLATE;
  const cur = activeDocContent.value.trim();
  activeDocContent.value = cur ? `${cur}\n\n${snippet}\n` : `${snippet}\n`;
  editingDoc.value = true;
  ElMessage.success(kind === 'flowchart' ? '已插入 Mermaid 流程图模板' : '已插入业务表 ER 图模板');
}

async function exportMarkdown() {
  if (!activeProject.value) return;
  flushActiveDocSave();
  flushDraftSave();
  refreshProjects();
  const latest = projects.value.find((p) => p.id === activeProject.value?.id);
  if (!latest) return;
  const md = exportProjectDocsToMarkdown(latest);
  const safeName = `${latest.name.replace(/[\\/:*?"<>|\s]+/g, '_')}_项目文档.md`;
  try {
    const picked = await tauriApi.pickSavePath(safeName, 'md');
    if (picked) {
      await tauriApi.saveTextFile(picked, md);
      ElMessage.success(`Markdown 已导出：${picked}`);
      return;
    }
  } catch {
    // 浏览器环境降级
  }
  try {
    const blob = new Blob([md], { type: 'text/markdown;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = safeName;
    a.click();
    URL.revokeObjectURL(url);
    ElMessage.success('已开始下载 Markdown 文件');
  } catch (err) {
    ElMessage.error(`导出失败：${String(err)}`);
  }
}

// ==================== 项目 CRUD ====================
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
  ElMessage.success(`已关联目录「${basenameOfPath(dir)}」，点击右上角「AI 助手」即可对话梳理项目`);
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
    await ElMessageBox.confirm(`确认删除项目「${p.name}」及其所有学习文档吗？`, '删除项目', {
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

// ==================== 历史对话抽屉操作 ====================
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

// ==================== 文档历史快照撤回 ====================
function handleUndoLastWrite(snapshotId?: string) {
  if (!activeProjectId.value || !activeDocId.value) return;
  flushActiveDocSave();
  const updated = restoreProjectDocSnapshot(activeProjectId.value, activeDocId.value, snapshotId);
  if (updated) {
    const cur = updated.docs.find((d) => d.id === activeDocId.value) || updated.docs[0];
    isHydrating = true;
    activeDocContent.value = cur?.content || '';
    refreshProjects();
    nextTick(() => {
      isHydrating = false;
    });
    snapshotDialogVisible.value = false;
    ElMessage.success('已恢复到历史版本');
  }
}

// ==================== 同步到简历 ====================
async function openSyncResumeDialog() {
  flushActiveDocSave();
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

// ==================== AI 对话逻辑 ====================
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
  await tauriApi.cancelAiStream('project-chat');
}

async function compactCurrentChat(silent = false): Promise<boolean> {
  if (!activeProjectId.value || !activeChatSessionId.value || compactingChat.value) return false;
  const session = activeChatSession.value;
  const compactedCount = session?.compactedCount || 0;
  const activeMsgs = selectActiveMessages(chatMessages.value, compactedCount);
  if (activeMsgs.length <= 2) {
    if (!silent) ElMessage.info('当前对话较短，暂无需压缩上下文');
    return false;
  }

  const keepCount = silent ? KEEP_RECENT_MESSAGES : Math.min(4, Math.max(2, activeMsgs.length - 2));
  const sliceLen = Math.max(0, activeMsgs.length - keepCount);
  if (sliceLen === 0) {
    if (!silent) ElMessage.info('当前仅保留最近几轮对话，暂无需压缩');
    return false;
  }

  const toCompact = activeMsgs.slice(0, sliceLen);
  compactingChat.value = true;
  try {
    let summary = '';
    try {
      summary = await tauriApi.compactProjectChat({
        projectName: draft.value.name || '未命名项目',
        existingSummary: session?.contextSummary || null,
        history: toCompact.map((m) => ({ role: m.role, content: m.content })),
      });
    } catch {
      summary = buildLocalCompactionSummary(session?.contextSummary || '', toCompact);
    }

    const nextCompactedCount = compactedCount + sliceLen;
    const state = updateSessionCompaction(
      chatNamespace(activeProjectId.value),
      activeChatSessionId.value,
      summary,
      nextCompactedCount,
      initialProjectGreeting,
    );
    chatSessions.value = state.sessions;
    if (!silent) {
      ElMessage.success(`已压缩 ${sliceLen} 条历史消息，上下文空间已释放`);
    }
    return true;
  } finally {
    compactingChat.value = false;
  }
}

function buildDirectoryTreeText(): string {
  const proj = activeProject.value;
  if (!proj) return '';
  const dirs = listProjectDocGroups(proj);
  const lines: string[] = [];
  for (const d of dirs) {
    lines.push(`📁 ${d}/`);
  }
  for (const doc of proj.docs) {
    const full = formatDocFullPath(doc);
    lines.push(`📄 ${full}${doc.id === activeDoc.value?.id ? ' （当前打开）' : ''}`);
  }
  return lines.join('\n');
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

  flushActiveDocSave();
  const finalMsg = msg || '请结合我上传的文档和关联的项目目录，帮我梳理这个项目的核心业务与架构。';
  const dir = draft.value.projectDir.trim();
  const dirsSnapshot = dir ? [dir] : [];

  // 上下文占用超过阈值时自动执行智能压缩，保留最近几轮对话
  if (contextUsage.value.shouldAutoCompact) {
    await compactCurrentChat(true);
  }

  const compactedCount = activeChatSession.value?.compactedCount || 0;
  const activeHistoryMsgs = selectActiveMessages(chatMessages.value, compactedCount);
  const history: SimpleChatTurn[] = activeHistoryMsgs.map((m) => ({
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

  const curDoc = activeDoc.value;
  const docsSnapshot = (activeProject.value?.docs || []).map((d) => ({
    path: formatDocFullPath(d),
    content: d.content || '',
  }));

  try {
    const rawReply = await tauriApi.projectChatWorkspace({
      projectId: activeProjectId.value,
      projectName: draft.value.name || '未命名项目',
      projectRole: draft.value.role || '',
      directoryTree: buildDirectoryTreeText(),
      activeDocPath: curDoc ? formatDocFullPath(curDoc) : '',
      activeDocContent: activeDocContent.value || '',
      docsSnapshot,
      contextSummary: activeChatSession.value?.contextSummary || null,
      learningAnchor: activeProject.value ? buildLearningAnchorText(activeProject.value) : null,
      history,
      userMessage: finalMsg,
      projectPaths: dirsSnapshot,
      attachments: pendingAtts.length ? pendingAtts : null,
    });

    const parsed = parseWorkspaceReply(rawReply);

    // Hermes 式持久化学习大纲与阶段小结自动同步
    if (activeProjectId.value) {
      let memoryUpdated = false;
      if (parsed.learningOutline && parsed.learningOutline.length > 0) {
        upsertProjectLearningOutline(
          activeProjectId.value,
          parsed.learningOutline,
          Boolean(parsed.learningOutlineReplace),
        );
        memoryUpdated = true;
      }
      if (parsed.learningSummary) {
        addProjectLearningSummary(activeProjectId.value, parsed.learningSummary);
        memoryUpdated = true;
      }
      if (memoryUpdated) {
        refreshProjects();
      }
    }

    // DEC-005：不再静默自动落库文件变更，而是作为待确认变更清单交由用户确认执行
    const pendingActions = parsed.actions.length > 0 ? parsed.actions : undefined;
    const displayContent =
      parsed.displayMarkdown ||
      (pendingActions
        ? `我已为你整理好 ${pendingActions.length} 项文档变更方案，请核对下方清单后点击「确认执行变更」。`
        : rawReply);

    chatMessages.value.push({
      role: 'assistant',
      content: displayContent,
      activities: chatActivities.value.length ? [...chatActivities.value] : undefined,
      pendingActions,
      pendingStatus: pendingActions ? 'pending' : undefined,
    });
    persistCurrentProjectChat();
    scrollChatToBottom();
  } catch (e: unknown) {
    if (isStreamCancelled(e)) {
      const partial = splitStreamingWorkspaceReply(chatStreaming.value).visibleMarkdown;
      chatMessages.value.push({
        role: 'assistant',
        content: partial || '（已手动停止生成）',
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

// ==================== Hermes 式持久化学习面板 & 变更确认逻辑 ====================
const learningState = computed(
  () => activeProject.value?.learningState || { outline: [], summaries: [] },
);

const learningProgressStats = computed(() => {
  const list = learningState.value.outline || [];
  const mastered = list.filter((n) => n.status === 'mastered').length;
  const inProgress = list.filter((n) => n.status === 'in_progress').length;
  return {
    total: list.length,
    mastered,
    inProgress,
    percent: list.length ? Math.round((mastered / list.length) * 100) : 0,
  };
});

function cycleOutlineNodeStatus(nodeId: string, current: LearningNodeStatus) {
  if (!activeProjectId.value) return;
  const next: LearningNodeStatus =
    current === 'pending' ? 'in_progress' : current === 'in_progress' ? 'mastered' : 'pending';
  setLearningOutlineNodeStatus(activeProjectId.value, nodeId, next);
  refreshProjects();
}

function handleDeleteLearningNode(nodeId: string) {
  if (!activeProjectId.value) return;
  deleteLearningOutlineNode(activeProjectId.value, nodeId);
  refreshProjects();
}

function askAiTeachNode(title: string, goal: string) {
  focusReading.value = false;
  aiPanelOpen.value = true;
  docTreeOpen.value = false;
  const goalPart = goal ? `（学习目标：${goal}）` : '';
  void sendProjectChat(
    `请继续按我的学习进度讲解「${title}」${goalPart}，优先使用可视化图表或分步卡片拆解，并在讲完后输出阶段小结。`,
  );
}

function askAiGenerateLearningOutline() {
  focusReading.value = false;
  aiPanelOpen.value = true;
  docTreeOpen.value = false;
  void sendProjectChat(
    '请结合当前项目的文档与代码结构，为我规划一份循序渐进的学习大纲，并通过 <learning_outline> 标签保存到我的持久化学习进度中。',
  );
}

function handleAskNode(prompt: string) {
  focusReading.value = false;
  aiPanelOpen.value = true;
  docTreeOpen.value = false;
  void sendProjectChat(prompt);
}

async function copyAiReply(content: string) {
  try {
    await navigator.clipboard.writeText(content);
    ElMessage.success('已复制 AI 回复全文');
  } catch {
    ElMessage.warning('复制失败，请手动选中复制');
  }
}

function saveAiReplyAsDoc(content: string) {
  docModalMode.value = 'save-from-ai';
  docModalEditingId.value = '';
  const firstHeading = content.match(/^#+\s+(.+)$/m)?.[1]?.trim() || 'AI 学习笔记';
  docModalForm.value = {
    title: firstHeading.slice(0, 40),
    group: activeDoc.value?.group || '',
    content,
  };
  docModalVisible.value = true;
}

function saveAiReplyAsSummary(content: string) {
  if (!activeProjectId.value) return;
  const firstLine = content.split(/\r?\n/).find((l) => l.trim()) || '阶段学习小结';
  const title = firstLine.replace(/^#+\s*/, '').replace(/[*`]/g, '').trim().slice(0, 36) || '阶段学习小结';
  const takeaways = content.replace(/```[\s\S]*?```/g, '[图表/代码块]').trim().slice(0, 400);
  addProjectLearningSummary(activeProjectId.value, { title, takeaways });
  refreshProjects();
  ElMessage.success('已沉淀到左侧「学习」面板的阶段小结');
}

function describePendingAction(act: ProjectWorkspaceAction): { badge: string; path: string; danger?: boolean } {
  switch (act.type) {
    case 'create_dir':
      return { badge: '新建目录', path: act.path };
    case 'create_doc':
      return {
        badge: '新建文档',
        path: act.path || (act.directory ? `${act.directory}/${act.title || ''}` : act.title || '未命名文档'),
      };
    case 'update_doc':
      return { badge: '更新文档', path: act.path || act.title || '当前文档' };
    case 'append_doc':
      return { badge: '追加内容', path: act.path || act.title || '当前文档' };
    case 'move_doc':
      return { badge: '移动文档', path: `${act.fromPath} → ${act.toPath || act.toTitle || act.toDirectory || ''}` };
    case 'rename_dir':
      return { badge: '重命名目录', path: `${act.fromPath} → ${act.toPath}` };
    case 'delete_doc':
      return { badge: '删除文档', path: act.path, danger: true };
  }
}

async function confirmPendingActions(msg: ChatMessageRecord) {
  if (!activeProjectId.value || !msg.pendingActions?.length || msg.pendingStatus !== 'pending') return;
  const deleteTargets = msg.pendingActions
    .filter((a): a is Extract<ProjectWorkspaceAction, { type: 'delete_doc' }> => a.type === 'delete_doc')
    .map((a) => a.path);

  if (deleteTargets.length > 0) {
    try {
      await ElMessageBox.confirm(
        `本次变更包含删除文档操作，将删除以下 ${deleteTargets.length} 篇文档：\n${deleteTargets.map((p) => `• ${p}`).join('\n')}\n\n确认执行吗？（执行后仍支持一键撤回）`,
        '确认删除文档',
        {
          type: 'warning',
          confirmButtonText: '确认删除并执行',
          cancelButtonText: '取消',
          confirmButtonClass: 'el-button--danger',
        },
      );
    } catch {
      return;
    }
  }

  const result = applyProjectAiActions(activeProjectId.value, msg.pendingActions);
  if (result) {
    msg.pendingStatus = 'applied';
    msg.changeBatch = result.batch;
    msg.autoApplied = false;
    persistCurrentProjectChat();
    const targetDoc =
      result.project.docs.find((d) => d.id === result.project.activeDocId) ||
      result.project.docs[0];
    isHydrating = true;
    activeDocId.value = targetDoc?.id || '';
    activeDocContent.value = targetDoc?.content || '';
    refreshProjects();
    nextTick(() => {
      isHydrating = false;
    });
    leftTab.value = 'notes';
    editingDoc.value = false;
    ElMessage.success(`已确认并执行 ${result.batch.items.length} 项文档变更`);
  }
}

function dismissPendingActions(msg: ChatMessageRecord) {
  if (msg.pendingStatus !== 'pending') return;
  msg.pendingStatus = 'dismissed';
  persistCurrentProjectChat();
  ElMessage.info('已忽略本次文档变更建议');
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
  unlistenStream = await tauriApi.onProjectChatStream((payload) => {
    if (chatSending.value) {
      chatStreaming.value += payload.delta;
      scrollChatToBottom();
    }
  });
  unlistenActivity = await tauriApi.onProjectChatActivity((payload) => {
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
  flushActiveDocSave();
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
            {{ isStudyMode ? `共 ${projects.length} 个项目 · 通过与 AI 对话沉淀多文档、流程图与业务表结构` : `共 ${projects.length} 个项目 · 通过与 AI 对话沉淀多文档、流程图与业务表结构，并一键同步到简历或模拟面试` }}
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
                ? isStudyMode
                  ? '点击右上角「新建项目」，关联本机代码目录后，即可在详情页与 AI 对话梳理业务、绘制流程图与 ER 表。'
                  : '点击右上角「新建项目」，关联本机代码目录后，即可在详情页与 AI 对话梳理业务、绘制流程图与 ER 表，并一键同步到简历。'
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
                <div class="flex flex-col items-end gap-1 shrink-0">
                  <span class="px-2 py-0.5 rounded-full text-[11px] font-medium bg-slate-100 text-slate-600">
                    {{ p.docs.length }} 篇文档
                  </span>
                  <span
                    v-if="!isStudyMode && p.linkedResumeIds.length"
                    class="px-2 py-0.5 rounded-full text-[11px] font-medium bg-blue-50 text-blue-700 border border-blue-200/80"
                  >
                    已关联 {{ p.linkedResumeIds.length }} 份简历
                  </span>
                </div>
              </div>

              <p class="text-xs text-slate-600 leading-5 line-clamp-2 min-h-[40px]">
                {{ p.description || '点击进入项目学习工作台，通过与 AI 对话梳理项目业务、流程图与表结构...' }}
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

    <!-- ==================== 二级页面：单行极简工具栏 + 左侧「目录/大纲」双 Tab ==================== -->
    <template v-else-if="activeProject">
      <!-- 顶部单行极简工具栏（常用功能全部图标化 + Tooltip） -->
      <div class="app-card px-3.5 py-2 flex items-center justify-between gap-2 shrink-0">
        <div class="flex items-center gap-2 min-w-0">
          <el-tooltip content="返回项目列表" placement="bottom">
            <el-button size="small" circle plain :icon="ArrowLeft" @click="backToList" />
          </el-tooltip>

          <el-tooltip
            v-if="leftTab === 'notes'"
            :content="docTreeOpen ? '收起左侧目录/大纲' : '展开左侧目录/大纲'"
            placement="bottom"
          >
            <el-button
              size="small"
              circle
              :type="docTreeOpen ? 'primary' : 'default'"
              plain
              :icon="docTreeOpen ? Fold : Expand"
              @click="toggleDocTree"
            />
          </el-tooltip>

          <div class="h-4 w-px bg-slate-200 shrink-0" />

          <span class="font-bold text-sm text-slate-900 truncate max-w-[200px]" :title="draft.name || '未命名项目'">
            {{ draft.name || '未命名项目' }}
          </span>

          <!-- 文档 / 档案 紧凑切换 -->
          <div class="flex items-center gap-0.5 bg-slate-100/90 p-0.5 rounded-lg shrink-0 ml-1">
            <button
              type="button"
              class="px-2.5 py-1 rounded-md text-xs font-semibold transition cursor-pointer flex items-center gap-1"
              :class="leftTab === 'notes' ? 'bg-white text-blue-700 shadow-2xs' : 'text-slate-600 hover:text-slate-900'"
              @click="leftTab = 'notes'"
            >
              <Notebook class="w-3.5 h-3.5" />
              <span>文档</span>
              <span class="text-[10px] font-mono opacity-75">({{ activeProject.docs.length }})</span>
            </button>
            <button
              type="button"
              class="px-2.5 py-1 rounded-md text-xs font-semibold transition cursor-pointer flex items-center gap-1"
              :class="leftTab === 'profile' ? 'bg-white text-blue-700 shadow-2xs' : 'text-slate-600 hover:text-slate-900'"
              @click="leftTab = 'profile'"
            >
              <EditPen class="w-3.5 h-3.5" />
              <span>档案</span>
            </button>
          </div>
        </div>

        <!-- 右侧纯图标工具组（带 Tooltip） -->
        <div class="flex items-center gap-1.5 shrink-0">
          <div
            v-if="draft.projectDir"
            class="hidden lg:flex items-center gap-1 px-2 py-1 rounded-lg bg-blue-50/70 border border-blue-200/70 text-[11px] text-blue-800 max-w-[180px]"
            :title="`已关联代码目录：${draft.projectDir}`"
          >
            <FolderOpened class="w-3.5 h-3.5 text-blue-600 shrink-0" />
            <span class="truncate font-mono">{{ basenameOfPath(draft.projectDir) }}</span>
            <button
              type="button"
              class="text-slate-400 hover:text-rose-600 cursor-pointer shrink-0"
              title="解绑目录"
              @click="draft.projectDir = ''"
            >
              <Close class="w-3 h-3" />
            </button>
          </div>

          <el-tooltip :content="draft.projectDir ? '更换本机代码目录' : '关联本机代码目录'" placement="bottom">
            <el-button size="small" circle plain :icon="FolderOpened" @click="pickDirForDraft" />
          </el-tooltip>

          <el-tooltip content="导出 Markdown" placement="bottom">
            <el-button size="small" circle plain :icon="Download" @click="exportMarkdown" />
          </el-tooltip>

          <el-tooltip v-if="!isStudyMode" content="同步到简历" placement="bottom">
            <el-button size="small" circle type="primary" plain :icon="Link" @click="openSyncResumeDialog" />
          </el-tooltip>

          <el-tooltip :content="aiPanelOpen ? '收起 AI 助手' : '打开 AI 助手'" placement="bottom">
            <el-button
              size="small"
              circle
              :type="aiPanelOpen ? 'primary' : 'default'"
              :plain="!aiPanelOpen"
              :icon="ChatDotRound"
              @click="toggleAiPanel"
            />
          </el-tooltip>
        </div>
      </div>

      <!-- 主体：左侧「目录 / 大纲」可折叠栏 + 超宽阅读正文 + 可选右侧 AI 助手 -->
      <div class="flex gap-3.5 flex-1 min-h-0 overflow-hidden">
        <!-- 文档与档案主区 -->
        <div class="flex-1 min-w-0 app-card p-3.5 flex flex-col gap-2 min-h-0 overflow-hidden">
          <!-- Tab 1: 左侧「目录 / 大纲」Tab 面板 + 右侧正文 -->
          <div v-if="leftTab === 'notes'" class="flex-1 min-h-0 flex gap-3.5 overflow-hidden">
            <!-- 左侧面板（Mojian 风格：顶部 Tab 切换「目录 / 大纲 / 学习」，支持折叠） -->
            <div
              v-show="docTreeOpen && !focusReading"
              class="w-60 xl:w-64 shrink-0 flex flex-col gap-2 border-r border-slate-100 pr-3 min-h-0"
            >
              <!-- 左侧顶部 Tab 切换条 -->
              <div class="flex items-center justify-between border-b border-slate-100 pb-1.5 shrink-0">
                <div class="flex items-center gap-0.5">
                  <button
                    type="button"
                    class="px-2 py-1 rounded-lg text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1"
                    :class="
                      sidebarMode === 'files'
                        ? 'text-blue-700 bg-blue-50/90'
                        : 'text-slate-500 hover:text-slate-800 hover:bg-slate-50'
                    "
                    @click="sidebarMode = 'files'"
                  >
                    <Folder class="w-3.5 h-3.5" />
                    <span>目录</span>
                  </button>
                  <button
                    type="button"
                    class="px-2 py-1 rounded-lg text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1"
                    :class="
                      sidebarMode === 'outline'
                        ? 'text-blue-700 bg-blue-50/90'
                        : 'text-slate-500 hover:text-slate-800 hover:bg-slate-50'
                    "
                    @click="sidebarMode = 'outline'"
                  >
                    <List class="w-3.5 h-3.5" />
                    <span>大纲</span>
                  </button>
                  <button
                    type="button"
                    class="px-2 py-1 rounded-lg text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1"
                    :class="
                      sidebarMode === 'learning'
                        ? 'text-blue-700 bg-blue-50/90'
                        : 'text-slate-500 hover:text-slate-800 hover:bg-slate-50'
                    "
                    @click="sidebarMode = 'learning'"
                  >
                    <Reading class="w-3.5 h-3.5" />
                    <span>学习</span>
                    <span v-if="learningProgressStats.total" class="text-[10px] font-mono opacity-75">
                      {{ learningProgressStats.mastered }}/{{ learningProgressStats.total }}
                    </span>
                  </button>
                </div>

                <div v-if="sidebarMode === 'files'" class="flex items-center gap-0.5">
                  <el-tooltip content="新建目录（支持多级路径）" placement="top">
                    <button
                      type="button"
                      class="w-6 h-6 rounded-md flex items-center justify-center text-slate-500 hover:text-blue-600 hover:bg-blue-50 transition cursor-pointer"
                      @click="handleCreateDirectory('')"
                    >
                      <FolderAdd class="w-3.5 h-3.5" />
                    </button>
                  </el-tooltip>
                  <el-tooltip content="新建文档" placement="top">
                    <button
                      type="button"
                      class="w-6 h-6 rounded-md flex items-center justify-center text-blue-600 hover:bg-blue-50 transition cursor-pointer"
                      @click="openCreateDocModal('')"
                    >
                      <Plus class="w-3.5 h-3.5" />
                    </button>
                  </el-tooltip>
                </div>
              </div>

              <!-- 左侧模式 A：多级嵌套文档目录树 -->
              <template v-if="sidebarMode === 'files'">
                <div class="shrink-0">
                  <el-input
                    v-model="docSearch"
                    size="small"
                    placeholder="搜索文档/目录..."
                    :prefix-icon="Search"
                    clearable
                  />
                </div>

                <div class="flex-1 min-h-0 overflow-y-auto space-y-0.5 pr-0.5">
                  <template v-for="node in visibleTreeNodes" :key="node.key">
                    <!-- 目录节点 -->
                    <div
                      v-if="node.kind === 'dir' && node.dirPath"
                      class="group flex items-center justify-between gap-1 py-1.5 pr-1.5 rounded-lg hover:bg-slate-50 transition"
                      :style="{ paddingLeft: `${6 + node.depth * 14}px` }"
                    >
                      <button
                        type="button"
                        class="flex items-center gap-1 min-w-0 flex-1 text-left text-[11.5px] font-semibold text-slate-600 hover:text-slate-900 cursor-pointer"
                        @click="toggleGroupCollapse(node.dirPath)"
                      >
                        <el-icon :size="11" class="shrink-0 text-slate-400">
                          <ArrowRight v-if="collapsedGroups[node.dirPath]" />
                          <ArrowDown v-else />
                        </el-icon>
                        <Folder class="w-3.5 h-3.5 text-blue-500 shrink-0" />
                        <span class="truncate" :title="node.dirPath">{{ node.dirName }}</span>
                        <span class="text-[10px] text-slate-400 font-normal">({{ node.docCount }})</span>
                      </button>
                      <div class="hidden group-hover:flex items-center gap-0.5 shrink-0">
                        <button
                          type="button"
                          class="p-0.5 text-slate-400 hover:text-blue-600 cursor-pointer"
                          title="在此目录新建文档"
                          @click="openCreateDocModal(node.dirPath)"
                        >
                          <Plus class="w-3 h-3" />
                        </button>
                        <button
                          type="button"
                          class="p-0.5 text-slate-400 hover:text-blue-600 cursor-pointer"
                          title="新建子目录"
                          @click="handleCreateDirectory(node.dirPath)"
                        >
                          <FolderAdd class="w-3 h-3" />
                        </button>
                        <button
                          type="button"
                          class="p-0.5 text-slate-400 hover:text-blue-600 cursor-pointer"
                          title="重命名目录"
                          @click="handleRenameGroup(node.dirPath)"
                        >
                          <EditPen class="w-3 h-3" />
                        </button>
                        <button
                          type="button"
                          class="p-0.5 text-slate-400 hover:text-rose-600 cursor-pointer"
                          title="删除目录"
                          @click="handleDeleteDirectory(node.dirPath)"
                        >
                          <Delete class="w-3 h-3" />
                        </button>
                      </div>
                    </div>

                    <!-- 文档节点 -->
                    <div
                      v-else-if="node.kind === 'doc' && node.doc"
                      class="group flex items-center justify-between gap-1 py-1.5 pr-2 rounded-lg text-xs cursor-pointer transition"
                      :class="
                        node.doc.id === activeDocId
                          ? 'bg-blue-50 text-blue-700 font-semibold border border-blue-200/80'
                          : 'text-slate-700 hover:bg-slate-50 border border-transparent'
                      "
                      :style="{ paddingLeft: `${10 + node.depth * 14}px` }"
                      @click="selectDoc(node.doc)"
                    >
                      <div class="flex items-center gap-1.5 min-w-0 flex-1">
                        <span
                          class="w-1.5 h-1.5 rounded-full shrink-0"
                          :class="node.doc.content.trim() ? 'bg-blue-500' : 'bg-slate-300'"
                        />
                        <span class="truncate" :title="formatDocFullPath(node.doc)">{{ node.doc.title }}</span>
                      </div>
                      <div class="hidden group-hover:flex items-center shrink-0" @click.stop>
                        <button
                          type="button"
                          class="p-0.5 text-slate-400 hover:text-blue-600 cursor-pointer"
                          title="重命名或移入目录"
                          @click="openEditDocModal(node.doc)"
                        >
                          <EditPen class="w-3 h-3" />
                        </button>
                        <button
                          v-if="activeProject.docs.length > 1"
                          type="button"
                          class="p-0.5 text-slate-400 hover:text-rose-600 cursor-pointer"
                          title="删除文档"
                          @click="handleDeleteDoc(node.doc)"
                        >
                          <Delete class="w-3 h-3" />
                        </button>
                      </div>
                    </div>
                  </template>

                  <div
                    v-if="visibleTreeNodes.length === 0"
                    class="text-[11px] text-slate-400 text-center py-6"
                  >
                    未找到匹配文档
                  </div>
                </div>
              </template>

              <!-- 左侧模式 B：文档大纲（H1-H6 折叠树 + 平滑跳转 + 当前章节高亮） -->
              <template v-else-if="sidebarMode === 'outline'">
                <div
                  v-if="outlineHeadings.length > 0"
                  class="flex items-center justify-between px-1 shrink-0"
                >
                  <button
                    type="button"
                    class="text-[11px] text-slate-500 hover:text-blue-600 inline-flex items-center gap-1 cursor-pointer transition"
                    @click="toggleAllOutlineNodes"
                  >
                    <el-icon :size="11">
                      <ArrowRight v-if="allOutlineCollapsed" />
                      <ArrowDown v-else />
                    </el-icon>
                    <span>{{ allOutlineCollapsed ? '展开全部' : '折叠全部' }}</span>
                  </button>
                  <span class="text-[10px] font-mono text-slate-400">H1–H6</span>
                </div>

                <div class="flex-1 min-h-0 overflow-y-auto space-y-0.5 pr-0.5">
                  <div
                    v-if="outlineHeadings.length === 0"
                    class="text-[11px] text-slate-400 text-center py-8 leading-relaxed"
                  >
                    当前文档暂无 Markdown 标题<br />
                    使用 <code class="px-1 py-0.5 rounded bg-slate-100 text-slate-600"># / ## / ###</code> 自动生成大纲
                  </div>

                  <div
                    v-for="item in visibleOutlineHeadings"
                    :key="item.id"
                    class="flex items-center gap-1 rounded-lg py-1.5 pr-2 text-xs transition cursor-pointer"
                    :class="
                      activeOutlineIndex === item.index
                        ? 'bg-blue-50 text-blue-700 font-semibold border border-blue-200/70'
                        : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900 border border-transparent'
                    "
                    :style="{ paddingLeft: `${8 + Math.max(0, item.level - minOutlineLevel) * 14}px` }"
                    @click="scrollToOutlineHeading(item)"
                  >
                    <button
                      v-if="item.hasChildren"
                      type="button"
                      class="w-4 h-4 rounded flex items-center justify-center text-slate-400 hover:text-blue-600 shrink-0 cursor-pointer"
                      @click.stop="toggleOutlineNode(item.index)"
                    >
                      <el-icon :size="11">
                        <ArrowRight v-if="collapsedOutlineMap[item.index]" />
                        <ArrowDown v-else />
                      </el-icon>
                    </button>
                    <span v-else class="w-4 shrink-0" />
                    <span class="truncate" :title="item.text">{{ item.text }}</span>
                  </div>
                </div>
              </template>

              <!-- 左侧模式 C：Hermes 式持久化学习大纲与阶段小结 -->
              <template v-else>
                <div class="rounded-xl bg-blue-50/70 border border-blue-100 px-2.5 py-2 space-y-1.5 shrink-0">
                  <div class="flex items-center justify-between text-[11px]">
                    <span class="font-semibold text-blue-800">长期学习进度</span>
                    <span class="font-mono text-blue-700">{{ learningProgressStats.percent }}%</span>
                  </div>
                  <div class="h-1.5 w-full rounded-full bg-blue-100 overflow-hidden">
                    <div
                      class="h-full bg-blue-600 rounded-full transition-all duration-300"
                      :style="{ width: `${learningProgressStats.percent}%` }"
                    />
                  </div>
                  <div class="flex items-center justify-between text-[10px] text-slate-500">
                    <span>已掌握 {{ learningProgressStats.mastered }} / {{ learningProgressStats.total }}</span>
                    <button
                      type="button"
                      class="text-blue-600 hover:text-blue-800 font-medium cursor-pointer"
                      @click="askAiGenerateLearningOutline"
                    >
                      AI 生成大纲
                    </button>
                  </div>
                </div>

                <div class="flex-1 min-h-0 overflow-y-auto space-y-2.5 pr-0.5">
                  <div v-if="learningState.outline.length === 0" class="text-[11px] text-slate-400 text-center py-6 leading-relaxed">
                    尚未建立持久化学习大纲<br />
                    点击上方「AI 生成大纲」，上下文压缩后也不会忘记进度
                  </div>
                  <div v-else class="space-y-1.5">
                    <div
                      v-for="node in learningState.outline"
                      :key="node.id"
                      class="group rounded-xl border border-slate-200/80 bg-white px-2.5 py-2 space-y-1 hover:border-blue-200 transition"
                    >
                      <div class="flex items-start justify-between gap-1.5">
                        <button
                          type="button"
                          class="mt-0.5 w-4 h-4 rounded-full border flex items-center justify-center shrink-0 cursor-pointer transition text-[10px]"
                          :class="
                            node.status === 'mastered'
                              ? 'bg-emerald-500 border-emerald-500 text-white'
                              : node.status === 'in_progress'
                                ? 'bg-blue-50 border-blue-500 text-blue-600'
                                : 'bg-white border-slate-300 text-transparent'
                          "
                          :title="node.status === 'mastered' ? '已掌握（点击切换）' : node.status === 'in_progress' ? '学习中（点击切换）' : '待学习（点击切换）'"
                          @click="cycleOutlineNodeStatus(node.id, node.status)"
                        >
                          <span v-if="node.status === 'mastered'">✓</span>
                          <span v-else-if="node.status === 'in_progress'">•</span>
                        </button>
                        <div class="min-w-0 flex-1">
                          <div
                            class="text-xs font-semibold leading-snug"
                            :class="node.status === 'mastered' ? 'text-slate-400 line-through' : 'text-slate-800'"
                          >
                            {{ node.title }}
                          </div>
                          <div v-if="node.goal" class="text-[10.5px] text-slate-500 leading-4 mt-0.5">
                            {{ node.goal }}
                          </div>
                        </div>
                      </div>
                      <div class="flex items-center justify-between pt-1 border-t border-slate-100">
                        <button
                          type="button"
                          class="text-[10.5px] text-blue-600 hover:text-blue-800 font-medium cursor-pointer"
                          @click="askAiTeachNode(node.title, node.goal)"
                        >
                          让 AI 讲解 →
                        </button>
                        <button
                          type="button"
                          class="opacity-0 group-hover:opacity-100 text-slate-400 hover:text-rose-600 cursor-pointer transition"
                          title="移除此章节"
                          @click="handleDeleteLearningNode(node.id)"
                        >
                          <Delete class="w-3 h-3" />
                        </button>
                      </div>
                    </div>
                  </div>

                  <div v-if="learningState.summaries.length > 0" class="pt-2 border-t border-slate-100 space-y-1.5">
                    <div class="text-[11px] font-semibold text-slate-600 px-0.5">
                      阶段学习小结 ({{ learningState.summaries.length }})
                    </div>
                    <div
                      v-for="s in learningState.summaries.slice(0, 6)"
                      :key="s.id"
                      class="rounded-xl bg-slate-50/90 border border-slate-200/70 px-2.5 py-2 space-y-1"
                    >
                      <div class="flex items-center justify-between gap-1">
                        <span class="text-[11px] font-semibold text-slate-800 truncate">{{ s.title }}</span>
                        <span class="text-[9.5px] font-mono text-slate-400 shrink-0">{{ formatShortTime(s.createdAt).slice(5) }}</span>
                      </div>
                      <p class="text-[10.5px] text-slate-600 leading-4 line-clamp-3">{{ s.takeaways }}</p>
                    </div>
                  </div>
                </div>
              </template>
            </div>

            <!-- 右侧超宽文档正文阅读/编辑主区 -->
            <div v-if="activeDoc" class="flex-1 min-w-0 flex flex-col gap-2 min-h-0 overflow-hidden">
              <div class="flex items-center justify-between gap-2 pb-1.5 border-b border-slate-100 shrink-0">
                <div class="flex items-center gap-2 min-w-0">
                  <span
                    v-if="activeDoc.group"
                    class="px-2 py-0.5 rounded-md bg-blue-50 text-blue-700 border border-blue-200/80 text-xs font-medium shrink-0"
                  >
                    {{ activeDoc.group }}
                  </span>
                  <span class="font-bold text-base text-slate-900 truncate">{{ activeDoc.title }}</span>
                  <el-tooltip content="修改标题或所属分组" placement="top">
                    <button
                      type="button"
                      class="p-1 rounded-md text-slate-400 hover:text-blue-600 hover:bg-blue-50 transition cursor-pointer"
                      @click="openEditDocModal(activeDoc)"
                    >
                      <EditPen class="w-3.5 h-3.5" />
                    </button>
                  </el-tooltip>
                </div>

                <!-- 文档操作全部纯图标 + Tooltip -->
                <div class="flex items-center gap-1.5 shrink-0">
                  <el-tooltip v-if="!editingDoc" :content="readingFontSize === 'large' ? '切换标准字号' : '切换大字号阅读'" placement="bottom">
                    <button
                      type="button"
                      class="h-7 px-2 rounded-full border text-[11px] font-semibold transition cursor-pointer"
                      :class="
                        readingFontSize === 'large'
                          ? 'bg-blue-50 border-blue-300 text-blue-700'
                          : 'bg-white border-slate-200 text-slate-600 hover:border-blue-300 hover:text-blue-600'
                      "
                      @click="toggleReadingFontSize"
                    >
                      {{ readingFontSize === 'large' ? 'A+' : 'A' }}
                    </button>
                  </el-tooltip>
                  <el-tooltip :content="focusReading ? '退出专注阅读' : '专注阅读模式'" placement="bottom">
                    <el-button
                      size="small"
                      circle
                      :type="focusReading ? 'primary' : 'default'"
                      :plain="!focusReading"
                      :icon="FullScreen"
                      @click="toggleFocusReading"
                    />
                  </el-tooltip>
                  <el-tooltip v-if="activeDocSnapshots.length > 0" content="撤回上次写入" placement="bottom">
                    <el-button
                      size="small"
                      circle
                      type="warning"
                      plain
                      :icon="RefreshLeft"
                      @click="handleUndoLastWrite()"
                    />
                  </el-tooltip>
                  <el-tooltip
                    v-if="activeDocSnapshots.length > 0"
                    :content="`历史版本 (${activeDocSnapshots.length})`"
                    placement="bottom"
                  >
                    <el-button
                      size="small"
                      circle
                      plain
                      :icon="Clock"
                      @click="snapshotDialogVisible = true"
                    />
                  </el-tooltip>
                  <el-tooltip v-if="editingDoc" content="插入流程图模板" placement="bottom">
                    <el-button
                      size="small"
                      circle
                      plain
                      :icon="Share"
                      @click="insertMermaidTemplate('flowchart')"
                    />
                  </el-tooltip>
                  <el-tooltip v-if="editingDoc" content="插入业务表 ER 图模板" placement="bottom">
                    <el-button
                      size="small"
                      circle
                      plain
                      :icon="Grid"
                      @click="insertMermaidTemplate('er')"
                    />
                  </el-tooltip>
                  <el-tooltip v-if="activeProject.docs.length > 1" content="删除当前文档" placement="bottom">
                    <el-button
                      size="small"
                      circle
                      type="danger"
                      plain
                      :icon="Delete"
                      @click="handleDeleteDoc(activeDoc)"
                    />
                  </el-tooltip>
                  <el-tooltip :content="editingDoc ? '完成预览' : '编辑文档'" placement="bottom">
                    <el-button
                      size="small"
                      circle
                      :type="editingDoc ? 'primary' : 'default'"
                      :plain="!editingDoc"
                      :icon="editingDoc ? Check : EditPen"
                      @click="editingDoc = !editingDoc"
                    />
                  </el-tooltip>
                </div>
              </div>

              <!-- 顶部极细阅读进度条 -->
              <div v-if="!editingDoc && activeDocContent.trim()" class="h-0.5 w-full bg-slate-100 rounded-full overflow-hidden shrink-0">
                <div
                  class="h-full bg-blue-600 transition-all duration-150"
                  :style="{ width: `${readingProgress}%` }"
                />
              </div>

              <div class="relative flex-1 min-h-0 flex flex-col">
              <div
                ref="docScrollRef"
                class="flex-1 min-h-0 overflow-y-auto pr-1"
                @scroll="handleDocScroll"
              >
                <el-input
                  v-if="editingDoc"
                  v-model="activeDocContent"
                  type="textarea"
                  :autosize="{ minRows: 20, maxRows: 50 }"
                  placeholder="支持 Markdown 与 ```mermaid / ```markmap / ```echarts / ```study_steps / ```study_quiz，点击右上角勾选图标查看渲染效果..."
                />
                <div
                  v-else-if="activeDocContent.trim()"
                  class="rounded-2xl bg-white border border-slate-200/80 px-8 py-7 mx-auto transition-all"
                  :class="focusReading ? 'max-w-3xl shadow-sm' : 'max-w-4xl'"
                >
                  <MarkdownWithMermaid
                    :content="activeDocContent"
                    heading-id-prefix="proj-heading-"
                    :font-size="readingFontSize"
                    @ask-node="handleAskNode"
                  />
                </div>
                <div
                  v-else
                  class="rounded-2xl border border-dashed border-slate-200 bg-slate-50/50 p-10 text-center space-y-3 max-w-2xl mx-auto mt-6"
                >
                  <div class="text-sm font-semibold text-slate-700">「{{ activeDoc.title }}」暂无内容</div>
                  <p class="text-xs text-slate-500 max-w-md mx-auto leading-6">
                    点击右上角「打开 AI 助手」对话梳理业务流程或表结构，再一键「覆盖当前文档」或「另存为新文档」；也可以直接开始手动编写。
                  </p>
                  <div class="flex items-center justify-center gap-2 flex-wrap">
                    <el-button size="small" type="primary" :icon="ChatDotRound" @click="toggleAiPanel">
                      打开 AI 助手帮我梳理
                    </el-button>
                    <el-button size="small" plain :icon="EditPen" @click="editingDoc = true">
                      手动编写
                    </el-button>
                    <el-button size="small" plain :icon="Share" @click="insertMermaidTemplate('flowchart')">
                      插入流程图模板
                    </el-button>
                    <el-button size="small" plain :icon="Grid" @click="insertMermaidTemplate('er')">
                      插入业务表 ER 图模板
                    </el-button>
                  </div>
                </div>
              </div>
              <button
                v-if="readingProgress > 15 && !editingDoc"
                type="button"
                class="absolute right-4 bottom-4 h-9 px-3 rounded-full bg-white/95 border border-slate-200 shadow-md text-xs font-medium text-slate-600 hover:text-blue-600 hover:border-blue-300 flex items-center gap-1 cursor-pointer transition"
                @click="scrollDocToTop"
              >
                <Top class="w-3.5 h-3.5" />
                <span>顶部</span>
              </button>
              </div>
            </div>
          </div>

          <!-- Tab 2: 项目档案与亮点（同步到简历的数据源） -->
          <div v-else class="flex-1 min-h-0 overflow-y-auto space-y-3 pr-1 text-xs max-w-4xl">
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
                <label class="text-[11px] font-medium text-slate-500">{{ isStudyMode ? '项目核心亮点' : 'STAR 核心亮点（同步到简历时自动带入）' }}</label>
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

        <!-- 右侧：按需呼出的 AI 项目学习助手（默认收起，不挤压正文阅读） -->
        <div
          v-show="aiPanelOpen && !focusReading"
          class="w-[420px] xl:w-[470px] shrink-0 app-card p-3.5 flex flex-col gap-2.5 min-h-0 overflow-hidden"
        >
          <div class="flex items-center justify-between gap-2 pb-2 border-b border-slate-100 shrink-0">
            <div class="flex items-center gap-2 min-w-0 flex-1">
              <div class="w-7 h-7 rounded-xl bg-gradient-to-br from-blue-600 to-sky-500 text-white flex items-center justify-center shrink-0 shadow-sm">
                <ChatDotRound class="w-3.5 h-3.5" />
              </div>
              <div class="min-w-0">
                <div class="text-xs font-bold text-slate-900 truncate">AI 文档助手</div>
                <el-tooltip
                  :content="`当前上下文占用约 ${formatTokenCount(contextUsage.usedTokens)} / ${formatTokenCount(contextUsage.budgetTokens)} tokens（活跃 ${contextUsage.activeMessageCount} 条，已压缩 ${contextUsage.compactedCount} 条；达到 75% 时自动压缩）`"
                  placement="bottom"
                >
                  <div class="inline-flex items-center gap-1.5 mt-0.5 cursor-default">
                    <span
                      class="w-1.5 h-1.5 rounded-full"
                      :class="
                        contextUsage.level === 'danger'
                          ? 'bg-rose-500'
                          : contextUsage.level === 'warn'
                            ? 'bg-amber-500'
                            : 'bg-emerald-500'
                      "
                    />
                    <span class="text-[10px] font-mono text-slate-500">
                      上下文 {{ contextUsage.percent }}% · {{ formatTokenCount(contextUsage.usedTokens) }}/{{ formatTokenCount(contextUsage.budgetTokens) }}
                    </span>
                  </div>
                </el-tooltip>
              </div>
            </div>

            <div class="flex items-center gap-1 shrink-0">
              <el-tooltip content="主动压缩上下文（保留最近对话与关键结论）" placement="bottom">
                <el-button
                  size="small"
                  circle
                  plain
                  :icon="Brush"
                  :loading="compactingChat"
                  :disabled="chatSending"
                  @click="compactCurrentChat(false)"
                />
              </el-tooltip>
              <el-tooltip content="新建对话" placement="bottom">
                <el-button
                  size="small"
                  circle
                  plain
                  :icon="Plus"
                  :disabled="chatSending"
                  @click="handleCreateChatSession"
                />
              </el-tooltip>
              <el-tooltip :content="`会话列表 (${chatSessions.length})`" placement="bottom">
                <el-button
                  size="small"
                  circle
                  plain
                  :icon="Clock"
                  @click="chatHistoryDrawerVisible = true"
                />
              </el-tooltip>
              <el-tooltip content="收起 AI 助手" placement="bottom">
                <el-button size="small" circle text :icon="Close" @click="toggleAiPanel" />
              </el-tooltip>
            </div>
          </div>

          <div
            v-if="activeChatSession?.contextSummary"
            class="px-2.5 py-1 rounded-lg bg-slate-50 border border-slate-200/70 text-[10.5px] text-slate-500 flex items-center justify-between gap-2 shrink-0"
          >
            <span class="truncate">已压缩 {{ activeChatSession.compactedCount || 0 }} 条早期消息为上下文摘要</span>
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
                class="max-w-[95%] rounded-2xl px-4 py-3 text-[13px] leading-relaxed"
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
                <CollapsibleAiMessage v-else :streaming="false">
                  <MarkdownWithMermaid :content="m.content" compact @ask-node="handleAskNode" />
                </CollapsibleAiMessage>

                <div v-if="m.cancelled" class="mt-1.5 text-[10px] text-amber-600">（本次回复已手动停止）</div>

                <!-- AI 回复快捷操作条 -->
                <div
                  v-if="m.role === 'assistant' && idx > 0"
                  class="mt-2 pt-1.5 border-t border-slate-200/60 flex items-center gap-2 text-[11px] text-slate-500"
                >
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 hover:text-blue-600 cursor-pointer transition"
                    @click="copyAiReply(m.content)"
                  >
                    <DocumentCopy class="w-3 h-3" />
                    <span>复制全文</span>
                  </button>
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 hover:text-blue-600 cursor-pointer transition"
                    @click="saveAiReplyAsDoc(m.content)"
                  >
                    <Document class="w-3 h-3" />
                    <span>存为文档</span>
                  </button>
                  <button
                    type="button"
                    class="inline-flex items-center gap-1 hover:text-blue-600 cursor-pointer transition"
                    @click="saveAiReplyAsSummary(m.content)"
                  >
                    <Reading class="w-3 h-3" />
                    <span>存为小结</span>
                  </button>
                </div>

                <!-- DEC-005：待确认的文档变更清单卡片（必须由用户点击确认后才执行） -->
                <div
                  v-if="m.role === 'assistant' && m.pendingActions?.length && m.pendingStatus !== 'applied'"
                  class="mt-2.5 rounded-xl border p-2.5 space-y-2"
                  :class="
                    m.pendingStatus === 'dismissed'
                      ? 'bg-slate-100/70 border-slate-200 text-slate-500'
                      : 'bg-amber-50/70 border-amber-200/90 text-slate-800'
                  "
                >
                  <div class="flex items-center justify-between gap-2">
                    <span class="text-[11px] font-semibold" :class="m.pendingStatus === 'dismissed' ? 'text-slate-500' : 'text-amber-800'">
                      {{ m.pendingStatus === 'dismissed' ? '已忽略本次文档变更建议' : `待确认的文档变更 (${m.pendingActions.length} 项)` }}
                    </span>
                  </div>
                  <div class="space-y-1">
                    <div
                      v-for="(act, ai) in m.pendingActions"
                      :key="ai"
                      class="px-2 py-1 rounded-lg bg-white/90 border border-slate-200/70 text-[11px] flex items-center gap-2"
                    >
                      <span
                        class="px-1.5 py-0.5 rounded text-[10px] font-semibold shrink-0"
                        :class="
                          describePendingAction(act).danger
                            ? 'bg-rose-50 text-rose-700 border border-rose-200'
                            : 'bg-blue-50 text-blue-700 border border-blue-200/70'
                        "
                      >
                        {{ describePendingAction(act).badge }}
                      </span>
                      <span class="truncate text-slate-700">{{ describePendingAction(act).path }}</span>
                    </div>
                  </div>
                  <div v-if="m.pendingStatus === 'pending'" class="flex items-center justify-end gap-2 pt-1">
                    <el-button size="small" plain @click="dismissPendingActions(m)">暂不执行</el-button>
                    <el-button size="small" type="primary" :icon="Check" @click="confirmPendingActions(m)">确认执行变更</el-button>
                  </div>
                </div>

                <!-- 已确认执行的目录/文档 Change Batch 清单卡片（支持点击跳转与一键全部撤回） -->
                <div
                  v-if="m.role === 'assistant' && m.changeBatch?.items?.length"
                  class="mt-2.5 rounded-xl border p-2.5 space-y-2"
                  :class="
                    m.changeBatch.reverted
                      ? 'bg-slate-100/70 border-slate-200 text-slate-500'
                      : 'bg-blue-50/60 border-blue-200/80 text-slate-800'
                  "
                >
                  <div class="flex items-center justify-between gap-2">
                    <span class="text-[11px] font-semibold flex items-center gap-1.5" :class="m.changeBatch.reverted ? 'text-slate-500' : 'text-blue-700'">
                      <Check class="w-3.5 h-3.5" />
                      {{ m.changeBatch.reverted ? '已撤回本次全部变更' : `已执行落库 ${m.changeBatch.items.length} 项变更` }}
                    </span>
                    <el-button
                      v-if="!m.changeBatch.reverted"
                      size="small"
                      type="warning"
                      text
                      :icon="RefreshLeft"
                      @click="handleRevertChangeBatch(m)"
                    >
                      一键撤回
                    </el-button>
                  </div>
                  <div class="space-y-1">
                    <button
                      v-for="(item, ci) in m.changeBatch.items"
                      :key="ci"
                      type="button"
                      class="w-full text-left px-2 py-1 rounded-lg text-[11px] flex items-center justify-between gap-2 transition"
                      :class="
                        item.docId && !m.changeBatch.reverted
                          ? 'bg-white/90 hover:bg-blue-100/70 text-slate-700 cursor-pointer border border-blue-100'
                          : 'bg-white/60 text-slate-500 cursor-default border border-transparent'
                      "
                      @click="!m.changeBatch.reverted && jumpToDocById(item.docId)"
                    >
                      <span class="truncate">{{ item.label }}</span>
                      <span v-if="item.docId && !m.changeBatch.reverted" class="text-[10px] text-blue-600 shrink-0">查看</span>
                    </button>
                  </div>
                </div>
              </div>
            </div>

            <div v-if="chatSending" class="flex flex-col items-start">
              <div class="max-w-[95%] min-w-[200px] rounded-2xl rounded-bl-md px-4 py-3 text-[13px] bg-white border border-slate-200/90 shadow-2xs text-slate-800 space-y-2.5">
                <ToolActivityTimeline v-if="chatActivities.length > 0" :activities="chatActivities" :running="true" />
                <div v-if="!chatStreaming && chatActivities.length === 0" class="flex items-center gap-2 text-slate-500 py-0.5">
                  <span class="typing-dots"><span /><span /><span /></span>
                  <span>正在梳理项目上下文...</span>
                </div>
                <div v-if="streamingView.visibleMarkdown" class="md-body text-[13px]" v-html="renderMd(streamingView.visibleMarkdown)" />
                <div
                  v-if="streamingView.inActionBlock || streamingView.liveHints.length > 0"
                  class="rounded-xl bg-blue-50/70 border border-blue-200/80 px-3 py-2 text-[11px] text-blue-800 space-y-1"
                >
                  <div class="font-semibold flex items-center gap-1.5">
                    <span class="w-1.5 h-1.5 rounded-full bg-blue-600 animate-pulse" />
                    <span>正在整理待确认的文档变更方案...</span>
                  </div>
                  <div v-for="(h, hi) in streamingView.liveHints" :key="hi" class="truncate text-blue-700/90 pl-3">
                    • {{ h }}
                  </div>
                </div>
              </div>
            </div>
          </div>

          <div class="pt-1 shrink-0 space-y-1.5">
            <!-- 可视化引导学习快捷指令 -->
            <div class="flex flex-wrap gap-1.5">
              <button
                v-for="chip in VISUAL_STUDY_CHIPS"
                :key="chip.label"
                type="button"
                class="px-2.5 py-1 rounded-full bg-blue-50/80 hover:bg-blue-100 text-blue-700 border border-blue-200/70 text-[11px] font-medium transition cursor-pointer disabled:opacity-40"
                :disabled="chatSending"
                @click="sendProjectChat(chip.prompt)"
              >
                {{ chip.label }}
              </button>
            </div>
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
                placeholder="让 AI 梳理业务流程、画 Mermaid 流程图或业务表 ER 图..."
                :disabled="chatSending"
                @input="autoResizeChatInput"
                @keydown="handleChatKeydown"
              />

              <div class="flex items-center justify-between gap-2 pt-1.5 mt-1 border-t border-slate-100/80">
                <div class="flex items-center gap-1 min-w-0">
                  <ModelSwitcher :disabled="chatSending" placement="top-start" compact />
                  <el-tooltip content="上传参考文档（需求文档 / 设计稿 / 表结构 SQL）" placement="top">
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
                  <span class="hidden xl:inline text-[10px] text-slate-400 select-none">Enter 发送</span>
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

    <!-- 文档历史版本快照弹窗 -->
    <el-dialog v-model="snapshotDialogVisible" :title="`历史版本 · ${activeDoc?.title || ''}`" width="620px">
      <div v-if="activeDocSnapshots.length === 0" class="py-8 text-center text-xs text-slate-400">
        暂无历史快照
      </div>
      <div v-else class="space-y-2.5 max-h-[60vh] overflow-y-auto pr-1">
        <div
          v-for="(snap, idx) in activeDocSnapshots"
          :key="snap.id"
          class="rounded-xl border border-slate-200/80 bg-slate-50/60 p-3.5 space-y-2"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2 text-xs">
              <span class="px-2 py-0.5 rounded-md bg-blue-50 text-blue-700 font-semibold">
                {{ idx === 0 ? '最近一次备份' : `备份 #${idx + 1}` }}
              </span>
              <span class="font-medium text-slate-700">{{ snap.reason }}</span>
            </div>
            <div class="flex items-center gap-2">
              <span class="text-[11px] font-mono text-slate-400">{{ formatShortTime(snap.createdAt) }}</span>
              <el-button size="small" type="primary" plain @click="handleUndoLastWrite(snap.id)">
                恢复此版本
              </el-button>
            </div>
          </div>
          <pre class="text-[11px] font-mono text-slate-600 bg-white border border-slate-200/70 rounded-lg p-2.5 max-h-28 overflow-y-auto whitespace-pre-wrap">{{ snap.content || '（空文档）' }}</pre>
        </div>
      </div>
    </el-dialog>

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

    <!-- 新建 / 编辑文档弹窗（含另存为新文档） -->
    <el-dialog
      v-model="docModalVisible"
      :title="docModalMode === 'edit' ? '编辑文档信息' : docModalMode === 'save-from-ai' ? '另存为新文档' : '新建项目文档'"
      width="460px"
    >
      <el-form label-position="top">
        <el-form-item label="文档标题">
          <el-input
            v-model="docModalForm.title"
            placeholder="例如：下单流程图 / 订单核心表结构 / 支付回调机制"
            @keyup.enter="confirmDocModal"
          />
        </el-form-item>
        <el-form-item label="所属业务分组（可选，留空放在顶层）">
          <el-select
            v-model="docModalForm.group"
            filterable
            allow-create
            default-first-option
            clearable
            placeholder="留空放在顶层，或选择/直接输入新分组名称（如：订单业务）"
            class="w-full"
          >
            <el-option v-for="g in existingGroups" :key="g" :label="g" :value="g" />
          </el-select>
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="docModalVisible = false">取消</el-button>
        <el-button type="primary" @click="confirmDocModal">
          {{ docModalMode === 'edit' ? '保存修改' : '确认创建' }}
        </el-button>
      </template>
    </el-dialog>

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
