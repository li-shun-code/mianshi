<script setup lang="ts">
import { computed, ref } from 'vue';
import { ArrowRight, Document, Microphone, Notebook, Reading, EditPen } from '@element-plus/icons-vue';
import { ElMessage } from 'element-plus';
import { clock, current, pending, reviewed, target } from '../utils/training';

defineEmits<{ (e: 'go', tab: 'practice' | 'projects' | 'resume' | 'hall' | 'quiz' | 'history'): void }>();
const editing = ref(false);
const form = ref({ ...target.value });
const date = computed(() => clock.value.toLocaleDateString('zh-CN', { month: 'long', day: 'numeric', weekday: 'long' }));
const days = computed(() =>
  Math.round((Date.parse(target.value.date + 'T00:00:00') - new Date(clock.value).setHours(0, 0, 0, 0)) / 86400000),
);
const progress = computed(() => Math.min(100, (reviewed.value.length / target.value.count) * 100));
const due = computed(() => pending.value.filter((c) => c.due).length);

function save() {
  try {
    localStorage.setItem('mianshi.goal', JSON.stringify(form.value));
    target.value = { ...form.value };
    editing.value = false;
    ElMessage.success('备战目标已更新');
  } catch {
    ElMessage.error('无法保存目标，请检查本地存储空间');
  }
}
</script>

<template>
  <div class="today max-w-6xl mx-auto px-6 xl:px-10 py-7">
    <header class="flex items-center justify-between mb-6">
      <div>
        <h1 class="text-2xl font-bold text-slate-900 tracking-tight">今日备战</h1>
        <p class="text-xs text-slate-500 mt-1">聚焦每日高频题、项目梳理与模拟实战</p>
      </div>
      <span class="px-3 py-1.5 rounded-full bg-white border border-slate-200/80 text-xs font-medium text-slate-600 shadow-2xs">
        {{ date }}
      </span>
    </header>

    <section class="landscape">
      <svg viewBox="0 0 600 250" preserveAspectRatio="xMaxYMax slice" aria-hidden="true">
        <circle cx="436" cy="94" r="62" fill="#e0f2fe" />
        <path fill="#bfdbfe" d="M0 227 149 125 231 164 340 81 485 168 600 91V250H0" />
        <path fill="#93c5fd" d="M0 244 183 175 288 193 461 90 600 157V250H0" />
        <path fill="#3b82f6" d="M53 250 276 172 358 202 536 117 600 160V250" />
        <path fill="#1d4ed8" d="M150 250 368 217 509 166 600 193V250" />
        <path fill="#bae6fd" d="M284 250Q303 231 423 224T458 204Q432 194 509 166Q463 192 486 199Q577 224 431 233L366 250" />
        <path stroke="#1e3a8a" stroke-width="3" d="M509 167V110" />
        <path fill="#0284c7" d="M510 111q12-9 24-3t24-3l-7 12 7 9q-11 8-24 3t-24 3" />
        <path d="M318 61q8-4 14 4 5-9 15-8m-58 19q5-2 10 3 3-7 11-6" stroke="#2563eb" stroke-width="2" fill="none" />
      </svg>

      <div class="relative w-3/5">
        <button
          type="button"
          class="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-white/85 border border-blue-200/80 text-blue-700 text-xs font-semibold max-w-full hover:bg-white transition cursor-pointer shadow-2xs"
          @click="form = { ...target }; editing = true"
        >
          <span class="truncate">{{ target.role || '设置目标岗位' }}</span>
          <el-icon><EditPen /></el-icon>
        </button>

        <h2 class="text-2xl xl:text-3xl font-bold mt-4 mb-2 text-slate-900 tracking-tight">
          {{ progress >= 100 ? '今天的背题目标已完成' : due ? '先复习，再学新题' : '从一道面试题开始' }}
        </h2>
        <p class="text-slate-600 text-sm mb-6">
          {{ target.date && days >= 0 ? (days ? '距目标面试还有 ' + days + ' 天' : '今天面试') + ' · ' : '' }}
          {{ due }} 道待复习，{{ pending.length - due }} 道新题
        </p>

        <button type="button" class="start cursor-pointer" @click="$emit('go', 'practice')">
          {{ reviewed.length || current?.due ? '继续背题' : '开始背题' }}
          <el-icon><ArrowRight /></el-icon>
        </button>
      </div>
    </section>

    <div class="grid grid-cols-1 lg:grid-cols-[1.55fr_1fr] gap-5 mt-5">
      <section class="panel">
        <h3>备战清单</h3>
        <button type="button" class="step" @click="$emit('go', 'practice')">
          <el-icon class="bg-blue-50 text-blue-600"><Reading /></el-icon>
          <span>背题训练<small>{{ current?.question || '已完成本轮，随时可以回顾' }}</small></span>
          <el-icon><ArrowRight /></el-icon>
        </button>
        <button type="button" class="step" @click="$emit('go', 'projects')">
          <el-icon class="bg-sky-50 text-sky-600"><Notebook /></el-icon>
          <span>梳理项目业务<small>与 AI 对话吃透核心业务流程与架构，并同步到简历</small></span>
          <el-icon><ArrowRight /></el-icon>
        </button>
        <button type="button" class="step" @click="$emit('go', 'resume')">
          <el-icon class="bg-amber-50 text-amber-600"><Document /></el-icon>
          <span>打磨简历<small>用真实项目经历写清 STAR 工程亮点</small></span>
          <el-icon><ArrowRight /></el-icon>
        </button>
        <button type="button" class="step" @click="$emit('go', 'hall')">
          <el-icon class="bg-emerald-50 text-emerald-600"><Microphone /></el-icon>
          <span>模拟面试<small>带上简历，演练高强度项目深挖追问</small></span>
          <el-icon><ArrowRight /></el-icon>
        </button>
      </section>

      <section class="panel flex flex-col justify-between">
        <h3>今日进度</h3>
        <div
          class="progress-circle"
          :style="{ background: 'conic-gradient(#2563eb ' + progress + '%, #e2e8f0 0)' }"
        >
          <div>
            <strong class="text-2xl text-slate-900 tabular-nums">{{ reviewed.length }} / {{ target.count }}</strong>
            <small>已练题数</small>
          </div>
        </div>
        <button
          type="button"
          class="text-blue-600 hover:text-blue-700 font-medium text-sm w-full py-2 rounded-xl hover:bg-blue-50/70 transition cursor-pointer"
          @click="$emit('go', 'history')"
        >
          查看面试复盘
        </button>
      </section>
    </div>

    <el-dialog v-model="editing" title="设置备战目标" width="440px">
      <el-form label-position="top" @submit.prevent="save">
        <el-form-item label="目标岗位">
          <el-input v-model="form.role" placeholder="例如：后端开发工程师" maxlength="50" />
        </el-form-item>
        <el-form-item label="目标面试日期（可选）">
          <el-date-picker
            v-model="form.date"
            type="date"
            value-format="YYYY-MM-DD"
            placeholder="选择目标面试日期"
            style="width: 100%"
          />
        </el-form-item>
        <el-form-item label="每天练几道题">
          <el-input-number v-model="form.count" :precision="0" :min="1" :max="100" />
        </el-form-item>
        <div class="flex justify-end gap-2 pt-2">
          <el-button @click="editing = false">取消</el-button>
          <el-button type="primary" native-type="submit" :disabled="!form.count">保存目标</el-button>
        </div>
      </el-form>
    </el-dialog>
  </div>
