<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ChatDotRound,
  Check,
  Clock,
  CollectionTag,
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
const activeTab = ref<'chat' | 'edit' | 'scan' | 'optimize' | 'versions'>('chat');
const previewScale = ref(0.82);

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
      '你好！我是你的简历实时打磨顾问。你可以直接告诉我你想改哪一段、补充什么经历，或者点击上方「扫描本机项目」把你的真实代码仓库直接提炼成高分 STAR 项目经历。',
  },
]);
const chatInput = ref('');
const chatSending = ref(false);
const chatStreaming = ref('');
const chatScrollRef = ref<HTMLElement | null>(null);
let unlistenResumeChat: UnlistenFn | null = null;

// 本机项目扫描状态
const scanningProject = ref(false);
const scannedProject = ref<ProjectScanSummary | null>(null);
const attachProjectToChat = ref(true);

// AI 从零生成弹窗
const genDialogVisible = ref(false);
const generating = ref(false);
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

async function handleScanLocalProject() {
  const dir = await tauriApi.pickDirectory();
  if (!dir) return;
  scanningProject.value = true;
  activeTab.value = 'scan';
  try {
    scannedProject.value = await tauriApi.scanLocalProject(dir);
    attachProjectToChat.value = true;
    ElMessage.success(`已扫描本地项目「${scannedProject.value.projectName}」（${scannedProject.value.fileCount} 个文件）`);
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    scanningProject.value = false;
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
    `请结合我刚扫描的本地项目「${scannedProject.value.projectName}」的真实目录结构、技术栈、依赖配置和 Git 提交记录，为我提炼一段高分 STAR 风格的项目经历，并补充相关专业技能标签，直接合并到我的当前简历中。`,
  );
}

