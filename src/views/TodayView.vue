<script setup lang="ts">
import { computed, ref } from 'vue';
import { ArrowRight, Document, Microphone, Reading, EditPen } from '@element-plus/icons-vue';
import { ElMessage } from 'element-plus';
import { cards, clock, current, pending, reviewed, target } from '../utils/training';

defineEmits<{ (e: 'go', tab: 'practice' | 'resume' | 'hall' | 'quiz' | 'history'): void }>();
const editing = ref(false);
const form = ref({ ...target.value });
const date = computed(() => clock.value.toLocaleDateString('zh-CN', { month:'long', day:'numeric', weekday:'long' }));
const days = computed(() => Math.round((Date.parse(target.value.date + 'T00:00:00') - new Date(clock.value).setHours(0,0,0,0)) / 86400000));
const progress = computed(() => Math.min(100, reviewed.value.length / target.value.count * 100));
const due = computed(() => pending.value.filter(c => c.due).length);
function save() {
  try {
    localStorage.setItem('mianshi.goal', JSON.stringify(form.value));
    target.value = { ...form.value };
    editing.value = false;
  } catch { ElMessage.error('无法保存目标，请检查本地存储空间'); }
}
</script>

<template>
  <div class="today max-w-6xl mx-auto px-6 xl:px-10 py-7">
    <header class="flex items-center justify-between mb-6">
      <h1 class="text-2xl font-bold">今日备战</h1>
      <span class="text-sm text-slate-500">{{ date }}</span>
    </header>
    <section class="landscape">
      <svg viewBox="0 0 600 250" preserveAspectRatio="xMaxYMax slice" aria-hidden="true">
        <circle cx="432" cy="98" r="66" fill="#fff4cc"/>
        <path fill="#bbbff9" d="M0 227 149 125 231 164 340 81 485 168 600 91V250H0"/>
        <path fill="#8c91e7" d="M0 244 183 175 288 193 461 90 600 157V250H0"/>
        <path fill="#656acd" d="M53 250 276 172 358 202 536 117 600 160V250"/>
        <path fill="#383d89" d="M150 250 368 217 509 166 600 193V250"/>
        <path fill="#c7f6e4" d="M284 250Q303 231 423 224T458 204Q432 194 509 166Q463 192 486 199Q577 224 431 233L366 250"/>
        <path stroke="#323474" stroke-width="3" d="M509 167V110"/>
        <path fill="#fd8159" d="M510 111q12-9 24-3t24-3l-7 12 7 9q-11 8-24 3t-24 3"/>
        <path d="M318 61q8-4 14 4 5-9 15-8m-58 19q5-2 10 3 3-7 11-6" stroke="#555d9b" stroke-width="2" fill="none"/>
      </svg>
      <div class="relative w-3/5">
        <button class="flex items-center gap-2 text-indigo-800 text-sm max-w-full" @click="form = { ...target }; editing = true">
          <span class="truncate">{{ target.role || '设置目标' }}</span><el-icon><EditPen /></el-icon>
        </button>
        <h2 class="text-2xl xl:text-3xl font-bold mt-5 mb-2">{{ progress >= 100 ? '今天的背题目标已完成' : due ? '先复习，再学新题' : '从一道面试题开始' }}</h2>
        <p class="text-slate-600 text-sm mb-6">{{ target.date && days >= 0 ? (days ? '距目标面试还有 ' + days + ' 天' : '今天面试') + ' · ' : '' }}{{ due }} 道待复习，{{ pending.length - due }} 道新题</p>
        <button class="start" @click="$emit('go','practice')">{{ reviewed.length || current?.due ? '继续背题' : '开始背题' }} <el-icon><ArrowRight /></el-icon></button>
      </div>
    </section>
    <div class="grid grid-cols-[1.55fr_1fr] gap-5 mt-5">
      <section class="panel">
        <h3>备战清单</h3>
        <button class="step" @click="$emit('go','practice')">
          <el-icon class="bg-indigo-50 text-indigo-600"><Reading /></el-icon>
          <span>背题训练<small>{{ current?.question || '已完成本轮，随时可以回顾' }}</small></span><el-icon><ArrowRight /></el-icon>
        </button>
        <button class="step" @click="$emit('go','resume')">
          <el-icon class="bg-orange-50 text-orange-600"><Document /></el-icon>
          <span>打磨简历<small>用一段真实经历写清项目亮点</small></span><el-icon><ArrowRight /></el-icon>
        </button>
        <button class="step" @click="$emit('go','hall')">
          <el-icon class="bg-teal-50 text-teal-700"><Microphone /></el-icon>
          <span>模拟面试<small>带上简历，练习项目追问</small></span><el-icon><ArrowRight /></el-icon>
        </button>
      </section>
      <section class="panel">
        <h3>今日进度</h3>
        <div class="progress-circle" :style="{background: 'conic-gradient(#5857db '+progress+'%, #edf0f9 0)'}">
          <div><strong class="text-2xl">{{ reviewed.length }} / {{ target.count }}</strong><small>已练题数</small></div>
        </div>
        <button class="text-indigo-700 text-sm w-full" @click="$emit('go','history')">查看面试复盘</button>
      </section>
    </div>
    <el-dialog v-model="editing" title="设置备战目标" width="430px">
      <el-form label-position="top" @submit.prevent="save">
        <el-form-item label="目标岗位"><el-input v-model="form.role" placeholder="例如，后端开发工程师" maxlength="50" /></el-form-item>
        <el-form-item label="目标面试日期（可选）"><input type="date" v-model="form.date" class="border rounded-lg px-3 w-full" /></el-form-item>
        <el-form-item label="每天练几道题"><el-input-number v-model="form.count" :precision="0" :min="1" :max="100" /></el-form-item>
        <el-button type="primary" native-type="submit" :disabled="!form.count">保存目标</el-button>
      </el-form>
    </el-dialog>
  </div>
</template>

<style scoped>
.landscape {position:relative;overflow:hidden;border-radius:22px;background:linear-gradient(100deg,#e6ebff,#dcdefd);padding:30px 34px;color:#222756}
.landscape svg {position:absolute;right:0;bottom:0;height:100%;width:65%;mask-image:linear-gradient(90deg,transparent,#000 38%)}
.start {display:inline-flex;align-items:center;gap:16px;background:#4845c8;color:white;border-radius:12px;padding:11px 21px;font-size:14px;font-weight:600}
.start:hover {background:#3631a7}
.panel {background:white;border:1px solid #e6e9f1;border-radius:18px;padding:21px 23px 13px;min-width:0}
h3 {font-size:17px;font-weight:650;margin-bottom:8px}
.step {display:flex;align-items:center;gap:14px;width:100%;text-align:left;padding:16px 0;font-size:15px;font-weight:600}
.step + .step {border-top:1px solid #edf0f6}
.step:hover {color:#4845c8}
.step span {min-width:0;flex:1}
.step i:first-child {width:42px;height:42px;border-radius:13px;font-size:20px}
.step i:last-child {color:#94a3b8}
small {display:block;margin-top:4px;color:#64748b;font-weight:400;font-size:13px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.progress-circle,.progress-circle div {display:grid;place-content:center;text-align:center;border-radius:50%}
.progress-circle {width:144px;height:144px;margin:22px auto}
.progress-circle div {width:128px;height:128px;background:white}
</style>
