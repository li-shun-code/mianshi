<script setup lang="ts">
import { onActivated, onMounted, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import {
  ArrowRight,
  Cpu,
  Document,
  FolderOpened,
  Notebook,
  Paperclip,
} from '@element-plus/icons-vue';
import {
  tauriApi,
  type AiProviderView,
  type InterviewerView,
  type ResumeSummary,
} from '../api/tauri';
import { resumeToPlainText, type ResumeContent } from '../utils/resumeTemplates';
import {
  exportProjectDocsToMarkdown,
  loadProjects,
  type ProjectRecord,
} from '../utils/projectStore';

const props = defineProps<{
  focus: string;
  activeProvider: AiProviderView | null;
  presetCandidateName: string;
  presetResumeText: string;
}>();

const emit = defineEmits<{
  (e: 'update:focus', value: string): void;
  (e: 'open-session', id: number): void;
  (e: 'go-tab', tab: 'interviewers' | 'knowledge' | 'resume' | 'quiz' | 'ai-settings'): void;
}>();

const interviewers = ref<InterviewerView[]>([]);
const resumes = ref<ResumeSummary[]>([]);
const projects = ref<ProjectRecord[]>([]);
const mode = ref('综合面试');
const modes = [
  ['综合面试', '从自我介绍到岗位能力'],
  ['项目深挖', '围绕个人贡献、取舍和成果追问'],
  ['技术专项', '围绕指定知识点逐层深入'],
  ['HR 面试', '练习求职动机、沟通和职业规划'],
];
const startDialogVisible = ref(false);
const starting = ref(false);
const selectedInterviewer = ref<InterviewerView | null>(null);
const candidateName = ref('候选人');
const resumeText = ref('');
const selectedResumeId = ref<number | undefined>(undefined);
const selectedProjectIds = ref<string[]>([]);

async function loadData() {
  projects.value = loadProjects();
  try {
    const [iv, rs] = await Promise.all([
      tauriApi.listInterviewers(),
      tauriApi.listResumes(),
    ]);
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
    selectedResumeId.value = undefined;
    resumeText.value = text;
  },
  { immediate: true },
);

function openStartDialog(item: InterviewerView) {
  if (!props.activeProvider) {
    ElMessage.warning('请先前往「AI 引擎配置」接入自定义模型或本机 Claude Code / Codex / Pi');
    emit('go-tab', 'ai-settings');
    return;
  }
  projects.value = loadProjects();
  selectedInterviewer.value = item;
  startDialogVisible.value = true;
}

function onSelectResume(rid: number | undefined) {
  const found = resumes.value.find((r) => r.id === rid);
  if (!found || found.versions.length === 0) {
    resumeText.value = '';
    candidateName.value = '候选人';
    return;
  }
  try {
    const parsed = JSON.parse(found.versions[0].contentJson) as ResumeContent;
    resumeText.value = resumeToPlainText(parsed);
    candidateName.value = '候选人';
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
    selectedResumeId.value = undefined;
    ElMessage.success('已导入本地简历文本');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  }
}

function buildSelectedProjectsContext(): string {
  if (!selectedProjectIds.value.length) return '';
  const blocks: string[] = [];
  for (const pid of selectedProjectIds.value) {
    const proj = projects.value.find((p) => p.id === pid);
    if (!proj) continue;
    const md = exportProjectDocsToMarkdown(proj).slice(0, 2600);
    blocks.push(md);
  }
  if (!blocks.length) return '';
  return `【关联项目深度文档（请围绕真实业务流程、数据库表结构与架构取舍深度追问）】\n${blocks.join('\n\n---\n\n')}`;
}

async function startInterview() {
  if (!selectedInterviewer.value) return;
  starting.value = true;
  try {
    const direction = modes.find(([name]) => name === mode.value)!;
    const focus = [mode.value === '综合面试' ? '' : direction.join('，'), props.focus.trim()].filter(Boolean).join('\n');
    const projectDocsContext = buildSelectedProjectsContext();

    const sections: string[] = [];
    if (focus) sections.push(`【本轮练习重点，请围绕此内容提问并追问】\n${focus}`);
    if (resumeText.value.trim()) sections.push(`【简历】\n${resumeText.value.trim()}`);
    if (projectDocsContext) sections.push(projectDocsContext);

    const sid = await tauriApi.startInterview(
      selectedInterviewer.value.id,
      candidateName.value,
      sections.join('\n\n'),
    );
    startDialogVisible.value = false;
    mode.value = '综合面试';
    emit('update:focus', '');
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
onActivated(loadData);
</script>

<template>
  <div class="max-w-7xl mx-auto px-6 py-5 space-y-5">
    <header class="flex justify-between items-center">
      <div>
        <h1 class="text-xl font-bold text-slate-900">模拟面试</h1>
        <p class="text-xs text-slate-500 mt-1">支持带入简历与「项目管理」沉淀的业务流程图、表结构文档进行深度拷打</p>
      </div>
      <div class="flex items-center gap-2">
        <el-button size="small" :icon="Document" @click="emit('go-tab', 'resume')">简历中心</el-button>
        <el-button size="small" :icon="Cpu" @click="emit('go-tab', 'ai-settings')">{{ activeProvider?.name || '接入 AI' }}</el-button>
      </div>
    </header>

    <section class="app-card p-5">
      <h2 class="font-semibold text-sm text-slate-900 mb-3.5">这次想练什么？</h2>
      <div class="grid grid-cols-2 lg:grid-cols-4 gap-3">
        <button
          v-for="[name, desc] in modes"
          :key="name"
          :aria-label="name"
          :aria-pressed="name === mode"
          class="flex flex-col p-3.5 rounded-xl border text-left transition cursor-pointer hover:border-blue-400"
          :class="name === mode ? 'bg-blue-50 border-blue-500 text-blue-800 shadow-2xs' : 'bg-white border-slate-200 hover:bg-slate-50/70'"
          @click="mode = name"
        >
          <strong class="text-sm">{{ name }}</strong>
          <span class="block text-xs text-slate-500 leading-5 mt-1">{{ desc }}</span>
        </button>
      </div>
      <label class="block mt-4 text-xs font-medium text-slate-700">
        <span>练习重点（可选）</span>
        <el-input
          class="mt-1.5"
          :model-value="focus"
          @update:model-value="emit('update:focus', $event)"
          type="textarea"
          :rows="2"
          placeholder="输入目标岗位要求、想深挖的项目模块或指定题目"
        />
      </label>
      <p v-if="focus.length > 500" class="mt-2 text-amber-700 text-xs">建议将重点精简到 500 字以内，给面试官留出更多简历阅读空间。</p>
      <p v-if="resumeText" class="mt-2.5 text-xs text-blue-700 font-medium">已带入 {{ candidateName }} 的简历，可在开始前核对并勾选关联项目文档。</p>
      <p v-if="!activeProvider" class="mt-2.5 text-xs text-amber-700">首次面试请先接入 AI，配置后回到这里继续。</p>
    </section>

    <!-- 面试官卡片区 -->
    <div class="space-y-3.5">
      <div class="flex items-center justify-between">
        <h2 class="text-[15px] font-bold text-slate-900">选择面试官</h2>
        <el-button text type="primary" size="small" @click="emit('go-tab', 'interviewers')">
          管理面试官
        </el-button>
      </div>

      <el-button v-if="!interviewers.length" @click="emit('go-tab', 'interviewers')">添加第一位面试官</el-button>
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
      width="580px"
      top="4vh"
      append-to-body
    >
      <el-form label-position="top" class="space-y-2">
        <p class="text-xs text-slate-500 mb-3">{{ mode }} · 练习重点、简历与关联项目文档将发送给 {{ activeProvider?.name }}</p>
        <el-form-item label="本轮练习重点（可选）">
          <el-input :model-value="focus" @update:model-value="emit('update:focus', $event)" type="textarea" :rows="2" placeholder="确认本轮练习重点" />
        </el-form-item>
        <el-form-item label="你的称呼">
          <el-input v-model="candidateName" placeholder="例如：李明" />
        </el-form-item>

        <el-form-item v-if="projects.length > 0" label="关联项目管理文档（可选，让面试官按真实业务流程与表结构深挖）">
          <el-select
            v-model="selectedProjectIds"
            multiple
            clearable
            collapse-tags
            collapse-tags-tooltip
            placeholder="勾选要被深挖的项目（自动带入项目总览与业务分组文档）"
            class="w-full"
          >
            <el-option
              v-for="p in projects"
              :key="p.id"
              :label="`${p.name}（${p.docs.length} 篇文档）`"
              :value="p.id"
            />
          </el-select>
          <div v-if="selectedProjectIds.length" class="text-[11px] text-blue-600 mt-1 flex items-center gap-1">
            <Notebook class="w-3.5 h-3.5" />
            已选 {{ selectedProjectIds.length }} 个项目，开场后 AI 将结合你的真实业务文档逐层追问
          </div>
        </el-form-item>

        <el-form-item v-if="resumes.length > 0" label="从简历中心快速带入">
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
              :rows="4"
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