function generateResumeFromScannedProject() {
  if (!scannedProject.value) return;
  genForm.value = {
    title: `${scannedProject.value.projectName}-项目简历`,
    targetRole: doc.value.targetRole || '高级软件开发工程师',
    targetJd: doc.value.targetJd || '',
    rawBackground: scannedProject.value.promptContext,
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
      projectContext: attachProjectToChat.value ? scannedProject.value?.promptContext ?? null : null,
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

onMounted(async () => {
  await refreshList();
  try {
    unlistenResumeChat = await tauriApi.onResumeChatStream((payload) => {
      if (chatSending.value) {
        chatStreaming.value += payload.delta;
        scrollChatToBottom();
      }
    });
  } catch {
    // ignore outside tauri
  }
});

onBeforeUnmount(() => {
  if (unlistenResumeChat) {
    unlistenResumeChat();
    unlistenResumeChat = null;
  }
});
</script>

<template>
  <div class="p-5 space-y-4">
    <!-- 顶部克制蓝白工具栏 -->
    <div class="app-card px-4 py-3 flex flex-wrap items-center justify-between gap-3">
      <div class="flex flex-wrap items-center gap-2">
        <el-select
          v-if="resumes.length > 0"
          :model-value="activeResumeId"
          size="small"
          style="width: 210px"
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

    <div v-if="!activeResumeId" class="app-card py-16">
      <el-empty description="还没有简历，点击上方「扫描本机项目」「AI 从零生成」或「新建示例」开始" />
    </div>

    <!-- 主工作台 -->
    <div v-else class="grid grid-cols-1 lg:grid-cols-12 gap-4 items-start">
      <!-- 左侧：实时对话 / 扫描项目 / 表单编辑 / 诊断 / 版本 -->
      <div class="lg:col-span-5 app-card p-4 flex flex-col h-[calc(100vh-116px)]">
        <!-- 紧凑蓝白分段标签 -->
        <div class="flex items-center gap-1 p-1 rounded-xl bg-slate-100/80 mb-3 shrink-0">
          <button
            v-for="tab in [
              { key: 'chat', label: 'AI 实时对话', icon: ChatDotRound },
              { key: 'scan', label: '项目扫描', icon: FolderOpened },
              { key: 'edit', label: '表单编辑', icon: EditPen },
              { key: 'optimize', label: 'AI 诊断', icon: Search },
              { key: 'versions', label: `版本(${activeVersions.length})`, icon: Clock },
            ]"
            :key="tab.key"
            type="button"
            @click="activeTab = tab.key as typeof activeTab"
            class="flex-1 flex items-center justify-center gap-1 py-1.5 px-1.5 rounded-lg text-[11px] font-medium transition-all cursor-pointer whitespace-nowrap"
            :class="
              activeTab === tab.key
                ? 'bg-white text-blue-700 shadow-xs font-semibold'
                : 'text-slate-600 hover:text-slate-900'
            "
          >
            <el-icon :size="13"><component :is="tab.icon" /></el-icon>
            <span>{{ tab.label }}</span>
          </button>
        </div>

        <!-- Tab 1: AI 实时对话打磨简历 -->
        <div v-if="activeTab === 'chat'" class="flex-1 min-h-0 flex flex-col">
          <!-- 已关联本地项目提示条 -->
          <div
            v-if="scannedProject"
            class="mb-2.5 px-3 py-2 rounded-xl bg-blue-50/70 border border-blue-100 flex items-center justify-between gap-2 text-xs shrink-0"
          >
            <div class="flex items-center gap-2 min-w-0">
              <el-icon class="text-blue-600 shrink-0"><FolderOpened /></el-icon>
              <span class="truncate text-slate-700">
                已扫描项目：<strong class="text-blue-700">{{ scannedProject.projectName }}</strong>
              </span>
            </div>
            <el-checkbox v-model="attachProjectToChat" size="small">带入对话</el-checkbox>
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
                    ? 'bg-blue-600 text-white'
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

            <div v-if="chatStreaming" class="flex items-start">
              <div
                class="max-w-[92%] rounded-2xl px-3.5 py-2.5 text-xs leading-relaxed bg-blue-50/60 border border-blue-200 text-slate-800 md-body"
                v-html="renderMd(chatStreaming)"
              />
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
              class="px-2.5 py-1 rounded-lg bg-blue-50 hover:bg-blue-100 border border-blue-200 text-[11px] text-blue-700 cursor-pointer transition"
              @click="sendProjectToChat"
            >
              把扫描项目写入简历
            </button>
          </div>

          <!-- 对话输入框 -->
          <div class="flex gap-2 shrink-0">
            <el-input
              v-model="chatInput"
              type="textarea"
              :rows="2"
              resize="none"
              placeholder="直接告诉 AI 怎么改简历，例如：把第一段项目经历改成高并发秒杀场景，突出 Redis 缓存..."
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

        <!-- Tab 2: 扫描本机项目 -->
        <div v-else-if="activeTab === 'scan'" class="flex-1 min-h-0 overflow-y-auto space-y-3.5 pr-1">
          <div class="rounded-xl bg-blue-50/50 border border-blue-100 p-4 space-y-2.5">
            <div class="text-xs font-bold text-slate-900">扫描本机代码仓库，提炼真实项目经历</div>
            <p class="text-[11px] text-slate-600 leading-relaxed">
              选择电脑上的项目根目录，本地自动跳过 node_modules / target / .git 等大目录，提取技术栈、依赖清单、目录架构与最近 Git 提交记录，绝不上传源码。
            </p>
            <el-button
              type="primary"
              size="small"
              :icon="FolderOpened"
              :loading="scanningProject"
              @click="handleScanLocalProject"
            >
              {{ scannedProject ? '重新选择本机项目目录' : '选择本机项目目录' }}
            </el-button>
          </div>

          <div v-if="scannedProject" class="space-y-3 text-xs">
            <div class="p-3.5 rounded-xl border border-slate-200/80 bg-white space-y-2.5">
              <div class="flex items-center justify-between gap-2">
                <div class="font-bold text-slate-900 text-sm truncate">{{ scannedProject.projectName }}</div>
                <el-tag size="small" type="primary" effect="light">{{ scannedProject.fileCount }} 个文件</el-tag>
              </div>
              <div class="text-[11px] font-mono text-slate-400 truncate" :title="scannedProject.rootPath">
                {{ scannedProject.rootPath }}
              </div>

              <div v-if="scannedProject.techStack.length" class="space-y-1">
                <div class="text-[11px] text-slate-500 font-medium">识别到的技术栈</div>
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
                <div class="text-[11px] text-slate-500 font-medium">语言分布</div>
                <div class="flex flex-wrap gap-1.5">
                  <span
                    v-for="l in scannedProject.languages"
                    :key="l.language"
                    class="px-2 py-0.5 rounded-md bg-slate-50 border border-slate-200/80 text-[11px] text-slate-600 font-mono"
                  >
                    {{ l.language }} · {{ l.count }}
                  </span>
                </div>
              </div>

              <div class="flex flex-wrap gap-2 pt-2 border-t border-slate-100">
                <el-button size="small" type="primary" :icon="ChatDotRound" @click="sendProjectToChat">
                  带入 AI 对话写入简历
                </el-button>
                <el-button size="small" :icon="DocumentAdd" @click="generateResumeFromScannedProject">
                  基于此项目新建简历
                </el-button>
              </div>
            </div>

            <div v-if="scannedProject.gitCommits.length" class="p-3.5 rounded-xl border border-slate-200/80 bg-white space-y-1.5">
              <div class="text-[11px] font-bold text-slate-700">最近 Git 提交记录</div>
              <div class="space-y-1 max-h-36 overflow-y-auto font-mono text-[11px] text-slate-600">
                <div v-for="(c, idx) in scannedProject.gitCommits" :key="idx" class="truncate">
                  {{ c }}
                </div>
              </div>
            </div>

            <div v-if="scannedProject.directoryTree" class="p-3.5 rounded-xl border border-slate-200/80 bg-white space-y-1.5">
              <div class="text-[11px] font-bold text-slate-700">目录结构概览</div>
              <pre class="text-[11px] font-mono text-slate-600 bg-slate-50 p-2.5 rounded-lg max-h-44 overflow-auto whitespace-pre">{{ scannedProject.directoryTree }}</pre>
            </div>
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
      <div class="lg:col-span-7 space-y-3">
        <div class="app-card p-3.5 space-y-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-1.5">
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

          <div class="flex flex-wrap items-center justify-between gap-2 pt-2.5 border-t border-slate-100">
            <div class="flex items-center gap-1.5">
              <el-button size="small" :type="previewScale === 0.72 ? 'primary' : 'default'" plain @click="previewScale = 0.72">72%</el-button>
              <el-button size="small" :type="previewScale === 0.82 ? 'primary' : 'default'" plain @click="previewScale = 0.82">82%</el-button>
              <el-button size="small" :type="previewScale === 0.95 ? 'primary' : 'default'" plain @click="previewScale = 0.95">95%</el-button>
            </div>
            <div class="flex items-center gap-1.5">
              <el-button size="small" type="primary" :icon="Printer" @click="printPdf">导出 PDF</el-button>
              <el-button size="small" :icon="Download" @click="exportHtml">HTML</el-button>
              <el-button size="small" :icon="Download" @click="exportMarkdown">Markdown</el-button>
            </div>
          </div>
        </div>

        <div class="canvas-dots rounded-2xl p-4 flex justify-center overflow-auto h-[calc(100vh-232px)] border border-slate-200/80">
          <div :style="{ transform: `scale(${previewScale})`, transformOrigin: 'top center', width: '794px' }">
            <iframe
              ref="previewFrameRef"
              :srcdoc="previewHtml"
              class="w-[794px] min-h-[1123px] bg-white shadow-lg rounded-sm border border-slate-200"
            />
          </div>
        </div>
      </div>
    </div>

    <el-dialog v-model="genDialogVisible" title="AI 从零生成 STAR 结构化简历" width="560px">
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
        <el-form-item label="个人经历草稿 / 本地项目扫描内容 *">
          <el-input
            v-model="genForm.rawBackground"
            type="textarea"
            :rows="6"
            placeholder="写下你的工作年限、学校、核心项目与技术栈，或先在「项目扫描」中一键带入本地仓库..."
          />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="genDialogVisible = false">取消</el-button>
        <el-button type="primary" :loading="generating" @click="submitAiGenerate">立即生成</el-button>
      </template>
    </el-dialog>
  </div>
</template>
