<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { marked } from 'marked';
import { tauriApi, type InterviewSessionDetail, type MessageView } from '../api/tauri';
import type { UnlistenFn } from '@tauri-apps/api/event';

const props = defineProps<{ sessionId: number }>();
const emit = defineEmits<{ (e: 'finished'): void }>();

const session = ref<InterviewSessionDetail | null>(null);
const messages = ref<MessageView[]>([]);
const draft = ref('');
const sending = ref(false);
const finishing = ref(false);
const voiceEnabled = ref(true);
const chatScrollRef = ref<HTMLElement | null>(null);
let unlisten: UnlistenFn | null = null;

const stageOrder = [
  { code: 'OPENING', label: '开场破冰' },
  { code: 'PROJECT_DEEP_DIVE', label: '项目深挖' },
  { code: 'TECH_FOUNDATION', label: '基础原理' },
  { code: 'SCENARIO_DESIGN', label: '场景设计' },
  { code: 'CANDIDATE_QA', label: '候选人反问' },
  { code: 'FINISHED', label: '复盘报告' },
];

function stageIndex(code: string): number {
  return stageOrder.findIndex((s) => s.code === code);
}

function speakText(text: string) {
  if (!voiceEnabled.value || typeof window === 'undefined' || !('speechSynthesis' in window)) return;
  window.speechSynthesis.cancel();
  const utter = new SpeechSynthesisUtterance(text.replace(/[#*`]/g, ''));
  utter.lang = 'zh-CN';
  utter.rate = 1.05;
  window.speechSynthesis.speak(utter);
}

function scrollToBottom() {
  nextTick(() => {
    if (chatScrollRef.value) {
      chatScrollRef.value.scrollTop = chatScrollRef.value.scrollHeight;
    }
  });
}

function renderMd(md: string): string {
  if (!md) return '<span class="text-slate-400 text-xs">AI 面试官思考中...</span>';
  return marked.parse(md) as string;
}

async function loadSession() {
  try {
    const detail = await tauriApi.getInterviewSession(props.sessionId);
    session.value = detail;
    messages.value = detail.messages;
    scrollToBottom();
    if (messages.value.length === 1 && messages.value[0].role === 'ASSISTANT') {
      speakText(messages.value[0].content);
    }
  } catch (e: unknown) {
    ElMessage.error(String(e));
  }
}

async function send() {
  const text = draft.value.trim();
  if (!text || sending.value || !session.value || session.value.status === 'FINISHED') return;
  draft.value = '';
  sending.value = true;

  messages.value.push({
    id: Date.now(),
    role: 'USER',
    stage: session.value.currentStage,
    content: text,
    citations: [],
    createdAt: '',
  });
  const assistantMsg: MessageView = {
    id: Date.now() + 1,
    role: 'ASSISTANT',
    stage: session.value.currentStage,
    content: '',
    citations: [],
    createdAt: '',
  };
  messages.value.push(assistantMsg);
  scrollToBottom();

  try {
    const res = await tauriApi.sendInterviewMessage(props.sessionId, text);
    assistantMsg.content = res.reply;
    assistantMsg.citations = res.citations;
    session.value.currentStage = res.stage;
    session.value.roundCount = res.roundCount;
    speakText(res.reply);
    scrollToBottom();
  } catch (e: unknown) {
    assistantMsg.content = `[调用失败] ${String(e)}`;
    ElMessage.error(String(e));
  } finally {
    sending.value = false;
  }
}

async function finishInterview() {
  try {
    await ElMessageBox.confirm('确认结束本场模拟面试并立即生成结构化复盘报告吗？', '结束面试确认', {
      type: 'info',
      confirmButtonText: '结束并生成报告',
      cancelButtonText: '继续面试',
    });
  } catch {
    return;
  }

  finishing.value = true;
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
  try {
    await tauriApi.finishInterview(props.sessionId);
    ElMessage.success('复盘报告已生成');
    emit('finished');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    finishing.value = false;
  }
}

onMounted(async () => {
  await loadSession();
  unlisten = await tauriApi.onInterviewStream((payload) => {
    if (payload.sessionId !== props.sessionId) return;
    const last = messages.value[messages.value.length - 1];
    if (last && last.role === 'ASSISTANT') {
      last.content += payload.delta;
      scrollToBottom();
    }
  });
});

onUnmounted(() => {
  if (unlisten) unlisten();
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
});
</script>

<template>
  <div v-if="session" class="h-full flex flex-col overflow-hidden">
    <!-- 顶部面试状态条 -->
    <div class="bg-white border-b border-blue-100 px-5 py-3 flex flex-wrap items-center justify-between gap-3 shrink-0">
      <div class="flex items-center gap-3">
        <div class="w-10 h-10 rounded-xl bg-blue-50 border border-blue-100 flex items-center justify-center text-xl">
          {{ session.interviewer.avatarEmoji }}
        </div>
        <div>
          <div class="flex items-center gap-2 font-bold text-sm text-slate-900">
            <span>{{ session.interviewer.name }}</span>
            <el-tag size="small" effect="plain">{{ session.interviewer.roleTitle }}</el-tag>
          </div>
          <div class="text-xs text-slate-500 mt-0.5">
            轮次 <strong>{{ session.roundCount }}</strong> / {{ session.interviewer.maxRounds }} · 📚 绑定资料 {{ session.interviewer.resolvedDocCount }} 篇
          </div>
        </div>
      </div>

      <!-- 6 阶段胶囊 -->
      <div class="hidden xl:flex items-center gap-1 bg-blue-50/70 p-1 rounded-full text-[11px]">
        <span
          v-for="(st, idx) in stageOrder"
          :key="st.code"
          class="px-2.5 py-1 rounded-full font-semibold transition"
          :class="
            session.currentStage === st.code
              ? 'bg-blue-600 text-white shadow-xs'
              : stageIndex(session.currentStage) > idx
                ? 'bg-emerald-50 text-emerald-700'
                : 'text-slate-400'
          "
        >
          {{ (stageIndex(session.currentStage) > idx ? '✓ ' : '') + st.label }}
        </span>
      </div>

      <div class="flex items-center gap-2">
        <el-button size="small" :type="voiceEnabled ? 'primary' : 'default'" plain @click="voiceEnabled = !voiceEnabled">
          {{ voiceEnabled ? '🔊 朗读：开' : '🔇 朗读：关' }}
        </el-button>
        <el-button size="small" type="danger" :loading="finishing" @click="finishInterview">
          结束并生成报告
        </el-button>
      </div>
    </div>

    <!-- 对话消息流 -->
    <div ref="chatScrollRef" class="flex-1 overflow-y-auto px-6 py-5 space-y-4">
      <div
        v-for="msg in messages"
        :key="msg.id"
        class="flex items-start gap-3"
        :class="msg.role === 'USER' ? 'flex-row-reverse' : 'flex-row'"
      >
        <div
          class="w-9 h-9 rounded-xl shrink-0 flex items-center justify-center text-sm shadow-xs"
          :class="msg.role === 'USER' ? 'bg-blue-600 text-white font-bold' : 'bg-white border border-blue-100 text-lg'"
        >
          {{ msg.role === 'USER' ? session.candidateName.slice(0, 1) : session.interviewer.avatarEmoji }}
        </div>

        <div
          class="max-w-3xl rounded-2xl px-4 py-3 shadow-xs text-sm"
          :class="
            msg.role === 'USER'
              ? 'bg-gradient-to-br from-blue-600 to-sky-500 text-white rounded-tr-sm'
              : 'bg-white border border-blue-100 text-slate-800 rounded-tl-sm'
          "
        >
          <div class="flex items-center justify-between gap-4 mb-1 text-[11px]" :class="msg.role === 'USER' ? 'text-blue-100' : 'text-slate-400'">
            <span>{{ msg.role === 'USER' ? session.candidateName : session.interviewer.name }}</span>
            <button
              v-if="msg.role === 'ASSISTANT' && msg.content"
              type="button"
              class="hover:text-blue-600 cursor-pointer"
              @click="speakText(msg.content)"
            >
              🔊 重播
            </button>
          </div>
          <div v-if="msg.role === 'USER'" class="whitespace-pre-wrap leading-relaxed">{{ msg.content }}</div>
          <div v-else class="md-body leading-relaxed" v-html="renderMd(msg.content)" />

          <!-- RAG 资料依据折叠卡 -->
          <details v-if="msg.citations && msg.citations.length > 0" class="mt-2.5 pt-2 border-t border-slate-100 text-xs">
            <summary class="cursor-pointer text-emerald-700 font-semibold">
              📚 本轮检索命中 {{ msg.citations.length }} 条本地资料依据
            </summary>
            <div class="mt-2 space-y-1.5">
              <div v-for="c in msg.citations" :key="c.chunkId" class="rounded-xl bg-blue-50/50 border border-blue-100 p-2.5">
                <div class="font-mono text-[11px] font-semibold text-blue-700">{{ c.headingPath }}</div>
                <div class="text-slate-600 mt-1 whitespace-pre-wrap line-clamp-4">{{ c.content }}</div>
              </div>
            </div>
          </details>
        </div>
      </div>
    </div>

    <!-- 底部输入栏 -->
    <div class="p-4 bg-white border-t border-blue-100 shrink-0">
      <div class="max-w-4xl mx-auto flex gap-3 items-end">
        <el-input
          v-model="draft"
          type="textarea"
          :rows="3"
          :disabled="sending || session.status === 'FINISHED'"
          placeholder="输入你的回答（Ctrl/Cmd + Enter 发送）..."
          @keydown.ctrl.enter.prevent="send"
          @keydown.meta.enter.prevent="send"
        />
        <el-button type="primary" size="large" :loading="sending" :disabled="!draft.trim()" @click="send">
          发送 ↵
        </el-button>
      </div>
    </div>
  </div>
</template>
