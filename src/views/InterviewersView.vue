<script setup lang="ts">
import { onActivated, onMounted, ref } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { FolderOpened, Plus } from '@element-plus/icons-vue';
import { tauriApi, type DocItem, type FolderItem, type InterviewerView } from '../api/tauri';

const interviewers = ref<InterviewerView[]>([]);
const folders = ref<FolderItem[]>([]);
const docOptions = ref<DocItem[]>([]);
const searchingDocs = ref(false);
const dialogVisible = ref(false);
const saving = ref(false);

const form = ref({
  id: null as number | null,
  name: '',
  roleTitle: 'Java 后端面试官',
  difficulty: '中高级',
  avatarEmoji: '🧑‍💻',
  systemPrompt: '',
  dimensionsText: '基础原理, 项目深挖, 系统设计',
  maxRounds: 10,
  ttsVoice: 'zh-CN-YunxiNeural',
  ttsRate: '+0%',
  boundFolderIds: [] as number[],
  boundDocIds: [] as number[],
});

async function loadAll() {
  // 仅加载面试官与目录树，绝不一次性拉取数千文档，秒开无卡顿
  const [ivs, kb] = await Promise.all([tauriApi.listInterviewers(), tauriApi.listKnowledgeFolders()]);
  interviewers.value = ivs;
  folders.value = kb.folders;
}

async function searchDocsRemote(query: string) {
  searchingDocs.value = true;
  try {
    const res = await tauriApi.listKnowledgeDocs(0, query.trim(), 1, 50);
    docOptions.value = res.items;
  } finally {
    searchingDocs.value = false;
  }
}

async function openCreate() {
  form.value = {
    id: null,
    name: '',
    roleTitle: 'Java 资深后端面试官',
    difficulty: '中高级',
    avatarEmoji: '🧑‍💻',
    systemPrompt: '你是一位严谨务实的技术面试官，注重底层原理与工程实践，一次只问一个核心问题。',
    dimensionsText: '基础原理, 项目深挖, 系统设计, 性能调优',
    maxRounds: 10,
    ttsVoice: 'zh-CN-YunxiNeural',
    ttsRate: '+0%',
    boundFolderIds: [],
    boundDocIds: [],
  };
  dialogVisible.value = true;
  void searchDocsRemote('');
}

async function openEdit(item: InterviewerView) {
  form.value = {
    id: item.id,
    name: item.name,
    roleTitle: item.roleTitle,
    difficulty: item.difficulty,
    avatarEmoji: item.avatarEmoji,
    systemPrompt: item.systemPrompt,
    dimensionsText: item.dimensions.join(', '),
    maxRounds: item.maxRounds,
    ttsVoice: item.ttsVoice,
    ttsRate: item.ttsRate,
    boundFolderIds: [...item.boundFolderIds],
    boundDocIds: [...item.boundDocIds],
  };
  dialogVisible.value = true;
  void searchDocsRemote('');
}

async function save() {
  if (!form.value.name.trim() || !form.value.systemPrompt.trim()) {
    ElMessage.warning('请填写面试官名称和系统提示词');
    return;
  }
  saving.value = true;
  try {
    await tauriApi.saveInterviewer({
      id: form.value.id,
      name: form.value.name,
      roleTitle: form.value.roleTitle,
      difficulty: form.value.difficulty,
      avatarEmoji: form.value.avatarEmoji,
      systemPrompt: form.value.systemPrompt,
      dimensions: form.value.dimensionsText
        .split(/[,，]/)
        .map((s) => s.trim())
        .filter(Boolean),
      maxRounds: form.value.maxRounds,
      ttsVoice: form.value.ttsVoice,
      ttsRate: form.value.ttsRate,
      boundFolderIds: form.value.boundFolderIds,
      boundDocIds: form.value.boundDocIds,
    });
    dialogVisible.value = false;
    await loadAll();
    ElMessage.success('面试官配置已保存');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    saving.value = false;
  }
}

