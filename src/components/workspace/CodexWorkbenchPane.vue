<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  ChatLineSquare,
  Close,
  Delete,
  FolderOpened,
  Plus,
  Refresh,
} from '@element-plus/icons-vue';
import { tauriApi } from '../../api/tauri';
import { validateBranchName } from '../../utils/gitWorkspaceStore';
import {
  buildInlineReviewPrompt,
  clearScopedReviewComments,
  loadScopedReviewComments,
  parseNumberedDiff,
  saveScopedReviewComments,
  type InlineReviewComment,
  type NumberedDiffLine,
} from '../../utils/codexReviewComments';
import type {
  BgProcessDetailEntry,
  BgProcessSummaryEntry,
  McpPoolSessionEntry,
  ProjectMemoryState,
  ProjectSettingsHooksState,
  RuntimeSkillEntry,
} from '../../composables/useWorkspaceAgentFeatures';

export type CodexWorkbenchTab = 'review' | 'worktree' | 'harness' | 'docs';

const props = withDefaults(
  defineProps<{
    visible: boolean;
    activeTab: CodexWorkbenchTab;
    repoDir: string;
    sessionKey: string;
    hasProject: boolean;
    runtimeSkills: RuntimeSkillEntry[];
    loadedSkillPreview: { slug: string; name: string; content: string; source: string } | null;
    projectMemory: ProjectMemoryState;
    settingsAndHooks: ProjectSettingsHooksState;
    mcpPoolSessions?: McpPoolSessionEntry[];
    bgProcesses?: BgProcessSummaryEntry[];
    bgProcessDetail?: BgProcessDetailEntry | null;
    harnessLoading?: boolean;
  }>(),
  {
    mcpPoolSessions: () => [],
    bgProcesses: () => [],
    bgProcessDetail: null,
    harnessLoading: false,
  },
);

const emit = defineEmits<{
  (e: 'update:visible', val: boolean): void;
  (e: 'update:activeTab', val: CodexWorkbenchTab): void;
  (e: 'send-review-comments', prompt: string): void;
  (e: 'open-full-git-review'): void;
  (e: 'switch-worktree', payload: { path: string; branch: string; isMain: boolean }): void;
  (e: 'refresh-harness'): void;
  (e: 'inspect-skill', slug: string): void;
  (e: 'select-memory-topic', topic: string): void;
  (e: 'save-memory', payload: { topic: string; content: string; summary: string }): void;
  (e: 'save-settings-hooks', payload: { settingsJson: string; hooksJson: string }): void;
  (e: 'refresh-mcp-pool'): void;
  (e: 'reset-mcp-pool', sessionKey?: string): void;
  (e: 'refresh-bg-processes'): void;
  (e: 'inspect-bg-process', taskId: string): void;
  (e: 'kill-bg-process', taskId: string): void;
}>();

// ---- Resizable width ----
const paneWidth = ref(480);
let resizing = false;
let startX = 0;
let startW = 480;

function onResizeStart(e: MouseEvent) {
  resizing = true;
  startX = e.clientX;
  startW = paneWidth.value;
  window.addEventListener('mousemove', onResizeMove);
  window.addEventListener('mouseup', onResizeEnd);
}

function onResizeMove(e: MouseEvent) {
  if (!resizing) return;
  const delta = startX - e.clientX;
  paneWidth.value = Math.max(360, Math.min(780, startW + delta));
}

function onResizeEnd() {
  resizing = false;
  window.removeEventListener('mousemove', onResizeMove);
  window.removeEventListener('mouseup', onResizeEnd);
}

onBeforeUnmount(onResizeEnd);

// ---- Git Diff & Worktree state ----
const gitLoading = ref(false);
const diffLoading = ref(false);
const committing = ref(false);
const wtBusy = ref(false);
const status = ref<Awaited<ReturnType<typeof tauriApi.gitWorkspaceStatus>> | null>(null);
const selectedFile = ref('');
const diffText = ref('');
const commitMessage = ref('');
const worktrees = ref<Array<{ path: string; branch: string; head: string; isMain: boolean }>>([]);
const newBranchName = ref('');

const numberedLines = computed<NumberedDiffLine[]>(() => parseNumberedDiff(diffText.value));

// ---- Scoped Inline Comments ----
const comments = ref<InlineReviewComment[]>([]);
const activeCommentLineKey = ref<string | null>(null);
const commentDraft = ref('');

