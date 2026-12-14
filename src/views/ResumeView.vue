<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ChatDotRound,
  Check,
  Clock,
  CollectionTag,
  Cpu,
  Delete,
  Document,
  DocumentAdd,
  Download,
  EditPen,
  FolderOpened,
  MagicStick,
  Microphone,
  Plus,
  Printer,
  Promotion,
  RefreshLeft,
  Search,
} from '@element-plus/icons-vue';
import { marked } from 'marked';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  tauriApi,
  type ProjectScanSummary,
  type ResumeSummary,
  type SimpleChatTurn,
} from '../api/tauri';
import { renderResumeHtml, resumeToPlainText, type ResumeContent } from '../utils/resumeTemplates';

const emit = defineEmits<{
  (e: 'launch-interview', payload: { candidateName: string; resumeText: string }): void;
}>();

interface CoPilotMessage {
  role: 'user' | 'assistant';
  content: string;
  updatedResumeJson?: string | null;
  applied?: boolean;
}

const resumes = ref<ResumeSummary[]>([]);
const activeResumeId = ref<number | null>(null);
const activeTab = ref<'chat' | 'scan' | 'edit' | 'optimize' | 'versions'>('chat');
const previewScaleMode = ref<'fit' | number>('fit');
const previewCanvasRef = ref<HTMLElement | null>(null);
const previewCanvasWidth = ref(680);
let canvasObserver: ResizeObserver | null = null;

