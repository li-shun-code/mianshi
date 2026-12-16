<script setup lang="ts">
defineProps<{
  visible: boolean;
  challenge: string;
  action: string;
  result: string;
  previewText: string;
}>();

defineEmits<{
  (e: 'close'): void;
  (e: 'update:challenge', val: string): void;
  (e: 'update:action', val: string): void;
  (e: 'update:result', val: string): void;
  (e: 'submit'): void;
}>();
</script>

<template>
  <el-dialog :model-value="visible" title="写一条项目亮点" width="480px" @close="$emit('close')">
    <div class="space-y-3">
      <p>围绕岗位要求，写清个人贡献。没有统计数据时，可写验收结果。</p>
      <el-input :model-value="challenge" placeholder="遇到了什么问题？" @update:model-value="$emit('update:challenge', $event)" />
      <el-input :model-value="action" placeholder="你具体做了什么？" @update:model-value="$emit('update:action', $event)" />
      <el-input :model-value="result" placeholder="效果如何验证？" @update:model-value="$emit('update:result', $event)" />
      <p v-if="challenge.trim() && action.trim() && result.trim()" class="p-3 bg-slate-50 border border-slate-200 rounded-lg break-words text-slate-800">
        {{ previewText }}
      </p>
    </div>
    <template #footer>
      <el-button
        type="primary"
        :disabled="!challenge.trim() || !action.trim() || !result.trim()"
        @click="$emit('submit')"
      >
        写入项目亮点
      </el-button>
    </template>
  </el-dialog>
</template>
