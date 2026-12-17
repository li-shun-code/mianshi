<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { ElMessage } from 'element-plus';
import { ArrowDown, Check, Cpu, Refresh, Search, Setting } from '@element-plus/icons-vue';
import { useAiProviderStore } from '../utils/aiProviderStore';
import type { AiProviderView } from '../api/tauri';
import {
  CONTEXT_WINDOW_PRESETS,
  THINKING_LEVEL_OPTIONS,
  formatContextWindowLabel,
  getEffectiveModelCapability,
  resetModelCapabilityOverride,
  saveModelCapabilityOverride,
  type ThinkingLevel,
} from '../utils/modelCapabilitiesStore';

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
  supportsModelPicker,
} = useAiProviderStore();
const customModelInput = ref('');

const popoverVisible = ref(false);
const switching = ref(false);
const expandedApiProviderId = ref<number | null>(null);
const modelKeyword = ref('');
const capTick = ref(0);

// 内联模型能力编辑器状态
const editingCap = ref<{
  providerId: number;
  modelName: string;
  label: string;
} | null>(null);
const capDraft = ref({
  contextWindow: 128000,
  maxOutputTokens: 8192,
  supportsVision: false,
  supportsThinking: false,
  thinkingLevel: 'off' as ThinkingLevel,
});

function bumpCapTick() {
  capTick.value += 1;
}

const activeCap = computed(() => {
  void capTick.value;
  const p = activeProvider.value;
  return getEffectiveModelCapability(p?.id ?? null, p?.modelName || p?.providerType || '');
});

function getCapFor(providerId: number, modelName: string) {
  void capTick.value;
  return getEffectiveModelCapability(providerId, modelName);
}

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

function openCapEditor(providerId: number, modelName: string, label: string) {
  const resolvedModel = modelName.trim() || 'default';
  const cap = getEffectiveModelCapability(providerId, resolvedModel);
  editingCap.value = { providerId, modelName: resolvedModel, label };
  capDraft.value = {
    contextWindow: cap.contextWindow,
    maxOutputTokens: cap.maxOutputTokens ?? 8192,
    supportsVision: cap.supportsVision,
    supportsThinking: cap.supportsThinking,
    thinkingLevel: cap.supportsThinking ? (cap.thinkingLevel === 'off' ? 'medium' : cap.thinkingLevel) : 'off',
  };
}

function saveCapEditor() {
  if (!editingCap.value) return;
  saveModelCapabilityOverride(editingCap.value.providerId, editingCap.value.modelName, {
    contextWindow: Number(capDraft.value.contextWindow) || 32000,
    maxOutputTokens: Number(capDraft.value.maxOutputTokens) || 4096,
    supportsVision: capDraft.value.supportsVision,
    supportsThinking: capDraft.value.supportsThinking,
    thinkingLevel: capDraft.value.supportsThinking ? capDraft.value.thinkingLevel : 'off',
  });
  bumpCapTick();
  ElMessage.success(`已保存「${editingCap.value.label}」模型能力配置`);
  editingCap.value = null;
}

function resetCapEditor() {
  if (!editingCap.value) return;
  resetModelCapabilityOverride(editingCap.value.providerId, editingCap.value.modelName);
  const preset = getEffectiveModelCapability(editingCap.value.providerId, editingCap.value.modelName);
  capDraft.value = {
    contextWindow: preset.contextWindow,
    maxOutputTokens: preset.maxOutputTokens ?? 8192,
    supportsVision: preset.supportsVision,
    supportsThinking: preset.supportsThinking,
    thinkingLevel: preset.thinkingLevel,
  };
  bumpCapTick();
  ElMessage.success('已恢复该模型的默认预设能力');
}

