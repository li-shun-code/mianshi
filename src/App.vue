<script setup lang="ts">
import { computed, markRaw, onBeforeUnmount, onMounted, ref, type Component } from 'vue';
import { ElMessage } from 'element-plus';
import {
  Document,
  Expand,
  Fold,
  FolderOpened,
  Hide,
  House,
  Microphone,
  Notebook,
  Reading,
  Setting,
  Suitcase,
} from '@element-plus/icons-vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  tauriApi,
  type UpdateCheckResult,
  type UpdateDownloadProgress,
} from './api/tauri';
import { useAiProviderStore } from './utils/aiProviderStore';
import { useStealthStore } from './utils/stealthStore';
import { now } from './utils/training';
import SettingsModal, { type SettingsTabKey } from './components/SettingsModal.vue';
import TodayView from './views/TodayView.vue';
import ProjectsView from './views/ProjectsView.vue';
import ResumeView from './views/ResumeView.vue';
import InterviewHubView, { type InterviewSubTab } from './views/InterviewHubView.vue';
import QuestionHubView, { type QuestionSubTab } from './views/QuestionHubView.vue';
import JobsView from './views/JobsView.vue';
import InterviewView from './views/InterviewView.vue';
import KnowledgeView from './views/KnowledgeView.vue';

type TabKey = 'today' | 'projects' | 'resume' | 'hall' | 'library' | 'jobs' | 'interview' | 'knowledge';

const SIDEBAR_COLLAPSED_KEY = 'mianshi.sidebar.collapsed';

function readInitialSidebarCollapsed(): boolean {
  try {
    return typeof localStorage !== 'undefined' && localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === '1';
  } catch {
    return false;
  }
}

const sidebarCollapsed = ref(readInitialSidebarCollapsed());
const settingsVisible = ref(false);
const settingsInitialTab = ref<SettingsTabKey>('model');
const {
  stealthMode,
  toggleStealthMode,
  t,
  updateProxyMode,
  updateCustomProxy,
} = useStealthStore();

function openSettings(tab: SettingsTabKey = 'model') {
  settingsInitialTab.value = tab;
  settingsVisible.value = true;
}

function handleGoTab(tab: string) {
  if (tab === 'ai-settings') {
    openSettings('model');
    return;
  }
  activeTab.value = tab as TabKey;
}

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
const interviewSubTab = ref<InterviewSubTab>('hall');
const questionSubTab = ref<QuestionSubTab>('practice');
const activeSessionId = ref<number | null>(null);
const { activeProvider, refreshProviders } = useAiProviderStore();
const incomingCard = ref<{ question: string; answer: string }>();

function collectCard(question: string, answer: string) {
  incomingCard.value = { question, answer };
  questionSubTab.value = 'practice';
  activeTab.value = 'library';
}

function navigateFromToday(
  targetTab: 'practice' | 'projects' | 'resume' | 'hall' | 'quiz' | 'history' | 'jobs' | 'library',
) {
  if (targetTab === 'practice') {
    questionSubTab.value = 'practice';
    activeTab.value = 'library';
    return;
  }
  if (targetTab === 'quiz') {
    questionSubTab.value = 'quiz';
    activeTab.value = 'library';
    return;
  }
  if (targetTab === 'library') {
    questionSubTab.value = 'library';
    activeTab.value = 'library';
    return;
  }
  if (targetTab === 'history') {
    interviewSubTab.value = 'history';
    activeTab.value = 'hall';
    return;
  }
  if (targetTab === 'hall') {
    interviewSubTab.value = 'hall';
    activeTab.value = 'hall';
    return;
  }
  activeTab.value = targetTab;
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

// 精简后的 6 大核心工作台 + 本地资料库（大模型设置已统一收口至左下角设置弹窗）
const primaryNavItems = computed<Array<{ key: TabKey; label: string; icon: Component }>>(() => [
  { key: 'today', label: t('今日总览', '今日工作台'), icon: markRaw(House) },
  { key: 'projects', label: t('项目管理', '项目文档'), icon: markRaw(Notebook) },
  { key: 'resume', label: t('简历中心', '个人档案'), icon: markRaw(Document) },
  { key: 'hall', label: t('模拟面试', '技术复盘'), icon: markRaw(Microphone) },
  { key: 'library', label: t('题库与刷题', '知识巩固'), icon: markRaw(Reading) },
  { key: 'jobs', label: t('求职管理', '事项追踪'), icon: markRaw(Suitcase) },
  { key: 'knowledge', label: '本地资料库', icon: markRaw(FolderOpened) },
]);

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
    const res = await tauriApi.checkGithubUpdate(
      updateProxyMode.value,
      updateCustomProxy.value.trim() || undefined,
    );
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
      updateInfo.value.assetName || `DevNoteStudio-${updateInfo.value.latestVersion}`,
      updateProxyMode.value,
      updateCustomProxy.value.trim() || undefined,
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
  interviewSubTab.value = 'hall';
  activeTab.value = 'hall';
}

