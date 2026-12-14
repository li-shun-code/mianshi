<script setup lang="ts">
import { computed, ref } from 'vue';
import { cards, now, selected, type Card } from '../utils/training';

const props = defineProps<{ analysis: boolean }>();
const emit = defineEmits<{ (e: 'go', tab: 'practice' | 'quiz' | 'history'): void; (e: 'add'): void }>();
const search = ref('');
const topic = ref('');
const topics = computed(() => [...new Set(cards.value.map(c => c.topic))]);
const weak = computed(() => cards.value.filter(c => c.due && !c.streak));
const results = computed(() => props.analysis ? weak.value : cards.value.filter(c =>
  (!topic.value || c.topic === topic.value) &&
  [c.topic, c.question, c.answer].join(' ').toLowerCase().includes(search.value.trim().toLowerCase())));
const groups = computed(() => topics.value.map(name => {
  const group = cards.value.filter(c => c.topic === name);
  return { name, count: group.length, known: group.filter(c => c.streak).length };
}));
function practice(card: Card) {
  selected.value = card;
  emit('go', 'practice');
}
</script>

<template>
  <div class="max-w-6xl mx-auto p-7 space-y-5">
    <header class="flex items-center justify-between">
      <h1 class="text-2xl font-bold">{{ analysis ? '成长分析' : '面试题库' }}</h1>
      <el-button v-if="analysis" @click="emit('go','history')">面试复盘</el-button>
      <div v-else>
        <el-button @click="emit('go','quiz')">AI 专项刷题</el-button>
        <el-button type="primary" @click="emit('add')">新增题卡</el-button>
      </div>
    </header>
    <section v-if="analysis" class="app-card p-6">
      <h2 class="font-bold">各分类自评记住的题数</h2>
      <div class="grid grid-cols-2 xl:grid-cols-3 gap-x-10 gap-y-5 mt-5">
        <div v-for="g in groups" :key="g.name">
          <div class="flex justify-between text-sm mb-2 gap-2">
            <span class="truncate">{{ g.name }}</span><span>{{ g.known }} / {{ g.count }}</span>
          </div>
          <div class="bg-slate-100 rounded-full h-2"><div class="rounded-full h-full bg-indigo-500" :style="{width: g.known / g.count * 100 + '%'}" /></div>
        </div>
      </div>
    </section>
    <div v-else class="flex gap-3">
      <el-input v-model="search" size="large" clearable placeholder="搜索题目、分类或答案" />
      <el-select v-model="topic" clearable size="large" placeholder="全部分类" style="width:220px">
        <el-option v-for="name in topics" :key="name" :value="name" />
      </el-select>
    </div>
    <div class="app-card px-6">
      <h2 class="py-5 font-semibold">{{ analysis ? '还没记住' : '题目' }} · {{ results.length }}</h2>
      <div v-for="c in results" :key="c.question" class="flex items-center gap-6 border-t py-4 border-slate-100">
        <details class="flex-1 min-w-0 break-words">
          <summary class="cursor-pointer hover:text-indigo-700">{{ c.question }}</summary>
          <p class="mt-3 whitespace-pre-wrap leading-7 text-slate-600">{{ c.answer }}</p>
        </details>
        <span class="text-sm text-slate-500 max-w-40 truncate">{{ c.topic }} · {{ !c.due ? '新题' : c.due <= now ? '待复习' : '已安排' }}</span>
        <el-button plain type="primary" @click="practice(c)">{{ analysis ? '重新练习' : '练这题' }}</el-button>
      </div>
      <p v-if="!results.length" class="py-8 text-center text-slate-500">{{ analysis ? '标记为「没记住」的题会出现在这里。' : '没有找到题目，试试其他关键词或分类。' }}</p>
    </div>
  </div>
</template>
