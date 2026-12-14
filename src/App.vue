<script setup lang="ts">
import { markRaw, onBeforeUnmount, onMounted, ref, type Component } from 'vue';
import { ElMessage } from 'element-plus';
import {
  Cpu,
  DataAnalysis,
  Document,
  EditPen,
  FolderOpened,
  Microphone,
  Monitor,
  Refresh,
  User,
} from '@element-plus/icons-vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  tauriApi,
  type AiProviderView,
  type UpdateCheckResult,
  type UpdateDownloadProgress,
} from './api/tauri';
import HallView from './views/HallView.vue';
import InterviewView from './views/InterviewView.vue';
import InterviewersView from './views/InterviewersView.vue';
import KnowledgeView from './views/KnowledgeView.vue';
import ResumeView from './views/ResumeView.vue';
import QuizView from './views/QuizView.vue';
import HistoryView from './views/HistoryView.vue';
import AiSettingsView from './views/AiSettingsView.vue';

type TabKey = 'hall' | 'interview' | 'interviewers' | 'knowledge' | 'resume' | 'quiz' | 'history' | 'ai-settings';

const activeTab = ref<TabKey>('hall');
const activeSessionId = ref<number | null>(null);
const activeProvider = ref<AiProviderView | null>(null);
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
  { key: 'hall', label: '面试大厅', icon: markRaw(Monitor) },
  { key: 'resume', label: '简历工坊', icon: markRaw(Document) },
  { key: 'quiz', label: '专项刷题', icon: markRaw(EditPen) },
  { key: 'history', label: '复盘历史', icon: markRaw(DataAnalysis) },
];

const configNavItems: Array<{ key: TabKey; label: string; icon: Component }> = [
  { key: 'interviewers', label: '面试官管理', icon: markRaw(User) },
  { key: 'knowledge', label: '本地资料库', icon: markRaw(FolderOpened) },
  { key: 'ai-settings', label: 'AI 引擎配置', icon: markRaw(Cpu) },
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

function openSession(sessionId: number) {
  activeSessionId.value = sessionId;
  activeTab.value = 'interview';
}

function launchFromResume(payload: { candidateName: string; resumeText: string }) {
  presetCandidateName.value = payload.candidateName;
  presetResumeText.value = payload.resumeText;
  activeTab.value = 'hall';
}

onMounted(async () => {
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
  if (unlistenProgress) {
    unlistenProgress();
    unlistenProgress = null;
  }
});
</script>

<template>
  <div class="h-screen w-screen flex overflow-hidden bg-blue-mesh text-slate-900 select-none">
    <!-- 左侧纯白极简桌面导航栏 -->
    <aside class="w-56 shrink-0 bg-white border-r border-slate-200/80 flex flex-col h-full">
      <!-- Brand -->
      <div class="px-4 py-4 border-b border-slate-100 flex items-center gap-3 shrink-0">
        <div class="w-8 h-8 rounded-xl bg-gradient-to-br from-blue-600 to-sky-500 text-white flex items-center justify-center font-bold text-sm shadow-sm shadow-blue-600/20">
          智
        </div>
        <div class="min-w-0">
          <div class="font-bold text-slate-900 text-[14px] leading-tight tracking-tight">智面 AI</div>
          <div class="text-[11px] text-slate-500 mt-0.5">本地面试与简历工坊</div>
        </div>
      </div>

      <!-- Navigation -->
      <nav class="flex-1 min-h-0 overflow-y-auto p-2.5 space-y-4">
        <div class="space-y-0.5">
          <div class="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider text-slate-500">
            核心工作台
          </div>
          <button
            v-for="item in primaryNavItems"
            :key="item.key"
            type="button"
            @click="activeTab = item.key"
            class="relative w-full flex items-center gap-2.5 px-3 py-2.5 rounded-xl text-[13px] transition-all cursor-pointer"
            :class="
              activeTab === item.key
                ? 'bg-blue-50/95 text-blue-700 font-semibold shadow-xs'
                : 'text-slate-600 font-medium hover:bg-slate-50 hover:text-slate-900'
            "
          >
            <span
              v-if="activeTab === item.key"
              class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-blue-600"
            />
            <el-icon :size="15" :class="activeTab === item.key ? 'text-blue-600' : 'text-slate-500'">
              <component :is="item.icon" />
            </el-icon>
            <span>{{ item.label }}</span>
          </button>

          <button
            v-if="activeSessionId"
            type="button"
            @click="activeTab = 'interview'"
            class="relative w-full flex items-center justify-between gap-2 px-3 py-2.5 rounded-xl text-[13px] transition-all cursor-pointer mt-1.5 border"
            :class="
              activeTab === 'interview'
                ? 'bg-blue-50 text-blue-700 border-blue-200 font-semibold'
                : 'bg-emerald-50/60 text-slate-700 border-emerald-200/80 hover:border-blue-200 hover:text-blue-700'
            "
          >
            <span class="flex items-center gap-2.5 min-w-0">
              <el-icon :size="15" class="text-blue-600 shrink-0"><Microphone /></el-icon>
              <span class="truncate">面试间 #{{ activeSessionId }}</span>
            </span>
            <span class="w-2 h-2 rounded-full bg-emerald-500 animate-pulse shrink-0" />
          </button>
        </div>

        <div class="space-y-0.5">
          <div class="px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider text-slate-500">
            资源与配置
          </div>
          <button
            v-for="item in configNavItems"
            :key="item.key"
            type="button"
            @click="activeTab = item.key"
            class="relative w-full flex items-center gap-2.5 px-3 py-2.5 rounded-xl text-[13px] transition-all cursor-pointer"
            :class="
              activeTab === item.key
                ? 'bg-blue-50/95 text-blue-700 font-semibold shadow-xs'
                : 'text-slate-600 font-medium hover:bg-slate-50 hover:text-slate-900'
            "
          >
            <span
              v-if="activeTab === item.key"
              class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-blue-600"
            />
            <el-icon :size="15" :class="activeTab === item.key ? 'text-blue-600' : 'text-slate-500'">
              <component :is="item.icon" />
            </el-icon>
            <span>{{ item.label }}</span>
          </button>
        </div>
      </nav>

      <!-- 底部 AI 引擎状态卡 + 版本与更新检查 -->
      <div class="p-2.5 border-t border-slate-100 space-y-2 shrink-0 bg-white">
        <div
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

        <div class="flex items-center justify-between px-1.5 pb-0.5 text-[11px] text-slate-500">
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

    <!-- 主内容区 -->
    <main class="flex-1 min-w-0 h-full overflow-y-auto select-text">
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
      <QuizView v-else-if="activeTab === 'quiz'" />
      <HistoryView v-else-if="activeTab === 'history'" @resume-session="openSession" />
      <AiSettingsView v-else-if="activeTab === 'ai-settings'" @updated="refreshActiveProvider" />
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
