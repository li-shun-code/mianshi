<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { ElMessage } from 'element-plus';
import { ArrowDown, Check, Cpu, Refresh, Search } from '@element-plus/icons-vue';
import { useAiProviderStore } from '../utils/aiProviderStore';
import type { AiProviderView } from '../api/tauri';

const props = withDefaults(
  defineProps<{
    disabled?: boolean;
    placement?: 'top-start' | 'top-end' | 'bottom-start' | 'bottom-end';
    compact?: boolean;
  }>(),
  {
    disabled: false,
    placement: 'top-start',
    compact: false,
  },
);

const emit = defineEmits<{
  (
    e: 'engine-switched',
    payload: { fromName: string; toName: string; providerId: number; modelName?: string },
  ): void;
}>();

const {
  providers,
  activeProvider,
  modelsByProvider,
  loadingModelsByProvider,
  ensureProvidersLoaded,
  refreshProviders,
  fetchModelsForProvider,
  switchProviderOrModel,
} = useAiProviderStore();

const popoverVisible = ref(false);
const switching = ref(false);
const expandedApiProviderId = ref<number | null>(null);
const modelKeyword = ref('');

const triggerLabel = computed(() => {
  const p = activeProvider.value;
  if (!p) return '未配置模型';
  if (p.modelName?.trim()) {
    return props.compact ? p.modelName.trim() : `${p.name} · ${p.modelName.trim()}`;
  }
  return p.name;
});

function typeLabel(t: string): string {
  const m: Record<string, string> = {
    openai_api: 'API',
    claude_code: 'Claude',
    codex: 'Codex',
    pi: 'Pi',
    custom_cli: 'CLI',
  };
  return m[t] || t;
}

function filteredModels(providerId: number): string[] {
  const all = modelsByProvider[providerId] || [];
  const kw = modelKeyword.value.trim().toLowerCase();
  if (!kw) return all;
  return all.filter((m) => m.toLowerCase().includes(kw));
}

async function onPopoverShow() {
  modelKeyword.value = '';
  try {
    await refreshProviders();
    const cur = activeProvider.value;
    if (cur && cur.providerType === 'openai_api') {
      expandedApiProviderId.value = cur.id;
      void fetchModelsForProvider(cur.id, false).catch(() => {});
    }
  } catch {
    // ignore
  }
}

async function handleSelectProvider(p: AiProviderView) {
  if (switching.value || props.disabled) return;
  const fromName = triggerLabel.value;
  switching.value = true;
  try {
    await switchProviderOrModel(p.id);
    const toName = p.modelName ? `${p.name} · ${p.modelName}` : p.name;
    if (fromName !== toName) {
      emit('engine-switched', { fromName, toName, providerId: p.id, modelName: p.modelName || undefined });
    }
    ElMessage.success(`已无感切换引擎：${toName}`);
    popoverVisible.value = false;
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    switching.value = false;
  }
}

async function handleSelectModel(p: AiProviderView, modelName: string) {
  if (switching.value || props.disabled) return;
  const fromName = triggerLabel.value;
  switching.value = true;
  try {
    await switchProviderOrModel(p.id, modelName);
    const toName = `${p.name} · ${modelName}`;
    if (fromName !== toName) {
      emit('engine-switched', { fromName, toName, providerId: p.id, modelName });
    }
    ElMessage.success(`已无感切换模型：${toName}`);
    popoverVisible.value = false;
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    switching.value = false;
  }
}

async function toggleProviderModels(p: AiProviderView, force = false) {
  if (expandedApiProviderId.value === p.id && !force) {
    expandedApiProviderId.value = null;
    return;
  }
  expandedApiProviderId.value = p.id;
  modelKeyword.value = '';
  try {
    const list = await fetchModelsForProvider(p.id, force);
    if (force) {
      ElMessage.success(`已获取 ${list.length} 个可用模型`);
    }
  } catch (e: unknown) {
    ElMessage.error(String(e));
  }
}

onMounted(() => {
  void ensureProvidersLoaded();
});
</script>