</template>

<style scoped>
.landscape {
  position: relative;
  overflow: hidden;
  border-radius: 22px;
  background: linear-gradient(110deg, #eff6ff 0%, #dbeafe 55%, #e0f2fe 100%);
  border: 1px solid #bfdbfe;
  padding: 30px 34px;
  color: #0f172a;
  box-shadow: 0 8px 28px rgba(37, 99, 235, 0.08);
}
.landscape svg {
  position: absolute;
  right: 0;
  bottom: 0;
  height: 100%;
  width: 65%;
  mask-image: linear-gradient(90deg, transparent, #000 38%);
}
.start {
  display: inline-flex;
  align-items: center;
  gap: 12px;
  background: linear-gradient(135deg, #2563eb, #0284c7);
  color: #ffffff;
  border-radius: 12px;
  padding: 11px 22px;
  font-size: 14px;
  font-weight: 600;
  box-shadow: 0 6px 16px rgba(37, 99, 235, 0.25);
  transition: transform 0.16s ease, box-shadow 0.16s ease;
}
.start:hover {
  transform: translateY(-1px);
  box-shadow: 0 8px 20px rgba(37, 99, 235, 0.32);
}
.panel {
  background: #ffffff;
  border: 1px solid #e2e8f0;
  border-radius: 18px;
  padding: 21px 23px 15px;
  min-width: 0;
  box-shadow: 0 1px 2px rgba(15, 23, 42, 0.03), 0 6px 20px rgba(37, 99, 235, 0.03);
}
h3 {
  font-size: 16px;
  font-weight: 700;
  color: #0f172a;
  margin-bottom: 8px;
}
.step {
  display: flex;
  align-items: center;
  gap: 14px;
  width: 100%;
  text-align: left;
  padding: 14px 6px;
  border-radius: 12px;
  font-size: 14.5px;
  font-weight: 600;
  color: #1e293b;
  transition: background-color 0.15s ease, color 0.15s ease;
  cursor: pointer;
}
.step + .step {
  border-top: 1px solid #f1f5f9;
}
.step:hover {
  background-color: #f8fafc;
  color: #2563eb;
}
.step span {
  min-width: 0;
  flex: 1;
}
.step i:first-child {
  width: 40px;
  height: 40px;
  border-radius: 12px;
  font-size: 19px;
}
.step i:last-child {
  color: #94a3b8;
}
small {
  display: block;
  margin-top: 3px;
  color: #64748b;
  font-weight: 400;
  font-size: 12.5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.progress-circle,
.progress-circle div {
  display: grid;
  place-content: center;
  text-align: center;
  border-radius: 50%;
}
.progress-circle {
  width: 152px;
  height: 152px;
  margin: 20px auto;
}
.progress-circle div {
  width: 132px;
  height: 132px;
  background: #ffffff;
}
</style>
