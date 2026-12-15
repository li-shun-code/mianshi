<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from 'vue';
import { ElMessage } from 'element-plus';
import {
  Calendar,
  Document,
  MagicStick,
  Microphone,
  Notebook,
  Plus,
  Search,
  Suitcase,
} from '@element-plus/icons-vue';
import { tauriApi, type ResumeSummary } from '../api/tauri';
import { target } from '../utils/training';
import {
  JOB_STAGES,
  deleteJob,
  loadJobs,
  summarizeJobStages,
  upsertJob,
  type JobPredictedQuestion,
  type JobRecord,
} from '../utils/jobStore';
import { loadProjects, type ProjectRecord } from '../utils/projectStore';
import { useStealthStore } from '../utils/stealthStore';
import { resumeToPlainText, type ResumeContent } from '../utils/resumeTemplates';

const emit = defineEmits<{
  (e: 'practice', focus: string): void;
  (e: 'collect', question: string, answer: string): void;
}>();

const jobs = ref<JobRecord[]>([]);
const resumes = ref<ResumeSummary[]>([]);
const projects = ref<ProjectRecord[]>([]);
const stageFilter = ref<string>('ALL');
const keyword = ref('');

function makeBlankDraft(): Omit<JobRecord, 'id' | 'updatedAt'> & { id?: string } {
  return {
    company: '',
    role: target.value.role,
    jd: '',
    stage: JOB_STAGES[0],
    date: '',
    notes: '',
    linkedResumeId: undefined,
    linkedProjectIds: [],
    predictedQuestions: [],
  };
}

const draft = ref(makeBlankDraft());
const editing = ref(false);
const editingId = ref<string | null>(null);

// AI 押题弹窗
const predictDialogVisible = ref(false);
const predicting = ref(false);
const activePredictJob = ref<JobRecord | null>(null);
const predictResumeId = ref<number | undefined>(undefined);

const stageSummary = computed(() => summarizeJobStages(jobs.value));

const filteredJobs = computed(() => {
  const kw = keyword.value.trim().toLowerCase();
  return jobs.value.filter((j) => {
    if (stageFilter.value !== 'ALL' && j.stage !== stageFilter.value) return false;
    if (!kw) return true;
    return [j.company, j.role, j.jd, j.notes].join(' ').toLowerCase().includes(kw);
  });
});

const resumeNameMap = computed(() => {
  const m = new Map<number, string>();
  for (const r of resumes.value) m.set(r.id, r.title);
  return m;
});

const projectNameMap = computed(() => {
  const m = new Map<string, string>();
  for (const p of projects.value) m.set(p.id, p.name);
  return m;
});

async function refreshAll() {
  jobs.value = loadJobs();
  projects.value = loadProjects();
  try {
    resumes.value = await tauriApi.listResumes();
  } catch {
    resumes.value = [];
  }
}

function stageTagType(stage: string): 'info' | 'primary' | 'warning' | 'success' | 'danger' {
  if (stage === '已获 Offer') return 'success';
  if (stage === '面试中' || stage === '待面试') return 'primary';
  if (stage === '待反馈') return 'warning';
  if (stage === '已结束') return 'danger';
  return 'info';
}

function openEditor(job?: JobRecord) {
  if (!job) {
    editingId.value = null;
    draft.value = makeBlankDraft();
  } else {
    editingId.value = job.id;
    draft.value = {
      id: job.id,
      company: job.company,
      role: job.role,
      jd: job.jd,
      stage: job.stage,
      date: job.date,
      notes: job.notes,
      linkedResumeId: job.linkedResumeId,
      linkedProjectIds: [...(job.linkedProjectIds || [])],
      predictedQuestions: [...(job.predictedQuestions || [])],
    };
  }
  editing.value = true;
}

function saveDraft() {
  if (!draft.value.company.trim() || !draft.value.role.trim()) {
    ElMessage.warning('请填写公司名称与应聘岗位');
    return;
  }
  jobs.value = upsertJob({
    ...draft.value,
    id: editingId.value || undefined,
  });
  editing.value = false;
  ElMessage.success('岗位进度已保存');
}

function removeEditingJob() {
  if (!editingId.value) return;
  jobs.value = deleteJob(editingId.value);
  editing.value = false;
  ElMessage.success('已删除该岗位记录');
}

function openPredictDialog(job: JobRecord) {
  activePredictJob.value = job;
  predictResumeId.value = job.linkedResumeId || resumes.value[0]?.id;
  predictDialogVisible.value = true;
}

