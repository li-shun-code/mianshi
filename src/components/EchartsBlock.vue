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
          @click="openFullscreen"
        >全屏</button>
      </div>
    </div>

    <div v-if="parseError" class="p-4 space-y-2 bg-amber-50/60">
      <div class="text-xs font-medium text-amber-800">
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
import { safeChartOption } from '../utils/replyVisualPolicy';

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

function disposeMainChart() {
  resizeObserver?.disconnect();
  resizeObserver = null;
  if (chartInst && !chartInst.isDisposed()) {
    chartInst.dispose();
  }
  chartInst = null;
}

function observeChartElement(el: HTMLDivElement) {
  if (typeof ResizeObserver === 'undefined') return;
  resizeObserver?.disconnect();
  resizeObserver = new ResizeObserver(() => {
    if (chartInst && !chartInst.isDisposed()) {
      chartInst.resize();
    }
  });
  resizeObserver.observe(el);
}

function parseChartOption(raw: string): Record<string, unknown> | null {
  const option = safeChartOption(raw);
  parseError.value = option ? '' : '仅支持标准的本地数据图表';
  return option && { color: DEFAULT_COLORS, ...option };
}

async function renderChart(initialEl: HTMLDivElement | null, isFull = false) {
  const opt = parseChartOption(props.code);
  parsedOption.value = opt;
  if (!opt) {
    if (!isFull) disposeMainChart();
    return;
  }

  let el = initialEl;
  if (!isFull && !el) {
    await nextTick();
    el = chartRef.value;
  }
  if (!el) return;

  try {
    if (isFull) {
      if (fullChartInst && !fullChartInst.isDisposed()) {
        fullChartInst.dispose();
      }
      fullChartInst = echarts.init(el);
      fullChartInst.setOption(opt as echarts.EChartsCoreOption, true);
    } else {
      if (chartInst && (chartInst.isDisposed() || chartInst.getDom() !== el)) {
        disposeMainChart();
      }
      if (!chartInst) {
        chartInst = echarts.init(el);
      }
      observeChartElement(el);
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
    void renderChart(fullChartRef.value, true);
  }, 60);
}

watch(
  () => props.code,
  async () => {
    await nextTick();
    await renderChart(chartRef.value, false);
  },
);

watch(fullscreenOpen, (open) => {
  if (!open) {
    if (fullChartInst && !fullChartInst.isDisposed()) {
      fullChartInst.dispose();
    }
    fullChartInst = null;
  }
});

onMounted(async () => {
  await nextTick();
  await renderChart(chartRef.value, false);
});

onBeforeUnmount(() => {
  disposeMainChart();
  if (fullChartInst && !fullChartInst.isDisposed()) {
    fullChartInst.dispose();
  }
  fullChartInst = null;
});
</script>
