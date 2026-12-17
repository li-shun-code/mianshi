<template>
  <div
    class="rounded-xl border px-4 py-3 shadow-sm transition-colors"
    :class="riskBorderClass"
    data-testid="tool-approval-card"
  >
    <div class="flex items-start justify-between gap-3">
      <div class="flex items-center gap-2 min-w-0">
        <span
          class="inline-flex items-center rounded-md px-2 py-0.5 text-[11px] font-semibold tracking-wide shrink-0"
          :class="riskBadgeClass"
        >
          {{ riskLabel }}
        </span>
        <span class="text-xs font-mono text-slate-600 dark:text-slate-300 truncate">
          {{ approval.toolName }}
        </span>
      </div>
      <span class="text-[11px] text-slate-400 shrink-0">审批授权</span>
    </div>

    <p class="mt-2 text-sm font-medium text-slate-800 dark:text-slate-100 leading-snug">
      {{ approval.summary }}
    </p>

    <div
      v-if="approval.cwd"
      class="mt-1.5 text-[11px] font-mono text-slate-500 dark:text-slate-400 truncate"
      :title="approval.cwd"
    >
      工作目录：{{ approval.cwd }}
    </div>

    <pre
      v-if="approval.detail"
      class="mt-2 max-h-40 overflow-auto rounded-lg bg-slate-900/95 px-3 py-2 text-[12px] leading-relaxed text-slate-100 font-mono whitespace-pre-wrap break-all"
    >{{ approval.detail }}</pre>

    <div class="mt-3 flex flex-wrap items-center gap-2">
      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-emerald-700 disabled:opacity-50 transition-colors cursor-pointer"
        :disabled="submitting"
        data-testid="tool-approval-allow-once"
        @click="$emit('decide', 'allow_once')"
      >
        允许一次
      </button>

      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-lg border border-[#336699]/40 bg-[#336699]/10 px-3 py-1.5 text-xs font-medium text-[#336699] hover:bg-[#336699]/15 disabled:opacity-50 transition-colors cursor-pointer"
        :disabled="submitting"
        data-testid="tool-approval-allow-session"
        @click="$emit('decide', 'allow_session')"
      >
        本会话允许
      </button>

      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-lg border border-rose-300 dark:border-rose-700 bg-white dark:bg-slate-800 px-3 py-1.5 text-xs font-medium text-rose-600 dark:text-rose-400 hover:bg-rose-50 dark:hover:bg-rose-950/40 disabled:opacity-50 transition-colors cursor-pointer"
        :disabled="submitting"
        data-testid="tool-approval-deny"
        @click="$emit('decide', 'deny')"
      >
        拒绝
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import type { ToolApprovalDecision, ToolApprovalRequestPayload } from '../api/tauri';

const props = defineProps<{
  approval: ToolApprovalRequestPayload;
  submitting?: boolean;
}>();

defineEmits<{
  (e: 'decide', decision: ToolApprovalDecision): void;
}>();

const normalizedRisk = computed(() => (props.approval.riskLevel || 'medium').toLowerCase());

const riskLabel = computed(() => {
  if (normalizedRisk.value === 'high') return '高风险操作';
  if (normalizedRisk.value === 'low') return '低风险操作';
  return '写入/执行确认';
});

const riskBadgeClass = computed(() => {
  if (normalizedRisk.value === 'high') {
    return 'bg-rose-100 text-rose-700 dark:bg-rose-900/50 dark:text-rose-300';
  }
  if (normalizedRisk.value === 'low') {
    return 'bg-emerald-100 text-emerald-700 dark:bg-emerald-900/50 dark:text-emerald-300';
  }
  return 'bg-amber-100 text-amber-800 dark:bg-amber-900/50 dark:text-amber-300';
});

const riskBorderClass = computed(() => {
  if (normalizedRisk.value === 'high') {
    return 'border-rose-300/90 bg-rose-50/70 dark:border-rose-800/80 dark:bg-rose-950/25';
  }
  if (normalizedRisk.value === 'low') {
    return 'border-emerald-300/90 bg-emerald-50/60 dark:border-emerald-800/80 dark:bg-emerald-950/20';
  }
  return 'border-amber-300/90 bg-amber-50/70 dark:border-amber-800/80 dark:bg-amber-950/25';
});
</script>
