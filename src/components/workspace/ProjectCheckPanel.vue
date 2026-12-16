<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { ArrowRight, FolderOpened, Loading, VideoPlay } from '@element-plus/icons-vue';
import { isTauriRuntime, tauriApi, type ProjectCheckResult } from '../../api/tauri';

const props = defineProps<{ directory: string; sessionKey: string; disabled: boolean }>();
defineEmits<{ (e: 'pick'): void }>();
const presets = [
  { id: 'status', label: '工作区状态', command: 'git status --short --branch --ignore-submodules=all -- .' },
  { id: 'changes', label: '改动统计', command: 'git diff --stat HEAD -- .' },
  { id: 'check', label: '空白检查', command: 'git diff --check HEAD -- .' },
  { id: 'history', label: '最近提交', command: 'git log -8 --oneline -- .' },
  { id: 'npm-test', label: 'Node 测试', command: 'npm --offline test' },
  { id: 'cargo-test', label: 'Rust 测试', command: 'cargo test --offline --locked' },
  { id: 'maven-test', label: 'Java 测试', command: 'mvn -o test' },
] as const;
type Entry = ProjectCheckResult & { command: string; at: string };
const stateText = { succeeded: '完成', failed: '失败', cancelled: '已停止', timeout: '超时' };
const native = isTauriRuntime();
const bucket = 'local-only:project-check:v1:' + JSON.stringify([props.sessionKey, props.directory]);
const expanded = ref(false);
const active = ref<string>('');
const stopping = ref(false);
const error = ref('');
const selected = ref(0);
const plan = computed(() => presets[selected.value]);
const isTest = computed(() => plan.value.id.endsWith('-test'));
const live = ref('');
const entries = ref<Entry[]>([]);
const index = ref(0);
const last = computed(() => entries.value[index.value]);
try {
  const rows = JSON.parse(localStorage.getItem(bucket) || '[]');
  if (Array.isArray(rows)) entries.value = rows.filter(row => row && Object.prototype.hasOwnProperty.call(stateText, row.status)).slice(0, 5);
} catch { /* Storage is optional; a failed read must never prevent running. */ }


type LocalAgentEvent = {
  kind: 'started' | 'process_starting' | 'process_output' | 'finished';
  owner?: { threadId: string; turnId: string };
  runId: string;
  seq: number;
  processId?: string;
  stderr?: boolean;
  bytes?: number[];
  status?: string;
  exitCode?: number | null;
  truncated?: boolean;
};
const agentLog = ref<{
  runId: string; turnId: string; seq: number; processId?: string;
  status?: string; exitCode?: number | null; truncated?: boolean;
  stdout: string; stderr: string;
} | null>(null);
let decoderPair = [new TextDecoder(), new TextDecoder()];
let unlistenAgentLog: UnlistenFn | undefined;
let disposed = false;
onMounted(async () => {
  if (!native) return;
  try {
    const off = await listen<LocalAgentEvent>('workspace-task-event', ({ payload: e }) => {
      if (disposed || !e.owner || e.owner.threadId !== props.sessionKey) return;
      if (e.kind === 'started') {
        decoderPair = [new TextDecoder(), new TextDecoder()];
        agentLog.value = { runId: e.runId, turnId: e.owner.turnId, seq: e.seq, stdout: '', stderr: '' };
        return;
      }
      const scope = agentLog.value;
      if (!scope || scope.runId !== e.runId || scope.turnId !== e.owner.turnId ||
          e.seq <= scope.seq || scope.status) return;
      scope.seq = e.seq;
      if (e.kind === 'process_starting' && e.processId) {
        scope.processId = e.processId;
      } else if (e.kind === 'process_output' && scope.processId &&
                 scope.processId === e.processId && e.bytes) {
        const side = e.stderr ? 'stderr' : 'stdout';
        scope[side] += decoderPair[e.stderr ? 1 : 0].decode(new Uint8Array(e.bytes), { stream: true });
      } else if (e.kind === 'finished') {
        scope.stdout += decoderPair[0].decode();
        scope.stderr += decoderPair[1].decode();
        scope.status = e.status;
        scope.exitCode = e.exitCode;
        scope.truncated = e.truncated;
      }
    });
    if (disposed) off(); else unlistenAgentLog = off;
  } catch {
    // Optional disclosure; never route raw output through the shared Web fallback.
  }
});

function open() { expanded.value = true; }
defineExpose({ open });