function extractResumeTextById(rid?: number): string {
  if (!rid) return '';
  const found = resumes.value.find((r) => r.id === rid);
  if (!found || !found.versions.length) return '';
  try {
    return resumeToPlainText(JSON.parse(found.versions[0].contentJson) as ResumeContent);
  } catch {
    return '';
  }
}

async function runAiPrediction() {
  const job = activePredictJob.value;
  if (!job) return;
  predicting.value = true;
  try {
    const resumePlain = extractResumeTextById(predictResumeId.value);
    const linkedProjText = (job.linkedProjectIds || [])
      .map((pid) => projects.value.find((p) => p.id === pid))
      .filter((p): p is ProjectRecord => Boolean(p))
      .map((p) => `项目：${p.name}（${p.techStack}）\n${p.description}`)
      .join('\n\n');

    const combinedResume = [resumePlain, linkedProjText].filter(Boolean).join('\n\n');
    const focusTopic = [
      `目标公司：${job.company} · 岗位：${job.role}`,
      job.jd ? `岗位 JD：\n${job.jd}` : '',
    ]
      .filter(Boolean)
      .join('\n');

    const res = await tauriApi.generateQuizQuestions({
      resumeText: combinedResume || `候选人应聘 ${job.company} ${job.role}`,
      folderId: null,
      count: 5,
      difficulty: '中高级',
      focusTopic,
    });

    const predicted: JobPredictedQuestion[] = res.questions.map((q) => ({
      id: q.id,
      title: q.title,
      category: q.category,
      difficulty: q.difficulty,
      hint: q.hint,
      keyPoints: q.keyPoints,
    }));

    jobs.value = upsertJob({
      ...job,
      linkedResumeId: predictResumeId.value,
      predictedQuestions: predicted,
    });
    activePredictJob.value = jobs.value.find((j) => j.id === job.id) || null;
    ElMessage.success(`已为「${job.company} · ${job.role}」生成 ${predicted.length} 道高命中押题`);
  } catch (e: unknown) {
    ElMessage.error(`AI 押题失败：${String(e)}`);
  } finally {
    predicting.value = false;
  }
}

function collectPredicted(q: JobPredictedQuestion) {
  const answer = [
    q.hint ? `【解题思路】\n${q.hint}` : '',
    q.keyPoints.length ? `【核心考点】\n- ${q.keyPoints.join('\n- ')}` : '',
  ]
    .filter(Boolean)
    .join('\n\n');
  predictDialogVisible.value = false;
  emit('collect', q.title, answer);
}

function practicePredicted(q: JobPredictedQuestion) {
  predictDialogVisible.value = false;
  emit('practice', q.title);
}

const { t } = useStealthStore();
onMounted(refreshAll);
onActivated(refreshAll);
</script>

