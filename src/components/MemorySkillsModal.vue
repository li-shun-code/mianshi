<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  Cpu,
  Delete,
  Edit,
  Plus,
  Refresh,
  Search,
} from '@element-plus/icons-vue';
import { tauriApi, type LocalCliStatus } from '../api/tauri';
import { useAiProviderStore } from '../utils/aiProviderStore';
import {
  getMemoryBudgetStats,
  loadHermesMemory,
  refreshFrozenMemorySnapshot,
  saveHermesMemory,
  searchAllSessionHistory,
  type SessionHistorySearchHit,
} from '../utils/hermesMemoryStore';
import {
  deleteSkill,
  loadSkills,
  mergeScannedSkills,
  toggleSkillEnabled,
  upsertSkill,
  type HermesSkillItem,
} from '../utils/skillStore';
import {
  deleteMcpServer,
  loadMcpServers,
  mergeScannedMcpServers,
  saveMcpProbeResult,
  toggleMcpServer,
  upsertMcpServer,
  type McpDiscoveredTool,
  type McpServerConfig,
  type McpTransport,
} from '../utils/mcpStore';
import {
  deleteCustomAgent,
  loadCustomAgents,
  toggleCustomAgent,
  upsertCustomAgent,
  type AgentRoleType,
  type CustomAgentProfile,
} from '../utils/agentStore';

export type HermesHubTab = 'memory' | 'skills' | 'mcp' | 'agents';

const props = withDefaults(
  defineProps<{
    modelValue: boolean;
    initialTab?: HermesHubTab;
    activeSessionId?: string;
    activeProjectDir?: string;
  }>(),
  {
    initialTab: 'memory',
    activeSessionId: '',
    activeProjectDir: '',
  },
);

const emit = defineEmits<{
  (e: 'update:modelValue', value: boolean): void;
  (e: 'updated'): void;
}>();

const visible = computed({
  get: () => props.modelValue,
  set: (v: boolean) => emit('update:modelValue', v),
});

const activeTab = ref<HermesHubTab>(props.initialTab);
const { providers, ensureProvidersLoaded } = useAiProviderStore();

// ==================== 1. Memory State ====================
const userProfileText = ref('');
const longTermMemoryText = ref('');
const memorySearchQuery = ref('');
const memorySearchHits = ref<SessionHistorySearchHit[]>([]);

const budgetStats = computed(() =>
  getMemoryBudgetStats({
    userProfile: userProfileText.value,
    longTermMemory: longTermMemoryText.value,
  }),
);

function reloadMemory() {
  const state = loadHermesMemory();
  userProfileText.value = state.userProfile;
  longTermMemoryText.value = state.longTermMemory;
}

function handleSaveMemory(refreshNow = false) {
  const saved = saveHermesMemory({
    userProfile: userProfileText.value,
    longTermMemory: longTermMemoryText.value,
  });
  userProfileText.value = saved.userProfile;
  longTermMemoryText.value = saved.longTermMemory;
  if (refreshNow && props.activeSessionId) {
    refreshFrozenMemorySnapshot(props.activeSessionId);
    ElMessage.success('记忆已保存并立即刷新当前会话快照');
  } else {
    ElMessage.success('记忆已落盘（当前会话保持前缀缓存稳定，新对话自动生效）');
  }
  emit('updated');
}

function handleSearchHistory() {
  memorySearchHits.value = searchAllSessionHistory(memorySearchQuery.value, 10);
  if (!memorySearchHits.value.length && memorySearchQuery.value.trim()) {
    ElMessage.info('未在历史会话中检索到相关记录');
  }
}

// ==================== 2. Skills State ====================
const skills = ref<HermesSkillItem[]>([]);
const scanningSkills = ref(false);
const skillFormVisible = ref(false);
const editingSkill = ref<{
  slug: string;
  name: string;
  description: string;
  instructions: string;
  enabled: boolean;
}>({
  slug: '',
  name: '',
  description: '',
  instructions: '',
  enabled: true,
});

function reloadSkills() {
  skills.value = loadSkills();
}

function openCreateSkill() {
  editingSkill.value = { slug: '', name: '', description: '', instructions: '', enabled: true };
  skillFormVisible.value = true;
}

function openEditSkill(item: HermesSkillItem) {
  editingSkill.value = {
    slug: item.slug,
    name: item.name,
    description: item.description,
    instructions: item.instructions,
    enabled: item.enabled,
  };
  skillFormVisible.value = true;
}

