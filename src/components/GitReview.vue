<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import { ElMessage } from 'element-plus';
import { tauriApi } from '../api/tauri';
import { baseName, reviewKey, reviewRoots, sideNames, splitPatch, type Hunk, type ReviewRepo, type ReviewSide } from '../utils/gitReview';

import type { TestSummary } from '../utils/projectChecks';

const props = defineProps<{ repoDir: string; projectId: string; testSummaries?: ReadonlyMap<string, TestSummary> }>();
const emit = defineEmits<{ (e: 'manage'): void }>();
const store = reviewRoots(props.projectId, props.repoDir, localStorage);
const extra = ref(store.load());
const sources = computed(() => [props.repoDir, ...extra.value].filter(Boolean));
const results = shallowRef<ReviewRepo[]>([]);
const warning = ref('');
const loading = ref(false);
const choosing = ref(false);
const filter = ref('');
const selected = ref('');
const busy = ref(false);
const hint = ref('');
const blocks = shallowRef<Hunk[]>([]);
const viewport = ref<HTMLElement>();
const position = ref(0);
const closed = ref(new Set<string>());
const last = ref('');
let generation = 0, preview = 0, destroyed = false;
const rows = computed(() => results.value.map(repo => ({
  ...repo,
  files: repo.files.map((file, row) => ({ ...file, row, repo, key: reviewKey(repo.root, file) })),
})));
type Selection = typeof rows.value[number]['files'][number];
const selectedRow = computed(() => rows.value.flatMap(r => r.files).find(f => f.key === selected.value));
const panels = computed(() => {
  const q = filter.value.trim().toLowerCase();
  return rows.value.map(repo => {
    const groups = (Object.keys(sideNames) as ReviewSide[]).map(side => ({
      side, label: sideNames[side][0],
      files: repo.files.filter(f => f.side === side &&
        [f.path, f.previous || '', baseName(repo.root)].some(p => p.toLowerCase().includes(q))),
    })).filter(group => group.files.length);
    return { ...repo, groups, test: props.testSummaries?.get(repo.root) };
  }).filter(panel => !q || panel.groups.length || baseName(panel.root).toLowerCase().includes(q));
});
const unavailable = computed(() => results.value.filter(r => r.issue).length);
watch(filter, () => {
  const matches = panels.value.flatMap(r => r.groups.flatMap(g => g.files));
  if (matches.some(f => f.key === selected.value)) return;
  if (matches[0]) void select(matches[0]);
  else clearPatch();
});
const filesChanged = computed(() => rows.value.reduce((sum, r) => sum + new Set(r.files.map(f => f.path)).size, 0));
const hasPrimary = computed(() => results.value.some(r => !r.issue && normalize(r.root) === normalize(props.repoDir)));
const tally = computed(() => {
  let plus = 0, minus = 0;
  for (const h of blocks.value) for (const line of h.rows) {
    if (!line.change) continue;
    if (line.left) minus++;
    if (line.right) plus++;
  }
  return { plus, minus };
});
function normalize(path: string) {
  return path.replace(/^\\\\\?\\/, '').replace(/\\/g, '/').replace(/\/+$/, '');
}
function clearPatch() {
  preview++;
  busy.value = false;
  hint.value = '';
  selected.value = '';
  blocks.value = [];
  position.value = 0;
}
async function select(file: Selection) {
  clearPatch();
  const id = preview;
  selected.value = file.key;
  last.value = file.key;
  busy.value = true;
  try {
    const patch = await tauriApi.gitReviewPatch(file.repo.ticket, file.row);
    if (id !== preview) return;
    blocks.value = splitPatch(patch.text);
    hint.value = patch.hint || (blocks.value.length ? '' : '没有可显示的文本差异');
  } catch (error) {
    if (id === preview) hint.value = String(error);
  } finally {
    if (id === preview) busy.value = false;
  }
}
async function refresh() {
  const id = ++generation;
  clearPatch();
  results.value = [];
  loading.value = true;
  warning.value = '';
  try {
    const roots = new Map<string, ReviewRepo>();
    const requests = sources.value.map(async (source, i) => {
      try {
        return await tauriApi.gitReviewIndex(source, i === 0);
      } catch (error) {
        return { limited: false, repos: [{ root: source, ticket: '', files: [], hidden: 0, branch: '', issue: String(error) }] };
      }
    });
    const pages = await Promise.all(requests);
    if (id !== generation) return;
    for (const page of pages) {
      for (const r of page.repos) if (!roots.has(r.root)) roots.set(r.root, r);
      if (page.limited) warning.value = '目录较多，未全部扫描。可手动添加仓库。';
    }
    results.value = Array.from(roots.values());
    const files = panels.value.flatMap(r => r.groups.flatMap(g => g.files));
    const next = files.find(f => f.key === last.value) || files[0];
    if (next) void select(next);
  } finally {
    if (id === generation) loading.value = false;
  }
}
function saveExtra(next: string[]) {
  try { store.save(next); } catch { ElMessage.warning('无法保存审阅目录，本次打开期间仍可用'); }
  extra.value = next;
  void refresh();
}
async function addRoot() {
  if (choosing.value) return;
  if (extra.value.length >= 16) { ElMessage.warning('最多额外添加 16 个仓库'); return; }
  choosing.value = true;
  const id = generation;
  try {
    const path = await tauriApi.pickDirectory();
    if (!path || destroyed || id !== generation) return;
    if ([...sources.value, ...results.value.map(r => r.root)].some(d => normalize(d) === normalize(path))) {
      ElMessage.info('此目录已在审阅列表中');
      return;
    }
    saveExtra([...extra.value, path]);
  } catch (e) {
    if (!destroyed) ElMessage.warning(String(e));
  } finally { choosing.value = false; }
}
function toggle(root: string) {
  if (closed.value.has(root)) closed.value.delete(root);
  else closed.value.add(root);
}
async function step(by: number) {
  if (!blocks.value.length || busy.value) return;
  position.value = (position.value + by + blocks.value.length) % blocks.value.length;
  await nextTick();
  viewport.value?.querySelectorAll<HTMLElement>('[data-block]')[position.value]?.scrollIntoView({ block: 'start', inline: 'nearest' });
}
function keydown(e: KeyboardEvent) {
  if (e.key !== 'F7' || !blocks.value.length) return;
  e.preventDefault();
  void step(e.shiftKey ? -1 : 1);
}
onMounted(() => { void refresh(); });
onBeforeUnmount(() => { generation++; preview++; destroyed = true; });
</script>

