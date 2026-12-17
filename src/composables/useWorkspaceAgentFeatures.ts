import { ref, type ComputedRef } from 'vue';
import { tauriApi as api } from '../api/tauri';

export interface RuntimeSkillEntry {
  slug: string;
  name: string;
  description: string;
  source: 'project' | 'user' | 'builtin';
  path?: string | null;
  hasResources: boolean;
}

export interface ProjectMemoryState {
  memoryMd: string;
  topics: string[];
  lineCount: number;
  truncated: boolean;
  activeTopic: string;
  activeTopicContent: string;
}

export interface McpPoolSessionEntry {
  sessionKey: string;
  serverId: string;
  command: string;
  args: string[];
  pid?: number | null;
  requestCount: number;
  idleSeconds: number;
  alive: boolean;
}

export interface BgProcessSummaryEntry {
  taskId: string;
  label: string;
  command: string;
  cwd: string;
  status: string;
  exitCode?: number | null;
  pid?: number | null;
  startedAt: string;
  elapsedMs: number;
  outputBytes: number;
}

export interface BgProcessDetailEntry {
  summary: BgProcessSummaryEntry;
  outputTail: string;
  offloadedPath?: string | null;
}

export interface ProjectSettingsHooksState {
  allowRules: string[];
  denyRules: string[];
  loadedFiles: string[];
  settingsJson: string;
  hooksJson: string;
}

/**
 * Composable encapsulating Agent Harness Phase 2 + v3 capabilities:
 * - Standard SKILL.md runtime discovery & on-demand loading (including 9 built-in SDD+TDD skills)
 * - Cross-session Project Auto-Memory (.devnote/memory/MEMORY.md + topic files)
 * - Full Lifecycle Hooks (.devnote/hooks.json) & Layered Settings (.devnote/settings*.json)
 * - Persistent stdio MCP Session Pool & Bounded Background Process Manager
 */
