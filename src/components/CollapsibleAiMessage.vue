<script setup lang="ts">
withDefaults(
  defineProps<{
    streaming?: boolean;
    collapseThreshold?: number;
    collapsedHeight?: number;
  }>(),
  {
    streaming: false,
    collapseThreshold: 0,
    collapsedHeight: 0,
  },
);
</script>

<template>
  <div class="w-full">
    <slot />
  </div>
</template>
