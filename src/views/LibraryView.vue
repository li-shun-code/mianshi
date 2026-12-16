<script setup lang="ts">
import { computed, ref } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { ArrowDown, ArrowRight, Delete, Plus, Reading, Search } from '@element-plus/icons-vue';
import { cards, key, now, selected, type Card } from '../utils/training';
import { useStealthStore } from '../utils/stealthStore';
import MarkdownWithMermaid from '../components/MarkdownWithMermaid.vue';

const { t } = useStealthStore();

const props = defineProps<{ analysis?: boolean }>();
const emit = defineEmits<{ (e: 'go', tab: 'practice' | 'quiz' | 'history'): void; (e: 'add'): void }>();

const search = ref('');
const topic = ref('');
const statusFilter = ref<'all' | 'due' | 'weak'>(props.analysis ? 'weak' : 'all');
const showMastery = ref(true);
const expandedQuestions = ref<Record<string, boolean>>({});

const topics = computed(() => [...new Set(cards.value.map((c) => c.topic))]);
const weakCount = computed(() => cards.value.filter((c) => c.due && !c.streak).length);
const dueCount = computed(() => cards.value.filter((c) => c.due && c.due <= now.value).length);

const results = computed(() => {
  const kw = search.value.trim().toLowerCase();
  return cards.value.filter((c) => {
    if (statusFilter.value === 'weak' && !(c.due && !c.streak)) return false;
    if (statusFilter.value === 'due' && !(c.due && c.due <= now.value)) return false;
    if (topic.value && c.topic !== topic.value) return false;
    if (!kw) return true;
    return [c.topic, c.question, c.answer].join(' ').toLowerCase().includes(kw);
  });
});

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

async function removeCard(card: Card) {
  try {
    await ElMessageBox.confirm(`确认删除题卡「${card.question.slice(0, 36)}」吗？`, '删除题卡', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    const next = cards.value.filter((c) => c !== card);
    localStorage.setItem(key, JSON.stringify(next));
    cards.value = next;
    ElMessage.success('已删除题卡');
  } catch {
    // cancelled
  }
}
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 py-5 space-y-5">
    <header class="app-card px-5 py-4 flex flex-wrap items-center justify-between gap-3">
      <div>
        <h1 class="text-xl font-bold text-slate-900">{{ t('题库与薄弱项', '知识点汇总') }}</h1>
        <p class="text-xs text-slate-500 mt-1">
          共收录 {{ cards.length }} 道题 · 待复习 {{ dueCount }} 道 · 薄弱未记住 {{ weakCount }} 道
        </p>
      </div>
      <div class="flex items-center gap-2">
        <el-button size="small" :icon="Reading" @click="emit('go', 'quiz')">{{ t('AI 专项刷题', 'AI 专项演练') }}</el-button>
        <el-button size="small" type="primary" :icon="Plus" @click="emit('add')">新增题卡</el-button>
      </div>
    </header>

    <!-- 融合原「成长分析」：可折叠各分类掌握度概览 -->
    <section v-if="groups.length" class="app-card px-5 py-4">
      <button
        type="button"
        class="w-full flex items-center justify-between text-left cursor-pointer"
        @click="showMastery = !showMastery"
      >
        <span class="text-sm font-bold text-slate-900">各分类掌握进度</span>
        <el-icon class="text-slate-400">
          <ArrowDown v-if="showMastery" />
          <ArrowRight v-else />
        </el-icon>
      </button>
      <div v-show="showMastery" class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-x-8 gap-y-4 mt-4">
        <div
          v-for="g in groups"
          :key="g.name"
          class="cursor-pointer group"
          @click="topic = topic === g.name ? '' : g.name"
        >
          <div class="flex justify-between text-xs mb-1.5 gap-2">
            <span class="truncate font-medium group-hover:text-blue-600 transition" :class="topic === g.name ? 'text-blue-700 font-semibold' : 'text-slate-700'">
              {{ g.name }}
            </span>
            <span class="font-mono text-blue-700 font-semibold">{{ g.known }} / {{ g.count }}</span>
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

    <div class="flex flex-wrap items-center gap-3">
      <div class="inline-flex items-center gap-1 p-1 rounded-xl bg-white border border-slate-200/80 text-xs">
        <button
          type="button"
          class="px-3 py-1.5 rounded-lg transition cursor-pointer"
          :class="statusFilter === 'all' ? 'bg-blue-600 text-white font-semibold' : 'text-slate-600 hover:bg-slate-50'"
          @click="statusFilter = 'all'"
        >
          全部 ({{ cards.length }})
        </button>
        <button
          type="button"
          class="px-3 py-1.5 rounded-lg transition cursor-pointer"
          :class="statusFilter === 'due' ? 'bg-blue-600 text-white font-semibold' : 'text-slate-600 hover:bg-slate-50'"
          @click="statusFilter = 'due'"
        >
          待复习 ({{ dueCount }})
        </button>
        <button
          type="button"
          class="px-3 py-1.5 rounded-lg transition cursor-pointer"
          :class="statusFilter === 'weak' ? 'bg-blue-600 text-white font-semibold' : 'text-slate-600 hover:bg-slate-50'"
          @click="statusFilter = 'weak'"
        >
          薄弱未记住 ({{ weakCount }})
        </button>
      </div>

      <el-input
        v-model="search"
        clearable
        :prefix-icon="Search"
        placeholder="搜索题目、分类或答案"
        class="flex-1 min-w-[220px]"
      />
      <el-select v-model="topic" clearable placeholder="全部分类" style="width: 190px">
        <el-option v-for="name in topics" :key="name" :value="name" />
      </el-select>
    </div>

    <div class="app-card px-6 pb-2">
      <div class="py-3.5 flex items-center justify-between border-b border-slate-100">
        <h2 class="text-sm font-semibold text-slate-900">题目列表 · {{ results.length }}</h2>
      </div>

      <div
        v-for="c in results"
        :key="c.question"
        class="border-b last:border-b-0 border-slate-100 py-3.5 flex items-start gap-4"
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
            class="mt-3 ml-6 p-4 rounded-xl bg-blue-50/45 border border-blue-100"
          >
            <MarkdownWithMermaid :content="c.answer" compact />
          </div>
        </div>

        <div class="flex items-center gap-2 shrink-0">
          <el-tag size="small" effect="light" type="info" class="max-w-36 truncate">
            {{ c.topic }} · {{ !c.due ? '新题' : c.due <= now ? '待复习' : '已安排' }}
          </el-tag>
          <el-button size="small" plain type="primary" @click="practice(c)">
            练这题
          </el-button>
          <el-button size="small" text type="danger" :icon="Delete" @click="removeCard(c)" />
        </div>
      </div>

      <p v-if="!results.length" class="py-10 text-center text-xs text-slate-500">
        {{ statusFilter === 'weak' ? '目前没有标记为「没记住」的薄弱题，继续保持！' : '没有找到匹配题目，试试其他关键词或分类。' }}
      </p>
    </div>
  </div>
</template>
