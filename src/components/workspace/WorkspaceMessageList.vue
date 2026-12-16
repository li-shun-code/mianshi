<script setup lang="ts">
defineProps<{
  containerClass?: string;
}>();
</script>

<template>
  <div :class="containerClass || 'workspace-message-list flex-1 min-h-0 flex flex-col'">
    <slot />
  </div>
</template>