async function onPopoverShow() {
  modelKeyword.value = '';
  editingCap.value = null;
  try {
    await refreshProviders();
    const cur = activeProvider.value;
    if (cur && supportsModelPicker(cur.providerType)) {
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


async function handleApplyCustomModel(p: AiProviderView) {
  const custom = customModelInput.value.trim();
  if (!custom) return;
  customModelInput.value = '';
  await handleSelectModel(p, custom);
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
  void ensureProvidersLoaded().catch(() => {});
  window.addEventListener('devnote:model-capabilities-updated', bumpCapTick);
});

onBeforeUnmount(() => {
  window.removeEventListener('devnote:model-capabilities-updated', bumpCapTick);
});
</script>

<template>
  <el-popover
    v-model:visible="popoverVisible"
    :placement="placement"
    :width="350"
    trigger="click"
    :disabled="disabled"
    popper-class="!p-0 !rounded-2xl !border-slate-200/90 !shadow-xl overflow-hidden"
    @show="onPopoverShow"
  >
    <template #reference>
      <button
        type="button"
        :disabled="disabled"
        class="inline-flex items-center gap-1.5 h-7 px-2.5 rounded-full border text-[11px] font-medium transition cursor-pointer max-w-[250px] disabled:opacity-50 disabled:cursor-not-allowed"
        :class="
          activeProvider
            ? 'bg-white border-slate-200/90 text-slate-700 hover:border-[#336699]/50 hover:text-[#1F2937] hover:bg-slate-50'
            : 'bg-amber-50 border-amber-200 text-amber-700 hover:bg-amber-100/70'
        "
        :title="
          activeProvider
            ? `当前引擎：${activeProvider.name}${activeProvider.modelName ? ' · ' + activeProvider.modelName : ''}（上下文 ${formatContextWindowLabel(activeCap.contextWindow)}${activeCap.supportsVision ? ' · 视觉' : ''}${activeCap.supportsThinking ? ' · 思考' : ''}）`
            : '尚未配置 AI 引擎'
        "
      >
        <span
          class="w-1.5 h-1.5 rounded-full shrink-0"
          :class="activeProvider ? 'bg-emerald-500' : 'bg-amber-500'"
        />
        <span class="truncate">{{ triggerLabel }}</span>
        <span
          v-if="activeProvider"
          class="hidden sm:inline-block px-1 py-0.2 rounded bg-slate-100 text-[10px] font-mono text-slate-500 shrink-0"
        >
          {{ formatContextWindowLabel(activeCap.contextWindow) }}
        </span>
        <ArrowDown class="w-3 h-3 shrink-0 opacity-60" />
      </button>
    </template>

    <div class="bg-white">
      <div class="px-3.5 py-2.5 border-b border-slate-100 flex items-center justify-between">
        <div class="flex items-center gap-1.5 text-xs font-semibold text-[#1F2937]">
          <Cpu class="w-3.5 h-3.5 text-[#336699]" />
          <span>{{ editingCap ? '配置模型能力' : '无感热切换引擎与能力' }}</span>
        </div>
        <button
          v-if="editingCap"
          type="button"
          class="text-[11px] text-[#336699] hover:underline cursor-pointer"
          @click="editingCap = null"
        >
          返回列表
        </button>
        <span v-else class="text-[10px] text-slate-400">按模型独立配置上下文/视觉/思考</span>
      </div>

      <!-- 内联单模型能力配置表单 -->
      <div v-if="editingCap" class="p-3.5 space-y-3 text-xs">
        <div class="rounded-lg bg-slate-50 border border-slate-200/80 px-2.5 py-2">
          <div class="text-[11px] text-slate-500">当前配置模型</div>
          <div class="font-mono font-semibold text-slate-800 truncate mt-0.5">{{ editingCap.label }}</div>
        </div>

        <div class="space-y-1.5">
          <label class="block text-[11px] font-medium text-slate-600">上下文窗口上限（Tokens）</label>
          <div class="flex flex-wrap gap-1 mb-1">
            <button
              v-for="preset in CONTEXT_WINDOW_PRESETS"
              :key="preset.value"
              type="button"
              class="px-2 py-0.5 rounded-md border text-[11px] font-mono transition cursor-pointer"
              :class="
                capDraft.contextWindow === preset.value
                  ? 'bg-[#336699] text-white border-[#336699]'
                  : 'bg-white text-slate-600 border-slate-200 hover:border-slate-300'
              "
              @click="capDraft.contextWindow = preset.value"
            >
              {{ preset.label }}
            </button>
          </div>
          <el-input-number
            v-model="capDraft.contextWindow"
            :min="4096"
            :max="2000000"
            :step="8192"
            size="small"
            class="w-full"
          />
        </div>

        <div class="space-y-1">
          <label class="block text-[11px] font-medium text-slate-600">最大输出 Tokens</label>
          <el-input-number
            v-model="capDraft.maxOutputTokens"
            :min="1024"
            :max="128000"
            :step="1024"
            size="small"
            class="w-full"
          />
        </div>

        <div class="grid grid-cols-2 gap-2 pt-0.5">
          <div class="rounded-lg border border-slate-200/80 px-2.5 py-2 flex items-center justify-between">
            <span class="text-[11px] font-medium text-slate-700">支持图片视觉</span>
            <el-switch v-model="capDraft.supportsVision" size="small" />
          </div>
          <div class="rounded-lg border border-slate-200/80 px-2.5 py-2 flex items-center justify-between">
            <span class="text-[11px] font-medium text-slate-700">支持深度思考</span>
            <el-switch
              v-model="capDraft.supportsThinking"
              size="small"
              @change="(val: string | number | boolean) => { if (val && capDraft.thinkingLevel === 'off') capDraft.thinkingLevel = 'medium'; }"
            />
          </div>
        </div>

        <div v-if="capDraft.supportsThinking" class="space-y-1">
          <label class="block text-[11px] font-medium text-slate-600">默认思考等级（reasoning_effort）</label>
          <div class="grid grid-cols-4 gap-1">
            <button
              v-for="opt in THINKING_LEVEL_OPTIONS"
              :key="opt.value"
              type="button"
              class="px-2 py-1 rounded-md border text-[11px] font-medium transition cursor-pointer"
              :class="
                capDraft.thinkingLevel === opt.value
                  ? 'bg-[#336699] text-white border-[#336699]'
                  : 'bg-white text-slate-600 border-slate-200 hover:bg-slate-50'
              "
              @click="capDraft.thinkingLevel = opt.value"
            >
              {{ opt.label }}
            </button>
          </div>
        </div>

        <div class="pt-2 border-t border-slate-100 flex items-center justify-between gap-2">
          <button
            type="button"
            class="text-[11px] text-slate-500 hover:text-slate-800 cursor-pointer"
            @click="resetCapEditor"
          >
            恢复预设
          </button>
          <div class="flex items-center gap-1.5">
            <el-button size="small" @click="editingCap = null">取消</el-button>
            <el-button size="small" type="primary" @click="saveCapEditor">保存能力</el-button>
          </div>
        </div>
      </div>

      <div v-else-if="providers.length === 0" class="p-5 text-center text-xs text-slate-500">
        尚未配置 AI 引擎，请前往左下角「设置」接入 Claude / Codex / Pi 或 API。
      </div>

      <div v-else class="max-h-[360px] overflow-y-auto p-2 space-y-1.5">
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
              <!-- 能力徽标 -->
              <div class="flex flex-wrap items-center gap-1 mt-1">
                <span class="px-1.5 py-0.2 rounded bg-slate-100 text-[10px] font-mono text-slate-600">
                  {{ formatContextWindowLabel(getCapFor(p.id, p.modelName || p.providerType).contextWindow) }}
                </span>
                <span
                  v-if="getCapFor(p.id, p.modelName || p.providerType).supportsVision"
                  class="px-1.5 py-0.2 rounded bg-emerald-50 text-[10px] text-emerald-700 border border-emerald-200/70"
                >
                  视觉
                </span>
                <span
                  v-if="getCapFor(p.id, p.modelName || p.providerType).supportsThinking"
                  class="px-1.5 py-0.2 rounded bg-sky-50 text-[10px] text-[#336699] border border-sky-200/80"
                >
                  思考
                </span>
              </div>
            </button>

            <div class="flex items-center gap-1 shrink-0">
              <button
                type="button"
                class="w-7 h-7 rounded-lg border border-slate-200/90 bg-white text-slate-500 hover:text-[#336699] hover:border-[#336699]/40 flex items-center justify-center transition cursor-pointer"
                title="配置该模型的上下文/图片/思考能力"
                @click.stop="openCapEditor(p.id, p.modelName || p.providerType, p.modelName ? `${p.name} · ${p.modelName}` : p.name)"
              >
                <Setting class="w-3.5 h-3.5" />
              </button>

              <button
                v-if="supportsModelPicker(p.providerType)"
                type="button"
                class="px-2 py-1 rounded-lg text-[11px] font-medium transition cursor-pointer flex items-center gap-1"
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
          </div>

          <!-- OpenAI 兼容 API 的在线模型列表子面板 -->
          <div
            v-if="supportsModelPicker(p.providerType) && expandedApiProviderId === p.id"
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

            <div class="flex items-center gap-1.5">
              <input
                v-model="customModelInput"
                type="text"
                placeholder="手动输入任意模型 ID（如 claude-opus-4-6 / gpt-5.3-codex）"
                class="flex-1 h-7 px-2 rounded-lg border border-slate-200 bg-white text-[11px] font-mono text-slate-700 outline-none focus:border-[#336699]"
                @keyup.enter.stop="handleApplyCustomModel(p)"
              />
              <button
                type="button"
                class="h-7 px-2.5 rounded-lg bg-[#336699] text-white text-[11px] font-medium hover:bg-[#2a5580] disabled:opacity-40 cursor-pointer shrink-0"
                :disabled="!customModelInput.trim() || switching"
                @click.stop="handleApplyCustomModel(p)"
              >
                应用
              </button>
            </div>

            <div v-if="loadingModelsByProvider[p.id]" class="py-3 text-center text-[11px] text-slate-500">
              正在从接口拉取可用模型列表...
            </div>
            <div v-else-if="filteredModels(p.id).length === 0" class="py-2 text-center text-[11px] text-slate-400">
              暂无匹配模型，可点右侧刷新拉取
            </div>
            <div v-else class="max-h-44 overflow-y-auto space-y-0.5 pr-0.5">
              <div
                v-for="m in filteredModels(p.id)"
                :key="m"
                class="flex items-center gap-1 rounded-lg transition"
                :class="
                  p.active && p.modelName === m
                    ? 'bg-[#336699] text-white'
                    : 'text-slate-700 hover:bg-white'
                "
              >
                <button
                  type="button"
                  class="flex-1 min-w-0 px-2 py-1.5 text-left text-[11px] font-mono flex items-center justify-between gap-1.5 cursor-pointer"
                  :class="p.active && p.modelName === m ? 'font-semibold' : ''"
                  @click.stop="handleSelectModel(p, m)"
                >
                  <span class="truncate">{{ m }}</span>
                  <span class="inline-flex items-center gap-1 shrink-0 text-[9.5px]">
                    <span
                      class="px-1 rounded"
                      :class="p.active && p.modelName === m ? 'bg-white/20 text-white' : 'bg-slate-100 text-slate-500'"
                    >
                      {{ formatContextWindowLabel(getCapFor(p.id, m).contextWindow) }}
                    </span>
                    <span v-if="getCapFor(p.id, m).supportsVision" title="支持视觉">图</span>
                    <span v-if="getCapFor(p.id, m).supportsThinking" title="支持思考">思</span>
                    <Check v-if="p.active && p.modelName === m" class="w-3 h-3 shrink-0" />
                  </span>
                </button>
                <button
                  type="button"
                  class="w-6 h-6 mr-1 rounded flex items-center justify-center shrink-0 transition cursor-pointer"
                  :class="
                    p.active && p.modelName === m
                      ? 'text-white/80 hover:text-white hover:bg-white/15'
                      : 'text-slate-400 hover:text-[#336699] hover:bg-slate-100'
                  "
                  title="配置此模型能力"
                  @click.stop="openCapEditor(p.id, m, `${p.name} · ${m}`)"
                >
                  <Setting class="w-3 h-3" />
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </el-popover>
</template>