const actualPreviewScale = computed(() => {
  if (typeof previewScaleMode.value === 'number') {
    return previewScaleMode.value;
  }
  const available = Math.max(360, previewCanvasWidth.value - 36);
  return Number(Math.min(0.95, Math.max(0.54, available / 794)).toFixed(3));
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

const content = ref<ResumeContent>({
  basicInfo: { name: '', title: '', yearsOfExp: '', location: '', phone: '', email: '', website: '' },
  summary: '',
  skillGroups: [],
  workExperiences: [],
  projectExperiences: [],
  educations: [],
  certifications: [],
});

const activeVersions = computed(() => resumes.value.find((r) => r.id === activeResumeId.value)?.versions || []);
const previewHtml = computed(() => renderResumeHtml(content.value, doc.value.templateCode, doc.value.themeColor));
const previewFrameRef = ref<HTMLIFrameElement | null>(null);

// AI 实时对话状态
const chatMessages = ref<CoPilotMessage[]>([
  {
    role: 'assistant',
    content:
      '你好！我是你的简历实时打磨顾问。你可以直接告诉我你想改哪一段、补充什么经历，或者点击上方「扫描本机项目」深入分析整个代码仓库并提炼高分 STAR 项目经历。',
  },
]);
const chatInput = ref('');
const chatSending = ref(false);
const chatStreaming = ref('');
const chatScrollRef = ref<HTMLElement | null>(null);
let unlistenResumeChat: UnlistenFn | null = null;
let unlistenProjectAnalysis: UnlistenFn | null = null;
let unlistenResumeGenerate: UnlistenFn | null = null;

const streamingView = computed(() => {
  const raw = chatStreaming.value;
  if (!raw) return { text: '', generatingJson: false };
  const jsonIdx = raw.indexOf('```resume_json');
  if (jsonIdx !== -1) {
    return {
      text: raw.slice(0, jsonIdx).trim(),
      generatingJson: true,
    };
  }
  return { text: raw, generatingJson: false };
});

// 本机项目扫描与深度分析状态
const scanningProject = ref(false);
const scannedProject = ref<ProjectScanSummary | null>(null);
const selectedCorePaths = ref<string[]>([]);
const attachProjectToChat = ref(true);
const analyzingProject = ref(false);
const projectAnalysisStream = ref('');
const projectArchitectureReport = ref('');

// AI 从零生成弹窗
const genDialogVisible = ref(false);
const generating = ref(false);
const genStreamingCount = ref(0);
const genForm = ref({ title: '', targetRole: '', targetJd: '', rawBackground: '' });

// AI 诊断状态
const optimizing = ref(false);
const optResult = ref<{
  diagnosisScore: number;
  summaryComment: string;
  missingKeywords: string[];
  suggestions: Array<{ id: string; section: string; label: string; reason: string; before: string; after: string }>;
} | null>(null);

const colorPresets = ['#2563eb', '#0284c7', '#1d4ed8', '#0f766e', '#0891b2', '#1e293b'];
const templateOptions = [
  { code: 'modern-minimal', label: '现代极简' },
  { code: 'executive-two-col', label: '高管双栏' },
  { code: 'tech-dev', label: '技术极客' },
  { code: 'classic-clean', label: '经典名校' },
];

function renderMd(md: string): string {
  return marked.parse(md || '', { async: false }) as string;
}

function scrollChatToBottom() {
  nextTick(() => {
    if (chatScrollRef.value) {
      chatScrollRef.value.scrollTop = chatScrollRef.value.scrollHeight;
    }
  });
}

async function refreshList(selectId?: number) {
  resumes.value = await tauriApi.listResumes();
  const target = selectId
    ? resumes.value.find((r) => r.id === selectId)
    : resumes.value.find((r) => r.id === activeResumeId.value) || resumes.value[0];
  if (target) {
    selectResume(target);
  } else {
    activeResumeId.value = null;
  }
}

function selectResume(r: ResumeSummary) {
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
  const latest = r.versions[0];
  if (latest) {
    try {
      content.value = JSON.parse(latest.contentJson) as ResumeContent;
    } catch {
      // ignore
    }
  }
  optResult.value = null;
}

async function createBlank() {
  const id = await tauriApi.createResume('我的专业简历', '高级 Java 后端开发工程师');
  await refreshList(id);
  ElMessage.success('已创建示例简历');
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
  ElMessage.success(createNewVersion ? '已生成全新不可变版本快照' : '草稿已保存');
}

const effectiveProjectContext = computed(() => {
  const proj = scannedProject.value;
  if (!proj) return '';

  const allPaths = proj.coreFiles.map((f) => f.relativePath);
  const selectedSet = new Set(selectedCorePaths.value);
  const isAllSelected =
    allPaths.length > 0 &&
    allPaths.length === selectedSet.size &&
    allPaths.every((p) => selectedSet.has(p));

  let baseCtx = '';
  if (isAllSelected || proj.coreFiles.length === 0) {
    baseCtx = proj.promptContext;
  } else {
    const lines: string[] = [
      `## 全项目代码级扫描报告：${proj.projectName}`,
      `- 项目路径：${proj.rootPath}`,
      `- 工程规模：${proj.fileCount} 个文件，约 ${proj.totalLines} 行源码/配置，${proj.modules.length} 个功能模块`,
      proj.techStack.length ? `- 全栈技术栈：${proj.techStack.join(' / ')}` : '',
      proj.languages.length
        ? `- 语言分布：${proj.languages.map((l) => `${l.language}(${l.count}文件/${l.lines}行)`).join(', ')}`
        : '',
      '',
      '### 模块架构拆解',
      ...proj.modules.slice(0, 18).map(
        (m) => `- \`${m.path}\` [${m.role}]: ${m.fileCount} 个文件, ${m.lineCount} 行, 主语言 ${m.primaryLanguage}`,
      ),
      '',
      proj.directoryTree ? `### 深层目录结构\n\`\`\`\n${proj.directoryTree.slice(0, 2400)}\n\`\`\`` : '',
      proj.apiEndpoints.length
        ? `### 识别到的接口 / 命令 / 路由能力\n${proj.apiEndpoints.slice(0, 35).map((e) => `- ${e}`).join('\n')}`
        : '',
      proj.dataModels.length
        ? `### 识别到的数据模型与存储表结构\n${proj.dataModels.slice(0, 25).map((d) => `- ${d}`).join('\n')}`
        : '',
      proj.gitCommits.length
        ? `### 最近 Git 工程提交记录\n${proj.gitCommits.slice(0, 18).map((c) => `- ${c}`).join('\n')}`
        : '',
      '',
      '### 用户勾选重点分析的核心源码摘录',
      ...proj.coreFiles
        .filter((f) => selectedSet.has(f.relativePath))
        .map((f) => {
          const sym = f.symbols.length ? ` | 关键符号: ${f.symbols.join(', ')}` : '';
          return `#### ${f.relativePath} [${f.category} · ${f.language} · ${f.lineCount}行${sym}]\n\`\`\`\n${f.snippet}\n\`\`\``;
        }),
    ];
    baseCtx = lines.filter(Boolean).join('\n').slice(0, 18000);
  }

  if (projectArchitectureReport.value.trim()) {
    return `${baseCtx}\n\n### AI 深度架构白皮书提炼\n${projectArchitectureReport.value.slice(0, 5000)}`.slice(0, 18000);
  }
  return baseCtx;
});

function fileCategoryLabel(cat: string): string {
  const m: Record<string, string> = {
    api: '接口/命令',
    core_logic: '核心引擎',
    data_layer: '数据/存储',
    ui_view: '前端视图',
    entrypoint: '入口引导',
    manifest: '配置清单',
    infra: '构建/CI',
    docs: '文档',
    test: '测试',
    source: '源码',
  };
  return m[cat] || cat;
}

async function handleScanLocalProject() {
  const dir = await tauriApi.pickDirectory();
  if (!dir) return;
  scanningProject.value = true;
  activeTab.value = 'scan';
  projectArchitectureReport.value = '';
  projectAnalysisStream.value = '';
  try {
    const summary = await tauriApi.scanLocalProject(dir);
    scannedProject.value = summary;
    selectedCorePaths.value = summary.coreFiles.map((f) => f.relativePath);
    attachProjectToChat.value = true;
    ElMessage.success(
      `已深度扫描「${summary.projectName}」（${summary.fileCount} 个文件 · ${summary.totalLines.toLocaleString()} 行 · ${summary.modules.length} 个模块）`,
    );
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    scanningProject.value = false;
  }
}

async function runProjectArchitectureAnalysis() {
  if (!scannedProject.value || analyzingProject.value) return;
  analyzingProject.value = true;
  projectAnalysisStream.value = '';
  projectArchitectureReport.value = '';
  try {
    const report = await tauriApi.analyzeProjectArchitecture(
      effectiveProjectContext.value,
      doc.value.targetRole || '高级软件开发工程师',
    );
    projectArchitectureReport.value = report;
    ElMessage.success('已完成全项目架构白皮书提炼，可直接带入对话或生成简历');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    analyzingProject.value = false;
    projectAnalysisStream.value = '';
  }
}

async function sendProjectToChat() {
  if (!scannedProject.value) return;
  if (!activeResumeId.value) {
    await createBlank();
  }
  attachProjectToChat.value = true;
  activeTab.value = 'chat';
  await sendResumeChat(
    `请全面结合我刚扫描的本地项目「${scannedProject.value.projectName}」的所有功能模块、接口与数据模型、跨模块核心源码实现与工程规模（${scannedProject.value.fileCount} 文件 / ${scannedProject.value.totalLines} 行），为我提炼全面且有技术深度的 STAR 项目经历，并更新专业技能标签，合并到我的当前简历中（不要只停留在 README 表面介绍）。`,
  );
}

function generateResumeFromScannedProject() {
  if (!scannedProject.value) return;
  genForm.value = {
    title: `${scannedProject.value.projectName}-全栈工程简历`,
    targetRole: doc.value.targetRole || '高级软件开发工程师',
    targetJd: doc.value.targetJd || '',
    rawBackground: effectiveProjectContext.value,
  };
  genDialogVisible.value = true;
}

async function sendResumeChat(presetMessage?: string) {
  if (!activeResumeId.value || chatSending.value) return;
  const msg = (presetMessage ?? chatInput.value).trim();
  if (!msg) return;

  const history: SimpleChatTurn[] = chatMessages.value.map((m) => ({
    role: m.role,
    content: m.content,
  }));

  chatMessages.value.push({ role: 'user', content: msg });
  chatInput.value = '';
  chatSending.value = true;
  chatStreaming.value = '';
  scrollChatToBottom();

  try {
    const res = await tauriApi.resumeChatRefine({
      resumeJson: JSON.stringify(content.value),
      targetRole: doc.value.targetRole || '技术岗位',
      history,
      userMessage: msg,
      projectContext: attachProjectToChat.value ? effectiveProjectContext.value || null : null,
    });
    chatMessages.value.push({
      role: 'assistant',
      content: res.reply,
      updatedResumeJson: res.updatedResumeJson,
      applied: false,
    });
    scrollChatToBottom();
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    chatSending.value = false;
    chatStreaming.value = '';
  }
}

function applyChatResumeUpdate(msg: CoPilotMessage) {
  if (!msg.updatedResumeJson) return;
  try {
    const parsed = JSON.parse(msg.updatedResumeJson) as ResumeContent;
    content.value = {
      basicInfo: parsed.basicInfo || content.value.basicInfo,
      summary: parsed.summary ?? content.value.summary,
      skillGroups: Array.isArray(parsed.skillGroups) ? parsed.skillGroups : content.value.skillGroups,
      workExperiences: Array.isArray(parsed.workExperiences)
        ? parsed.workExperiences
        : content.value.workExperiences,
      projectExperiences: Array.isArray(parsed.projectExperiences)
        ? parsed.projectExperiences
        : content.value.projectExperiences,
      educations: Array.isArray(parsed.educations) ? parsed.educations : content.value.educations,
      certifications: Array.isArray(parsed.certifications) ? parsed.certifications : content.value.certifications,
    };
    msg.applied = true;
    ElMessage.success('已同步到简历预览，记得点击右上角「保存草稿」或「存为新版本」');
  } catch (e: unknown) {
    ElMessage.error(`应用简历数据失败：${String(e)}`);
  }
}

async function submitAiGenerate() {
  if (!genForm.value.targetRole.trim() || !genForm.value.rawBackground.trim()) {
    ElMessage.warning('请填写目标岗位和个人背景草稿');
    return;
  }
  generating.value = true;
  genStreamingCount.value = 0;
  try {
    const id = await tauriApi.aiGenerateResume(
      genForm.value.title,
      genForm.value.targetRole,
      genForm.value.targetJd,
      genForm.value.rawBackground,
    );
    genDialogVisible.value = false;
    genForm.value = { title: '', targetRole: '', targetJd: '', rawBackground: '' };
    await refreshList(id);
    ElMessage.success('AI 已按 STAR 法则生成结构化简历');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    generating.value = false;
    genStreamingCount.value = 0;
  }
}

async function runAiOptimize() {
  if (!activeResumeId.value) return;
  optimizing.value = true;
  try {
    optResult.value = await tauriApi.aiOptimizeResume(
      doc.value.targetRole,
      doc.value.targetJd,
      JSON.stringify(content.value),
    );
    ElMessage.success('AI 简历诊断已完成');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    optimizing.value = false;
  }
}

async function rollbackVersion(versionId: number, versionNo: number) {
  if (!activeResumeId.value) return;
  try {
    await ElMessageBox.confirm(`确认无损回滚至 v${versionNo}？系统会生成全新版本，不丢失任何历史记录。`, '无损回滚', {
      type: 'info',
      confirmButtonText: '确认回滚',
      cancelButtonText: '取消',
    });
    await tauriApi.rollbackResumeVersion(activeResumeId.value, versionId);
    await refreshList(activeResumeId.value);
    ElMessage.success(`已无损回滚自 v${versionNo}`);
  } catch {
    // cancelled
  }
}

async function removeCurrentResume() {
  if (!activeResumeId.value) return;
  try {
    await ElMessageBox.confirm('确认删除当前简历及全部历史版本吗？删除后无法恢复。', '删除简历', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteResume(activeResumeId.value);
    activeResumeId.value = null;
    await refreshList();
    ElMessage.success('已删除简历');
  } catch {
    // cancelled
  }
}

async function exportHtml() {
  const path = await tauriApi.pickSavePath(`${doc.value.title || 'resume'}.html`, 'html');
  if (!path) return;
  await tauriApi.saveTextFile(path, previewHtml.value);
  ElMessage.success('已导出 HTML 简历');
}

async function exportMarkdown() {
  const path = await tauriApi.pickSavePath(`${doc.value.title || 'resume'}.md`, 'md');
  if (!path) return;
  await tauriApi.saveTextFile(path, resumeToPlainText(content.value));
  ElMessage.success('已导出 Markdown 简历');
}

function printPdf() {
  previewFrameRef.value?.contentWindow?.print();
}

function launchInterview() {
  emit('launch-interview', {
    candidateName: content.value.basicInfo?.name || '候选人',
    resumeText: resumeToPlainText(content.value),
  });
}

watch(
  previewCanvasRef,
  (el) => {
    if (!canvasObserver) return;
    canvasObserver.disconnect();
    if (el) {
      previewCanvasWidth.value = el.clientWidth || 680;
      canvasObserver.observe(el);
    }
  },
  { flush: 'post' },
);

onMounted(async () => {
  await refreshList();
  if (typeof ResizeObserver !== 'undefined') {
    canvasObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        if (entry.contentRect.width > 0) {
          previewCanvasWidth.value = entry.contentRect.width;
        }
      }
    });
    if (previewCanvasRef.value) {
      canvasObserver.observe(previewCanvasRef.value);
    }
  }
  try {
    unlistenResumeChat = await tauriApi.onResumeChatStream((payload) => {
      if (chatSending.value) {
        chatStreaming.value += payload.delta;
        scrollChatToBottom();
      }
    });
    unlistenProjectAnalysis = await tauriApi.onProjectAnalysisStream((payload) => {
      if (analyzingProject.value) {
        projectAnalysisStream.value += payload.delta;
      }
    });
    unlistenResumeGenerate = await tauriApi.onResumeGenerateStream((payload) => {
      if (generating.value) {
        genStreamingCount.value += payload.delta.length;
      }
    });
  } catch {
    // ignore outside tauri
  }
});

