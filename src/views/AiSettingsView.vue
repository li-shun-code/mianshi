<script setup lang="ts">
import { onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  Check,
  Connection,
  Lock,
  Monitor,
  Plus,
  Refresh,
} from '@element-plus/icons-vue';
import {
  tauriApi,
  type AiProviderView,
  type LocalCliStatus,
  type ProviderTestResult,
} from '../api/tauri';
import { useAiProviderStore } from '../utils/aiProviderStore';
import {
  CONTEXT_WINDOW_PRESETS,
  THINKING_LEVEL_OPTIONS,
  formatContextWindowLabel,
  getEffectiveModelCapability,
  resetModelCapabilityOverride,
  saveModelCapabilityOverride,
  type ThinkingLevel,
} from '../utils/modelCapabilitiesStore';

const props = defineProps<{ embedded?: boolean }>();
const emit = defineEmits<{ (e: 'updated'): void }>();

const { refreshProviders: syncGlobalProviders } = useAiProviderStore();

const loadingProviders = ref(true);
const scanning = ref(false);
const providers = ref<AiProviderView[]>([]);
const localClis = ref<LocalCliStatus[]>([]);
const testingId = ref<number | null>(null);

const dialogVisible = ref(false);
const saving = ref(false);
const testingForm = ref(false);
const formTestResult = ref<ProviderTestResult | null>(null);
const fetchedModels = ref<string[]>([]);
const fetchingModels = ref(false);
const fetchModelsHint = ref('');

const form = ref({
  id: null as number | null,
  name: '',
  providerType: 'openai_api' as AiProviderView['providerType'],
  baseUrl: 'https://api.openai.com/v1',
  apiKey: '',
  apiKeyMasked: '',
  modelName: '',
  cliCommand: '',
  cliArgs: '',
  workingDir: '',
  timeoutSeconds: 120,
  active: true,
});

const capForm = ref({
  contextWindow: 128000,
  maxOutputTokens: 8192,
  supportsVision: true,
  supportsThinking: false,
  thinkingLevel: 'off' as ThinkingLevel,
});

function syncCapFormFromCurrentModel() {
  const modelKey = form.value.modelName.trim() || form.value.providerType;
  const cap = getEffectiveModelCapability(form.value.id, modelKey);
  capForm.value = {
    contextWindow: cap.contextWindow,
    maxOutputTokens: cap.maxOutputTokens ?? 8192,
    supportsVision: cap.supportsVision,
    supportsThinking: cap.supportsThinking,
    thinkingLevel: cap.supportsThinking ? (cap.thinkingLevel === 'off' ? 'medium' : cap.thinkingLevel) : 'off',
  };
}

function resetCapFormToPreset() {
  const modelKey = form.value.modelName.trim() || form.value.providerType;
  if (form.value.id != null) {
    resetModelCapabilityOverride(form.value.id, modelKey);
  }
  const cap = getEffectiveModelCapability(null, modelKey);
  capForm.value = {
    contextWindow: cap.contextWindow,
    maxOutputTokens: cap.maxOutputTokens ?? 8192,
    supportsVision: cap.supportsVision,
    supportsThinking: cap.supportsThinking,
    thinkingLevel: cap.thinkingLevel,
  };
  ElMessage.success('已恢复该模型的默认能力预设');
}

watch(
  () => [form.value.modelName, form.value.providerType],
  () => {
    if (dialogVisible.value) {
      syncCapFormFromCurrentModel();
    }
  },
);

const providerTypeOptions = [
  { value: 'claude_code', label: 'Claude Code（本地 CLI）' },
  { value: 'codex', label: 'OpenAI Codex（本地 CLI）' },
  { value: 'pi', label: 'Pi Coding Agent（本地 CLI）' },
  { value: 'custom_cli', label: '其他自定义本地 CLI' },
  { value: 'openai_api', label: '自定义 OpenAI 兼容 API（AES-256-GCM 加密）' },
];