<template>
  <el-popover
    v-model:visible="popoverVisible"
    :placement="placement"
    :width="310"
    trigger="click"
    :disabled="disabled"
    popper-class="!p-0 !rounded-2xl !border-slate-200/90 !shadow-xl overflow-hidden"
    @show="onPopoverShow"
  >
    <template #reference>
      <button
        type="button"
        :disabled="disabled"
        class="inline-flex items-center gap-1.5 h-7 px-2.5 rounded-full border text-[11px] font-medium transition cursor-pointer max-w-[210px] disabled:opacity-50 disabled:cursor-not-allowed"
        :class="
          activeProvider
            ? 'bg-white border-slate-200/90 text-slate-700 hover:border-[#336699]/50 hover:text-[#1F2937] hover:bg-slate-50'
            : 'bg-amber-50 border-amber-200 text-amber-700 hover:bg-amber-100/70'
        "
        :title="activeProvider ? `当前引擎：${activeProvider.name}${activeProvider.modelName ? ' · ' + activeProvider.modelName : ''}（点击无感热切换）` : '尚未配置 AI 引擎'"
      >
        <span
          class="w-1.5 h-1.5 rounded-full shrink-0"
          :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'"
        />
        <span class="truncate">{{ triggerLabel }}</span>
        <ArrowDown class="w-3 h-3 shrink-0 opacity-60" />
      </button>
    </template>

    <div class="bg-white">
      <div class="px-3.5 py-2.5 border-b border-slate-100 flex items-center justify-between">
        <div class="flex items-center gap-1.5 text-xs font-semibold text-[#1F2937]">
          <Cpu class="w-3.5 h-3.5 text-[#336699]" />
          <span>无感热切换引擎</span>
        </div>
        <span class="text-[10px] text-slate-400">自动交接上下文</span>
      </div>

      <div v-if="providers.length === 0" class="p-5 text-center text-xs text-slate-500">
        尚未配置 AI 引擎，请前往左下角「设置」接入 Claude / Codex / Pi 或 API。
      </div>

      <div v-else class="max-h-[340px] overflow-y-auto p-2 space-y-1.5">
        <div
          v-for="p in providers"
          :key="p.id"
          class="rounded-xl border transition overflow-hidden"
          :class="p.active ? 'border-[#336699]/40 bg-[#F7F8FA]' : 'border-slate-100 bg-white hover:border-slate-200'"
        >
          <div class="px-2.5 py-2 flex items-center justify-between gap-2">
            <button
              type="button"
              class="min-w-0 flex-1 text-left cursor-pointer"
              :disabled="switching"
              @click="handleSelectProvider(p)"
            >
              <div class="flex items-center gap-1.5">
                <span class="text-xs font-semibold truncate text-[#1F2937]">
                  {{ p.name }}
                </span>
                <span class="px-1.5 py-0.2 rounded text-[10px] bg-slate-100 text-slate-500 shrink-0">
                  {{ typeLabel(p.providerType) }}
                </span>
                <Check v-if="p.active" class="w-3.5 h-3.5 text-[#336699] shrink-0" />
              </div>
              <div class="text-[11px] font-mono text-slate-500 truncate mt-0.5">
                {{ p.modelName ? `ID: ${p.modelName}` : '使用 CLI 默认模型' }}
              </div>
            </button>

            <button
              v-if="p.providerType === 'openai_api'"
              type="button"
              class="shrink-0 px-2 py-1 rounded-lg text-[11px] font-medium transition cursor-pointer flex items-center gap-1"
              :class="
                expandedApiProviderId === p.id
                  ? 'bg-[#336699] text-white'
                  : 'bg-slate-100 text-slate-600 hover:bg-slate-200/70 hover:text-[#1F2937]'
              "
              @click.stop="toggleProviderModels(p, false)"
            >
              <span>模型</span>
              <ArrowDown
                class="w-3 h-3 transition-transform"
                :class="expandedApiProviderId === p.id ? 'rotate-180' : ''"
              />
            </button>
          </div>

          <!-- OpenAI 兼容 API 的在线模型列表子面板 -->
          <div
            v-if="p.providerType === 'openai_api' && expandedApiProviderId === p.id"
            class="px-2.5 pb-2.5 pt-1.5 border-t border-slate-100 bg-slate-50/70 space-y-2"
          >
            <div class="flex items-center gap-1.5">
              <div class="relative flex-1">
                <Search class="w-3 h-3 text-slate-400 absolute left-2 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  v-model="modelKeyword"
                  type="text"
                  placeholder="筛选模型..."
                  class="w-full h-7 pl-6 pr-2 rounded-lg border border-slate-200 bg-white text-[11px] text-slate-700 outline-none focus:border-[#336699]"
                />
              </div>
              <button
                type="button"
                class="h-7 w-7 rounded-lg border border-slate-200 bg-white hover:border-[#336699]/50 hover:text-[#336699] flex items-center justify-center text-slate-500 cursor-pointer shrink-0"
                title="重新拉取模型列表"
                :disabled="loadingModelsByProvider[p.id]"
                @click.stop="toggleProviderModels(p, true)"
              >
                <Refresh class="w-3.5 h-3.5" :class="{ 'animate-spin': loadingModelsByProvider[p.id] }" />
              </button>
            </div>

            <div v-if="loadingModelsByProvider[p.id]" class="py-3 text-center text-[11px] text-slate-500">
              正在从接口拉取可用模型列表...
            </div>
            <div v-else-if="filteredModels(p.id).length === 0" class="py-2 text-center text-[11px] text-slate-400">
              暂无匹配模型，可点右侧刷新拉取
            </div>
            <div v-else class="max-h-40 overflow-y-auto space-y-0.5 pr-0.5">
              <button
                v-for="m in filteredModels(p.id)"
                :key="m"
                type="button"
                class="w-full px-2 py-1.5 rounded-lg text-left text-[11px] font-mono flex items-center justify-between gap-2 transition cursor-pointer"
                :class="
                  p.active && p.modelName === m
                    ? 'bg-[#336699] text-white font-semibold'
                    : 'text-slate-700 hover:bg-white hover:text-[#1F2937]'
                "
                @click.stop="handleSelectModel(p, m)"
              >
                <span class="truncate">{{ m }}</span>
                <Check v-if="p.active && p.modelName === m" class="w-3 h-3 shrink-0" />
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </el-popover>
</template>