export function useWorkspaceAgentFeatures(getPrimaryProjectDir: ComputedRef<string> | (() => string)) {
  const resolveDir = () =>
    typeof getPrimaryProjectDir === 'function'
      ? getPrimaryProjectDir()
      : getPrimaryProjectDir.value;

  const runtimeSkills = ref<RuntimeSkillEntry[]>([]);
  const runtimeSkillsLoading = ref(false);
  const loadedSkillPreview = ref<{ slug: string; name: string; content: string; source: string } | null>(null);

  const projectMemory = ref<ProjectMemoryState>({
    memoryMd: '',
    topics: [],
    lineCount: 0,
    truncated: false,
    activeTopic: '',
    activeTopicContent: '',
  });
  const projectMemoryLoading = ref(false);

  const settingsAndHooks = ref<ProjectSettingsHooksState>({
    allowRules: [],
    denyRules: [],
    loadedFiles: [],
    settingsJson: '{}',
    hooksJson: '{\n  "PreToolUse": [],\n  "PostToolUse": [],\n  "Stop": []\n}',
  });
  const settingsHooksLoading = ref(false);
  const mcpPoolSessions = ref<McpPoolSessionEntry[]>([]);
  const mcpPoolLoading = ref(false);
  const bgProcesses = ref<BgProcessSummaryEntry[]>([]);
  const bgProcessDetail = ref<BgProcessDetailEntry | null>(null);
  const bgProcessesLoading = ref(false);
  const harnessPanelVisible = ref(false);

  async function refreshRuntimeSkills() {
    runtimeSkillsLoading.value = true;
    try {
      const dir = resolveDir().trim() || null;
      runtimeSkills.value = await api.listRuntimeSkills(dir);
    } catch {
      runtimeSkills.value = [];
    } finally {
      runtimeSkillsLoading.value = false;
    }
  }

  async function inspectRuntimeSkill(slug: string, resourcePath?: string) {
    const dir = resolveDir().trim() || null;
    const loaded = await api.loadRuntimeSkill({
      projectDir: dir,
      slug,
      resourcePath: resourcePath || null,
    });
    loadedSkillPreview.value = {
      slug: loaded.meta.slug,
      name: loaded.meta.name,
      content: loaded.content,
      source: loaded.meta.source,
    };
    return loaded;
  }

  async function refreshProjectMemory(topic?: string) {
    const dir = resolveDir().trim();
    if (!dir) return;
    projectMemoryLoading.value = true;
    try {
      const res = await api.readProjectMemory(dir, topic || null);
      projectMemory.value = {
        memoryMd: res.index.memoryMd,
        topics: res.index.topics,
        lineCount: res.index.lineCount,
        truncated: res.index.truncated,
        activeTopic: topic || '',
        activeTopicContent: res.topicContent || '',
      };
    } finally {
      projectMemoryLoading.value = false;
    }
  }

  async function saveProjectMemoryTopic(topic: string, content: string, summary?: string) {
    const dir = resolveDir().trim();
    if (!dir) throw new Error('请先绑定项目本机源码目录');
    const msg = await api.writeProjectMemory({
      projectDir: dir,
      topic,
      content,
      summary: summary || null,
    });
    await refreshProjectMemory(topic);
    return msg;
  }

  async function refreshSettingsAndHooks() {
    const dir = resolveDir().trim();
    if (!dir) return;
    settingsHooksLoading.value = true;
    try {
      const res = await api.readProjectSettingsAndHooks(dir);
      settingsAndHooks.value = {
        allowRules: res.settings.allow || [],
        denyRules: res.settings.deny || [],
        loadedFiles: res.settings.loadedFiles || [],
        settingsJson: res.settings.rawMergedJson || '{}',
        hooksJson: res.hooks.rawJson || '{}',
      };
    } finally {
      settingsHooksLoading.value = false;
    }
  }

  async function saveSettingsAndHooks(settingsJson: string, hooksJson: string) {
    const dir = resolveDir().trim();
    if (!dir) throw new Error('请先绑定项目本机源码目录');
    const res = await api.saveProjectSettingsAndHooks({
      projectDir: dir,
      settingsJson,
      hooksJson,
    });
    settingsAndHooks.value = {
      allowRules: res.settings.allow || [],
      denyRules: res.settings.deny || [],
      loadedFiles: res.settings.loadedFiles || [],
      settingsJson: res.settings.rawMergedJson || settingsJson,
      hooksJson: res.hooks.rawJson || hooksJson,
    };
    return res;
  }

  async function refreshMcpPool() {
    mcpPoolLoading.value = true;
    try {
      mcpPoolSessions.value = await api.mcpPoolStatus();
    } catch {
      mcpPoolSessions.value = [];
    } finally {
      mcpPoolLoading.value = false;
    }
  }

  async function resetMcpPool(sessionKey?: string) {
    await api.mcpPoolReset(sessionKey || null);
    await refreshMcpPool();
  }

  async function refreshBgProcesses() {
    bgProcessesLoading.value = true;
    try {
      bgProcesses.value = await api.bgProcessList();
    } catch {
      bgProcesses.value = [];
    } finally {
      bgProcessesLoading.value = false;
    }
  }

  async function inspectBgProcess(taskId: string) {
    const dir = resolveDir().trim() || null;
    bgProcessDetail.value = await api.bgProcessStatus({
      taskId,
      tailLines: 80,
      projectDir: dir,
    });
    return bgProcessDetail.value;
  }

  async function killBgProcess(taskId: string) {
    await api.bgProcessKill(taskId);
    await refreshBgProcesses();
    if (bgProcessDetail.value?.summary.taskId === taskId) {
      try {
        await inspectBgProcess(taskId);
      } catch {
        bgProcessDetail.value = null;
      }
    }
  }

  return {
    runtimeSkills,
    runtimeSkillsLoading,
    loadedSkillPreview,
    projectMemory,
    projectMemoryLoading,
    settingsAndHooks,
    settingsHooksLoading,
    mcpPoolSessions,
    mcpPoolLoading,
    bgProcesses,
    bgProcessDetail,
    bgProcessesLoading,
    harnessPanelVisible,
    refreshRuntimeSkills,
    inspectRuntimeSkill,
    refreshProjectMemory,
    saveProjectMemoryTopic,
    refreshSettingsAndHooks,
    saveSettingsAndHooks,
    refreshMcpPool,
    resetMcpPool,
    refreshBgProcesses,
    inspectBgProcess,
    killBgProcess,
  };
}