function reloadScopedComments() {
  comments.value = loadScopedReviewComments(props.sessionKey, props.repoDir);
  activeCommentLineKey.value = null;
  commentDraft.value = '';
}

watch(
  () => [props.sessionKey, props.repoDir],
  () => {
    reloadScopedComments();
  },
  { immediate: true },
);

function lineKey(line: NumberedDiffLine, idx: number): string {
  return `${selectedFile.value}:${line.newLine ?? line.oldLine ?? idx}:${line.type}`;
}

function openInlineComment(line: NumberedDiffLine, idx: number) {
  if (line.type === 'meta' || line.type === 'hunk') return;
  const key = lineKey(line, idx);
  if (activeCommentLineKey.value === key) {
    activeCommentLineKey.value = null;
    commentDraft.value = '';
    return;
  }
  activeCommentLineKey.value = key;
  commentDraft.value = '';
}

function addInlineComment(line: NumberedDiffLine) {
  const text = commentDraft.value.trim();
  if (!text || !selectedFile.value) return;
  const isOld = line.type === 'del';
  const lineNumber = isOld ? (line.oldLine ?? 1) : (line.newLine ?? line.oldLine ?? 1);
  const item: InlineReviewComment = {
    id: `rc_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
    filePath: selectedFile.value,
    lineNumber,
    lineSide: isOld ? 'old' : 'new',
    lineContent: line.content,
    comment: text,
    createdAt: new Date().toISOString(),
  };
  comments.value = [...comments.value, item];
  saveScopedReviewComments(props.sessionKey, props.repoDir, comments.value);
  activeCommentLineKey.value = null;
  commentDraft.value = '';
  ElMessage.success(`已添加行内评论：${item.filePath}:${item.lineNumber}`);
}

function removeComment(id: string) {
  comments.value = comments.value.filter((c) => c.id !== id);
  saveScopedReviewComments(props.sessionKey, props.repoDir, comments.value);
}

function submitCommentsToAi() {
  if (!comments.value.length) return;
  const prompt = buildInlineReviewPrompt(comments.value, status.value?.branch);
  if (!prompt) return;
  emit('send-review-comments', prompt);
  comments.value = [];
  clearScopedReviewComments(props.sessionKey, props.repoDir);
}

function commentsAtLine(line: NumberedDiffLine): InlineReviewComment[] {
  if (!selectedFile.value || line.type === 'meta' || line.type === 'hunk') return [];
  const side: 'old' | 'new' = line.type === 'del' ? 'old' : 'new';
  const num = side === 'old' ? line.oldLine : line.newLine;
  if (!num) return [];
  return comments.value.filter(
    (c) => c.filePath === selectedFile.value && c.lineSide === side && c.lineNumber === num,
  );
}

async function refreshGit() {
  if (!props.repoDir) {
    status.value = null;
    worktrees.value = [];
    diffText.value = '';
    selectedFile.value = '';
    return;
  }
  gitLoading.value = true;
  try {
    const st = await tauriApi.gitWorkspaceStatus(props.repoDir);
    status.value = st;
    if (st.isGitRepo) {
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
    ElMessage.warning(`读取 Git 状态失败：${String(err)}`);
  } finally {
    gitLoading.value = false;
  }
}

async function selectFileDiff(filePath: string) {
  if (!status.value?.repoRoot) return;
  selectedFile.value = filePath;
  activeCommentLineKey.value = null;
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
      '丢弃文件修改',
      { confirmButtonText: '确认丢弃', cancelButtonText: '取消', type: 'warning' },
    );
  } catch {
    return;
  }
  try {
    const msg = await tauriApi.gitDiscardFile(status.value.repoRoot, file.path, file.untracked);
    ElMessage.success(msg);
    await refreshGit();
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
    ElMessage.success('已提交当前工作区改动');
    await refreshGit();
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    committing.value = false;
  }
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
    ElMessage.success(`已创建隔离 Worktree：${wt.branch}`);
    await refreshGit();
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    wtBusy.value = false;
  }
}

async function handleRemoveWorktree(wtPath: string) {
  if (!status.value?.repoRoot) return;
  try {
    await ElMessageBox.confirm(`确认移除 Worktree 目录「${wtPath}」吗？`, '删除 Worktree', {
      confirmButtonText: '确认移除',
      cancelButtonText: '取消',
      type: 'warning',
    });
  } catch {
    return;
  }
  wtBusy.value = true;
  try {
    const msg = await tauriApi.gitRemoveWorktree(status.value.repoRoot, wtPath, true);
    ElMessage.success(msg);
    await refreshGit();
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    wtBusy.value = false;
  }
}

// ---- Embedded Harness sub-tabs ----
const harnessSubTab = ref<'skills' | 'memory' | 'policy' | 'mcp' | 'bg'>('skills');
const memTopicDraft = ref('');
const memSummaryDraft = ref('');
const memContentDraft = ref('');
const settingsDraft = ref('{}');
const hooksDraft = ref('{}');

watch(
  () => props.settingsAndHooks,
  (val) => {
    settingsDraft.value = val?.settingsJson || '{}';
    hooksDraft.value = val?.hooksJson || '{}';
  },
  { immediate: true, deep: true },
);

watch(
  () => props.projectMemory.activeTopicContent,
  (val) => {
    if (props.projectMemory.activeTopic) {
      memTopicDraft.value = props.projectMemory.activeTopic;
      memContentDraft.value = val || '';
    }
  },
);

function handleSaveMemory() {
  const topic = memTopicDraft.value.trim();
  if (!topic) return;
  emit('save-memory', {
    topic,
    content: memContentDraft.value,
    summary: memSummaryDraft.value.trim(),
  });
}

function handleSavePolicy() {
  emit('save-settings-hooks', {
    settingsJson: settingsDraft.value,
    hooksJson: hooksDraft.value,
  });
}

watch(
  () => [props.visible, props.activeTab, props.repoDir] as const,
  ([open, tab]) => {
    if (!open) return;
    if ((tab === 'review' || tab === 'worktree') && props.repoDir) {
      void refreshGit();
    }
    if (tab === 'harness') {
      emit('refresh-harness');
    }
  },
  { immediate: true },
);

defineExpose({ refreshGit });
</script>

<template>
  <aside
    v-if="visible"
    data-testid="codex-workbench-pane"
    class="codex-pane absolute inset-y-0 right-0 z-20 w-full max-w-[92vw] lg:static lg:max-w-none shrink-0 border-l flex flex-col h-full relative"
    :style="{ width: paneWidth + 'px' }"
  >
    <!-- Desktop drag resize handle -->
    <div
      class="hidden lg:block absolute inset-y-0 left-0 w-1.5 -ml-0.5 cursor-col-resize hover:bg-[#336699]/35 transition z-30"
      title="拖拽调整面板宽度"
      @mousedown.prevent="onResizeStart"
    />

    <!-- Top Codex Workbench Tab Bar -->
    <header class="h-12 shrink-0 px-3 border-b border-slate-200/80 flex items-center justify-between gap-2">
      <div class="flex items-center gap-0.5 bg-slate-100/90 p-0.5 rounded-lg overflow-x-auto">
        <button
          type="button"
          class="px-2.5 py-1 rounded-md text-xs font-medium transition cursor-pointer whitespace-nowrap"
          :class="activeTab === 'review' ? 'bg-white text-slate-900 shadow-2xs font-semibold' : 'text-slate-500 hover:text-slate-800'"
          @click="emit('update:activeTab', 'review')"
        >
          审查
          <span v-if="status?.files?.length" class="ml-1 font-mono text-[10px] opacity-75">{{ status.files.length }}</span>
        </button>
        <button
          type="button"
          class="px-2.5 py-1 rounded-md text-xs font-medium transition cursor-pointer whitespace-nowrap"
          :class="activeTab === 'worktree' ? 'bg-white text-slate-900 shadow-2xs font-semibold' : 'text-slate-500 hover:text-slate-800'"
          @click="emit('update:activeTab', 'worktree')"
        >
          工作树
          <span v-if="worktrees.length > 1" class="ml-1 font-mono text-[10px] opacity-75">{{ worktrees.length }}</span>
        </button>
        <button
          type="button"
          class="px-2.5 py-1 rounded-md text-xs font-medium transition cursor-pointer whitespace-nowrap"
          :class="activeTab === 'harness' ? 'bg-white text-slate-900 shadow-2xs font-semibold' : 'text-slate-500 hover:text-slate-800'"
          @click="emit('update:activeTab', 'harness')"
        >
          运行时
        </button>
        <button
          v-if="hasProject"
          type="button"
          class="px-2.5 py-1 rounded-md text-xs font-medium transition cursor-pointer whitespace-nowrap"
          :class="activeTab === 'docs' ? 'bg-white text-slate-900 shadow-2xs font-semibold' : 'text-slate-500 hover:text-slate-800'"
          @click="emit('update:activeTab', 'docs')"
        >
          文档
        </button>
      </div>

      <button
        type="button"
        class="w-7 h-7 rounded-lg flex items-center justify-center text-slate-400 hover:text-slate-700 hover:bg-slate-100 cursor-pointer shrink-0"
        aria-label="关闭右侧工作台"
        @click="emit('update:visible', false)"
      >
        <el-icon :size="14"><Close /></el-icon>
      </button>
    </header>

    <!-- TAB 1: Review Diff + Inline Comments -->
    <div v-if="activeTab === 'review'" class="flex-1 min-h-0 flex flex-col overflow-hidden">
      <div v-if="!repoDir" class="p-6 text-center text-xs text-slate-500 space-y-2">
        <el-icon :size="24" class="text-slate-400"><FolderOpened /></el-icon>
        <div>当前会话尚未绑定本地代码目录，绑定后可实时审查 Diff 与逐行评论。</div>
      </div>

      <template v-else>
        <!-- Repo Status Bar -->
        <div class="px-3.5 py-2 border-b border-slate-200/70 flex items-center justify-between gap-2 text-xs bg-slate-50/70 shrink-0">
          <div class="min-w-0 flex items-center gap-2">
            <span class="font-mono font-semibold text-slate-800 truncate">
              {{ status?.isGitRepo ? status.branch : '非 Git 目录' }}
            </span>
            <span
              v-if="status?.isGitRepo"
              class="px-1.5 py-0.5 rounded text-[10px] font-medium"
              :class="status.clean ? 'bg-emerald-50 text-emerald-700' : 'bg-amber-50 text-amber-700'"
            >
              {{ status.clean ? '工作区干净' : `${status.files.length} 个文件` }}
            </span>
          </div>
          <div class="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              class="px-2 py-1 rounded-md border border-slate-200 bg-white text-[11px] text-slate-600 hover:text-slate-900 cursor-pointer"
              @click="emit('open-full-git-review')"
            >
              完整审阅
            </button>
            <button
              type="button"
              class="w-6 h-6 rounded-md border border-slate-200 bg-white flex items-center justify-center text-slate-500 hover:text-slate-900 cursor-pointer"
              :disabled="gitLoading"
              title="刷新 Git 状态"
              @click="refreshGit"
            >
              <el-icon :size="12"><Refresh /></el-icon>
            </button>
          </div>
        </div>

        <!-- Queued Inline Comments Banner -->
        <div
          v-if="comments.length > 0"
          data-testid="codex-inline-comments-bar"
          class="px-3.5 py-2 border-b border-[#336699]/25 bg-[#336699]/5 space-y-2 shrink-0"
        >
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-semibold text-slate-800 flex items-center gap-1.5">
              <el-icon :size="13" class="text-[#336699]"><ChatLineSquare /></el-icon>
              待发送行内评论（{{ comments.length }} 条）
            </span>
            <button
              type="button"
              class="px-2.5 py-1 rounded-lg bg-[#336699] text-white text-[11px] font-medium hover:opacity-90 transition cursor-pointer"
              @click="submitCommentsToAi"
            >
              发送给 AI 修改
            </button>
          </div>
          <div class="max-h-24 overflow-y-auto space-y-1">
            <div
              v-for="c in comments"
              :key="c.id"
              class="flex items-start justify-between gap-2 rounded-md bg-white/90 border border-slate-200/80 px-2 py-1 text-[11px]"
            >
              <div class="min-w-0">
                <span class="font-mono text-[#336699] font-medium">{{ c.filePath }}:{{ c.lineNumber }}</span>
                <span class="text-slate-600 ml-1.5">{{ c.comment }}</span>
              </div>
              <button
                type="button"
                class="text-slate-400 hover:text-rose-600 cursor-pointer shrink-0"
                @click="removeComment(c.id)"
              >
                <el-icon :size="12"><Delete /></el-icon>
              </button>
            </div>
          </div>
        </div>

        <!-- File list + Diff viewer -->
        <div class="flex-1 min-h-0 flex flex-col overflow-hidden">
          <div v-if="!status?.isGitRepo" class="p-6 text-center text-xs text-slate-500">
            该目录尚未初始化 Git 仓库。
          </div>
          <div v-else-if="status.files.length === 0" class="p-8 text-center text-xs text-slate-500">
            当前工作区无未提交改动。
          </div>
          <template v-else>
            <!-- Compact Changed File Strip -->
            <div class="max-h-36 overflow-y-auto border-b border-slate-200/70 p-2 space-y-0.5 shrink-0">
              <div
                v-for="f in status.files"
                :key="f.path"
                class="group flex items-center justify-between gap-2 rounded-lg px-2 py-1 text-xs cursor-pointer transition"
                :class="selectedFile === f.path ? 'bg-[#336699] text-white' : 'text-slate-700 hover:bg-slate-100'"
                @click="selectFileDiff(f.path)"
              >
                <div class="min-w-0 flex items-center gap-1.5">
                  <span
                    class="w-4 h-4 rounded text-[10px] font-bold flex items-center justify-center shrink-0"
                    :class="selectedFile === f.path ? 'bg-white/20 text-white' : 'bg-slate-200/80 text-slate-700'"
                  >
                    {{ f.status }}
                  </span>
                  <span class="font-mono text-[11px] truncate" :title="f.path">{{ f.path }}</span>
                </div>
                <div class="flex items-center gap-1.5 shrink-0">
                  <span v-if="f.additions || f.deletions" class="font-mono text-[10px] opacity-80">
                    +{{ f.additions }}/-{{ f.deletions }}
                  </span>
                  <button
                    type="button"
                    class="text-[10px] px-1 rounded opacity-0 group-hover:opacity-100 transition cursor-pointer"
                    :class="selectedFile === f.path ? 'bg-white/20 text-white' : 'text-rose-600 hover:bg-rose-50'"
                    @click.stop="handleDiscardFile(f)"
                  >
                    撤销
                  </button>
                </div>
              </div>
            </div>

            <!-- Unified Line-Numbered Diff Viewer -->
            <div class="flex-1 min-h-0 overflow-auto font-mono text-[11px] leading-5 select-text">
              <div class="px-3 py-1.5 text-[10px] text-slate-400 border-b border-slate-200/60 flex items-center justify-between">
                <span class="truncate">{{ selectedFile }}</span>
                <span>点击任意代码行添加行内评论</span>
              </div>
              <div v-if="diffLoading" class="p-6 text-center text-slate-400">正在加载 Diff…</div>
              <div v-else-if="numberedLines.length === 0" class="p-6 text-center text-slate-400">暂无可展示的文本差异</div>
              <div v-else>
                <template v-for="(line, idx) in numberedLines" :key="idx">
                  <div
                    class="codex-diff-line flex items-start px-2 py-0.5 transition"
                    :class="[
                      `is-${line.type}`,
                      line.type !== 'meta' && line.type !== 'hunk' ? 'cursor-pointer hover:brightness-95' : '',
                    ]"
                    @click="openInlineComment(line, idx)"
                  >
                    <span class="w-8 shrink-0 text-right pr-2 opacity-45 select-none">{{ line.oldLine ?? '' }}</span>
                    <span class="w-8 shrink-0 text-right pr-2 opacity-45 select-none">{{ line.newLine ?? '' }}</span>
                    <span class="flex-1 whitespace-pre-wrap break-all">{{ line.content }}</span>
                  </div>

                  <!-- Existing inline comments attached to this line -->
                  <div
                    v-for="c in commentsAtLine(line)"
                    :key="c.id"
                    class="mx-3 my-1 rounded-lg border border-[#336699]/35 bg-[#336699]/8 px-2.5 py-1.5 text-[11px] font-sans flex items-start justify-between gap-2"
                  >
                    <div class="text-slate-800 leading-snug">{{ c.comment }}</div>
                    <button
                      type="button"
                      class="text-slate-400 hover:text-rose-600 cursor-pointer shrink-0"
                      @click.stop="removeComment(c.id)"
                    >
                      ×
                    </button>
                  </div>

                  <!-- Active inline comment editor -->
                  <div
                    v-if="activeCommentLineKey === lineKey(line, idx)"
                    class="mx-3 my-1.5 rounded-xl border border-[#336699]/50 bg-white p-2.5 font-sans shadow-sm space-y-2"
                    @click.stop
                  >
                    <div class="text-[11px] font-medium text-slate-600">
                      针对 {{ selectedFile }}:{{ line.newLine ?? line.oldLine }} 添加行内修改意见
                    </div>
                    <textarea
                      v-model="commentDraft"
                      rows="2"
                      placeholder="例如：这里不要吞掉 0，保留空字符串与数字 0 的区分…"
                      class="w-full rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs text-slate-800 focus:outline-none focus:border-[#336699]"
                      @keydown.meta.enter.prevent="addInlineComment(line)"
                      @keydown.ctrl.enter.prevent="addInlineComment(line)"
                    />
                    <div class="flex justify-end gap-1.5">
                      <button
                        type="button"
                        class="px-2.5 py-1 rounded-md border border-slate-200 text-xs text-slate-600 hover:bg-slate-50 cursor-pointer"
                        @click="activeCommentLineKey = null"
                      >
                        取消
                      </button>
                      <button
                        type="button"
                        class="px-2.5 py-1 rounded-md bg-[#336699] text-white text-xs font-medium hover:opacity-90 cursor-pointer"
                        :disabled="!commentDraft.trim()"
                        @click="addInlineComment(line)"
                      >
                        保存评论
                      </button>
                    </div>
                  </div>
                </template>
              </div>
            </div>

            <!-- Quick Commit Footer -->
            <div class="p-2.5 border-t border-slate-200/80 flex gap-2 shrink-0 bg-slate-50/70">
              <input
                v-model="commitMessage"
                type="text"
                placeholder="输入提交信息，回车一键提交…"
                class="flex-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800 focus:outline-none focus:border-[#336699]"
                @keyup.enter="handleCommitAll"
              />
              <button
                type="button"
                class="px-3 py-1.5 rounded-lg bg-[#336699] text-white text-xs font-medium hover:opacity-90 disabled:opacity-45 cursor-pointer shrink-0"
                :disabled="committing || !commitMessage.trim() || status.clean"
                @click="handleCommitAll"
              >
                {{ committing ? '提交中…' : '提交' }}
              </button>
            </div>
          </template>
        </div>
      </template>
    </div>

    <!-- TAB 2: Git Worktree Manager -->
    <div v-else-if="activeTab === 'worktree'" class="flex-1 min-h-0 overflow-y-auto p-3.5 space-y-3 text-xs">
      <div v-if="!repoDir" class="py-8 text-center text-slate-500">请先为项目绑定本地 Git 仓库目录。</div>
      <template v-else>
        <div class="flex gap-2">
          <input
            v-model="newBranchName"
            type="text"
            placeholder="新隔离分支名，例如 feat/codex-diff"
            class="flex-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800 focus:outline-none focus:border-[#336699]"
            @keyup.enter="handleCreateWorktree"
          />
          <button
            type="button"
            class="inline-flex items-center gap-1 px-3 py-1.5 rounded-lg bg-[#336699] text-white font-medium disabled:opacity-45 cursor-pointer shrink-0"
            :disabled="wtBusy || !newBranchName.trim() || !status?.isGitRepo"
            @click="handleCreateWorktree"
          >
            <el-icon :size="12"><Plus /></el-icon>
            新建
          </button>
        </div>

        <div v-if="worktrees.length === 0" class="rounded-xl border border-dashed border-slate-200 py-8 text-center text-slate-500">
          暂无 Git Worktree 记录
        </div>
        <div v-else class="space-y-2">
          <div
            v-for="wt in worktrees"
            :key="wt.path"
            class="rounded-xl border border-slate-200 bg-white p-3 space-y-2"
          >
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-1.5 min-w-0">
                <span class="font-semibold text-slate-900 truncate">{{ wt.branch }}</span>
                <span v-if="wt.isMain" class="px-1.5 py-0.5 rounded bg-slate-100 text-[10px] text-slate-600 shrink-0">主工作树</span>
                <span v-if="wt.path === repoDir" class="px-1.5 py-0.5 rounded bg-[#336699]/10 text-[#336699] text-[10px] font-medium shrink-0">当前</span>
              </div>
              <span class="font-mono text-[10px] text-slate-400 shrink-0">{{ wt.head }}</span>
            </div>
            <div class="font-mono text-[11px] text-slate-500 truncate" :title="wt.path">{{ wt.path }}</div>
            <div class="flex items-center justify-end gap-1.5">
              <button
                v-if="wt.path !== repoDir"
                type="button"
                class="px-2.5 py-1 rounded-lg border border-[#336699]/35 bg-[#336699]/5 text-[#336699] text-[11px] font-medium hover:bg-[#336699]/10 cursor-pointer"
                @click="emit('switch-worktree', { path: wt.path, branch: wt.branch, isMain: wt.isMain })"
              >
                切换至此工作树
              </button>
              <button
                v-if="!wt.isMain"
                type="button"
                class="px-2 py-1 rounded-lg border border-rose-200 bg-rose-50 text-rose-700 text-[11px] hover:bg-rose-100 cursor-pointer"
                :disabled="wtBusy"
                @click="handleRemoveWorktree(wt.path)"
              >
                移除
              </button>
            </div>
          </div>
        </div>
      </template>
    </div>

    <!-- TAB 3: Embedded Harness Runtime -->
    <div v-else-if="activeTab === 'harness'" class="flex-1 min-h-0 flex flex-col overflow-hidden p-3 space-y-2.5 text-xs">
      <div class="flex items-center justify-between gap-2">
        <div class="flex flex-wrap gap-1">
          <button
            v-for="sub in [
              { id: 'skills', label: '技能' },
              { id: 'memory', label: '记忆' },
              { id: 'policy', label: 'Hooks' },
              { id: 'mcp', label: `MCP (${mcpPoolSessions.length})` },
              { id: 'bg', label: `后台 (${bgProcesses.length})` },
            ]"
            :key="sub.id"
            type="button"
            class="px-2 py-1 rounded-md text-[11px] font-medium cursor-pointer transition"
            :class="harnessSubTab === sub.id ? 'bg-[#336699] text-white' : 'bg-slate-100 text-slate-600 hover:text-slate-900'"
            @click="harnessSubTab = sub.id as typeof harnessSubTab"
          >
            {{ sub.label }}
          </button>
        </div>
        <button
          type="button"
          class="px-2 py-1 rounded-md border border-slate-200 bg-white text-[11px] text-slate-600 hover:text-slate-900 cursor-pointer"
          @click="emit('refresh-harness')"
        >
          刷新
        </button>
      </div>

      <div class="flex-1 min-h-0 overflow-y-auto space-y-2.5">
        <template v-if="harnessSubTab === 'skills'">
          <div
            v-for="skill in runtimeSkills"
            :key="skill.slug"
            class="flex items-start justify-between gap-2 rounded-lg border border-slate-200 bg-white p-2.5"
          >
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-1.5">
                <span class="font-mono font-semibold text-slate-900">/{{ skill.slug }}</span>
                <span class="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] text-slate-500">{{ skill.source }}</span>
              </div>
              <div class="mt-0.5 text-slate-600">{{ skill.description }}</div>
            </div>
            <el-button size="small" plain @click="emit('inspect-skill', skill.slug)">查看</el-button>
          </div>
          <div v-if="loadedSkillPreview" class="rounded-lg border border-slate-200 bg-slate-50 p-3">
            <div class="font-semibold text-slate-900 mb-1">{{ loadedSkillPreview.name }}</div>
            <pre class="max-h-52 overflow-auto whitespace-pre-wrap text-[11px] text-slate-700">{{ loadedSkillPreview.content }}</pre>
          </div>
        </template>

        <template v-else-if="harnessSubTab === 'memory'">
          <div class="rounded-lg border border-slate-200 bg-slate-50 p-2.5">
            <div class="font-semibold text-slate-900 mb-1">MEMORY.md（{{ projectMemory.lineCount }} 行）</div>
            <pre class="max-h-32 overflow-auto whitespace-pre-wrap text-[11px] text-slate-700">{{ projectMemory.memoryMd || '（暂无项目持久化记忆）' }}</pre>
          </div>
          <div v-if="projectMemory.topics.length" class="flex flex-wrap gap-1.5">
            <el-tag
              v-for="topic in projectMemory.topics"
              :key="topic"
              size="small"
              class="cursor-pointer"
              @click="emit('select-memory-topic', topic)"
            >
              {{ topic }}.md
            </el-tag>
          </div>
          <div class="space-y-2 rounded-lg border border-slate-200 bg-white p-3">
            <el-input v-model="memTopicDraft" size="small" placeholder="主题名（如 architecture）" />
            <el-input v-model="memSummaryDraft" size="small" placeholder="一句话索引摘要" />
            <el-input v-model="memContentDraft" type="textarea" :rows="4" placeholder="Markdown 记忆正文" />
            <div class="flex justify-end">
              <el-button type="primary" size="small" @click="handleSaveMemory">保存记忆</el-button>
            </div>
          </div>
        </template>

        <template v-else-if="harnessSubTab === 'policy'">
          <div class="rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-slate-600">
            Allow：{{ settingsAndHooks.allowRules.length }} 条 · Deny：{{ settingsAndHooks.denyRules.length }} 条
          </div>
          <el-input v-model="settingsDraft" type="textarea" :rows="5" />
          <el-input v-model="hooksDraft" type="textarea" :rows="6" />
          <div class="flex justify-end">
            <el-button type="primary" size="small" :loading="harnessLoading" @click="handleSavePolicy">保存配置</el-button>
          </div>
        </template>

        <template v-else-if="harnessSubTab === 'mcp'">
          <div class="flex items-center justify-between">
            <span class="text-slate-600">活跃持久会话：{{ mcpPoolSessions.length }}</span>
            <div class="flex gap-1.5">
              <el-button size="small" plain @click="emit('refresh-mcp-pool')">刷新</el-button>
              <el-button size="small" type="warning" plain :disabled="!mcpPoolSessions.length" @click="emit('reset-mcp-pool')">重置全部</el-button>
            </div>
          </div>
          <div v-if="!mcpPoolSessions.length" class="rounded-lg border border-dashed border-slate-200 py-6 text-center text-slate-500">
            暂无活跃的 stdio MCP 持久会话
          </div>
          <div v-for="sess in mcpPoolSessions" :key="sess.sessionKey" class="rounded-lg border border-slate-200 bg-white p-2.5">
            <div class="flex items-center justify-between gap-2">
              <div class="min-w-0">
                <div class="font-mono font-semibold text-slate-900 truncate">{{ sess.serverId || sess.command }}</div>
                <div class="text-[11px] text-slate-500">PID: {{ sess.pid ?? '-' }} · 请求: {{ sess.requestCount }} · 空闲: {{ sess.idleSeconds }}s</div>
              </div>
              <el-button size="small" plain @click="emit('reset-mcp-pool', sess.sessionKey)">重置</el-button>
            </div>
          </div>
        </template>

        <template v-else>
          <div class="flex items-center justify-between">
            <span class="text-slate-600">托管后台进程：{{ bgProcesses.length }}</span>
            <el-button size="small" plain @click="emit('refresh-bg-processes')">刷新</el-button>
          </div>
          <div v-if="!bgProcesses.length" class="rounded-lg border border-dashed border-slate-200 py-6 text-center text-slate-500">
            暂无托管中的后台进程
          </div>
          <div v-for="proc in bgProcesses" :key="proc.taskId" class="rounded-lg border border-slate-200 bg-white p-2.5 space-y-1">
            <div class="flex items-center justify-between gap-2">
              <span class="font-mono font-semibold text-slate-900 truncate">{{ proc.label || proc.taskId }}</span>
              <div class="flex gap-1 shrink-0">
                <el-button size="small" plain @click="emit('inspect-bg-process', proc.taskId)">日志</el-button>
                <el-button v-if="proc.status === 'running'" size="small" type="danger" plain @click="emit('kill-bg-process', proc.taskId)">终止</el-button>
              </div>
            </div>
            <div class="font-mono text-[11px] text-slate-500 truncate">{{ proc.command }}</div>
          </div>
          <div v-if="bgProcessDetail" class="rounded-lg border border-slate-200 bg-slate-50 p-2.5">
            <div class="font-semibold text-slate-900 mb-1">{{ bgProcessDetail.summary.label || bgProcessDetail.summary.taskId }}</div>
            <pre class="max-h-48 overflow-auto whitespace-pre-wrap font-mono text-[11px] text-slate-700">{{ bgProcessDetail.outputTail || '（暂无输出）' }}</pre>
          </div>
        </template>
      </div>
    </div>

    <!-- TAB 4: Project Docs & Learning Outline Slot -->
    <div v-else class="flex-1 min-h-0 flex flex-col overflow-hidden">
      <slot name="docs" />
    </div>
  </aside>
</template>

<style scoped>
.codex-pane {
  background-color: var(--cx-surface, #ffffff);
  border-color: var(--cx-border, #e2e8f0);
}
.codex-diff-line.is-add {
  background-color: var(--cx-diff-add-bg, #ecfdf5);
  color: var(--cx-diff-add-text, #065f46);
}
.codex-diff-line.is-del {
  background-color: var(--cx-diff-del-bg, #fef2f2);
  color: var(--cx-diff-del-text, #991b1b);
}
.codex-diff-line.is-hunk {
  background-color: var(--cx-diff-hunk-bg, #f1f5f9);
  color: var(--cx-diff-hunk-text, #336699);
  font-weight: 600;
}
.codex-diff-line.is-meta {
  color: var(--cx-text-muted, #64748b);
}
</style>
