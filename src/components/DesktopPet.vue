<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import { Bell, Close, Minus, Setting } from '@element-plus/icons-vue';
import {
  PET_PERSONAS,
  getPetPersona,
  loadPetConfig,
  pickCelebrateQuote,
  pickCuteIdleQuote,
  pickPetInteractionReply,
  reducePetTaskState,
  savePetConfig,
  subscribePetTaskEvents,
  triggerDesktopNotification,
  type PetConfig,
  type PetMood,
  type PetPersonaId,
  type PetTaskEvent,
  type PetTaskItem,
} from '../utils/petStore';

const props = defineProps<{
  visible?: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:visible', v: boolean): void;
  (e: 'open-theme'): void;
}>();

const config = ref<PetConfig>(loadPetConfig());
const activeTasks = ref<PetTaskItem[]>([]);
const mood = ref<PetMood>('idle');
const bubbleText = ref<string>('');
const bubbleVisible = ref<boolean>(false);
const showSettingsPopover = ref<boolean>(false);
const heartBurst = ref<boolean>(false);

const isShown = computed(() => (props.visible === undefined ? config.value.enabled : props.visible && config.value.enabled));
const currentPersona = computed(() => getPetPersona(config.value.personaId));

watch(
  () => props.visible,
  (val) => {
    if (val === true && !config.value.enabled) {
      config.value = savePetConfig({ enabled: true });
    } else if (val === false && config.value.enabled) {
      config.value = savePetConfig({ enabled: false });
    }
  },
  { immediate: true },
);

// 拖拽定位
const posX = ref<number>(config.value.position?.x ?? (typeof window !== 'undefined' ? window.innerWidth - 118 : 900));
const posY = ref<number>(config.value.position?.y ?? (typeof window !== 'undefined' ? window.innerHeight - 132 : 600));
const dragging = ref(false);
let dragOffsetX = 0;
let dragOffsetY = 0;
let dragMoved = false;

let bubbleTimer: ReturnType<typeof setTimeout> | null = null;
let greetingTimer: ReturnType<typeof setTimeout> | null = null;
let heartBurstTimer: ReturnType<typeof setTimeout> | null = null;
let idleInterval: ReturnType<typeof setInterval> | null = null;
let unsubscribeBus: (() => void) | null = null;

function clampPosition(x: number, y: number): { x: number; y: number } {
  if (typeof window === 'undefined') return { x, y };
  const maxX = Math.max(16, window.innerWidth - 96);
  const maxY = Math.max(16, window.innerHeight - 96);
  return {
    x: Math.max(16, Math.min(maxX, x)),
    y: Math.max(16, Math.min(maxY, y)),
  };
}

function showBubble(text: string, durationMs = 5500, sticky = false) {
  bubbleText.value = text;
  bubbleVisible.value = true;
  if (bubbleTimer) {
    clearTimeout(bubbleTimer);
    bubbleTimer = null;
  }
  if (!sticky && durationMs > 0) {
    bubbleTimer = setTimeout(() => {
      if (activeTasks.value.length === 0) {
        bubbleVisible.value = false;
        if (mood.value === 'celebrating' || mood.value === 'happy' || mood.value === 'error') {
          mood.value = 'idle';
        }
      } else {
        const latest = activeTasks.value[activeTasks.value.length - 1];
        bubbleText.value = latest.detail ? `${latest.title} · ${latest.detail}` : `正在执行：${latest.title}`;
        mood.value = 'working';
      }
    }, durationMs);
  }
}

function handleTaskEvent(event: PetTaskEvent) {
  const reduced = reducePetTaskState(activeTasks.value, event);
  activeTasks.value = reduced.activeTasks;
  mood.value = reduced.mood;

  if (event.type === 'start' || event.type === 'progress') {
    showBubble(reduced.bannerText, 0, true);
    return;
  }

  if (event.type === 'complete') {
    const cuteLine = pickCelebrateQuote(config.value.personaId);
    showBubble(`${reduced.bannerText}\n${cuteLine}`, 7500, false);
    if (config.value.desktopNotifications) {
      void triggerDesktopNotification(
        `${config.value.petName}：任务已完成`,
        event.detail ? `${event.title}（${event.detail}）` : event.title,
      );
    }
    return;
  }

  showBubble(reduced.bannerText, 7500, false);
  if (config.value.desktopNotifications) {
    void triggerDesktopNotification(
      `${config.value.petName}：任务异常提醒`,
      event.detail ? `${event.title}（${event.detail}）` : event.title,
    );
  }
}