<template>
  <section class="review" aria-label="多仓库变更审阅" @keydown="keydown">
    <header class="toolbar">
      <span v-if="loading" role="status">读取本地仓库…</span>
      <span v-else>{{ results.length - unavailable }} 个仓库 · {{ filesChanged }} 个变更文件<small v-if="unavailable" class="issue">另有 {{ unavailable }} 个目录不可用</small></span>
      <button type="button" :disabled="choosing || loading" title="只加入审阅，不改变智能助手的目录权限" @click="addRoot">＋ 添加仓库</button>
      <button type="button" :disabled="loading" @click="refresh">刷新</button>
      <button v-if="hasPrimary" type="button" :title="repoDir" @click="emit('manage')">主仓工具</button>
    </header>
    <div v-if="extra.length" class="roots">
      <button v-for="path in extra" :key="path" type="button" :title="path + ' · 仅从审阅列表移除'" :aria-label="'移除审阅目录 ' + path"
              @click="saveExtra(extra.filter(p => p !== path))">{{ baseName(path) }} ×</button>
    </div>
    <p v-if="warning" class="issue">{{ warning }}</p>
    <div class="body">
      <aside aria-label="仓库与变更文件">
        <input v-model="filter" type="search" aria-label="按仓库或路径筛选" placeholder="查找仓库或文件" />
        <div class="tree">
          <p v-if="!loading && !panels.length" class="msg">{{ filter ? '没有匹配的文件' : '尚未选择仓库' }}</p>
          <div v-for="repo in panels" :key="repo.root" class="repository" :data-repo="repo.root">
            <button type="button" class="repo" :title="repo.root" :aria-expanded="!closed.has(repo.root)" @click="toggle(repo.root)">
              <span aria-hidden="true">{{ closed.has(repo.root) ? '▸' : '▾' }}</span>
              <strong>{{ baseName(repo.root) }}</strong><span v-if="repo.branch" class="branch">{{ repo.branch }}</span>
            </button>
            <div v-if="!closed.has(repo.root)">
              <p v-if="repo.test && !repo.issue" class="msg" data-testid="last-repo-test">
                上次测试 · {{ repo.test.command }} · 退出码 {{ repo.test.exitCode ?? '无' }}
                <span v-if="repo.test.status === 'timeout'">（超时）</span><span v-if="repo.test.status === 'cancelled'">（已停止）</span>
                <br />{{ repo.test.at }} · 不代表当前改动
              </p>
              <p v-if="repo.issue" class="issue">{{ repo.issue }}</p>
              <p v-else-if="!repo.files.length && !repo.hidden" class="msg">没有改动</p>
              <p v-if="repo.hidden" class="msg">已隐藏 {{ repo.hidden }} 个敏感文件或链接</p>
              <div v-for="group in repo.groups" :key="group.side">
                <h4>{{ group.label }} · {{ group.files.length }}</h4>
                <button v-for="file in group.files" :key="file.key" type="button" class="file" :aria-pressed="file.key === selected"
                        :title="file.path" :data-side="file.side" :data-file="file.path" @click="select(file)">
                  <span class="status" :data-status="file.status">{{ file.status }}</span>
                  <span class="filename">
                    <span>{{ baseName(file.path) }}</span>
                    <small v-if="file.path.includes('/')">{{ file.path.slice(0, file.path.lastIndexOf('/')) }}</small>
                  </span>
                </button>
              </div>
            </div>
          </div>
        </div>
      </aside>
      <article aria-label="并排差异">
        <template v-if="selectedRow">
          <div class="pathbar">
            <div class="relative-path" :title="selectedRow.repo.root + '/' + selectedRow.path">
              <strong>{{ baseName(selectedRow.repo.root) }}</strong> / <span v-if="selectedRow.previous">{{ selectedRow.previous }} → </span>{{ selectedRow.path }}
            </div>
            <template v-if="blocks.length">
              <span class="added">+{{ tally.plus }}</span><span class="removed">−{{ tally.minus }}</span>
              <button type="button" aria-label="上一处变更" title="上一处变更 (Shift+F7)" :disabled="blocks.length < 2" @click="step(-1)">↑</button>
              <span data-testid="hunk-counter">{{ position + 1 }}/{{ blocks.length }}</span>
              <button type="button" aria-label="下一处变更" title="下一处变更 (F7)" :disabled="blocks.length < 2" @click="step(1)">↓</button>
            </template>
          </div>
          <div class="sides">
            <span>{{ sideNames[selectedRow.side][1] }}</span>
            <span>{{ sideNames[selectedRow.side][2] }} · {{ sideNames[selectedRow.side][0] }}</span>
          </div>
          <p v-if="busy || hint" class="state" role="status">{{ busy ? '正在读取差异…' : hint }}</p>
          <div v-else ref="viewport" :key="selected" class="patch" tabindex="0" aria-label="只读逐行对比">
            <section v-for="(block, i) in blocks" :key="i" :data-block="i">
              <h5 :class="{ active: i === position }">{{ block.label }}</h5>
              <div v-for="(row, ri) in block.rows" :key="ri" class="pair">
                <div class="cell" :class="{ del: row.change && row.left, gap: !row.left }" data-col="old">
                  <span>{{ row.left?.n }}</span><code><template v-if="row.left?.emphasis">{{ row.left.emphasis[0] }}<mark>{{ row.left.emphasis[1] }}</mark>{{ row.left.emphasis[2] }}</template><template v-else>{{ row.left?.text }}</template><small v-if="row.left?.noNewline"> ⏎ 缺少行末换行</small></code>
                </div>
                <div class="cell" :class="{ add: row.change && row.right, gap: !row.right }" data-col="new">
                  <span>{{ row.right?.n }}</span><code><template v-if="row.right?.emphasis">{{ row.right.emphasis[0] }}<mark>{{ row.right.emphasis[1] }}</mark>{{ row.right.emphasis[2] }}</template><template v-else>{{ row.right?.text }}</template><small v-if="row.right?.noNewline"> ⏎ 缺少行末换行</small></code>
                </div>
              </div>
            </section>
          </div>
        </template>
        <p v-else class="state" role="status">{{ loading ? '正在读取改动…' : filter ? '没有匹配的文件' : '选择文件，查看前后版本' }}</p>
      </article>
    </div>
    <footer>只读审阅 · 自动识别项目根目录及其直属子仓库。添加仓库不会授权智能助手访问或修改该目录。</footer>
  </section>
