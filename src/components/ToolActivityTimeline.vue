<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import {
  ArrowRight,
  Check,
  Connection,
  Document,
  FolderOpened,
  Loading,
  Operation,
  RefreshRight,
  Search,
  Warning,
} from '@element-plus/icons-vue';

const props = withDefaults(
  defineProps<{
    activities: string[];
    running?: boolean;
  }>(),
  {
    running: false,
  },
);

const expanded = ref(props.running);

watch(
  () => props.running,
  (isRunning, wasRunning) => {
    if (isRunning) {
      expanded.value = true;
    } else if (wasRunning && !isRunning) {
      // 执行完成后自动收起为一行简洁摘要（主流 Claude / ChatGPT 交互）
      expanded.value = false;
    }
  },
);

interface ParsedStep {
  action: string;
  target: string;
  kind: 'read' | 'dir' | 'search' | 'cmd' | 'subagent' | 'continue' | 'error' | 'info';
}

function parseStep(raw: string): ParsedStep {
  const s = (raw || '').trim();
  const colonIdx = s.indexOf(':');
  if (colonIdx > 0 && colonIdx < 24) {
    const head = s.slice(0, colonIdx).trim().toLowerCase();
    const tail = s.slice(colonIdx + 1).trim();
    if (head === 'read_file' || head === 'read') {
      return { action: '读取文件', target: tail, kind: 'read' };
    }
    if (head === 'list_dir') {
      return { action: '浏览目录', target: tail === '.' ? '项目根目录' : tail, kind: 'dir' };
    }
    if (head === 'find_files' || head === 'glob') {
      return { action: '查找文件', target: tail || '*', kind: 'search' };
    }
    if (head === 'search_code' || head === 'grep') {
      return { action: '搜索代码', target: tail, kind: 'search' };
    }
    if (head === 'subagent') {
      return { action: '委派子 Agent', target: tail, kind: 'subagent' };
    }
    if (head === 'subagent_done') {
      return { action: '子 Agent 完成', target: tail, kind: 'subagent' };
    }
    if (head === 'subagent_error') {
      return { action: '子 Agent 异常', target: tail, kind: 'error' };
    }
    if (head === 'continue') {
      return { action: '自动续写', target: tail, kind: 'continue' };
    }
    if (head === 'exec' || head === 'bash') {
      return { action: '执行命令', target: tail, kind: 'cmd' };
    }
    if (head === 'console') {
      return { action: '命令结果', target: tail, kind: tail.includes('status: succeeded') ? 'cmd' : 'error' };
    }
    if (head === 'edit') return { action: '写入结果', target: tail, kind: 'cmd' };
    if (head === 'approval') return { action: '审批', target: tail, kind: 'info' };
    if (head === 'think') {
      return { action: '思考', target: tail, kind: 'info' };
    }
    if (head === 'status') {
      return { action: tail, target: '', kind: 'info' };
    }
    if (head === 'tool') {
      return { action: '调用工具', target: tail, kind: 'cmd' };
    }
    if (head === 'search') {
      return { action: '检索', target: tail, kind: 'search' };
    }
    return { action: s.slice(0, colonIdx).trim(), target: tail, kind: 'info' };
  }
  if (s.toLowerCase() === 'git_log') {
    return { action: '查看 Git 提交记录', target: '', kind: 'cmd' };
  }
  return { action: s, target: '', kind: 'info' };
}

const steps = computed(() => props.activities.map(parseStep));
const latestStep = computed(() => steps.value[steps.value.length - 1] || null);
const subagentCount = computed(
  () => steps.value.filter((st) => st.action === '委派子 Agent').length,
);

const headerText = computed(() => {
  if (props.running) {
    if (latestStep.value) {
      const t = latestStep.value.target ? ` ${latestStep.value.target.split('\n')[0].slice(0, 100)}` : '';
      return `${latestStep.value.action}${t}`;
    }
    return '正在探索本地项目源码...';
  }
  if (subagentCount.value > 0) {
    return `${steps.value.length} 条工具记录（含 ${subagentCount.value} 个子 Agent 委派）`;
  }
  return `${steps.value.length} 条工具记录`;
});
</script>

