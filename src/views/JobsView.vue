<script setup lang="ts">
import { ref } from 'vue';
import { ElMessage } from 'element-plus';
import { Calendar, Plus, Suitcase } from '@element-plus/icons-vue';
import { target } from '../utils/training';

defineEmits<{ (e: 'practice', focus: string): void }>();
const stages = ['待投递', '已投递', '待面试', '面试中', '待反馈', '已获 Offer', '已结束'];
const key = 'mianshi.jobs.v1';

function blank() {
  return { company: '', role: target.value.role, jd: '', stage: stages[0], date: '', notes: '' };
}
type Job = ReturnType<typeof blank>;
const jobs = ref<Job[]>(JSON.parse(localStorage.getItem(key) || '[]'));
const draft = ref(blank());
const editing = ref(false);
const index = ref(-1);

function stageTagType(stage: string): 'info' | 'primary' | 'warning' | 'success' | 'danger' {
  if (stage === '已获 Offer') return 'success';
  if (stage === '面试中' || stage === '待面试') return 'primary';
  if (stage === '待反馈') return 'warning';
  if (stage === '已结束') return 'danger';
  return 'info';
}

function open(i = -1) {
  index.value = i;
  draft.value = i < 0 ? blank() : { ...jobs.value[i] };
  editing.value = true;
}

function commit(next: Job[]) {
  try {
    localStorage.setItem(key, JSON.stringify(next));
    jobs.value = next;
    editing.value = false;
  } catch {
    ElMessage.error('岗位未保存，请检查可用空间');
  }
}

function save() {
  const next = jobs.value.slice();
  if (index.value < 0) next.unshift(draft.value);
  else next[index.value] = draft.value;
  commit(next);
}
</script>

<template>
  <div class="max-w-6xl mx-auto p-7 space-y-5">
    <header class="app-card px-5 py-4 flex flex-wrap justify-between items-center gap-3">
      <div>
        <h1 class="text-2xl font-bold text-slate-900">求职管理</h1>
        <p class="text-xs text-slate-500 mt-1">记录目标公司、JD 要求与面试进度，一键发起针对性模拟面试</p>
      </div>
      <el-button type="primary" :icon="Plus" @click="open()">添加岗位</el-button>
    </header>

    <section v-if="!jobs.length" class="app-card py-16 px-6 text-center space-y-3">
      <div class="w-12 h-12 rounded-2xl bg-blue-50 text-blue-600 flex items-center justify-center mx-auto">
        <Suitcase class="w-6 h-6" />
      </div>
      <h2 class="text-lg font-semibold text-slate-800">准备你的第一场面试</h2>
      <p class="text-xs text-slate-500 max-w-md mx-auto">保存公司和岗位要求，就能用它们练习针对性模拟面试、跟进各轮反馈。</p>
      <el-button plain type="primary" @click="open()">记录第一家公司</el-button>
    </section>

    <article v-for="(job, i) in jobs" :key="i" class="app-card app-card-hover p-5 space-y-3">
      <div class="flex flex-wrap gap-4 items-center">
        <div class="flex-1 min-w-0">
          <h2 class="font-bold text-lg text-slate-900 break-words">{{ job.company }}</h2>
          <p class="text-sm text-slate-500 mt-0.5 break-words">{{ job.role }}</p>
        </div>
        <el-tag :type="stageTagType(job.stage)" effect="light" round>{{ job.stage }}</el-tag>
        <div class="flex items-center gap-2">
          <el-button size="small" @click="open(i)">编辑进度</el-button>
          <el-button
            size="small"
            type="primary"
            plain
            @click="$emit('practice', [job.role, job.jd].filter(Boolean).join('\n'))"
          >
            针对岗位模拟
          </el-button>
        </div>
      </div>

      <div v-if="job.date" class="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-blue-50 text-blue-700 text-xs font-medium">
        <el-icon><Calendar /></el-icon>
        <span>面试时间 {{ job.date.replace('T', ' ') }}</span>
      </div>

      <p v-if="job.notes" class="whitespace-pre-wrap break-words text-sm text-slate-700 leading-6 bg-slate-50/80 rounded-xl p-3 border border-slate-100">
        {{ job.notes }}
      </p>
    </article>

    <el-dialog v-model="editing" :title="index < 0 ? '添加岗位' : '编辑进度'" width="540px" top="5vh">
      <el-form label-position="top">
        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="公司">
            <el-input v-model.trim="draft.company" placeholder="公司名称" />
          </el-form-item>
          <el-form-item label="岗位">
            <el-input v-model.trim="draft.role" placeholder="应聘岗位" maxlength="80" />
          </el-form-item>
        </div>
        <el-form-item label="岗位要求">
          <el-input v-model="draft.jd" type="textarea" :rows="3" placeholder="粘贴岗位要求" />
        </el-form-item>
        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="当前进度">
            <el-select v-model="draft.stage" class="w-full">
              <el-option v-for="s in stages" :key="s" :value="s" />
            </el-select>
          </el-form-item>
          <el-form-item label="面试时间">
            <el-date-picker
              v-model="draft.date"
              type="datetime"
              value-format="YYYY-MM-DD HH:mm"
              placeholder="选择面试时间"
              style="width: 100%"
            />
          </el-form-item>
        </div>
        <el-form-item label="面试记录">
          <el-input v-model="draft.notes" type="textarea" :rows="3" placeholder="记下被问到的问题、反馈和下一步" />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-popconfirm v-if="index >= 0" title="确认删除此岗位和面试记录？" @confirm="commit(jobs.filter((_, i) => i !== index))">
          <template #reference>
            <el-button class="float-left" type="danger" text>删除岗位</el-button>
          </template>
        </el-popconfirm>
        <el-button @click="editing = false">取消</el-button>
        <el-button type="primary" :disabled="!draft.company.trim() || !draft.role.trim()" @click="save">保存岗位</el-button>
      </template>
    </el-dialog>
  </div>
</template>