</template>

<style scoped>
.review { height:100%; display:flex; flex-direction:column; gap:12px; color:#314257; font-size:13px; }
.toolbar,.pathbar,.roots,.repo,.file { display:flex; gap:8px; align-items:center; }
.toolbar,.roots { flex-wrap:wrap; }
.toolbar > span { margin-right:auto; font-weight:600; }
button { cursor:pointer; color:inherit; text-align:left; }
button:disabled { cursor:default; opacity:.45; }
button:not(:disabled):hover { background:#e3ebf5; }
.toolbar button,.roots button,.pathbar button { border:1px solid #d9e0e9; padding:5px 10px; border-radius:6px; }
.roots { max-height:70px; overflow:auto; }
.roots button { border:0; background:#ecf3f9; font-size:12px; overflow-wrap:anywhere; }
.body { display:grid; grid-template-columns:clamp(208px, 23vw, 324px) minmax(0,1fr); min-height:0; flex:1; border:1px solid #dbe3ec; border-radius:9px; overflow:hidden; }
aside,article { min-height:0; min-width:0; display:flex; flex-direction:column; }
aside { background:#f8fafc; border-right:1px solid #dbe3ec; }
input { margin:10px; border-radius:6px; background:white; padding:6px 9px; border:1px solid #d9e0e9; }
.tree,.patch { flex:1; min-height:0; overflow:auto; overscroll-behavior:contain; }
.repository { padding:4px 6px 9px; }
.repository + .repository { border-top:1px solid #dbe3ec; }
.repo { position:sticky; top:0; z-index:1; background:#f8fafc; }
.file { scroll-margin-top:38px; }
.repo,.file { width:100%; border-radius:5px; padding:6px; }
.repo strong,.branch,.filename span,.filename small,.relative-path { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.branch { max-width:44%; color:#67788a; margin-left:auto; font-size:11px; }
h4,.msg,.issue { font-size:12px; margin:7px 0; padding:0 10px; color:#637387; overflow-wrap:anywhere; }
h4 { padding-left:20px; font-weight:600; }
.issue { color:#a05110; }
.file { padding-left:20px; }
.file[aria-pressed=true] { background:#dce9f8; color:#16436d; }
.filename { min-width:0; display:flex; flex-direction:column; }
.filename small { color:#62758a; font-size:11px; }
.status { color:#336699; font:bold 12px monospace; width:13px; flex-shrink:0; }
.status[data-status=A],.status[data-status="?"],.added { color:#0b7345; }
.status[data-status=D],.status[data-status=U],.removed { color:#a53233; }
.pathbar { min-height:48px; padding:7px 12px; font-size:12px; }
.relative-path { margin-right:auto; min-width:0; }
.pathbar button { padding:3px 8px; }
.sides,.pair { display:grid; grid-template-columns:1fr 1fr; min-width:0; }
.sides { background:#f6f8fb; border-block:1px solid #e0e6ee; font-weight:600; }
.sides span { padding:7px 14px; }
.sides span+span,.cell+.cell { border-left:1px solid #d1dce9; }
.state { margin:auto; text-align:center; color:#60748b; padding:20px; }
.patch { font:12px/21px ui-monospace,SFMono-Regular,Consolas,monospace; tab-size:4; }
h5 { font:inherit; color:#63758b; padding:3px 12px; background:#f5f7fa; white-space:nowrap; text-overflow:ellipsis; overflow:hidden; }
h5.active { background:#e5effb; color:#214e7b; box-shadow:inset 3px 0 #4679af; }
.cell { min-width:0; display:flex; background:white; }
.cell.del { background:#ffe7e5; }
.cell.add { background:#dcf6e6; }
.cell.gap { background:#f3f5f8; }
.cell mark { color:inherit; border-radius:2px; }
.del mark { background:#f6b3af; }
.add mark { background:#a2e5bb; }
.cell span { user-select:none; width:6ch; color:#6a798d; border-right:1px solid #dbe2e8; padding-right:.8ch; text-align:right; flex:none; }
.cell code { user-select:text; padding-inline:8px; min-width:0; white-space:pre-wrap; overflow-wrap:anywhere; }
.cell small { font-size:11px; color:#82623b; }
footer { font-size:11px; color:#6a778a; }
@media(max-width:760px) {
  .body { grid-template-columns:1fr; grid-template-rows:34% minmax(0,1fr); }
  aside { border:0; border-bottom:1px solid #dbe3ec; }
  input { margin:5px; padding:4px; }
  .toolbar { font-size:12px; }
  .toolbar > span { width:100%; }
  .patch { font-size:11px; }
  .cell span { width:4ch; }
  .pathbar { gap:4px; padding-inline:5px; }
  .sides { font-size:11px; }
}
</style>
