<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import { Connection, Cpu, Plus, Delete } from '@element-plus/icons-vue';
import { useAiProviderStore } from '../utils/aiProviderStore';
import {
  loadMultiEngineTeamConfig,
  ORCHESTRATION_PRESETS,
  saveMultiEngineTeamConfig,
  type MultiEngineStageConfig,
} from '../utils/multiEngineOrchestrator';

const props = defineProps<{
  modelValue: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', value: boolean): void;
  (e: 'launch-team', payload: { task: string; stages: MultiEngineStageConfig[] }): void;
}>();

const visible = computed({
  get: () => props.modelValue,
  set: (v: boolean) => emit('update:modelValue', v),
});

const { providers, ensureProvidersLoaded } = useAiProviderStore();
const selectedPresetId = ref('dev-triad');
const stages = ref<MultiEngineStageConfig[]>([]);
const teamTaskInput = ref('');

function loadState() {
  const cfg = loadMultiEngineTeamConfig();
  selectedPresetId.value = cfg.presetId;
  stages.value = cfg.stages.map((s) => ({ ...s }));
}

function applyPreset(presetId: string) {
  const found = ORCHESTRATION_PRESETS.find((p) => p.id === presetId);
  if (!found) return;
  selectedPresetId.value = found.id;
  stages.value = found.stages.map((s, idx) => ({
    ...s,
    // 智能默认分配：如果用户配置了多个引擎，自动轮询绑定不同引擎展示分工效果
    providerId: providers.value.length > 1 ? providers.value[idx % providers.value.length].id : null,
  }));
}

function addStage() {
  stages.value.push({
    id: `stage_${Date.now().toString(36)}`,
    roleName: `协作成员 ${stages.value.length + 1}`,
    providerId: null,
    instruction: '基于前序产出完成本阶段分析或实现。',
  });
}

function removeStage(idx: number) {
  if (stages.value.length <= 1) return;
  stages.value.splice(idx, 1);
}

function handleSaveOnly() {
  saveMultiEngineTeamConfig({
    presetId: selectedPresetId.value,
    stages: stages.value,
  });
  ElMessage.success('已保存多引擎分工配置');
  visible.value = false;
}

function handleLaunch() {
  const task = teamTaskInput.value.trim();
  if (!task) {
    ElMessage.warning('请输入要交给多引擎团队协同完成的任务');
    return;
  }
  saveMultiEngineTeamConfig({
    presetId: selectedPresetId.value,
    stages: stages.value,
  });
  emit('launch-team', {
    task,
    stages: stages.value.map((s) => ({ ...s })),
  });
  teamTaskInput.value = '';
  visible.value = false;
}

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      void ensureProvidersLoaded();
      loadState();
    }
  },
);
</script>

<template>
  <el-dialog
    v-model="visible"
    title="多引擎分工协同（参考 T3 Code 控制面）"
    width="min(720px, 92vw)"
    top="4vh"
    destroy-on-close
  >
    <div class="space-y-4 max-h-[62vh] overflow-y-auto pr-1">
      <div class="rounded-xl bg-[#F7F8FA] border border-slate-200/80 p-3 text-xs text-slate-600 leading-relaxed">
        为不同职责阶段绑定不同引擎（如 <strong class="text-[#1F2937]">Claude Code 架构规划 → Codex 编码实现 → Pi/API 红队审查</strong>）。系统会自动按顺序无感热切换引擎、传递前序产出，完成后自动恢复你的原主引擎。
      </div>

      <!-- 协同预设模板 -->
      <div class="space-y-1.5">
        <div class="text-xs font-semibold text-[#1F2937]">选择协同预设</div>
        <div class="grid grid-cols-1 sm:grid-cols-3 gap-2">
          <button
            v-for="preset in ORCHESTRATION_PRESETS"
            :key="preset.id"
            type="button"
            class="rounded-xl border p-2.5 text-left transition cursor-pointer"
            :class="
              selectedPresetId === preset.id
                ? 'border-[#336699] bg-[#336699]/5'
                : 'border-slate-200/80 bg-white hover:border-slate-300'
            "
            @click="applyPreset(preset.id)"
          >
            <div class="text-xs font-semibold text-[#1F2937]">{{ preset.name }}</div>
            <div class="text-[11px] text-slate-500 mt-1 line-clamp-2">{{ preset.description }}</div>
          </button>
        </div>
      </div>

      <!-- 阶段与引擎绑定 -->
      <div class="space-y-2">
        <div class="flex items-center justify-between">
          <div class="text-xs font-semibold text-[#1F2937] flex items-center gap-1.5">
            <el-icon :size="14" class="text-[#336699]"><Connection /></el-icon>
            <span>接力分工阶段（共 {{ stages.length }} 步）</span>
          </div>
          <el-button size="small" text :icon="Plus" @click="addStage">增加阶段</el-button>
        </div>

        <div class="space-y-2 max-h-[240px] overflow-y-auto pr-1">
          <div
            v-for="(st, idx) in stages"
            :key="st.id"
            class="rounded-xl border border-slate-200/80 bg-white p-3 space-y-2"
          >
            <div class="flex items-center gap-2">
              <span class="w-5 h-5 rounded-full bg-[#336699]/10 text-[#336699] text-[11px] font-semibold flex items-center justify-center shrink-0">
                {{ idx + 1 }}
              </span>
              <el-input v-model="st.roleName" size="small" placeholder="角色名称" class="flex-1" />
              <el-select
                v-model="st.providerId"
                size="small"
                clearable
                placeholder="跟随当前主引擎"
                class="w-56"
              >
                <el-option
                  v-for="p in providers"
                  :key="p.id"
                  :label="`${p.name}${p.modelName ? ' · ' + p.modelName : ''}`"
                  :value="p.id"
                />
              </el-select>
              <el-button
                v-if="stages.length > 1"
                text
                size="small"
                type="danger"
                :icon="Delete"
                @click="removeStage(idx)"
              />
            </div>
            <el-input
              v-model="st.instruction"
              size="small"
              placeholder="本阶段职责说明..."
            />
          </div>
        </div>
      </div>

      <!-- 协同任务输入 -->
      <div class="space-y-1.5">
        <div class="text-xs font-semibold text-[#1F2937] flex items-center gap-1.5">
          <el-icon :size="14" class="text-[#336699]"><Cpu /></el-icon>
          <span>直接下发协同任务（可选）</span>
        </div>
        <el-input
          v-model="teamTaskInput"
          type="textarea"
          :rows="3"
          placeholder="例如：帮我设计并实现一个支持并发限流与幂等重试的订单回调服务，并做红队代码审查"
        />
      </div>
    </div>

    <template #footer>
      <div class="flex items-center justify-between w-full">
        <el-button @click="handleSaveOnly">仅保存分工配置</el-button>
        <div class="flex gap-2">
          <el-button @click="visible = false">取消</el-button>
          <el-button type="primary" @click="handleLaunch">启动多引擎接力执行</el-button>
        </div>
      </div>
    </template>
  </el-dialog>
</template>
