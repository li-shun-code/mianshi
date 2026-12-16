<template>
  <div class="my-3 rounded-xl border border-slate-200 bg-white shadow-sm overflow-hidden">
    <!-- Clarification Q&A Card (Plan Mode) -->
    <template v-if="questionsBlock">
      <div class="flex items-center justify-between gap-2 px-3.5 py-2.5 bg-slate-50 border-b border-slate-200/80">
        <div class="flex items-center gap-2 min-w-0">
          <span class="inline-flex h-5 px-1.5 items-center justify-center rounded bg-[#336699]/10 text-[#336699] text-[11px] font-semibold">澄清</span>
          <span class="text-xs font-semibold text-slate-800 truncate">{{ questionsBlock.title }}</span>
        </div>
        <span class="text-[11px] text-slate-500">共 {{ questionsBlock.questions.length }} 题</span>
      </div>

      <div class="p-3.5 space-y-3">
        <div
          v-for="(q, idx) in questionsBlock.questions"
          :key="q.id"
          class="rounded-lg border border-slate-200/80 bg-[#F7F8FA] p-3 space-y-2"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="text-xs font-semibold text-slate-800">
              {{ idx + 1 }}. {{ q.title }}
            </div>
            <span class="text-[11px] text-slate-400 shrink-0">{{ q.multiSelect ? '多选' : '单选' }}</span>
          </div>
          <div class="flex flex-wrap gap-1.5">
            <button
              v-for="opt in q.options"
              :key="opt.value"
              type="button"
              class="px-2.5 py-1.5 rounded-lg border text-xs transition-colors flex items-center gap-1.5"
              :class="isOptionSelected(q.id, opt.value)
                ? 'border-[#336699] bg-[#336699] text-white font-medium'
                : 'border-slate-200 bg-white text-slate-700 hover:border-slate-300 hover:bg-slate-50'"
              :disabled="disabled"
              @click="toggleQuestionOption(q, opt.value)"
            >
              <span>{{ opt.label }}</span>
              <span
                v-if="opt.recommended"
                class="text-[10px] px-1 py-0.2 rounded"
                :class="isOptionSelected(q.id, opt.value)
                  ? 'bg-white/20 text-white'
                  : 'bg-[#336699]/10 text-[#336699]'"
              >推荐</span>
            </button>
          </div>
        </div>

        <div class="flex items-center gap-2 pt-1">
          <input
            v-model="clarifyNote"
            :disabled="disabled"
            type="text"
            placeholder="补充说明（可选）…"
            class="flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800 placeholder:text-slate-400 focus:outline-none focus:border-[#336699]"
          />
          <button
            type="button"
            :disabled="disabled"
            class="px-3 py-1.5 rounded-lg bg-[#336699] text-white text-xs font-medium hover:bg-[#28527A] disabled:opacity-50 transition-colors shrink-0"
            @click="submitClarification"
          >
            提交澄清并生成计划
          </button>
        </div>
      </div>
    </template>

    <!-- Structured Editable Execution Plan Card -->
    <template v-else-if="localPlan">
      <div class="flex items-center justify-between gap-2 px-3.5 py-2.5 bg-slate-50 border-b border-slate-200/80">
        <div class="flex items-center gap-2 min-w-0">
          <span
            class="inline-flex h-5 px-1.5 items-center justify-center rounded text-[11px] font-semibold"
            :class="localPlan.status === 'completed'
              ? 'bg-emerald-50 text-emerald-700 border border-emerald-200'
              : localPlan.status === 'approved'
                ? 'bg-[#336699]/10 text-[#336699]'
                : 'bg-slate-200/80 text-slate-700'"
          >
            {{ localPlan.status === 'completed' ? '已完成' : localPlan.status === 'approved' ? '执行中' : '待批准计划' }}
          </span>
          <span class="text-xs font-semibold text-slate-800 truncate">{{ localPlan.title }}</span>
        </div>
        <div class="flex items-center gap-2 shrink-0 text-[11px] text-slate-500">
          <span>{{ completedCount }} / {{ enabledCount }} 步</span>
          <span v-if="localPlan.status !== 'draft'" class="font-semibold text-[#336699]">{{ progressPercent }}%</span>
        </div>
      </div>

      <div v-if="localPlan.status !== 'draft'" class="h-1 w-full bg-slate-100">
        <div
          class="h-full bg-[#336699] transition-all duration-300"
          :style="{ width: progressPercent + '%' }"
        />
      </div>

      <div class="p-3.5 space-y-2.5">
        <p v-if="localPlan.summary" class="text-xs text-slate-600 leading-relaxed">
          {{ localPlan.summary }}
        </p>

        <div class="space-y-1.5">
          <div
            v-for="(step, idx) in localPlan.steps"
            :key="step.id"
            class="rounded-lg border px-2.5 py-2 transition-colors"
            :class="step.status === 'in_progress'
              ? 'border-[#336699]/50 bg-[#336699]/5'
              : step.status === 'done'
                ? 'border-emerald-200/80 bg-emerald-50/40'
                : 'border-slate-200/80 bg-[#F7F8FA]'"
          >
            <div class="flex items-start gap-2">
              <input
                v-if="localPlan.status === 'draft'"
                v-model="step.enabled"
                type="checkbox"
                class="mt-0.5 h-3.5 w-3.5 rounded border-slate-300 accent-[#336699]"
                @change="emitPlanChange"
              />
              <span
                v-else
                class="mt-0.5 inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[10px] font-semibold"
                :class="statusBadgeClass(step.status)"
              >
                {{ statusBadgeIcon(step.status) }}
              </span>

              <div class="flex-1 min-w-0 space-y-1">
                <div class="flex items-center gap-1.5">
                  <span class="text-[11px] font-mono text-slate-400">#{{ idx + 1 }}</span>
                  <input
                    v-if="localPlan.status === 'draft'"
                    v-model="step.title"
                    type="text"
                    class="flex-1 bg-transparent text-xs font-medium text-slate-800 border-b border-transparent focus:border-[#336699] focus:outline-none"
                    @change="emitPlanChange"
                  />
                  <span
                    v-else
                    class="text-xs font-medium"
                    :class="step.status === 'done' ? 'text-slate-500 line-through' : 'text-slate-800'"
                  >{{ step.title }}</span>
                </div>
                <div v-if="step.detail" class="text-[11px] text-slate-500 leading-relaxed">
                  {{ step.detail }}
                </div>
                <div v-if="step.note" class="text-[11px] text-[#336699]">
                  进展：{{ step.note }}
                </div>
                <div v-if="step.files?.length" class="flex flex-wrap gap-1 pt-0.5">
                  <span
                    v-for="f in step.files"
                    :key="f"
                    class="px-1.5 py-0.5 rounded bg-white border border-slate-200 text-[10px] font-mono text-slate-600"
                  >{{ f }}</span>
                </div>
              </div>

              <button
                v-if="localPlan.status === 'draft' && localPlan.steps.length > 1"
                type="button"
                class="text-[11px] text-slate-400 hover:text-rose-600 px-1"
                title="删除此步骤"
                @click="removeStep(idx)"
              >删除</button>
            </div>
          </div>
        </div>

        <!-- Add step row in draft state -->
        <div v-if="localPlan.status === 'draft'" class="flex items-center gap-2 pt-1">
          <input
            v-model="newStepTitle"
            type="text"
            placeholder="新增步骤标题…"
            class="flex-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800 placeholder:text-slate-400 focus:outline-none focus:border-[#336699]"
            @keydown.enter.prevent="addStep"
          />
          <button
            type="button"
            class="px-2.5 py-1.5 rounded-lg border border-slate-200 bg-white text-xs text-slate-700 hover:bg-slate-50 transition-colors"
            @click="addStep"
          >+ 新增步骤</button>
        </div>

        <!-- Action footer -->
        <div class="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-slate-200/70">
          <template v-if="localPlan.status === 'draft'">
            <span class="text-[11px] text-slate-500">已勾选 {{ enabledCount }} 个执行步骤，批准后自动切换权限并开跑</span>
            <div class="flex items-center gap-2">
              <button
                type="button"
                :disabled="disabled || enabledCount === 0"
                class="px-3 py-1.5 rounded-lg border border-slate-300 bg-white text-slate-700 text-xs font-medium hover:bg-slate-50 disabled:opacity-50 transition-colors"
                @click="approvePlan('ask')"
              >
                批准并逐步询问
              </button>
              <button
                type="button"
                :disabled="disabled || enabledCount === 0"
                class="px-3 py-1.5 rounded-lg bg-[#336699] text-white text-xs font-medium hover:bg-[#28527A] disabled:opacity-50 transition-colors"
                @click="approvePlan('accept_edits')"
              >
                批准并自动改文件
              </button>
            </div>
          </template>
          <template v-else>
            <span class="text-[11px] text-slate-500">
              执行权限：{{ localPlan.approvedPermission === 'ask' ? '逐步询问 (ask)' : '自动改文件 (accept_edits)' }}
            </span>
            <button
              v-if="hasRemainingSteps"
              type="button"
              :disabled="disabled"
              class="px-3 py-1.5 rounded-lg bg-[#336699] text-white text-xs font-medium hover:bg-[#28527A] disabled:opacity-50 transition-colors"
              @click="$emit('resume-plan', localPlan)"
            >
              继续未完成步骤
            </button>
          </template>
        </div>
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue';
import type {
  PlanQuestionItem,
  PlanQuestionsBlock,
  PlanStepStatus,
  SessionPlanState,
} from '../utils/planModeStore';

