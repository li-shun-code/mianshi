<template>
  <el-drawer
    :model-value="visible"
    title="SDD + TDD 工程工作流"
    size="460px"
    append-to-body
    @update:model-value="$emit('update:visible', $event)"
  >
    <div class="space-y-4 text-slate-800">
      <!-- Status overview card -->
      <div class="rounded-xl border border-slate-200 bg-[#F7F8FA] p-3.5 space-y-2.5">
        <div class="flex items-center justify-between gap-2">
          <div class="text-xs font-semibold text-slate-800">
            {{ state?.initialized ? (state.activeFeature || '已初始化（暂无活跃特性）') : '尚未初始化 .sdd/ 工作流' }}
          </div>
          <span
            class="px-2 py-0.5 rounded-md text-[11px] font-semibold"
            :class="state?.initialized
              ? 'bg-[#336699]/10 text-[#336699]'
              : 'bg-slate-200 text-slate-600'"
          >
            {{ state?.phase || 'UNINITIALIZED' }}
          </span>
        </div>

        <!-- Stage progression strip -->
        <div class="grid grid-cols-5 gap-1.5 pt-1">
          <div
            v-for="stage in SDD_STAGE_STEPS"
            :key="stage.key"
            class="rounded-lg border px-2 py-1.5 text-center transition-colors"
            :class="isStageActive(stage.phases)
              ? 'border-[#336699] bg-[#336699] text-white'
              : isStagePassed(stage.phases)
                ? 'border-emerald-200 bg-emerald-50 text-emerald-700'
                : 'border-slate-200 bg-white text-slate-500'"
          >
            <div class="text-[11px] font-semibold">{{ stage.label }}</div>
          </div>
        </div>

        <div v-if="state?.initialized" class="flex items-center justify-between text-[11px] text-slate-500 pt-1">
          <span>Spec: {{ state.specApproved ? '已锁定' : '未锁定' }} · Plan: {{ state.planApproved ? '已锁定' : '未锁定' }}</span>
          <span v-if="state.tasksTotal > 0">任务进度 {{ state.tasksCompleted }}/{{ state.tasksTotal }}</span>
        </div>
      </div>

      <!-- Quick workflow actions -->
      <div class="space-y-2">
        <div class="text-xs font-semibold text-slate-700">快捷工程动作</div>
        <div class="grid grid-cols-2 gap-2">
          <button
            v-if="!state?.hasConstitution"
            type="button"
            :disabled="initializing"
            class="px-3 py-2 rounded-lg bg-[#336699] text-white text-xs font-medium hover:bg-[#28527A] disabled:opacity-50 transition-colors"
            @click="handleInitConstitution"
          >
            {{ initializing ? '正在初始化…' : '初始化宪章' }}
          </button>
          <button
            type="button"
            class="px-3 py-2 rounded-lg border border-slate-200 bg-white text-slate-700 text-xs font-medium hover:bg-slate-50 transition-colors"
            @click="$emit('trigger-new-feature')"
          >
            启动新特性（Spec）
          </button>
          <button
            type="button"
            class="px-3 py-2 rounded-lg border border-slate-200 bg-white text-slate-700 text-xs font-medium hover:bg-slate-50 transition-colors"
            @click="$emit('trigger-bugfix')"
          >
            发起 Bugfix
          </button>
          <button
            v-if="state?.initialized"
            type="button"
            class="px-3 py-2 rounded-lg bg-[#336699] text-white text-xs font-medium hover:bg-[#28527A] transition-colors"
            @click="$emit('trigger-advance-phase')"
          >
            推进下一阶段
          </button>
        </div>
      </div>

      <!-- Constitution preview or editor -->
      <div class="space-y-2">
        <div class="flex items-center justify-between">
          <span class="text-xs font-semibold text-slate-700">项目宪章 (.sdd/constitution.md)</span>
          <button
            type="button"
            class="text-[11px] text-[#336699] hover:underline"
            @click="$emit('refresh')"
          >刷新状态</button>
        </div>

        <template v-if="state?.hasConstitution">
          <pre class="p-3 rounded-xl border border-slate-200 bg-slate-50 text-[11px] text-slate-700 whitespace-pre-wrap leading-relaxed max-h-[340px] overflow-y-auto">{{ state.constitutionPreview }}</pre>
        </template>
        <template v-else>
          <p class="text-[11px] text-slate-500">
            未检测到 `.sdd/constitution.md`。可直接编辑下方默认模板并点击「初始化宪章」一键落盘到项目根目录。
          </p>
          <textarea
            v-model="draftConstitution"
            rows="11"
            class="w-full rounded-xl border border-slate-200 bg-white p-3 text-xs font-mono text-slate-800 focus:outline-none focus:border-[#336699]"
          />
        </template>
      </div>
    </div>
  </el-drawer>
</template>

<script setup lang="ts">
import { ref } from 'vue';
import {
  DEFAULT_CONSTITUTION_TEMPLATE,
  SDD_PHASES,
  SDD_STAGE_STEPS,
  type ProjectSddStateView,
} from '../utils/sddWorkflowStore';

const props = defineProps<{
  visible: boolean;
  state: ProjectSddStateView | null;
  initializing?: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:visible', val: boolean): void;
  (e: 'init-constitution', content: string): void;
  (e: 'trigger-new-feature'): void;
  (e: 'trigger-bugfix'): void;
  (e: 'trigger-advance-phase'): void;
  (e: 'refresh'): void;
}>();

const draftConstitution = ref(DEFAULT_CONSTITUTION_TEMPLATE);

function isStageActive(phases: readonly string[]): boolean {
  const cur = (props.state?.phase || '').toUpperCase();
  return phases.includes(cur);
}

function isStagePassed(phases: readonly string[]): boolean {
  const cur = (props.state?.phase || '').toUpperCase();
  const curIdx = (SDD_PHASES as readonly string[]).indexOf(cur);
  if (curIdx < 0) return false;
  const maxStageIdx = Math.max(
    ...phases.map((p) => (SDD_PHASES as readonly string[]).indexOf(p)),
  );
  return curIdx > maxStageIdx;
}

function handleInitConstitution() {
  emit('init-constitution', draftConstitution.value.trim() || DEFAULT_CONSTITUTION_TEMPLATE);
}
</script>