function handlePetClick() {
  if (dragMoved) {
    dragMoved = false;
    return;
  }
  if (activeTasks.value.length > 0) {
    const names = activeTasks.value.map((t) => t.title).join('、');
    showBubble(`当前有 ${activeTasks.value.length} 个任务进行中：${names}`, 0, true);
    return;
  }
  mood.value = 'happy';
  heartBurst.value = true;
  if (heartBurstTimer) clearTimeout(heartBurstTimer);
  heartBurstTimer = setTimeout(() => {
    heartBurst.value = false;
    heartBurstTimer = null;
  }, 900);
  showBubble(pickPetInteractionReply(config.value.personaId), 4500, false);
}

function onPointerDown(e: PointerEvent) {
  if ((e.target as HTMLElement)?.closest('button')) return;
  dragging.value = true;
  dragMoved = false;
  dragOffsetX = e.clientX - posX.value;
  dragOffsetY = e.clientY - posY.value;
  window.addEventListener('pointermove', onPointerMove);
  window.addEventListener('pointerup', onPointerUp);
  window.addEventListener('pointercancel', onPointerUp);
}

function onPointerMove(e: PointerEvent) {
  if (!dragging.value) return;
  const next = clampPosition(e.clientX - dragOffsetX, e.clientY - dragOffsetY);
  if (Math.abs(next.x - posX.value) > 3 || Math.abs(next.y - posY.value) > 3) {
    dragMoved = true;
  }
  posX.value = next.x;
  posY.value = next.y;
}

function onPointerUp() {
  if (!dragging.value) return;
  dragging.value = false;
  window.removeEventListener('pointermove', onPointerMove);
  window.removeEventListener('pointerup', onPointerUp);
  window.removeEventListener('pointercancel', onPointerUp);
  config.value = savePetConfig({ position: { x: posX.value, y: posY.value } });
}

function switchPersona(id: PetPersonaId) {
  const meta = getPetPersona(id);
  config.value = savePetConfig({ personaId: id, petName: meta.name });
  mood.value = 'happy';
  showBubble(`你好呀！我是${meta.species}「${meta.name}」，以后由我来陪伴和报喜~`, 4500, false);
}

function toggleDesktopNotifications() {
  const next = !config.value.desktopNotifications;
  config.value = savePetConfig({ desktopNotifications: next });
  if (next && typeof window !== 'undefined' && 'Notification' in window && Notification.permission === 'default') {
    void Notification.requestPermission();
  }
  ElMessage.success(next ? '已开启任务完成桌面通知' : '已关闭任务完成桌面通知');
}

function toggleIdleChatter() {
  const next = !config.value.idleChatter;
  config.value = savePetConfig({ idleChatter: next });
  ElMessage.success(next ? '已开启宠物日常卖萌气泡' : '已静音日常气泡（保留任务提醒）');
}

function toggleMinimize() {
  config.value = savePetConfig({ minimized: !config.value.minimized });
}

function hidePet() {
  config.value = savePetConfig({ enabled: false });
  emit('update:visible', false);
  ElMessage.info('已收起桌面宠物，随时可在侧边栏或输入 /pet 重新唤出');
}

function testNotification() {
  handleTaskEvent({
    type: 'complete',
    taskId: `demo-${Date.now()}`,
    title: '桌面通知连通测试',
    detail: '一切正常',
  });
}

function handleResize() {
  const clamped = clampPosition(posX.value, posY.value);
  posX.value = clamped.x;
  posY.value = clamped.y;
}