async function run() {
  if (active.value || props.disabled || !native || !props.directory) return;
  const taskId = Array.from(crypto.getRandomValues(new Uint32Array(4)), n => n.toString(16).padStart(8, '0')).join('');
  const job = plan.value;
  expanded.value = true;
  active.value = taskId;
  error.value = '';
  live.value = '';
  let unlisten: (() => void) | undefined;
  try {
    if (isTest.value) {
      const streams = [new TextDecoder(), new TextDecoder()];
      unlisten = await tauriApi.onProjectCheckOutput((p) => {
        if (p.taskId !== taskId || active.value !== taskId) return;
        live.value += streams[p.stderr ? 1 : 0].decode(new Uint8Array(p.bytes), { stream: true });
      });
    }
    if (stopping.value) return;
    const result = await tauriApi.runProjectCheck(props.directory, taskId, job.id);
    entries.value = [{ ...result, command: job.command, at: new Date().toLocaleTimeString() }, ...entries.value].slice(0, 5);
    index.value = 0;
    try { localStorage.setItem(bucket, JSON.stringify(entries.value)); }
    catch { error.value = '本机存储空间不足，本次检查记录仅在当前窗口可见。'; }
  } catch (err) {
    error.value = String(err);
  } finally {
    unlisten?.();
    active.value = '';
    stopping.value = false;
  }
}
async function stop() {
  if (!active.value || stopping.value) return;
  stopping.value = true;
  try {
    const ok = await tauriApi.cancelAiStream('local-check:' + active.value);
    if (!ok && active.value) throw new Error('未找到运行任务');
  } catch (err) {
    stopping.value = false;
    error.value = '停止未确认：' + String(err);
  }
}
function clearHistory() {
  try { localStorage.removeItem(bucket); entries.value = []; index.value = 0; error.value = ''; }
  catch { error.value = '无法清除本地历史'; }
}
onBeforeUnmount(() => {
  disposed = true;
  unlistenAgentLog?.();
  agentLog.value = null;
  void stop();
});
</script>

<template>
  <section v-show="expanded || active" class="checks" data-testid="project-check" aria-label="本地项目检查">
    <div class="bar">
      <button type="button" class="opener" aria-label="收起检查" :disabled="!!active" :aria-expanded="expanded" @click="expanded = !expanded">
        <ArrowRight class="arrow" :class="{ down: expanded }" />
        <span class="prompt">›_</span> 收起
      </button>
      <button type="button" class="dir" :disabled="!!active || !native" :title="directory || '选择仓库根目录'" @click="$emit('pick')">
        <FolderOpened /> <span>{{ directory || '选择项目目录' }}</span>
      </button>
      <span v-if="active" class="indicator"><Loading class="animate-spin" /> {{ stopping ? '正在停止' : '运行中' }}</span>
      <span v-else-if="entries.length" class="indicator" :class="entries[0].status">{{ stateText[entries[0].status] }} · {{ entries[0].elapsedMs }} ms</span>
    </div>
    <div v-if="expanded" class="body">
      <p v-if="!native" class="notice">仅桌面端可在本机执行检查。网页版不会代为执行命令。</p>
      <p v-else-if="!directory" class="notice">选择项目根目录后即可检查 Git 或运行项目测试，无需配置 AI。</p>
      <template v-else>
        <div class="bar commands">
          <select v-model="selected" :disabled="!!active" aria-label="选择检查命令">
            <option v-for="(item, i) in presets" :key="item.id" :value="i">{{ item.label }}</option>
          </select>
          <code :title="plan.command">{{ plan.command }}</code>
          <button v-if="active" type="button" class="run stop" :disabled="stopping" @click="stop">停止</button>
          <button v-else type="button" class="run" :disabled="disabled" @click="run">
            <VideoPlay /> {{ isTest ? '检查并授权' : '确认运行' }}
          </button>
        </div>
        <p v-if="isTest && !disabled" class="notice failed">目录：{{ directory }}。将执行项目代码和脚本，可能写文件或联网，需要在系统窗口单独确认。</p>
        <p class="notice">{{ disabled ? '当前是只读规划，请先切换到逐项审批。' : '结果不发送给模型，按会话在本机保留最近 5 次。' }}</p>
        <p v-if="error" role="alert" class="notice failed">{{ error }}</p>
        <details v-if="agentLog && native" class="output" data-testid="native-agent-console">
          <summary class="bar meta">对话测试输出（仅当前桌面）
            <span v-if="agentLog.status">{{ ({ denied:'未批准', rejected:'已拦截', unconfirmed:'未确认' } as Record<string,string>)[agentLog.status] || stateText[agentLog.status as keyof typeof stateText] || '已结束' }} · 退出码 {{ agentLog.exitCode ?? '无' }}</span>
            <span v-else>本机任务中</span>
          </summary>
          <p class="notice">日志不写入历史、不同步，也不会发送给模型。切换会话后不保留。</p>
          <pre v-if="agentLog.stdout || agentLog.stderr" tabindex="0"><span v-if="agentLog.stdout">{{ agentLog.stdout }}</span><span v-if="agentLog.stderr" class="stderr">{{ '[stderr]\n' + agentLog.stderr }}</span><span v-if="agentLog.truncated" class="stderr">输出过长，已截断。</span></pre>
        </details>
        <div v-if="active || last" class="output">
          <div class="bar meta">
            <span v-if="active" aria-live="polite">{{ stopping ? '等待进程退出…' : isTest ? (live ? '测试中，最长 180 秒…' : '等待授权或首段输出…') : '正在运行，最长 30 秒…' }}</span>
            <template v-else-if="last">
              <select v-model="index" aria-label="历史结果">
                <option v-for="(item, i) in entries" :key="i" :value="i">{{ item.at }} · {{ item.command }}</option>
              </select>
              <span :class="last.status" aria-live="polite">{{ stateText[last.status] }} · 退出码 {{ last.exitCode ?? '无' }} · {{ last.elapsedMs }} ms</span>
              <button type="button" class="link" @click="clearHistory">清空记录</button>
            </template>
          </div>
          <pre v-if="active && live" tabindex="0">{{ live }}</pre>
          <pre v-if="!active && last" tabindex="0"><span v-if="last.stdout">{{ last.stdout }}</span><span v-if="last.stderr" class="stderr">{{ '[stderr]\n' + last.stderr }}</span><span v-if="!last.stdout && !last.stderr">（无输出）</span><span v-if="last.truncated" class="stderr">输出过长，已截断。</span></pre>
        </div>
      </template>
    </div>
  </section>
