<script setup lang="ts">
import { ElMessage } from 'element-plus';
import { usePluginStore, type PluginId } from '../utils/pluginStore';

const visible = defineModel<boolean>({ default: false });

const emit = defineEmits<{
  (e: 'plugin-toggled', payload: { id: PluginId; enabled: boolean }): void;
}>();

const { plugins, state, setEnabled } = usePluginStore();

function handleToggle(id: PluginId, name: string, nextVal: boolean) {
  setEnabled(id, nextVal);
  emit('plugin-toggled', { id, enabled: nextVal });
  ElMessage.success(nextVal ? `已启用插件「${name}」` : `已禁用插件「${name}」`);
}
</script>

<template>
  <el-dialog
    v-model="visible"
    title="插件中心"
    width="540px"
    append-to-body
    destroy-on-close
  >
    <div class="space-y-4">
      <div class="rounded-xl bg-slate-50 border border-slate-200/80 px-3.5 py-2.5 text-xs text-slate-600 leading-relaxed">
        <span class="font-semibold text-slate-800">内置核心能力：</span>
        多模式对话、可视化回答引擎与「资料库」默认常驻内置。以下场景模块按需启用或禁用，禁用后将从侧边栏与 <code class="px-1 py-0.5 rounded bg-slate-200/70 text-slate-700">/</code> 命令中完全隐藏。
      </div>

      <div class="space-y-2.5">
        <div
          v-for="plugin in plugins"
          :key="plugin.id"
          class="rounded-xl border border-slate-200 bg-white px-4 py-3.5 flex items-center justify-between gap-4 transition hover:border-slate-300"
        >
          <div class="min-w-0 space-y-1">
            <div class="flex items-center gap-2">
              <span class="text-sm font-semibold text-slate-900">{{ plugin.name }}</span>
              <span class="text-[11px] px-1.5 py-0.5 rounded-md bg-slate-100 text-slate-600 font-medium">
                {{ plugin.badge }}
              </span>
              <span class="text-[11px] font-mono text-slate-400">{{ plugin.slashCommand }}</span>
            </div>
            <p class="text-xs text-slate-500 leading-relaxed m-0">
              {{ plugin.description }}
            </p>
          </div>

          <el-switch
            :model-value="state[plugin.id]"
            @update:model-value="(val: string | number | boolean) => handleToggle(plugin.id, plugin.name, Boolean(val))"
          />
        </div>
      </div>
    </div>
  </el-dialog>
</template>