async function remove(item: InterviewerView) {
  try {
    await ElMessageBox.confirm(`确认删除面试官「${item.name}」吗？该操作不可撤销。`, '删除面试官', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteInterviewer(item.id);
    await loadAll();
    ElMessage.success('已删除面试官');
  } catch {
    // cancelled
  }
}

function difficultyTagType(d: string): 'success' | 'primary' | 'warning' | 'danger' {
  if (d.includes('初级')) return 'success';
  if (d.includes('高级') || d.includes('架构')) return 'warning';
  return 'primary';
}

onMounted(loadAll);
onActivated(loadAll);
</script>

<template>
  <div class="max-w-7xl mx-auto px-6 py-6 space-y-6">
    <div class="flex items-center justify-between">
      <div>
        <h1 class="text-xl font-bold text-slate-900 tracking-tight">面试官管理</h1>
        <p class="text-xs text-slate-500 mt-1">自定义不同岗位的面试官人设、考察维度与专属资料库范围</p>
      </div>
      <el-button type="primary" :icon="Plus" @click="openCreate">新建面试官</el-button>
    </div>

    <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-5">
      <div
        v-for="item in interviewers"
        :key="item.id"
        class="app-card app-card-hover p-5 flex flex-col justify-between"
      >
        <div>
          <div class="flex items-start justify-between gap-2">
            <div class="flex items-center gap-3 min-w-0">
              <div class="w-11 h-11 rounded-xl bg-blue-50 text-blue-700 border border-blue-100 flex items-center justify-center font-bold text-base shrink-0">
                {{ item.name.slice(0, 1) }}
              </div>
              <div class="min-w-0">
                <h3 class="font-bold text-slate-900 text-[15px] truncate">{{ item.name }}</h3>
                <p class="text-xs text-slate-500 truncate mt-0.5">{{ item.roleTitle }}</p>
              </div>
            </div>
            <el-tag size="small" :type="difficultyTagType(item.difficulty)" effect="light" round>{{ item.difficulty }}</el-tag>
          </div>
          <p class="mt-3.5 text-xs text-slate-600 line-clamp-3 leading-relaxed min-h-[54px]">
            {{ item.systemPrompt }}
          </p>
          <div class="mt-3 flex flex-wrap gap-1.5">
            <span
              v-for="dim in item.dimensions.slice(0, 4)"
              :key="dim"
              class="px-2 py-0.5 rounded-md bg-slate-50 border border-slate-200/80 text-[11px] text-slate-600"
            >
              {{ dim }}
            </span>
          </div>
        </div>

        <div class="mt-4 pt-3.5 border-t border-slate-100 flex items-center justify-between">
          <span class="inline-flex items-center gap-1 text-xs text-blue-600 font-medium">
            <el-icon :size="13"><FolderOpened /></el-icon>
            资料 {{ item.resolvedDocCount }} 篇
          </span>
          <div class="flex items-center gap-1">
            <el-button size="small" type="primary" text @click="openEdit(item)">编辑</el-button>
            <el-button size="small" type="danger" text @click="remove(item)">删除</el-button>
          </div>
        </div>
      </div>
    </div>

    <el-dialog v-model="dialogVisible" :title="form.id ? '编辑面试官' : '新建专属面试官'" width="680px" destroy-on-close>
      <el-form label-position="top" class="space-y-1">
        <div class="grid grid-cols-3 gap-3">
          <el-form-item label="名称" class="col-span-2">
            <el-input v-model="form.name" placeholder="例如：林架构" />
          </el-form-item>
          <el-form-item label="难度">
            <el-select v-model="form.difficulty" class="w-full">
              <el-option value="初级" label="初级" />
              <el-option value="中级" label="中级" />
              <el-option value="中高级" label="中高级" />
              <el-option value="高级/架构" label="高级/架构" />
            </el-select>
          </el-form-item>
        </div>

        <div class="grid grid-cols-3 gap-3">
          <el-form-item label="岗位头衔" class="col-span-2">
            <el-input v-model="form.roleTitle" />
          </el-form-item>
          <el-form-item label="最大轮次">
            <el-input-number v-model="form.maxRounds" :min="4" :max="20" class="w-full" />
          </el-form-item>
        </div>

        <el-form-item label="系统提示词 (System Prompt)">
          <el-input v-model="form.systemPrompt" type="textarea" :rows="4" />
        </el-form-item>

        <el-form-item label="考察维度（逗号分隔）">
          <el-input v-model="form.dimensionsText" />
        </el-form-item>

        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="绑定资料文件夹（推荐，自动覆盖子目录）">
            <el-select v-model="form.boundFolderIds" multiple filterable collapse-tags class="w-full" placeholder="搜索或选择文件夹">
              <el-option
                v-for="f in folders"
                :key="f.id"
                :label="`${f.fullPath} (${f.docCount}篇)`"
                :value="f.id"
              />
            </el-select>
          </el-form-item>
          <el-form-item label="绑定单个文档（输入关键词检索）">
            <el-select
              v-model="form.boundDocIds"
              multiple
              filterable
              remote
              reserve-keyword
              collapse-tags
              :remote-method="searchDocsRemote"
              :loading="searchingDocs"
              class="w-full"
              placeholder="输入文件名搜索（最多展示50条）"
            >
              <el-option v-for="d in docOptions" :key="d.id" :label="d.relativePath" :value="d.id" />
            </el-select>
          </el-form-item>
        </div>
      </el-form>

      <template #footer>
        <el-button @click="dialogVisible = false">取消</el-button>
        <el-button type="primary" :loading="saving" @click="save">保存配置</el-button>
      </template>
    </el-dialog>
  </div>
</template>
