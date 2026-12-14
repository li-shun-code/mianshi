<script setup lang="ts">
import { ref } from 'vue';
import { ElMessage } from 'element-plus';
import { target } from '../utils/training';

defineEmits<{ (e: 'practice', focus: string): void }>();
const stages = ['待投递','已投递','待面试','面试中','待反馈','已获 Offer','已结束'];
const key = 'mianshi.jobs.v1';
function blank() {
  return { company: '', role: target.value.role, jd: '', stage: stages[0], date: '', notes: '' };
}
type Job = ReturnType<typeof blank>;
const jobs = ref<Job[]>(JSON.parse(localStorage.getItem(key) || '[]'));
const draft = ref(blank());
const editing = ref(false);
const index = ref(-1);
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
  } catch { ElMessage.error('岗位未保存，请检查可用空间'); }
}
function save() {
  const next = jobs.value.slice();
  if (index.value < 0) next.unshift(draft.value);
  else next[index.value] = draft.value;
  commit(next);
}
</script>

<template>
  <div class="max-w-6xl mx-auto p-7">
    <header class="flex justify-between items-center mb-6">
      <h1 class="text-2xl font-bold">求职管理</h1>
      <el-button type="primary" @click="open()">添加岗位</el-button>
    </header>
    <section v-if="!jobs.length" class="app-card py-16 text-center">
      <h2 class="text-xl font-semibold">准备你的第一场面试</h2>
      <p class="my-4 text-slate-500">保存公司和岗位要求，就能用它们练习面试、跟进进度。</p>
      <el-button plain type="primary" @click="open()">记录第一家公司</el-button>
    </section>
    <article v-for="(job,i) in jobs" :key="i" class="app-card mb-4 p-5">
      <div class="flex gap-4 items-center">
        <div class="flex-1 min-w-0">
          <h2 class="font-bold text-lg break-words">{{ job.company }}</h2>
          <p class="text-slate-500 mt-1 break-words">{{ job.role }}</p>
        </div>
        <el-tag>{{ job.stage }}</el-tag>
        <el-button @click="open(i)">编辑进度</el-button>
        <el-button type="primary" plain @click="$emit('practice', [job.role, job.jd].filter(Boolean).join('\n'))">针对岗位模拟</el-button>
      </div>
      <p v-if="job.date" class="text-indigo-700 mt-3">面试时间 {{ job.date.replace('T',' ') }}</p>
      <p v-if="job.notes" class="whitespace-pre-wrap break-words mt-3 text-sm">{{ job.notes }}</p>
    </article>
    <el-dialog v-model="editing" :title="index < 0 ? '添加岗位' : '编辑进度'" width="520px" top="5vh">
      <el-form label-position="top">
        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="公司"><el-input v-model.trim="draft.company" placeholder="公司名称" /></el-form-item>
          <el-form-item label="岗位"><el-input v-model.trim="draft.role" placeholder="应聘岗位" maxlength="80" /></el-form-item>
        </div>
        <el-form-item label="岗位要求"><el-input v-model="draft.jd" type="textarea" :rows="3" placeholder="粘贴岗位要求" /></el-form-item>
        <div class="grid grid-cols-2 gap-4">
          <el-form-item label="当前进度"><el-select v-model="draft.stage"><el-option v-for="s in stages" :key="s" :value="s" /></el-select></el-form-item>
          <el-form-item label="面试时间"><input type="datetime-local" v-model="draft.date" class="border rounded-md px-2 w-full" /></el-form-item>
        </div>
        <el-form-item label="面试记录"><el-input v-model="draft.notes" type="textarea" placeholder="记下被问到的问题、反馈和下一步" /></el-form-item>
      </el-form>
      <template #footer>
        <el-popconfirm v-if="index >= 0" title="确认删除此岗位和面试记录？" @confirm="commit(jobs.filter((_,i) => i !== index))">
          <template #reference><el-button class="float-left" type="danger" text>删除岗位</el-button></template>
        </el-popconfirm>
        <el-button @click="editing = false">取消</el-button>
        <el-button type="primary" :disabled="!draft.company.trim() || !draft.role.trim()" @click="save">保存岗位</el-button>
      </template>
    </el-dialog>
  </div>
</template>
