<script setup lang="ts">
defineProps<{
  containerClass?: string;
}>();
</script>

<template>
  <div :class="containerClass || 'workspace-composer shrink-0'">
    <slot />
  </div>
</template>
