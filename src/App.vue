<script setup lang="ts">
import { markRaw, onBeforeUnmount, onMounted, ref, type Component } from 'vue';
import { ElMessage } from 'element-plus';
import {
  ArrowDown,
  House, Reading, Suitcase, TrendCharts,
  Cpu,
  DataAnalysis,
  Document,
  EditPen,
  Expand,
  Fold,
  FolderOpened,
  Microphone,
  Notebook,
  Refresh,
  User,
} from '@element-plus/icons-vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  tauriApi,
  type UpdateCheckResult,
  type UpdateDownloadProgress,
} from './api/tauri';
import { useAiProviderStore } from './utils/aiProviderStore';
import JobsView from './views/JobsView.vue';
import LibraryView from './views/LibraryView.vue';
import TodayView from './views/TodayView.vue';
import { now } from './utils/training';
import PracticeView from './views/PracticeView.vue';
import HallView from './views/HallView.vue';
import InterviewView from './views/InterviewView.vue';
import InterviewersView from './views/InterviewersView.vue';
import KnowledgeView from './views/KnowledgeView.vue';
import ProjectsView from './views/ProjectsView.vue';
import ResumeView from './views/ResumeView.vue';
import QuizView from './views/QuizView.vue';
import HistoryView from './views/HistoryView.vue';
import AiSettingsView from './views/AiSettingsView.vue';

type TabKey = 'jobs' | 'library' | 'growth' | 'today' | 'practice' | 'projects' | 'hall' | 'interview' | 'interviewers' | 'knowledge' | 'resume' | 'quiz' | 'history' | 'ai-settings';

const SIDEBAR_COLLAPSED_KEY = 'mianshi.sidebar.collapsed';

function readInitialSidebarCollapsed(): boolean {
  try {
    return typeof localStorage !== 'undefined' && localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === '1';
  } catch {
    return false;
  }
}

const sidebarCollapsed = ref(readInitialSidebarCollapsed());
const configGroupOpen = ref(false);

function toggleSidebar() {
  sidebarCollapsed.value = !sidebarCollapsed.value;
  try {
    localStorage.setItem(SIDEBAR_COLLAPSED_KEY, sidebarCollapsed.value ? '1' : '0');
  } catch {
    // ignore storage quota errors
  }
}

const focused = ref(false);
const activeTab = ref<TabKey>('today');
const activeSessionId = ref<number | null>(null);
const { activeProvider, refreshProviders } = useAiProviderStore();
const incomingCard = ref<{ question: string; answer: string }>();
function collectCard(question: string, answer: string) {
  incomingCard.value = { question, answer };
  activeTab.value = 'practice';
}

const focusQuestion = ref('');
const presetResumeText = ref<string>('');
const presetCandidateName = ref<string>('');

const appVersion = ref('1.1.0');
const checkingUpdate = ref(false);
const downloadingUpdate = ref(false);
const updateDialogVisible = ref(false);
const updateInfo = ref<UpdateCheckResult | null>(null);
const downloadProgress = ref<UpdateDownloadProgress>({ downloaded: 0, total: 0, percent: 0 });
let unlistenProgress: UnlistenFn | null = null;

const primaryNavItems: Array<{ key: TabKey; label: string; icon: Component }> = [
  { key: 'today', label: '今日备战', icon: markRaw(House) },
  { key: 'projects', label: '项目管理', icon: markRaw(Notebook) },
  { key: 'resume', label: '简历中心', icon: markRaw(Document) },
  { key: 'hall', label: '模拟面试', icon: markRaw(Microphone) },
  { key: 'library', label: '面试题库', icon: markRaw(Reading) },
  { key: 'practice', label: '背题训练', icon: markRaw(EditPen) },
  { key: 'jobs', label: '求职管理', icon: markRaw(Suitcase) },
  { key: 'growth', label: '成长分析', icon: markRaw(TrendCharts) },
  { key: 'history', label: '复盘历史', icon: markRaw(DataAnalysis) },
];

const configNavItems: Array<{ key: TabKey; label: string; icon: Component }> = [
  { key: 'interviewers', label: '面试官管理', icon: markRaw(User) },
  { key: 'knowledge', label: '本地资料库', icon: markRaw(FolderOpened) },
  { key: 'ai-settings', label: 'AI 引擎配置', icon: markRaw(Cpu) },
];

