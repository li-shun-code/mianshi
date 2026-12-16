<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue';
import { tauriApi, type AgentTarget } from '../api/tauri';

const props = defineProps<{ project: string; selected: AgentTarget | null; readOnly: boolean; disabled: boolean }>();
const emit = defineEmits<{ choose: [target: AgentTarget | null] }>();
const targets = ref<AgentTarget[]>([]);
const refreshing = ref(false);
const notice = ref('');
let disposed = false;
onBeforeUnmount(() => { disposed = true; });

async function discover() {
  if (props.disabled || refreshing.value) return;
  refreshing.value = true;
  notice.value = '';
  targets.value = [];
  try {
    const result = await tauriApi.projectAgentTargets(props.project);
    if (disposed) return;
    targets.value = result.targets;
    if (!result.targets.length) notice.value = '没有可选的普通根仓或直属仓库。不支持 worktree、链接及 packed refs。';
    else if (result.limited || result.skipped) notice.value = '仅列出已核实的普通仓库。不支持 worktree、链接及 packed refs。';
  } catch (error) {
    if (!disposed) notice.value = String(error);
  } finally {
    refreshing.value = false;
  }
}

function choose(event: Event) {
  const revision = (event.target as HTMLSelectElement).value;
  const target = targets.value.find(item => item.revision === revision);
  if (target && !props.disabled) emit('choose', target);
}
</script>

<template>
  <div class="mb-1.5 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-xs text-slate-600" data-testid="task-repo">
    <button type="button" class="rounded px-1.5 py-1 hover:bg-slate-100 disabled:opacity-50"
      :disabled="refreshing || disabled" @click="discover">
      {{ refreshing ? '读取中…' : selected || targets.length ? '刷新仓库' : '选择任务仓库' }}
    </button>
    <select v-if="targets.length" class="min-w-0 max-w-[60%] rounded border border-slate-200 bg-white p-1"
      aria-label="选择编码仓库" :disabled="disabled || refreshing" :value="selected?.revision || ''" @change="choose">
      <option value="" disabled>{{ selected ? '重新选仓' : '指定单仓（可选）' }}</option>
      <option v-for="t in targets" :key="t.revision" :value="t.revision" :title="t.root">
        {{ t.root.split(/[\\/]/).pop() }}{{ t.root === project ? ' · 根仓' : '' }}
      </option>
    </select>
    <button v-if="selected" type="button" class="rounded px-1 py-1 hover:bg-slate-100 disabled:opacity-50"
      :disabled="disabled || refreshing" @click="emit('choose', null)">恢复项目范围</button>
    <span v-if="notice" class="break-all text-amber-800" role="status">{{ notice }}</span>
    <div v-if="selected" class="basis-full break-all px-1" role="status">
      <span class="font-medium text-slate-800">任务仓：{{ selected.root }}</span>
      <span class="ml-2">{{ readOnly ? '仅此仓 · 独立提问 · 只读，不能修改或测试' : '仅此仓 · 独立提问 · 无终端 · 修改与 Maven 测试须确认' }}</span>
    </div>
  </div>
</template>
