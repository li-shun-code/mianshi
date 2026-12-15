<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import {
  Cpu,
  Hide,
  Refresh,
  Setting,
  View,
} from '@element-plus/icons-vue';
import AiSettingsView from '../views/AiSettingsView.vue';
import type { UpdateCheckResult } from '../api/tauri';
import {
  STEALTH_WORD_PAIRS,
  useStealthStore,
  type UpdateProxyMode,
} from '../utils/stealthStore';

export type SettingsTabKey = 'model' | 'stealth' | 'update';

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
  stealthMode,
  setStealthMode,
  updateProxyMode,
  updateCustomProxy,
  setUpdateProxyConfig,
} = useStealthStore();

const localProxyMode = ref<UpdateProxyMode>(updateProxyMode.value);
const localCustomProxy = ref<string>(updateCustomProxy.value);

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      localProxyMode.value = updateProxyMode.value;
      localCustomProxy.value = updateCustomProxy.value;
    }
  },
);

function handleStealthChange(val: boolean | string | number) {
  const enabled = Boolean(val);
  setStealthMode(enabled);
  ElMessage.success(enabled ? '已开启隐身模式，界面敏感词已自动伪装' : '已关闭隐身模式，恢复标准文案');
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
  { key: 'stealth', label: '隐身模式', desc: '职场文案伪装与快捷键' },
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

        <!-- Tab 2: 隐身模式 -->
        <div v-else-if="activeTab === 'stealth'" class="space-y-4">
          <div class="rounded-2xl border border-slate-200/80 bg-slate-50/60 p-5 flex items-center justify-between gap-4">
            <div class="space-y-1">
              <div class="flex items-center gap-2">
                <el-icon :size="18" class="text-blue-600">
                  <Hide v-if="stealthMode" />
                  <View v-else />
                </el-icon>
                <span class="text-sm font-bold text-slate-900">开启职场隐身模式</span>
                <el-tag v-if="stealthMode" size="small" type="success" effect="light" round>已开启</el-tag>
              </div>
              <p class="text-xs text-slate-500 leading-relaxed">
                开启后，侧边栏导航、页面标题与操作按钮中的「面试 / 简历 / 求职 / 刷题」等敏感字眼会自动替换为日常研发中性词，保留全部功能正常使用。
              </p>
              <div class="text-[11px] text-blue-700 bg-blue-50/80 border border-blue-100 rounded-lg px-2.5 py-1 inline-flex items-center gap-1.5 mt-1">
                <span>快捷秒切：</span>
                <kbd class="px-1.5 py-0.5 rounded bg-white border border-blue-200 font-mono text-[10px] text-slate-700">Ctrl</kbd>
                <span>+</span>
                <kbd class="px-1.5 py-0.5 rounded bg-white border border-blue-200 font-mono text-[10px] text-slate-700">Shift</kbd>
                <span>+</span>
                <kbd class="px-1.5 py-0.5 rounded bg-white border border-blue-200 font-mono text-[10px] text-slate-700">H</kbd>
              </div>
            </div>
            <el-switch
              :model-value="stealthMode"
              size="large"
              @change="handleStealthChange"
            />
          </div>

          <div class="rounded-2xl border border-slate-200/80 bg-white p-4 space-y-3">
            <div class="flex items-center justify-between">
              <h3 class="text-xs font-bold text-slate-800">文案伪装映射预览</h3>
              <span class="text-[11px] text-slate-400">开启隐身模式后即时生效</span>
            </div>
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-2">
              <div
                v-for="pair in STEALTH_WORD_PAIRS.slice(0, 12)"
                :key="pair.normal"
                class="flex items-center justify-between rounded-xl bg-slate-50/80 border border-slate-100 px-3 py-2 text-xs"
              >
                <span class="text-slate-500">{{ pair.normal }}</span>
                <span class="text-slate-300">→</span>
                <span class="font-semibold text-blue-700">{{ pair.stealth }}</span>
              </div>
            </div>
          </div>
        </div>

        <!-- Tab 3: 版本与在线更新 -->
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
