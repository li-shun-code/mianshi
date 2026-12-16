<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { Delete, MagicStick } from '@element-plus/icons-vue';
import { cards, current, key, now, pending, selected, type Card } from '../utils/training';
import { tauriApi, type QuizEvaluationResult } from '../api/tauri';
import { useStealthStore } from '../utils/stealthStore';
import MarkdownWithMermaid from '../components/MarkdownWithMermaid.vue';

const { isStudyMode, t } = useStealthStore();

const emit = defineEmits<{
  (e: 'update:focused', value: boolean): void;
  (e: 'practice', question: string): void;
}>();

const revealed = ref(false);
const drafts = ref(new Map<string, string>());
const search = ref('');
const evaluating = ref(false);
const aiEval = ref<QuizEvaluationResult | null>(null);

const visible = computed(() => {
  const kw = search.value.trim().toLowerCase();
  return [...pending.value, ...cards.value.filter((c) => c.due > now.value)].filter((c) =>
    !kw || (c.topic + ' ' + c.question).toLowerCase().includes(kw),
  );
});

watch(current, () => {
  revealed.value = false;
  aiEval.value = null;
});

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
watch(
  () => props.incoming,
  (card) => {
    if (card) edit(card.question, card.answer);
  },
  { immediate: true },
);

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
  if (cards.value.some((c) => c !== original.value && c.question === q)) {
    ElMessage.warning('这道题已存在，可在右侧搜索后编辑');
    return;
  }
  const card = {
    ...original.value,
    question: q,
    answer: answer.value.trim(),
    topic: topic.value.trim() || '我的题目',
    due: 0,
    streak: 0,
  };
  if (persist([card, ...cards.value.filter((c) => c !== original.value)])) {
    selected.value = cards.value[0];
    search.value = '';
    editing.value = false;
  }
}

