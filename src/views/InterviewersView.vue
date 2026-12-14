<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { tauriApi, type DocItem, type FolderItem, type InterviewerView } from '../api/tauri';

const interviewers = ref<InterviewerView[]>([]);
const folders = ref<FolderItem[]>([]);
const docs = ref<DocItem[]>([]);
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
  const [ivs, kb] = await Promise.all([tauriApi.listInterviewers(), tauriApi.getKnowledgeOverview()]);
  interviewers.value = ivs;
  folders.value = kb.folders;
  docs.value = kb.docs;
}

function openCreate() {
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
}

function openEdit(item: InterviewerView) {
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

onMounted(loadAll);
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 py-7 space-y-6">
    <div class="flex items-center justify-between">
      <div>
        <h1 class="text-2xl font-bold text-slate-900">多面试官管理</h1>
        <p class="text-xs text-slate-500 mt-1">自定义不同岗位的面试官人设、考察维度与专属资料库绑定</p>
      </div>
      <el-button type="primary" @click="openCreate">+ 新建面试官</el-button>
    </div>

    <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-5">
      <div
        v-for="item in interviewers"
        :key="item.id"
        class="bg-white rounded-2xl border border-blue-100 overflow-hidden shadow-xs flex flex-col justify-between"
      >
        <div class="h-1.5 bg-gradient-to-r from-blue-600 to-sky-400" />
        <div class="p-5 flex-1 flex flex-col justify-between">
          <div>
            <div class="flex items-start justify-between gap-2">
              <div class="flex items-center gap-3">
                <div class="w-11 h-11 rounded-2xl bg-blue-50 border border-blue-100 flex items-center justify-center text-2xl">
                  {{ item.avatarEmoji }}
                </div>
                <div>
                  <h3 class="font-bold text-slate-900 text-base">{{ item.name }}</h3>
                  <p class="text-xs text-slate-500">{{ item.roleTitle }}</p>
                </div>
              </div>
              <el-tag size="small" type="info" round>{{ item.difficulty }}</el-tag>
            </div>
            <p class="mt-3 text-xs text-slate-600 line-clamp-3 leading-relaxed">{{ item.systemPrompt }}</p>
            <div class="mt-3 flex flex-wrap gap-1.5">
              <el-tag v-for="dim in item.dimensions" :key="dim" size="small" effect="plain">{{ dim }}</el-tag>
            </div>
          </div>

          <div class="mt-4 pt-3 border-t border-slate-100 flex items-center justify-between">
            <el-tag size="small" type="success" effect="light" round>📚 {{ item.resolvedDocCount }} 篇资料</el-tag>
            <div class="flex items-center gap-1">
              <el-button size="small" type="primary" text @click="openEdit(item)">编辑</el-button>
              <el-button size="small" type="danger" text @click="remove(item)">删除</el-button>
            </div>
          </div>
        </div>
      </div>
    </div>

    <el-dialog v-model="dialogVisible" :title="form.id ? '编辑面试官' : '新建专属面试官'" width="680px" destroy-on-close>
      <el-form label-position="top" class="space-y-1">
        <div class="grid grid-cols-4 gap-3">
          <el-form-item label="头像 Emoji">
            <el-input v-model="form.avatarEmoji" />
          </el-form-item>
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
          <el-form-item label="绑定资料文件夹（自动覆盖子目录）">
            <el-select v-model="form.boundFolderIds" multiple collapse-tags class="w-full" placeholder="选择文件夹">
              <el-option v-for="f in folders" :key="f.id" :label="'📂 ' + f.fullPath" :value="f.id" />
            </el-select>
          </el-form-item>
          <el-form-item label="绑定单个文档">
            <el-select v-model="form.boundDocIds" multiple collapse-tags class="w-full" placeholder="选择文档">
              <el-option v-for="d in docs" :key="d.id" :label="'📄 ' + d.relativePath" :value="d.id" />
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
