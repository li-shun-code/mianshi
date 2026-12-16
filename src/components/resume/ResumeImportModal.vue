<script setup lang="ts">
export interface ImportableProjectItem {
  id: string;
  name: string;
  role?: string;
  period?: string;
  techStack?: string;
  projectDir?: string;
}

defineProps<{
  visible: boolean;
  projects: ImportableProjectItem[];
}>();

defineEmits<{
  (e: 'update:visible', val: boolean): void;
  (e: 'import-project', proj: any): void;
}>();
</script>

<template>
  <el-dialog
    :model-value="visible"
    title="从项目库导入项目经历"
    width="560px"
    @update:model-value="$emit('update:visible', $event)"
  >
    <div v-if="projects.length === 0" class="py-8 text-center space-y-2">
      <div class="text-sm font-semibold text-slate-700">项目库中还没有项目</div>
      <p class="text-xs text-slate-500">请先在左侧菜单「项目管理」中新建并梳理项目，再回到这里一键导入。</p>
    </div>
    <div v-else class="space-y-2.5 max-h-[55vh] overflow-y-auto pr-1">
      <div
        v-for="proj in projects"
        :key="proj.id"
        class="p-3.5 rounded-xl border border-slate-200/85 hover:border-[#336699]/60 hover:bg-slate-50/70 transition flex items-start justify-between gap-3"
      >
        <div class="min-w-0 space-y-1">
          <div class="flex items-center gap-2 flex-wrap">
            <span class="font-bold text-sm text-slate-900">{{ proj.name }}</span>
            <span v-if="proj.role" class="text-xs text-[#336699] font-medium">{{ proj.role }}</span>
            <span v-if="proj.period" class="text-[11px] font-mono text-slate-400">{{ proj.period }}</span>
          </div>
          <div v-if="proj.techStack" class="text-[11px] text-slate-600 truncate">技术栈：{{ proj.techStack }}</div>
          <div v-if="proj.projectDir" class="text-[11px] font-mono text-[#336699] truncate">{{ proj.projectDir }}</div>
        </div>
        <el-button size="small" type="primary" plain class="shrink-0" @click="$emit('import-project', proj)">
          导入
        </el-button>
      </div>
    </div>
  </el-dialog>
</template>
