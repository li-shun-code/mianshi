<template>
  <div class="my-4 rounded-xl border border-slate-200 bg-white shadow-2xs overflow-hidden">
    <!-- study_steps 分步交互拆解卡片 -->
    <template v-if="kind === 'study_steps'">
      <div class="flex items-center justify-between gap-2 px-4 py-2.5 bg-slate-50 border-b border-slate-200/80">
        <div class="flex items-center gap-2 min-w-0">
          <span class="inline-flex h-5 px-2 items-center justify-center rounded-full bg-[#336699] text-white text-[11px] font-semibold">分步拆解</span>
          <span class="text-sm font-semibold text-slate-800 truncate">{{ stepsData?.title || '核心流程交互拆解' }}</span>
        </div>
        <span v-if="stepsList.length" class="text-xs font-medium text-slate-600 shrink-0">
          第 {{ activeStep + 1 }} / {{ stepsList.length }} 步
        </span>
      </div>

      <div v-if="parseError || !stepsList.length" class="p-4 bg-amber-50/50 text-xs text-amber-800 space-y-2">
        <div>分步拆解卡片解析中：{{ parseError || '暂无步骤数据' }}</div>
        <pre class="p-3 rounded-lg bg-slate-900 text-slate-100 overflow-x-auto text-xs">{{ code }}</pre>
      </div>

      <div v-else class="p-4 space-y-4">
        <div class="flex flex-wrap gap-1.5">
          <button
            v-for="(step, idx) in stepsList"
            :key="idx"
            type="button"
            class="px-2.5 py-1 rounded-lg text-xs font-medium transition-colors border"
            :class="
              idx === activeStep
                ? 'bg-[#336699] text-white border-[#336699] shadow-2xs'
                : idx < activeStep
                  ? 'bg-slate-100 text-slate-800 border-slate-300 hover:bg-slate-200/70'
                  : 'bg-slate-50 text-slate-600 border-slate-200 hover:bg-slate-100'
            "
            @click="activeStep = idx"
          >
            {{ idx + 1 }}. {{ step.title }}
          </button>
        </div>

        <div v-if="currentStep" class="rounded-xl border border-slate-200/90 bg-slate-50/60 p-4 space-y-3">
          <div class="flex items-start justify-between gap-3">
            <h4 class="text-sm font-semibold text-slate-900 m-0">
              Step {{ activeStep + 1 }} · {{ currentStep.title }}
            </h4>
            <button
              type="button"
              class="shrink-0 px-2.5 py-1 rounded-md text-xs font-medium text-slate-700 bg-white border border-slate-200 hover:bg-slate-100 transition-colors"
              @click="emit('ask-node', `请结合源码或实际案例，深入展开讲解「${currentStep.title}」这一步的关键细节与易错点。`)"
            >追问这一步</button>
          </div>
          <p v-if="currentStep.summary || currentStep.detail" class="text-sm text-slate-700 leading-relaxed whitespace-pre-wrap m-0">
            {{ currentStep.summary || currentStep.detail }}
          </p>
          <pre
            v-if="currentStep.code"
            class="p-3 rounded-lg bg-slate-900 text-slate-100 overflow-x-auto text-xs leading-relaxed m-0"
          ><code>{{ currentStep.code }}</code></pre>
          <div v-if="currentStep.tip" class="rounded-lg bg-slate-100/80 border border-slate-200 px-3 py-2 text-xs text-slate-700">
            <span class="font-semibold text-slate-900">要点提示：</span>{{ currentStep.tip }}
          </div>
        </div>

        <div class="flex items-center justify-between pt-1">
          <button
            type="button"
            class="px-3 py-1.5 rounded-lg text-xs font-medium border border-slate-200 text-slate-600 hover:bg-slate-50 disabled:opacity-40"
            :disabled="activeStep <= 0"
            @click="activeStep = Math.max(0, activeStep - 1)"
          >上一步</button>
          <div class="flex items-center gap-1.5">
            <span
              v-for="(_, idx) in stepsList"
              :key="idx"
              class="h-1.5 rounded-full transition-all"
              :class="idx === activeStep ? 'w-5 bg-[#336699]' : 'w-1.5 bg-slate-300'"
            />
          </div>
          <button
            type="button"
            class="px-3 py-1.5 rounded-lg text-xs font-medium bg-[#336699] text-white hover:bg-[#2a547d] disabled:opacity-40"
            :disabled="activeStep >= stepsList.length - 1"
            @click="activeStep = Math.min(stepsList.length - 1, activeStep + 1)"
          >下一步</button>
        </div>
      </div>
    </template>

    <!-- study_quiz 随堂交互自测卡片 -->
    <template v-else>
      <div class="flex items-center justify-between gap-2 px-4 py-2.5 bg-slate-50 border-b border-slate-200/80">
        <div class="flex items-center gap-2 min-w-0">
          <span class="inline-flex h-5 px-2 items-center justify-center rounded-full bg-slate-700 text-white text-[11px] font-semibold">随堂自测</span>
          <span class="text-sm font-semibold text-slate-800 truncate">{{ quizData?.title || '知识点即时检验' }}</span>
        </div>
        <button
          v-if="selectedIndex !== null"
          type="button"
          class="text-xs font-medium text-slate-600 hover:text-slate-900 hover:underline shrink-0"
          @click="selectedIndex = null"
        >重新作答</button>
      </div>

      <div v-if="parseError || !quizData?.question || !quizOptions.length" class="p-4 bg-amber-50/50 text-xs text-amber-800 space-y-2">
        <div>自测卡片解析中：{{ parseError || '暂无题目数据' }}</div>
        <pre class="p-3 rounded-lg bg-slate-900 text-slate-100 overflow-x-auto text-xs">{{ code }}</pre>
      </div>

      <div v-else class="p-4 space-y-3.5">
        <div class="text-sm font-semibold text-slate-900 leading-relaxed">
          {{ quizData.question }}
        </div>

        <div class="space-y-2">
          <button
            v-for="(opt, idx) in quizOptions"
            :key="idx"
            type="button"
            class="w-full text-left px-3.5 py-2.5 rounded-xl border text-sm transition-all flex items-start gap-2.5"
            :class="optionClass(idx)"
            @click="selectOption(idx)"
          >
            <span class="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-xs font-semibold border mt-0.5" :class="badgeClass(idx)">
              {{ String.fromCharCode(65 + idx) }}
            </span>
            <span class="flex-1 leading-relaxed">{{ opt }}</span>
          </button>
        </div>

        <div
          v-if="selectedIndex !== null"
          class="rounded-xl p-3.5 border text-sm space-y-2"
          :class="isCorrect ? 'bg-emerald-50/80 border-emerald-200 text-emerald-950' : 'bg-rose-50/70 border-rose-200 text-rose-950'"
        >
          <div class="flex items-center justify-between gap-2">
            <span class="font-semibold text-xs">
              {{ isCorrect ? '回答正确！理解到位' : `回答有偏差 · 正确答案是选项 ${String.fromCharCode(65 + correctIndex)}` }}
            </span>
            <button
              type="button"
              class="px-2.5 py-1 rounded-md text-xs font-medium bg-white/90 text-slate-700 border border-slate-200 hover:bg-slate-100 transition-colors"
              @click="emit('ask-node', `请深入讲解这道题背后的底层原理：「${quizData.question}」`)"
            >让 AI 深入讲解</button>
          </div>
          <p v-if="quizData.explanation" class="text-xs leading-relaxed opacity-90 whitespace-pre-wrap m-0">
            {{ quizData.explanation }}
          </p>
        </div>
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue';

