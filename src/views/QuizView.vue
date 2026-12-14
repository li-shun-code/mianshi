<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ChatDotRound,
  Check,
  Delete,
  Document,
  EditPen,
  FolderOpened,
  MagicStick,
  Promotion,
  QuestionFilled,
  Reading,
  RefreshRight,
  View,
} from '@element-plus/icons-vue';
import { marked } from 'marked';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  tauriApi,
  isStreamCancelled,
  type FolderItem,
  type QuizEvaluationResult,
  type QuizQuestionItem,
  type QuizSessionView,
  type ResumeSummary,
  type SimpleChatTurn,
} from '../api/tauri';
import { resumeToPlainText, type ResumeContent } from '../utils/resumeTemplates';
import ModelSwitcher from '../components/ModelSwitcher.vue';

const emit = defineEmits<{ (e: 'collect', question: string, answer: string): void }>();

interface QuestionState {
  answer: string;
  showHint: boolean;
  evaluating: boolean;
  evaluation: QuizEvaluationResult | null;
  followups: SimpleChatTurn[];
  followupInput: string;
  explaining: boolean;
  streamingReply: string;
}

const resumes = ref<ResumeSummary[]>([]);
const folders = ref<FolderItem[]>([]);
const totalDocs = ref(0);

const selectedResumeId = ref<number | undefined>(undefined);
const resumeText = ref('');
const selectedFolderId = ref<number>(0);
const questionCount = ref<number>(5);
const difficulty = ref<string>('中高级');
const focusTopic = ref<string>('');

const configExpanded = ref(true);
const generating = ref(false);
const questions = ref<QuizQuestionItem[]>([]);
const matchedDocs = ref<string[]>([]);
const activeIndex = ref(0);
const states = ref<Record<string, QuestionState>>({});
const savedQuizzes = ref<QuizSessionView[]>([]);
const activeQuizId = ref<number | null>(null);
let quizSaveTimer: number | null = null;
let hydratingQuiz = false;

let unlistenExplain: UnlistenFn | null = null;

const currentQuestion = computed(() => questions.value[activeIndex.value] || null);
const currentState = computed<QuestionState | null>(() => {
  const q = currentQuestion.value;
  if (!q) return null;
  if (!states.value[q.id]) {
    states.value[q.id] = {
      answer: '',
      showHint: false,
      evaluating: false,
      evaluation: null,
      followups: [],
      followupInput: '',
      explaining: false,
      streamingReply: '',
    };
  }
  return states.value[q.id];
});

const completedStats = computed(() => {
  let answered = 0;
  let scoreSum = 0;
  let scoredCount = 0;
  for (const q of questions.value) {
    const st = states.value[q.id];
    if (st?.evaluation) {
      answered += 1;
      if (st.evaluation.score > 0) {
        scoreSum += st.evaluation.score;
        scoredCount += 1;
      }
    }
  }
  return {
    answered,
    avgScore: scoredCount > 0 ? Math.round(scoreSum / scoredCount) : null,
  };
});

function renderMd(md: string): string {
  return marked.parse(md || '', { async: false }) as string;
}

function onSelectResume(rid: number | undefined) {
  const found = resumes.value.find((r) => r.id === rid);
  if (!found || !found.versions.length) return;
  try {
    const parsed = JSON.parse(found.versions[0].contentJson) as ResumeContent;
    resumeText.value = resumeToPlainText(parsed);
    ElMessage.success(`已载入简历「${found.title}」`);
  } catch {
    // ignore
  }
}