const props = defineProps<{
  questionsBlock?: PlanQuestionsBlock | null;
  plan?: SessionPlanState | null;
  disabled?: boolean;
}>();

const emit = defineEmits<{
  (e: 'submit-clarification', payload: { answers: Record<string, string[]>; note: string }): void;
  (e: 'update-plan', plan: SessionPlanState): void;
  (e: 'approve-plan', payload: { plan: SessionPlanState; permission: 'accept_edits' | 'ask' }): void;
  (e: 'resume-plan', plan: SessionPlanState): void;
}>();

const selectedAnswers = reactive<Record<string, string[]>>({});
const clarifyNote = ref('');
const newStepTitle = ref('');
const localPlan = ref<SessionPlanState | null>(null);

watch(
  () => props.questionsBlock,
  (block) => {
    if (!block) return;
    for (const q of block.questions) {
      if (!selectedAnswers[q.id]?.length) {
        const rec = q.options.find((o) => o.recommended) || q.options[0];
        if (rec) selectedAnswers[q.id] = [rec.value];
      }
    }
  },
  { immediate: true },
);

watch(
  () => props.plan,
  (nextPlan) => {
    if (!nextPlan) {
      localPlan.value = null;
      return;
    }
    localPlan.value = {
      ...nextPlan,
      steps: nextPlan.steps.map((s) => ({ ...s, files: s.files ? [...s.files] : undefined })),
    };
  },
  { immediate: true, deep: true },
);