<template>
  <div class="max-w-6xl mx-auto p-6 space-y-5">
    <header class="app-card px-5 py-4 flex flex-wrap justify-between items-center gap-3">
      <div>
        <h1 class="text-2xl font-bold text-slate-900">{{ t('求职管理', '事项追踪') }}</h1>
        <p class="text-xs text-slate-500 mt-1">
          {{ t(`共 ${jobs.length} 个投递岗位 · 跟踪面试进度、关联简历与项目，并用 AI 按 JD 一键押题`, `共 ${jobs.length} 条记录 · 跟踪进展、关联档案与项目文档`) }}
        </p>
      </div>
      <div class="flex items-center gap-2.5">
        <el-input
          v-model="keyword"
          placeholder="搜索公司、岗位或 JD..."
          :prefix-icon="Search"
          clearable
          style="width: 220px"
        />
        <el-button type="primary" :icon="Plus" @click="openEditor()">{{ t('添加岗位', '新建事项') }}</el-button>
      </div>
    </header>

    <!-- 阶段筛选统计栏 -->
    <div v-if="jobs.length > 0" class="flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        class="px-3 py-1.5 rounded-xl text-xs font-medium border transition cursor-pointer"
        :class="
          stageFilter === 'ALL'
            ? 'bg-blue-600 text-white border-blue-600 shadow-2xs'
            : 'bg-white text-slate-600 border-slate-200 hover:border-blue-300 hover:text-blue-700'
        "
        @click="stageFilter = 'ALL'"
      >
        全部 ({{ jobs.length }})
      </button>
      <button
        v-for="s in JOB_STAGES"
        :key="s"
        type="button"
        class="px-3 py-1.5 rounded-xl text-xs font-medium border transition cursor-pointer"
        :class="
          stageFilter === s
            ? 'bg-blue-600 text-white border-blue-600 shadow-2xs'
            : 'bg-white text-slate-600 border-slate-200 hover:border-blue-300 hover:text-blue-700'
        "
        @click="stageFilter = s"
      >
        {{ s }} ({{ stageSummary[s] || 0 }})
      </button>
    </div>

    <section v-if="!filteredJobs.length" class="app-card py-14 px-6 text-center space-y-3">
      <div class="w-12 h-12 rounded-2xl bg-blue-50 text-blue-600 flex items-center justify-center mx-auto">
        <Suitcase class="w-6 h-6" />
      </div>
      <h2 class="text-base font-semibold text-slate-800">
        {{ jobs.length ? '当前筛选条件下暂无岗位' : '准备你的第一场面试' }}
      </h2>
      <p class="text-xs text-slate-500 max-w-md mx-auto">
        {{ jobs.length ? '试试切换阶段或清空搜索关键词。' : '保存公司与岗位 JD，即可关联简历/项目一键生成 AI 押题，或发起针对性模拟面试。' }}
      </p>
      <el-button v-if="!jobs.length" plain type="primary" @click="openEditor()">记录第一家公司</el-button>
    </section>

    <div v-else class="space-y-3.5">
      <article v-for="job in filteredJobs" :key="job.id" class="app-card app-card-hover p-5 space-y-3">
        <div class="flex flex-wrap gap-3 items-start justify-between">
          <div class="flex-1 min-w-0">
            <div class="flex items-center gap-2.5 flex-wrap">
              <h2 class="font-bold text-lg text-slate-900 break-words">{{ job.company }}</h2>
              <el-tag :type="stageTagType(job.stage)" effect="light" round size="small">{{ job.stage }}</el-tag>
              <span
                v-if="job.predictedQuestions?.length"
                class="px-2 py-0.5 rounded-full text-[11px] font-medium bg-blue-50 text-blue-700 border border-blue-200/80"
              >
                已押题 {{ job.predictedQuestions.length }} 道
              </span>
            </div>
            <p class="text-sm text-slate-600 mt-0.5 break-words">{{ job.role }}</p>
          </div>

          <div class="flex items-center gap-2 flex-wrap">
            <el-button size="small" type="primary" plain :icon="MagicStick" @click="openPredictDialog(job)">
              AI 押题与诊断
            </el-button>
            <el-button
              size="small"
              plain
              :icon="Microphone"
              @click="emit('practice', [job.company, job.role, job.jd].filter(Boolean).join('\n'))"
            >
              针对岗位模拟
            </el-button>
            <el-button size="small" @click="openEditor(job)">编辑进度</el-button>
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-2 text-xs">
          <div v-if="job.date" class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-blue-50 text-blue-700 font-medium">
            <el-icon><Calendar /></el-icon>
            <span>面试时间 {{ job.date.replace('T', ' ') }}</span>
          </div>
          <span
            v-if="job.linkedResumeId && resumeNameMap.get(job.linkedResumeId)"
            class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-slate-100 text-slate-700"
          >
            <Document class="w-3.5 h-3.5 text-blue-600" />
            {{ resumeNameMap.get(job.linkedResumeId) }}
          </span>
          <span
            v-for="pid in job.linkedProjectIds || []"
            :key="pid"
            class="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg bg-slate-100 text-slate-700"
          >
            <Notebook class="w-3.5 h-3.5 text-sky-600" />
            {{ projectNameMap.get(pid) || '已关联项目' }}
          </span>
        </div>

        <p v-if="job.notes" class="whitespace-pre-wrap break-words text-xs text-slate-700 leading-6 bg-slate-50/80 rounded-xl p-3 border border-slate-100">
          {{ job.notes }}
        </p>
      </article>
    </div>

    <!-- 新建/编辑岗位弹窗 -->
    <el-dialog v-model="editing" :title="editingId ? '编辑进度' : '添加岗位'" width="560px" top="5vh">
      <el-form label-position="top">
        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="公司">
            <el-input v-model.trim="draft.company" placeholder="公司名称" />
          </el-form-item>
          <el-form-item label="岗位">
            <el-input v-model.trim="draft.role" placeholder="应聘岗位" maxlength="80" />
          </el-form-item>
        </div>
        <el-form-item label="岗位要求 (JD)">
          <el-input v-model="draft.jd" type="textarea" :rows="3" placeholder="粘贴岗位要求，供 AI 押题与针对性模拟面试使用" />
        </el-form-item>
        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="当前进度">
            <el-select v-model="draft.stage" class="w-full">
              <el-option v-for="s in JOB_STAGES" :key="s" :value="s" />
            </el-select>
          </el-form-item>
          <el-form-item label="面试时间">
            <el-date-picker
              v-model="draft.date"
              type="datetime"
              value-format="YYYY-MM-DD HH:mm"
              placeholder="选择面试时间"
              style="width: 100%"
            />
          </el-form-item>
        </div>
        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="投递简历（可选）">
            <el-select v-model="draft.linkedResumeId" clearable placeholder="关联简历" class="w-full">
              <el-option v-for="r in resumes" :key="r.id" :label="r.title" :value="r.id" />
            </el-select>
          </el-form-item>
          <el-form-item label="重点备战项目（可选）">
            <el-select v-model="draft.linkedProjectIds" multiple clearable collapse-tags placeholder="关联项目" class="w-full">
              <el-option v-for="p in projects" :key="p.id" :label="p.name" :value="p.id" />
            </el-select>
          </el-form-item>
        </div>
        <el-form-item label="面试记录">
          <el-input v-model="draft.notes" type="textarea" :rows="3" placeholder="记下被问到的问题、反馈和下一步" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-popconfirm v-if="editingId" title="确认删除此岗位和面试记录？" @confirm="removeEditingJob">
          <template #reference>
            <el-button class="float-left" type="danger" text>删除岗位</el-button>
          </template>
        </el-popconfirm>
        <el-button @click="editing = false">取消</el-button>
        <el-button type="primary" :disabled="!draft.company.trim() || !draft.role.trim()" @click="saveDraft">保存岗位</el-button>
      </template>
    </el-dialog>

    <!-- AI 押题与诊断弹窗 -->
    <el-dialog
      v-model="predictDialogVisible"
      :title="activePredictJob ? `AI 押题与诊断 · ${activePredictJob.company} · ${activePredictJob.role}` : 'AI 押题与诊断'"
      width="680px"
      top="5vh"
    >
      <div v-if="activePredictJob" class="space-y-4">
        <div class="rounded-xl bg-blue-50/60 border border-blue-100 p-3.5 flex flex-wrap items-center justify-between gap-3">
          <div class="flex-1 min-w-[200px]">
            <div class="text-xs font-semibold text-slate-700 mb-1">结合简历与岗位 JD 生成 5 道高频押题</div>
            <el-select v-model="predictResumeId" clearable size="small" placeholder="选择用于匹配的简历（可选）" class="w-full">
              <el-option v-for="r in resumes" :key="r.id" :label="`${r.title} (v${r.currentVersionNo})`" :value="r.id" />
            </el-select>
          </div>
          <el-button type="primary" :icon="MagicStick" :loading="predicting" @click="runAiPrediction">
            {{ predicting ? 'AI 分析 JD 押题中...' : activePredictJob.predictedQuestions?.length ? '重新生成押题' : '开始 AI 押题' }}
          </el-button>
        </div>

        <div v-if="!activePredictJob.predictedQuestions?.length" class="py-10 text-center text-xs text-slate-500">
          点击右上角「开始 AI 押题」，系统将结合你的简历与岗位 JD 预测最可能被追问的 5 道核心题。
        </div>

        <div v-else class="space-y-3 max-h-[55vh] overflow-y-auto pr-1">
          <div
            v-for="(q, idx) in activePredictJob.predictedQuestions"
            :key="q.id"
            class="rounded-xl border border-slate-200/80 bg-white p-4 space-y-2"
          >
            <div class="flex items-start justify-between gap-2">
              <div class="font-semibold text-sm text-slate-900 leading-6">
                <span class="text-blue-600 font-mono mr-1.5">Q{{ idx + 1 }}.</span>{{ q.title }}
              </div>
              <el-tag size="small" effect="light" type="primary" class="shrink-0">{{ q.category }}</el-tag>
            </div>
            <p v-if="q.hint" class="text-xs text-slate-600 leading-5 bg-slate-50 rounded-lg px-3 py-2">
              {{ q.hint }}
            </p>
            <div v-if="q.keyPoints.length" class="flex flex-wrap gap-1.5">
              <span
                v-for="kp in q.keyPoints"
                :key="kp"
                class="px-2 py-0.5 rounded-md bg-blue-50 text-blue-700 text-[11px]"
              >
                {{ kp }}
              </span>
            </div>
            <div class="flex items-center justify-end gap-2 pt-1">
              <el-button size="small" plain type="primary" @click="collectPredicted(q)">
                加入背题
              </el-button>
              <el-button size="small" type="primary" @click="practicePredicted(q)">
                用此题模拟面试
              </el-button>
            </div>
          </div>
        </div>
      </div>
    </el-dialog>
  </div>
</template>