function applyQuizSession(sess: QuizSessionView) {
  hydratingQuiz = true;
  try {
    activeQuizId.value = sess.id;
    difficulty.value = sess.difficulty || '中高级';
    focusTopic.value = sess.focusTopic || '';
    resumeText.value = sess.resumeText || resumeText.value;
    selectedFolderId.value = sess.folderId || 0;
    matchedDocs.value = JSON.parse(sess.matchedDocsJson || '[]');
    questions.value = JSON.parse(sess.questionsJson || '[]');
    const parsedStates = JSON.parse(sess.statesJson || '{}') as Record<string, Partial<QuestionState>>;
    const normalized: Record<string, QuestionState> = {};
    for (const q of questions.value) {
      const s = parsedStates[q.id] || {};
      normalized[q.id] = {
        answer: s.answer || '',
        showHint: Boolean(s.showHint),
        evaluating: false,
        evaluation: s.evaluation || null,
        followups: Array.isArray(s.followups) ? s.followups : [],
        followupInput: s.followupInput || '',
        explaining: false,
        streamingReply: '',
      };
    }
    states.value = normalized;
    activeIndex.value = Math.min(Math.max(0, sess.activeIndex || 0), Math.max(0, questions.value.length - 1));
    configExpanded.value = questions.value.length === 0;
  } catch {
    // ignore corrupt record
  } finally {
    hydratingQuiz = false;
  }
}

async function persistCurrentQuiz() {
  if (hydratingQuiz || questions.value.length === 0) return;
  const titleBase = focusTopic.value.trim() || `${difficulty.value}专项练习`;
  const title = `${titleBase} · ${questions.value.length}题`;
  const cleanStates: Record<string, unknown> = {};
  for (const [qid, st] of Object.entries(states.value)) {
    cleanStates[qid] = {
      answer: st.answer,
      showHint: st.showHint,
      evaluation: st.evaluation,
      followups: st.followups,
      followupInput: st.followupInput,
    };
  }
  try {
    const id = await tauriApi.saveQuizSession({
      id: activeQuizId.value,
      title,
      difficulty: difficulty.value,
      focusTopic: focusTopic.value,
      resumeText: resumeText.value,
      folderId: selectedFolderId.value,
      matchedDocsJson: JSON.stringify(matchedDocs.value),
      questionsJson: JSON.stringify(questions.value),
      statesJson: JSON.stringify(cleanStates),
      activeIndex: activeIndex.value,
    });
    activeQuizId.value = id;
    savedQuizzes.value = await tauriApi.listQuizSessions();
  } catch {
    // ignore background save error
  }
}

function scheduleQuizSave() {
  if (hydratingQuiz || questions.value.length === 0) return;
  if (quizSaveTimer) window.clearTimeout(quizSaveTimer);
  quizSaveTimer = window.setTimeout(() => {
    void persistCurrentQuiz();
  }, 800);
}

watch([states, activeIndex], () => scheduleQuizSave(), { deep: true });