async function loadProviders() {
  loadingProviders.value = true;
  try {
    providers.value = await syncGlobalProviders();
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    loadingProviders.value = false;
  }
}

async function rescanClis(silent = false) {
  if (scanning.value) return;
  scanning.value = true;
  try {
    localClis.value = await tauriApi.detectLocalClis();
    if (!silent) {
      ElMessage.success('已完成本机 CLI 环境扫描');
    }
  } catch (e: unknown) {
    if (!silent) ElMessage.error(String(e));
  } finally {
    scanning.value = false;
  }
}

async function fetchFormModels(silent = false): Promise<string[]> {
  if (form.value.providerType !== 'openai_api') return [];
  if (!form.value.baseUrl.trim()) {
    if (!silent) ElMessage.warning('请先填写 API Base URL');
    return [];
  }
  if (!form.value.id && !form.value.apiKey.trim()) {
    if (!silent) ElMessage.warning('请先填写 API Key');
    return [];
  }
  fetchingModels.value = true;
  fetchModelsHint.value = '';
  try {
    const list = await tauriApi.fetchAiProviderModels({
      id: form.value.id,
      baseUrl: form.value.baseUrl.trim(),
      apiKey: form.value.apiKey.trim(),
      timeoutSeconds: form.value.timeoutSeconds,
    });
    fetchedModels.value = list;
    if (list.length > 0) {
      if (!form.value.modelName.trim()) {
        form.value.modelName = list[0];
      }
      fetchModelsHint.value = `已自动获取 ${list.length} 个模型${form.value.modelName ? `，当前选用：${form.value.modelName}` : ''}`;
      if (!silent) {
        ElMessage.success(`已获取 ${list.length} 个可用模型`);
      }
    }
    return list;
  } catch (e: unknown) {
    fetchModelsHint.value = '';
    if (!silent) ElMessage.error(String(e));
    return [];
  } finally {
    fetchingModels.value = false;
  }
}

function handleApiCredentialBlur() {
  if (
    form.value.providerType === 'openai_api' &&
    form.value.baseUrl.trim() &&
    (form.value.apiKey.trim() || form.value.id) &&
    fetchedModels.value.length === 0 &&
    !fetchingModels.value
  ) {
    void fetchFormModels(true);
  }
}

function openCreate(presetType: AiProviderView['providerType'] = 'openai_api', cli?: LocalCliStatus) {
  formTestResult.value = null;
  fetchedModels.value = [];
  fetchModelsHint.value = '';
  const isApi = presetType === 'openai_api';
  form.value = {
    id: null,
    name: cli ? cli.label : isApi ? '自定义文本大模型' : '本地 AI CLI',
    providerType: presetType,
    baseUrl: isApi ? 'https://api.openai.com/v1' : '',
    apiKey: '',
    apiKeyMasked: '',
    modelName: '',
    cliCommand: cli?.resolvedPath || (isApi ? '' : cli?.command || ''),
    cliArgs: '',
    workingDir: '',
    timeoutSeconds: isApi ? 120 : 300,
    active: true,
  };
  syncCapFormFromCurrentModel();
  dialogVisible.value = true;
}

function openEdit(item: AiProviderView) {
  formTestResult.value = null;
  fetchedModels.value = [];
  fetchModelsHint.value = '';
  form.value = {
    id: item.id,
    name: item.name,
    providerType: item.providerType,
    baseUrl: item.baseUrl,
    apiKey: '',
    apiKeyMasked: item.apiKeyMasked,
    modelName: item.modelName,
    cliCommand: item.cliCommand,
    cliArgs: item.cliArgs,
    workingDir: item.workingDir,
    timeoutSeconds: item.timeoutSeconds || (item.providerType === 'openai_api' ? 120 : 300),
    active: item.active,
  };
  syncCapFormFromCurrentModel();
  dialogVisible.value = true;
  if (item.providerType === 'openai_api') {
    void fetchFormModels(true);
  }
}