function showReport() {
  finishedSessionId.value = activeSessionId.value;
  activeSessionId.value = null;
  interviewSubTab.value = 'history';
  activeTab.value = 'hall';
}

function openSession(sessionId: number) {
  activeSessionId.value = sessionId;
  activeTab.value = 'interview';
}

function launchFromResume(payload: { candidateName: string; resumeText: string }) {
  focusQuestion.value = '';
  presetCandidateName.value = payload.candidateName;
  presetResumeText.value = payload.resumeText;
  interviewSubTab.value = 'hall';
  activeTab.value = 'hall';
}

function handleGlobalKeydown(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'h') {
    e.preventDefault();
    const enabled = toggleStealthMode();
    ElMessage.info({
      message: enabled ? '已开启隐身模式' : '已关闭隐身模式',
      duration: 1600,
    });
  }
}

let clockTimer: number;
let kvSyncTimer: number;

function collectWorkspaceKv(): Record<string, string> {
  const out: Record<string, string> = {};
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k && (k.startsWith('mianshi.') || k.startsWith('devnote.'))) {
        const v = localStorage.getItem(k);
        if (v !== null) out[k] = v;
      }
    }
  } catch {
    // ignore
  }
  return out;
}

onMounted(async () => {
  window.addEventListener('keydown', handleGlobalKeydown);
  clockTimer = window.setInterval(() => (now.value = Date.now()), 30000);

  // 桌面端 <-> 浏览器工作区数据双向同步（项目文档 / 职位 / 对话历史 / 隐身设置）
  try {
    if (tauriApi.isTauriRuntime()) {
      await tauriApi.syncWebKvSet(collectWorkspaceKv());
      if (localStorage.getItem('devnote.web.enabled') === '1') {
        const savedPort = Number(localStorage.getItem('devnote.web.port') || 19420) || 19420;
        const savedLan = localStorage.getItem('devnote.web.allowLan') === '1';
        void tauriApi.startWebServer(savedPort, savedLan).catch(() => {});
      }
    } else {
      const remoteKv = await tauriApi.syncWebKvGet();
      let changed = false;
      for (const [k, v] of Object.entries(remoteKv)) {
        if (localStorage.getItem(k) !== v) {
          localStorage.setItem(k, v);
          changed = true;
        }
      }
      if (changed) {
        window.dispatchEvent(new Event('storage'));
      }
    }
  } catch {
    // ignore sync errors
  }

  kvSyncTimer = window.setInterval(() => {
    void tauriApi.syncWebKvSet(collectWorkspaceKv()).catch(() => {});
  }, 15000);

  await refreshActiveProvider();
  try {
    appVersion.value = await tauriApi.getAppVersion();
    unlistenProgress = await tauriApi.onUpdateDownloadProgress((p) => {
      downloadProgress.value = p;
    });
  } catch {
    // 非 Tauri 环境忽略
  }
  if (tauriApi.isTauriRuntime()) {
    window.setTimeout(() => {
      void checkForUpdates(true);
    }, 2500);
  }
});

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleGlobalKeydown);
  clearInterval(clockTimer);
  clearInterval(kvSyncTimer);
  if (unlistenProgress) {
    unlistenProgress();
    unlistenProgress = null;
  }
});
</script>

