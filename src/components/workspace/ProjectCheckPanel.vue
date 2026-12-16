<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { ArrowRight, FolderOpened, Loading, VideoPlay } from '@element-plus/icons-vue';
import { isTauriRuntime, tauriApi } from '../../api/tauri';
import { baseName } from '../../utils/gitReview';
import { lastTests, initialTestRoot, historySummary, testManifests, type LocalCheckEntry, type TestTarget } from '../../utils/projectChecks';

import AgentRunEvidence from './AgentRunEvidence.vue';
import type { AgentRun } from '../../utils/agentRunEvidence';

const props = defineProps<{ directory: string; sessionKey: string; disabled: boolean; agentRuns: AgentRun[] }>();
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
const entries = ref<LocalCheckEntry[]>([]);
const testSummaries = computed(() => lastTests(entries.value));
const targets = ref<TestTarget[]>([]);
const selectedRoot = ref('');
const target = computed(() => targets.value.find(t => t.root === selectedRoot.value));
const scanning = ref(false);
const scanNotice = ref('');
let scanEpoch = 0;
async function discover() {
  const epoch = ++scanEpoch;
  targets.value = [];
  selectedRoot.value = '';
  scanNotice.value = '';
  scanning.value = false;
  error.value = '';
  if (!expanded.value || !native || !isTest.value || !props.directory || props.disabled) return;
  scanning.value = true;
  try {
    const result = await tauriApi.projectTestTargets(props.directory, plan.value.id);
    if (epoch !== scanEpoch || disposed) return;
    targets.value = result.targets;
    selectedRoot.value = initialTestRoot(result.targets);
    if (!result.targets.length) scanNotice.value = '项目根目录和直属 Git 仓库中没有可用的 ' + testManifests[plan.value.id] + '，未运行。';
    if (result.skipped) scanNotice.value += ' 已跳过 ' + result.skipped + ' 个不可用目录或清单。';
    if (result.limited) scanNotice.value += ' 目录过多，部分未展示。';
  } catch (e) {
    if (epoch === scanEpoch && !disposed) error.value = String(e);
  } finally {
    if (epoch === scanEpoch) scanning.value = false;
  }
}
watch([expanded, selected, () => props.disabled], discover, { flush: 'sync' });
const index = ref(0);
const last = computed(() => entries.value[index.value]);
try {
  const rows = JSON.parse(localStorage.getItem(bucket) || '[]');
  if (Array.isArray(rows)) entries.value = rows.filter(row => row && Object.prototype.hasOwnProperty.call(stateText, row.status)).slice(0, 5);
} catch { /* Storage is optional; a failed read must never prevent running. */ }


let disposed = false;

function open() { expanded.value = true; }
defineExpose({ open, testSummaries });

