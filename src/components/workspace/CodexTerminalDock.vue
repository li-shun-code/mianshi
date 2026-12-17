<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue';
import { Close, Loading, Position, Refresh, VideoPlay } from '@element-plus/icons-vue';
import { isTauriRuntime, tauriApi } from '../../api/tauri';
import type {
  BgProcessDetailEntry,
  BgProcessSummaryEntry,
} from '../../composables/useWorkspaceAgentFeatures';

const props = withDefaults(
  defineProps<{
    visible: boolean;
    directory: string;
    disabled?: boolean;
    bgProcesses?: BgProcessSummaryEntry[];
    bgProcessDetail?: BgProcessDetailEntry | null;
  }>(),
  {
    disabled: false,
    bgProcesses: () => [],
    bgProcessDetail: null,
  },
);

const emit = defineEmits<{
  (e: 'update:visible', val: boolean): void;
  (e: 'send-to-ai', prompt: string): void;
  (e: 'refresh-bg-processes'): void;
  (e: 'inspect-bg-process', taskId: string): void;
  (e: 'kill-bg-process', taskId: string): void;
}>();

const dockTab = ref<'actions' | 'bg'>('actions');
const native = isTauriRuntime();

const ACTION_PRESETS = [
  { id: 'status', label: 'Git 状态', command: 'git status --short --branch' },
  { id: 'changes', label: '改动统计', command: 'git diff --stat HEAD' },
  { id: 'check', label: '空白检查', command: 'git diff --check HEAD' },
  { id: 'history', label: '最近提交', command: 'git log -8 --oneline' },
  { id: 'npm-test', label: 'Node 测试', command: 'npm --offline test' },
  { id: 'cargo-test', label: 'Rust 测试', command: 'cargo test --offline --locked' },
] as const;

const activeTaskId = ref('');
const activeLabel = ref('');
const runningOutput = ref('');
const lastCommand = ref('');
const lastStatus = ref<'idle' | 'succeeded' | 'failed' | 'cancelled' | 'timeout'>('idle');
const lastElapsedMs = ref(0);
const errorText = ref('');
let disposed = false;

const hasOutputToSend = computed(() => {
  if (dockTab.value === 'bg') {
    return Boolean(props.bgProcessDetail?.outputTail?.trim());
  }
  return Boolean(runningOutput.value.trim() || errorText.value.trim());
});

async function runAction(preset: (typeof ACTION_PRESETS)[number]) {
  if (activeTaskId.value || props.disabled || !native || !props.directory) return;
  const taskId = Array.from(crypto.getRandomValues(new Uint32Array(4)), (n) =>
    n.toString(16).padStart(8, '0'),
  ).join('');
  activeTaskId.value = taskId;
  activeLabel.value = preset.label;
  lastCommand.value = preset.command;
  runningOutput.value = '';
  errorText.value = '';
  lastStatus.value = 'idle';

  let unlisten: (() => void) | undefined;
  try {
    const isTest = preset.id.endsWith('-test');
    let target: { root: string; primary?: boolean } | undefined;
    if (isTest) {
      const scan = await tauriApi.projectTestTargets(props.directory, preset.id);
      target = scan.targets[0];
      if (!target) {
        errorText.value = `当前项目未检测到「${preset.label}」对应的测试清单。`;
        return;
      }
      const streams = [new TextDecoder(), new TextDecoder()];
      unlisten = await tauriApi.onProjectCheckOutput((p) => {
        if (p.taskId !== taskId || activeTaskId.value !== taskId) return;
        runningOutput.value += streams[p.stderr ? 1 : 0].decode(new Uint8Array(p.bytes), { stream: true });
      });
    }
    const res = await tauriApi.runProjectCheck(props.directory, taskId, preset.id, target as never);
    if (disposed) return;
    lastStatus.value = res.status as typeof lastStatus.value;
    lastElapsedMs.value = res.elapsedMs || 0;
    const combined = [res.stdout, res.stderr ? `[stderr]\n${res.stderr}` : '']
      .filter(Boolean)
      .join('\n')
      .trim();
    if (combined) runningOutput.value = combined;
    else if (!runningOutput.value) runningOutput.value = '（命令已结束，无输出）';
  } catch (err) {
    errorText.value = String(err);
    lastStatus.value = 'failed';
  } finally {
    unlisten?.();
    activeTaskId.value = '';
  }
}