<template>
  <div class="h-screen w-screen flex overflow-hidden bg-blue-mesh text-slate-900 select-none">
    <!-- 左侧纯白极简桌面导航栏（6+2 精简结构 + 一键收缩） -->
    <aside
      v-show="!focused || activeTab !== 'library' || questionSubTab !== 'practice'"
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
            D
          </div>
          <div v-if="!sidebarCollapsed" class="min-w-0">
            <div class="font-bold text-slate-900 text-[14px] leading-tight tracking-tight truncate">DevNote Studio</div>
            <div class="text-[11px] text-slate-500 mt-0.5 truncate">Workspace &amp; Docs</div>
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
            {{ t('备战工作台', '研发工作台') }}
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
            :content="`${t('面试间', '复盘室')} #${activeSessionId}`"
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
                <span v-if="!sidebarCollapsed" class="truncate">{{ t('面试间', '复盘室') }} #{{ activeSessionId }}</span>
              </span>
              <span
                class="w-2 h-2 rounded-full bg-emerald-500 animate-pulse shrink-0"
                :class="sidebarCollapsed ? 'absolute top-1.5 right-1.5' : ''"
              />
            </button>
          </el-tooltip>
        </div>
      </nav>

      <!-- 底部统一设置入口（含大模型状态指示、隐身标识与更新红点） -->
      <div class="p-2 border-t border-slate-100 shrink-0 bg-white">
        <el-tooltip
          v-if="sidebarCollapsed"
          :content="`设置 · ${activeProvider ? `${providerTypeLabel(activeProvider.providerType)} (${activeProvider.name})` : '未配置模型'}${stealthMode ? ' · 隐身中' : ''}`"
          placement="right"
        >
          <button
            type="button"
            @click="openSettings('model')"
            class="relative w-full h-10 rounded-xl border flex items-center justify-center cursor-pointer transition-all bg-slate-50/90 border-slate-200/80 text-slate-600 hover:border-blue-300 hover:bg-blue-50/60 hover:text-blue-600"
          >
            <el-icon :size="17"><Setting /></el-icon>
            <span
              class="absolute top-1.5 right-2 w-2 h-2 rounded-full"
              :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'"
            />
          </button>
        </el-tooltip>

        <button
          v-else
          type="button"
          @click="openSettings('model')"
          class="w-full rounded-xl px-3 py-2.5 border cursor-pointer transition-all text-left flex items-center justify-between gap-2"
          :class="
            activeProvider
              ? 'bg-slate-50/90 border-slate-200/80 hover:border-blue-300 hover:bg-blue-50/50'
              : 'bg-amber-50/80 border-amber-200 hover:bg-amber-50'
          "
        >
          <div class="flex items-center gap-2.5 min-w-0">
            <div class="relative shrink-0">
              <el-icon :size="17" class="text-slate-600"><Setting /></el-icon>
              <span
                class="absolute -top-0.5 -right-0.5 w-2 h-2 rounded-full ring-2 ring-white"
                :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'"
              />
            </div>
            <div class="min-w-0">
              <div class="text-xs font-semibold text-slate-800 flex items-center gap-1.5">
                <span>设置</span>
                <el-icon v-if="stealthMode" :size="12" class="text-blue-600" title="隐身模式已开启"><Hide /></el-icon>
                <span
                  v-if="updateInfo?.hasUpdate"
                  class="px-1.5 py-0.2 rounded-full text-[9px] font-semibold bg-blue-600 text-white"
                >
                  NEW
                </span>
              </div>
              <div class="text-[10px] text-slate-500 truncate mt-0.5">
                {{ activeProvider ? activeProvider.name : '点击配置模型 / 隐身 / 更新' }}
              </div>
            </div>
          </div>
          <span class="text-[10px] font-mono text-slate-400 shrink-0">v{{ appVersion }}</span>
        </button>
      </div>
    </aside>

    <!-- 主内容区（KeepAlive 保活各工作台） -->
    <main class="flex-1 min-w-0 h-full overflow-y-auto select-text">
      <KeepAlive>
        <TodayView v-if="activeTab === 'today'" @go="navigateFromToday" />
        <ProjectsView v-else-if="activeTab === 'projects'" />
        <ResumeView v-else-if="activeTab === 'resume'" @launch-interview="launchFromResume" />
        <InterviewHubView
          v-else-if="activeTab === 'hall'"
          v-model:sub-tab="interviewSubTab"
          v-model:focus="focusQuestion"
          :active-provider="activeProvider"
          :preset-candidate-name="presetCandidateName"
          :preset-resume-text="presetResumeText"
          :finished-id="finishedSessionId"
          @open-session="openSession"
          @go-tab="handleGoTab"
          @opened="finishedSessionId = null"
          @collect="collectCard"
        />
        <QuestionHubView
          v-else-if="activeTab === 'library'"
          v-model:sub-tab="questionSubTab"
          v-model:focused="focused"
          :incoming="incomingCard"
          @practice="practiceFocus"
          @collect="collectCard"
          @open-history="() => { interviewSubTab = 'history'; activeTab = 'hall'; }"
        />
        <JobsView v-else-if="activeTab === 'jobs'" @practice="practiceFocus" @collect="collectCard" />
        <KnowledgeView v-else-if="activeTab === 'knowledge'" />
      </KeepAlive>
      <InterviewView
        v-if="activeTab === 'interview' && activeSessionId"
        :session-id="activeSessionId"
        @finished="showReport"
      />
    </main>

    <!-- 统一设置弹窗卡片（大模型设置 / 隐身模式 / 检查更新） -->
    <SettingsModal
      v-model="settingsVisible"
      :initial-tab="settingsInitialTab"
      :app-version="appVersion"
      :checking-update="checkingUpdate"
      :update-info="updateInfo"
      @ai-updated="refreshActiveProvider"
      @check-update="checkForUpdates(false)"
      @open-update-dialog="() => { settingsVisible = false; updateDialogVisible = true; }"
    />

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
