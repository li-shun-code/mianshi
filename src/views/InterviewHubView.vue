<script setup lang="ts">
import { ref, watch } from 'vue';
import { DataAnalysis, Microphone, User } from '@element-plus/icons-vue';
import type { AiProviderView } from '../api/tauri';
import { useStealthStore } from '../utils/stealthStore';
import HallView from './HallView.vue';
import HistoryView from './HistoryView.vue';
import InterviewersView from './InterviewersView.vue';

export type InterviewSubTab = 'hall' | 'history' | 'interviewers';

const props = defineProps<{
  subTab: InterviewSubTab;
  focus: string;
  activeProvider: AiProviderView | null;
  presetCandidateName: string;
  presetResumeText: string;
  finishedId: number | null;
}>();

const emit = defineEmits<{
  (e: 'update:subTab', tab: InterviewSubTab): void;
  (e: 'update:focus', value: string): void;
  (e: 'open-session', id: number): void;
  (e: 'go-tab', tab: 'resume' | 'knowledge' | 'ai-settings' | 'projects'): void;
  (e: 'opened'): void;
  (e: 'collect', question: string, answer: string): void;
}>();

const { t } = useStealthStore();
const currentSubTab = ref<InterviewSubTab>(props.subTab);

watch(
  () => props.subTab,
  (val) => {
    currentSubTab.value = val;
  },
);

function switchSubTab(tab: InterviewSubTab) {
  currentSubTab.value = tab;
  emit('update:subTab', tab);
}

function handleHallGoTab(tab: 'interviewers' | 'knowledge' | 'resume' | 'quiz' | 'ai-settings') {
  if (tab === 'interviewers') {
    switchSubTab('interviewers');
    return;
  }
  if (tab === 'resume' || tab === 'knowledge' || tab === 'ai-settings') {
    emit('go-tab', tab);
  }
}
</script>

<template>
  <div class="h-full flex flex-col min-h-0">
    <!-- 顶部聚合分段导航 -->
    <div class="px-6 pt-5 pb-1 shrink-0">
      <div class="max-w-7xl mx-auto flex flex-wrap items-center justify-between gap-3">
        <div class="inline-flex items-center gap-1 p-1 rounded-2xl bg-white border border-slate-200/80 shadow-2xs">
          <button
            type="button"
            class="px-4 py-2 rounded-xl text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1.5"
            :class="currentSubTab === 'hall' ? 'bg-blue-600 text-white shadow-xs' : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900'"
            @click="switchSubTab('hall')"
          >
            <el-icon :size="14"><Microphone /></el-icon>
            {{ t('开始模拟', '开始复盘') }}
          </button>
          <button
            type="button"
            class="px-4 py-2 rounded-xl text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1.5"
            :class="currentSubTab === 'history' ? 'bg-blue-600 text-white shadow-xs' : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900'"
            @click="switchSubTab('history')"
          >
            <el-icon :size="14"><DataAnalysis /></el-icon>
            复盘历史
          </button>
          <button
            type="button"
            class="px-4 py-2 rounded-xl text-xs font-semibold transition cursor-pointer inline-flex items-center gap-1.5"
            :class="currentSubTab === 'interviewers' ? 'bg-blue-600 text-white shadow-xs' : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900'"
            @click="switchSubTab('interviewers')"
          >
            <el-icon :size="14"><User /></el-icon>
            {{ t('面试官配置', '评审角色配置') }}
          </button>
        </div>
      </div>
    </div>

    <div class="flex-1 min-h-0 overflow-y-auto">
      <KeepAlive>
        <HallView
          v-if="currentSubTab === 'hall'"
          :active-provider="activeProvider"
          :focus="focus"
          :preset-candidate-name="presetCandidateName"
          :preset-resume-text="presetResumeText"
          @update:focus="(v) => emit('update:focus', v)"
          @open-session="(id) => emit('open-session', id)"
          @go-tab="handleHallGoTab"
        />
        <HistoryView
          v-else-if="currentSubTab === 'history'"
          :finished-id="finishedId"
          @opened="emit('opened')"
          @collect="(q, a) => emit('collect', q, a)"
          @resume-session="(id) => emit('open-session', id)"
        />
        <InterviewersView v-else />
      </KeepAlive>
    </div>
  </div>
</template>