async function removeCard(card: Card) {
  try {
    await ElMessageBox.confirm(`确认删除题卡「${card.question.slice(0, 36)}」吗？`, '删除题卡', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    if (persist(cards.value.filter((c) => c !== card))) {
      drafts.value.delete(card.question);
      aiEval.value = null;
      ElMessage.success('已删除题卡');
    }
  } catch {
    // cancelled
  }
}

function grade(card: Card, remembered: boolean) {
  const streak = remembered ? Math.min(4, card.streak + 1) : 0;
  const due = remembered ? Date.now() + [0, 1, 3, 7, 14][streak] * 86400000 : Date.now();
  now.value = Date.now();
  if (persist([...cards.value.filter((c) => c !== card), { ...card, streak, due, reviewed: now.value }])) {
    drafts.value.delete(card.question);
    aiEval.value = null;
    if (!remembered) selected.value = pending.value.find((c) => c.question !== card.question);
    ElMessage.success(remembered ? '下次复习：' + new Date(due).toLocaleDateString() : '已加入本轮重练');
  }
}

async function evaluateCurrentAnswer() {
  if (!current.value) return;
  const userAns = (drafts.value.get(current.value.question) || '').trim();
  if (!userAns) {
    ElMessage.warning('请先在输入框写下你的口述回答要点，再点击 AI 点评');
    return;
  }
  evaluating.value = true;
  try {
    const res = await tauriApi.evaluateQuizAnswer({
      question: current.value.question,
      keyPoints: [current.value.answer.slice(0, 600)],
      userAnswer: userAns,
      resumeText: '',
    });
    aiEval.value = res;
    revealed.value = true;
  } catch (e: unknown) {
    ElMessage.error(`AI 点评失败：${String(e)}`);
  } finally {
    evaluating.value = false;
  }
}
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 py-5">
    <header class="flex items-center justify-between mb-4">
      <div>
        <h1 class="text-xl font-bold text-slate-900">{{ t('记忆背题', '知识闪卡') }}</h1>
        <p class="text-xs text-slate-500 mt-1">待练 {{ pending.length }} 题 · 已安排复习 {{ cards.length - pending.length }} 题</p>
      </div>
      <div class="flex items-center gap-2">
        <el-button size="small" @click="emit('update:focused', !focused)">{{ focused ? '退出专注' : '专注模式' }}</el-button>
        <el-button v-if="!focused" size="small" type="primary" @click="edit()">新增题卡</el-button>
      </div>
    </header>

    <div class="grid gap-5 items-start" :class="focused ? 'max-w-3xl mx-auto mt-8' : 'grid-cols-[minmax(0,1fr)_270px]'">
      <section class="app-card overflow-hidden">
        <template v-if="current">
          <div class="p-6 space-y-4 break-words">
            <div class="flex items-center justify-between text-xs">
              <span class="px-2.5 py-0.5 rounded-md bg-blue-50 text-blue-700 font-semibold">{{ current.topic }}</span>
              <div class="flex items-center gap-2">
                <el-button size="small" text type="primary" @click="edit(current.question, current.answer, current)">
                  编辑题卡
                </el-button>
                <el-button size="small" text type="danger" :icon="Delete" @click="removeCard(current)">
                  删除题卡
                </el-button>
              </div>
            </div>

            <h2 class="text-xl font-bold leading-relaxed text-slate-900">{{ current.question }}</h2>

            <el-input
              :model-value="drafts.get(current.question) || ''"
              @update:model-value="drafts.set(current.question, $event)"
              type="textarea"
              :rows="focused ? 7 : 4"
              placeholder="先开口回答或在这里默写要点，写完可点击下方「AI 点评回答」获取精准评分与漏点提示..."
            />

            <!-- AI 点评结果卡片 -->
            <div v-if="aiEval" class="rounded-xl border border-blue-200 bg-blue-50/40 p-4 space-y-3">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2">
                  <span
                    class="px-2.5 py-1 rounded-lg font-mono font-bold text-sm"
                    :class="aiEval.score >= 75 ? 'bg-emerald-50 text-emerald-700 border border-emerald-200' : 'bg-amber-50 text-amber-700 border border-amber-200'"
                  >
                    AI 评分 {{ aiEval.score }} 分
                  </span>
                  <span class="text-xs font-semibold text-slate-800">{{ aiEval.verdict }}</span>
                </div>
              </div>
              <div class="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
                <div v-if="aiEval.strengths.length" class="rounded-lg bg-white border border-emerald-100 p-3 space-y-1">
                  <div class="font-semibold text-emerald-700">回答亮点</div>
                  <ul class="list-disc pl-4 space-y-0.5 text-slate-700">
                    <li v-for="(s, idx) in aiEval.strengths" :key="idx">{{ s }}</li>
                  </ul>
                </div>
                <div v-if="aiEval.gaps.length" class="rounded-lg bg-white border border-amber-100 p-3 space-y-1">
                  <div class="font-semibold text-amber-700">遗漏与补强点</div>
                  <ul class="list-disc pl-4 space-y-0.5 text-slate-700">
                    <li v-for="(g, idx) in aiEval.gaps" :key="idx">{{ g }}</li>
                  </ul>
                </div>
              </div>
            </div>

            <!-- 参考答案 Markdown + Mermaid 渲染 -->
            <div v-if="revealed" class="bg-slate-50/90 border border-slate-200/80 rounded-xl p-4">
              <div class="text-xs font-semibold text-blue-700 mb-2">参考回答要点</div>
              <MarkdownWithMermaid :content="current.answer" compact />
            </div>
            <p v-else class="text-xs text-slate-500">能脱稿讲清楚，再标记「记住了」；也可以先让 AI 点评你的作答。</p>
          </div>

          <footer class="border-t border-slate-100 px-6 py-4 flex flex-wrap gap-2 items-center justify-between">
            <button
              v-if="!isStudyMode"
              type="button"
              class="text-xs text-blue-700 hover:underline font-medium cursor-pointer"
              @click="emit('practice', current.question)"
            >
              用这题模拟面试 →
            </button>
            <span v-else class="text-xs text-slate-400">间隔重复巩固 · 专注消化知识点</span>
            <div class="flex items-center gap-2 flex-wrap">
              <el-button
                size="small"
                plain
                type="primary"
                :icon="MagicStick"
                :loading="evaluating"
                @click="evaluateCurrentAnswer"
              >
                {{ evaluating ? 'AI 点评中...' : 'AI 点评回答' }}
              </el-button>
              <el-button v-if="!revealed" size="small" type="primary" @click="revealed = true">查看要点</el-button>
              <template v-else>
                <el-button size="small" @click="grade(current, false)">没记住</el-button>
                <el-button size="small" type="primary" @click="grade(current, true)">记住了</el-button>
              </template>
            </div>
          </footer>
        </template>

        <div v-else class="p-8 text-center space-y-2">
          <h2 class="text-lg font-bold text-slate-900">本轮复习已完成</h2>
          <p class="text-xs text-slate-500">
            下次复习在 {{ cards.length ? new Date(Math.min(...cards.map((c) => c.due))).toLocaleString() : '暂无题目' }}，也可以切换「题库与薄弱项」提前练习。
          </p>
        </div>
      </section>

      <aside v-if="!focused" class="app-card p-3">
        <el-input v-model="search" size="small" clearable placeholder="搜索题目或分类" />
        <div class="overflow-auto mt-2 max-h-[calc(100vh-240px)] space-y-1">
          <button
            v-for="c in visible"
            :key="c.question"
            type="button"
            class="w-full text-left p-2.5 rounded-xl hover:bg-blue-50/70 transition cursor-pointer"
            :class="current === c ? 'bg-blue-50 text-blue-800 border border-blue-200/80' : 'border border-transparent'"
            @click="selected = c"
          >
            <span class="text-[11px] text-slate-500 block">
              {{ c.topic }} · {{ !c.due ? '新题' : c.due <= now ? '待复习' : new Date(c.due).toLocaleDateString() }}
            </span>
            <span class="block text-xs mt-1 line-clamp-2 break-words font-medium">{{ c.question }}</span>
          </button>
          <p v-if="!visible.length" class="p-4 text-xs text-slate-400 text-center">没有匹配的题目</p>
        </div>
      </aside>
    </div>

    <el-dialog v-model="editing" :title="original ? '编辑题卡' : '新增题卡'" width="520px">
      <p v-if="!original && question && props.incoming?.question === question" class="mb-3 text-xs text-slate-600">
        请核对题目并补充要点，保存后可离线按间隔重复复习。
      </p>
      <el-input v-model="topic" class="mb-3" placeholder="分类（可选，例如：MySQL / Redis / 项目深挖）" maxlength="24" />
      <el-input v-model="question" type="textarea" placeholder="面试官会怎么问？" />
      <el-input v-model="answer" class="mt-3" type="textarea" :rows="6" placeholder="写下回答要点（支持 Markdown）" />
      <template #footer>
        <el-button @click="editing = false">取消</el-button>
        <el-button type="primary" :disabled="!question.trim() || !answer.trim()" @click="save">保存题卡</el-button>
      </template>
    </el-dialog>
  </div>
</template>