onMounted(() => {
  handleResize();
  unsubscribeBus = subscribePetTaskEvents(handleTaskEvent);
  window.addEventListener('resize', handleResize);

  // 首次轻问候
  greetingTimer = setTimeout(() => {
    greetingTimer = null;
    if (isShown.value && !config.value.minimized && config.value.idleChatter && activeTasks.value.length === 0) {
      showBubble(pickCuteIdleQuote(config.value.personaId), 4800, false);
    }
  }, 1800);

  // 每 90 秒随机卖萌一次（有任务时不打扰）
  idleInterval = setInterval(() => {
    if (
      isShown.value &&
      !config.value.minimized &&
      config.value.idleChatter &&
      activeTasks.value.length === 0 &&
      !bubbleVisible.value
    ) {
      showBubble(pickCuteIdleQuote(config.value.personaId), 5000, false);
    }
  }, 90000);
});

onBeforeUnmount(() => {
  if (unsubscribeBus) unsubscribeBus();
  if (bubbleTimer) clearTimeout(bubbleTimer);
  if (greetingTimer) clearTimeout(greetingTimer);
  if (heartBurstTimer) clearTimeout(heartBurstTimer);
  if (idleInterval) clearInterval(idleInterval);
  window.removeEventListener('resize', handleResize);
  window.removeEventListener('pointermove', onPointerMove);
  window.removeEventListener('pointerup', onPointerUp);
  window.removeEventListener('pointercancel', onPointerUp);
});
</script>

