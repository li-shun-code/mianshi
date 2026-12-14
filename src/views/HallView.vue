<script setup lang="ts">
import { onMounted, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import {
  ArrowRight,
  Cpu,
  Document,
  EditPen,
  FolderOpened,
  Paperclip,
  User,
} from '@element-plus/icons-vue';
import {
  tauriApi,
  type AiProviderView,
  type InterviewerView,
  type ResumeSummary,
} from '../api/tauri';
import { resumeToPlainText, type ResumeContent } from '../utils/resumeTemplates';

const props = defineProps<{
  activeProvider: AiProviderView | null;
  presetCandidateName: string;
  presetResumeText: string;
}>();

const emit = defineEmits<{
  (e: 'open-session', id: number): void;
  (e: 'go-tab', tab: 'interviewers' | 'knowledge' | 'resume' | 'quiz' | 'ai-settings'): void;
}>();

const interviewers = ref<InterviewerView[]>([]);
const resumes = ref<ResumeSummary[]>([]);
const totalDocs = ref(0);
const startDialogVisible = ref(false);
const starting = ref(false);
const selectedInterviewer = ref<InterviewerView | null>(null);
const candidateName = ref('候选人');
const resumeText = ref('');
const selectedResumeId = ref<number | undefined>(undefined);

async function loadData() {
  try {
    const [iv, rs, kb] = await Promise.all([
      tauriApi.listInterviewers(),
      tauriApi.listResumes(),
      tauriApi.listKnowledgeFolders(),
    ]);
    interviewers.value = iv;
    resumes.value = rs;
    totalDocs.value = kb.totalDocs;
  } catch (e: unknown) {
    ElMessage.error(String(e));
  }
}

watch(
  () => [props.presetCandidateName, props.presetResumeText],
  ([name, text]) => {
    if (name) candidateName.value = name;
    if (text) resumeText.value = text;
  },
  { immediate: true },
);

function openStartDialog(item: InterviewerView) {
  if (!props.activeProvider) {
    ElMessage.warning('请先前往「AI 引擎配置」接入自定义模型或本机 Claude Code / Codex / Pi');
    emit('go-tab', 'ai-settings');
    return;
  }
  selectedInterviewer.value = item;
  startDialogVisible.value = true;
}

function onSelectResume(rid: number | undefined) {
  const found = resumes.value.find((r) => r.id === rid);
  if (!found || found.versions.length === 0) return;
  try {
    const parsed = JSON.parse(found.versions[0].contentJson) as ResumeContent;
    resumeText.value = resumeToPlainText(parsed);
    if (parsed.basicInfo?.name && parsed.basicInfo.name !== '候选人姓名') {
      candidateName.value = parsed.basicInfo.name;
    }
    ElMessage.success(`已载入简历「${found.title}」最新内容`);
  } catch {
    // ignore
  }
}

async function importLocalResumeFile() {
  const files = await tauriApi.pickFiles(false, ['md', 'txt']);
  if (files.length === 0) return;
  try {
    resumeText.value = await tauriApi.readLocalTextFile(files[0]);
    ElMessage.success('已导入本地简历文本');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  }
}

async function startInterview() {
  if (!selectedInterviewer.value) return;
  starting.value = true;
  try {
    const sid = await tauriApi.startInterview(
      selectedInterviewer.value.id,
      candidateName.value,
      resumeText.value,
    );
    startDialogVisible.value = false;
    emit('open-session', sid);
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    starting.value = false;
  }
}

function difficultyTagType(d: string): 'success' | 'primary' | 'warning' | 'danger' {
  if (d.includes('初级')) return 'success';
  if (d.includes('高级') || d.includes('架构')) return 'warning';
  return 'primary';
}

onMounted(loadData);
</script>

<template>
  <div class="max-w-7xl mx-auto px-6 py-6 space-y-6">
    <!-- 浅底高级蓝白欢迎头（告别刺眼大蓝块） -->
    <div class="app-card relative overflow-hidden px-6 py-5">
      <div class="pointer-events-none absolute -right-10 -top-12 w-56 h-56 rounded-full bg-blue-100/50 blur-3xl" />
      <div class="relative flex flex-col md:flex-row md:items-center md:justify-between gap-4">
        <div class="max-w-2xl">
          <div class="inline-flex items-center gap-2 px-2.5 py-0.5 rounded-full bg-blue-50 border border-blue-100 text-[11px] font-medium text-blue-700 mb-2.5">
            <span class="w-1.5 h-1.5 rounded-full" :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'" />
            <span>当前引擎：{{ activeProvider ? activeProvider.name : '未配置（点击右侧接入）' }}</span>
          </div>
          <h1 class="text-xl font-bold text-slate-900 tracking-tight">开启一场真实、犀利的本地 AI 模拟面试</h1>
          <p class="text-xs text-slate-500 mt-1.5 leading-relaxed">
            全本地 SQLite + FTS5 资料库检索，支持直连本机 Claude Code / Codex / Pi 或加密 API 模型，简历与面试记录完全留在本地。
          </p>
        </div>
        <div class="flex flex-wrap gap-2 shrink-0">
          <el-button type="primary" :icon="EditPen" @click="emit('go-tab', 'quiz')">
            专项刷题
          </el-button>
          <el-button :icon="Document" @click="emit('go-tab', 'resume')">
            简历工坊
          </el-button>
          <el-button :icon="Cpu" @click="emit('go-tab', 'ai-settings')">
            AI 引擎
          </el-button>
        </div>
      </div>
    </div>

    <!-- 快捷数据总览条 -->
    <div class="grid grid-cols-1 sm:grid-cols-3 gap-4">
      <div class="app-card px-4 py-3.5 flex items-center justify-between cursor-pointer app-card-hover" @click="emit('go-tab', 'interviewers')">
        <div>
          <div class="text-xs text-slate-500">可用面试官</div>
          <div class="text-xl font-bold text-slate-900 mt-0.5 font-mono">{{ interviewers.length }}</div>
        </div>
        <div class="w-9 h-9 rounded-xl bg-blue-50 text-blue-600 flex items-center justify-center">
          <el-icon :size="18"><User /></el-icon>
        </div>
      </div>
      <div class="app-card px-4 py-3.5 flex items-center justify-between cursor-pointer app-card-hover" @click="emit('go-tab', 'knowledge')">
        <div>
          <div class="text-xs text-slate-500">资料库文档</div>
          <div class="text-xl font-bold text-slate-900 mt-0.5 font-mono">{{ totalDocs.toLocaleString() }}</div>
        </div>
        <div class="w-9 h-9 rounded-xl bg-sky-50 text-sky-600 flex items-center justify-center">
          <el-icon :size="18"><FolderOpened /></el-icon>
        </div>
      </div>
      <div class="app-card px-4 py-3.5 flex items-center justify-between cursor-pointer app-card-hover" @click="emit('go-tab', 'resume')">
        <div>
          <div class="text-xs text-slate-500">已保存简历</div>
          <div class="text-xl font-bold text-slate-900 mt-0.5 font-mono">{{ resumes.length }}</div>
        </div>
        <div class="w-9 h-9 rounded-xl bg-blue-50 text-blue-600 flex items-center justify-center">
          <el-icon :size="18"><Document /></el-icon>
        </div>
      </div>
    </div>

    <!-- 面试官卡片区 -->
    <div class="space-y-3.5">
      <div class="flex items-center justify-between">
        <h2 class="text-[15px] font-bold text-slate-900">选择你的专属 AI 面试官</h2>
        <el-button text type="primary" size="small" @click="emit('go-tab', 'interviewers')">
          管理面试官
        </el-button>
      </div>

      <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-5">
        <div
          v-for="item in interviewers"
          :key="item.id"
          class="app-card app-card-hover p-5 flex flex-col justify-between"
        >
          <div>
            <div class="flex items-start justify-between gap-2">
              <div class="flex items-center gap-3 min-w-0">
                <div class="w-10 h-10 rounded-xl bg-blue-50 text-blue-700 border border-blue-100 flex items-center justify-center font-bold text-sm shrink-0">
                  {{ item.name.slice(0, 1) }}
                </div>
                <div class="min-w-0">
                  <h3 class="font-bold text-slate-900 text-[14px] truncate">{{ item.name }}</h3>
                  <p class="text-xs text-slate-500 truncate mt-0.5">{{ item.roleTitle }}</p>
                </div>
              </div>
              <el-tag size="small" :type="difficultyTagType(item.difficulty)" effect="light" round>{{ item.difficulty }}</el-tag>
            </div>

            <p class="mt-3.5 text-xs text-slate-600 line-clamp-3 leading-relaxed min-h-[54px]">
              {{ item.systemPrompt }}
            </p>

            <div class="mt-3 flex flex-wrap gap-1.5">
              <span
                v-for="dim in item.dimensions.slice(0, 4)"
                :key="dim"
                class="px-2 py-0.5 rounded-md bg-slate-50 border border-slate-200/80 text-[11px] text-slate-600"
              >
                {{ dim }}
              </span>
            </div>
          </div>

          <div class="mt-5 pt-3.5 border-t border-slate-100 space-y-3">
            <div class="flex items-center justify-between text-xs text-slate-500">
              <span>最多 {{ item.maxRounds }} 轮深度追问</span>
              <span class="inline-flex items-center gap-1 text-blue-600 font-medium">
                <el-icon :size="13"><FolderOpened /></el-icon>
                资料 {{ item.resolvedDocCount }} 篇
              </span>
            </div>
            <el-button type="primary" plain class="w-full" @click="openStartDialog(item)">
              <span>开始模拟面试</span>
              <el-icon class="ml-1"><ArrowRight /></el-icon>
            </el-button>
          </div>
        </div>
      </div>
    </div>

    <!-- 发起面试弹窗 -->
    <el-dialog
      v-model="startDialogVisible"
      :title="selectedInterviewer ? `向 ${selectedInterviewer.name} 发起面试` : '发起面试'"
      width="560px"
    >
      <el-form label-position="top" class="space-y-2">
        <el-form-item label="你的称呼">
          <el-input v-model="candidateName" placeholder="例如：李明" />
        </el-form-item>

        <el-form-item v-if="resumes.length > 0" label="从简历工坊快速带入">
          <el-select
            v-model="selectedResumeId"
            clearable
            placeholder="选择一份已保存的简历"
            class="w-full"
            @change="onSelectResume"
          >
            <el-option v-for="r in resumes" :key="r.id" :label="`${r.title} (v${r.currentVersionNo})`" :value="r.id" />
          </el-select>
        </el-form-item>

        <el-form-item label="候选人简历文本（可选，用于项目深挖）">
          <div class="w-full space-y-2">
            <div class="flex justify-end">
              <el-button size="small" type="primary" text :icon="Paperclip" @click="importLocalResumeFile">
                从本地导入 .md/.txt 文件
              </el-button>
            </div>
            <el-input
              v-model="resumeText"
              type="textarea"
              :rows="6"
              placeholder="选择上方简历自动填入，或直接粘贴你的简历文本与核心项目经历..."
            />
          </div>
        </el-form-item>
      </el-form>

      <template #footer>
        <el-button @click="startDialogVisible = false">取消</el-button>
        <el-button type="primary" :loading="starting" @click="startInterview">
          {{ starting ? 'AI 面试官准备中...' : '进入面试间' }}
        </el-button>
      </template>
    </el-dialog>
  </div>
</template>
