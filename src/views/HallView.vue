<script setup lang="ts">
import { onMounted, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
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
  (e: 'go-tab', tab: 'interviewers' | 'knowledge' | 'resume' | 'ai-settings'): void;
}>();

const interviewers = ref<InterviewerView[]>([]);
const resumes = ref<ResumeSummary[]>([]);
const startDialogVisible = ref(false);
const starting = ref(false);
const selectedInterviewer = ref<InterviewerView | null>(null);
const candidateName = ref('候选人');
const resumeText = ref('');
const selectedResumeId = ref<number | undefined>(undefined);

async function loadData() {
  try {
    const [iv, rs] = await Promise.all([tauriApi.listInterviewers(), tauriApi.listResumes()]);
    interviewers.value = iv;
    resumes.value = rs;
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

onMounted(loadData);
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 py-7 space-y-6">
    <!-- 蓝白 Hero 横幅 -->
    <div class="relative overflow-hidden rounded-3xl bg-gradient-to-br from-blue-700 via-blue-600 to-sky-500 text-white p-7 shadow-lg shadow-blue-600/15">
      <div class="relative flex flex-col md:flex-row md:items-center md:justify-between gap-5">
        <div class="max-w-2xl">
          <div class="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-white/15 border border-white/20 text-xs text-blue-50 mb-3">
            <span class="w-2 h-2 rounded-full bg-emerald-300 animate-pulse" />
            <span>
              纯客户端桌面引擎 · 当前 AI：
              <strong class="text-white">{{ activeProvider ? activeProvider.name : '未配置（请先接入）' }}</strong>
            </span>
          </div>
          <h1 class="text-2xl font-bold tracking-tight">开启一场真实、犀利的本地 AI 模拟面试</h1>
          <p class="text-xs text-blue-50/90 mt-2 leading-relaxed">
            数据与知识库 100% 存储在本地 SQLite（WAL + FTS5 无向量检索），支持直连本机 Claude Code / Codex / Pi 或加密 API 模型。
          </p>
        </div>
        <div class="flex flex-wrap gap-2 shrink-0">
          <el-button class="!bg-white !text-blue-700 !border-none font-semibold" @click="emit('go-tab', 'resume')">
            📄 简历工坊
          </el-button>
          <el-button class="!bg-white/15 !text-white !border-white/25 hover:!bg-white/25" @click="emit('go-tab', 'ai-settings')">
            ⚡ AI 引擎配置
          </el-button>
        </div>
      </div>
    </div>

    <div class="flex items-center justify-between">
      <h2 class="text-lg font-bold text-slate-900">选择你的专属 AI 面试官</h2>
      <span class="text-xs text-slate-500">共 {{ interviewers.length }} 位面试官</span>
    </div>

    <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-5">
      <div
        v-for="item in interviewers"
        :key="item.id"
        class="bg-white rounded-2xl border border-blue-100 overflow-hidden shadow-xs hover:shadow-lg hover:border-blue-300 transition flex flex-col justify-between"
      >
        <div class="h-1.5 bg-gradient-to-r from-blue-600 to-sky-400" />
        <div class="p-5 flex-1 flex flex-col justify-between">
          <div>
            <div class="flex items-start justify-between gap-2">
              <div class="flex items-center gap-3">
                <div class="w-11 h-11 rounded-2xl bg-blue-50 border border-blue-100 flex items-center justify-center text-2xl">
                  {{ item.avatarEmoji }}
                </div>
                <div>
                  <h3 class="font-bold text-slate-900 text-base">{{ item.name }}</h3>
                  <p class="text-xs text-slate-500">{{ item.roleTitle }}</p>
                </div>
              </div>
              <el-tag size="small" type="info" round>{{ item.difficulty }}</el-tag>
            </div>
            <p class="mt-3.5 text-xs text-slate-600 line-clamp-3 leading-relaxed">{{ item.systemPrompt }}</p>
            <div class="mt-3 flex flex-wrap gap-1.5">
              <el-tag v-for="dim in item.dimensions" :key="dim" size="small" effect="plain">{{ dim }}</el-tag>
            </div>
          </div>

          <div class="mt-5 pt-3.5 border-t border-slate-100 space-y-3">
            <div class="flex items-center justify-between text-xs text-slate-500">
              <span>最多 {{ item.maxRounds }} 轮深度追问</span>
              <el-tag size="small" type="success" effect="light" round>📚 资料 {{ item.resolvedDocCount }} 篇</el-tag>
            </div>
            <el-button type="primary" class="w-full" @click="openStartDialog(item)">开始模拟面试 →</el-button>
          </div>
        </div>
      </div>
    </div>

    <!-- 发起面试弹窗 -->
    <el-dialog
      v-model="startDialogVisible"
      :title="selectedInterviewer ? `向 ${selectedInterviewer.name} 发起面试` : '发起面试'"
      width="580px"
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
              <el-button size="small" type="primary" text @click="importLocalResumeFile">📎 从本地导入 .md/.txt 文件</el-button>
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
          {{ starting ? 'AI 面试官准备中...' : '进入面试间 →' }}
        </el-button>
      </template>
    </el-dialog>
  </div>
</template>
