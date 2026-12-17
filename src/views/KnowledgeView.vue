<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  CopyDocument,
  Delete,
  Document,
  Folder,
  FolderAdd,
  FolderOpened,
  List,
  MagicStick,
  MoreFilled,
  Notebook,
  Search,
  Upload,
  View,
} from '@element-plus/icons-vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import MarkdownWithMermaid from '../components/MarkdownWithMermaid.vue';
import {
  tauriApi,
  type DocItem,
  type FolderItem,
  type KnowledgeImportProgress,
  type RagHit,
} from '../api/tauri';
import { createProjectDoc, loadProjects, type ProjectRecord } from '../utils/projectStore';

const folders = ref<FolderItem[]>([]);
const totalDocs = ref(0);
const totalChunks = ref(0);

const docs = ref<DocItem[]>([]);
const pagedTotal = ref(0);
const page = ref(1);
const pageSize = ref(30);
const filterKeyword = ref('');
const folderSearch = ref('');
const loadingDocs = ref(false);

const selectedFolderId = ref<number>(0);
const importing = ref(false);
const importProgress = ref<KnowledgeImportProgress>({ current: 0, total: 0, fileName: '' });
let unlistenImport: UnlistenFn | null = null;
let searchTimer: number | null = null;

const searchQuery = ref('');
const searching = ref(false);
const searchHits = ref<RagHit[] | null>(null);
const ragDrawerVisible = ref(false);

const previewDrawerVisible = ref(false);
const previewLoading = ref(false);
const previewMode = ref<'render' | 'chunks' | 'mindmap'>('render');
const previewDoc = ref<DocItem | null>(null);
const previewChunks = ref<Array<{ id: number; chunkIndex: number; headingPath: string; content: string }>>([]);

const aiMindmapLoading = ref(false);
const aiMindmapMarkdown = ref('');

const saveDialogVisible = ref(false);
const projectOptions = ref<ProjectRecord[]>([]);
const saveTargetProjectId = ref('');
const saveDocTitle = ref('');
const saveDocGroup = ref('资料库沉淀');
const saveSourceType = ref<'mindmap' | 'raw'>('mindmap');

const previewFullContent = computed(() =>
  previewChunks.value.map((c) => c.content).join('\n\n'),
);

const previewIsMarkdown = computed(() => {
  const ft = (previewDoc.value?.fileType || '').toLowerCase();
  return ft === 'md' || ft === 'markdown';
});

const previewFormattedCode = computed(() => {
  const raw = previewFullContent.value;
  const ft = (previewDoc.value?.fileType || '').toLowerCase();
  if (ft === 'json') {
    try {
      return JSON.stringify(JSON.parse(raw), null, 2);
    } catch {
      return raw;
    }
  }
  return raw;
});

const visibleFolders = computed(() => {
  const kw = folderSearch.value.trim().toLowerCase();
  if (!kw) return folders.value;
  return folders.value.filter((f) => f.fullPath.toLowerCase().includes(kw));
});

const selectedFolderPath = computed(() => {
  if (selectedFolderId.value === 0) return '全部资料';
  return folders.value.find((f) => f.id === selectedFolderId.value)?.fullPath || '全部资料';
});

const importPercent = computed(() => {
  if (!importProgress.value.total) return 0;
  return Math.min(100, Math.round((importProgress.value.current * 100) / importProgress.value.total));
});

