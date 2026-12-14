<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import {
  FolderOpened,
  Headset,
  Mute,
  Promotion,
  VideoPlay,
} from '@element-plus/icons-vue';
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

function stageLabel(code: string): string {
  return stageOrder.find((s) => s.code === code)?.label || code;
}

function speakText(text: string) {
  if (!voiceEnabled.value || !text || typeof window === 'undefined' || !('speechSynthesis' in window)) return;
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
  if (!md || !md.trim()) {
    return '<span class="text-slate-400 text-xs">AI 面试官思考中...</span>';
  }
  return marked.parse(md, { async: false }) as string;
}

async function loadSession() {
  try {
    const detail = await tauriApi.getInterviewSession(props.sessionId);
    session.value = detail;
    messages.value = [...detail.messages];
    scrollToBottom();
    if (messages.value.length === 1 && messages.value[0].role === 'ASSISTANT' && messages.value[0].content) {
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
  const assistantId = Date.now() + 1;
  const assistantIndex =
    messages.value.push({
      id: assistantId,
      role: 'ASSISTANT',
      stage: session.value.currentStage,
      content: '',
      citations: [],
      createdAt: '',
    }) - 1;
  scrollToBottom();

  try {
    const res = await tauriApi.sendInterviewMessage(props.sessionId, text);
    const current = messages.value[assistantIndex];
    const finalContent = (res.reply || current?.content || '').trim() || '（未收到文本回复，请检查 AI 引擎配置后重试）';
    // 通过响应式数组索引替换对象，确保 Vue 3 必然触发视图更新
    messages.value[assistantIndex] = {
      id: assistantId,
      role: 'ASSISTANT',
      stage: res.stage,
      content: finalContent,
      citations: res.citations || [],
      createdAt: '',
    };
    session.value.currentStage = res.stage;
    session.value.roundCount = res.roundCount;
    speakText(finalContent);
    scrollToBottom();
  } catch (e: unknown) {
    messages.value[assistantIndex] = {
      id: assistantId,
      role: 'ASSISTANT',
      stage: session.value.currentStage,
      content: `[调用失败] ${String(e)}`,
      citations: [],
      createdAt: '',
    };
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

watch(
  () => props.sessionId,
  () => {
    void loadSession();
  },
);

onMounted(async () => {
  try {
    unlisten = await tauriApi.onInterviewStream((payload) => {
      if (payload.sessionId !== props.sessionId || !payload.delta) return;
      const lastIdx = messages.value.length - 1;
      if (lastIdx >= 0 && messages.value[lastIdx].role === 'ASSISTANT') {
        messages.value[lastIdx] = {
          ...messages.value[lastIdx],
          content: messages.value[lastIdx].content + payload.delta,
        };
        scrollToBottom();
      }
    });
  } catch {
    // 非 Tauri 环境忽略
  }
  await loadSession();
});

onUnmounted(() => {
  if (unlisten) unlisten();
  if ('speechSynthesis' in window) window.speechSynthesis.cancel();
});
</script>

<template>
  <div v-if="session" class="h-full flex flex-col overflow-hidden">
    <!-- 顶部面试状态条 -->
    <div class="bg-white border-b border-slate-200/80 px-5 py-3 flex flex-wrap items-center justify-between gap-3 shrink-0">
      <div class="flex items-center gap-3">
        <div class="w-10 h-10 rounded-xl bg-blue-50 text-blue-700 border border-blue-100 flex items-center justify-center font-bold text-sm">
          {{ session.interviewer.name.slice(0, 1) }}
        </div>
        <div>
          <div class="flex items-center gap-2 font-bold text-sm text-slate-900">
            <span>{{ session.interviewer.name }}</span>
            <el-tag size="small" type="primary" effect="light">{{ session.interviewer.roleTitle }}</el-tag>
          </div>
          <div class="text-xs text-slate-500 mt-0.5 flex items-center gap-2 tabular-nums">
            <span>轮次 <strong class="text-slate-800">{{ session.roundCount }}</strong> / {{ session.interviewer.maxRounds }}</span>
            <span class="text-slate-300">·</span>
            <span class="inline-flex items-center gap-1 text-blue-600">
              <el-icon :size="12"><FolderOpened /></el-icon>
              绑定资料 {{ session.interviewer.resolvedDocCount }} 篇
            </span>
          </div>
        </div>
      </div>

      <!-- 6 阶段胶囊（1024px+ 桌面端默认可见） -->
      <div class="hidden lg:flex items-center gap-1 bg-slate-100/90 p-1 rounded-full text-[11px]">
        <span
          v-for="(st, idx) in stageOrder"
          :key="st.code"
          class="px-2 py-0.5 rounded-full font-medium transition whitespace-nowrap"
          :class="
            session.currentStage === st.code
              ? 'bg-blue-600 text-white shadow-xs font-semibold'
              : stageIndex(session.currentStage) > idx
                ? 'bg-emerald-50 text-emerald-700'
                : 'text-slate-500'
          "
        >
          {{ st.label }}
        </span>
      </div>

      <div class="flex items-center gap-2">
        <el-button
          size="small"
          :type="voiceEnabled ? 'primary' : 'default'"
          plain
          :icon="voiceEnabled ? Headset : Mute"
          @click="voiceEnabled = !voiceEnabled"
        >
          {{ voiceEnabled ? '朗读：开' : '朗读：关' }}
        </el-button>
        <el-button size="small" type="danger" plain :loading="finishing" @click="finishInterview">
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
          class="w-9 h-9 rounded-xl shrink-0 flex items-center justify-center text-xs font-bold"
          :class="
            msg.role === 'USER'
              ? 'bg-blue-600 text-white'
              : 'bg-blue-50 text-blue-700 border border-blue-100'
          "
        >
          {{ msg.role === 'USER' ? session.candidateName.slice(0, 1) : session.interviewer.name.slice(0, 1) }}
        </div>

        <div
          class="max-w-3xl rounded-2xl px-4 py-3 text-sm"
          :class="
            msg.role === 'USER'
              ? 'bg-blue-600 text-white rounded-tr-sm shadow-xs'
              : 'bg-white border border-slate-200/80 text-slate-800 rounded-tl-sm shadow-xs'
          "
        >
          <div
            class="flex items-center justify-between gap-4 mb-1.5 text-[11px]"
            :class="msg.role === 'USER' ? 'text-blue-100' : 'text-slate-500'"
          >
            <span class="flex items-center gap-2">
              <span class="font-medium">{{ msg.role === 'USER' ? session.candidateName : session.interviewer.name }}</span>
              <span
                v-if="msg.role === 'ASSISTANT' && msg.stage"
                class="px-1.5 py-0.5 rounded bg-slate-100 text-slate-600 text-[10px]"
              >
                {{ stageLabel(msg.stage) }}
              </span>
            </span>
            <button
              v-if="msg.role === 'ASSISTANT' && msg.content"
              type="button"
              class="inline-flex items-center gap-1 hover:text-blue-600 cursor-pointer"
              @click="speakText(msg.content)"
            >
              <el-icon :size="12"><VideoPlay /></el-icon>
              <span>重播</span>
            </button>
          </div>
          <div v-if="msg.role === 'USER'" class="whitespace-pre-wrap leading-relaxed">{{ msg.content }}</div>
          <div v-else-if="!msg.content.trim()" class="flex items-center gap-2 text-xs text-blue-700 py-1">
            <span class="typing-dots"><span /><span /><span /></span>
            <span>AI 面试官思考与流式输出中...</span>
          </div>
          <div v-else class="md-body leading-relaxed" v-html="renderMd(msg.content)" />

          <!-- RAG 资料依据折叠卡 -->
          <details v-if="msg.citations && msg.citations.length > 0" class="mt-2.5 pt-2 border-t border-slate-100 text-xs">
            <summary class="cursor-pointer text-blue-700 font-semibold">
              本轮检索命中 {{ msg.citations.length }} 条本地资料依据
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
    <div class="p-4 bg-white border-t border-slate-200/80 shrink-0">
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
        <el-button
          type="primary"
          size="large"
          :icon="Promotion"
          :loading="sending"
          :disabled="!draft.trim()"
          @click="send"
        >
          发送
        </el-button>
      </div>
    </div>
  </div>
</template>
