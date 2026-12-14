<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { cards, current, key, now, pending, selected, type Card } from '../utils/training';
import { ElMessage } from 'element-plus';

const emit = defineEmits<{
  (e: 'update:focused', value: boolean): void;
  (e: 'practice', question: string): void;
}>();
const revealed = ref(false);
const drafts = ref(new Map<string, string>());
const search = ref('');
const visible = computed(() => [...pending.value, ...cards.value.filter(c => c.due > now.value)]
  .filter(c => (c.topic + c.question).includes(search.value.trim())));
watch(current, () => { revealed.value = false; });
const editing = ref(false);
const question = ref('');
const answer = ref('');
const topic = ref('');
const original = ref<Card>();

function edit(q = '', a = '', card?: Card) {
  original.value = card;
  topic.value = card?.topic || '';
  question.value = q;
  answer.value = a;
  editing.value = true;
}
const props = defineProps<{ focused: boolean; incoming?: { question: string; answer: string } }>();
watch(() => props.incoming, card => {
  if (card) edit(card.question, card.answer);
}, { immediate: true });

function persist(next: Card[]) {
  try {
    localStorage.setItem(key, JSON.stringify(next));
    cards.value = next;
    selected.value = undefined;
    return true;
  } catch {
    ElMessage.error('本地存储失败，请检查可用空间');
    return false;
  }
}
function save() {
  const q = question.value.trim();
  if (cards.value.some(c => c !== original.value && c.question === q)) {
    ElMessage.warning('这道题已存在，可在右侧搜索后编辑');
    return;
  }
  const card = { ...original.value, question: q, answer: answer.value.trim(), topic: topic.value.trim() || '我的题目', due: 0, streak: 0 };
  if (persist([card, ...cards.value.filter(c => c !== original.value)])) {
    selected.value = cards.value[0];
    search.value = '';
    editing.value = false;
  }
}
function grade(card: Card, remembered: boolean) {
  const streak = remembered ? Math.min(4, card.streak + 1) : 0;
  const due = remembered ? Date.now() + [0,1,3,7,14][streak] * 86400000 : Date.now();
  now.value = Date.now();
  if (persist([...cards.value.filter(c => c !== card), { ...card, streak, due, reviewed: now.value }])) {
    drafts.value.delete(card.question);
    if (!remembered) selected.value = pending.value.find(c => c.question !== card.question);
    ElMessage.success(remembered ? '下次复习：' + new Date(due).toLocaleDateString() : '已加入本轮重练');
  }
}
</script>

<template>
  <div class="max-w-6xl mx-auto p-6">
    <header class="flex items-center justify-between mb-5">
      <div>
        <h1 class="text-2xl font-bold">背题训练</h1>
        <p class="text-sm text-slate-500 mt-2">待练 {{ pending.length }} 题 · 已安排复习 {{ cards.length - pending.length }} 题</p>
      </div>
      <div>
        <el-button @click="emit('update:focused', !focused)">{{ focused ? '退出专注' : '专注模式' }}</el-button>
        <el-button v-if="!focused" type="primary" @click="edit()">新增题卡</el-button>
      </div>
    </header>
    <div class="grid gap-5 items-start" :class="focused ? 'max-w-3xl mx-auto mt-12' : 'grid-cols-[minmax(0,1fr)_260px]'">
      <section class="app-card overflow-hidden">
        <template v-if="current">
          <div class="p-7 space-y-5 break-words">
            <div class="flex justify-between text-sm text-blue-700">
              <strong>{{ current.topic }}</strong>
              <button @click="edit(current.question, current.answer, current)">编辑题卡</button>
            </div>
            <h2 class="text-2xl font-bold leading-relaxed">{{ current.question }}</h2>
            <el-input :model-value="drafts.get(current.question) || ''" @update:model-value="drafts.set(current.question, $event)"
              type="textarea" :rows="focused ? 7 : 4" placeholder="先开口回答，或在这里默写。切题保留草稿，评分后清空。" />
            <div v-if="revealed" class="bg-blue-50 rounded-xl p-4 leading-7 whitespace-pre-wrap">{{ current.answer }}</div>
            <p v-else class="text-sm text-slate-500">能脱稿讲清楚，再标记「记住了」。</p>
          </div>
          <footer class="border-t border-slate-100 p-5 flex flex-wrap gap-y-2 items-center">
            <button class="text-sm text-blue-700 mr-auto" @click="emit('practice', current.question)">用这题模拟面试</button>
            <el-button v-if="!revealed" type="primary" @click="revealed = true">查看要点</el-button>
            <template v-else>
              <el-button @click="grade(current, false)">没记住</el-button>
              <el-button type="primary" @click="grade(current, true)">记住了</el-button>
            </template>
          </footer>
        </template>
        <div v-else class="p-8">
          <h2 class="text-xl font-bold">本轮已完成</h2>
          <p class="mt-3">下次复习在 {{ new Date(Math.min(...cards.map(c => c.due))).toLocaleString() }}，也可以从题库提前练习。</p>
        </div>
      </section>
      <aside v-if="!focused" class="app-card p-3">
        <el-input v-model="search" clearable placeholder="搜索题目或分类" />
        <div class="overflow-auto mt-2 max-h-[calc(100vh-205px)]">
          <button v-for="c in visible" :key="c.question" class="w-full text-left p-3 rounded-lg hover:bg-blue-50"
            :class="current === c && 'bg-blue-50 text-blue-800'" @click="selected = c">
            <span class="text-xs text-slate-500">{{ c.topic }} · {{ !c.due ? '新题' : c.due <= now ? '待复习' : new Date(c.due).toLocaleDateString() }}</span>
            <span class="block text-sm mt-1 line-clamp-2 break-words">{{ c.question }}</span>
          </button>
          <p v-if="!visible.length" class="p-4 text-sm">没有匹配的题目</p>
        </div>
      </aside>
    </div>
    <el-dialog v-model="editing" :title="original ? '编辑题卡' : '新增题卡'" width="500px">
      <p v-if="!original && question && props.incoming?.question === question" class="mb-3">请核对题目并修正答案。原回答仅供参考，保存后可离线复习。</p>
      <el-input v-model="topic" class="mb-3" placeholder="分类（可选）" maxlength="24" />
      <el-input v-model="question" type="textarea" placeholder="面试官会怎么问？" />
      <el-input v-model="answer" class="mt-4" type="textarea" :rows="6" placeholder="写下回答要点" />
      <template #footer>
        <el-button type="primary" :disabled="!question.trim() || !answer.trim()" @click="save">保存题卡</el-button>
      </template>
    </el-dialog>
  </div>
</template>
