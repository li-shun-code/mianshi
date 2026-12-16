<script setup lang="ts">
defineProps<{
  containerClass?: string;
}>();
</script>

<template>
  <div :class="containerClass || 'ssh-file-browser-pane space-y-3'">
    <slot />
  </div>
</template>
