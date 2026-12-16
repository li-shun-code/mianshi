<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ArrowDown, ArrowUp } from '@element-plus/icons-vue';

const props = withDefaults(
  defineProps<{
    streaming?: boolean;
    collapseThreshold?: number;
    collapsedHeight?: number;
  }>(),
  {
    streaming: false,
    collapseThreshold: 480,
    collapsedHeight: 460,
  },
);

const bodyRef = ref<HTMLElement | null>(null);
const expanded = ref(false);
const contentHeight = ref(0);
let resizeObserver: ResizeObserver | null = null;

const needsCollapse = computed(
  () => !props.streaming && contentHeight.value > props.collapseThreshold,
);

const isCollapsed = computed(() => needsCollapse.value && !expanded.value);

function measureHeight() {
  const el = bodyRef.value;
  if (!el) return;
  contentHeight.value = el.scrollHeight;
}

watch(
  () => props.streaming,
  async () => {
    await nextTick();
    measureHeight();
  },
);

onMounted(async () => {
  await nextTick();
  measureHeight();
  if (typeof ResizeObserver !== 'undefined' && bodyRef.value) {
    resizeObserver = new ResizeObserver(() => {
      measureHeight();
    });
    resizeObserver.observe(bodyRef.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  resizeObserver = null;
});
</script>

<template>
  <div class="relative">
    <div
      ref="bodyRef"
      class="transition-[max-height] duration-200"
      :class="isCollapsed ? 'overflow-hidden' : ''"
      :style="isCollapsed ? { maxHeight: `${collapsedHeight}px` } : undefined"
    >
      <slot />
    </div>

    <div
      v-if="isCollapsed"
      class="pointer-events-none absolute inset-x-0 bottom-8 h-16 bg-gradient-to-t from-slate-50 via-slate-50/85 to-transparent"
    />

    <div v-if="needsCollapse" class="mt-2 flex justify-center">
      <button
        type="button"
        class="inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[11px] font-medium bg-white border border-blue-200/80 text-blue-600 hover:bg-blue-50/80 hover:border-blue-300 shadow-2xs transition cursor-pointer"
        @click="expanded = !expanded"
      >
        <el-icon :size="12">
          <ArrowUp v-if="expanded" />
          <ArrowDown v-else />
        </el-icon>
        <span>{{ expanded ? '收起' : '展开完整回复' }}</span>
      </button>
    </div>
  </div>
</template>
