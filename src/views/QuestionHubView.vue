<script setup lang="ts">
import { ref, watch } from 'vue';
import { EditPen, MagicStick, Reading } from '@element-plus/icons-vue';
import { useStealthStore } from '../utils/stealthStore';
import PracticeView from './PracticeView.vue';
import QuizView from './QuizView.vue';
import LibraryView from './LibraryView.vue';

export type QuestionSubTab = 'practice' | 'quiz' | 'library';

const props = defineProps<{
  subTab: QuestionSubTab;
  focused: boolean;
  incoming?: { question: string; answer: string };
}>();

const emit = defineEmits<{
  (e: 'update:subTab', tab: QuestionSubTab): void;
  (e: 'update:focused', value: boolean): void;
  (e: 'practice', focus: string): void;
  (e: 'collect', question: string, answer: string): void;
  (e: 'open-history'): void;
}>();

const { t } = useStealthStore();
const currentSubTab = ref<QuestionSubTab>(props.subTab);

watch(
  () => props.subTab,
  (val) => {
    currentSubTab.value = val;
  },
);

function switchSubTab(tab: QuestionSubTab) {
  currentSubTab.value = tab;
  emit('update:subTab', tab);
}

function handleLibraryGo(tab: 'practice' | 'quiz' | 'history') {
  if (tab === 'history') {
    emit('open-history');
    return;
  }
  switchSubTab(tab);
}
</script>

<template>
  <div class="h-full flex flex-col min-h-0">
    <!-- 顶部聚合分段导航（专注背题时自动隐藏） -->
    <div v-show="!focused || currentSubTab !== 'practice'" class="px-6 pt-5 pb-1 shrink-0">
      <div class="max-w-7xl mx-auto flex flex-wrap items-center justify-between gap-3">
        <div class="inline-flex items-center gap-1 p-1 rounded-2xl bg-white border border-slate-200/80 shadow-2xs">
          <button
            type="button"
            class="px-4 py-2 rounded-xl text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1.5"
            :class="currentSubTab === 'practice' ? 'bg-blue-600 text-white shadow-xs' : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900'"
            @click="switchSubTab('practice')"
          >
            <el-icon :size="14"><EditPen /></el-icon>
            {{ t('记忆背题', '知识闪卡') }}
          </button>
          <button
            type="button"
            class="px-4 py-2 rounded-xl text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1.5"
            :class="currentSubTab === 'quiz' ? 'bg-blue-600 text-white shadow-xs' : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900'"
            @click="switchSubTab('quiz')"
          >
            <el-icon :size="14"><MagicStick /></el-icon>
            {{ t('AI 专项刷题', 'AI 专项演练') }}
          </button>
          <button
            type="button"
            class="px-4 py-2 rounded-xl text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1.5"
            :class="currentSubTab === 'library' ? 'bg-blue-600 text-white shadow-xs' : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900'"
            @click="switchSubTab('library')"
          >
            <el-icon :size="14"><Reading /></el-icon>
            {{ t('题库与薄弱项', '知识点汇总') }}
          </button>
        </div>
      </div>
    </div>

    <div class="flex-1 min-h-0 overflow-y-auto">
      <KeepAlive>
        <PracticeView
          v-if="currentSubTab === 'practice'"
          :focused="focused"
          :incoming="incoming"
          @update:focused="(v) => emit('update:focused', v)"
          @practice="(q) => emit('practice', q)"
        />
        <QuizView
          v-else-if="currentSubTab === 'quiz'"
          @collect="(q, a) => emit('collect', q, a)"
        />
        <LibraryView
          v-else
          :analysis="false"
          @go="handleLibraryGo"
          @add="emit('collect', '', '')"
        />
      </KeepAlive>
    </div>
  </div>
</template>