<template>
  <div
    v-if="isShown"
    class="fixed z-40 select-none"
    :style="{ left: `${posX}px`, top: `${posY}px` }"
  >
    <!-- 最小化胶囊态 -->
    <div
      v-if="config.minimized"
      class="flex items-center gap-1.5 px-3 py-1.5 rounded-full bg-white border border-slate-200 shadow-md cursor-pointer hover:border-[#336699] transition"
      @pointerdown="onPointerDown"
      @click="!dragMoved && toggleMinimize()"
    >
      <span
        class="w-2 h-2 rounded-full"
        :class="
          activeTasks.length > 0
            ? 'bg-amber-500 animate-pulse'
            : mood === 'celebrating'
              ? 'bg-emerald-500'
              : 'bg-[#336699]'
        "
      />
      <span class="text-xs font-medium text-slate-700">{{ config.petName }}</span>
      <span v-if="activeTasks.length > 0" class="text-[10px] px-1.5 py-0.2 rounded-full bg-amber-100 text-amber-800">
        {{ activeTasks.length }}
      </span>
    </div>

    <!-- 完整桌面宠物形态 -->
    <div v-else class="relative group flex flex-col items-center">
      <!-- 任务状态 / 卖萌气泡 -->
      <transition name="el-fade-in">
        <div
          v-if="bubbleVisible && bubbleText"
          class="absolute bottom-full right-0 mb-2.5 w-60 rounded-2xl border px-3.5 py-2.5 shadow-lg text-xs leading-relaxed whitespace-pre-line"
          :class="
            mood === 'working'
              ? 'bg-white border-[#336699]/40 text-slate-800'
              : mood === 'celebrating'
                ? 'bg-emerald-50 border-emerald-200 text-emerald-900'
                : mood === 'error'
                  ? 'bg-rose-50 border-rose-200 text-rose-900'
                  : 'bg-white border-slate-200 text-slate-700'
          "
        >
          <div class="flex items-center justify-between gap-2 mb-1">
            <span class="font-semibold text-[11px] flex items-center gap-1.5">
              <span
                class="w-1.5 h-1.5 rounded-full"
                :class="
                  mood === 'working'
                    ? 'bg-[#336699] animate-pulse'
                    : mood === 'celebrating'
                      ? 'bg-emerald-500'
                      : mood === 'error'
                        ? 'bg-rose-500'
                        : 'bg-amber-500'
                "
              />
              {{ config.petName }}
              <span v-if="activeTasks.length > 0" class="text-[10px] text-slate-400">
                ({{ activeTasks.length }} 项进行中)
              </span>
            </span>
            <button
              v-if="activeTasks.length === 0"
              type="button"
              class="text-slate-400 hover:text-slate-600 cursor-pointer"
              @click.stop="bubbleVisible = false"
            >
              ×
            </button>
          </div>
          <div>{{ bubbleText }}</div>
        </div>
      </transition>

      <!-- 悬浮操作条（悬停显现） -->
      <div
        class="opacity-0 group-hover:opacity-100 transition-opacity duration-150 mb-1 flex items-center gap-1 px-1.5 py-0.5 rounded-full bg-white/95 border border-slate-200 shadow-sm"
      >
        <el-popover
          v-model:visible="showSettingsPopover"
          placement="top"
          :width="240"
          trigger="click"
        >
          <template #reference>
            <button
              type="button"
              class="w-5 h-5 rounded-full flex items-center justify-center text-slate-500 hover:text-[#336699] hover:bg-slate-100 cursor-pointer"
              title="宠物设置与切换形象"
            >
              <el-icon :size="12"><Setting /></el-icon>
            </button>
          </template>
          <div class="space-y-3 text-xs">
            <div class="font-semibold text-slate-800">桌面宠物设置</div>
            <div class="space-y-1.5">
              <div class="text-[11px] text-slate-500">切换宠物形象</div>
              <div class="grid grid-cols-3 gap-1.5">
                <button
                  v-for="p in PET_PERSONAS"
                  :key="p.id"
                  type="button"
                  class="px-2 py-1.5 rounded-lg border text-center transition cursor-pointer"
                  :class="
                    config.personaId === p.id
                      ? 'border-[#336699] bg-[#336699]/10 text-[#336699] font-semibold'
                      : 'border-slate-200 text-slate-600 hover:bg-slate-50'
                  "
                  @click="switchPersona(p.id)"
                >
                  {{ p.name }}
                </button>
              </div>
            </div>
            <div class="flex items-center justify-between">
              <span class="text-slate-600">完成时系统通知</span>
              <el-switch :model-value="config.desktopNotifications" size="small" @change="toggleDesktopNotifications" />
            </div>
            <div class="flex items-center justify-between">
              <span class="text-slate-600">空闲定时卖萌</span>
              <el-switch :model-value="config.idleChatter" size="small" @change="toggleIdleChatter" />
            </div>
            <div class="flex items-center justify-between gap-1.5 pt-1 border-t border-slate-100">
              <el-button size="small" plain @click="testNotification">测试通知</el-button>
              <el-button size="small" plain @click="showSettingsPopover = false; emit('open-theme')">切换主题</el-button>
            </div>
          </div>
        </el-popover>

        <button
          type="button"
          class="w-5 h-5 rounded-full flex items-center justify-center text-slate-500 hover:text-[#336699] hover:bg-slate-100 cursor-pointer"
          :title="config.desktopNotifications ? '桌面通知已开启' : '桌面通知已关闭'"
          @click.stop="toggleDesktopNotifications"
        >
          <el-icon :size="12"><Bell /></el-icon>
        </button>
        <button
          type="button"
          class="w-5 h-5 rounded-full flex items-center justify-center text-slate-500 hover:text-slate-800 hover:bg-slate-100 cursor-pointer"
          title="收起为胶囊"
          @click.stop="toggleMinimize"
        >
          <el-icon :size="12"><Minus /></el-icon>
        </button>
        <button
          type="button"
          class="w-5 h-5 rounded-full flex items-center justify-center text-slate-400 hover:text-rose-600 hover:bg-rose-50 cursor-pointer"
          title="暂时隐藏宠物"
          @click.stop="hidePet"
        >
          <el-icon :size="12"><Close /></el-icon>
        </button>
      </div>

      <!-- 宠物主体（可拖拽、可点击摸头） -->
      <div
        class="relative w-[74px] h-[74px] rounded-2xl bg-white/95 border border-slate-200/90 shadow-lg flex items-center justify-center cursor-grab active:cursor-grabbing transition-transform hover:scale-105"
        :class="{
          'pet-bounce': mood === 'celebrating' || mood === 'happy',
          'pet-working': mood === 'working',
          'pet-breathe': mood === 'idle',
        }"
        :title="`${currentPersona.species}「${config.petName}」· 点击摸头，拖拽移动`"
        @pointerdown="onPointerDown"
        @click="handlePetClick"
      >
        <!-- 摸头爱心特效 -->
        <span
          v-if="heartBurst"
          class="absolute -top-3 right-1 text-rose-500 text-sm font-bold animate-bounce pointer-events-none"
        >
          ♥
        </span>

        <!-- 任务状态角标 -->
        <span
          v-if="activeTasks.length > 0"
          class="absolute -top-1.5 -right-1.5 min-w-[20px] h-5 px-1 rounded-full bg-[#336699] text-white text-[10px] font-semibold flex items-center justify-center shadow"
        >
          {{ activeTasks.length }}
        </span>

        <!-- SVG 1: 代码柴犬（旺财） -->
        <svg v-if="config.personaId === 'shiba'" viewBox="0 0 64 64" class="w-14 h-14">
          <!-- 耳朵 -->
          <path d="M15 24 L11 9 L25 17 Z" fill="#D99B4E" stroke="#8A5A2B" stroke-width="2" stroke-linejoin="round" />
          <path d="M49 24 L53 9 L39 17 Z" fill="#D99B4E" stroke="#8A5A2B" stroke-width="2" stroke-linejoin="round" />
          <path d="M16 21 L14 13 L22 18 Z" fill="#F6D5A8" />
          <path d="M48 21 L50 13 L42 18 Z" fill="#F6D5A8" />
          <!-- 脸部 -->
          <ellipse cx="32" cy="36" rx="21" ry="19" fill="#E6AD63" stroke="#8A5A2B" stroke-width="2" />
          <!-- 白色面颊 -->
          <path d="M13 38 Q22 30 32 35 Q42 30 51 38 Q50 53 32 54 Q14 53 13 38 Z" fill="#FFF7EB" />
          <!-- 眉毛圆点 -->
          <circle cx="24" cy="27" r="2" fill="#FFF7EB" />
          <circle cx="40" cy="27" r="2" fill="#FFF7EB" />
          <!-- 眼睛 -->
          <g v-if="mood === 'happy' || mood === 'celebrating'">
            <path d="M20 34 Q24 30 28 34" fill="none" stroke="#1F2937" stroke-width="2.4" stroke-linecap="round" />
            <path d="M36 34 Q40 30 44 34" fill="none" stroke="#1F2937" stroke-width="2.4" stroke-linecap="round" />
          </g>
          <g v-else>
            <circle cx="24" cy="34" r="2.7" fill="#1F2937" />
            <circle cx="40" cy="34" r="2.7" fill="#1F2937" />
            <circle cx="25" cy="33" r="0.9" fill="#FFFFFF" />
            <circle cx="41" cy="33" r="0.9" fill="#FFFFFF" />
          </g>
          <!-- 腮红 -->
          <ellipse cx="18" cy="40" rx="3" ry="1.8" fill="#F4A29E" opacity="0.65" />
          <ellipse cx="46" cy="40" rx="3" ry="1.8" fill="#F4A29E" opacity="0.65" />
          <!-- 鼻子与微笑 -->
          <ellipse cx="32" cy="39" rx="3" ry="2.2" fill="#1F2937" />
          <path d="M28 43 Q32 47 36 43" fill="none" stroke="#1F2937" stroke-width="2" stroke-linecap="round" />
        </svg>

        <!-- SVG 2: 赛博橘猫（橘座） -->
        <svg v-else-if="config.personaId === 'tabby'" viewBox="0 0 64 64" class="w-14 h-14">
          <path d="M14 25 L13 10 L26 18 Z" fill="#F0A85B" stroke="#9A5B25" stroke-width="2" stroke-linejoin="round" />
          <path d="M50 25 L51 10 L38 18 Z" fill="#F0A85B" stroke="#9A5B25" stroke-width="2" stroke-linejoin="round" />
          <ellipse cx="32" cy="37" rx="21" ry="18" fill="#F7BE78" stroke="#9A5B25" stroke-width="2" />
          <!-- 额头橘纹 -->
          <path d="M28 21 L28 26 M32 20 L32 27 M36 21 L36 26" stroke="#B46928" stroke-width="2.2" stroke-linecap="round" />
          <!-- 眼睛 -->
          <g v-if="mood === 'happy' || mood === 'celebrating'">
            <path d="M20 35 Q24 31 28 35" fill="none" stroke="#1F2937" stroke-width="2.4" stroke-linecap="round" />
            <path d="M36 35 Q40 31 44 35" fill="none" stroke="#1F2937" stroke-width="2.4" stroke-linecap="round" />
          </g>
          <g v-else>
            <circle cx="24" cy="35" r="2.8" fill="#1F2937" />
            <circle cx="40" cy="35" r="2.8" fill="#1F2937" />
            <circle cx="25" cy="34" r="1" fill="#FFFFFF" />
            <circle cx="41" cy="34" r="1" fill="#FFFFFF" />
          </g>
          <!-- 猫嘴与胡须 -->
          <polygon points="30,39 34,39 32,42" fill="#E07A7A" />
          <path d="M27 44 Q30 47 32 43 Q34 47 37 44" fill="none" stroke="#1F2937" stroke-width="1.8" stroke-linecap="round" />
          <path d="M12 37 L18 38 M12 41 L18 41 M46 38 L52 37 M46 41 L52 41" stroke="#9A5B25" stroke-width="1.5" stroke-linecap="round" />
        </svg>

        <!-- SVG 3: 极简墨宝（小墨） -->
        <svg v-else viewBox="0 0 64 64" class="w-14 h-14">
          <rect x="12" y="14" width="40" height="36" rx="14" fill="#336699" stroke="#1F2937" stroke-width="2" />
          <rect x="18" y="21" width="28" height="20" rx="8" fill="#F0F5FA" />
          <g v-if="mood === 'happy' || mood === 'celebrating'">
            <path d="M23 31 Q26 27 29 31" fill="none" stroke="#1F2937" stroke-width="2.4" stroke-linecap="round" />
            <path d="M35 31 Q38 27 41 31" fill="none" stroke="#1F2937" stroke-width="2.4" stroke-linecap="round" />
          </g>
          <g v-else>
            <circle cx="26" cy="31" r="2.6" fill="#1F2937" />
            <circle cx="38" cy="31" r="2.6" fill="#1F2937" />
          </g>
          <path d="M29 36 Q32 39 35 36" fill="none" stroke="#336699" stroke-width="2" stroke-linecap="round" />
          <!-- 头顶小天线 -->
          <line x1="32" y1="8" x2="32" y2="14" stroke="#1F2937" stroke-width="2" stroke-linecap="round" />
          <circle cx="32" cy="7" r="2.5" :fill="mood === 'working' ? '#F59E0B' : '#10B981'" />
        </svg>
      </div>
    </div>
  </div>
</template>

<style scoped>
.pet-breathe {
  animation: devnote-pet-breathe 3.4s ease-in-out infinite;
}
.pet-bounce {
  animation: devnote-pet-bounce 0.55s ease-in-out infinite;
}
.pet-working {
  animation: devnote-pet-work 1.1s ease-in-out infinite;
}

@keyframes devnote-pet-breathe {
  0%, 100% {
    transform: translateY(0px);
  }
  50% {
    transform: translateY(-3px);
  }
}

@keyframes devnote-pet-bounce {
  0%, 100% {
    transform: translateY(0px) scale(1);
  }
  50% {
    transform: translateY(-7px) scale(1.03);
  }
}

@keyframes devnote-pet-work {
  0%, 100% {
    transform: rotate(-2deg);
  }
  50% {
    transform: rotate(2deg);
  }
}
</style>