async function saveForm() {
  if (!form.value.name.trim()) {
    ElMessage.warning('请填写配置名称');
    return;
  }
  if (form.value.providerType === 'openai_api') {
    if (!form.value.baseUrl.trim()) {
      ElMessage.warning('请填写 API Base URL');
      return;
    }
    if (!form.value.id && !form.value.apiKey.trim()) {
      ElMessage.warning('新建自定义 API 配置必须填写 API Key');
      return;
    }
    if (!form.value.modelName.trim()) {
      const list = await fetchFormModels(true);
      if (list.length > 0) {
        form.value.modelName = list[0];
      } else {
        ElMessage.warning('未能自动获取模型列表，请手动选择或输入一个模型名称');
        return;
      }
    }
  }
  saving.value = true;
  try {
    const saved = await tauriApi.saveAiProvider({ ...form.value });
    const modelKey = (saved?.modelName || form.value.modelName || form.value.providerType).trim();
    if (saved?.id != null && modelKey) {
      saveModelCapabilityOverride(saved.id, modelKey, {
        contextWindow: Number(capForm.value.contextWindow) || 32000,
        maxOutputTokens: Number(capForm.value.maxOutputTokens) || 4096,
        supportsVision: capForm.value.supportsVision,
        supportsThinking: capForm.value.supportsThinking,
        thinkingLevel: capForm.value.supportsThinking ? capForm.value.thinkingLevel : 'off',
      });
    }
    dialogVisible.value = false;
    await loadProviders();
    emit('updated');
    ElMessage.success('AI 引擎配置与模型能力已保存并生效');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    saving.value = false;
  }
}

async function activate(id: number) {
  try {
    await tauriApi.activateAiProvider(id);
    await loadProviders();
    emit('updated');
    ElMessage.success('已热切换当前 AI 引擎');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  }
}

