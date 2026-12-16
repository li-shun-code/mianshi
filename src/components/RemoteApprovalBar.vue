<template>
  <div
    v-if="pendingItems.length > 0"
    class="fixed bottom-4 right-4 z-40 w-[340px] max-w-[calc(100vw-2rem)] rounded-2xl border border-slate-200 bg-white p-3 shadow-lg"
  >
    <div class="mb-2 flex items-center justify-between">
      <div class="flex items-center gap-2 text-xs font-semibold text-slate-800">
        <span class="inline-block h-2 w-2 rounded-full bg-amber-500"></span>
        <span>待远程审批 ({{ pendingItems.length }})</span>
      </div>
      <button
        class="text-[11px] text-slate-500 hover:text-slate-700"
        @click="refreshFromKv"
      >
        同步
      </button>
    </div>

    <div class="max-h-56 space-y-2 overflow-y-auto">
      <div
        v-for="item in pendingItems"
        :key="item.id"
        class="rounded-xl border border-slate-200 bg-slate-50 p-2.5 text-xs"
      >
        <div class="font-medium text-slate-800">{{ item.title }}</div>
        <div v-if="item.summary" class="mt-0.5 line-clamp-2 text-[11px] text-slate-600">
          {{ item.summary }}
        </div>
        <div class="mt-2 flex items-center justify-end gap-1.5">
          <button
            class="rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] text-slate-600 hover:bg-slate-100"
            @click="decide(item.id, 'rejected')"
          >
            拒绝
          </button>
          <button
            class="rounded-lg bg-[#336699] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#2a5580]"
            @click="decide(item.id, 'approved')"
          >
            批准执行
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { ElMessage } from 'element-plus';
import { tauriApi } from '../api/tauri';
import {
  listApprovedUnexecutedApprovals,
  listPendingApprovals,
  REMOTE_APPROVALS_STORAGE_KEY,
  resolveApprovalRequest,
  type RemoteApprovalItem,
} from '../utils/remoteApprovalStore';

const pendingItems = ref<RemoteApprovalItem[]>([]);
const dispatchedIds = new Set<string>();
let timer: ReturnType<typeof setInterval> | null = null;

function dispatchResolvedEvent(item: RemoteApprovalItem, decision: 'approved' | 'rejected') {
  if (dispatchedIds.has(item.id)) return;
  dispatchedIds.add(item.id);
  window.dispatchEvent(
    new CustomEvent('devnote:approval-resolved', {
      detail: { id: item.id, decision, item },
    }),
  );
}

function reloadLocal() {
  pendingItems.value = listPendingApprovals();
  const ready = listApprovedUnexecutedApprovals();
  for (const item of ready) {
    dispatchResolvedEvent(item, 'approved');
  }
}

async function refreshFromKv() {
  try {
    const kv = await tauriApi.syncWebKvGet();
    if (kv && typeof kv[REMOTE_APPROVALS_STORAGE_KEY] === 'string') {
      localStorage.setItem(REMOTE_APPROVALS_STORAGE_KEY, kv[REMOTE_APPROVALS_STORAGE_KEY]);
    }
  } catch {
    // offline or desktop without web server started
  }
  reloadLocal();
}

async function decide(id: string, decision: 'approved' | 'rejected') {
  const next = resolveApprovalRequest(id, decision, tauriApi.isTauriRuntime() ? 'desktop' : 'web-mobile');
  pendingItems.value = next.filter((x) => x.status === 'pending');
  try {
    await tauriApi.syncWebKvSet({
      [REMOTE_APPROVALS_STORAGE_KEY]: JSON.stringify(next),
    });
  } catch {
    // local state already updated
  }
  const resolvedItem = next.find((x) => x.id === id);
  if (resolvedItem) {
    dispatchResolvedEvent(resolvedItem, decision);
  }
  ElMessage.success(decision === 'approved' ? '已批准该远程操作' : '已拒绝该远程操作');
}

onMounted(() => {
  reloadLocal();
  refreshFromKv();
  window.addEventListener('devnote:approvals-updated', reloadLocal);
  timer = setInterval(refreshFromKv, 6000);
});

onBeforeUnmount(() => {
  window.removeEventListener('devnote:approvals-updated', reloadLocal);
  if (timer) clearInterval(timer);
});
</script>