onBeforeUnmount(() => {
  if (canvasObserver) {
    canvasObserver.disconnect();
    canvasObserver = null;
  }
  if (unlistenResumeChat) {
    unlistenResumeChat();
    unlistenResumeChat = null;
  }
  if (unlistenProjectAnalysis) {
    unlistenProjectAnalysis();
    unlistenProjectAnalysis = null;
  }
  if (unlistenResumeGenerate) {
    unlistenResumeGenerate();
    unlistenResumeGenerate = null;
  }
});
</script>

<template>
  <div class="h-full flex flex-col overflow-hidden p-4 gap-3.5">
    <!-- 顶部克制蓝白工具栏 -->
    <div class="app-card px-4 py-2.5 flex flex-wrap items-center justify-between gap-2.5 shrink-0">
      <div class="flex flex-wrap items-center gap-2">
        <el-select
          v-if="resumes.length > 0"
          :model-value="activeResumeId"
          size="small"
          style="width: 215px"
          @change="(id: number) => { const r = resumes.find(x => x.id === id); if (r) selectResume(r); }"
        >
          <el-option v-for="r in resumes" :key="r.id" :label="`${r.title} · v${r.currentVersionNo}`" :value="r.id" />
        </el-select>
        <el-button size="small" :icon="Plus" @click="createBlank">新建示例</el-button>
        <el-button size="small" :icon="FolderOpened" :loading="scanningProject" @click="handleScanLocalProject">
          扫描本机项目
        </el-button>
        <el-button size="small" type="primary" :icon="MagicStick" @click="genDialogVisible = true">
          AI 从零生成
        </el-button>
      </div>

      <div v-if="activeResumeId" class="flex flex-wrap items-center gap-2">
        <el-button size="small" :icon="Document" @click="saveDraft(false)">保存草稿</el-button>
        <el-button size="small" type="primary" plain :icon="CollectionTag" @click="saveDraft(true)">
          存为新版本
        </el-button>
        <el-button size="small" type="primary" plain :icon="Microphone" @click="launchInterview">
          模拟面试
        </el-button>
        <el-button size="small" type="danger" text :icon="Delete" @click="removeCurrentResume">
          删除
        </el-button>
      </div>
    </div>

    <div v-if="!activeResumeId" class="app-card flex-1 flex items-center justify-center py-16">
      <el-empty description="还没有简历，点击上方「扫描本机项目」「AI 从零生成」或「新建示例」开始" />
    </div>

    <!-- 主工作台 -->
    <div v-else class="flex-1 min-h-0 grid grid-cols-1 lg:grid-cols-12 gap-4">
      <!-- 左侧：实时对话 / 扫描项目 / 表单编辑 / 诊断 / 版本 -->
      <div class="lg:col-span-5 app-card p-4 flex flex-col min-h-0 overflow-hidden">
        <!-- 紧凑蓝白分段标签 -->
        <div class="flex items-center gap-1 p-1 rounded-xl bg-slate-100/90 mb-3 shrink-0">
          <button
            v-for="tab in [
              { key: 'chat', label: 'AI 对话', icon: ChatDotRound },
              { key: 'scan', label: '项目扫描', icon: FolderOpened, dot: Boolean(scannedProject) },
              { key: 'edit', label: '表单编辑', icon: EditPen },
              { key: 'optimize', label: 'AI 诊断', icon: Search },
              { key: 'versions', label: `版本(${activeVersions.length})`, icon: Clock },
            ]"
            :key="tab.key"
            type="button"
            @click="activeTab = tab.key as typeof activeTab"
            class="relative flex-1 flex items-center justify-center gap-1 py-1.5 px-1.5 rounded-lg text-[11px] font-medium transition-all cursor-pointer whitespace-nowrap"
            :class="
              activeTab === tab.key
                ? 'bg-white text-blue-700 shadow-xs font-semibold'
                : 'text-slate-600 hover:text-slate-900'
            "
          >
            <el-icon :size="13"><component :is="tab.icon" /></el-icon>
            <span>{{ tab.label }}</span>
            <span v-if="tab.dot" class="w-1.5 h-1.5 rounded-full bg-emerald-500" />
          </button>
        </div>

        <!-- Tab 1: AI 实时对话打磨简历 -->
        <div v-if="activeTab === 'chat'" class="flex-1 min-h-0 flex flex-col">
          <!-- 已关联本地项目提示条 -->
          <div
            v-if="scannedProject"
            class="mb-2.5 px-3 py-2 rounded-xl bg-blue-50/80 border border-blue-100 flex items-center justify-between gap-2 text-xs shrink-0"
          >
            <div class="flex items-center gap-2 min-w-0">
              <el-icon class="text-blue-600 shrink-0"><FolderOpened /></el-icon>
              <span class="truncate text-slate-700">
                已扫描：<strong class="text-blue-700">{{ scannedProject.projectName }}</strong>
                <span class="text-slate-500 ml-1">({{ selectedCorePaths.length }} 核心源码)</span>
              </span>
            </div>
            <el-checkbox v-model="attachProjectToChat" size="small">带入全项目上下文</el-checkbox>
          </div>

          <!-- 聊天消息流 -->
          <div ref="chatScrollRef" class="flex-1 min-h-0 overflow-y-auto space-y-3 pr-1 pb-2">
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
                    ? 'bg-blue-600 text-white shadow-xs'
                    : 'bg-slate-50 border border-slate-200/80 text-slate-800 md-body'
                "
              >
                <div v-if="m.role === 'user'" class="whitespace-pre-wrap">{{ m.content }}</div>
                <div v-else v-html="renderMd(m.content)" />
              </div>

              <!-- 一键应用 AI 生成的简历 JSON -->
              <div v-if="m.updatedResumeJson" class="mt-1.5 flex items-center gap-2">
                <el-button
                  size="small"
                  :type="m.applied ? 'success' : 'primary'"
                  :plain="m.applied"
                  :icon="Check"
                  @click="applyChatResumeUpdate(m)"
                >
                  {{ m.applied ? '已同步到右侧预览（可再次应用）' : '一键应用到简历预览' }}
                </el-button>
              </div>
            </div>

            <!-- 实时流式响应区 -->
            <div v-if="chatSending" class="flex items-start">
              <div class="max-w-[92%] rounded-2xl px-3.5 py-2.5 text-xs leading-relaxed bg-blue-50/70 border border-blue-200 text-slate-800 space-y-2">
                <div v-if="!chatStreaming" class="flex items-center gap-2 text-blue-700 py-0.5">
                  <span class="typing-dots"><span /><span /><span /></span>
                  <span>正在结合上下文流式生成中...</span>
                </div>
                <template v-else>
                  <div v-if="streamingView.text" class="md-body" v-html="renderMd(streamingView.text)" />
                  <div
                    v-if="streamingView.generatingJson"
                    class="flex items-center gap-2 text-[11px] font-medium text-blue-700 bg-white/80 border border-blue-200 rounded-lg px-2.5 py-1.5"
                  >
                    <span class="typing-dots"><span /><span /><span /></span>
                    <span>正在同步生成结构化简历 JSON 方案...</span>
                  </div>
                </template>
              </div>
            </div>
          </div>

          <!-- 快捷指令条 -->
          <div class="flex flex-wrap gap-1.5 pt-2 pb-2 border-t border-slate-100 shrink-0">
            <button
              type="button"
              class="px-2.5 py-1 rounded-lg bg-slate-50 hover:bg-blue-50 border border-slate-200/80 text-[11px] text-slate-600 hover:text-blue-700 cursor-pointer transition"
              @click="sendResumeChat('帮我按 STAR 法则润色所有工作经历和项目经历，强化量化指标')"
            >
              STAR 量化润色
            </button>
            <button
              type="button"
              class="px-2.5 py-1 rounded-lg bg-slate-50 hover:bg-blue-50 border border-slate-200/80 text-[11px] text-slate-600 hover:text-blue-700 cursor-pointer transition"
              @click="sendResumeChat('帮我重写个人简介，更简洁有力，突出核心架构能力')"
            >
              精简个人简介
            </button>
            <button
              v-if="scannedProject"
              type="button"
              class="px-2.5 py-1 rounded-lg bg-blue-50 hover:bg-blue-100 border border-blue-200 text-[11px] text-blue-700 font-medium cursor-pointer transition"
              @click="sendProjectToChat"
            >
              全项目源码提炼写入简历
            </button>
          </div>

          <!-- 对话输入框 -->
          <div class="flex gap-2 shrink-0">
            <el-input
              v-model="chatInput"
              type="textarea"
              :rows="2"
              resize="none"
              placeholder="告诉 AI 怎么改简历，例如：结合刚扫描项目的后端核心模块与数据库检索，提炼项目经历..."
              @keydown.enter.exact.prevent="sendResumeChat()"
            />
            <el-button
              type="primary"
              class="!h-auto !px-3.5"
              :icon="Promotion"
              :loading="chatSending"
              @click="sendResumeChat()"
            >
              发送
            </el-button>
          </div>
        </div>

        <!-- Tab 2: 全项目代码级扫描 -->
        <div v-else-if="activeTab === 'scan'" class="flex-1 min-h-0 overflow-y-auto space-y-3.5 pr-1">
          <div class="rounded-xl bg-gradient-to-br from-blue-50/80 to-sky-50/50 border border-blue-100 p-3.5 space-y-2">
            <div class="text-xs font-bold text-slate-900">全项目代码级深度扫描</div>
            <p class="text-[11px] text-slate-600 leading-relaxed">
              深入遍历仓库各层级源码模块（自动跳过 node_modules / target / .git 与密钥文件），提取模块划分、接口/命令、数据表结构、核心源码片段与 Git 工程脉络，避免只读 README 的片面总结。
            </p>
            <div class="flex flex-wrap items-center gap-2 pt-0.5">
              <el-button
                type="primary"
                size="small"
                :icon="FolderOpened"
                :loading="scanningProject"
                @click="handleScanLocalProject"
              >
                {{ scannedProject ? '重新选择项目目录' : '选择本机项目目录' }}
              </el-button>
              <el-button
                v-if="scannedProject"
                size="small"
                type="primary"
                plain
                :icon="Cpu"
                :loading="analyzingProject"
                @click="runProjectArchitectureAnalysis"
              >
                {{ analyzingProject ? 'AI 架构提炼中...' : 'AI 深度架构白皮书' }}
              </el-button>
            </div>
          </div>

          <div v-if="scannedProject" class="space-y-3 text-xs">
            <!-- 工程规模 4 宫格 -->
            <div class="grid grid-cols-4 gap-2">
              <div class="p-2.5 rounded-xl bg-slate-50 border border-slate-200/70">
                <div class="text-[10px] text-slate-500">文件数</div>
                <div class="text-sm font-bold text-slate-900 font-mono tabular-nums mt-0.5">
                  {{ scannedProject.fileCount.toLocaleString() }}
                </div>
              </div>
              <div class="p-2.5 rounded-xl bg-slate-50 border border-slate-200/70">
                <div class="text-[10px] text-slate-500">源码行数</div>
                <div class="text-sm font-bold text-blue-700 font-mono tabular-nums mt-0.5">
                  {{ scannedProject.totalLines.toLocaleString() }}
                </div>
              </div>
              <div class="p-2.5 rounded-xl bg-slate-50 border border-slate-200/70">
                <div class="text-[10px] text-slate-500">功能模块</div>
                <div class="text-sm font-bold text-slate-900 font-mono tabular-nums mt-0.5">
                  {{ scannedProject.modules.length }}
                </div>
              </div>
              <div class="p-2.5 rounded-xl bg-slate-50 border border-slate-200/70">
                <div class="text-[10px] text-slate-500">接口/表</div>
                <div class="text-sm font-bold text-slate-900 font-mono tabular-nums mt-0.5">
                  {{ scannedProject.apiEndpoints.length + scannedProject.dataModels.length }}
                </div>
              </div>
            </div>

            <!-- 主概要与快捷操作 -->
            <div class="p-3.5 rounded-xl border border-slate-200/80 bg-white space-y-2.5">
              <div class="flex items-center justify-between gap-2">
                <div class="font-bold text-slate-900 text-sm truncate">{{ scannedProject.projectName }}</div>
                <span class="text-[10px] font-mono text-slate-500 truncate max-w-[160px]" :title="scannedProject.rootPath">
                  {{ scannedProject.rootPath }}
                </span>
              </div>

              <div v-if="scannedProject.techStack.length" class="space-y-1">
                <div class="text-[11px] text-slate-500 font-medium">全栈技术栈识别</div>
                <div class="flex flex-wrap gap-1.5">
                  <span
                    v-for="tech in scannedProject.techStack"
                    :key="tech"
                    class="px-2 py-0.5 rounded-md bg-blue-50 border border-blue-100 text-[11px] text-blue-700 font-medium"
                  >
                    {{ tech }}
                  </span>
                </div>
              </div>

              <div v-if="scannedProject.languages.length" class="space-y-1">
                <div class="text-[11px] text-slate-500 font-medium">语言与代码量</div>
                <div class="flex flex-wrap gap-1.5">
                  <span
                    v-for="l in scannedProject.languages"
                    :key="l.language"
                    class="px-2 py-0.5 rounded-md bg-slate-50 border border-slate-200/80 text-[11px] text-slate-600 font-mono tabular-nums"
                  >
                    {{ l.language }} · {{ l.count }}文件 / {{ l.lines.toLocaleString() }}行
                  </span>
                </div>
              </div>

              <div class="flex flex-wrap gap-2 pt-2 border-t border-slate-100">
                <el-button size="small" type="primary" :icon="ChatDotRound" @click="sendProjectToChat">
                  带入 AI 对话写入简历
                </el-button>
                <el-button size="small" :icon="DocumentAdd" @click="generateResumeFromScannedProject">
                  基于全项目新建简历
                </el-button>
              </div>
            </div>

            <!-- AI 深度架构白皮书（流式结果） -->
            <div
              v-if="analyzingProject || projectAnalysisStream || projectArchitectureReport"
              class="p-3.5 rounded-xl border border-blue-200 bg-blue-50/40 space-y-2"
            >
              <div class="flex items-center justify-between">
                <span class="text-xs font-bold text-blue-800">AI 项目技术架构白皮书</span>
                <span v-if="analyzingProject" class="typing-dots"><span /><span /><span /></span>
              </div>
              <div
                class="md-body text-xs text-slate-700 leading-relaxed max-h-64 overflow-y-auto pr-1"
                v-html="renderMd(projectArchitectureReport || projectAnalysisStream)"
              />
            </div>

            <!-- 模块架构拆解 -->
            <div v-if="scannedProject.modules.length" class="p-3.5 rounded-xl border border-slate-200/80 bg-white space-y-2">
              <div class="text-[11px] font-bold text-slate-700">模块架构拆解（{{ scannedProject.modules.length }}）</div>
              <div class="space-y-1.5 max-h-44 overflow-y-auto pr-1">
                <div
                  v-for="m in scannedProject.modules"
                  :key="m.path"
                  class="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg bg-slate-50 border border-slate-100"
                >
                  <div class="min-w-0">
                    <div class="font-mono text-[11px] font-semibold text-slate-800 truncate">{{ m.path }}</div>
                    <div class="text-[10px] text-slate-500 truncate">{{ m.role }}</div>
                  </div>
                  <div class="text-[10px] font-mono text-slate-600 shrink-0 tabular-nums">
                    {{ m.fileCount }}文件 · {{ m.lineCount.toLocaleString() }}行
                  </div>
                </div>
              </div>
            </div>

            <!-- 核心源码采样文件勾选 -->
            <div v-if="scannedProject.coreFiles.length" class="p-3.5 rounded-xl border border-slate-200/80 bg-white space-y-2">
              <div class="flex items-center justify-between">
                <span class="text-[11px] font-bold text-slate-700">
                  已采样核心源码（{{ selectedCorePaths.length }} / {{ scannedProject.coreFiles.length }}）
                </span>
                <button
                  type="button"
                  class="text-[11px] text-blue-600 hover:text-blue-700 cursor-pointer"
                  @click="
                    selectedCorePaths =
                      selectedCorePaths.length === scannedProject.coreFiles.length
                        ? []
                        : scannedProject.coreFiles.map((f) => f.relativePath)
                  "
                >
                  {{ selectedCorePaths.length === scannedProject.coreFiles.length ? '全不选' : '全选' }}
                </button>
              </div>
              <el-checkbox-group v-model="selectedCorePaths" class="flex flex-col gap-1.5 max-h-56 overflow-y-auto pr-1">
                <div
                  v-for="f in scannedProject.coreFiles"
                  :key="f.relativePath"
                  class="flex items-center justify-between gap-2 px-2 py-1 rounded-lg hover:bg-slate-50 border border-transparent hover:border-slate-200/70"
                >
                  <el-checkbox :value="f.relativePath" class="!mr-0 min-w-0 flex-1">
                    <span class="font-mono text-[11px] text-slate-700 truncate block max-w-[240px]" :title="f.relativePath">
                      {{ f.relativePath }}
                    </span>
                  </el-checkbox>
                  <div class="flex items-center gap-1.5 shrink-0">
                    <span class="px-1.5 py-0.5 rounded bg-blue-50 text-blue-700 text-[10px]">
                      {{ fileCategoryLabel(f.category) }}
                    </span>
                    <span class="text-[10px] font-mono text-slate-500 tabular-nums">{{ f.lineCount }}行</span>
                  </div>
                </div>
              </el-checkbox-group>
            </div>

            <!-- 接口与数据表 -->
            <details
              v-if="scannedProject.apiEndpoints.length || scannedProject.dataModels.length"
              class="p-3.5 rounded-xl border border-slate-200/80 bg-white"
            >
              <summary class="text-[11px] font-bold text-slate-700 cursor-pointer">
                接口/命令（{{ scannedProject.apiEndpoints.length }}）与数据模型（{{ scannedProject.dataModels.length }}）
              </summary>
              <div class="mt-2 space-y-2 max-h-44 overflow-y-auto font-mono text-[10px] text-slate-600">
                <div v-for="(ep, idx) in scannedProject.apiEndpoints" :key="'ep' + idx" class="truncate">• {{ ep }}</div>
                <div v-for="(dm, idx) in scannedProject.dataModels" :key="'dm' + idx" class="truncate text-blue-700">◆ {{ dm }}</div>
              </div>
            </details>

            <details v-if="scannedProject.gitCommits.length" class="p-3.5 rounded-xl border border-slate-200/80 bg-white">
              <summary class="text-[11px] font-bold text-slate-700 cursor-pointer">
                最近 Git 提交记录（{{ scannedProject.gitCommits.length }}）
              </summary>
              <div class="mt-2 space-y-1 max-h-36 overflow-y-auto font-mono text-[11px] text-slate-600">
                <div v-for="(c, idx) in scannedProject.gitCommits" :key="idx" class="truncate">
                  {{ c }}
                </div>
              </div>
            </details>

            <details v-if="scannedProject.directoryTree" class="p-3.5 rounded-xl border border-slate-200/80 bg-white">
              <summary class="text-[11px] font-bold text-slate-700 cursor-pointer">深层目录结构树</summary>
              <pre class="mt-2 text-[11px] font-mono text-slate-600 bg-slate-50 p-2.5 rounded-lg max-h-48 overflow-auto whitespace-pre">{{ scannedProject.directoryTree }}</pre>
            </details>
          </div>
        </div>

        <!-- Tab 3: 结构化表单编辑 -->
        <div v-else-if="activeTab === 'edit'" class="flex-1 min-h-0 overflow-y-auto space-y-4 pr-1 text-xs">
          <div class="grid grid-cols-2 gap-2.5">
            <div class="space-y-1">
              <label class="text-[11px] text-slate-500">简历标题</label>
              <el-input v-model="doc.title" size="small" />
            </div>
            <div class="space-y-1">
              <label class="text-[11px] text-slate-500">目标岗位</label>
              <el-input v-model="doc.targetRole" size="small" />
            </div>
          </div>

          <div class="space-y-2">
            <div class="font-bold text-slate-800">基本信息</div>
            <div class="grid grid-cols-2 gap-2">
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
          </div>

          <div class="space-y-1.5">
            <div class="font-bold text-slate-800">个人简介</div>
            <el-input v-model="content.summary" type="textarea" :rows="3" size="small" />
          </div>

          <div class="space-y-2">
            <div class="flex items-center justify-between">
              <span class="font-bold text-slate-800">工作经历</span>
              <el-button size="small" type="primary" text :icon="Plus" @click="content.workExperiences.push({ company: '', role: '', period: '', highlights: [''] })">
                添加
              </el-button>
            </div>
            <div v-for="(w, wi) in content.workExperiences" :key="wi" class="p-3 rounded-xl bg-slate-50/90 border border-slate-200/80 space-y-2">
              <div class="grid grid-cols-3 gap-1.5">
                <el-input v-model="w.company" placeholder="公司" size="small" />
                <el-input v-model="w.role" placeholder="职位" size="small" />
                <el-input v-model="w.period" placeholder="时间段" size="small" />
              </div>
              <el-input
                v-for="(_, hi) in w.highlights"
                :key="hi"
                v-model="w.highlights[hi]"
                type="textarea"
                :rows="2"
                size="small"
              />
              <div class="flex items-center justify-between">
                <el-button size="small" type="primary" text @click="w.highlights.push('')">+ 添加亮点</el-button>
                <el-button size="small" type="danger" text @click="content.workExperiences.splice(wi, 1)">删除此段</el-button>
              </div>
            </div>
          </div>

          <div class="space-y-2">
            <div class="flex items-center justify-between">
              <span class="font-bold text-slate-800">项目经历</span>
              <el-button size="small" type="primary" text :icon="Plus" @click="content.projectExperiences.push({ name: '', role: '', period: '', techStack: '', description: '', highlights: [''] })">
                添加
              </el-button>
            </div>
            <div v-for="(p, pi) in content.projectExperiences" :key="pi" class="p-3 rounded-xl bg-slate-50/90 border border-slate-200/80 space-y-2">
              <div class="grid grid-cols-3 gap-1.5">
                <el-input v-model="p.name" placeholder="项目名" size="small" />
                <el-input v-model="p.role" placeholder="角色" size="small" />
                <el-input v-model="p.period" placeholder="时间段" size="small" />
              </div>
              <el-input v-model="p.techStack" placeholder="技术栈" size="small" />
              <el-input v-model="p.description" placeholder="项目背景" size="small" />
              <el-input
                v-for="(_, hi) in p.highlights"
                :key="hi"
                v-model="p.highlights[hi]"
                type="textarea"
                :rows="2"
                size="small"
              />
              <div class="flex items-center justify-between">
                <el-button size="small" type="primary" text @click="p.highlights.push('')">+ 添加亮点</el-button>
                <el-button size="small" type="danger" text @click="content.projectExperiences.splice(pi, 1)">删除此项</el-button>
              </div>
            </div>
          </div>
        </div>

        <!-- Tab 4: AI 诊断 -->
        <div v-else-if="activeTab === 'optimize'" class="flex-1 min-h-0 overflow-y-auto space-y-3 pr-1">
          <el-input v-model="doc.targetRole" placeholder="目标岗位" />
          <el-input
            v-model="doc.targetJd"
            type="textarea"
            :rows="4"
            placeholder="粘贴目标岗位 JD，AI 将精准检测 ATS 缺失关键词并给出 STAR 改写建议..."
          />
          <el-button type="primary" class="w-full" :icon="MagicStick" :loading="optimizing" @click="runAiOptimize">
            开始 AI 简历诊断与优化
          </el-button>

          <div v-if="optResult" class="space-y-3 pt-2">
            <el-alert
              :title="`JD 匹配度：${optResult.diagnosisScore} 分`"
              :description="optResult.summaryComment"
              type="info"
              show-icon
              :closable="false"
            />
            <div v-if="optResult.missingKeywords?.length" class="flex flex-wrap gap-1.5">
              <el-tag v-for="kw in optResult.missingKeywords" :key="kw" type="warning" size="small">{{ kw }}</el-tag>
            </div>
            <div v-for="s in optResult.suggestions" :key="s.id" class="p-3 rounded-xl border border-slate-200/80 bg-slate-50/70 space-y-1.5 text-xs">
              <div class="font-bold text-slate-900">
                {{ s.label }}
                <el-tag size="small" class="ml-1">{{ s.section }}</el-tag>
              </div>
              <div class="text-slate-500">{{ s.reason }}</div>
              <div class="p-2 rounded-lg bg-rose-50 text-rose-800 line-through">{{ s.before }}</div>
              <div class="p-2 rounded-lg bg-emerald-50 text-emerald-900 font-medium">{{ s.after }}</div>
            </div>
          </div>
        </div>

        <!-- Tab 5: 版本历史 -->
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
              <div class="text-slate-500 mt-0.5 truncate">{{ v.changeSummary }}</div>
              <div class="text-[10px] text-slate-400 font-mono mt-0.5">{{ v.createdAt }}</div>
            </div>
            <div class="flex gap-1 shrink-0">
              <el-button size="small" @click="content = JSON.parse(v.contentJson)">预览</el-button>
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

      <!-- 右侧模板切换 + A4 实时画布 -->
      <div class="lg:col-span-7 flex flex-col gap-3 min-h-0 overflow-hidden">
        <div class="app-card p-3 space-y-2.5 shrink-0">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-1.5 flex-wrap">
              <el-button
                v-for="t in templateOptions"
                :key="t.code"
                size="small"
                :type="doc.templateCode === t.code ? 'primary' : 'default'"
                @click="doc.templateCode = t.code"
              >
                {{ t.label }}
              </el-button>
            </div>
            <div class="flex items-center gap-1.5">
              <button
                v-for="c in colorPresets"
                :key="c"
                type="button"
                :style="{ background: c }"
                class="w-5 h-5 rounded-full cursor-pointer transition"
                :class="doc.themeColor === c ? 'ring-2 ring-offset-2 ring-blue-600 scale-110' : ''"
                @click="doc.themeColor = c"
              />
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-slate-100">
            <div class="flex items-center gap-1.5">
              <el-button size="small" :type="previewScaleMode === 'fit' ? 'primary' : 'default'" plain @click="previewScaleMode = 'fit'">
                自适应 ({{ Math.round(actualPreviewScale * 100) }}%)
              </el-button>
              <el-button size="small" :type="previewScaleMode === 0.72 ? 'primary' : 'default'" plain @click="previewScaleMode = 0.72">72%</el-button>
              <el-button size="small" :type="previewScaleMode === 0.82 ? 'primary' : 'default'" plain @click="previewScaleMode = 0.82">82%</el-button>
              <el-button size="small" :type="previewScaleMode === 0.95 ? 'primary' : 'default'" plain @click="previewScaleMode = 0.95">95%</el-button>
            </div>
            <div class="flex items-center gap-1.5">
              <el-button size="small" type="primary" :icon="Printer" @click="printPdf">导出 PDF</el-button>
              <el-button size="small" :icon="Download" @click="exportHtml">HTML</el-button>
              <el-button size="small" :icon="Download" @click="exportMarkdown">Markdown</el-button>
            </div>
          </div>
        </div>

        <div
          ref="previewCanvasRef"
          class="canvas-dots rounded-2xl p-4 flex justify-center overflow-auto flex-1 min-h-0 border border-slate-200/80"
        >
          <div
            class="relative shrink-0"
            :style="{
              width: `${Math.round(794 * actualPreviewScale)}px`,
              height: `${Math.round(1123 * actualPreviewScale)}px`,
            }"
          >
            <iframe
              ref="previewFrameRef"
              :srcdoc="previewHtml"
              :style="{
                transform: `scale(${actualPreviewScale})`,
                transformOrigin: 'top left',
              }"
              class="w-[794px] h-[1123px] bg-white shadow-lg rounded-sm border border-slate-200"
            />
          </div>
        </div>
      </div>
    </div>

    <el-dialog v-model="genDialogVisible" title="AI 从零生成 STAR 结构化简历" width="580px">
      <el-form label-position="top">
        <div class="grid grid-cols-2 gap-3">
          <el-form-item label="简历标题">
            <el-input v-model="genForm.title" placeholder="例如：Java架构师-2026" />
          </el-form-item>
          <el-form-item label="目标岗位 *">
            <el-input v-model="genForm.targetRole" placeholder="高级 Java 后端工程师" />
          </el-form-item>
        </div>
        <el-form-item label="目标 JD（可选）">
          <el-input v-model="genForm.targetJd" type="textarea" :rows="3" />
        </el-form-item>
        <el-form-item label="个人经历草稿 / 全项目代码扫描摘要 *">
          <el-input
            v-model="genForm.rawBackground"
            type="textarea"
            :rows="6"
            placeholder="写下你的工作年限、学校、核心项目与技术栈，或先在「项目扫描」中一键带入本地仓库..."
          />
        </el-form-item>
        <div
          v-if="generating"
          class="rounded-xl bg-blue-50/70 border border-blue-100 px-3.5 py-2.5 flex items-center justify-between text-xs text-blue-700"
        >
          <span class="flex items-center gap-2">
            <span class="typing-dots"><span /><span /><span /></span>
            <span>AI 正在结合全项目工程信息生成结构化简历...</span>
          </span>
          <span class="font-mono tabular-nums">已接收 {{ genStreamingCount }} 字符</span>
        </div>
      </el-form>
      <template #footer>
        <el-button :disabled="generating" @click="genDialogVisible = false">取消</el-button>
        <el-button type="primary" :loading="generating" @click="submitAiGenerate">立即生成</el-button>
      </template>
    </el-dialog>
  </div>
</template>