async function stopAction() {
  if (!activeTaskId.value) return;
  try {
    await tauriApi.cancelAiStream('local-check:' + activeTaskId.value);
  } catch (err) {
    errorText.value = String(err);
  }
}

function sendOutputToAi() {
  if (dockTab.value === 'bg' && props.bgProcessDetail) {
    const detail = props.bgProcessDetail;
    const tail = (detail.outputTail || '').slice(-3000);
    emit(
      'send-to-ai',
      `请帮我分析以下后台进程输出并定位问题：\n- 进程：\`${detail.summary.label || detail.summary.taskId}\` (${detail.summary.command})\n- 状态：${detail.summary.status}\n\n\`\`\`\n${tail}\n\`\`\``,
    );
    return;
  }
  const snippet = (errorText.value || runningOutput.value).slice(-3000);
  if (!snippet.trim()) return;
  emit(
    'send-to-ai',
    `请帮我分析以下终端命令输出并给出修复方案：\n- 命令：\`${lastCommand.value || activeLabel.value}\`\n- 状态：${lastStatus.value}\n\n\`\`\`\n${snippet}\n\`\`\``,
  );
}

onBeforeUnmount(() => {
  disposed = true;
  void stopAction();
});
</script>

<template>
  <section
    v-if="visible"
    data-testid="codex-terminal-dock"
    aria-label="集成终端与快捷动作"
    class="codex-terminal-dock shrink-0 h-[236px] border-t flex flex-col overflow-hidden"
  >
    <!-- Top Dock Bar -->
    <div class="h-9 shrink-0 px-3 border-b border-slate-200/80 flex items-center justify-between gap-2 text-xs">
      <div class="flex items-center gap-2 min-w-0">
        <div class="flex items-center gap-0.5 bg-slate-100 p-0.5 rounded-md">
          <button
            type="button"
            class="px-2 py-0.5 rounded text-[11px] font-medium cursor-pointer transition"
            :class="dockTab === 'actions' ? 'bg-white text-slate-900 shadow-2xs' : 'text-slate-500 hover:text-slate-800'"
            @click="dockTab = 'actions'"
          >
            终端 & Actions
          </button>
          <button
            type="button"
            class="px-2 py-0.5 rounded text-[11px] font-medium cursor-pointer transition"
            :class="dockTab === 'bg' ? 'bg-white text-slate-900 shadow-2xs' : 'text-slate-500 hover:text-slate-800'"
            @click="dockTab = 'bg'; emit('refresh-bg-processes')"
          >
            后台进程 ({{ bgProcesses.length }})
          </button>
        </div>
        <span class="font-mono text-[11px] text-slate-400 truncate hidden sm:inline" :title="directory">
          {{ directory || '未绑定项目目录' }}
        </span>
      </div>

      <div class="flex items-center gap-1.5 shrink-0">
        <button
          v-if="hasOutputToSend"
          type="button"
          class="inline-flex items-center gap-1 px-2 py-1 rounded-md border border-[#336699]/35 bg-[#336699]/8 text-[#336699] text-[11px] font-medium hover:bg-[#336699]/15 cursor-pointer"
          @click="sendOutputToAi"
        >
          <el-icon :size="11"><Position /></el-icon>
          发给 AI 排查
        </button>
        <button
          type="button"
          class="w-6 h-6 rounded-md flex items-center justify-center text-slate-400 hover:text-slate-700 hover:bg-slate-100 cursor-pointer"
          title="收起终端 (⌘J / Ctrl+J)"
          aria-label="收起终端"
          @click="emit('update:visible', false)"
        >
          <el-icon :size="13"><Close /></el-icon>
        </button>
      </div>
    </div>

    <!-- Tab 1: Quick Actions + Terminal Output -->
    <div v-if="dockTab === 'actions'" class="flex-1 min-h-0 flex flex-col overflow-hidden">
      <div class="px-3 py-1.5 border-b border-slate-200/60 flex flex-wrap items-center gap-1.5 shrink-0">
        <button
          v-for="preset in ACTION_PRESETS"
          :key="preset.id"
          type="button"
          class="inline-flex items-center gap-1 px-2 py-1 rounded-md border border-slate-200 bg-white text-[11px] text-slate-700 hover:border-[#336699]/50 hover:text-[#336699] disabled:opacity-45 transition cursor-pointer"
          :disabled="Boolean(activeTaskId) || disabled || !native || !directory"
          :title="preset.command"
          @click="runAction(preset)"
        >
          <el-icon :size="11"><VideoPlay /></el-icon>
          {{ preset.label }}
        </button>

        <button
          v-if="activeTaskId"
          type="button"
          class="inline-flex items-center gap-1 px-2 py-1 rounded-md bg-rose-600 text-white text-[11px] font-medium cursor-pointer"
          @click="stopAction"
        >
          <el-icon :size="11" class="animate-spin"><Loading /></el-icon>
          停止
        </button>

        <span v-else-if="lastStatus !== 'idle'" class="ml-auto text-[11px] font-mono text-slate-500">
          {{ lastStatus }} · {{ lastElapsedMs }}ms
        </span>
      </div>

      <div class="flex-1 min-h-0 overflow-auto bg-[#0f172a] text-slate-200 font-mono text-[11.5px] leading-relaxed p-3 select-text">
        <div v-if="!native" class="text-slate-400">
          当前为浏览器预览模式，本地安全命令仅在桌面端（Tauri）执行；你可以切换至「后台进程」查看 Agent 托管进程日志。
        </div>
        <div v-else-if="!directory" class="text-slate-400">
          请先在工作区绑定本地项目目录，即可一键运行 Git 状态、改动统计或项目测试。
        </div>
        <div v-else-if="errorText" class="text-rose-300 whitespace-pre-wrap">{{ errorText }}</div>
        <pre v-else-if="runningOutput" class="m-0 whitespace-pre-wrap break-all">{{ runningOutput }}</pre>
        <div v-else class="text-slate-400">
          点击上方 Action 快捷按钮即可在当前仓库执行安全检查（快捷键 ⌘J / Ctrl+J 随时收起或展开）。
        </div>
      </div>
    </div>

    <!-- Tab 2: Live Background Processes -->
    <div v-else class="flex-1 min-h-0 flex overflow-hidden text-xs">
      <div class="w-56 shrink-0 border-r border-slate-200/70 overflow-y-auto p-2 space-y-1.5">
        <div class="flex items-center justify-between px-1 text-[11px] text-slate-500">
          <span>托管进程</span>
          <button type="button" class="text-slate-400 hover:text-slate-800 cursor-pointer" @click="emit('refresh-bg-processes')">
            <el-icon :size="12"><Refresh /></el-icon>
          </button>
        </div>
        <div v-if="!bgProcesses.length" class="py-6 text-center text-[11px] text-slate-400">
          暂无后台进程
        </div>
        <div
          v-for="proc in bgProcesses"
          :key="proc.taskId"
          class="rounded-lg border border-slate-200 bg-white p-2 space-y-1 cursor-pointer hover:border-[#336699]/50"
          @click="emit('inspect-bg-process', proc.taskId)"
        >
          <div class="flex items-center justify-between gap-1">
            <span class="font-mono font-semibold text-slate-800 truncate text-[11px]">{{ proc.label || proc.taskId }}</span>
            <span class="text-[10px] px-1 rounded bg-slate-100 text-slate-600">{{ proc.status }}</span>
          </div>
          <div class="flex items-center justify-between text-[10px] text-slate-400">
            <span class="truncate">{{ proc.command }}</span>
            <button
              v-if="proc.status === 'running'"
              type="button"
              class="text-rose-600 hover:underline shrink-0 ml-1 cursor-pointer"
              @click.stop="emit('kill-bg-process', proc.taskId)"
            >
              终止
            </button>
          </div>
        </div>
      </div>

      <div class="flex-1 min-w-0 overflow-auto bg-[#0f172a] text-slate-200 font-mono text-[11.5px] leading-relaxed p-3 select-text">
        <pre v-if="bgProcessDetail" class="m-0 whitespace-pre-wrap break-all">{{ bgProcessDetail.outputTail || '（暂无输出）' }}</pre>
        <div v-else class="text-slate-400">选择左侧托管进程查看实时输出尾部日志。</div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.codex-terminal-dock {
  background-color: var(--cx-surface, #ffffff);
  border-color: var(--cx-border, #e2e8f0);
}
</style>
