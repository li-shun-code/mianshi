<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from 'vue';
import {
  ArrowRight,
  Calendar,
  DataAnalysis,
  Document,
  EditPen,
  Microphone,
  Notebook,
  Reading,
  Suitcase,
} from '@element-plus/icons-vue';
import { ElMessage } from 'element-plus';
import { tauriApi, type HistoryItem } from '../api/tauri';
import { cards, clock, current, pending, reviewed, target } from '../utils/training';
import { loadProjects, type ProjectRecord } from '../utils/projectStore';
import { findUpcomingInterviews, loadJobs, type JobRecord } from '../utils/jobStore';
import { useStealthStore } from '../utils/stealthStore';

const { t, isStudyMode } = useStealthStore();

const emit = defineEmits<{
  (e: 'go', tab: 'practice' | 'projects' | 'resume' | 'hall' | 'quiz' | 'history' | 'jobs' | 'library' | 'knowledge'): void;
}>();

const editing = ref(false);
const form = ref({ ...target.value });
const projects = ref<ProjectRecord[]>([]);
const jobs = ref<JobRecord[]>([]);
const historyItems = ref<HistoryItem[]>([]);

const date = computed(() =>
  clock.value.toLocaleDateString('zh-CN', { month: 'long', day: 'numeric', weekday: 'long' }),
);
const days = computed(() =>
  Math.round(
    (Date.parse(target.value.date + 'T00:00:00') - new Date(clock.value).setHours(0, 0, 0, 0)) / 86400000,
  ),
);
const progress = computed(() => Math.min(100, Math.round((reviewed.value.length / Math.max(1, target.value.count)) * 100)));
const due = computed(() => pending.value.filter((c) => c.due).length);
const weakCount = computed(() => cards.value.filter((c) => c.due && !c.streak).length);

const totalDocs = computed(() => projects.value.reduce((acc, p) => acc + p.docs.length, 0));
const learningOutlineStats = computed(() => {
  let totalNodes = 0;
  let masteredNodes = 0;
  let inProgressNodes = 0;
  let totalSummaries = 0;
  for (const p of projects.value) {
    const outline = p.learningState?.outline || [];
    totalNodes += outline.length;
    masteredNodes += outline.filter((n) => n.status === 'mastered').length;
    inProgressNodes += outline.filter((n) => n.status === 'in_progress').length;
    totalSummaries += (p.learningState?.summaries || []).length;
  }
  return { totalNodes, masteredNodes, inProgressNodes, totalSummaries };
});
const recentLearningProjects = computed(() =>
  projects.value
    .filter((p) => (p.learningState?.outline?.length || 0) > 0 || (p.learningState?.summaries?.length || 0) > 0)
    .slice(0, 3),
);
const upcomingInterviews = computed(() => findUpcomingInterviews(jobs.value, clock.value.getTime()));
const latestFinishedInterview = computed(
  () => historyItems.value.find((h) => h.status === 'FINISHED' && h.overallScore !== null) || null,
);

async function refreshDashboard() {
  projects.value = loadProjects();
  jobs.value = loadJobs();
  try {
    historyItems.value = await tauriApi.listInterviewHistory();
  } catch {
    historyItems.value = [];
  }
}

function saveGoal() {
  try {
    localStorage.setItem('mianshi.goal', JSON.stringify(form.value));
    target.value = { ...form.value };
    editing.value = false;
    ElMessage.success('备战目标已更新');
  } catch {
    ElMessage.error('无法保存目标，请检查本地存储空间');
  }
}