function saveSkillForm() {
  if (!editingSkill.value.name.trim() || !editingSkill.value.slug.trim()) {
    ElMessage.warning('请填写技能命令标识（slug）与名称');
    return;
  }
  skills.value = upsertSkill({
    slug: editingSkill.value.slug,
    name: editingSkill.value.name,
    description: editingSkill.value.description,
    instructions: editingSkill.value.instructions,
    enabled: editingSkill.value.enabled,
  });
  skillFormVisible.value = false;
  ElMessage.success(`已保存技能 /${editingSkill.value.slug}`);
  emit('updated');
}

function handleToggleSkill(item: HermesSkillItem, val: boolean) {
  skills.value = toggleSkillEnabled(item.slug, val);
  emit('updated');
}

async function handleDeleteSkill(item: HermesSkillItem) {
  if (item.builtIn) return;
  try {
    await ElMessageBox.confirm(`确定删除自定义技能「${item.name}」吗？`, '删除技能', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
    });
    skills.value = deleteSkill(item.slug);
    ElMessage.success('已删除技能');
    emit('updated');
  } catch {
    // cancelled
  }
}

async function handleScanLocalSkills() {
  if (scanningSkills.value) return;
  scanningSkills.value = true;
  try {
    const found = await tauriApi.scanLocalSkills(props.activeProjectDir || null);
    if (!found.length) {
      ElMessage.info('未在 ~/.claude/skills、~/.codex/skills、~/.agents/skills 或项目目录发现 SKILL.md');
    } else {
      skills.value = mergeScannedSkills(found);
      ElMessage.success(`自动扫描并同步了 ${found.length} 个本机 Skill`);
      emit('updated');
    }
  } catch (e: unknown) {
    ElMessage.error(`扫描本机技能失败：${String(e)}`);
  } finally {
    scanningSkills.value = false;
  }
}

// ==================== 3. MCP State ====================
const mcpServers = ref<McpServerConfig[]>([]);
const scanningMcp = ref(false);
const probingMcpId = ref<string | null>(null);
const mcpFormVisible = ref(false);
const mcpTestDialogVisible = ref(false);
const mcpTestingServer = ref<McpServerConfig | null>(null);
const mcpTestingTool = ref<McpDiscoveredTool | null>(null);
const mcpTestArgsJson = ref('{}');
const mcpTestRunning = ref(false);
const mcpTestOutput = ref('');
const editingMcp = ref<{
  id: string;
  name: string;
  transport: McpTransport;
  command: string;
  argsText: string;
  url: string;
  description: string;
  enabled: boolean;
}>({
  id: '',
  name: '',
  transport: 'stdio',
  command: 'npx',
  argsText: '',
  url: '',
  description: '',
  enabled: true,
});

function reloadMcp() {
  mcpServers.value = loadMcpServers();
}

function openCreateMcp() {
  editingMcp.value = {
    id: '',
    name: '',
    transport: 'stdio',
    command: 'npx',
    argsText: '',
    url: '',
    description: '',
    enabled: true,
  };
  mcpFormVisible.value = true;
}

function openEditMcp(item: McpServerConfig) {
  editingMcp.value = {
    id: item.id,
    name: item.name,
    transport: item.transport,
    command: item.command || '',
    argsText: (item.args || []).join(' '),
    url: item.url || '',
    description: item.description || '',
    enabled: item.enabled,
  };
  mcpFormVisible.value = true;
}

function saveMcpForm() {
  if (!editingMcp.value.name.trim()) {
    ElMessage.warning('请填写 MCP 服务名称');
    return;
  }
  const args = editingMcp.value.argsText
    .split(/\s+/)
    .map((s) => s.trim())
    .filter(Boolean);
  mcpServers.value = upsertMcpServer({
    id: editingMcp.value.id,
    name: editingMcp.value.name,
    transport: editingMcp.value.transport,
    command: editingMcp.value.transport === 'stdio' ? editingMcp.value.command.trim() : undefined,
    args: editingMcp.value.transport === 'stdio' ? args : [],
    url: editingMcp.value.transport !== 'stdio' ? editingMcp.value.url.trim() : undefined,
    description: editingMcp.value.description.trim(),
    enabled: editingMcp.value.enabled,
    source: 'manual',
  });
  mcpFormVisible.value = false;
  ElMessage.success(`已保存 MCP 服务「${editingMcp.value.name}」`);
  emit('updated');
}

function handleToggleMcp(item: McpServerConfig, val: boolean) {
  mcpServers.value = toggleMcpServer(item.id, val);
  emit('updated');
}

async function handleDeleteMcp(item: McpServerConfig) {
  try {
    await ElMessageBox.confirm(`确定移除 MCP 服务「${item.name}」吗？`, '删除 MCP 服务', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
    });
    mcpServers.value = deleteMcpServer(item.id);
    ElMessage.success('已移除 MCP 服务');
    emit('updated');
  } catch {
    // cancelled
  }
}