async function refreshActiveProvider() {
  try {
    await refreshProviders();
  } catch {
    // ignore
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

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return '未知大小';
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

async function checkForUpdates(silent = false) {
  if (checkingUpdate.value) return;
  checkingUpdate.value = true;
  try {
    const res = await tauriApi.checkGithubUpdate();
    updateInfo.value = res;
    if (res.hasUpdate) {
      updateDialogVisible.value = true;
    } else if (!silent) {
      ElMessage.success(`当前已是最新版本 v${res.currentVersion}`);
    }
  } catch (err) {
    if (!silent) {
      ElMessage.warning(String(err));
    }
  } finally {
    checkingUpdate.value = false;
  }
}

async function startDownloadUpdate() {
  if (!updateInfo.value || downloadingUpdate.value) return;
  if (!updateInfo.value.downloadUrl) {
    await openReleasePage();
    return;
  }
  downloadingUpdate.value = true;
  downloadProgress.value = { downloaded: 0, total: updateInfo.value.assetSize || 0, percent: 0 };
  try {
    const savedPath = await tauriApi.downloadAndInstallUpdate(
      updateInfo.value.downloadUrl,
      updateInfo.value.assetName || `ZhimianAI-${updateInfo.value.latestVersion}`,
    );
    ElMessage.success(`安装包已下载并启动安装：${savedPath}`);
    updateDialogVisible.value = false;
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    downloadingUpdate.value = false;
  }
}

async function openReleasePage() {
  const url = updateInfo.value?.releaseUrl;
  if (!url) return;
  try {
    await tauriApi.openExternalUrl(url);
  } catch (err) {
    ElMessage.error(String(err));
  }
}

const finishedSessionId = ref<number | null>(null);
function practiceFocus(text: string) {
  focusQuestion.value = text;
  activeTab.value = 'hall';
}

function showReport() {
  finishedSessionId.value = activeSessionId.value;
  activeSessionId.value = null;
  activeTab.value = 'history';
}

function openSession(sessionId: number) {
  activeSessionId.value = sessionId;
  activeTab.value = 'interview';
}

function launchFromResume(payload: { candidateName: string; resumeText: string }) {
  focusQuestion.value = '';
  presetCandidateName.value = payload.candidateName;
  presetResumeText.value = payload.resumeText;
  activeTab.value = 'hall';
}

let clockTimer: number;
onMounted(async () => {
  clockTimer = window.setInterval(() => now.value = Date.now(), 30000);
  await refreshActiveProvider();
  try {
    appVersion.value = await tauriApi.getAppVersion();
    unlistenProgress = await tauriApi.onUpdateDownloadProgress((p) => {
      downloadProgress.value = p;
    });
  } catch {
    // 非 Tauri 环境忽略
  }
  window.setTimeout(() => {
    void checkForUpdates(true);
  }, 2500);
});

onBeforeUnmount(() => {
  clearInterval(clockTimer);
  if (unlistenProgress) {
    unlistenProgress();
    unlistenProgress = null;
  }
});
</script>

<template>
  <div class="h-screen w-screen flex overflow-hidden bg-blue-mesh text-slate-900 select-none">
    <!-- 左侧纯白极简桌面导航栏（支持一键收缩） -->
    <aside
      v-show="!focused || activeTab !== 'practice'"
      class="shrink-0 bg-white/95 backdrop-blur border-r border-slate-200/80 flex flex-col h-full transition-[width] duration-200"
      :class="sidebarCollapsed ? 'w-[68px]' : 'w-52 xl:w-56'"
    >
      <!-- Brand + 收缩按钮 -->
      <div
        class="py-3.5 border-b border-slate-100 flex items-center shrink-0"
        :class="sidebarCollapsed ? 'px-2 flex-col gap-2' : 'px-3.5 justify-between gap-2'"
      >
        <div class="flex items-center gap-2.5 min-w-0">
          <div class="w-8 h-8 rounded-xl bg-gradient-to-br from-blue-600 to-sky-500 text-white flex items-center justify-center font-bold text-sm shadow-sm shadow-blue-600/25 shrink-0">
            智
          </div>
          <div v-if="!sidebarCollapsed" class="min-w-0">
            <div class="font-bold text-slate-900 text-[14px] leading-tight tracking-tight truncate">智面 AI</div>
            <div class="text-[11px] text-slate-500 mt-0.5 truncate">个人面试与项目教练</div>
          </div>
        </div>

        <el-tooltip :content="sidebarCollapsed ? '展开菜单栏' : '收起菜单栏'" placement="right">
          <button
            type="button"
            class="w-7 h-7 rounded-lg flex items-center justify-center text-slate-400 hover:text-blue-600 hover:bg-blue-50 transition cursor-pointer shrink-0"
            @click="toggleSidebar"
          >
            <el-icon :size="15">
              <Expand v-if="sidebarCollapsed" />
              <Fold v-else />
            </el-icon>
          </button>
        </el-tooltip>
      </div>

      <!-- Navigation -->
      <nav class="flex-1 min-h-0 overflow-y-auto p-2 space-y-3">
        <div class="space-y-0.5">
          <div
            v-if="!sidebarCollapsed"
            class="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider text-slate-400"
          >
            备战工作台
          </div>
          <el-tooltip
            v-for="item in primaryNavItems"
            :key="item.key"
            :content="item.label"
            placement="right"
            :disabled="!sidebarCollapsed"
          >
            <button
              type="button"
              @click="activeTab = item.key"
              class="relative w-full flex items-center rounded-xl text-[13.5px] transition-all cursor-pointer"
              :class="[
                sidebarCollapsed ? 'justify-center px-0 py-2.5' : 'gap-2.5 px-3 py-2.5',
                activeTab === item.key
                  ? 'bg-blue-50 text-blue-700 font-semibold shadow-2xs'
                  : 'text-slate-600 font-medium hover:bg-slate-50 hover:text-slate-900',
              ]"
            >
              <span
                v-if="activeTab === item.key"
                class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-blue-600"
              />
              <el-icon :size="16" :class="activeTab === item.key ? 'text-blue-600' : 'text-slate-400'">
                <component :is="item.icon" />
              </el-icon>
              <span v-if="!sidebarCollapsed" class="truncate">{{ item.label }}</span>
            </button>
          </el-tooltip>

          <el-tooltip
            v-if="activeSessionId"
            :content="`面试间 #${activeSessionId}`"
            placement="right"
            :disabled="!sidebarCollapsed"
          >
            <button
              type="button"
              @click="activeTab = 'interview'"
              class="relative w-full flex items-center rounded-xl text-[13.5px] transition-colors cursor-pointer mt-1.5 border"
              :class="[
                sidebarCollapsed ? 'justify-center px-0 py-2.5' : 'justify-between gap-2 px-3 py-2.5',
                activeTab === 'interview'
                  ? 'bg-blue-50 text-blue-700 border-blue-200 font-semibold'
                  : 'bg-emerald-50/60 text-slate-700 border-emerald-200/80 hover:border-blue-200 hover:text-blue-700',
              ]"
            >
              <span class="flex items-center gap-2.5 min-w-0">
                <el-icon :size="16" class="text-blue-600 shrink-0"><Microphone /></el-icon>
                <span v-if="!sidebarCollapsed" class="truncate">面试间 #{{ activeSessionId }}</span>
              </span>
              <span
                class="w-2 h-2 rounded-full bg-emerald-500 animate-pulse shrink-0"
                :class="sidebarCollapsed ? 'absolute top-1.5 right-1.5' : ''"
              />
            </button>
          </el-tooltip>
        </div>

        <div class="space-y-0.5 pt-2 border-t border-slate-100">
          <button
            v-if="!sidebarCollapsed"
            type="button"
            class="w-full flex items-center justify-between px-3 py-1.5 text-[11px] font-semibold uppercase tracking-wider text-slate-400 hover:text-slate-600 transition cursor-pointer"
            @click="configGroupOpen = !configGroupOpen"
          >
            <span>资源与设置</span>
            <el-icon
              :size="12"
              class="transition-transform duration-200"
              :class="configGroupOpen || configNavItems.some(item => item.key === activeTab) ? 'rotate-180' : ''"
            >
              <ArrowDown />
            </el-icon>
          </button>
          <div
            v-show="sidebarCollapsed || configGroupOpen || configNavItems.some(item => item.key === activeTab)"
            class="space-y-0.5"
          >
            <el-tooltip
              v-for="item in configNavItems"
              :key="item.key"
              :content="item.label"
              placement="right"
              :disabled="!sidebarCollapsed"
            >
              <button
                type="button"
                @click="activeTab = item.key"
                class="relative w-full flex items-center rounded-xl text-[13.5px] transition-all cursor-pointer"
                :class="[
                  sidebarCollapsed ? 'justify-center px-0 py-2.5' : 'gap-2.5 px-3 py-2.5',
                  activeTab === item.key
                    ? 'bg-blue-50 text-blue-700 font-semibold shadow-2xs'
                    : 'text-slate-600 font-medium hover:bg-slate-50 hover:text-slate-900',
                ]"
              >
                <span
                  v-if="activeTab === item.key"
                  class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-blue-600"
                />
                <el-icon :size="16" :class="activeTab === item.key ? 'text-blue-600' : 'text-slate-400'">
                  <component :is="item.icon" />
                </el-icon>
                <span v-if="!sidebarCollapsed" class="truncate">{{ item.label }}</span>
              </button>
            </el-tooltip>
          </div>
        </div>
      </nav>

      <!-- 底部 AI 引擎状态卡 + 版本与更新检查 -->
      <div class="p-2 border-t border-slate-100 space-y-2 shrink-0 bg-white">
        <el-tooltip
          v-if="sidebarCollapsed"
          :content="activeProvider ? `${providerTypeLabel(activeProvider.providerType)} · ${activeProvider.name}` : '未配置 AI 引擎（点击配置）'"
          placement="right"
        >
          <button
            type="button"
            @click="activeTab = 'ai-settings'"
            class="relative w-full h-10 rounded-xl border flex items-center justify-center cursor-pointer transition-all"
            :class="
              activeProvider
                ? 'bg-slate-50/90 border-slate-200/80 text-blue-600 hover:border-blue-300 hover:bg-blue-50/50'
                : 'bg-amber-50/80 border-amber-200 text-amber-600 hover:bg-amber-50'
            "
          >
            <el-icon :size="16"><Cpu /></el-icon>
            <span
              class="absolute top-1.5 right-2 w-2 h-2 rounded-full"
              :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'"
            />
          </button>
        </el-tooltip>

        <div
          v-else
          @click="activeTab = 'ai-settings'"
          role="button"
          tabindex="0"
          @keydown.enter="activeTab = 'ai-settings'"
          class="rounded-xl px-3 py-2.5 border cursor-pointer transition-all"
          :class="
            activeProvider
              ? 'bg-slate-50/90 border-slate-200/80 hover:border-blue-300 hover:bg-blue-50/40'
              : 'bg-amber-50/80 border-amber-200 hover:bg-amber-50'
          "
        >
          <div class="flex items-center justify-between text-[11px] font-semibold">
            <span class="flex items-center gap-1.5" :class="activeProvider ? 'text-blue-700' : 'text-amber-700'">
              <span
                class="w-1.5 h-1.5 rounded-full"
                :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'"
              />
              {{ activeProvider ? providerTypeLabel(activeProvider.providerType) : '未配置引擎' }}
            </span>
            <span class="text-[10px] text-slate-500">切换</span>
          </div>
          <div class="text-xs font-semibold text-slate-800 truncate mt-1">
            {{ activeProvider ? activeProvider.name : '点击接入模型 / CLI' }}
          </div>
          <div v-if="activeProvider?.modelName" class="text-[10px] font-mono text-slate-500 truncate mt-0.5">
            {{ activeProvider.modelName }}
          </div>
        </div>

        <div v-if="sidebarCollapsed" class="flex justify-center">
          <el-tooltip
            :content="checkingUpdate ? '检查更新中...' : updateInfo?.hasUpdate ? `发现新版本 v${updateInfo.latestVersion}` : `v${appVersion} · 检查更新`"
            placement="right"
          >
            <button
              type="button"
              :disabled="checkingUpdate"
              @click="updateInfo?.hasUpdate ? (updateDialogVisible = true) : checkForUpdates(false)"
              class="w-8 h-8 rounded-lg flex items-center justify-center text-slate-500 hover:text-blue-600 hover:bg-blue-50 cursor-pointer disabled:opacity-50"
            >
              <el-icon :size="14" :class="{ 'animate-spin': checkingUpdate }"><Refresh /></el-icon>
            </button>
          </el-tooltip>
        </div>

        <div v-else class="flex items-center justify-between px-1.5 pb-0.5 text-[11px] text-slate-500">
          <span class="font-mono">v{{ appVersion }}</span>
          <button
            type="button"
            :disabled="checkingUpdate"
            @click="updateInfo?.hasUpdate ? (updateDialogVisible = true) : checkForUpdates(false)"
            class="inline-flex items-center gap-1 text-blue-600 hover:text-blue-700 font-medium cursor-pointer disabled:opacity-50"
          >
            <el-icon :size="12" :class="{ 'animate-spin': checkingUpdate }"><Refresh /></el-icon>
            <span>
              {{
                checkingUpdate
                  ? '检查中'
                  : updateInfo?.hasUpdate
                    ? `更新 v${updateInfo.latestVersion}`
                    : '检查更新'
              }}
            </span>
          </button>
        </div>
      </div>
    </aside>

    <!-- 主内容区（KeepAlive 保活各工作台，切页不丢草稿、刷题进度与扫描结果） -->
    <main class="flex-1 min-w-0 h-full overflow-y-auto select-text">
      <KeepAlive>
        <TodayView v-if="activeTab === 'today'" @go="t => activeTab = t" />
        <JobsView v-else-if="activeTab === 'jobs'" @practice="practiceFocus" />
        <LibraryView v-else-if="activeTab === 'library' || activeTab === 'growth'" :analysis="activeTab === 'growth'"
          @go="t => activeTab = t" @add="collectCard('', '')" />
        <PracticeView v-model:focused="focused" v-else-if="activeTab === 'practice'" :incoming="incomingCard" @practice="practiceFocus" />
        <HallView
          v-else-if="activeTab === 'hall'"
          :active-provider="activeProvider"
          v-model:focus="focusQuestion"
          :preset-candidate-name="presetCandidateName"
          :preset-resume-text="presetResumeText"
          @open-session="openSession"
          @go-tab="(t) => (activeTab = t)"
        />
        <ProjectsView v-else-if="activeTab === 'projects'" />
        <InterviewersView v-else-if="activeTab === 'interviewers'" />
        <KnowledgeView v-else-if="activeTab === 'knowledge'" />
        <ResumeView v-else-if="activeTab === 'resume'" @launch-interview="launchFromResume" />
        <QuizView @collect="collectCard" v-else-if="activeTab === 'quiz'" />
        <HistoryView
          v-else-if="activeTab === 'history'"
          :finished-id="finishedSessionId"
          @opened="finishedSessionId = null"
          @collect="collectCard"
          @resume-session="openSession"
        />
        <AiSettingsView v-else-if="activeTab === 'ai-settings'" @updated="refreshActiveProvider" />
      </KeepAlive>
      <InterviewView
        v-if="activeTab === 'interview' && activeSessionId"
        :session-id="activeSessionId"
        @finished="showReport"
      />
    </main>

    <!-- GitHub 自动更新弹窗 -->
    <el-dialog
      v-model="updateDialogVisible"
      title="发现新版本"
      width="480px"
      :close-on-click-modal="!downloadingUpdate"
      :show-close="!downloadingUpdate"
    >
      <div v-if="updateInfo" class="space-y-4">
        <div class="rounded-xl bg-blue-50/70 border border-blue-100 p-3.5 flex items-center justify-between">
          <div>
            <div class="text-xs text-slate-500">GitHub 最新正式版</div>
            <div class="text-base font-bold text-slate-900 mt-0.5">{{ updateInfo.releaseName }}</div>
          </div>
          <span class="inline-flex items-center px-2.5 py-1 rounded-full text-xs font-semibold bg-blue-600 text-white">
            v{{ updateInfo.currentVersion }} → v{{ updateInfo.latestVersion }}
          </span>
        </div>

        <div v-if="updateInfo.assetName" class="text-xs text-slate-600 flex items-center justify-between bg-slate-50 rounded-lg px-3 py-2 border border-slate-100">
          <span class="font-mono truncate mr-3">{{ updateInfo.assetName }}</span>
          <span class="shrink-0 text-slate-500">{{ formatBytes(updateInfo.assetSize) }}</span>
        </div>

        <div v-if="updateInfo.releaseNotes" class="max-h-44 overflow-y-auto rounded-lg border border-slate-200 bg-white p-3 text-xs text-slate-700 whitespace-pre-wrap leading-relaxed">
          {{ updateInfo.releaseNotes }}
        </div>

        <div v-if="downloadingUpdate" class="space-y-1.5">
          <div class="flex items-center justify-between text-xs text-blue-700 font-medium">
            <span>正在从 GitHub 下载安装包...</span>
            <span>{{ formatBytes(downloadProgress.downloaded) }} / {{ formatBytes(downloadProgress.total) }}</span>
          </div>
          <el-progress :percentage="downloadProgress.percent" :stroke-width="10" status="success" />
        </div>
      </div>

      <template #footer>
        <div class="flex items-center justify-between w-full">
          <el-button v-if="updateInfo?.releaseUrl" text type="primary" :disabled="downloadingUpdate" @click="openReleasePage">
            前往 GitHub Release
          </el-button>
          <span v-else />
          <div class="flex gap-2">
            <el-button :disabled="downloadingUpdate" @click="updateDialogVisible = false">稍后再说</el-button>
            <el-button type="primary" :loading="downloadingUpdate" @click="startDownloadUpdate">
              {{ downloadingUpdate ? '下载中...' : '立即下载并安装' }}
            </el-button>
          </div>
        </div>
      </template>
    </el-dialog>
  </div>
</template>