onMounted(refreshDashboard);
onActivated(refreshDashboard);
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 xl:px-8 py-6 space-y-5">
    <!-- 紧凑顶部目标抬头（去掉大面积纯装饰背景） -->
    <header class="app-card px-6 py-5 flex flex-wrap items-center justify-between gap-4">
      <div class="space-y-1.5">
        <div class="flex items-center gap-2.5 flex-wrap">
          <h1 class="text-2xl font-bold text-slate-900 tracking-tight">{{ t('今日总览', '今日工作台') }}</h1>
          <button
            v-if="!isStudyMode"
            type="button"
            class="inline-flex items-center gap-1.5 px-3 py-1 rounded-full bg-blue-50 border border-blue-200/80 text-blue-700 text-xs font-semibold hover:bg-blue-100/70 transition cursor-pointer"
            @click="form = { ...target }; editing = true"
          >
            <span>{{ target.role || '设置目标岗位' }}</span>
            <el-icon><EditPen /></el-icon>
          </button>
          <span
            v-if="!isStudyMode && target.date && days >= 0"
            class="px-2.5 py-1 rounded-full bg-slate-100 text-slate-700 text-xs font-medium"
          >
            {{ days === 0 ? '今天目标面试' : `距目标面试 ${days} 天` }}
          </span>
        </div>
        <p class="text-xs text-slate-500">
          {{ date }} · {{ isStudyMode ? '统筹项目文档、可视化带学大纲、知识巩固与本地资料库沉淀' : '统筹项目文档、求职日程、高频刷题与模拟实战' }}
        </p>
      </div>

      <div v-if="!isStudyMode" class="flex items-center gap-2">
        <el-button type="primary" :icon="Reading" @click="emit('go', 'practice')">
          {{ reviewed.length || current?.due ? '继续背题' : '开始今日背题' }}
        </el-button>
        <el-button plain :icon="Microphone" @click="emit('go', 'hall')">{{ t('模拟面试', '技术复盘') }}</el-button>
      </div>
      <div v-else class="flex items-center gap-2">
        <el-button type="primary" :icon="Notebook" @click="emit('go', 'projects')">进入项目学习</el-button>
        <el-button plain :icon="Reading" @click="emit('go', 'practice')">开始知识巩固</el-button>
      </div>
    </header>

    <!-- 全局实时指标卡 -->
    <section class="grid grid-cols-1 gap-4" :class="isStudyMode ? 'sm:grid-cols-3' : 'sm:grid-cols-2 lg:grid-cols-4'">
      <button
        v-if="!isStudyMode"
        type="button"
        class="app-card app-card-hover p-4 text-left space-y-2 cursor-pointer"
        @click="emit('go', 'jobs')"
      >
        <div class="flex items-center justify-between text-xs text-slate-500">
          <span>近期面试日程</span>
          <el-icon class="text-blue-600" :size="16"><Suitcase /></el-icon>
        </div>
        <div class="text-2xl font-bold text-slate-900 tabular-nums">{{ upcomingInterviews.length }}</div>
        <div class="text-[11px] text-slate-500 truncate">
          {{ upcomingInterviews[0] ? `最近：${upcomingInterviews[0].company} · ${upcomingInterviews[0].date}` : `共跟进 ${jobs.length} 个投递岗位` }}
        </div>
      </button>

      <button
        type="button"
        class="app-card app-card-hover p-4 text-left space-y-2 cursor-pointer"
        @click="emit('go', 'projects')"
      >
        <div class="flex items-center justify-between text-xs text-slate-500">
          <span>项目与文档沉淀</span>
          <el-icon class="text-sky-600" :size="16"><Notebook /></el-icon>
        </div>
        <div class="text-2xl font-bold text-slate-900 tabular-nums">
          {{ projects.length }} <span class="text-xs font-medium text-slate-400">项目 / {{ totalDocs }} 篇文档</span>
        </div>
        <div class="text-[11px] text-slate-500 truncate">{{ isStudyMode ? '支持思维导图、ECharts、流程图与持久化大纲带学' : '支持 Mermaid 流程图与 ER 表直连面试' }}</div>
      </button>

      <button
        v-if="isStudyMode"
        type="button"
        class="app-card app-card-hover p-4 text-left space-y-2 cursor-pointer"
        @click="emit('go', 'projects')"
      >
        <div class="flex items-center justify-between text-xs text-slate-500">
          <span>学习大纲进度</span>
          <el-icon class="text-blue-600" :size="16"><DataAnalysis /></el-icon>
        </div>
        <div class="text-2xl font-bold text-slate-900 tabular-nums">
          {{ learningOutlineStats.masteredNodes }} / {{ learningOutlineStats.totalNodes }}
          <span class="text-xs font-medium text-slate-400">节点已掌握</span>
        </div>
        <div class="text-[11px] text-slate-500 truncate">
          {{ learningOutlineStats.inProgressNodes }} 进行中 · 共 {{ learningOutlineStats.totalSummaries }} 条阶段小结
        </div>
      </button>

      <button
        type="button"
        class="app-card app-card-hover p-4 text-left space-y-2 cursor-pointer"
        @click="emit('go', 'library')"
      >
        <div class="flex items-center justify-between text-xs text-slate-500">
          <span>{{ isStudyMode ? '知识巩固与闪卡' : '待复习 / 薄弱题' }}</span>
          <el-icon class="text-amber-600" :size="16"><Reading /></el-icon>
        </div>
        <div class="text-2xl font-bold text-slate-900 tabular-nums">
          {{ due }} <span class="text-xs font-medium text-slate-400">{{ isStudyMode ? `待巩固 · ${weakCount} 薄弱` : `待复习 · ${weakCount} 薄弱` }}</span>
        </div>
        <div class="text-[11px] text-slate-500 truncate">
          {{ isStudyMode ? `知识点共 ${cards.length} 条 · 含 AI 专项演练` : `题库共 ${cards.length} 题 · 含 AI 专项刷题` }}
        </div>
      </button>

      <button
        v-if="!isStudyMode"
        type="button"
        class="app-card app-card-hover p-4 text-left space-y-2 cursor-pointer"
        @click="emit('go', 'history')"
      >
        <div class="flex items-center justify-between text-xs text-slate-500">
          <span>{{ t('最近模拟面试', '最近技术复盘') }}</span>
          <el-icon class="text-emerald-600" :size="16"><DataAnalysis /></el-icon>
        </div>
        <div class="text-2xl font-bold text-slate-900 tabular-nums">
          {{ latestFinishedInterview ? `${latestFinishedInterview.overallScore} 分` : '—' }}
        </div>
        <div class="text-[11px] text-slate-500 truncate">
          {{ latestFinishedInterview ? `${latestFinishedInterview.interviewerName} · ${latestFinishedInterview.recommendation}` : '尚未完成模拟面试' }}
        </div>
      </button>
    </section>

    <!-- 下方双栏：近期面试日程 + 快捷动作 / 今日练题进度 -->
    <div class="grid grid-cols-1 lg:grid-cols-12 gap-5">
      <div :class="isStudyMode ? 'lg:col-span-12 space-y-5' : 'lg:col-span-8 space-y-5'">
        <!-- 近期面试日程提醒 -->
        <section v-if="!isStudyMode && upcomingInterviews.length" class="app-card p-5 space-y-3">
          <div class="flex items-center justify-between">
            <h2 class="text-sm font-bold text-slate-900 flex items-center gap-1.5">
              <el-icon class="text-blue-600"><Calendar /></el-icon>
              即将到来的面试
            </h2>
            <el-button text type="primary" size="small" @click="emit('go', 'jobs')">全部岗位</el-button>
          </div>
          <div class="space-y-2">
            <div
              v-for="job in upcomingInterviews.slice(0, 3)"
              :key="job.id"
              class="rounded-xl bg-blue-50/50 border border-blue-100 px-4 py-3 flex flex-wrap items-center justify-between gap-2"
            >
              <div class="min-w-0">
                <div class="text-sm font-semibold text-slate-900 truncate">{{ job.company }} · {{ job.role }}</div>
                <div class="text-xs text-blue-700 mt-0.5 font-mono">{{ job.date.replace('T', ' ') }}</div>
              </div>
              <el-button size="small" type="primary" plain @click="emit('go', 'jobs')">去押题 / 备战</el-button>
            </div>
          </div>
        </section>

        <!-- 学习模式：最近项目学习大纲进度 -->
        <section v-if="isStudyMode && recentLearningProjects.length" class="app-card p-5 space-y-3">
          <div class="flex items-center justify-between">
            <h2 class="text-sm font-bold text-slate-900 flex items-center gap-1.5">
              <el-icon class="text-blue-600"><Notebook /></el-icon>
              最近学习大纲与阶段沉淀
            </h2>
            <el-button text type="primary" size="small" @click="emit('go', 'projects')">进入学习工作台</el-button>
          </div>
          <div class="space-y-2">
            <div
              v-for="proj in recentLearningProjects"
              :key="proj.id"
              class="rounded-xl bg-sky-50/50 border border-sky-100 px-4 py-3 flex flex-wrap items-center justify-between gap-2"
            >
              <div class="min-w-0">
                <div class="text-sm font-semibold text-slate-900 truncate">{{ proj.name }}</div>
                <div class="text-xs text-slate-600 mt-0.5 truncate">
                  大纲 {{ (proj.learningState?.outline || []).filter((n) => n.status === 'mastered').length }} / {{ (proj.learningState?.outline || []).length }} 已掌握 · {{ (proj.learningState?.summaries || []).length }} 条小结
                </div>
              </div>
              <el-button size="small" type="primary" plain @click="emit('go', 'projects')">继续学习</el-button>
            </div>
          </div>
        </section>

        <!-- 核心工作流快捷入口 -->
        <section class="app-card p-5 space-y-1">
          <h2 class="text-sm font-bold text-slate-900 mb-2">{{ isStudyMode ? '学习工作流' : '核心备战闭环' }}</h2>
          <button type="button" class="step" @click="emit('go', 'projects')">
            <el-icon class="bg-sky-50 text-sky-600"><Notebook /></el-icon>
            <span>{{ isStudyMode ? '项目文档与可视化带学' : '梳理项目与流程图' }}<small>{{ isStudyMode ? '持久化大纲与小结、思维导图/ECharts 图解、专注阅读与安全文档管理' : t('沉淀多文档、业务流程图与 ER 表，支持一键同步简历和模拟面试', '沉淀多文档、业务流程图与 ER 表，支持一键同步档案与技术复盘') }}</small></span>
            <el-icon><ArrowRight /></el-icon>
          </button>
          <button v-if="isStudyMode" type="button" class="step" @click="emit('go', 'practice')">
            <el-icon class="bg-amber-50 text-amber-600"><Reading /></el-icon>
            <span>知识巩固与间隔复习<small>{{ due > 0 ? `当前有 ${due} 条知识点待巩固，支持闪卡复习与 AI 专项演练` : '通过知识闪卡、AI 专项演练与薄弱项追踪巩固核心概念' }}</small></span>
            <el-icon><ArrowRight /></el-icon>
          </button>
          <button v-if="isStudyMode" type="button" class="step" @click="emit('go', 'knowledge')">
            <el-icon class="bg-blue-50 text-blue-600"><Document /></el-icon>
            <span>管理本地资料库<small>导入 Markdown、TXT、ZIP 技术资料，支持 AI 提炼可视化导图并存为项目文档</small></span>
            <el-icon><ArrowRight /></el-icon>
          </button>
          <button v-if="!isStudyMode" type="button" class="step" @click="emit('go', 'resume')">
            <el-icon class="bg-amber-50 text-amber-600"><Document /></el-icon>
            <span>打磨简历与项目亮点<small>结合项目库用 STAR 法则提炼可量化工程成果</small></span>
            <el-icon><ArrowRight /></el-icon>
          </button>
          <button v-if="!isStudyMode" type="button" class="step" @click="emit('go', 'hall')">
            <el-icon class="bg-emerald-50 text-emerald-600"><Microphone /></el-icon>
            <span>{{ t('带上项目文档模拟面试', '基于项目文档技术复盘') }}<small>{{ t('直接勾选项目文档与简历，演练高强度项目深挖与复盘', '勾选项目文档与档案，进行架构深挖与问题演练') }}</small></span>
            <el-icon><ArrowRight /></el-icon>
          </button>
          <button v-if="!isStudyMode" type="button" class="step" @click="emit('go', 'practice')">
            <el-icon class="bg-blue-50 text-blue-600"><Reading /></el-icon>
            <span>背题与 AI 点评<small>{{ current?.question || '本轮待练已完成，可前往 AI 专项刷题继续强化' }}</small></span>
            <el-icon><ArrowRight /></el-icon>
          </button>
        </section>
      </div>

      <section v-if="!isStudyMode" class="lg:col-span-4 app-card p-5 flex flex-col justify-between">
        <div>
          <h2 class="text-sm font-bold text-slate-900">今日背题目标</h2>
          <p class="text-xs text-slate-500 mt-1">每天保持稳定输出，间隔重复巩固高频考点</p>
        </div>

        <div
          class="progress-circle"
          :style="{ background: 'conic-gradient(#2563eb ' + progress + '%, #e2e8f0 0)' }"
        >
          <div>
            <strong class="text-2xl text-slate-900 tabular-nums">{{ reviewed.length }} / {{ target.count }}</strong>
            <small>今日已练题数</small>
          </div>
        </div>

        <div class="space-y-2">
          <el-button type="primary" plain class="w-full" @click="emit('go', 'quiz')">
            去 AI 专项刷题
          </el-button>
          <button
            type="button"
            class="text-blue-600 hover:text-blue-700 font-medium text-xs w-full py-2 rounded-xl hover:bg-blue-50/70 transition cursor-pointer"
            @click="emit('go', 'history')"
          >
            查看全部面试复盘
          </button>
        </div>
      </section>
    </div>

    <el-dialog v-model="editing" title="设置备战目标" width="440px">
      <el-form label-position="top" @submit.prevent="saveGoal">
        <el-form-item label="目标岗位">
          <el-input v-model="form.role" placeholder="例如：后端开发工程师" maxlength="50" />
        </el-form-item>
        <el-form-item label="目标面试日期（可选）">
          <el-date-picker
            v-model="form.date"
            type="date"
            value-format="YYYY-MM-DD"
            placeholder="选择目标面试日期"
            style="width: 100%"
          />
        </el-form-item>
        <el-form-item label="每天练几道题">
          <el-input-number v-model="form.count" :precision="0" :min="1" :max="100" />
        </el-form-item>
        <div class="flex justify-end gap-2 pt-2">
          <el-button @click="editing = false">取消</el-button>
          <el-button type="primary" native-type="submit" :disabled="!form.count">保存目标</el-button>
        </div>
      </el-form>
    </el-dialog>
  </div>
</template>

<style scoped>
.step {
  display: flex;
  align-items: center;
  gap: 14px;
  width: 100%;
  text-align: left;
  padding: 12px 8px;
  border-radius: 12px;
  font-size: 14px;
  font-weight: 600;
  color: #1e293b;
  transition: background-color 0.15s ease, color 0.15s ease;
  cursor: pointer;
}
.step + .step {
  border-top: 1px solid #f1f5f9;
}
.step:hover {
  background-color: #f8fafc;
  color: #2563eb;
}
.step span {
  min-width: 0;
  flex: 1;
}
.step i:first-child {
  width: 38px;
  height: 38px;
  border-radius: 11px;
  font-size: 18px;
}
.step i:last-child {
  color: #94a3b8;
}
small {
  display: block;
  margin-top: 2px;
  color: #64748b;
  font-weight: 400;
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.progress-circle,
.progress-circle div {
  display: grid;
  place-content: center;
  text-align: center;
  border-radius: 50%;
}
.progress-circle {
  width: 152px;
  height: 152px;
  margin: 18px auto;
}
.progress-circle div {
  width: 132px;
  height: 132px;
  background: #ffffff;
}
</style>