</template>

<style scoped>
.checks { flex: none; min-width: 0; background: #fff; border-bottom: 1px solid #e4e9ef; color: #536780; font-size: 12px; }
.bar, button, .indicator { display: flex; align-items: center; gap: 7px; min-width: 0; }
.bar { min-height: 37px; padding: 0 19px; gap: 14px; }
@media (max-width: 560px) {
  .bar { padding-inline: 10px; gap: 8px; }
  .commands { flex-wrap: wrap; }
  .commands code { order: 1; flex: 0 0 100%; white-space: normal; overflow-wrap: anywhere; }
}
button, select { cursor: pointer; white-space: nowrap; }
button:disabled, select:disabled { cursor: not-allowed; opacity: .55; }
button:not(:disabled):hover, .link { color: #336699; }
svg { width: 14px; height: 14px; flex: none; }
.opener { flex: none; color: #243b55; font-weight: 600; }
.prompt { font: 700 15px monospace; color: #336699; }
.arrow { width: 10px; transition: transform .12s; }
.down { transform: rotate(90deg); }
.dir span, code, select { text-overflow: ellipsis; overflow: hidden; white-space: nowrap; min-width: 0; }
.dir { flex: 1; }
.link, .indicator, .run { flex: none; }
.commands { background: #f7f9fc; padding-block: 7px; border-block: 1px solid #edf1f6; }
select { padding: 4px 6px; border: 1px solid #dbe2ea; border-radius: 5px; background: #fff; }
code { flex: 1; font-size: 11px; color: #26384b; }
.run { background: #336699; border-radius: 6px; padding: 6px 11px; color: #fff !important; }
.run:hover { background: #274e75; }
.stop { background: #ab453f; }
.notice { margin: 7px 20px; font-size: 11px; }
.output { margin: 0 18px 10px; border: 1px solid #dbe2ea; border-radius: 7px; overflow: hidden; }
.meta { padding: 4px 9px; font-size: 11px; justify-content: space-between; white-space: nowrap; }
.meta select { max-width: 55%; border: 0; }
pre { background: #162637; color: #e5eff8; font-size: 12px; line-height: 1.6; margin: 0; padding: 10px 15px; overflow: auto; max-height: min(19vh, 164px); white-space: pre-wrap; overflow-wrap: anywhere; }
.stderr { display: block; color: #ffbdab; }
.failed, .timeout { color: #ac392e; }
.succeeded { color: #0c765d; }
</style>
