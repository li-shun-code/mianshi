<template>
  <div class="my-4 rounded-xl border border-slate-200 bg-white shadow-sm overflow-hidden">
    <div class="flex items-center justify-between gap-2 px-3.5 py-2 bg-slate-50/90 border-b border-slate-200/80">
      <div class="flex items-center gap-2 min-w-0">
        <span class="inline-flex h-5 w-5 items-center justify-center rounded-md bg-slate-200/80 text-slate-700 text-xs font-semibold">M</span>
        <span class="text-xs font-semibold text-slate-700 truncate">{{ displayTitle }}</span>
        <span class="hidden sm:inline-block text-[11px] text-slate-400">可拖拽缩放 · 点击圆点折叠/展开</span>
      </div>
      <div class="flex items-center gap-1 shrink-0">
        <button
          type="button"
          class="px-2 py-1 text-[11px] font-medium text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 rounded-md transition-colors"
          title="放大"
          @click="zoom(1.2)"
        >放大</button>
        <button
          type="button"
          class="px-2 py-1 text-[11px] font-medium text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 rounded-md transition-colors"
          title="缩小"
          @click="zoom(0.82)"
        >缩小</button>
        <button
          type="button"
          class="px-2 py-1 text-[11px] font-medium text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 rounded-md transition-colors"
          title="适应画布"
          @click="fitView"
        >居中</button>
        <button
          type="button"
          class="px-2 py-1 text-[11px] font-medium text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 rounded-md transition-colors"
          title="全屏查看"
          @click="openFullscreen"
        >全屏</button>
        <button
          type="button"
          class="px-2 py-1 text-[11px] font-medium text-slate-600 hover:text-slate-900 hover:bg-slate-200/60 rounded-md transition-colors"
          @click="copySource"
        >{{ copied ? '已复制' : '复制源码' }}</button>
      </div>
    </div>

    <div v-if="renderError" class="p-4 bg-amber-50/60 text-xs text-amber-800 space-y-2">
      <div class="font-medium">思维导图解析中或格式异常：{{ renderError }}</div>
      <pre class="p-3 rounded-lg bg-slate-900 text-slate-100 overflow-x-auto text-xs leading-relaxed">{{ code }}</pre>
    </div>
    <div v-else class="relative bg-gradient-to-b from-white to-slate-50/40" :style="{ height: heightPx + 'px' }">
      <svg ref="svgRef" class="w-full h-full block select-none" />
    </div>

    <el-dialog
      v-model="fullscreenOpen"
      :title="displayTitle"
      width="88vw"
      top="4vh"
      destroy-on-close
      append-to-body
    >
      <div class="h-[72vh] min-h-[360px] max-h-[calc(100vh-190px)] w-full rounded-xl border border-slate-200 bg-white overflow-hidden">
        <svg ref="fullSvgRef" class="w-full h-full block select-none" />
      </div>
      <template #footer>
        <div class="flex items-center justify-between w-full">
          <span class="text-xs text-slate-500">滚轮缩放 · 左键拖动画布 · 点击分支圆点折叠或展开子树</span>
          <div class="flex items-center gap-2">
            <el-button size="small" @click="fitFullView">适应画布</el-button>
            <el-button size="small" type="primary" @click="fullscreenOpen = false">关闭</el-button>
          </div>
        </div>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { Transformer } from 'markmap-lib';
import { Markmap } from 'markmap-view';

const props = withDefaults(
  defineProps<{
    code: string;
    heightPx?: number;
  }>(),
  {
    heightPx: 380,
  },
);

const PALETTE = ['#336699', '#475569', '#0F766E', '#64748B', '#28527A', '#3B6E8C'];
const transformer = new Transformer();

const svgRef = ref<SVGSVGElement | null>(null);
const fullSvgRef = ref<SVGSVGElement | null>(null);
const renderError = ref('');
const copied = ref(false);
const fullscreenOpen = ref(false);

let mm: Markmap | null = null;
let fullMm: Markmap | null = null;
let resizeObserver: ResizeObserver | null = null;

const displayTitle = computed(() => {
  const firstHeading = props.code
    .split('\n')
    .map((line) => line.trim())
    .find((line) => /^#+\s+/.test(line));
  if (firstHeading) {
    return firstHeading.replace(/^#+\s+/, '').slice(0, 48);
  }
  return '交互式思维导图';
});

function colorFn(node: { state?: { depth?: number } }): string {
  const depth = node?.state?.depth ?? 0;
  return PALETTE[depth % PALETTE.length];
}

function renderTo(targetSvg: SVGSVGElement | null, isFull = false) {
  if (!targetSvg) return;
  const trimmed = props.code.trim();
  if (!trimmed) {
    renderError.value = '暂无思维导图内容';
    return;
  }
  try {
    const { root } = transformer.transform(trimmed);
    renderError.value = '';
    if (isFull) {
      if (!fullMm) {
        fullMm = Markmap.create(targetSvg, {
          autoFit: true,
          duration: 240,
          paddingX: 16,
          maxWidth: 320,
          color: colorFn,
        });
      }
      fullMm.setData(root);
      fullMm.fit();
    } else {
      if (!mm) {
        mm = Markmap.create(targetSvg, {
          autoFit: true,
          duration: 240,
          paddingX: 14,
          maxWidth: 260,
          color: colorFn,
        });
      }
      mm.setData(root);
      mm.fit();
    }
  } catch (err) {
    renderError.value = err instanceof Error ? err.message : String(err);
  }
}

function zoom(factor: number) {
  if (!mm) return;
  mm.rescale(factor);
}

function fitView() {
  if (!mm) return;
  mm.fit();
}

function fitFullView() {
  if (!fullMm) return;
  fullMm.fit();
}

async function openFullscreen() {
  fullscreenOpen.value = true;
  await nextTick();
  setTimeout(() => {
    if (fullMm) {
      fullMm.destroy();
      fullMm = null;
    }
    renderTo(fullSvgRef.value, true);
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
    // ignore clipboard failures in restricted environments
  }
}

watch(
  () => props.code,
  async () => {
    await nextTick();
    renderTo(svgRef.value, false);
  },
);

watch(fullscreenOpen, (open) => {
  if (!open && fullMm) {
    fullMm.destroy();
    fullMm = null;
  }
});

onMounted(async () => {
  await nextTick();
  renderTo(svgRef.value, false);
  if (svgRef.value && typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(() => {
      if (mm) mm.fit();
    });
    resizeObserver.observe(svgRef.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  resizeObserver = null;
  mm?.destroy();
  mm = null;
  fullMm?.destroy();
  fullMm = null;
});
</script>