async function run() {
  if (active.value || props.disabled || !native || !props.directory) return;
  const choice = isTest.value ? target.value : undefined;
  if (isTest.value && (!choice || scanning.value)) return;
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
    if (disposed || stopping.value || props.disabled) return;
    const result = await tauriApi.runProjectCheck(props.directory, taskId, job.id, choice);
    if (disposed) return;
    entries.value = [{
      ...result, command: job.command, preset: job.id,
      root: choice?.root || props.directory, at: new Date().toLocaleString(),
    }, ...entries.value].slice(0, 5);
    index.value = 0;
    try { localStorage.setItem(bucket, JSON.stringify(entries.value.map(historySummary))); }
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
      <span v-else-if="entries.length && !isTest" class="indicator" :class="entries[0].status">{{ stateText[entries[0].status] }} · {{ entries[0].elapsedMs }} ms</span>
    </div>
    <div v-if="expanded" class="body">
      <p v-if="!native" class="notice">仅桌面端可在本机执行检查。网页版不会代为执行命令。</p>
      <p v-else-if="!directory" class="notice">选择项目根目录后即可检查 Git 或运行项目测试，无需配置 AI。</p>
      <template v-else>
        <div v-if="isTest && !disabled" class="bar targets">
          <label for="manual-check-target">运行目录</label>
          <select id="manual-check-target" v-model="selectedRoot" :disabled="!!active || scanning || !targets.length" aria-label="选择测试仓库" @change="error = ''">
            <option value="" disabled>{{ scanning ? '查找测试清单…' : '选择本次测试的仓库' }}</option>
            <option v-for="repo in targets" :key="repo.root" :value="repo.root">
              {{ baseName(repo.root) }}{{ repo.primary ? '（项目根目录）' : '' }} · {{ testManifests[plan.id] }}
            </option>
          </select>
          <button type="button" class="link" :disabled="!!active || scanning" @click="discover">刷新目录</button>
        </div>
        <div class="bar commands">
          <select v-model="selected" :disabled="!!active" aria-label="选择检查命令">
            <option v-for="(item, i) in presets" :key="item.id" :value="i">{{ item.label }}</option>
          </select>
          <code :title="plan.command">{{ plan.command }}</code>
          <button v-if="active" type="button" class="run stop" :disabled="stopping" @click="stop">停止</button>
          <button v-else type="button" class="run" :disabled="disabled || (isTest && (!target || scanning))" @click="run">
            <VideoPlay /> {{ isTest ? '检查并授权' : '确认运行' }}
          </button>
        </div>
        <p v-if="scanNotice" class="notice">{{ scanNotice }}</p>
        <p v-if="isTest && target && !disabled" class="notice failed">本次目录：{{ target.root }}。会执行项目脚本，可能写文件或联网。每次需在系统窗口确认。</p>
        <p class="notice">{{ disabled ? '当前是只读规划，请先切换到逐项审批。' : '本机仅保留最近 5 条检查记录。测试原文不写入历史、不发送给模型。' }}</p>
        <p v-if="error" role="alert" class="notice failed">{{ error }}</p>
        <AgentRunEvidence v-if="native" :runs="agentRuns" />
        <div v-if="active || last" class="output">
          <div class="bar meta">
            <span v-if="active" aria-live="polite">{{ stopping ? '等待进程退出…' : isTest ? (live ? '测试中，最长 180 秒…' : '等待授权或首段输出…') : '正在运行，最长 30 秒…' }}</span>
            <template v-else-if="last">
              <select v-model="index" aria-label="历史结果">
                <option v-for="(item, i) in entries" :key="i" :value="i">{{ item.root ? baseName(item.root) + ' · ' : '' }}{{ item.at }} · {{ item.command }}</option>
              </select>
              <span :class="last.status" aria-live="polite">{{ stateText[last.status] }} · 退出码 {{ last.exitCode ?? '无' }} · {{ last.elapsedMs }} ms</span>
              <button type="button" class="link" @click="clearHistory">清空记录</button>
            </template>
          </div>
          <p v-if="!active && last?.root" class="notice">上次执行目录：{{ last.root }}</p>
          <pre v-if="active && live" tabindex="0">{{ live }}</pre>
          <p v-if="!active && last?.outputExpired" class="notice">测试输出仅在运行时的会话窗口内保留。</p>
          <pre v-else-if="!active && last" tabindex="0"><span v-if="last.stdout">{{ last.stdout }}</span><span v-if="last.stderr" class="stderr">{{ '[stderr]\n' + last.stderr }}</span><span v-if="!last.stdout && !last.stderr">（无输出）</span><span v-if="last.truncated" class="stderr">输出过长，已截断。</span></pre>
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
.targets select { flex: 1; }
.targets label { white-space: nowrap; }
.notice { margin: 7px 20px; font-size: 11px; overflow-wrap: anywhere; }
@media (max-width: 560px) {
  .meta { flex-wrap: wrap; }
  .meta select { flex-basis: 100%; max-width: 100% !important; }
  .notice { margin: 5px 12px; }
  .checks { max-height: 48vh; overflow-y: auto; }
}
.output { margin: 0 18px 10px; border: 1px solid #dbe2ea; border-radius: 7px; overflow: hidden; }
.meta { padding: 4px 9px; font-size: 11px; justify-content: space-between; white-space: nowrap; }
.meta select { max-width: 55%; border: 0; }
pre { background: #162637; color: #e5eff8; font-size: 12px; line-height: 1.6; margin: 0; padding: 10px 15px; overflow: auto; max-height: min(19vh, 164px); white-space: pre-wrap; overflow-wrap: anywhere; }
.stderr { display: block; color: #ffbdab; }
.failed, .timeout { color: #ac392e; }
.succeeded { color: #0c765d; }
</style>
