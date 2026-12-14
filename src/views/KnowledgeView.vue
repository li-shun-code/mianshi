<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { tauriApi, type DocItem, type FolderItem, type RagHit } from '../api/tauri';

const folders = ref<FolderItem[]>([]);
const docs = ref<DocItem[]>([]);
const selectedFolderId = ref<number>(0);
const importing = ref(false);

const searchQuery = ref('');
const searching = ref(false);
const searchHits = ref<RagHit[] | null>(null);

const chunkDialogVisible = ref(false);
const previewDocName = ref('');
const previewChunks = ref<Array<{ id: number; chunkIndex: number; headingPath: string; content: string }>>([]);

const filteredDocs = computed(() => {
  if (selectedFolderId.value === 0) return docs.value;
  return docs.value.filter((d) => d.folderId === selectedFolderId.value);
});

const selectedFolderPath = computed(() => {
  if (selectedFolderId.value === 0) return '/';
  return folders.value.find((f) => f.id === selectedFolderId.value)?.fullPath || '/';
});

async function loadOverview() {
  const data = await tauriApi.getKnowledgeOverview();
  folders.value = data.folders;
  docs.value = data.docs;
}

async function createFolder() {
  try {
    const { value } = await ElMessageBox.prompt('请输入新文件夹名称（将创建在当前目录下）：', '新建文件夹', {
      confirmButtonText: '创建',
      cancelButtonText: '取消',
      inputPlaceholder: '例如：Java 并发面经',
      inputValidator: (v) => (v && v.trim().length > 0 ? true : '文件夹名称不能为空'),
    });
    await tauriApi.createKnowledgeFolder(selectedFolderId.value, value.trim());
    await loadOverview();
    ElMessage.success('文件夹已创建');
  } catch {
    // cancelled
  }
}

