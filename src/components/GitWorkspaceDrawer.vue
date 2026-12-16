<template>
  <el-drawer
    :model-value="modelValue"
    title="Git 工作区 · Diff / Checkpoint / Worktree"
    size="680px"
    destroy-on-close
    @update:model-value="emit('update:modelValue', $event)"
  >
    <div v-if="!repoDir" class="rounded-xl border border-slate-200 bg-slate-50 p-5 text-sm text-slate-600">
      当前对话尚未关联本地源码目录。请先在左侧选择已关联本地目录的项目，或先给项目绑定本地代码路径。
    </div>

    <div v-else class="flex h-full flex-col gap-3">
      <!-- 顶部仓库状态栏 -->
      <div class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-200 bg-slate-50 px-3.5 py-2.5 text-xs">
        <div class="min-w-0 flex-1">
          <div class="flex items-center gap-2">
            <span class="font-semibold text-slate-800">{{ status?.isGitRepo ? `分支：${status.branch}` : '非 Git 仓库' }}</span>
            <span
              v-if="status?.isGitRepo"
              class="rounded-full px-2 py-0.5 text-[11px] font-medium"
              :class="status.clean ? 'bg-emerald-50 text-emerald-700' : 'bg-amber-50 text-amber-700'"
            >
              {{ status.clean ? '工作区干净' : `${status.files.length} 个变更文件` }}
            </span>
          </div>
          <div class="mt-0.5 truncate font-mono text-[11px] text-slate-500" :title="status?.repoRoot || repoDir">
            {{ status?.repoRoot || repoDir }}
          </div>
        </div>
        <button
          class="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-700 transition hover:bg-slate-100"
          :disabled="loading"
          @click="refreshAll"
        >
          {{ loading ? '刷新中…' : '刷新状态' }}
        </button>
      </div>

      <el-tabs v-model="activeTab" class="flex-1">
        <!-- Tab 1: Diff 审核与提交 -->
        <el-tab-pane label="变更与 Diff 审核" name="diff">
          <div v-if="!status?.isGitRepo" class="py-8 text-center text-xs text-slate-500">
            该目录尚未初始化 Git 仓库
          </div>
          <div v-else class="space-y-3">
            <!-- 快捷提交条 -->
            <div class="flex gap-2">
              <input
                v-model="commitMessage"
                type="text"
                placeholder="输入提交信息，例如：feat: 完善编码工作流"
                class="flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800 focus:border-[#336699] focus:outline-none"
                @keyup.enter="handleCommitAll"
              />
              <button
                class="rounded-lg bg-[#336699] px-3 py-1.5 text-xs font-medium text-white transition hover:bg-[#2a5580] disabled:opacity-50"
                :disabled="committing || !commitMessage.trim() || status.clean"
                @click="handleCommitAll"
              >
                {{ committing ? '提交中…' : '一键提交' }}
              </button>
            </div>

            <!-- 变更文件清单 -->
            <div v-if="status.files.length === 0" class="rounded-xl border border-dashed border-slate-200 py-8 text-center text-xs text-slate-500">
              当前工作区没有未提交的文件改动
            </div>
            <div v-else class="grid grid-cols-1 gap-3 md:grid-cols-12">
              <div class="max-h-64 space-y-1 overflow-y-auto rounded-xl border border-slate-200 bg-slate-50/70 p-2 md:col-span-5">
                <div
                  v-for="f in status.files"
                  :key="f.path"
                  class="group flex items-center justify-between gap-1.5 rounded-lg px-2 py-1.5 text-xs transition cursor-pointer"
                  :class="selectedFile === f.path ? 'bg-[#336699] text-white' : 'text-slate-700 hover:bg-white'"
                  @click="selectFileDiff(f.path)"
                >
                  <div class="flex min-w-0 items-center gap-1.5">
                    <span
                      class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded text-[10px] font-bold"
                      :class="selectedFile === f.path ? 'bg-white/20 text-white' : statusBadgeClass(f.status)"
                    >
                      {{ f.status }}
                    </span>
                    <span class="truncate font-mono text-[11px]" :title="f.path">{{ f.path }}</span>
                  </div>
                  <div class="flex shrink-0 items-center gap-1">
                    <span v-if="f.additions || f.deletions" class="text-[10px] opacity-80">
                      +{{ f.additions }}/-{{ f.deletions }}
                    </span>
                    <button
                      class="rounded px-1 text-[10px] opacity-0 transition group-hover:opacity-100"
                      :class="selectedFile === f.path ? 'bg-white/20 text-white hover:bg-rose-500' : 'text-rose-600 hover:bg-rose-50'"
                      title="丢弃该文件修改"
                      @click.stop="handleDiscardFile(f)"
                    >
                      撤销
                    </button>
                  </div>
                </div>
              </div>

              <!-- Diff 查看区 -->
              <div class="max-h-80 overflow-auto rounded-xl border border-slate-200 bg-slate-900 p-2.5 font-mono text-[11px] leading-5 text-slate-100 md:col-span-7">
                <div v-if="diffLoading" class="py-6 text-center text-slate-400">正在加载 Diff…</div>
                <div v-else-if="parsedDiffLines.length === 0" class="py-6 text-center text-slate-400">
                  点击左侧文件查看逐行 Diff 差异
                </div>
                <div v-else>
                  <div
                    v-for="(line, idx) in parsedDiffLines"
                    :key="idx"
                    class="whitespace-pre-wrap break-all px-1.5"
                    :class="diffLineClass(line.type)"
                  >
                    {{ line.content }}
                  </div>
                </div>
              </div>
            </div>
          </div>
        </el-tab-pane>

        <!-- Tab 2: Checkpoint 无损快照与回滚 -->
        <el-tab-pane label="Checkpoint 快照" name="checkpoints">
          <div class="space-y-3">
            <div class="flex gap-2">
              <input
                v-model="checkpointLabel"
                type="text"
                placeholder="快照备注，例如：重构登录模块前备份"
                class="flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800 focus:border-[#336699] focus:outline-none"
                @keyup.enter="handleCreateCheckpoint"
              />
              <button
                class="rounded-lg bg-[#336699] px-3 py-1.5 text-xs font-medium text-white transition hover:bg-[#2a5580] disabled:opacity-50"
                :disabled="cpBusy || !status?.isGitRepo"
                @click="handleCreateCheckpoint"
              >
                {{ cpBusy ? '创建中…' : '创建快照' }}
              </button>
            </div>
            <p class="text-[11px] text-slate-500">
              基于 Git 非破坏性引用（refs/devnote/checkpoints/*）保存当前工作区状态，不污染主提交历史，随时一键回滚。
            </p>
            <div v-if="checkpoints.length === 0" class="rounded-xl border border-dashed border-slate-200 py-8 text-center text-xs text-slate-500">
              暂无本地快照，建议在执行大范围 AI 改码前先创建一个 Checkpoint
            </div>
            <div v-else class="space-y-2">
              <div
                v-for="cp in checkpoints"
                :key="cp.id"
                class="flex items-center justify-between gap-2 rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-xs"
              >
                <div class="min-w-0 flex-1">
                  <div class="font-medium text-slate-800">{{ cp.label }}</div>
                  <div class="mt-0.5 flex flex-wrap items-center gap-2 text-[11px] text-slate-500">
                    <span class="font-mono">{{ cp.branch }} · {{ cp.commitHash.slice(0, 7) }}</span>
                    <span>{{ cp.fileCount }} 处改动</span>
                    <span>{{ formatTime(cp.createdAt) }}</span>
                  </div>
                </div>
                <div class="flex shrink-0 items-center gap-1.5">
                  <button
                    class="rounded-lg border border-[#336699]/30 bg-[#336699]/5 px-2.5 py-1 text-[11px] font-medium text-[#336699] hover:bg-[#336699]/10"
                    :disabled="cpBusy"
                    @click="handleRestoreCheckpoint(cp)"
                  >
                    回滚到此
                  </button>
                  <button
                    class="rounded-lg border border-slate-200 px-2 py-1 text-[11px] text-slate-500 hover:bg-slate-100"
                    @click="handleDeleteCheckpointRecord(cp.id)"
                  >
                    移除记录
                  </button>
                </div>
              </div>
            </div>
          </div>
        </el-tab-pane>

        <!-- Tab 3: Git Worktree 隔离工作树 -->
        <el-tab-pane label="Worktree 隔离" name="worktrees">
          <div class="space-y-3">
            <div class="flex gap-2">
              <input
                v-model="newBranchName"
                type="text"
                placeholder="输入隔离分支名，例如：feat/ai-refactor"
                class="flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800 focus:border-[#336699] focus:outline-none"
                @keyup.enter="handleCreateWorktree"
              />
              <button
                class="rounded-lg bg-[#336699] px-3 py-1.5 text-xs font-medium text-white transition hover:bg-[#2a5580] disabled:opacity-50"
                :disabled="wtBusy || !newBranchName.trim() || !status?.isGitRepo"
                @click="handleCreateWorktree"
              >
                {{ wtBusy ? '创建中…' : '新建隔离树' }}
              </button>
            </div>
            <div v-if="worktrees.length === 0" class="rounded-xl border border-dashed border-slate-200 py-8 text-center text-xs text-slate-500">
              未检测到 Git Worktree 列表
            </div>
            <div v-else class="space-y-2">
              <div
                v-for="wt in worktrees"
                :key="wt.path"
                class="flex items-center justify-between gap-2 rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-xs"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="font-semibold text-slate-800">{{ wt.branch }}</span>
                    <span v-if="wt.isMain" class="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] text-slate-600">主工作树</span>
                    <span class="font-mono text-[11px] text-slate-400">{{ wt.head }}</span>
                  </div>
                  <div class="mt-0.5 truncate font-mono text-[11px] text-slate-500" :title="wt.path">{{ wt.path }}</div>
                </div>
                <div class="flex shrink-0 items-center gap-1.5">
                  <button
                    class="rounded-lg border border-[#336699]/30 bg-[#336699]/5 px-2.5 py-1 text-[11px] font-medium text-[#336699] hover:bg-[#336699]/10"
                    @click="emit('switch-worktree', wt.path)"
                  >
                    切换目录
                  </button>
                  <button
                    v-if="!wt.isMain"
                    class="rounded-lg border border-rose-200 bg-rose-50 px-2 py-1 text-[11px] text-rose-700 hover:bg-rose-100"
                    :disabled="wtBusy"
                    @click="handleRemoveWorktree(wt.path)"
                  >
                    删除
                  </button>
                </div>
              </div>
            </div>
          </div>
        </el-tab-pane>
      </el-tabs>
    </div>
  </el-drawer>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { tauriApi } from '../api/tauri';
import {
  deleteGitCheckpoint,
  loadGitCheckpoints,
  parseUnifiedDiff,
  saveGitCheckpoint,
  validateBranchName,
  type GitCheckpointRecord,
} from '../utils/gitWorkspaceStore';

const props = defineProps<{
  modelValue: boolean;
  repoDir: string;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', v: boolean): void;
  (e: 'switch-worktree', path: string): void;
}>();

const activeTab = ref<'diff' | 'checkpoints' | 'worktrees'>('diff');
const loading = ref(false);
const diffLoading = ref(false);
const committing = ref(false);
const cpBusy = ref(false);
const wtBusy = ref(false);

const status = ref<Awaited<ReturnType<typeof tauriApi.gitWorkspaceStatus>> | null>(null);
const selectedFile = ref('');
const diffText = ref('');
const commitMessage = ref('');
const checkpointLabel = ref('');
const checkpoints = ref<GitCheckpointRecord[]>([]);
const worktrees = ref<Array<{ path: string; branch: string; head: string; isMain: boolean }>>([]);
const newBranchName = ref('');

const parsedDiffLines = computed(() => parseUnifiedDiff(diffText.value));

function statusBadgeClass(s: string) {
  if (s === 'A' || s === 'U') return 'bg-emerald-100 text-emerald-700';
  if (s === 'D') return 'bg-rose-100 text-rose-700';
  return 'bg-amber-100 text-amber-700';
}

function diffLineClass(t: string) {
  if (t === 'add') return 'bg-emerald-950/70 text-emerald-300';
  if (t === 'del') return 'bg-rose-950/70 text-rose-300';
  if (t === 'hunk') return 'bg-slate-800 text-sky-300';
  if (t === 'meta') return 'text-slate-400';
  return 'text-slate-200';
}

function formatTime(iso: string) {
  try {
    return new Date(iso).toLocaleString();
  } catch {
    return iso;
  }
}

async function refreshAll() {
  if (!props.repoDir) return;
  loading.value = true;
  try {
    const st = await tauriApi.gitWorkspaceStatus(props.repoDir);
    status.value = st;
    if (st.isGitRepo) {
      checkpoints.value = loadGitCheckpoints(st.repoRoot);
      worktrees.value = await tauriApi.gitListWorktrees(st.repoRoot);
      if (st.files.length > 0) {
        const keep = st.files.find((f) => f.path === selectedFile.value);
        await selectFileDiff(keep ? keep.path : st.files[0].path);
      } else {
        selectedFile.value = '';
        diffText.value = '';
      }
    }
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    loading.value = false;
  }
}

async function selectFileDiff(filePath: string) {
  if (!status.value?.repoRoot) return;
  selectedFile.value = filePath;
  diffLoading.value = true;
  try {
    diffText.value = await tauriApi.gitFileDiff(status.value.repoRoot, filePath);
  } catch (err) {
    diffText.value = '';
    ElMessage.warning(String(err));
  } finally {
    diffLoading.value = false;
  }
}

async function handleDiscardFile(file: { path: string; untracked: boolean }) {
  if (!status.value?.repoRoot) return;
  try {
    await ElMessageBox.confirm(
      `确认丢弃「${file.path}」的未提交改动吗？该操作不可撤销。`,
      '丢弃文件修改确认',
      { confirmButtonText: '确认丢弃', cancelButtonText: '取消', type: 'warning' },
    );
  } catch {
    return;
  }
  try {
    const msg = await tauriApi.gitDiscardFile(status.value.repoRoot, file.path, file.untracked);
    ElMessage.success(msg);
    await refreshAll();
  } catch (err) {
    ElMessage.error(String(err));
  }
}

async function handleCommitAll() {
  if (!status.value?.repoRoot || !commitMessage.value.trim()) return;
  committing.value = true;
  try {
    await tauriApi.gitCommitAll(status.value.repoRoot, commitMessage.value.trim());
    commitMessage.value = '';
    ElMessage.success('已成功提交当前工作区改动');
    await refreshAll();
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    committing.value = false;
  }
}

async function handleCreateCheckpoint() {
  if (!status.value?.repoRoot) return;
  cpBusy.value = true;
  try {
    const cp = await tauriApi.gitCreateCheckpoint(
      status.value.repoRoot,
      checkpointLabel.value.trim() || undefined,
    );
    checkpoints.value = saveGitCheckpoint({
      ...cp,
      repoRoot: status.value.repoRoot,
    });
    checkpointLabel.value = '';
    ElMessage.success(`已创建快照：${cp.label}`);
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    cpBusy.value = false;
  }
}

async function handleRestoreCheckpoint(cp: GitCheckpointRecord) {
  if (!status.value?.repoRoot) return;
  try {
    await ElMessageBox.confirm(
      `确认将工作区回滚到快照「${cp.label}」(${cp.commitHash.slice(0, 7)}) 吗？当前未保存改动将被覆盖。`,
      '回滚 Checkpoint 确认',
      { confirmButtonText: '确认回滚', cancelButtonText: '取消', type: 'warning' },
    );
  } catch {
    return;
  }
  cpBusy.value = true;
  try {
    const msg = await tauriApi.gitRestoreCheckpoint(status.value.repoRoot, cp.refName);
    ElMessage.success(msg);
    await refreshAll();
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    cpBusy.value = false;
  }
}

function handleDeleteCheckpointRecord(id: string) {
  checkpoints.value = deleteGitCheckpoint(id, status.value?.repoRoot);
}

async function handleCreateWorktree() {
  if (!status.value?.repoRoot) return;
  const check = validateBranchName(newBranchName.value);
  if (!check.valid) {
    ElMessage.warning(check.reason || '分支名不合法');
    return;
  }
  wtBusy.value = true;
  try {
    const wt = await tauriApi.gitCreateWorktree(status.value.repoRoot, check.normalized);
    newBranchName.value = '';
    ElMessage.success(`已创建隔离工作树：${wt.branch}`);
    await refreshAll();
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    wtBusy.value = false;
  }
}

async function handleRemoveWorktree(wtPath: string) {
  if (!status.value?.repoRoot) return;
  try {
    await ElMessageBox.confirm(
      `确认移除 Worktree 目录「${wtPath}」吗？`,
      '删除 Worktree 确认',
      { confirmButtonText: '确认移除', cancelButtonText: '取消', type: 'warning' },
    );
  } catch {
    return;
  }
  wtBusy.value = true;
  try {
    const msg = await tauriApi.gitRemoveWorktree(status.value.repoRoot, wtPath, true);
    ElMessage.success(msg);
    await refreshAll();
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    wtBusy.value = false;
  }
}

watch(
  () => [props.modelValue, props.repoDir],
  ([open]) => {
    if (open && props.repoDir) {
      refreshAll();
    }
  },
  { immediate: true },
);
</script>