async function remove(item: AiProviderView) {
  try {
    await ElMessageBox.confirm(`确认删除 AI 引擎配置「${item.name}」吗？删除后无法恢复。`, '删除确认', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteAiProvider(item.id);
    await loadProviders();
    emit('updated');
    ElMessage.success('已删除配置');
  } catch {
    // cancelled
  }
}

async function testSaved(item: AiProviderView) {
  testingId.value = item.id;
  try {
    const res = await tauriApi.testAiProvider({ id: item.id, providerType: item.providerType });
    if (res.success) {
      ElMessage.success(`[${item.name}] ${res.message}（回复：${res.reply}）`);
    } else {
      ElMessage.error(`[${item.name}] ${res.message}`);
    }
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    testingId.value = null;
  }
}

async function testForm() {
  if (form.value.providerType === 'openai_api' && !form.value.modelName.trim()) {
    const list = await fetchFormModels(true);
    if (list.length > 0) {
      form.value.modelName = list[0];
    }
  }
  testingForm.value = true;
  formTestResult.value = null;
  try {
    formTestResult.value = await tauriApi.testAiProvider({ ...form.value });
  } catch (e: unknown) {
    formTestResult.value = { success: false, elapsedMs: 0, reply: '', message: String(e) };
  } finally {
    testingForm.value = false;
  }
}

function typeBadge(t: string): string {
  const m: Record<string, string> = {
    openai_api: '加密 API',
    claude_code: 'Claude Code',
    codex: 'Codex CLI',
    pi: 'Pi Agent',
    custom_cli: '自定义 CLI',
  };
  return m[t] || t;
}

function supportsTrueStream(t: string): boolean {
  return ['openai_api', 'claude_code', 'codex', 'pi'].includes(t);
}

onMounted(() => {
  // 立即加载已保存的引擎，绝不被慢速本机 CLI 探测阻塞
  void loadProviders();
  void rescanClis(true);
});
</script>

<template>
  <div :class="props.embedded ? 'space-y-4' : 'max-w-6xl mx-auto px-6 py-6 space-y-5'">
    <!-- 顶部标题 -->
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div>
        <h1 class="text-xl font-bold text-slate-900 tracking-tight">AI 引擎与本地 CLI 配置中心</h1>
        <p class="text-xs text-slate-500 mt-1">
          纯本地运行：支持接入本机已登录的 <strong>Claude Code / Codex / Pi</strong>，也支持任意 OpenAI 兼容模型（API Key 使用 AES-256-GCM 加密存库）
        </p>
      </div>
      <div class="flex items-center gap-2.5">
        <el-button :icon="Refresh" :loading="scanning" @click="rescanClis(false)">重新检测本机 CLI</el-button>
        <el-button type="primary" :icon="Plus" @click="openCreate('openai_api')">新增模型 / CLI</el-button>
      </div>
    </div>

    <!-- 已保存的 AI 引擎配置列表（优先展示，瞬间渲染） -->
    <div class="app-card p-5">
      <div class="flex items-center justify-between mb-4">
        <div class="flex items-center gap-2">
          <span class="w-1 h-4 rounded-full bg-blue-600" />
          <h2 class="font-bold text-slate-900 text-sm">已配置的 AI 引擎（支持随时热切换）</h2>
        </div>
        <span class="text-xs text-slate-400">共 {{ providers.length }} 个配置</span>
      </div>

      <el-empty
        v-if="!loadingProviders && providers.length === 0"
        description="尚未配置任何 AI 引擎，可在下方一键接入本机 CLI，或点击右上角新增自定义 API 模型"
      />

      <div v-else class="grid grid-cols-1 md:grid-cols-2 gap-4">
        <div
          v-for="item in providers"
          :key="item.id"
          class="rounded-xl border overflow-hidden transition flex flex-col justify-between bg-white"
          :class="item.active ? 'border-blue-400 ring-2 ring-blue-500/15 shadow-sm' : 'border-slate-200/80'"
        >
          <div class="h-1" :class="item.active ? 'bg-gradient-to-r from-blue-600 to-sky-400' : 'bg-slate-100'" />
          <div class="p-4 space-y-3">
            <div class="flex items-start justify-between gap-2">
              <div class="min-w-0">
                <div class="flex items-center gap-2 flex-wrap">
                  <span class="font-bold text-slate-900 text-[15px] truncate">{{ item.name }}</span>
                  <el-tag v-if="item.active" type="primary" size="small" effect="light" round>当前启用</el-tag>
                  <el-tag v-if="supportsTrueStream(item.providerType)" type="success" size="small" effect="plain" round>
                    流式输出
                  </el-tag>
                </div>
                <div class="text-xs font-mono text-slate-500 mt-1 break-all">
                  {{ item.providerType === 'openai_api' ? item.baseUrl : (item.cliCommand || item.providerType) }}
                </div>
              </div>
              <el-tag type="info" size="small" effect="plain">{{ typeBadge(item.providerType) }}</el-tag>
            </div>

            <div class="rounded-lg bg-slate-50 border border-slate-100 px-3 py-2 space-y-1.5 text-xs">
              <div class="flex items-center justify-between">
                <span v-if="item.providerType === 'openai_api'" class="inline-flex items-center gap-1.5 font-mono text-slate-700 truncate">
                  <el-icon class="text-blue-600"><Lock /></el-icon>
                  {{ item.apiKeyMasked }} · ID: {{ item.modelName }}
                </span>
                <span v-else class="inline-flex items-center gap-1.5 font-mono text-slate-700 truncate">
                  <el-icon class="text-blue-600"><Monitor /></el-icon>
                  {{ item.modelName ? `模型 ID: ${item.modelName}` : '使用本地 CLI 默认模型' }}
                </span>
                <span class="text-[11px] text-slate-400 shrink-0 ml-2">{{ item.timeoutSeconds }}s</span>
              </div>
              <div class="flex flex-wrap items-center gap-1.5 text-[11px]">
                <span class="px-1.5 py-0.5 rounded bg-white border border-slate-200 font-mono text-slate-600">
                  上下文 {{ formatContextWindowLabel(getEffectiveModelCapability(item.id, item.modelName || item.providerType).contextWindow) }}
                </span>
                <span
                  v-if="getEffectiveModelCapability(item.id, item.modelName || item.providerType).supportsVision"
                  class="px-1.5 py-0.5 rounded bg-emerald-50 border border-emerald-200/80 text-emerald-700"
                >
                  支持图片视觉
                </span>
                <span
                  v-if="getEffectiveModelCapability(item.id, item.modelName || item.providerType).supportsThinking"
                  class="px-1.5 py-0.5 rounded bg-sky-50 border border-sky-200/80 text-[#336699]"
                >
                  支持思考（{{ getEffectiveModelCapability(item.id, item.modelName || item.providerType).thinkingLevel }}）
                </span>
              </div>
            </div>

            <div class="pt-2 border-t border-slate-100 flex items-center justify-between gap-2">
              <el-button size="small" :icon="Connection" :loading="testingId === item.id" @click="testSaved(item)">
                测试连通性
              </el-button>
              <div class="flex items-center gap-1.5">
                <el-button v-if="!item.active" size="small" type="primary" plain :icon="Check" @click="activate(item.id)">
                  设为启用
                </el-button>
                <el-button size="small" type="primary" text @click="openEdit(item)">编辑</el-button>
                <el-button size="small" type="danger" text @click="remove(item)">删除</el-button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- 本机 AI CLI 自动探测卡片（异步后台探测，不阻塞主内容） -->
    <div class="app-card p-5">
      <div class="flex flex-wrap items-center justify-between gap-2 mb-4">
        <div class="flex items-center gap-2">
          <span class="w-1 h-4 rounded-full bg-sky-500" />
          <h2 class="font-bold text-slate-900 text-sm">本机本地 AI 工具探测（macOS &amp; Windows）</h2>
        </div>
        <span class="text-xs text-slate-400">
          {{ scanning ? '正在后台探测本机 CLI 环境...' : '检测到即可一键免密接入，直接复用本机登录态' }}
        </span>
      </div>

      <div v-if="scanning && localClis.length === 0" class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-3.5">
        <div v-for="i in 4" :key="i" class="rounded-xl border border-slate-100 bg-slate-50/70 p-4 space-y-2.5 animate-pulse">
          <div class="h-4 w-24 bg-slate-200/80 rounded" />
          <div class="h-3 w-full bg-slate-200/60 rounded" />
          <div class="h-7 w-full bg-slate-200/70 rounded-lg mt-3" />
        </div>
      </div>

      <div v-else class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-3.5">
        <div
          v-for="cli in localClis"
          :key="cli.id"
          class="rounded-xl border p-4 flex flex-col justify-between transition"
          :class="cli.installed ? 'border-blue-200/80 bg-blue-50/25' : 'border-slate-200/70 bg-slate-50/50'"
        >
          <div>
            <div class="flex items-center justify-between gap-2">
              <span class="font-bold text-[13px] text-slate-900">{{ cli.label }}</span>
              <el-tag :type="cli.installed ? 'success' : 'info'" size="small" effect="light" round>
                {{ cli.installed ? '已安装' : '未检测到' }}
              </el-tag>
            </div>
            <div v-if="cli.installed" class="mt-2 space-y-1 text-[11px] text-slate-600">
              <div class="font-mono text-blue-700 truncate" :title="cli.resolvedPath">{{ cli.resolvedPath }}</div>
              <div class="text-slate-500 truncate">{{ cli.version }}</div>
            </div>
            <div v-else class="mt-2 text-[11px] text-slate-500">
              安装命令：<code class="block mt-1 bg-white border border-slate-200 rounded-lg px-2 py-1 text-[10px] text-slate-700 break-all">{{ cli.installHint }}</code>
            </div>
          </div>
          <div class="mt-3 pt-2.5 border-t border-slate-200/60">
            <el-button
              v-if="cli.providerType !== 'edge_tts'"
              size="small"
              :type="cli.installed ? 'primary' : 'default'"
              plain
              class="w-full"
              @click="openCreate(cli.providerType as AiProviderView['providerType'], cli)"
            >
              {{ cli.installed ? '一键接入此本地 AI' : '手动指定路径接入' }}
            </el-button>
            <div v-else class="text-[11px] text-center text-slate-500 py-1">
              {{ cli.installed ? '语音播报引擎已就绪' : '未安装时自动降级系统朗读' }}
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- 新增/编辑弹窗 -->
    <el-dialog v-model="dialogVisible" :title="form.id ? '编辑 AI 引擎配置' : '新增 AI 引擎配置'" width="600px" destroy-on-close>
      <el-form label-position="top" size="default" class="space-y-1">
        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="引擎类型">
            <el-select v-model="form.providerType" class="w-full">
              <el-option v-for="o in providerTypeOptions" :key="o.value" :label="o.label" :value="o.value" />
            </el-select>
          </el-form-item>
          <el-form-item label="显示名称（仅用于界面展示，不作为 API 请求参数）">
            <el-input v-model="form.name" placeholder="例如：DeepSeek 生产 / 公司千问" />
          </el-form-item>
        </div>

        <template v-if="form.providerType === 'openai_api'">
          <el-form-item label="API Base URL">
            <el-input
              v-model="form.baseUrl"
              placeholder="https://api.openai.com/v1"
              @blur="handleApiCredentialBlur"
            />
          </el-form-item>
          <el-form-item :label="form.id ? 'API Key（留空保持原加密密钥）' : 'API Key（AES-256-GCM 加密存库）'">
            <el-input
              v-model="form.apiKey"
              type="password"
              show-password
              :placeholder="form.id ? `当前：${form.apiKeyMasked}` : 'sk-...'"
              @blur="handleApiCredentialBlur"
            />
          </el-form-item>
          <el-form-item label="模型 ID（实际请求接口时传给 model 字段的精确值）">
            <div class="flex items-center gap-2 w-full">
              <el-select
                v-model="form.modelName"
                filterable
                allow-create
                clearable
                class="flex-1"
                :loading="fetchingModels"
                placeholder="输入精确模型 ID（如 deepseek-chat / gpt-4o），或点击右侧拉取"
              >
                <el-option v-for="m in fetchedModels" :key="m" :label="m" :value="m" />
              </el-select>
              <el-button :icon="Refresh" :loading="fetchingModels" @click="fetchFormModels(false)">
                拉取模型 ID
              </el-button>
            </div>
            <div class="flex items-center justify-between gap-2 mt-1 w-full">
              <span v-if="form.modelName.trim()" class="text-[11px] font-mono text-blue-600 truncate">
                实际请求参数：model = "{{ form.modelName.trim() }}"
              </span>
              <span v-else class="text-[11px] text-slate-400">
                请填写接口要求的精确模型 ID，不要填中文别名
              </span>
              <span v-if="fetchModelsHint" class="text-[11px] text-emerald-600 shrink-0">
                {{ fetchModelsHint }}
              </span>
            </div>
          </el-form-item>
        </template>

        <template v-else>
          <div class="grid grid-cols-2 gap-4">
            <el-form-item label="可执行命令或完整路径（留空自动查找）">
              <el-input v-model="form.cliCommand" placeholder="claude / codex / pi 或绝对路径" />
            </el-form-item>
            <el-form-item label="模型 ID（可选，留空用 CLI 默认）">
              <el-input v-model="form.modelName" placeholder="例如：sonnet / o3 / gpt-5" />
            </el-form-item>
          </div>
          <div class="grid grid-cols-2 gap-4">
            <el-form-item label="附加命令行参数（可选，留空自动启用流式参数）">
              <el-input v-model="form.cliArgs" placeholder="例如：--permission-mode plan" />
            </el-form-item>
            <el-form-item label="默认工作目录（可选，留空使用默认）">
              <el-input v-model="form.workingDir" placeholder="例如：/Users/you/code/project" />
            </el-form-item>
          </div>
        </template>

        <!-- 模型能力配置（上下文窗口 / 最大输出 / 图片视觉 / 思考等级） -->
        <div class="rounded-xl border border-slate-200/90 bg-slate-50/70 p-3.5 space-y-3 mb-2">
          <div class="flex items-center justify-between">
            <span class="text-xs font-semibold text-slate-800">模型能力配置（按当前模型独立保存）</span>
            <button
              type="button"
              class="text-[11px] text-[#336699] hover:underline cursor-pointer"
              @click="resetCapFormToPreset"
            >
              恢复模型默认预设
            </button>
          </div>
          <div class="grid grid-cols-2 gap-3">
            <div>
              <div class="text-[11px] font-medium text-slate-600 mb-1">上下文窗口上限（Tokens）</div>
              <el-select v-model="capForm.contextWindow" filterable allow-create class="w-full" size="small">
                <el-option
                  v-for="preset in CONTEXT_WINDOW_PRESETS"
                  :key="preset.value"
                  :label="`${preset.label} (${preset.value.toLocaleString()})`"
                  :value="preset.value"
                />
              </el-select>
            </div>
            <div>
              <div class="text-[11px] font-medium text-slate-600 mb-1">最大输出 Tokens</div>
              <el-input-number
                v-model="capForm.maxOutputTokens"
                :min="1024"
                :max="128000"
                :step="1024"
                size="small"
                class="w-full"
              />
            </div>
          </div>
          <div class="grid grid-cols-3 gap-3 items-center">
            <div class="flex items-center justify-between rounded-lg bg-white border border-slate-200/80 px-2.5 py-1.5">
              <span class="text-xs text-slate-700">图片视觉</span>
              <el-switch v-model="capForm.supportsVision" size="small" />
            </div>
            <div class="flex items-center justify-between rounded-lg bg-white border border-slate-200/80 px-2.5 py-1.5">
              <span class="text-xs text-slate-700">深度思考</span>
              <el-switch
                v-model="capForm.supportsThinking"
                size="small"
                @change="(val: string | number | boolean) => { if (val && capForm.thinkingLevel === 'off') capForm.thinkingLevel = 'medium'; }"
              />
            </div>
            <el-select
              v-model="capForm.thinkingLevel"
              :disabled="!capForm.supportsThinking"
              size="small"
              placeholder="思考等级"
            >
              <el-option
                v-for="opt in THINKING_LEVEL_OPTIONS"
                :key="opt.value"
                :label="`思考：${opt.label}`"
                :value="opt.value"
              />
            </el-select>
          </div>
        </div>

        <div class="grid grid-cols-2 gap-4 items-center">
          <el-form-item label="请求 / 空闲超时（秒）">
            <el-input-number v-model="form.timeoutSeconds" :min="15" :max="1800" class="w-full" />
          </el-form-item>
          <el-form-item label="立即启用">
            <el-switch v-model="form.active" active-text="保存后设为当前生效引擎" />
          </el-form-item>
        </div>

        <el-alert
          v-if="formTestResult"
          :type="formTestResult.success ? 'success' : 'error'"
          :title="formTestResult.message"
          :description="formTestResult.reply ? '模型响应：' + formTestResult.reply : ''"
          show-icon
          :closable="false"
        />
      </el-form>

      <template #footer>
        <div class="flex items-center justify-between w-full">
          <el-button :icon="Connection" :loading="testingForm" @click="testForm">测试连接</el-button>
          <div class="flex items-center gap-2">
            <el-button @click="dialogVisible = false">取消</el-button>
            <el-button type="primary" :icon="Lock" :loading="saving" @click="saveForm">保存配置</el-button>
          </div>
        </div>
      </template>
    </el-dialog>
  </div>
</template>