async function handleScanLocalMcp() {
  if (scanningMcp.value) return;
  scanningMcp.value = true;
  try {
    const found = await tauriApi.scanLocalMcpServers(props.activeProjectDir || null);
    if (!found.length) {
      ElMessage.info('未在 ~/.claude.json、~/.cursor/mcp.json、~/.codex/config.toml 或项目目录发现 MCP 配置');
    } else {
      mcpServers.value = mergeScannedMcpServers(found);
      ElMessage.success(`自动扫描并导入了 ${found.length} 个本机 MCP 服务`);
      emit('updated');
    }
  } catch (e: unknown) {
    ElMessage.error(`扫描本机 MCP 失败：${String(e)}`);
  } finally {
    scanningMcp.value = false;
  }
}

async function handleProbeMcp(srv: McpServerConfig) {
  if (probingMcpId.value) return;
  probingMcpId.value = srv.id;
  try {
    const res = await tauriApi.probeMcpServer({
      transport: srv.transport,
      command: srv.command ?? null,
      args: srv.args ?? null,
      url: srv.url ?? null,
    });
    mcpServers.value = saveMcpProbeResult(srv.id, {
      success: res.success,
      tools: res.tools,
      message: res.message,
    });
    if (res.success) {
      ElMessage.success(`${srv.name}: ${res.message} (${res.elapsedMs}ms)`);
    } else {
      ElMessage.warning(`${srv.name}: ${res.message}`);
    }
    emit('updated');
  } catch (e: unknown) {
    ElMessage.error(`探测 MCP 失败：${String(e)}`);
  } finally {
    probingMcpId.value = null;
  }
}

function openMcpToolTester(srv: McpServerConfig, tool: McpDiscoveredTool) {
  mcpTestingServer.value = srv;
  mcpTestingTool.value = tool;
  mcpTestArgsJson.value = '{}';
  mcpTestOutput.value = '';
  mcpTestDialogVisible.value = true;
}

async function runMcpToolTest() {
  if (!mcpTestingServer.value || !mcpTestingTool.value) return;
  mcpTestRunning.value = true;
  mcpTestOutput.value = '';
  try {
    const srv = mcpTestingServer.value;
    const res = await tauriApi.callMcpTool({
      transport: srv.transport,
      command: srv.command ?? null,
      args: srv.args ?? null,
      url: srv.url ?? null,
      toolName: mcpTestingTool.value.name,
      argumentsJson: mcpTestArgsJson.value.trim() || '{}',
    });
    mcpTestOutput.value = res.content || (res.success ? '（执行成功，无返回文本）' : '（执行失败）');
    if (res.success) {
      ElMessage.success(`工具 ${mcpTestingTool.value.name} 调用成功 (${res.elapsedMs}ms)`);
    } else {
      ElMessage.warning(`工具 ${mcpTestingTool.value.name} 返回错误 (${res.elapsedMs}ms)`);
    }
  } catch (e: unknown) {
    mcpTestOutput.value = String(e);
    ElMessage.error(`调用 MCP 工具失败：${String(e)}`);
  } finally {
    mcpTestRunning.value = false;
  }
}

// ==================== 4. Agents State ====================
const agents = ref<CustomAgentProfile[]>([]);
const cliStatuses = ref<LocalCliStatus[]>([]);
const detectingClis = ref(false);
const agentFormVisible = ref(false);
const editingAgent = ref<{
  id: string;
  name: string;
  role: AgentRoleType;
  description: string;
  systemPrompt: string;
  preferredProviderId: number | null;
  permissionMode: 'plan' | 'ask' | 'accept_edits' | 'bypass';
  enabled: boolean;
}>({
  id: '',
  name: '',
  role: 'custom',
  description: '',
  systemPrompt: '',
  preferredProviderId: null,
  permissionMode: 'ask',
  enabled: true,
});

function reloadAgents() {
  agents.value = loadCustomAgents();
}

async function refreshCliAgents() {
  if (detectingClis.value) return;
  detectingClis.value = true;
  try {
    cliStatuses.value = await tauriApi.detectLocalClis();
  } catch {
    cliStatuses.value = [];
  } finally {
    detectingClis.value = false;
  }
}

function openCreateAgent() {
  editingAgent.value = {
    id: '',
    name: '',
    role: 'custom',
    description: '',
    systemPrompt: '',
    preferredProviderId: null,
    permissionMode: 'ask',
    enabled: true,
  };
  agentFormVisible.value = true;
}

