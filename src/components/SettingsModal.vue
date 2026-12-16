<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import {
  CopyDocument,
  Cpu,
  Hide,
  Link,
  Monitor,
  Refresh,
  Setting,
  View,
} from '@element-plus/icons-vue';
import AiSettingsView from '../views/AiSettingsView.vue';
import {
  isTauriRuntime,
  tauriApi,
  type UpdateCheckResult,
  type WebServerStatus,
} from '../api/tauri';
import {
  useStealthStore,
  type UpdateProxyMode,
} from '../utils/stealthStore';

export type SettingsTabKey = 'model' | 'stealth' | 'web' | 'update';

const props = withDefaults(
  defineProps<{
    modelValue: boolean;
    initialTab?: SettingsTabKey;
    appVersion: string;
    checkingUpdate: boolean;
    updateInfo: UpdateCheckResult | null;
  }>(),
  {
    initialTab: 'model',
  },
);

const emit = defineEmits<{
  (e: 'update:modelValue', v: boolean): void;
  (e: 'ai-updated'): void;
  (e: 'check-update'): void;
  (e: 'open-update-dialog'): void;
}>();

const visible = computed({
  get: () => props.modelValue,
  set: (v: boolean) => emit('update:modelValue', v),
});

const activeTab = ref<SettingsTabKey>(props.initialTab);

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      activeTab.value = props.initialTab;
    }
  },
);

const {
  appMode,
  setAppMode,
  updateProxyMode,
  updateCustomProxy,
  setUpdateProxyConfig,
} = useStealthStore();

const localProxyMode = ref<UpdateProxyMode>(updateProxyMode.value);
const localCustomProxy = ref<string>(updateCustomProxy.value);

const WEB_ENABLED_KEY = 'devnote.web.enabled';
const WEB_PORT_KEY = 'devnote.web.port';
const WEB_LAN_KEY = 'devnote.web.allowLan';

const inDesktop = isTauriRuntime();
const webBusy = ref(false);
const webStatus = ref<WebServerStatus>({
  running: false,
  host: '127.0.0.1',
  port: Number(localStorage.getItem(WEB_PORT_KEY) || 19420) || 19420,
  allowLan: localStorage.getItem(WEB_LAN_KEY) === '1',
  localUrl: `http://127.0.0.1:${Number(localStorage.getItem(WEB_PORT_KEY) || 19420) || 19420}`,
  lanUrl: null,
  accessToken: '',
});

function buildAuthorizedWebUrl(baseUrl: string): string {
  const token = (webStatus.value.accessToken || '').trim();
  if (!token) return baseUrl;
  const encoded = encodeURIComponent(token);
  return baseUrl.includes('?') ? `${baseUrl}&token=${encoded}` : `${baseUrl}?token=${encoded}`;
}
const webPort = ref<number>(webStatus.value.port);
const webAllowLan = ref<boolean>(webStatus.value.allowLan);

async function refreshWebStatus() {
  try {
    const st = await tauriApi.getWebServerStatus();
    webStatus.value = st;
    if (st.running) {
      webPort.value = st.port;
      webAllowLan.value = st.allowLan;
    }
  } catch {
    // ignore
  }
}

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

async function toggleWebAccess(val: boolean | string | number) {
  const enable = Boolean(val);
  if (!inDesktop) return;
  webBusy.value = true;
  try {
    if (enable) {
      const port = Math.max(1024, Math.min(65535, Math.round(Number(webPort.value) || 19420)));
      webPort.value = port;
      await tauriApi.syncWebKvSet(collectWorkspaceKv());
      const st = await tauriApi.startWebServer(port, webAllowLan.value);
      webStatus.value = st;
      localStorage.setItem(WEB_ENABLED_KEY, '1');
      localStorage.setItem(WEB_PORT_KEY, String(port));
      localStorage.setItem(WEB_LAN_KEY, webAllowLan.value ? '1' : '0');
      ElMessage.success(`Web 访问已开启：${st.localUrl}`);
    } else {
      const st = await tauriApi.stopWebServer();
      webStatus.value = st;
      localStorage.setItem(WEB_ENABLED_KEY, '0');
      ElMessage.info('已关闭本地 Web 访问服务');
    }
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    webBusy.value = false;
  }
}

