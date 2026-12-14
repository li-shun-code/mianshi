<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { tauriApi, type AiProviderView } from './api/tauri';
import HallView from './views/HallView.vue';
import InterviewView from './views/InterviewView.vue';
import InterviewersView from './views/InterviewersView.vue';
import KnowledgeView from './views/KnowledgeView.vue';
import ResumeView from './views/ResumeView.vue';
import HistoryView from './views/HistoryView.vue';
import AiSettingsView from './views/AiSettingsView.vue';

type TabKey = 'hall' | 'interview' | 'interviewers' | 'knowledge' | 'resume' | 'history' | 'ai-settings';

const activeTab = ref<TabKey>('hall');
const activeSessionId = ref<number | null>(null);
const activeProvider = ref<AiProviderView | null>(null);
const presetResumeText = ref<string>('');
const presetCandidateName = ref<string>('');

const navItems: Array<{ key: TabKey; label: string; icon: string }> = [
  { key: 'hall', label: '面试大厅', icon: '🎯' },
  { key: 'interviewers', label: '面试官管理', icon: '🧑‍💼' },
  { key: 'knowledge', label: '树形资料库', icon: '📚' },
  { key: 'resume', label: '简历工坊', icon: '📄' },
  { key: 'history', label: '复盘历史', icon: '📊' },
  { key: 'ai-settings', label: 'AI 引擎配置', icon: '⚡' },
];

async function refreshActiveProvider() {
  try {
    const list = await tauriApi.listAiProviders();
    activeProvider.value = list.find((p) => p.active) || list[0] || null;
  } catch {
    activeProvider.value = null;
  }
}

function providerTypeLabel(t?: string): string {
  const map: Record<string, string> = {
    openai_api: '加密 API',
    claude_code: 'Claude Code',
    codex: 'Codex CLI',
    pi: 'Pi Agent',
    custom_cli: '自定义 CLI',
  };
  return (t && map[t]) || '未配置';
}

function openSession(sessionId: number) {
  activeSessionId.value = sessionId;
  activeTab.value = 'interview';
}

function launchFromResume(payload: { candidateName: string; resumeText: string }) {
  presetCandidateName.value = payload.candidateName;
  presetResumeText.value = payload.resumeText;
  activeTab.value = 'hall';
}

onMounted(refreshActiveProvider);
</script>

<template>
  <div class="h-screen w-screen flex overflow-hidden bg-blue-mesh text-slate-900">
    <!-- 左侧纯白桌面导航栏 -->
    <aside class="w-60 shrink-0 bg-white border-r border-blue-100 flex flex-col justify-between shadow-sm">
      <div>
        <div class="px-5 py-5 border-b border-blue-50 flex items-center gap-3">
          <div class="w-10 h-10 rounded-xl bg-gradient-to-br from-blue-600 to-sky-500 text-white flex items-center justify-center font-bold text-lg shadow-md shadow-blue-500/25">
            智
          </div>
          <div>
            <div class="font-bold text-slate-900 text-[15px] tracking-tight">智面 AI 桌面版</div>
            <div class="text-[10px] text-blue-500 font-semibold tracking-wider">LOCAL DESKTOP APP</div>
          </div>
        </div>

        <nav class="p-3 space-y-1">
          <button
            v-for="item in navItems"
            :key="item.key"
            type="button"
            @click="activeTab = item.key"
            class="w-full flex items-center gap-3 px-3.5 py-2.5 rounded-xl text-sm font-medium transition cursor-pointer"
            :class="
              activeTab === item.key
                ? 'bg-blue-600 text-white shadow-sm shadow-blue-500/25'
                : 'text-slate-600 hover:bg-blue-50 hover:text-blue-700'
            "
          >
            <span class="text-base">{{ item.icon }}</span>
            <span>{{ item.label }}</span>
          </button>

          <button
            v-if="activeSessionId"
            type="button"
            @click="activeTab = 'interview'"
            class="w-full flex items-center gap-3 px-3.5 py-2.5 rounded-xl text-sm font-medium transition cursor-pointer mt-2 border"
            :class="
              activeTab === 'interview'
                ? 'bg-sky-500 text-white border-sky-500 shadow-sm'
                : 'bg-blue-50/70 text-blue-700 border-blue-200 hover:bg-blue-100'
            "
          >
            <span>🎙️</span>
            <span>当前面试间 #{{ activeSessionId }}</span>
          </button>
        </nav>
      </div>

      <!-- 底部当前 AI 引擎状态卡 -->
      <div class="p-3.5 border-t border-blue-50">
        <div
          @click="activeTab = 'ai-settings'"
          class="rounded-2xl p-3 border cursor-pointer transition"
          :class="
            activeProvider
              ? 'bg-blue-50/70 border-blue-200 hover:bg-blue-50'
              : 'bg-amber-50 border-amber-200 hover:bg-amber-100/70'
          "
        >
          <div class="flex items-center justify-between text-[11px] font-semibold">
            <span class="flex items-center gap-1.5" :class="activeProvider ? 'text-blue-700' : 'text-amber-700'">
              <span
                class="w-2 h-2 rounded-full"
                :class="activeProvider ? 'bg-emerald-500 animate-pulse' : 'bg-amber-500'"
              />
              {{ activeProvider ? providerTypeLabel(activeProvider.providerType) : '未配置 AI 引擎' }}
            </span>
            <span class="text-[10px] text-slate-400">切换 →</span>
          </div>
          <div class="text-xs font-bold text-slate-900 truncate mt-1">
            {{ activeProvider ? activeProvider.name : '点击接入模型 / 本地 CLI' }}
          </div>
          <div v-if="activeProvider?.modelName" class="text-[11px] font-mono text-slate-500 truncate mt-0.5">
            {{ activeProvider.modelName }}
          </div>
        </div>
      </div>
    </aside>

    <!-- 主内容区 -->
    <main class="flex-1 min-w-0 h-full overflow-y-auto">
      <HallView
        v-if="activeTab === 'hall'"
        :active-provider="activeProvider"
        :preset-candidate-name="presetCandidateName"
        :preset-resume-text="presetResumeText"
        @open-session="openSession"
        @go-tab="(t) => (activeTab = t)"
      />
      <InterviewView
        v-else-if="activeTab === 'interview' && activeSessionId"
        :session-id="activeSessionId"
        @finished="activeTab = 'history'"
      />
      <InterviewersView v-else-if="activeTab === 'interviewers'" />
      <KnowledgeView v-else-if="activeTab === 'knowledge'" />
      <ResumeView v-else-if="activeTab === 'resume'" @launch-interview="launchFromResume" />
      <HistoryView v-else-if="activeTab === 'history'" @resume-session="openSession" />
      <AiSettingsView v-else-if="activeTab === 'ai-settings'" @updated="refreshActiveProvider" />
    </main>
  </div>
</template>
