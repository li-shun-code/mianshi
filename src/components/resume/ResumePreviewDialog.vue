<script setup lang="ts">
defineProps<{
  visible: boolean;
  title: string;
}>();

defineEmits<{
  (e: 'update:visible', val: boolean): void;
}>();
</script>

<template>
  <el-dialog
    :model-value="visible"
    :title="`预览简历 · ${title}`"
    width="920px"
    top="4vh"
    @update:model-value="$emit('update:visible', $event)"
  >
    <slot />
  </el-dialog>
</template>