interface StudyStepItem {
  title: string;
  summary?: string;
  detail?: string;
  code?: string;
  tip?: string;
}

interface StudyStepsPayload {
  title?: string;
  steps?: StudyStepItem[];
}

interface StudyQuizPayload {
  title?: string;
  question?: string;
  options?: string[];
  answerIndex?: number;
  explanation?: string;
}

const props = defineProps<{
  kind: 'study_steps' | 'study_quiz';
  code: string;
}>();

const emit = defineEmits<{
  (e: 'ask-node', prompt: string): void;
}>();

const activeStep = ref(0);
const selectedIndex = ref<number | null>(null);
const parseError = ref('');

function safeParseJson<T>(raw: string): T | null {
  const trimmed = raw.trim();
  if (!trimmed) {
    parseError.value = '内容为空';
    return null;
  }
  try {
    const start = trimmed.indexOf('{');
    const end = trimmed.lastIndexOf('}');
    const slice = start >= 0 && end > start ? trimmed.slice(start, end + 1) : trimmed;
    const cleaned = slice.replace(/,\s*([}\]])/g, '$1');
    const parsed = JSON.parse(cleaned) as T;
    parseError.value = '';
    return parsed;
  } catch (err) {
    parseError.value = err instanceof Error ? err.message : String(err);
    return null;
  }
}

const stepsData = computed<StudyStepsPayload | null>(() => {
  if (props.kind !== 'study_steps') return null;
  return safeParseJson<StudyStepsPayload>(props.code);
});

const stepsList = computed<StudyStepItem[]>(() => {
  const list = stepsData.value?.steps;
  return Array.isArray(list) ? list.filter((s) => s && typeof s.title === 'string') : [];
});

const currentStep = computed(() => stepsList.value[activeStep.value] || null);

const quizData = computed<StudyQuizPayload | null>(() => {
  if (props.kind !== 'study_quiz') return null;
  return safeParseJson<StudyQuizPayload>(props.code);
});

const quizOptions = computed<string[]>(() => {
  const opts = quizData.value?.options;
  return Array.isArray(opts) ? opts.map((o) => String(o)) : [];
});

const correctIndex = computed(() => {
  const idx = Number(quizData.value?.answerIndex ?? 0);
  if (!Number.isFinite(idx) || idx < 0 || idx >= quizOptions.value.length) return 0;
  return idx;
});

const isCorrect = computed(() => selectedIndex.value === correctIndex.value);

function selectOption(idx: number) {
  selectedIndex.value = idx;
}

function optionClass(idx: number): string {
  if (selectedIndex.value === null) {
    return 'border-slate-200 bg-white text-slate-700 hover:border-slate-400 hover:bg-slate-50';
  }
  if (idx === correctIndex.value) {
    return 'border-emerald-400 bg-emerald-50/80 text-emerald-950 font-medium';
  }
  if (idx === selectedIndex.value && idx !== correctIndex.value) {
    return 'border-rose-400 bg-rose-50/80 text-rose-900';
  }
  return 'border-slate-200 bg-slate-50/60 text-slate-500';
}

function badgeClass(idx: number): string {
  if (selectedIndex.value === null) {
    return 'border-slate-300 text-slate-600 bg-slate-50';
  }
  if (idx === correctIndex.value) {
    return 'border-emerald-500 bg-emerald-600 text-white';
  }
  if (idx === selectedIndex.value) {
    return 'border-rose-500 bg-rose-600 text-white';
  }
  return 'border-slate-200 text-slate-400 bg-white';
}

watch(
  () => props.code,
  () => {
    if (activeStep.value >= stepsList.value.length) {
      activeStep.value = 0;
    }
    selectedIndex.value = null;
  },
);
</script>