function isOptionSelected(questionId: string, value: string): boolean {
  return Boolean(selectedAnswers[questionId]?.includes(value));
}

function toggleQuestionOption(q: PlanQuestionItem, value: string) {
  const cur = selectedAnswers[q.id] || [];
  if (q.multiSelect) {
    if (cur.includes(value)) {
      selectedAnswers[q.id] = cur.filter((v) => v !== value);
    } else {
      selectedAnswers[q.id] = [...cur, value];
    }
  } else {
    selectedAnswers[q.id] = [value];
  }
}

function submitClarification() {
  const answersCopy: Record<string, string[]> = {};
  for (const [k, v] of Object.entries(selectedAnswers)) {
    answersCopy[k] = [...v];
  }
  emit('submit-clarification', { answers: answersCopy, note: clarifyNote.value.trim() });
}

const enabledCount = computed(() =>
  (localPlan.value?.steps || []).filter((s) => s.enabled).length,
);

const completedCount = computed(() =>
  (localPlan.value?.steps || []).filter(
    (s) => s.enabled && (s.status === 'done' || s.status === 'skipped'),
  ).length,
);

const progressPercent = computed(() => {
  if (!enabledCount.value) return 0;
  return Math.round((completedCount.value / enabledCount.value) * 100);
});

const hasRemainingSteps = computed(() =>
  (localPlan.value?.steps || []).some(
    (s) => s.enabled && s.status !== 'done' && s.status !== 'skipped',
  ),
);

function statusBadgeClass(status: PlanStepStatus): string {
  if (status === 'done') return 'bg-emerald-600 text-white';
  if (status === 'in_progress') return 'bg-[#336699] text-white';
  if (status === 'skipped') return 'bg-slate-300 text-slate-700';
  return 'bg-slate-200 text-slate-500';
}

function statusBadgeIcon(status: PlanStepStatus): string {
  if (status === 'done') return '✓';
  if (status === 'in_progress') return '…';
  if (status === 'skipped') return '–';
  return '·';
}

function emitPlanChange() {
  if (!localPlan.value) return;
  emit('update-plan', {
    ...localPlan.value,
    steps: localPlan.value.steps.map((s) => ({ ...s })),
    updatedAt: new Date().toISOString(),
  });
}

function addStep() {
  const title = newStepTitle.value.trim();
  if (!title || !localPlan.value) return;
  localPlan.value.steps.push({
    id: `step_${Date.now().toString(36)}`,
    title,
    status: 'pending',
    enabled: true,
  });
  newStepTitle.value = '';
  emitPlanChange();
}

function removeStep(idx: number) {
  if (!localPlan.value || localPlan.value.steps.length <= 1) return;
  localPlan.value.steps.splice(idx, 1);
  emitPlanChange();
}

function approvePlan(permission: 'accept_edits' | 'ask') {
  if (!localPlan.value) return;
  const approved: SessionPlanState = {
    ...localPlan.value,
    status: 'approved',
    approvedPermission: permission,
    steps: localPlan.value.steps.map((s) => ({ ...s })),
    updatedAt: new Date().toISOString(),
  };
  localPlan.value = approved;
  emit('approve-plan', { plan: approved, permission });
}
</script>