async function removeQuizSession(id: number) {
  try {
    await ElMessageBox.confirm('确认删除该条刷题练习记录吗？', '删除练习记录', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteQuizSession(id);
    savedQuizzes.value = await tauriApi.listQuizSessions();
    if (activeQuizId.value === id) {
      activeQuizId.value = null;
      questions.value = [];
      states.value = {};
      configExpanded.value = true;
    }
    ElMessage.success('已删除刷题记录');
  } catch {
    // cancelled
  }
}

async function loadInitialData(restoreLatest = false) {
  try {
    const [rs, kb, qs] = await Promise.all([
      tauriApi.listResumes(),
      tauriApi.listKnowledgeFolders(),
      tauriApi.listQuizSessions(),
    ]);
    resumes.value = rs;
    folders.value = kb.folders;
    totalDocs.value = kb.totalDocs;
    savedQuizzes.value = qs;
    if (rs.length > 0 && !selectedResumeId.value) {
      selectedResumeId.value = rs[0].id;
      onSelectResume(rs[0].id);
    }
    if (restoreLatest && qs.length > 0 && questions.value.length === 0) {
      applyQuizSession(qs[0]);
    }
  } catch (e: unknown) {
    ElMessage.error(String(e));
  }
}

async function generateQuiz() {
  if (!resumeText.value.trim() && totalDocs.value === 0) {
    ElMessage.warning('请先选择一份简历、粘贴简历内容，或先导入本地知识库文档');
    return;
  }
  generating.value = true;
  try {
    const res = await tauriApi.generateQuizQuestions({
      resumeText: resumeText.value,
      folderId: selectedFolderId.value > 0 ? selectedFolderId.value : null,
      count: questionCount.value,
      difficulty: difficulty.value,
      focusTopic: focusTopic.value,
    });
    activeQuizId.value = null;
    questions.value = res.questions;
    matchedDocs.value = res.matchedDocs;
    states.value = {};
    for (const q of res.questions) {
      states.value[q.id] = {
        answer: '',
        showHint: false,
        evaluating: false,
        evaluation: null,
        followups: [],
        followupInput: '',
        explaining: false,
        streamingReply: '',
      };
    }
    activeIndex.value = 0;
    configExpanded.value = false;
    await persistCurrentQuiz();
    ElMessage.success(`已生成 ${res.questions.length} 道专属测验题并自动存档`);
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    generating.value = false;
  }
}

async function submitOrPeek(peekOnly: boolean) {
  const q = currentQuestion.value;
  const st = currentState.value;
  if (!q || !st) return;
  if (!peekOnly && !st.answer.trim()) {
    ElMessage.warning('请先写下你的回答，或点击「直接查看解析」');
    return;
  }
  st.evaluating = true;
  try {
    const res = await tauriApi.evaluateQuizAnswer({
      question: q.title,
      keyPoints: q.keyPoints,
      userAnswer: peekOnly ? '' : st.answer,
      resumeText: resumeText.value,
    });
    st.evaluation = res;
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    st.evaluating = false;
  }
}

async function sendFollowup(preset?: string) {
  const q = currentQuestion.value;
  const st = currentState.value;
  if (!q || !st || st.explaining) return;
  const text = (preset ?? st.followupInput).trim();
  if (!text) return;

  const historySnapshot = [...st.followups];
  st.followups.push({ role: 'user', content: text });
  st.followupInput = '';
  st.explaining = true;
  st.streamingReply = '';

  try {
    const reply = await tauriApi.explainQuizFollowup({
      question: q.title,
      standardAnswer: st.evaluation?.standardAnswer || q.keyPoints.join('；'),
      history: historySnapshot,
      userQuestion: text,
    });
    st.followups.push({ role: 'assistant', content: reply });
    await persistCurrentQuiz();
  } catch (e: unknown) {
    if (isStreamCancelled(e)) {
      const partial = st.streamingReply.trim();
      st.followups.push({
        role: 'assistant',
        content: partial ? `${partial}\n\n*（已停止生成）*` : '（已停止讲解生成）',
      });
    } else {
      ElMessage.error(String(e));
    }
  } finally {
    st.explaining = false;
    st.streamingReply = '';
  }
}

async function stopFollowup() {
  await tauriApi.cancelAiStream('quiz-followup');
}

async function retryLastFollowup() {
  const st = currentState.value;
  if (!st || st.explaining) return;
  const lastUser = [...st.followups].reverse().find((t) => t.role === 'user');
  if (!lastUser) return;
  if (st.followups[st.followups.length - 1]?.role === 'assistant') {
    st.followups.pop();
  }
  if (st.followups[st.followups.length - 1]?.role === 'user') {
    st.followups.pop();
  }
  await sendFollowup(lastUser.content);
}

onMounted(async () => {
  await loadInitialData(true);
  try {
    unlistenExplain = await tauriApi.onQuizExplainStream((payload) => {
      if (currentState.value && currentState.value.explaining) {
        currentState.value.streamingReply += payload.delta;
      }
    });
  } catch {
    // ignore outside tauri
  }
});

onActivated(() => {
  void loadInitialData(false);
});

onBeforeUnmount(() => {
  if (quizSaveTimer) window.clearTimeout(quizSaveTimer);
  if (unlistenExplain) {
    unlistenExplain();
    unlistenExplain = null;
  }
});
</script>

<template>
  <div class="max-w-7xl mx-auto px-6 py-6 space-y-5">
    <!-- 顶部标题栏 -->
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <h1 class="text-xl font-bold text-slate-900 tracking-tight">专项刷题与 AI 讲解</h1>
        <p class="text-xs text-slate-500 mt-1">
          结合你的简历项目与本地资料库（共 {{ totalDocs.toLocaleString() }} 篇）精准命题，支持自测评分与 1v1 追问讲解
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <el-select
          v-if="savedQuizzes.length > 0"
          :model-value="activeQuizId ?? undefined"
          size="small"
          style="width: 240px"
          placeholder="切换历史刷题记录"
          @change="(id: number) => { const found = savedQuizzes.find((x) => x.id === id); if (found) applyQuizSession(found); }"
        >
          <el-option v-for="qs in savedQuizzes" :key="qs.id" :label="`${qs.title} (${qs.updatedAt.slice(5, 16)})`" :value="qs.id" />
        </el-select>
        <el-button
          v-if="activeQuizId"
          size="small"
          type="danger"
          text
          :icon="Delete"
          @click="removeQuizSession(activeQuizId)"
        >
          删除本套
        </el-button>
        <el-button
          v-if="questions.length > 0"
          size="small"
          :icon="RefreshRight"
          @click="configExpanded = !configExpanded"
        >
          {{ configExpanded ? '收起出题设置' : '重新配置出题' }}
        </el-button>
      </div>
    </div>

    <!-- 出题配置面板 -->
    <div v-show="configExpanded || questions.length === 0" class="app-card p-5 space-y-4">
      <div class="grid grid-cols-1 md:grid-cols-12 gap-4">
        <div class="md:col-span-4 space-y-1.5">
          <label class="text-xs font-semibold text-slate-700 flex items-center gap-1.5">
            <el-icon class="text-blue-600"><Document /></el-icon>
            选择简历（自动提取项目与技术栈）
          </label>
          <el-select
            v-model="selectedResumeId"
            clearable
            placeholder="从简历中心选择，或在下方粘贴"
            class="w-full"
            @change="onSelectResume"
          >
            <el-option
              v-for="r in resumes"
              :key="r.id"
              :label="`${r.title} · v${r.currentVersionNo}`"
              :value="r.id"
            />
          </el-select>
        </div>

        <div class="md:col-span-4 space-y-1.5">
          <label class="text-xs font-semibold text-slate-700 flex items-center gap-1.5">
            <el-icon class="text-blue-600"><FolderOpened /></el-icon>
            关联本地知识库范围
          </label>
          <el-select v-model="selectedFolderId" class="w-full" placeholder="全库检索">
            <el-option :value="0" :label="`全部资料库（${totalDocs.toLocaleString()} 篇）`" />
            <el-option
              v-for="f in folders"
              :key="f.id"
              :value="f.id"
              :label="`${f.fullPath}（${f.docCount} 篇）`"
            />
          </el-select>
        </div>

        <div class="md:col-span-2 space-y-1.5">
          <label class="text-xs font-semibold text-slate-700">题量</label>
          <el-select v-model="questionCount" class="w-full">
            <el-option :value="3" label="3 题（快速）" />
            <el-option :value="5" label="5 题（标准）" />
            <el-option :value="8" label="8 题（强化）" />
            <el-option :value="10" label="10 题（深度）" />
          </el-select>
        </div>

        <div class="md:col-span-2 space-y-1.5">
          <label class="text-xs font-semibold text-slate-700">难度定位</label>
          <el-select v-model="difficulty" class="w-full">
            <el-option value="中级" label="中级" />
            <el-option value="中高级" label="中高级" />
            <el-option value="高级/架构" label="高级/架构" />
          </el-select>
        </div>
      </div>

      <div class="grid grid-cols-1 md:grid-cols-12 gap-4 items-end">
        <div class="md:col-span-8 space-y-1.5">
          <label class="text-xs font-semibold text-slate-700">简历文本摘要（可直接修改或补充想被考察的重点）</label>
          <el-input
            v-model="resumeText"
            type="textarea"
            :rows="3"
            placeholder="已选择简历会自动填入，也可以直接粘贴你的项目经历或技术关键词..."
          />
        </div>
        <div class="md:col-span-4 space-y-2.5">
          <div class="space-y-1.5">
            <label class="text-xs font-semibold text-slate-700">重点考察方向（可选）</label>
            <el-input
              v-model="focusTopic"
              placeholder="如：Redis缓存一致性、JVM调优、订单并发"
            />
          </div>
          <el-button
            type="primary"
            class="w-full !h-10"
            :icon="MagicStick"
            :loading="generating"
            @click="generateQuiz"
          >
            {{ generating ? 'AI 正在检索资料并出题...' : '智能生成专属面试题' }}
          </el-button>
        </div>
      </div>
    </div>

    <!-- 测验主体工作区 -->
    <div v-if="questions.length > 0 && currentQuestion && currentState" class="grid grid-cols-1 lg:grid-cols-12 gap-5 items-start">
      <!-- 左侧题号导航与进度 -->
      <aside class="lg:col-span-3 space-y-4">
        <div class="app-card p-4 space-y-3.5">
          <div class="flex items-center justify-between">
            <span class="text-xs font-bold text-slate-800">答题进度</span>
            <span class="text-xs font-mono text-blue-600 font-semibold">
              {{ completedStats.answered }} / {{ questions.length }}
            </span>
          </div>
          <el-progress
            :percentage="Math.round((completedStats.answered / questions.length) * 100)"
            :stroke-width="6"
            :show-text="false"
          />
          <div v-if="completedStats.avgScore !== null" class="flex items-center justify-between text-xs bg-blue-50/70 border border-blue-100 rounded-xl px-3 py-2">
            <span class="text-slate-600">当前自测均分</span>
            <span class="font-bold font-mono text-blue-700">{{ completedStats.avgScore }} 分</span>
          </div>

          <div class="space-y-1.5 pt-1">
            <button
              v-for="(q, idx) in questions"
              :key="q.id"
              type="button"
              @click="activeIndex = idx"
              class="w-full text-left px-3 py-2.5 rounded-xl border transition-all cursor-pointer flex items-start justify-between gap-2"
              :class="
                idx === activeIndex
                  ? 'bg-blue-50 border-blue-300 text-blue-800'
                  : 'bg-white border-slate-100 hover:border-blue-200 text-slate-700'
              "
            >
              <div class="min-w-0">
                <div class="text-xs font-semibold flex items-center gap-1.5">
                  <span class="font-mono text-[11px] px-1.5 py-0.5 rounded bg-white border border-slate-200/80">
                    Q{{ idx + 1 }}
                  </span>
                  <span class="truncate">{{ q.category }}</span>
                </div>
                <div class="text-[11px] text-slate-500 line-clamp-1 mt-1">{{ q.title }}</div>
              </div>
              <span
                v-if="states[q.id]?.evaluation"
                class="shrink-0 text-[10px] font-semibold px-1.5 py-0.5 rounded-md"
                :class="
                  (states[q.id].evaluation?.score || 0) >= 75
                    ? 'bg-emerald-50 text-emerald-700 border border-emerald-200'
                    : (states[q.id].evaluation?.score || 0) > 0
                      ? 'bg-amber-50 text-amber-700 border border-amber-200'
                      : 'bg-slate-100 text-slate-600'
                "
              >
                {{ (states[q.id].evaluation?.score || 0) > 0 ? `${states[q.id].evaluation?.score}分` : '已看' }}
              </span>
            </button>
          </div>
        </div>

        <div v-if="matchedDocs.length > 0" class="app-card p-4 space-y-2">
          <div class="text-xs font-bold text-slate-800 flex items-center gap-1.5">
            <el-icon class="text-blue-600"><Reading /></el-icon>
            本次命中的本地资料
          </div>
          <div class="space-y-1.5">
            <div
              v-for="doc in matchedDocs"
              :key="doc"
              class="text-[11px] text-slate-600 bg-slate-50 border border-slate-100 rounded-lg px-2.5 py-1.5 truncate"
              :title="doc"
            >
              {{ doc }}
            </div>
          </div>
        </div>
      </aside>

      <!-- 右侧当前题目作答、评分与追问讲解 -->
      <div class="lg:col-span-9 space-y-4">
        <!-- 题目与作答卡 -->
        <div class="app-card p-6 space-y-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-wrap items-center gap-2">
              <span class="px-2.5 py-0.5 rounded-lg bg-blue-600 text-white text-xs font-mono font-semibold">
                第 {{ activeIndex + 1 }} / {{ questions.length }} 题
              </span>
              <el-tag size="small" type="primary" effect="light">{{ currentQuestion.sourceType }}</el-tag>
              <el-tag size="small" effect="plain">{{ currentQuestion.category }}</el-tag>
              <el-tag size="small" type="info" effect="plain">{{ currentQuestion.difficulty }}</el-tag>
            </div>
            <span v-if="currentQuestion.knowledgeRef" class="text-[11px] text-slate-500">
              出处：{{ currentQuestion.knowledgeRef }}
            </span>
          </div>

          <h2 class="text-base font-bold text-slate-900 leading-relaxed">
            {{ currentQuestion.title }}
          </h2>

          <el-button size="small" type="primary" plain
            @click="emit('collect', currentQuestion.title, currentState.evaluation?.standardAnswer || currentQuestion.keyPoints.join('；'))">
            加入背题
          </el-button>

          <!-- 思考切入提示 -->
          <div>
            <el-button
              size="small"
              text
              type="primary"
              :icon="QuestionFilled"
              @click="currentState.showHint = !currentState.showHint"
            >
              {{ currentState.showHint ? '隐藏思考提示' : '卡壳了？查看思考切入提示' }}
            </el-button>
            <div
              v-if="currentState.showHint"
              class="mt-2 rounded-xl bg-blue-50/60 border border-blue-100 px-3.5 py-2.5 text-xs text-slate-700 leading-relaxed"
            >
              <div class="font-semibold text-blue-700 mb-1">思考方向提示</div>
              <div>{{ currentQuestion.hint }}</div>
              <div v-if="currentQuestion.keyPoints.length" class="flex flex-wrap gap-1.5 mt-2">
                <span
                  v-for="kp in currentQuestion.keyPoints"
                  :key="kp"
                  class="px-2 py-0.5 rounded-md bg-white border border-blue-100 text-[11px] text-blue-700"
                >
                  {{ kp }}
                </span>
              </div>
            </div>
          </div>

          <!-- 考生作答区 -->
          <div class="space-y-2.5">
            <label class="text-xs font-semibold text-slate-700 flex items-center gap-1.5">
              <el-icon class="text-blue-600"><EditPen /></el-icon>
              我的作答
            </label>
            <el-input
              v-model="currentState.answer"
              type="textarea"
              :rows="5"
              placeholder="试着像真实面试一样分点作答（原理 + 落地实践 + 边界/取舍）..."
            />
            <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
              <div class="flex items-center gap-2">
                <el-button
                  size="small"
                  :disabled="activeIndex === 0"
                  @click="activeIndex -= 1"
                >
                  上一题
                </el-button>
                <el-button
                  size="small"
                  :disabled="activeIndex === questions.length - 1"
                  @click="activeIndex += 1"
                >
                  下一题
                </el-button>
              </div>
              <div class="flex items-center gap-2">
                <el-button
                  :icon="View"
                  :loading="currentState.evaluating"
                  @click="submitOrPeek(true)"
                >
                  直接查看解析
                </el-button>
                <el-button
                  type="primary"
                  :icon="Check"
                  :loading="currentState.evaluating"
                  @click="submitOrPeek(false)"
                >
                  {{ currentState.evaluating ? 'AI 批改讲解中...' : '提交作答并评分' }}
                </el-button>
              </div>
            </div>
          </div>
        </div>

        <!-- AI 评分与深度解析卡片 -->
        <div v-if="currentState.evaluation" class="app-card p-6 space-y-5">
          <div class="flex flex-wrap items-center justify-between gap-3 pb-4 border-b border-slate-100">
            <div class="flex items-center gap-3">
              <div
                class="px-3.5 py-2 rounded-xl font-mono font-bold text-lg"
                :class="
                  currentState.evaluation.score >= 75
                    ? 'bg-emerald-50 text-emerald-700 border border-emerald-200'
                    : currentState.evaluation.score > 0
                      ? 'bg-amber-50 text-amber-700 border border-amber-200'
                      : 'bg-blue-50 text-blue-700 border border-blue-200'
                "
              >
                {{ currentState.evaluation.score > 0 ? `${currentState.evaluation.score} 分` : '解析模式' }}
              </div>
              <div>
                <div class="text-sm font-bold text-slate-900">{{ currentState.evaluation.verdict }}</div>
                <div class="text-xs text-slate-500 mt-0.5">对照下方高分参考答案与底层原理补全盲区</div>
              </div>
            </div>
          </div>

          <div
            v-if="currentState.evaluation.strengths.length || currentState.evaluation.gaps.length"
            class="grid grid-cols-1 md:grid-cols-2 gap-3.5"
          >
            <div class="rounded-xl bg-emerald-50/50 border border-emerald-100 p-3.5 space-y-1.5">
              <div class="text-xs font-bold text-emerald-800">回答亮点</div>
              <ul v-if="currentState.evaluation.strengths.length" class="list-disc pl-4 space-y-1 text-xs text-slate-700">
                <li v-for="(s, idx) in currentState.evaluation.strengths" :key="idx">{{ s }}</li>
              </ul>
              <div v-else class="text-xs text-slate-400">暂无（直接查看解析）</div>
            </div>

            <div class="rounded-xl bg-amber-50/50 border border-amber-100 p-3.5 space-y-1.5">
              <div class="text-xs font-bold text-amber-800">遗漏与补强点</div>
              <ul v-if="currentState.evaluation.gaps.length" class="list-disc pl-4 space-y-1 text-xs text-slate-700">
                <li v-for="(g, idx) in currentState.evaluation.gaps" :key="idx">{{ g }}</li>
              </ul>
              <div v-else class="text-xs text-slate-400">核心要点覆盖完整</div>
            </div>
          </div>

          <div class="space-y-2">
            <div class="text-xs font-bold text-slate-900 flex items-center gap-1.5">
              <span class="w-1 h-3.5 rounded-full bg-blue-600" />
              高分口述参考答案
            </div>
            <div
              class="rounded-xl bg-slate-50/80 border border-slate-200/70 p-4 text-xs text-slate-800 leading-relaxed md-body"
              v-html="renderMd(currentState.evaluation.standardAnswer)"
            />
          </div>

          <div class="space-y-2">
            <div class="text-xs font-bold text-slate-900 flex items-center gap-1.5">
              <span class="w-1 h-3.5 rounded-full bg-sky-500" />
              底层原理与追问陷阱拆解
            </div>
            <div
              class="rounded-xl bg-blue-50/40 border border-blue-100 p-4 text-xs text-slate-800 leading-relaxed md-body"
              v-html="renderMd(currentState.evaluation.deepExplanation)"
            />
          </div>
        </div>

        <!-- 本题 1v1 追问讲解区 -->
        <div class="app-card p-5 space-y-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2.5 flex-wrap">
              <div class="text-xs font-bold text-slate-900 flex items-center gap-1.5">
                <el-icon class="text-blue-600"><ChatDotRound /></el-icon>
                没完全听懂？向 AI 私教继续追问本题
              </div>
              <ModelSwitcher :disabled="currentState.explaining" placement="bottom-start" compact />
            </div>
            <div class="flex flex-wrap gap-1.5">
              <button
                type="button"
                class="px-2.5 py-1 rounded-lg bg-slate-50 hover:bg-blue-50 border border-slate-200/80 hover:border-blue-200 text-[11px] text-slate-600 hover:text-blue-700 transition cursor-pointer"
                @click="sendFollowup('能用通俗易懂的类比再讲一遍核心原理吗？')"
              >
                用通俗类比讲一遍
              </button>
              <button
                type="button"
                class="px-2.5 py-1 rounded-lg bg-slate-50 hover:bg-blue-50 border border-slate-200/80 hover:border-blue-200 text-[11px] text-slate-600 hover:text-blue-700 transition cursor-pointer"
                @click="sendFollowup('如果面试官继续深挖这道题，下一步最可能追问什么？怎么答？')"
              >
                面试官下一步会怎么追问？
              </button>
              <button
                type="button"
                class="px-2.5 py-1 rounded-lg bg-slate-50 hover:bg-blue-50 border border-slate-200/80 hover:border-blue-200 text-[11px] text-slate-600 hover:text-blue-700 transition cursor-pointer"
                @click="sendFollowup('给我一段 60 秒内能在面试中直接口述的精炼回答模板')"
              >
                60 秒口述模板
              </button>
            </div>
          </div>

          <div v-if="currentState.followups.length || currentState.explaining || currentState.streamingReply" class="space-y-2.5 max-h-80 overflow-y-auto pr-1">
            <div
              v-for="(turn, tidx) in currentState.followups"
              :key="tidx"
              class="flex"
              :class="turn.role === 'user' ? 'justify-end' : 'justify-start'"
            >
              <div
                class="max-w-[85%] rounded-2xl px-3.5 py-2.5 text-xs leading-relaxed"
                :class="
                  turn.role === 'user'
                    ? 'bg-blue-600 text-white'
                    : 'bg-slate-50 border border-slate-200/80 text-slate-800 md-body'
                "
              >
                <div v-if="turn.role === 'user'" class="whitespace-pre-wrap">{{ turn.content }}</div>
                <div v-else v-html="renderMd(turn.content)" />
              </div>
            </div>

            <div v-if="currentState.explaining && !currentState.streamingReply" class="flex justify-start">
              <div class="rounded-2xl px-3.5 py-2.5 text-xs bg-blue-50/70 border border-blue-200 text-blue-700 flex items-center gap-2">
                <span class="typing-dots"><span /><span /><span /></span>
                <span>AI 私教正在组织深度讲解...</span>
              </div>
            </div>

            <div v-if="currentState.streamingReply" class="flex justify-start">
              <div
                class="max-w-[85%] rounded-2xl px-3.5 py-2.5 text-xs leading-relaxed bg-blue-50/60 border border-blue-200 text-slate-800 md-body"
                v-html="renderMd(currentState.streamingReply)"
              />
            </div>
          </div>

          <div class="flex items-center justify-between gap-2">
            <div class="flex flex-1 gap-2">
              <el-input
                v-model="currentState.followupInput"
                :disabled="currentState.explaining"
                placeholder="输入你的疑问，例如：为什么这里不能用双删而要延迟双删？"
                @keyup.enter="sendFollowup()"
              />
              <el-button
                v-if="currentState.explaining"
                type="danger"
                plain
                @click="stopFollowup"
              >
                停止
              </el-button>
              <el-button
                v-else
                type="primary"
                :icon="Promotion"
                :disabled="!currentState.followupInput.trim()"
                @click="sendFollowup()"
              >
                追问
              </el-button>
            </div>
            <el-button
              v-if="!currentState.explaining && currentState.followups.some((t) => t.role === 'user')"
              size="small"
              text
              type="primary"
              :icon="RefreshRight"
              @click="retryLastFollowup"
            >
              重试
            </el-button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
