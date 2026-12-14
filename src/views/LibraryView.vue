<script setup lang="ts">
import { computed, ref } from 'vue';
import { ArrowRight, Plus, Reading, Search } from '@element-plus/icons-vue';
import { cards, now, selected, type Card } from '../utils/training';

const props = defineProps<{ analysis: boolean }>();
const emit = defineEmits<{ (e: 'go', tab: 'practice' | 'quiz' | 'history'): void; (e: 'add'): void }>();
const search = ref('');
const topic = ref('');
const expandedQuestions = ref<Record<string, boolean>>({});

const topics = computed(() => [...new Set(cards.value.map((c) => c.topic))]);
const weak = computed(() => cards.value.filter((c) => c.due && !c.streak));
const results = computed(() =>
  props.analysis
    ? weak.value
    : cards.value.filter(
        (c) =>
          (!topic.value || c.topic === topic.value) &&
          [c.topic, c.question, c.answer].join(' ').toLowerCase().includes(search.value.trim().toLowerCase()),
      ),
);
const groups = computed(() =>
  topics.value.map((name) => {
    const group = cards.value.filter((c) => c.topic === name);
    return { name, count: group.length, known: group.filter((c) => c.streak).length };
  }),
);

function toggleExpand(question: string) {
  expandedQuestions.value[question] = !expandedQuestions.value[question];
}

function practice(card: Card) {
  selected.value = card;
  emit('go', 'practice');
}
</script>

<template>
  <div class="max-w-6xl mx-auto p-7 space-y-5">
    <header class="app-card px-5 py-4 flex flex-wrap items-center justify-between gap-3">
      <div>
        <h1 class="text-2xl font-bold text-slate-900">{{ analysis ? '成长分析' : '面试题库' }}</h1>
        <p class="text-xs text-slate-500 mt-1">
          {{ analysis ? '追踪各知识模块掌握度，集中攻克薄弱题卡' : `共收录 ${cards.length} 道高频面试题，支持按分类检索与专项刷题` }}
        </p>
      </div>
      <el-button v-if="analysis" @click="emit('go', 'history')">面试复盘</el-button>
      <div v-else class="flex items-center gap-2">
        <el-button :icon="Reading" @click="emit('go', 'quiz')">AI 专项刷题</el-button>
        <el-button type="primary" :icon="Plus" @click="emit('add')">新增题卡</el-button>
      </div>
    </header>

    <section v-if="analysis" class="app-card p-6">
      <h2 class="font-bold text-slate-900">各分类自评记住的题数</h2>
      <div class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-x-10 gap-y-5 mt-5">
        <div v-for="g in groups" :key="g.name">
          <div class="flex justify-between text-sm mb-2 gap-2">
            <span class="truncate font-medium text-slate-700">{{ g.name }}</span>
            <span class="font-mono text-xs text-blue-700 font-semibold">{{ g.known }} / {{ g.count }}</span>
          </div>
          <div class="bg-slate-100 rounded-full h-2 overflow-hidden">
            <div
              class="rounded-full h-full bg-gradient-to-r from-blue-600 to-sky-500 transition-all duration-300"
              :style="{ width: (g.count ? (g.known / g.count) * 100 : 0) + '%' }"
            />
          </div>
        </div>
      </div>
    </section>

    <div v-else class="flex flex-wrap gap-3">
      <el-input
        v-model="search"
        size="large"
        clearable
        :prefix-icon="Search"
        placeholder="搜索题目、分类或答案"
        class="flex-1 min-w-[240px]"
      />
      <el-select v-model="topic" clearable size="large" placeholder="全部分类" style="width: 220px">
        <el-option v-for="name in topics" :key="name" :value="name" />
      </el-select>
    </div>

    <div class="app-card px-6 pb-2">
      <div class="py-4 flex items-center justify-between border-b border-slate-100">
        <h2 class="font-semibold text-slate-900">{{ analysis ? '还没记住' : '题目列表' }} · {{ results.length }}</h2>
      </div>

      <div
        v-for="c in results"
        :key="c.question"
        class="border-b last:border-b-0 border-slate-100 py-4 flex items-start gap-4"
      >
        <div class="flex-1 min-w-0">
          <button
            type="button"
            class="w-full text-left flex items-start gap-2.5 group cursor-pointer"
            @click="toggleExpand(c.question)"
          >
            <el-icon
              class="mt-1 text-slate-400 group-hover:text-blue-600 transition-transform duration-200 shrink-0"
              :class="expandedQuestions[c.question] ? 'rotate-90 text-blue-600' : ''"
            >
              <ArrowRight />
            </el-icon>
            <span class="text-sm font-medium text-slate-800 group-hover:text-blue-700 transition break-words leading-6">
              {{ c.question }}
            </span>
          </button>

          <div
            v-if="expandedQuestions[c.question]"
            class="mt-3 ml-6 p-4 rounded-xl bg-blue-50/55 border border-blue-100 text-sm whitespace-pre-wrap leading-7 text-slate-700"
          >
            {{ c.answer }}
          </div>
        </div>

        <div class="flex items-center gap-3 shrink-0">
          <el-tag size="small" effect="light" type="info" class="max-w-40 truncate">
            {{ c.topic }} · {{ !c.due ? '新题' : c.due <= now ? '待复习' : '已安排' }}
          </el-tag>
          <el-button size="small" plain type="primary" @click="practice(c)">
            {{ analysis ? '重新练习' : '练这题' }}
          </el-button>
        </div>
      </div>

      <p v-if="!results.length" class="py-10 text-center text-sm text-slate-500">
        {{ analysis ? '标记为「没记住」的题会出现在这里。' : '没有找到题目，试试其他关键词或分类。' }}
      </p>
    </div>
  </div>
</template>