function openEditAgent(item: CustomAgentProfile) {
  editingAgent.value = {
    id: item.id,
    name: item.name,
    role: item.role,
    description: item.description,
    systemPrompt: item.systemPrompt,
    preferredProviderId: item.preferredProviderId ?? null,
    permissionMode: item.permissionMode,
    enabled: item.enabled,
  };
  agentFormVisible.value = true;
}

function saveAgentForm() {
  if (!editingAgent.value.name.trim()) {
    ElMessage.warning('请填写 Agent 名称');
    return;
  }
  agents.value = upsertCustomAgent({
    id: editingAgent.value.id,
    name: editingAgent.value.name,
    role: editingAgent.value.role,
    description: editingAgent.value.description,
    systemPrompt: editingAgent.value.systemPrompt,
    preferredProviderId: editingAgent.value.preferredProviderId,
    permissionMode: editingAgent.value.permissionMode,
    enabled: editingAgent.value.enabled,
  });
  agentFormVisible.value = false;
  ElMessage.success(`已保存 Agent「${editingAgent.value.name}」`);
  emit('updated');
}

function handleToggleAgent(item: CustomAgentProfile, val: boolean) {
  agents.value = toggleCustomAgent(item.id, val);
  emit('updated');
}

async function handleDeleteAgent(item: CustomAgentProfile) {
  if (item.builtIn) return;
  try {
    await ElMessageBox.confirm(`确定删除自定义 Agent「${item.name}」吗？`, '删除 Agent', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
    });
    agents.value = deleteCustomAgent(item.id);
    ElMessage.success('已删除 Agent');
    emit('updated');
  } catch {
    // cancelled
  }
}

function providerLabelById(id?: number | null): string {
  if (!id) return '跟随当前主引擎';
  const found = providers.value.find((p) => p.id === id);
  return found ? `${found.name}${found.modelName ? ` (${found.modelName})` : ''}` : '跟随当前主引擎';
}

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      activeTab.value = props.initialTab || 'memory';
      reloadMemory();
      reloadSkills();
      reloadMcp();
      reloadAgents();
      void ensureProvidersLoaded();
      void refreshCliAgents();
    }
  },
);
</script>

