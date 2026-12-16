<template>
  <div class="my-4 rounded-xl border border-slate-200 bg-white shadow-sm overflow-hidden">
    <div class="flex items-center justify-between gap-2 px-3.5 py-2 bg-slate-50/90 border-b border-slate-200/80">
      <div class="flex items-center gap-2 min-w-0">
        <span class="inline-flex h-5 w-5 items-center justify-center rounded-md bg-slate-200/80 text-slate-700 text-xs font-semibold">E</span>
        <span class="text-xs font-semibold text-slate-700 truncate">{{ chartTitle }}</span>
        <span class="hidden sm:inline-block text-[11px] text-slate-400">支持悬停提示与图例筛选</span>
      </div>
      <div class="flex items-center gap-1 shrink-0">
        <button
          type="button"
          class="px-2 py-1 text-[11px] font-medium text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 rounded-md transition-colors"
          @click="showRaw = !showRaw"
        >{{ showRaw ? '查看图表' : '查看配置' }}</button>
        <button
          type="button"
          class="px-2 py-1 text-[11px] font-medium text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 rounded-md transition-colors"
          @click="openFullscreen"
        >全屏</button>
        <button
          type="button"
          class="px-2 py-1 text-[11px] font-medium text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 rounded-md transition-colors"
          @click="copySource"
        >{{ copied ? '已复制' : '复制 JSON' }}</button>
      </div>
    </div>

    <div v-if="parseError || showRaw" class="p-4 space-y-2" :class="parseError ? 'bg-amber-50/60' : 'bg-slate-50'">
      <div v-if="parseError" class="text-xs font-medium text-amber-800">
        图表配置解析失败或仍在流式输出中：{{ parseError }}
      </div>
      <pre class="p-3 rounded-lg bg-slate-900 text-slate-100 overflow-x-auto text-xs leading-relaxed">{{ code }}</pre>
    </div>
    <div v-else class="p-3 bg-white">
      <div ref="chartRef" class="w-full" :style="{ height: heightPx + 'px' }" />
    </div>

    <el-dialog
      v-model="fullscreenOpen"
      :title="chartTitle"
      width="86vw"
      top="5vh"
      destroy-on-close
      append-to-body
    >
      <div class="h-[72vh] w-full rounded-xl border border-slate-200 bg-white p-4">
        <div ref="fullChartRef" class="w-full h-full" />
      </div>
      <template #footer>
        <el-button size="small" type="primary" @click="fullscreenOpen = false">关闭</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import * as echarts from 'echarts';

const props = withDefaults(
  defineProps<{
    code: string;
    heightPx?: number;
  }>(),
  {
    heightPx: 340,
  },
);

const DEFAULT_COLORS = ['#336699', '#475569', '#0F766E', '#64748B', '#D97706', '#28527A'];

const chartRef = ref<HTMLDivElement | null>(null);
const fullChartRef = ref<HTMLDivElement | null>(null);
const parseError = ref('');
const showRaw = ref(false);
const copied = ref(false);
const fullscreenOpen = ref(false);
const parsedOption = ref<Record<string, unknown> | null>(null);

let chartInst: echarts.ECharts | null = null;
let fullChartInst: echarts.ECharts | null = null;
let resizeObserver: ResizeObserver | null = null;

const chartTitle = computed(() => {
  const titleObj = parsedOption.value?.title as { text?: string } | Array<{ text?: string }> | undefined;
  if (Array.isArray(titleObj) && titleObj[0]?.text) return String(titleObj[0].text);
  if (titleObj && !Array.isArray(titleObj) && titleObj.text) return String(titleObj.text);
  return '交互式数据图表';
});

function parseChartOption(raw: string): Record<string, unknown> | null {
  const trimmed = raw.trim();
  if (!trimmed) {
    parseError.value = '空配置';
    return null;
  }
  try {
    const start = trimmed.indexOf('{');
    const end = trimmed.lastIndexOf('}');
    const jsonSlice = start >= 0 && end > start ? trimmed.slice(start, end + 1) : trimmed;
    const cleaned = jsonSlice.replace(/,\s*([}\]])/g, '$1');
    const obj = JSON.parse(cleaned) as Record<string, unknown>;
    if (!obj || typeof obj !== 'object' || Array.isArray(obj)) {
      parseError.value = 'ECharts 配置必须为 JSON 对象';
      return null;
    }
    parseError.value = '';
    return {
      color: DEFAULT_COLORS,
      tooltip: { trigger: 'item' },
      ...obj,
    };
  } catch (err) {
    parseError.value = err instanceof Error ? err.message : String(err);
    return null;
  }
}

function renderChart(el: HTMLDivElement | null, isFull = false) {
  const opt = parseChartOption(props.code);
  parsedOption.value = opt;
  if (!opt || !el) return;

  try {
    if (isFull) {
      fullChartInst?.dispose();
      fullChartInst = echarts.init(el);
      fullChartInst.setOption(opt as echarts.EChartsCoreOption, true);
    } else {
      if (!chartInst) {
        chartInst = echarts.init(el);
      }
      chartInst.setOption(opt as echarts.EChartsCoreOption, true);
      chartInst.resize();
    }
  } catch (err) {
    parseError.value = err instanceof Error ? err.message : String(err);
  }
}

async function openFullscreen() {
  fullscreenOpen.value = true;
  await nextTick();
  setTimeout(() => {
    renderChart(fullChartRef.value, true);
  }, 60);
}

async function copySource() {
  try {
    await navigator.clipboard.writeText(props.code);
    copied.value = true;
    setTimeout(() => {
      copied.value = false;
    }, 1500);
  } catch {
    // ignore
  }
}

watch(
  () => [props.code, showRaw.value],
  async () => {
    if (showRaw.value) return;
    await nextTick();
    renderChart(chartRef.value, false);
  },
);

watch(fullscreenOpen, (open) => {
  if (!open) {
    fullChartInst?.dispose();
    fullChartInst = null;
  }
});

onMounted(async () => {
  await nextTick();
  renderChart(chartRef.value, false);
  if (chartRef.value && typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(() => {
      chartInst?.resize();
    });
    resizeObserver.observe(chartRef.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  resizeObserver = null;
  chartInst?.dispose();
  chartInst = null;
  fullChartInst?.dispose();
  fullChartInst = null;
});
</script>