async function applyWebConfigAndRestart() {
  if (!inDesktop) return;
  localStorage.setItem(WEB_PORT_KEY, String(webPort.value));
  localStorage.setItem(WEB_LAN_KEY, webAllowLan.value ? '1' : '0');
  if (webStatus.value.running) {
    await toggleWebAccess(true);
  } else {
    ElMessage.success('Web 访问配置已保存，开启开关后生效');
  }
}

async function copyWebUrl(url: string) {
  const target = buildAuthorizedWebUrl(url);
  try {
    await navigator.clipboard.writeText(target);
    ElMessage.success('已复制带鉴权令牌的访问地址');
  } catch {
    ElMessage.warning('复制失败，请手动选中复制');
  }
}

async function copyAccessToken() {
  const token = (webStatus.value.accessToken || '').trim();
  if (!token) return;
  try {
    await navigator.clipboard.writeText(token);
    ElMessage.success('已复制访问令牌（Token）');
  } catch {
    ElMessage.warning('复制失败，请手动选中复制');
  }
}

async function openWebInBrowser(url: string) {
  const target = buildAuthorizedWebUrl(url);
  try {
    if (inDesktop) {
      await tauriApi.syncWebKvSet(collectWorkspaceKv());
    }
    await tauriApi.openExternalUrl(target);
  } catch (e: unknown) {
    ElMessage.error(String(e));
  }
}

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      localProxyMode.value = updateProxyMode.value;
      localCustomProxy.value = updateCustomProxy.value;
      void refreshWebStatus();
    }
  },
);

function handleAppModeChange(mode: 'study' | 'interview') {
  setAppMode(mode);
  ElMessage.success(
    mode === 'study'
      ? '已切换为「学习模式」，已自动隐藏面试与简历相关菜单'
      : '已切换为「面试模式」，已恢复完整备战功能',
  );
}

function saveProxySettings() {
  const trimmed = localCustomProxy.value.trim();
  if (localProxyMode.value === 'custom' && !trimmed) {
    ElMessage.warning('请填写代理地址，例如 http://127.0.0.1:7890');
    return;
  }
  setUpdateProxyConfig(localProxyMode.value, trimmed);
  ElMessage.success('更新网络设置已保存');
}

const navTabs: Array<{ key: SettingsTabKey; label: string; desc: string }> = [
  { key: 'model', label: '大模型设置', desc: 'API / 本地 CLI 引擎' },
  { key: 'stealth', label: '使用模式', desc: '学习模式 / 面试模式切换' },
  { key: 'web', label: 'Web 访问', desc: '浏览器打开，效果一致' },
  { key: 'update', label: '版本与更新', desc: '在线更新与 TUN 网络兼容' },
];
</script>