<template>
  <el-dialog
    v-model="visible"
    title="Hermes 记忆 · 技能 · MCP · Agent 控制中心"
    width="820px"
    top="6vh"
    destroy-on-close
  >
    <el-tabs v-model="activeTab" class="hermes-hub-tabs">
      <!-- Tab 1: 记忆与编码规范 -->
      <el-tab-pane label="记忆与规范" name="memory">
        <div class="space-y-4">
          <div class="rounded-xl bg-[#F7F8FA] border border-slate-200/80 p-3 text-xs text-slate-600 leading-relaxed">
            采用 <strong class="text-[#1F2937]">Hermes 冻结快照机制</strong>：修改后会立即落盘，但当前进行中的会话前缀保持稳定以最大化 Prompt Cache 命中率；新对话自动加载最新记忆，也可点击下方「保存并立即刷新快照」。
          </div>

          <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div class="space-y-1.5">
              <div class="flex items-center justify-between text-xs">
                <span class="font-semibold text-[#1F2937]">个人画像与编码规范 (USER.md)</span>
                <span :class="budgetStats.userPercent >= 80 ? 'text-amber-600 font-medium' : 'text-slate-400'">
                  {{ budgetStats.userChars }} / {{ budgetStats.userBudget }} 字 ({{ budgetStats.userPercent }}%)
                </span>
              </div>
              <el-input
                v-model="userProfileText"
                type="textarea"
                :rows="7"
                placeholder="例如：&#10;- 我是 Java / Vue3 全栈工程师&#10;- 前端严禁使用紫色，统一护眼低饱和钢蓝&#10;- 代码优先 TypeScript 严格模式与单元测试"
              />
            </div>

            <div class="space-y-1.5">
              <div class="flex items-center justify-between text-xs">
                <span class="font-semibold text-[#1F2937]">跨会话长期记忆 (MEMORY.md)</span>
                <span :class="budgetStats.memoryPercent >= 80 ? 'text-amber-600 font-medium' : 'text-slate-400'">
                  {{ budgetStats.memoryChars }} / {{ budgetStats.memoryBudget }} 字 ({{ budgetStats.memoryPercent }}%)
                </span>
              </div>
              <el-input
                v-model="longTermMemoryText"
                type="textarea"
                :rows="7"
                placeholder="例如：&#10;- 项目数据库为本地 SQLite + FTS5&#10;- 提交代码前需通过 npm run build 与全量测试"
              />
            </div>
          </div>

          <div class="flex items-center justify-between gap-2 pt-1">
            <span v-if="budgetStats.needsConsolidation" class="text-xs text-amber-600">
              容量已超 80%，建议精简合并重复条目以节省常驻 Token
            </span>
            <span v-else class="text-xs text-slate-400">
              自动开启提示词注入清洗，保障记忆安全
            </span>
            <div class="flex items-center gap-2">
              <el-button size="small" @click="handleSaveMemory(false)">保存记忆（保持缓存稳定）</el-button>
              <el-button size="small" type="primary" @click="handleSaveMemory(true)">保存并立即刷新快照</el-button>
            </div>
          </div>

          <!-- 跨会话历史检索 -->
          <div class="pt-3 border-t border-slate-200/80 space-y-2.5">
            <div class="text-xs font-semibold text-[#1F2937]">跨会话历史记忆检索（按需召回，不占常驻 Token）</div>
            <div class="flex gap-2">
              <el-input
                v-model="memorySearchQuery"
                size="small"
                placeholder="输入关键词检索所有项目与自由对话历史..."
                @keyup.enter="handleSearchHistory"
              />
              <el-button size="small" :icon="Search" @click="handleSearchHistory">检索</el-button>
            </div>
            <div v-if="memorySearchHits.length" class="max-h-36 overflow-y-auto space-y-1.5">
              <div
                v-for="(hit, idx) in memorySearchHits"
                :key="`${hit.sessionId}-${idx}`"
                class="rounded-lg border border-slate-200/80 bg-[#F7F8FA] px-3 py-2 text-xs"
              >
                <div class="flex items-center justify-between text-[11px] text-slate-500 mb-0.5">
                  <span class="font-medium text-[#1F2937]">{{ hit.sessionTitle }}</span>
                  <span>{{ hit.namespace }} · {{ hit.role === 'user' ? '你' : 'AI' }}</span>
                </div>
                <div class="text-slate-600 line-clamp-2">{{ hit.snippet }}</div>
              </div>
            </div>
          </div>
        </div>
      </el-tab-pane>

      <!-- Tab 2: Skills 技能管理 + 自动扫描 -->
      <el-tab-pane :label="`Skills 技能 (${skills.filter(s => s.enabled).length})`" name="skills">
        <div class="space-y-3">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs text-slate-500">
              渐进披露模式：常驻前缀仅注入名称与简介，输入 <code class="px-1 bg-slate-100 rounded">/技能名</code> 时才展开完整指令。
            </span>
            <div class="flex items-center gap-2 shrink-0">
              <el-button size="small" :icon="Refresh" :loading="scanningSkills" @click="handleScanLocalSkills">
                自动扫描本机 Skills
              </el-button>
              <el-button size="small" type="primary" :icon="Plus" @click="openCreateSkill">新建技能</el-button>
            </div>
          </div>

          <div class="max-h-[380px] overflow-y-auto space-y-2 pr-1">
            <div
              v-for="item in skills"
              :key="item.slug"
              class="rounded-xl border border-slate-200/80 bg-white px-3.5 py-2.5 flex items-start justify-between gap-3"
            >
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="font-mono text-xs font-semibold text-[#336699]">/{{ item.slug }}</span>
                  <span class="text-[13px] font-semibold text-[#1F2937]">{{ item.name }}</span>
                  <span class="text-[10px] px-1.5 py-0.2 rounded bg-slate-100 text-slate-500">
                    {{ item.source || 'custom' }}
                  </span>
                </div>
                <div class="text-xs text-slate-500 mt-1">{{ item.description }}</div>
              </div>
              <div class="flex items-center gap-2 shrink-0">
                <el-button text size="small" :icon="Edit" @click="openEditSkill(item)" />
                <el-button v-if="!item.builtIn" text size="small" type="danger" :icon="Delete" @click="handleDeleteSkill(item)" />
                <el-switch :model-value="item.enabled" @update:model-value="(v: unknown) => handleToggleSkill(item, Boolean(v))" />
              </div>
            </div>
          </div>
        </div>
      </el-tab-pane>

      <!-- Tab 3: MCP 服务管理 + 自动扫描 -->
      <el-tab-pane :label="`MCP 服务 (${mcpServers.filter(m => m.enabled).length})`" name="mcp">
        <div class="space-y-3">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs text-slate-500">
              支持自动扫描 Claude Code / Cursor / Codex 本机 MCP 配置，或手动管理 stdio / HTTP / SSE 服务。
            </span>
            <div class="flex items-center gap-2 shrink-0">
              <el-button size="small" :icon="Refresh" :loading="scanningMcp" @click="handleScanLocalMcp">
                自动扫描本机 MCP
              </el-button>
              <el-button size="small" type="primary" :icon="Plus" @click="openCreateMcp">添加 MCP</el-button>
            </div>
          </div>

          <div v-if="!mcpServers.length" class="rounded-xl border border-dashed border-slate-200 py-10 text-center text-xs text-slate-400">
            暂未纳管 MCP 服务，点击右上角「自动扫描本机 MCP」一键发现已安装的 MCP 配置
          </div>

          <div v-else class="max-h-[380px] overflow-y-auto space-y-2 pr-1">
            <div
              v-for="srv in mcpServers"
              :key="srv.id"
              class="rounded-xl border border-slate-200/80 bg-white px-3.5 py-2.5 flex items-start justify-between gap-3"
            >
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="text-[13px] font-semibold text-[#1F2937]">{{ srv.name }}</span>
                  <span class="text-[10px] font-mono px-1.5 py-0.2 rounded bg-slate-100 text-slate-600 uppercase">
                    {{ srv.transport }}
                  </span>
                  <span class="text-[10px] px-1.5 py-0.2 rounded bg-slate-100 text-slate-500">
                    {{ srv.source || 'manual' }}
                  </span>
                </div>
                <div class="text-[11px] font-mono text-slate-500 mt-1 truncate">
                  {{ srv.transport === 'stdio' ? `${srv.command || ''} ${(srv.args || []).join(' ')}` : srv.url }}
                </div>
                <div v-if="srv.envKeys?.length" class="text-[10.5px] text-slate-400 mt-0.5">
                  环境变量键：{{ srv.envKeys.join(', ') }}
                </div>
                <div v-if="srv.lastProbeMessage" class="text-[10.5px] mt-1" :class="srv.lastProbeOk ? 'text-emerald-700' : 'text-amber-700'">
                  {{ srv.lastProbeMessage }}
                </div>
                <div v-if="srv.discoveredTools?.length" class="mt-1.5 flex flex-wrap gap-1">
                  <button
                    v-for="tool in srv.discoveredTools"
                    :key="tool.name"
                    type="button"
                    class="rounded-md border border-[#336699]/30 bg-[#336699]/5 px-2 py-0.5 font-mono text-[10.5px] text-[#336699] hover:bg-[#336699]/15 transition cursor-pointer"
                    :title="tool.description || '点击试调该 MCP 工具'"
                    @click="openMcpToolTester(srv, tool)"
                  >
                    {{ tool.name }}
                  </button>
                </div>
              </div>
              <div class="flex items-center gap-1.5 shrink-0">
                <el-button
                  size="small"
                  plain
                  :loading="probingMcpId === srv.id"
                  @click="handleProbeMcp(srv)"
                >
                  探测工具
                </el-button>
                <el-button text size="small" :icon="Edit" @click="openEditMcp(srv)" />
                <el-button text size="small" type="danger" :icon="Delete" @click="handleDeleteMcp(srv)" />
                <el-switch :model-value="srv.enabled" @update:model-value="(v: unknown) => handleToggleMcp(srv, Boolean(v))" />
              </div>
            </div>
          </div>
        </div>
      </el-tab-pane>

      <!-- Tab 4: Agent 智能体与本机 CLI 管理 -->
      <el-tab-pane :label="`Agent 管理 (${agents.filter(a => a.enabled).length})`" name="agents">
        <div class="space-y-4">
          <!-- 本机 CLI Agent 状态 -->
          <div class="rounded-xl bg-[#F7F8FA] border border-slate-200/80 p-3 space-y-2">
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-1.5 text-xs font-semibold text-[#1F2937]">
                <el-icon :size="14" class="text-[#336699]"><Cpu /></el-icon>
                <span>本机 CLI Agent 探测（Claude Code / Codex / Pi）</span>
              </div>
              <el-button size="small" text :icon="Refresh" :loading="detectingClis" @click="refreshCliAgents">
                重新探测
              </el-button>
            </div>
            <div v-if="cliStatuses.length" class="grid grid-cols-1 sm:grid-cols-3 gap-2">
              <div
                v-for="cli in cliStatuses"
                :key="cli.id"
                class="rounded-lg bg-white border border-slate-200/80 px-2.5 py-2 text-xs"
              >
                <div class="flex items-center justify-between">
                  <span class="font-medium text-[#1F2937]">{{ cli.label }}</span>
                  <span
                    class="text-[10px] px-1.5 py-0.2 rounded-full"
                    :class="cli.installed ? 'bg-emerald-50 text-emerald-700' : 'bg-slate-100 text-slate-400'"
                  >
                    {{ cli.installed ? '已就绪' : '未安装' }}
                  </span>
                </div>
                <div class="text-[10.5px] font-mono text-slate-400 truncate mt-1">
                  {{ cli.installed ? cli.version || cli.resolvedPath : cli.command }}
                </div>
              </div>
            </div>
            <div v-else class="text-xs text-slate-400">正在探测或当前处于纯浏览器环境</div>
          </div>

          <!-- 专职 Agent 角色列表 -->
          <div class="flex items-center justify-between">
            <span class="text-xs text-slate-500">管理专职 Agent 角色与绑定引擎，供单对话委派与「多引擎分工协同」复用。</span>
            <el-button size="small" type="primary" :icon="Plus" @click="openCreateAgent">新建 Agent</el-button>
          </div>

          <div class="max-h-[260px] overflow-y-auto space-y-2 pr-1">
            <div
              v-for="ag in agents"
              :key="ag.id"
              class="rounded-xl border border-slate-200/80 bg-white px-3.5 py-2.5 flex items-start justify-between gap-3"
            >
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="text-[13px] font-semibold text-[#1F2937]">{{ ag.name }}</span>
                  <span class="text-[10px] px-1.5 py-0.2 rounded bg-slate-100 text-slate-600">{{ ag.role }}</span>
                  <span class="text-[10px] px-1.5 py-0.2 rounded bg-slate-100 text-slate-500">
                    权限: {{ ag.permissionMode }}
                  </span>
                </div>
                <div class="text-xs text-slate-500 mt-1">{{ ag.description }}</div>
                <div class="text-[11px] text-slate-400 mt-0.5">
                  绑定引擎：{{ providerLabelById(ag.preferredProviderId) }}
                </div>
              </div>
              <div class="flex items-center gap-2 shrink-0">
                <el-button text size="small" :icon="Edit" @click="openEditAgent(ag)" />
                <el-button v-if="!ag.builtIn" text size="small" type="danger" :icon="Delete" @click="handleDeleteAgent(ag)" />
                <el-switch :model-value="ag.enabled" @update:model-value="(v: unknown) => handleToggleAgent(ag, Boolean(v))" />
              </div>
            </div>
          </div>
        </div>
      </el-tab-pane>
    </el-tabs>

    <!-- 新建/编辑 Skill 子弹窗 -->
    <el-dialog v-model="skillFormVisible" title="配置 Skill 技能" width="520px" append-to-body>
      <div class="space-y-3">
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label class="block text-xs text-slate-600 mb-1">命令标识 (slug)</label>
            <el-input v-model="editingSkill.slug" placeholder="例如：code-review" />
          </div>
          <div>
            <label class="block text-xs text-slate-600 mb-1">技能名称</label>
            <el-input v-model="editingSkill.name" placeholder="例如：深度代码审查" />
          </div>
        </div>
        <div>
          <label class="block text-xs text-slate-600 mb-1">一句话简介（用于渐进披露目录）</label>
          <el-input v-model="editingSkill.description" placeholder="简述该技能的适用场景" />
        </div>
        <div>
          <label class="block text-xs text-slate-600 mb-1">完整执行指令（命中时展开）</label>
          <el-input v-model="editingSkill.instructions" type="textarea" :rows="5" placeholder="输入详细的步骤要求与输出格式规范" />
        </div>
      </div>
      <template #footer>
        <el-button @click="skillFormVisible = false">取消</el-button>
        <el-button type="primary" @click="saveSkillForm">保存技能</el-button>
      </template>
    </el-dialog>

    <!-- 新建/编辑 MCP 子弹窗 -->
    <el-dialog v-model="mcpFormVisible" title="配置 MCP 服务" width="500px" append-to-body>
      <div class="space-y-3">
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label class="block text-xs text-slate-600 mb-1">服务名称</label>
            <el-input v-model="editingMcp.name" placeholder="例如：github / filesystem" />
          </div>
          <div>
            <label class="block text-xs text-slate-600 mb-1">传输协议</label>
            <el-select v-model="editingMcp.transport" class="w-full">
              <el-option label="stdio (本地命令)" value="stdio" />
              <el-option label="HTTP (Streamable)" value="http" />
              <el-option label="SSE" value="sse" />
            </el-select>
          </div>
        </div>
        <template v-if="editingMcp.transport === 'stdio'">
          <div>
            <label class="block text-xs text-slate-600 mb-1">启动命令</label>
            <el-input v-model="editingMcp.command" placeholder="例如：npx / uvx / node" />
          </div>
          <div>
            <label class="block text-xs text-slate-600 mb-1">命令参数（空格分隔）</label>
            <el-input v-model="editingMcp.argsText" placeholder="例如：-y @modelcontextprotocol/server-github" />
          </div>
        </template>
        <div v-else>
          <label class="block text-xs text-slate-600 mb-1">服务 URL</label>
          <el-input v-model="editingMcp.url" placeholder="https://..." />
        </div>
        <div>
          <label class="block text-xs text-slate-600 mb-1">备注说明（可选）</label>
          <el-input v-model="editingMcp.description" placeholder="说明该 MCP 提供的核心能力" />
        </div>
      </div>
      <template #footer>
        <el-button @click="mcpFormVisible = false">取消</el-button>
        <el-button type="primary" @click="saveMcpForm">保存 MCP</el-button>
      </template>
    </el-dialog>

    <!-- 试调 MCP 工具子弹窗 -->
    <el-dialog
      v-model="mcpTestDialogVisible"
      :title="`试调 MCP 工具 · ${mcpTestingTool?.name || ''}`"
      width="560px"
      append-to-body
    >
      <div v-if="mcpTestingTool" class="space-y-3 text-xs">
        <div class="rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-slate-600">
          {{ mcpTestingTool.description || '无工具描述' }}
        </div>
        <div>
          <label class="block text-xs font-medium text-slate-700 mb-1">调用参数 (JSON)</label>
          <el-input v-model="mcpTestArgsJson" type="textarea" :rows="4" placeholder="{}" class="font-mono" />
        </div>
        <div v-if="mcpTestOutput">
          <label class="block text-xs font-medium text-slate-700 mb-1">工具返回结果</label>
          <pre class="max-h-56 overflow-auto whitespace-pre-wrap rounded-lg border border-slate-200 bg-slate-900 p-2.5 font-mono text-[11px] text-slate-100">{{ mcpTestOutput }}</pre>
        </div>
      </div>
      <template #footer>
        <el-button @click="mcpTestDialogVisible = false">关闭</el-button>
        <el-button type="primary" :loading="mcpTestRunning" @click="runMcpToolTest">执行调用</el-button>
      </template>
    </el-dialog>

    <!-- 新建/编辑 Agent 子弹窗 -->
    <el-dialog v-model="agentFormVisible" title="配置专职 Agent" width="540px" append-to-body>
      <div class="space-y-3">
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label class="block text-xs text-slate-600 mb-1">Agent 名称</label>
            <el-input v-model="editingAgent.name" placeholder="例如：SQL 调优专家" />
          </div>
          <div>
            <label class="block text-xs text-slate-600 mb-1">角色类型</label>
            <el-select v-model="editingAgent.role" class="w-full">
              <el-option label="架构规划 (planner)" value="planner" />
              <el-option label="代码实现 (coder)" value="coder" />
              <el-option label="审查验证 (reviewer)" value="reviewer" />
              <el-option label="学习导师 (mentor)" value="mentor" />
              <el-option label="源码探索 (explorer)" value="explorer" />
              <el-option label="自定义 (custom)" value="custom" />
            </el-select>
          </div>
        </div>
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label class="block text-xs text-slate-600 mb-1">优先绑定引擎</label>
            <el-select v-model="editingAgent.preferredProviderId" clearable placeholder="跟随当前主引擎" class="w-full">
              <el-option
                v-for="p in providers"
                :key="p.id"
                :label="`${p.name}${p.modelName ? ' · ' + p.modelName : ''}`"
                :value="p.id"
              />
            </el-select>
          </div>
          <div>
            <label class="block text-xs text-slate-600 mb-1">默认权限模式</label>
            <el-select v-model="editingAgent.permissionMode" class="w-full">
              <el-option label="只读规划 (plan)" value="plan" />
              <el-option label="逐项审批 (ask)" value="ask" />
              <el-option label="自动同意编辑 (accept_edits)" value="accept_edits" />
              <el-option label="全自动放行 (bypass)" value="bypass" />
            </el-select>
          </div>
        </div>
        <div>
          <label class="block text-xs text-slate-600 mb-1">职责简介</label>
          <el-input v-model="editingAgent.description" placeholder="简述该 Agent 的专长领域" />
        </div>
        <div>
          <label class="block text-xs text-slate-600 mb-1">角色指令 (System Prompt)</label>
          <el-input v-model="editingAgent.systemPrompt" type="textarea" :rows="4" placeholder="定义该 Agent 的角色定位、输出规范与原则" />
        </div>
      </div>
      <template #footer>
        <el-button @click="agentFormVisible = false">取消</el-button>
        <el-button type="primary" @click="saveAgentForm">保存 Agent</el-button>
      </template>
    </el-dialog>
  </el-dialog>
</template>
