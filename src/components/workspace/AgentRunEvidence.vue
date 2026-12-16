<script setup lang="ts">
import { agentRunLabels, agentTestPresets, type AgentRun } from '../../utils/agentRunEvidence';

defineProps<{ runs: AgentRun[] }>();
</script>

<template>
  <div v-if="runs.length" class="agent-runs" data-testid="native-agent-console" aria-label="本轮对话测试">
    <div class="heading">
      <strong>本轮对话测试</strong>
      <span>仅当前桌面 · {{ agentTestPresets[runs[0].preset] }}</span>
    </div>
    <p class="target" :title="runs[0].workspaceRoot">{{ runs[0].workspaceRoot }}</p>
    <details v-for="run in runs" :key="run.runId" :data-phase="run.phase">
      <summary>
        <span>{{ run.phase === 'baseline' ? '首次测试' : '修改后复测' }}</span>
        <span :class="run.status" aria-live="polite">
          {{ agentRunLabels[run.status] }}<template v-if="run.exitCode !== null"> · 退出码 {{ run.exitCode }}</template>
        </span>
      </summary>
      <pre v-if="run.stdout || run.stderr" tabindex="0"><span v-if="run.stdout">{{ run.stdout }}</span><span v-if="run.stderr" class="failed">{{ '[stderr]\n' + run.stderr }}</span></pre>
      <p v-else class="notice">尚无输出。</p>
      <p v-if="run.truncated" class="notice">输出过长，已截断。</p>
    </details>
    <p class="notice">结果仅对应当时的运行，不代表当前改动已验证。日志不保存、不发送给模型。</p>
  </div>
</template>

<style scoped>
.agent-runs { margin: 8px 18px 10px; border: 1px solid #dbe2ea; border-radius: 7px; color: #536780; min-width: 0; }
.heading, summary { display: flex; align-items: center; justify-content: space-between; gap: 6px 12px; flex-wrap: wrap; }
.heading { padding: 8px 9px 3px; }
.heading strong, summary { color: #243b55; }
.target { padding: 0 9px 7px; overflow-wrap: anywhere; }
details { border-top: 1px solid #edf1f6; }
summary { padding: 6px 9px; cursor: pointer; }
summary > span:first-child::before { content: '›'; display: inline-block; width: 12px; }
details[open] > summary > span:first-child::before { transform: rotate(90deg); transform-origin: 3px center; }
pre { max-height: 180px; overflow: auto; margin: 0 8px 6px; padding: 6px; background: #f7f9fc; white-space: pre-wrap; overflow-wrap: anywhere; }
.notice { margin: 5px 9px; font-size: 11px; }
.succeeded { color: #166534; }
.failed, .timeout, .rejected { color: #9b3730; }
</style>