async function removeFolder(f: FolderItem) {
  try {
    await ElMessageBox.confirm(`确认删除目录「${f.fullPath}」及其下所有文档与 FTS5 索引吗？`, '删除目录', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteKnowledgeFolder(f.id);
    if (selectedFolderId.value === f.id) selectedFolderId.value = 0;
    await loadOverview();
    ElMessage.success('目录已删除');
  } catch {
    // cancelled
  }
}

async function importFiles() {
  const paths = await tauriApi.pickFiles(true, ['md', 'markdown', 'txt', 'zip', 'json', 'yaml', 'yml']);
  if (paths.length === 0) return;
  importing.value = true;
  try {
    const count = await tauriApi.importKnowledgeFiles(selectedFolderId.value, paths);
    await loadOverview();
    ElMessage.success(`成功导入并建立 FTS5 索引：${count} 篇文档`);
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
    await loadOverview();
    ElMessage.success('文档已删除');
  } catch {
    // cancelled
  }
}

async function openChunks(doc: DocItem) {
  previewDocName.value = doc.fileName;
  previewChunks.value = await tauriApi.getDocChunks(doc.id);
  chunkDialogVisible.value = true;
}

async function runSearch() {
  if (!searchQuery.value.trim()) return;
  searching.value = true;
  try {
    searchHits.value = await tauriApi.searchKnowledgeRag(
      searchQuery.value.trim(),
      selectedFolderId.value || undefined,
      5,
    );
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    searching.value = false;
  }
}

onMounted(loadOverview);
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 py-7 space-y-6">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div>
        <h1 class="text-2xl font-bold text-slate-900">本地树形资料库（无向量 FTS5 RAG）</h1>
        <p class="text-xs text-slate-500 mt-1">支持直接导入本地 Markdown / 文本及 ZIP 压缩包（自动保留原多级目录结构并建立 SQLite FTS5 BM25 索引）</p>
      </div>
      <div class="flex items-center gap-2">
        <el-button @click="createFolder">+ 新建文件夹</el-button>
        <el-button type="primary" :loading="importing" @click="importFiles">📤 导入本地资料 / ZIP</el-button>
      </div>
    </div>

    <div class="grid grid-cols-1 lg:grid-cols-12 gap-5">
      <!-- 左侧目录 -->
      <aside class="lg:col-span-4 bg-white rounded-2xl border border-blue-100 p-4 shadow-xs self-start space-y-1">
        <div class="flex items-center justify-between pb-2.5 mb-2 border-b border-slate-100 text-xs font-bold text-slate-500">
          <span>📂 目录树</span>
          <span>共 {{ docs.length }} 篇</span>
        </div>

        <button
          type="button"
          @click="selectedFolderId = 0"
          class="w-full text-left px-3 py-2 rounded-xl text-sm transition cursor-pointer"
          :class="selectedFolderId === 0 ? 'bg-blue-50 text-blue-700 font-semibold' : 'text-slate-700 hover:bg-slate-50'"
        >
          📁 全部资料（根目录）
        </button>

        <div
          v-for="f in folders"
          :key="f.id"
          class="group flex items-center justify-between rounded-xl px-3 py-2 text-sm transition"
          :class="selectedFolderId === f.id ? 'bg-blue-50 text-blue-700 font-semibold' : 'text-slate-700 hover:bg-slate-50'"
        >
          <button type="button" class="flex-1 text-left truncate cursor-pointer" @click="selectedFolderId = f.id">
            📂 {{ f.fullPath }}
          </button>
          <el-button size="small" type="danger" text class="opacity-0 group-hover:opacity-100" @click="removeFolder(f)">
            删除
          </el-button>
        </div>
      </aside>

      <!-- 右侧文档列表 + FTS5 调试台 -->
      <section class="lg:col-span-8 space-y-5">
        <div class="bg-white rounded-2xl border border-blue-100 overflow-hidden shadow-xs">
          <div class="px-5 py-3.5 bg-blue-50/40 border-b border-blue-100 flex items-center justify-between text-sm">
            <span class="font-semibold text-slate-800">当前目录：<code class="text-blue-700">{{ selectedFolderPath }}</code></span>
            <span class="text-xs text-slate-500">{{ filteredDocs.length }} 份文档</span>
          </div>

          <el-empty v-if="filteredDocs.length === 0" description="当前目录暂无资料，点击右上角导入 Markdown、TXT 或 ZIP 压缩包" />

          <el-table v-else :data="filteredDocs" stripe>
            <el-table-column prop="fileName" label="文件名" min-width="180" />
            <el-table-column prop="fileType" label="类型" width="80">
              <template #default="{ row }">
                <el-tag size="small" effect="plain">{{ row.fileType.toUpperCase() }}</el-tag>
              </template>
            </el-table-column>
            <el-table-column prop="chunkCount" label="切片" width="75" />
            <el-table-column label="操作" width="150" align="right">
              <template #default="{ row }">
                <el-button size="small" type="primary" text @click="openChunks(row)">切片</el-button>
                <el-button size="small" type="danger" text @click="removeDoc(row)">删除</el-button>
              </template>
            </el-table-column>
          </el-table>
        </div>

        <!-- FTS5 检索调试台 -->
        <div class="bg-white rounded-2xl border border-blue-100 p-5 shadow-xs space-y-4">
          <div>
            <h2 class="font-bold text-slate-900 text-base">无向量 FTS5 检索调试台</h2>
            <p class="text-xs text-slate-500 mt-0.5">纯本地 SQLite FTS5 BM25 检索，零 Embedding 成本，秒级召回</p>
          </div>
          <div class="flex gap-2">
            <el-input v-model="searchQuery" placeholder="输入技术问题测试召回，例如：InnoDB 间隙锁原理" @keyup.enter="runSearch" />
            <el-button type="primary" :loading="searching" @click="runSearch">测试召回</el-button>
          </div>
          <div v-if="searchHits" class="space-y-2.5">
            <div v-if="searchHits.length === 0" class="text-xs text-slate-400 text-center py-4">未命中相关切片</div>
            <div
              v-for="(hit, idx) in searchHits"
              :key="hit.chunkId"
              class="rounded-xl bg-blue-50/40 border border-blue-100 p-3.5 text-xs"
            >
              <div class="flex items-center justify-between mb-1">
                <span class="font-mono font-semibold text-blue-700">#{{ idx + 1 }} {{ hit.headingPath }}</span>
                <span class="font-mono text-slate-400">BM25: {{ hit.score.toFixed(2) }}</span>
              </div>
              <pre class="whitespace-pre-wrap font-sans text-slate-700 leading-relaxed">{{ hit.content }}</pre>
            </div>
          </div>
        </div>
      </section>
    </div>

    <el-dialog v-model="chunkDialogVisible" :title="`文档切片预览：${previewDocName}`" width="720px">
      <div class="max-h-[65vh] overflow-y-auto space-y-3">
        <div v-for="c in previewChunks" :key="c.id" class="rounded-xl border border-blue-100 bg-blue-50/30 p-3.5 text-xs">
          <div class="font-mono font-semibold text-blue-700 mb-1">Chunk #{{ c.chunkIndex }} · {{ c.headingPath }}</div>
          <pre class="whitespace-pre-wrap font-sans text-slate-700 leading-relaxed">{{ c.content }}</pre>
        </div>
      </div>
    </el-dialog>
  </div>
</template>