function formatSize(bytes: number): string {
  if (!bytes || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

async function loadFolders() {
  const summary = await tauriApi.listKnowledgeFolders();
  folders.value = summary.folders;
  totalDocs.value = summary.totalDocs;
  totalChunks.value = summary.totalChunks;
}

async function loadDocs() {
  loadingDocs.value = true;
  try {
    const res = await tauriApi.listKnowledgeDocs(
      selectedFolderId.value,
      filterKeyword.value.trim(),
      page.value,
      pageSize.value,
    );
    docs.value = res.items;
    pagedTotal.value = res.total;
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    loadingDocs.value = false;
  }
}

async function reloadAll() {
  await Promise.all([loadFolders(), loadDocs()]);
}

function selectFolder(fid: number) {
  selectedFolderId.value = fid;
  page.value = 1;
  void loadDocs();
}

watch(filterKeyword, () => {
  if (searchTimer) window.clearTimeout(searchTimer);
  searchTimer = window.setTimeout(() => {
    page.value = 1;
    void loadDocs();
  }, 250);
});

async function createFolder() {
  try {
    const { value } = await ElMessageBox.prompt('请输入新文件夹名称（将创建在当前目录下）：', '新建文件夹', {
      confirmButtonText: '创建',
      cancelButtonText: '取消',
      inputPlaceholder: '例如：Java 并发面经',
      inputValidator: (v) => (v && v.trim().length > 0 ? true : '文件夹名称不能为空'),
    });
    await tauriApi.createKnowledgeFolder(selectedFolderId.value, value.trim());
    await loadFolders();
    ElMessage.success('文件夹已创建');
  } catch {
    // cancelled
  }
}

async function removeFolder(f: FolderItem) {
  try {
    await ElMessageBox.confirm(`确认删除目录「${f.fullPath}」及其下所有文档与索引吗？`, '删除目录', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteKnowledgeFolder(f.id);
    if (selectedFolderId.value === f.id) selectedFolderId.value = 0;
    page.value = 1;
    await reloadAll();
    ElMessage.success('目录已删除');
  } catch {
    // cancelled
  }
}

async function clearAllKnowledge() {
  try {
    await ElMessageBox.confirm(
      `确认清空全部 ${totalDocs.value} 篇文档与 ${folders.value.length} 个目录吗？该操作不可撤销。`,
      '清空本地资料库',
      {
        type: 'warning',
        confirmButtonText: '确认清空',
        cancelButtonText: '取消',
        confirmButtonClass: 'el-button--danger',
      },
    );
    await tauriApi.clearKnowledgeBase();
    selectedFolderId.value = 0;
    page.value = 1;
    await reloadAll();
    ElMessage.success('资料库已清空');
  } catch {
    // cancelled
  }
}

async function importFiles() {
  const paths = await tauriApi.pickFiles(true, ['md', 'markdown', 'txt', 'zip', 'json', 'yaml', 'yml']);
  if (paths.length === 0) return;
  importing.value = true;
  importProgress.value = { current: 0, total: paths.length, fileName: '正在后台解析并批量写入索引...' };
  try {
    const count = await tauriApi.importKnowledgeFiles(selectedFolderId.value, paths);
    page.value = 1;
    await reloadAll();
    ElMessage.success(`批量导入完成，共索引 ${count} 篇文档`);
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    importing.value = false;
  }
}

async function importDirectory() {
  const dir = await tauriApi.pickDirectory();
  if (!dir) return;
  importing.value = true;
  importProgress.value = { current: 0, total: 1, fileName: '正在扫描目录结构并递归索引...' };
  try {
    const count = await tauriApi.importKnowledgeDirectory(selectedFolderId.value, dir);
    page.value = 1;
    await reloadAll();
    ElMessage.success(`整目录导入完成，共索引 ${count} 篇文档（已自动保留子目录结构）`);
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    importing.value = false;
  }
}

async function removeDoc(doc: DocItem) {
  try {
    await ElMessageBox.confirm(`确认删除文档「${doc.fileName}」及其检索索引吗？`, '删除文档', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteKnowledgeDoc(doc.id);
    await reloadAll();
    ElMessage.success('文档已删除');
  } catch {
    // cancelled
  }
}

async function openDocPreview(doc: DocItem, mode: 'render' | 'chunks' | 'mindmap' = 'render') {
  previewDoc.value = doc;
  previewMode.value = mode;
  aiMindmapMarkdown.value = '';
  previewDrawerVisible.value = true;
  previewLoading.value = true;
  previewChunks.value = [];
  try {
    previewChunks.value = await tauriApi.getDocChunks(doc.id);
  } catch (e: unknown) {
    ElMessage.error(`加载文件内容失败：${String(e)}`);
  } finally {
    previewLoading.value = false;
  }
}

async function copyPreviewContent() {
  const text = previewMode.value === 'mindmap' && aiMindmapMarkdown.value.trim()
    ? aiMindmapMarkdown.value
    : previewFullContent.value;
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    ElMessage.success(previewMode.value === 'mindmap' ? '已复制可视化导图 Markdown' : '已复制文档全文');
  } catch {
    ElMessage.warning('复制失败，请手动选中复制');
  }
}

async function generateVisualMindmap() {
  if (!previewDoc.value || !previewFullContent.value.trim()) {
    ElMessage.warning('当前文档内容为空，无法提炼导图');
    return;
  }
  previewMode.value = 'mindmap';
  aiMindmapLoading.value = true;
  aiMindmapMarkdown.value = '';
  let unlistenStream: UnlistenFn | null = null;
  try {
    unlistenStream = await tauriApi.onProjectChatStream((payload) => {
      if (payload?.delta) {
        aiMindmapMarkdown.value += payload.delta;
      }
    });
    const docSnippet = previewFullContent.value.slice(0, 12000);
    const reply = await tauriApi.projectChatWorkspace({
      projectId: `kb_doc_${previewDoc.value.id}`,
      projectName: `资料库 · ${previewDoc.value.fileName}`,
      projectRole: '技术学习者',
      directoryTree: previewDoc.value.relativePath || previewDoc.value.fileName,
      activeDocPath: previewDoc.value.fileName,
      activeDocContent: docSnippet,
      docsSnapshot: [{ path: previewDoc.value.fileName, content: docSnippet }],
      history: [],
      userMessage:
        '请将当前技术资料提炼为一份结构清晰的可视化学习导图笔记，要求：1) 开头使用 ```markmap 代码块输出完整的层级思维导图；2) 随后分点提炼核心原理、关键流程与易错点；3) 如适合可附带 1 个 ```study_quiz 交互自测卡；4) 不要输出任何 <workspace_*> 文件操作标签。',
    });
    if (reply && reply.trim()) {
      aiMindmapMarkdown.value = reply.trim();
    }
  } catch (e: unknown) {
    ElMessage.error(`AI 导图提炼失败：${String(e)}`);
  } finally {
    if (unlistenStream) unlistenStream();
    aiMindmapLoading.value = false;
  }
}

function openSaveToProjectDialog(source: 'mindmap' | 'raw' = previewMode.value === 'mindmap' ? 'mindmap' : 'raw') {
  if (!previewDoc.value) return;
  const content = source === 'mindmap' ? aiMindmapMarkdown.value.trim() : previewFullContent.value.trim();
  if (!content) {
    ElMessage.warning(source === 'mindmap' ? '请先生成 AI 可视化导图' : '当前文档内容为空');
    return;
  }
  projectOptions.value = loadProjects();
  if (!projectOptions.value.length) {
    ElMessage.warning('暂无项目，请先在「项目管理」中创建一个项目');
    return;
  }
  saveSourceType.value = source;
  saveTargetProjectId.value = projectOptions.value[0].id;
  const baseName = previewDoc.value.fileName.replace(/\.[^.]+$/, '');
  saveDocTitle.value = source === 'mindmap' ? `${baseName} · 可视化导图` : baseName;
  saveDocGroup.value = '资料库沉淀';
  saveDialogVisible.value = true;
}

function saveMindmapToProject() {
  if (!saveTargetProjectId.value || !saveDocTitle.value.trim()) {
    ElMessage.warning('请选择目标项目并填写文档标题');
    return;
  }
  const content =
    saveSourceType.value === 'mindmap' ? aiMindmapMarkdown.value.trim() : previewFullContent.value.trim();
  if (!content) {
    ElMessage.warning('保存内容不能为空');
    return;
  }
  const updated = createProjectDoc(
    saveTargetProjectId.value,
    saveDocTitle.value.trim(),
    content,
    saveDocGroup.value.trim(),
  );
  if (!updated) {
    ElMessage.error('保存失败：未找到目标项目');
    return;
  }
  saveDialogVisible.value = false;
  ElMessage.success(`已存为项目「${updated.name}」的文档「${saveDocTitle.value.trim()}」`);
}

async function runSearch() {
  if (!searchQuery.value.trim()) return;
  searching.value = true;
  try {
    searchHits.value = await tauriApi.searchKnowledgeRag(
      searchQuery.value.trim(),
      selectedFolderId.value || undefined,
      8,
    );
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    searching.value = false;
  }
}

onMounted(async () => {
  await reloadAll();
  try {
    unlistenImport = await tauriApi.onKnowledgeImportProgress((p) => {
      importProgress.value = p;
    });
  } catch {
    // ignore
  }
});

onBeforeUnmount(() => {
  if (unlistenImport) {
    unlistenImport();
    unlistenImport = null;
  }
  if (searchTimer) window.clearTimeout(searchTimer);
});
</script>

<template>
  <div class="max-w-7xl mx-auto px-6 py-6 space-y-5">
    <!-- 顶部标题与操作栏 -->
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div>
        <h1 class="text-xl font-bold text-slate-900 tracking-tight">资料库</h1>
        <p class="text-xs text-slate-500 mt-1">
          内置全平台知识库 · 自动按「项目知识库/项目名称」沉淀项目分析文档，支持 SQLite FTS5 检索与 AI 导图提炼
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <el-button :icon="FolderOpened" :loading="importing" @click="importDirectory">导入文件夹</el-button>
        <el-button type="primary" :icon="Upload" :loading="importing" @click="importFiles">
          导入文件 / ZIP
        </el-button>
        <el-dropdown trigger="click">
          <el-button :icon="MoreFilled">更多</el-button>
          <template #dropdown>
            <el-dropdown-menu>
              <el-dropdown-item :icon="FolderAdd" @click="createFolder">新建目录</el-dropdown-item>
              <el-dropdown-item :icon="Search" @click="ragDrawerVisible = true">FTS5 召回调试</el-dropdown-item>
              <el-dropdown-item v-if="totalDocs > 0" divided :icon="Delete" @click="clearAllKnowledge">
                <span class="text-rose-600">清空资料库</span>
              </el-dropdown-item>
            </el-dropdown-menu>
          </template>
        </el-dropdown>
      </div>
    </div>

    <!-- 后台导入实时进度条 -->
    <div v-if="importing" class="app-card p-4 border-slate-200 bg-slate-50 space-y-2">
      <div class="flex items-center justify-between text-xs font-medium text-slate-700">
        <span class="truncate mr-4">后台批量索引中：{{ importProgress.fileName }}</span>
        <span class="font-mono shrink-0">{{ importProgress.current }} / {{ importProgress.total }}</span>
      </div>
      <el-progress :percentage="importPercent" :stroke-width="8" />
    </div>

    <!-- 顶部指标条 -->
    <div class="grid grid-cols-3 gap-4">
      <div class="app-card px-4 py-3.5 flex items-center justify-between">
        <div>
          <div class="text-xs text-slate-500">文档总数</div>
          <div class="text-xl font-bold text-slate-900 mt-0.5 font-mono">{{ totalDocs.toLocaleString() }}</div>
        </div>
        <div class="w-9 h-9 rounded-xl bg-slate-100 text-slate-600 flex items-center justify-center">
          <el-icon :size="18"><Document /></el-icon>
        </div>
      </div>
      <div class="app-card px-4 py-3.5 flex items-center justify-between">
        <div>
          <div class="text-xs text-slate-500">FTS5 知识切片</div>
          <div class="text-xl font-bold text-slate-900 mt-0.5 font-mono">{{ totalChunks.toLocaleString() }}</div>
        </div>
        <div class="w-9 h-9 rounded-xl bg-slate-100 text-slate-600 flex items-center justify-center">
          <el-icon :size="18"><Search /></el-icon>
        </div>
      </div>
      <div class="app-card px-4 py-3.5 flex items-center justify-between">
        <div>
          <div class="text-xs text-slate-500">目录层级</div>
          <div class="text-xl font-bold text-slate-900 mt-0.5 font-mono">{{ folders.length.toLocaleString() }}</div>
        </div>
        <div class="w-9 h-9 rounded-xl bg-slate-100 text-slate-600 flex items-center justify-center">
          <el-icon :size="18"><Folder /></el-icon>
        </div>
      </div>
    </div>

    <!-- 主体双栏：左侧可滚动目录树 + 右侧分页文档表 -->
    <div class="grid grid-cols-1 lg:grid-cols-12 gap-5 items-start">
      <aside class="lg:col-span-4 app-card p-3.5 flex flex-col max-h-[calc(100vh-248px)] min-h-[340px]">
        <div class="mb-2.5">
          <el-input
            v-model="folderSearch"
            size="small"
            clearable
            placeholder="筛选目录..."
            :prefix-icon="Search"
          />
        </div>

        <div class="overflow-y-auto space-y-1 pr-1 flex-1">
          <button
            type="button"
            @click="selectFolder(0)"
            class="w-full flex items-center justify-between px-3 py-2 rounded-xl text-[13px] transition cursor-pointer"
            :class="selectedFolderId === 0 ? 'bg-[#336699] text-white font-medium' : 'text-slate-700 hover:bg-slate-50'"
          >
            <span class="flex items-center gap-2 truncate">
              <el-icon :size="15"><Folder /></el-icon>
              <span>全部资料</span>
            </span>
            <span
              class="text-[11px] font-mono px-1.5 py-0.5 rounded-md"
              :class="selectedFolderId === 0 ? 'bg-white/20 text-white' : 'bg-slate-100 text-slate-500'"
            >
              {{ totalDocs }}
            </span>
          </button>

          <div
            v-for="f in visibleFolders"
            :key="f.id"
            class="group flex items-center justify-between rounded-xl px-3 py-2 text-[13px] transition"
            :class="selectedFolderId === f.id ? 'bg-slate-100 text-slate-900 font-semibold' : 'text-slate-600 hover:bg-slate-50'"
          >
            <button
              type="button"
              class="flex-1 flex items-center gap-2 text-left truncate cursor-pointer min-w-0"
              @click="selectFolder(f.id)"
            >
              <el-icon :size="14" class="shrink-0 text-slate-500"><Folder /></el-icon>
              <span class="truncate" :title="f.fullPath">{{ f.fullPath }}</span>
            </button>
            <div class="flex items-center gap-1.5 shrink-0 ml-2">
              <span class="text-[11px] font-mono text-slate-400">{{ f.docCount }}</span>
              <el-button
                size="small"
                type="danger"
                text
                class="!px-1 opacity-0 group-hover:opacity-100"
                @click="removeFolder(f)"
              >
                删除
              </el-button>
            </div>
          </div>
        </div>
      </aside>

      <section class="lg:col-span-8 app-card overflow-hidden">
        <div class="px-5 py-3.5 border-b border-slate-100 flex flex-wrap items-center justify-between gap-3 bg-slate-50/50">
          <div class="flex items-center gap-2 text-sm min-w-0">
            <span class="font-semibold text-slate-800 truncate" :title="selectedFolderPath">
              {{ selectedFolderPath }}
            </span>
            <el-tag size="small" type="info" effect="plain" round>{{ pagedTotal }} 篇</el-tag>
          </div>
          <div class="w-60">
            <el-input
              v-model="filterKeyword"
              size="small"
              clearable
              placeholder="按文件名或路径检索..."
              :prefix-icon="Search"
            />
          </div>
        </div>

        <div v-loading="loadingDocs" class="min-h-[320px]">
          <el-empty
            v-if="!loadingDocs && docs.length === 0"
            description="当前目录暂无资料，点击右上角导入 Markdown、TXT 或 ZIP 压缩包"
            :image-size="72"
          />

          <el-table v-else :data="docs" stripe style="width: 100%">
            <el-table-column prop="fileName" label="文件名" min-width="220" show-overflow-tooltip>
              <template #default="{ row }">
                <button
                  type="button"
                  class="flex items-center gap-2 min-w-0 max-w-full text-left group cursor-pointer"
                  @click="openDocPreview(row, 'render')"
                >
                  <el-icon class="text-[#336699] shrink-0"><Document /></el-icon>
                  <span class="font-medium text-slate-800 group-hover:text-[#336699] truncate transition">
                    {{ row.fileName }}
                  </span>
                </button>
              </template>
            </el-table-column>
            <el-table-column prop="fileType" label="类型" width="76">
              <template #default="{ row }">
                <el-tag size="small" effect="plain">{{ row.fileType.toUpperCase() }}</el-tag>
              </template>
            </el-table-column>
            <el-table-column label="大小" width="84">
              <template #default="{ row }">
                <span class="text-xs font-mono text-slate-500">{{ formatSize(row.fileSize) }}</span>
              </template>
            </el-table-column>
            <el-table-column prop="chunkCount" label="切片" width="68" align="center" />
            <el-table-column label="操作" width="128" align="right">
              <template #default="{ row }">
                <div class="inline-flex items-center gap-1">
                  <el-tooltip content="预览全文" placement="top">
                    <el-button size="small" type="primary" text :icon="View" @click="openDocPreview(row, 'render')" />
                  </el-tooltip>
                  <el-tooltip content="查看 FTS5 切片" placement="top">
                    <el-button size="small" text :icon="List" @click="openDocPreview(row, 'chunks')" />
                  </el-tooltip>
                  <el-tooltip content="删除文档" placement="top">
                    <el-button size="small" type="danger" text :icon="Delete" @click="removeDoc(row)" />
                  </el-tooltip>
                </div>
              </template>
            </el-table-column>
          </el-table>
        </div>

        <div
          v-if="pagedTotal > pageSize"
          class="px-5 py-3 border-t border-slate-100 flex items-center justify-end bg-white"
        >
          <el-pagination
            v-model:current-page="page"
            v-model:page-size="pageSize"
            :page-sizes="[20, 30, 50, 100]"
            layout="total, sizes, prev, pager, next"
            :total="pagedTotal"
            small
            background
            @current-change="loadDocs"
            @size-change="() => { page = 1; loadDocs(); }"
          />
        </div>
      </section>
    </div>

    <!-- FTS5 召回调试抽屉 -->
    <el-drawer v-model="ragDrawerVisible" title="无向量 FTS5 召回调试" size="520px">
      <div class="space-y-4">
        <p class="text-xs text-slate-500 leading-relaxed">
          当前范围：<span class="font-semibold text-slate-800">{{ selectedFolderPath }}</span>。直接命中本地 SQLite FTS5 BM25 索引，零 Embedding 成本。
        </p>
        <div class="flex gap-2">
          <el-input
            v-model="searchQuery"
            placeholder="输入技术问题测试召回，例如：InnoDB 间隙锁原理"
            @keyup.enter="runSearch"
          />
          <el-button type="primary" :loading="searching" @click="runSearch">检索</el-button>
        </div>
        <div v-if="searchHits" class="space-y-2.5">
          <el-empty v-if="searchHits.length === 0" description="未命中相关切片" :image-size="60" />
          <div
            v-for="(hit, idx) in searchHits"
            :key="hit.chunkId"
            class="rounded-xl bg-slate-50 border border-slate-200 p-3.5 text-xs"
          >
            <div class="flex items-center justify-between gap-2 mb-1.5">
              <span class="font-mono font-semibold text-slate-800 truncate">#{{ idx + 1 }} {{ hit.headingPath }}</span>
              <span class="font-mono text-slate-400 shrink-0">BM25 {{ hit.score.toFixed(2) }}</span>
            </div>
            <pre class="whitespace-pre-wrap font-sans text-slate-700 leading-relaxed">{{ hit.content }}</pre>
          </div>
        </div>
      </div>
    </el-drawer>

    <!-- 文件富文本预览 / 切片查看 / AI 可视化导图提炼抽屉 -->
    <el-drawer
      v-model="previewDrawerVisible"
      size="68%"
      append-to-body
      destroy-on-close
    >
      <template #header>
        <div class="flex flex-wrap items-center justify-between gap-3 pr-4 w-full">
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <el-icon class="text-slate-600 shrink-0"><Document /></el-icon>
              <span class="font-bold text-slate-900 truncate">{{ previewDoc?.fileName || '文件预览' }}</span>
              <el-tag v-if="previewDoc" size="small" effect="plain">{{ previewDoc.fileType.toUpperCase() }}</el-tag>
              <span v-if="previewDoc" class="text-xs font-mono text-slate-400 shrink-0">
                {{ formatSize(previewDoc.fileSize) }}
              </span>
            </div>
            <div v-if="previewDoc?.relativePath" class="text-[11px] font-mono text-slate-400 truncate mt-0.5">
              {{ previewDoc.relativePath }}
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-2 shrink-0">
            <div class="flex items-center gap-0.5 bg-slate-100 p-0.5 rounded-lg">
              <button
                type="button"
                class="px-2.5 py-1 rounded-md text-xs font-semibold transition cursor-pointer"
                :class="previewMode === 'render' ? 'bg-white text-slate-900 shadow-2xs' : 'text-slate-600 hover:text-slate-900'"
                @click="previewMode = 'render'"
              >
                原文预览
              </button>
              <button
                type="button"
                class="px-2.5 py-1 rounded-md text-xs font-semibold transition cursor-pointer"
                :class="previewMode === 'mindmap' ? 'bg-white text-slate-900 shadow-2xs' : 'text-slate-600 hover:text-slate-900'"
                @click="previewMode = 'mindmap'"
              >
                AI 可视化导图
              </button>
              <button
                type="button"
                class="px-2.5 py-1 rounded-md text-xs font-semibold transition cursor-pointer"
                :class="previewMode === 'chunks' ? 'bg-white text-slate-900 shadow-2xs' : 'text-slate-600 hover:text-slate-900'"
                @click="previewMode = 'chunks'"
              >
                FTS5 切片 ({{ previewChunks.length }})
              </button>
            </div>
            <el-button
              size="small"
              type="primary"
              plain
              :icon="MagicStick"
              :loading="aiMindmapLoading"
              @click="generateVisualMindmap"
            >
              AI 提炼导图
            </el-button>
            <el-button
              size="small"
              plain
              :icon="Notebook"
              @click="openSaveToProjectDialog()"
            >
              存为项目文档
            </el-button>
            <el-tooltip content="复制当前内容" placement="bottom">
              <el-button size="small" circle plain :icon="CopyDocument" @click="copyPreviewContent" />
            </el-tooltip>
          </div>
        </div>
      </template>

      <div v-loading="previewLoading" class="min-h-[300px]">
        <el-empty v-if="!previewLoading && previewChunks.length === 0" description="暂无可预览内容" :image-size="64" />

        <template v-else-if="previewMode === 'render'">
          <div
            v-if="previewIsMarkdown"
            class="rounded-2xl border border-slate-200/80 bg-white px-6 py-5"
          >
            <MarkdownWithMermaid :content="previewFullContent" heading-id-prefix="kb-heading-" />
          </div>
          <pre
            v-else
            class="rounded-2xl border border-slate-200/80 bg-slate-50/70 p-5 text-xs font-mono text-slate-800 whitespace-pre-wrap break-words leading-relaxed overflow-x-auto"
          >{{ previewFormattedCode }}</pre>
        </template>

        <template v-else-if="previewMode === 'mindmap'">
          <div class="rounded-2xl border border-slate-200 bg-white px-6 py-5 space-y-4">
            <div class="flex flex-wrap items-center justify-between gap-2 pb-3 border-b border-slate-100">
              <div class="text-xs text-slate-500">
                自动将技术资料提炼为 Markmap 交互式思维导图、核心要点与自测卡，可一键沉淀到项目文档库
              </div>
              <div class="flex items-center gap-2">
                <el-button
                  v-if="aiMindmapMarkdown.trim()"
                  size="small"
                  type="primary"
                  plain
                  :icon="Notebook"
                  @click="openSaveToProjectDialog('mindmap')"
                >
                  导图存为项目文档
                </el-button>
                <el-button
                  size="small"
                  type="primary"
                  :icon="MagicStick"
                  :loading="aiMindmapLoading"
                  @click="generateVisualMindmap"
                >
                  {{ aiMindmapMarkdown.trim() ? '重新提炼' : '开始提炼导图' }}
                </el-button>
              </div>
            </div>
            <div v-if="aiMindmapLoading && !aiMindmapMarkdown.trim()" class="py-12 text-center text-xs text-slate-500">
              正在调用 AI 解析资料并生成 Markmap 思维导图...
            </div>
            <el-empty
              v-else-if="!aiMindmapMarkdown.trim()"
              description="点击「开始提炼导图」，由 AI 生成可缩放思维导图与核心要点"
              :image-size="64"
            />
            <MarkdownWithMermaid
              v-else
              :content="aiMindmapMarkdown"
              heading-id-prefix="kb-mindmap-"
            />
          </div>
        </template>

        <div v-else class="space-y-3">
          <div
            v-for="c in previewChunks"
            :key="c.id"
            class="rounded-xl border border-slate-200 bg-slate-50/60 p-3.5 text-xs"
          >
            <div class="font-mono font-semibold text-slate-800 mb-1">
              Chunk #{{ c.chunkIndex }} · {{ c.headingPath }}
            </div>
            <pre class="whitespace-pre-wrap font-sans text-slate-700 leading-relaxed">{{ c.content }}</pre>
          </div>
        </div>
      </div>
    </el-drawer>

    <!-- 一键存为项目文档弹窗 -->
    <el-dialog v-model="saveDialogVisible" title="存为项目文档" width="460px" append-to-body>
      <el-form label-position="top" @submit.prevent="saveMindmapToProject">
        <el-form-item label="目标项目">
          <el-select v-model="saveTargetProjectId" placeholder="选择目标项目" style="width: 100%">
            <el-option
              v-for="p in projectOptions"
              :key="p.id"
              :label="p.name"
              :value="p.id"
            />
          </el-select>
        </el-form-item>
        <el-form-item label="目标目录（可选）">
          <el-input v-model="saveDocGroup" placeholder="例如：资料库沉淀" maxlength="60" />
        </el-form-item>
        <el-form-item label="文档标题">
          <el-input v-model="saveDocTitle" placeholder="输入保存后的文档标题" maxlength="80" />
        </el-form-item>
        <div class="flex justify-end gap-2 pt-2">
          <el-button @click="saveDialogVisible = false">取消</el-button>
          <el-button type="primary" native-type="submit">确认保存</el-button>
        </div>
      </el-form>
    </el-dialog>
  </div>
</template>