<template>
  <div
    v-if="steps.length > 0"
    class="rounded-xl border transition-colors overflow-hidden"
    :class="
      running
        ? 'border-[#336699]/35 bg-[#336699]/[0.04]'
        : 'border-slate-200/80 bg-white/90'
    "
  >
    <!-- 折叠摘要顶栏 -->
    <button
      type="button"
      class="w-full px-3 py-2 flex items-center justify-between gap-2 text-left cursor-pointer hover:bg-slate-50/80 transition"
      @click="expanded = !expanded"
    >
      <div class="min-w-0 flex items-center gap-2">
        <span
          class="w-4 h-4 rounded-full flex items-center justify-center shrink-0"
          :class="running ? 'text-[#336699]' : 'bg-emerald-50 text-emerald-600'"
        >
          <Loading v-if="running" class="w-3.5 h-3.5 animate-spin" />
          <Check v-else class="w-3 h-3" />
        </span>
        <span class="text-[11px] font-medium truncate" :class="running ? 'text-[#336699]' : 'text-slate-600'">
          {{ headerText }}
        </span>
      </div>

      <div class="flex items-center gap-1.5 shrink-0 text-[10px] text-slate-400">
        <span v-if="running && steps.length > 1" class="font-mono text-[#336699]/80">{{ steps.length }} 步</span>
        <ArrowRight class="w-3 h-3 transition-transform" :class="{ 'rotate-90': expanded }" />
      </div>
    </button>

    <!-- 展开的垂直步骤时间线 -->
    <div v-if="expanded" class="px-3 pb-2.5 pt-1 border-t border-slate-100/90 max-h-40 overflow-y-auto">
      <div class="relative pl-4 space-y-1.5 before:content-[''] before:absolute before:left-[5px] before:top-2 before:bottom-2 before:w-px before:bg-slate-200">
        <div
          v-for="(st, idx) in steps"
          :key="idx"
          class="relative flex items-center gap-1.5 text-[11px] leading-5"
        >
          <!-- 时间线节点 -->
          <span
            class="absolute -left-[15px] w-2.5 h-2.5 rounded-full border flex items-center justify-center bg-white"
            :class="
              st.kind === 'error'
                ? 'border-amber-500'
                : running && idx === steps.length - 1
                  ? 'border-[#336699] ring-2 ring-[#336699]/15'
                  : st.kind === 'subagent' || st.kind === 'continue'
                    ? 'border-sky-500'
                    : 'border-emerald-400'
            "
          >
            <span
              class="w-1 h-1 rounded-full"
              :class="
                st.kind === 'error'
                  ? 'bg-amber-500'
                  : running && idx === steps.length - 1
                    ? 'bg-[#336699] animate-pulse'
                    : st.kind === 'subagent' || st.kind === 'continue'
                      ? 'bg-sky-500'
                      : 'bg-emerald-500'
              "
            />
          </span>

          <component
            :is="
              st.kind === 'read'
                ? Document
                : st.kind === 'dir'
                  ? FolderOpened
                  : st.kind === 'search'
                    ? Search
                    : st.kind === 'subagent'
                      ? Connection
                      : st.kind === 'continue'
                        ? RefreshRight
                        : st.kind === 'error'
                          ? Warning
                          : Operation
            "
            class="w-3 h-3 shrink-0"
            :class="
              st.kind === 'error'
                ? 'text-amber-500'
                : st.kind === 'subagent' || st.kind === 'continue'
                  ? 'text-sky-600'
                  : running && idx === steps.length - 1
                    ? 'text-[#336699]'
                    : 'text-slate-400'
            "
          />
          <span
            class="shrink-0"
            :class="
              st.kind === 'error'
                ? 'text-amber-700 font-medium'
                : st.kind === 'subagent' || st.kind === 'continue'
                  ? 'text-sky-700 font-medium'
                  : 'text-slate-600'
            "
          >{{ st.action }}</span>
          <pre
            v-if="st.action === '命令结果'"
            class="m-0 max-h-40 flex-1 overflow-auto whitespace-pre-wrap break-all rounded bg-slate-900 p-2 font-mono text-xs text-slate-100"
          >{{ st.target }}</pre>
          <span
            v-else-if="st.target"
            class="font-mono text-[10px] text-slate-500 bg-slate-100/90 px-1.5 py-0.2 rounded truncate max-w-[240px]"
            :title="st.target"
          >
            {{ st.target }}
          </span>
        </div>
      </div>
    </div>
  </div>
</template>