<template>
  <el-dialog
    v-model="visible"
    width="920px"
    top="6vh"
    :show-close="true"
    append-to-body
    class="settings-card-dialog"
  >
    <template #header>
      <div class="flex items-center gap-2.5">
        <div class="w-8 h-8 rounded-xl bg-blue-50 text-blue-600 flex items-center justify-center">
          <el-icon :size="16"><Setting /></el-icon>
        </div>
        <div>
          <div class="text-base font-bold text-slate-900 leading-tight">应用设置</div>
          <div class="text-[11px] text-slate-500 mt-0.5">DevNote Studio · 大模型引擎、隐身伪装与在线更新</div>
        </div>
      </div>
    </template>

    <div class="flex flex-col md:flex-row gap-4 min-h-[520px] max-h-[72vh]">
      <!-- 左侧设置分类栏 -->
      <aside class="md:w-48 shrink-0 flex md:flex-col gap-1.5 border-b md:border-b-0 md:border-r border-slate-100 pb-3 md:pb-0 md:pr-3">
        <button
          v-for="tab in navTabs"
          :key="tab.key"
          type="button"
          class="flex-1 md:flex-none text-left px-3 py-2.5 rounded-xl transition cursor-pointer flex items-start gap-2.5"
          :class="
            activeTab === tab.key
              ? 'bg-blue-50 text-blue-700 font-semibold shadow-2xs'
              : 'text-slate-600 hover:bg-slate-50 hover:text-slate-900'
          "
          @click="activeTab = tab.key"
        >
          <el-icon :size="16" class="mt-0.5 shrink-0">
            <Cpu v-if="tab.key === 'model'" />
            <Hide v-else-if="tab.key === 'stealth'" />
            <Monitor v-else-if="tab.key === 'web'" />
            <Refresh v-else />
          </el-icon>
          <div class="min-w-0">
            <div class="text-[13px] leading-tight truncate">{{ tab.label }}</div>
            <div class="text-[11px] text-slate-400 font-normal mt-0.5 truncate hidden md:block">
              {{ tab.desc }}
            </div>
          </div>
        </button>
      </aside>

      <!-- 右侧内容区 -->
      <section class="flex-1 min-w-0 overflow-y-auto pr-1">
        <!-- Tab 1: 大模型设置 -->
        <div v-if="activeTab === 'model'">
          <AiSettingsView embedded @updated="emit('ai-updated')" />
        </div>

        <!-- Tab 2: 使用模式（学习模式 / 面试模式） -->
        <div v-else-if="activeTab === 'stealth'" class="space-y-4">
          <div class="rounded-2xl border border-slate-200/80 bg-slate-50/60 p-5 space-y-4">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div class="flex items-center gap-2">
                  <el-icon :size="18" class="text-blue-600">
                    <Hide v-if="appMode === 'study'" />
                    <View v-else />
                  </el-icon>
                  <span class="text-sm font-bold text-slate-900">选择使用模式</span>
                </div>
                <p class="text-xs text-slate-500 mt-1">
                  根据当前使用场景自由切换「学习模式」或「面试模式」，界面菜单与功能入口将实时同步调整。
                </p>
              </div>
              <div class="text-[11px] text-blue-700 bg-blue-50/80 border border-blue-100 rounded-lg px-2.5 py-1 inline-flex items-center gap-1.5">
                <span>快捷秒切：</span>
                <kbd class="px-1.5 py-0.5 rounded bg-white border border-blue-200 font-mono text-[10px] text-slate-700">Ctrl</kbd>
                <span>+</span>
                <kbd class="px-1.5 py-0.5 rounded bg-white border border-blue-200 font-mono text-[10px] text-slate-700">Shift</kbd>
                <span>+</span>
                <kbd class="px-1.5 py-0.5 rounded bg-white border border-blue-200 font-mono text-[10px] text-slate-700">H</kbd>
              </div>
            </div>

            <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <button
                type="button"
                class="text-left rounded-2xl p-4 border-2 transition cursor-pointer space-y-2"
                :class="
                  appMode === 'study'
                    ? 'bg-white border-blue-600 shadow-sm'
                    : 'bg-white/70 border-slate-200 hover:border-blue-300'
                "
                @click="handleAppModeChange('study')"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="text-sm font-bold text-slate-900">学习模式</span>
                  <el-tag v-if="appMode === 'study'" size="small" type="primary" effect="dark" round>当前</el-tag>
                </div>
                <p class="text-xs text-slate-600 leading-5">
                  聚焦项目源码梳理、多文档与流程图沉淀、本地资料库查阅。自动隐藏简历中心、模拟面试、题库刷题与求职管理菜单，项目管理中也不展示简历与面试关联内容。
                </p>
              </button>

              <button
                type="button"
                class="text-left rounded-2xl p-4 border-2 transition cursor-pointer space-y-2"
                :class="
                  appMode === 'interview'
                    ? 'bg-white border-blue-600 shadow-sm'
                    : 'bg-white/70 border-slate-200 hover:border-blue-300'
                "
                @click="handleAppModeChange('interview')"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="text-sm font-bold text-slate-900">面试模式</span>
                  <el-tag v-if="appMode === 'interview'" size="small" type="primary" effect="dark" round>当前</el-tag>
                </div>
                <p class="text-xs text-slate-600 leading-5">
                  开启全功能求职备战闭环：包含简历中心、AI 模拟面试、题库与刷题、求职日程追踪，以及项目与简历一键同步功能。
                </p>
              </button>
            </div>
          </div>
        </div>

        <!-- Tab 3: Web 访问 -->
        <div v-else-if="activeTab === 'web'" class="space-y-4">
          <div class="rounded-2xl border border-slate-200/80 bg-slate-50/60 p-5 flex items-center justify-between gap-4">
            <div class="space-y-1">
              <div class="flex items-center gap-2">
                <el-icon :size="18" class="text-blue-600"><Monitor /></el-icon>
                <span class="text-sm font-bold text-slate-900">开启本地 Web 访问服务</span>
                <el-tag
                  size="small"
                  :type="webStatus.running ? 'success' : 'info'"
                  effect="light"
                  round
                >
                  {{ webStatus.running ? '运行中' : '已停止' }}
                </el-tag>
              </div>
              <p class="text-xs text-slate-500 leading-relaxed">
                开启后，桌面端会在本地启动轻量 HTTP + SSE 服务，你可以直接在 Chrome / Edge / Safari 浏览器中打开使用，界面与数据与桌面端完全一致（支持 AI 实时流式输出与文档同步）。
              </p>
            </div>
            <el-switch
              :model-value="webStatus.running"
              :loading="webBusy"
              :disabled="!inDesktop"
              size="large"
              @change="toggleWebAccess"
            />
          </div>

          <div
            v-if="!inDesktop"
            class="rounded-xl border border-blue-200 bg-blue-50/60 px-4 py-3 text-xs text-blue-800"
          >
            当前正通过浏览器访问本地桌面服务，启停与端口修改请在桌面端「设置 → Web 访问」中操作。
          </div>

          <div v-if="webStatus.running" class="rounded-2xl border border-emerald-200/80 bg-emerald-50/40 p-4 space-y-3">
            <div class="text-xs font-bold text-emerald-800">访问地址（已启用全局访问令牌保护）</div>
            <div class="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-white border border-emerald-200/70 px-3.5 py-2.5">
              <div class="flex items-center gap-2 min-w-0">
                <el-icon class="text-emerald-600 shrink-0"><Link /></el-icon>
                <span class="font-mono text-xs font-semibold text-slate-800 truncate">{{ webStatus.localUrl }}</span>
              </div>
              <div class="flex items-center gap-1.5 shrink-0">
                <el-button size="small" plain :icon="CopyDocument" @click="copyWebUrl(webStatus.localUrl)">
                  复制安全链接
                </el-button>
                <el-button size="small" type="primary" @click="openWebInBrowser(webStatus.localUrl)">
                  在浏览器打开
                </el-button>
              </div>
            </div>
            <div
              v-if="webStatus.lanUrl"
              class="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-white border border-slate-200 px-3.5 py-2.5"
            >
              <div class="flex items-center gap-2 min-w-0">
                <span class="text-[11px] text-slate-500 shrink-0">局域网：</span>
                <span class="font-mono text-xs text-slate-700 truncate">{{ webStatus.lanUrl }}</span>
              </div>
              <el-button size="small" plain :icon="CopyDocument" @click="copyWebUrl(webStatus.lanUrl)">
                复制局域网安全链接
              </el-button>
            </div>
            <div
              v-if="webStatus.accessToken"
              class="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-white border border-slate-200 px-3.5 py-2"
            >
              <div class="flex items-center gap-2 min-w-0">
                <span class="text-[11px] text-slate-500 shrink-0">访问令牌：</span>
                <span class="font-mono text-[11px] text-slate-700 truncate">{{ webStatus.accessToken }}</span>
              </div>
              <el-button size="small" plain :icon="CopyDocument" @click="copyAccessToken">
                复制令牌
              </el-button>
            </div>
          </div>

          <div class="rounded-2xl border border-slate-200/80 bg-white p-5 space-y-4">
            <div class="text-sm font-bold text-slate-900">服务监听配置</div>
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-4 items-center">
              <div class="space-y-1">
                <div class="text-xs font-medium text-slate-700">监听端口</div>
                <el-input-number
                  v-model="webPort"
                  :min="1024"
                  :max="65535"
                  :disabled="!inDesktop || webBusy"
                  size="small"
                />
              </div>
              <div class="space-y-1">
                <div class="text-xs font-medium text-slate-700">允许局域网设备访问 (0.0.0.0)</div>
                <div class="flex items-center gap-2">
                  <el-switch v-model="webAllowLan" :disabled="!inDesktop || webBusy" />
                  <span class="text-[11px] text-slate-400">
                    {{ webAllowLan ? '同 Wi-Fi 下手机/其他电脑可访问' : '仅本机 127.0.0.1 可访问（更安全）' }}
                  </span>
                </div>
              </div>
            </div>
            <div v-if="inDesktop" class="flex justify-end">
              <el-button size="small" type="primary" plain :loading="webBusy" @click="applyWebConfigAndRestart">
                保存并应用端口配置
              </el-button>
            </div>
          </div>
        </div>

        <!-- Tab 4: 版本与在线更新 -->
        <div v-else class="space-y-4">
          <div class="rounded-2xl border border-slate-200/80 bg-slate-50/60 p-5 flex flex-wrap items-center justify-between gap-4">
            <div>
              <div class="text-xs text-slate-500">当前桌面端版本</div>
              <div class="text-lg font-bold text-slate-900 font-mono mt-0.5">DevNote Studio v{{ appVersion }}</div>
              <div v-if="updateInfo?.hasUpdate" class="text-xs text-emerald-700 font-medium mt-1">
                发现新版本 v{{ updateInfo.latestVersion }}（{{ updateInfo.releaseName }}）
              </div>
            </div>
            <div class="flex items-center gap-2">
              <el-button
                v-if="updateInfo?.hasUpdate"
                type="success"
                @click="emit('open-update-dialog')"
              >
                立即更新 v{{ updateInfo.latestVersion }}
              </el-button>
              <el-button
                type="primary"
                :icon="Refresh"
                :loading="checkingUpdate"
                @click="emit('check-update')"
              >
                {{ checkingUpdate ? '正在检查...' : '检查更新' }}
              </el-button>
            </div>
          </div>

          <div class="rounded-2xl border border-slate-200/80 bg-white p-5 space-y-4">
            <div>
              <h3 class="text-sm font-bold text-slate-900">更新网络连接方式（TUN 代理兼容）</h3>
              <p class="text-xs text-slate-500 mt-1 leading-relaxed">
                若代理软件开启 TUN 模式时检查更新失败，推荐保持「自动兼容」或切换为「强制直连（TUN 优先）」，将自动忽略残留环境变量代理并优先使用 IPv4 + HTTP/1.1 通道。
              </p>
            </div>

            <el-radio-group v-model="localProxyMode" class="!flex flex-col !items-start gap-2.5">
              <el-radio value="auto">
                <span class="text-xs font-medium text-slate-800">自动兼容（推荐）：优先标准连接，失败时自动降级为 TUN 直连 IPv4 通道</span>
              </el-radio>
              <el-radio value="direct">
                <span class="text-xs font-medium text-slate-800">强制直连（TUN 模式专用）：忽略系统/环境变量代理，直接通过 TUN 网卡 IPv4 访问</span>
              </el-radio>
              <el-radio value="custom">
                <span class="text-xs font-medium text-slate-800">指定代理地址（HTTP / HTTPS）</span>
              </el-radio>
            </el-radio-group>

            <div v-if="localProxyMode === 'custom'" class="flex items-center gap-2 max-w-md">
              <el-input
                v-model="localCustomProxy"
                size="small"
                placeholder="例如：http://127.0.0.1:7890"
                clearable
              />
            </div>

            <div class="flex justify-end">
              <el-button size="small" type="primary" plain @click="saveProxySettings">
                保存网络设置
              </el-button>
            </div>
          </div>
        </div>
      </section>
    </div>
  </el-dialog>
</template>
