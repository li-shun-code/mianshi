<template>
  <el-dialog
    :model-value="modelValue"
    title="微信 / QQ 机器人接入 · 项目维度对话与命令切换"
    width="760px"
    destroy-on-close
    @update:model-value="emit('update:modelValue', $event)"
  >
    <el-tabs v-model="activeTab">
      <!-- Tab 1: 微信接入 -->
      <el-tab-pane label="微信 / 企业微信接入" name="wechat">
        <div class="space-y-3 text-xs">
          <div class="rounded-xl border border-slate-200 bg-slate-50 p-3">
            <div class="font-semibold text-slate-800">本机入站 Webhook 接收地址（配置到微信桥接/企业微信回调）</div>
            <div class="mt-1.5 flex items-center gap-2">
              <code class="flex-1 truncate rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-700">
                {{ wechatInboundUrl }}
              </code>
              <button
                class="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                @click="copyText(wechatInboundUrl)"
              >
                复制地址
              </button>
            </div>
            <p class="mt-1 text-[11px] text-slate-500">
              需先在「局域网 / Web 访问」中开启本地服务（默认端口 19420），支持 GET echostr 校验与 POST 消息入站。
            </p>
          </div>

          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label class="mb-1 block font-medium text-slate-700">通道协议</label>
              <select
                v-model="wechatConfig.channelType"
                class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800"
              >
                <option value="wechat_wecom">企业微信群机器人 Webhook</option>
                <option value="wechat_bridge">通用微信 Bridge HTTP 接口</option>
              </select>
            </div>
            <div>
              <label class="mb-1 block font-medium text-slate-700">默认绑定项目</label>
              <select
                v-model="wechatConfig.defaultProjectId"
                class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800"
              >
                <option value="">自由对话（未绑定项目）</option>
                <option v-for="p in projects" :key="p.id" :value="p.id">{{ p.name }}</option>
              </select>
            </div>
            <div class="sm:col-span-2">
              <label class="mb-1 block font-medium text-slate-700">出站发送 Webhook URL</label>
              <input
                v-model="wechatConfig.webhookUrl"
                type="text"
                placeholder="填写企业微信机器人 Webhook 或微信桥接发送地址"
                class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs text-slate-800"
              />
            </div>
            <div>
              <label class="mb-1 block font-medium text-slate-700">目标接收者 / 群 ID（可选）</label>
              <input
                v-model="wechatConfig.targetId"
                type="text"
                placeholder="如 @all 或微信会话 ID"
                class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800"
              />
            </div>
            <div>
              <label class="mb-1 block font-medium text-slate-700">Access Token / Bearer（可选）</label>
              <input
                v-model="wechatConfig.accessToken"
                type="password"
                placeholder="如接口需要鉴权请填写"
                class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800"
              />
            </div>
          </div>

          <div class="flex items-center justify-between pt-1">
            <label class="flex items-center gap-2 text-slate-700">
              <input v-model="wechatConfig.enabled" type="checkbox" class="rounded" />
              <span>启用微信桥接通道</span>
            </label>
            <div class="flex items-center gap-2">
              <button
                class="rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
                :disabled="testingChannel === 'wechat'"
                @click="testChannel(wechatConfig)"
              >
                {{ testingChannel === 'wechat' ? '测试中…' : '测试发送' }}
              </button>
              <button
                class="rounded-lg bg-[#336699] px-3 py-1.5 text-xs font-medium text-white hover:bg-[#2a5580]"
                @click="saveConfigs"
              >
                保存配置
              </button>
            </div>
          </div>
        </div>
      </el-tab-pane>

      <!-- Tab 2: QQ 接入 -->
      <el-tab-pane label="QQ 机器人接入 (OneBot)" name="qq">
        <div class="space-y-3 text-xs">
          <div class="rounded-xl border border-slate-200 bg-slate-50 p-3">
            <div class="font-semibold text-slate-800">本机 QQ OneBot HTTP 上报地址（配置到 NapCat / LLOneBot / Lagrange）</div>
            <div class="mt-1.5 flex items-center gap-2">
              <code class="flex-1 truncate rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-700">
                {{ qqInboundUrl }}
              </code>
              <button
                class="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-[11px] font-medium text-slate-700 hover:bg-slate-100"
                @click="copyText(qqInboundUrl)"
              >
                复制地址
              </button>
            </div>
          </div>

          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label class="mb-1 block font-medium text-slate-700">消息模式</label>
              <select
                v-model="qqConfig.channelType"
                class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800"
              >
                <option value="qq_onebot_private">OneBot v11 私聊 (/send_private_msg)</option>
                <option value="qq_onebot_group">OneBot v11 群聊 (/send_group_msg)</option>
              </select>
            </div>
            <div>
              <label class="mb-1 block font-medium text-slate-700">默认绑定项目</label>
              <select
                v-model="qqConfig.defaultProjectId"
                class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800"
              >
                <option value="">自由对话（未绑定项目）</option>
                <option v-for="p in projects" :key="p.id" :value="p.id">{{ p.name }}</option>
              </select>
            </div>
            <div class="sm:col-span-2">
              <label class="mb-1 block font-medium text-slate-700">OneBot HTTP API 发送地址</label>
              <input
                v-model="qqConfig.webhookUrl"
                type="text"
                placeholder="填写 OneBot HTTP API 地址（如本地 3000 端口的 /send_private_msg）"
                class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs text-slate-800"
              />
            </div>
            <div>
              <label class="mb-1 block font-medium text-slate-700">目标 QQ 号 / 群号</label>
              <input
                v-model="qqConfig.targetId"
                type="text"
                placeholder="纯数字 QQ 号或群号"
                class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs text-slate-800"
              />
            </div>
            <div>
              <label class="mb-1 block font-medium text-slate-700">OneBot Access Token（可选）</label>
              <input
                v-model="qqConfig.accessToken"
                type="password"
                placeholder="OneBot 鉴权密钥"
                class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800"
              />
            </div>
          </div>

          <div class="flex items-center justify-between pt-1">
            <label class="flex items-center gap-2 text-slate-700">
              <input v-model="qqConfig.enabled" type="checkbox" class="rounded" />
              <span>启用 QQ 机器人通道</span>
            </label>
            <div class="flex items-center gap-2">
              <button
                class="rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50"
                :disabled="testingChannel === 'qq'"
                @click="testChannel(qqConfig)"
              >
                {{ testingChannel === 'qq' ? '测试中…' : '测试发送' }}
              </button>
              <button
                class="rounded-lg bg-[#336699] px-3 py-1.5 text-xs font-medium text-white hover:bg-[#2a5580]"
                @click="saveConfigs"
              >
                保存配置
              </button>
            </div>
          </div>
        </div>
      </el-tab-pane>

      <!-- Tab 3: 项目维度命令路由器 & 跨端模拟器 -->
      <el-tab-pane label="项目会话命令调试 & 日志" name="simulator">
        <div class="space-y-3 text-xs">
          <div class="rounded-xl border border-slate-200 bg-slate-50 p-3">
            <div class="font-semibold text-slate-800">支持在微信 / QQ / 主对话中使用的统一命令</div>
            <div class="mt-1.5 flex flex-wrap gap-1.5 font-mono text-[11px]">
              <button
                v-for="cmd in quickCommands"
                :key="cmd"
                class="rounded-md border border-slate-200 bg-white px-2 py-0.5 text-slate-700 hover:border-[#336699] hover:text-[#336699]"
                @click="runSimulatedCommand(cmd)"
              >
                {{ cmd }}
              </button>
            </div>
          </div>

          <div class="flex items-center gap-2">
            <select
              v-model="simPlatform"
              class="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-700"
            >
              <option value="wechat">模拟微信用户</option>
              <option value="qq">模拟 QQ 用户</option>
            </select>
            <input
              v-model="simInput"
              type="text"
              placeholder="输入命令（如 /project 1、/sessions、/session 2、/new）或项目提问…"
              class="flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800 focus:border-[#336699] focus:outline-none"
              @keyup.enter="runSimulatedCommand(simInput)"
            />
            <button
              class="rounded-lg bg-[#336699] px-3 py-1.5 text-xs font-medium text-white hover:bg-[#2a5580] disabled:opacity-50"
              :disabled="simSending"
              @click="runSimulatedCommand(simInput)"
            >
              {{ simSending ? 'AI 回复中…' : '模拟发送' }}
            </button>
          </div>

          <!-- 实时消息日志 -->
          <div class="max-h-60 space-y-1.5 overflow-y-auto rounded-xl border border-slate-200 bg-white p-2.5">
            <div v-if="logs.length === 0" class="py-6 text-center text-slate-400">
              暂无微信 / QQ 交互记录，点击上方快捷命令即可测试项目与会话切换
            </div>
            <div
              v-for="log in logs.slice().reverse()"
              :key="log.id"
              class="rounded-lg border px-2.5 py-2"
              :class="log.direction === 'inbound' ? 'border-slate-200 bg-slate-50' : 'border-[#336699]/20 bg-[#336699]/5'"
            >
              <div class="flex items-center justify-between text-[10px] text-slate-500">
                <span>
                  [{{ log.channel.toUpperCase() }} · {{ log.direction === 'inbound' ? '收到' : '回复' }}]
                  {{ log.senderId }}
                </span>
                <span>{{ new Date(log.createdAt).toLocaleTimeString() }}</span>
              </div>
              <div class="mt-1 whitespace-pre-wrap text-slate-800">{{ log.text }}</div>
            </div>
          </div>
        </div>
      </el-tab-pane>
    </el-tabs>
  </el-dialog>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import { tauriApi } from '../api/tauri';
import {
  appendImLog,
  loadImChannels,
  loadImLogs,
  parseProjectSessionCommand,
  saveImChannels,
  upsertImBinding,
  type ImChannelConfig,
  type ImMessageLog,
  type RoutableProject,
  type RoutableSession,
} from '../utils/imBridgeStore';

const props = defineProps<{
  modelValue: boolean;
  projects: RoutableProject[];
  activeProjectId: string | null;
  currentSessions: RoutableSession[];
  activeSessionId: string | null;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', v: boolean): void;
  (e: 'switch-project', projectId: string | null): void;
  (e: 'switch-session', sessionId: string): void;
  (e: 'new-session', title?: string): void;
}>();

const activeTab = ref<'wechat' | 'qq' | 'simulator'>('wechat');
const channels = ref<ImChannelConfig[]>(loadImChannels());
const logs = ref<ImMessageLog[]>(loadImLogs());
const baseUrl = ref('http://127.0.0.1:19420');
const testingChannel = ref<string | null>(null);
const simPlatform = ref<'wechat' | 'qq'>('wechat');
const simInput = ref('');
const simSending = ref(false);

const quickCommands = ['/projects', '/project 1', '/sessions', '/session 1', '/new', '/status', '/general'];

const wechatConfig = computed(() => {
  let item = channels.value.find((c) => c.platform === 'wechat');
  if (!item) {
    item = {
      id: 'wechat-default',
      platform: 'wechat',
      channelType: 'wechat_wecom',
      name: '微信 / 企业微信机器人',
      enabled: false,
      webhookUrl: '',
      targetId: '',
      accessToken: '',
      defaultProjectId: '',
    };
    channels.value.push(item);
  }
  return item;
});

const qqConfig = computed(() => {
  let item = channels.value.find((c) => c.platform === 'qq');
  if (!item) {
    item = {
      id: 'qq-default',
      platform: 'qq',
      channelType: 'qq_onebot_private',
      name: 'QQ 机器人 (OneBot v11)',
      enabled: false,
      webhookUrl: '',
      targetId: '',
      accessToken: '',
      defaultProjectId: '',
    };
    channels.value.push(item);
  }
  return item;
});

const wechatInboundUrl = computed(() => `${baseUrl.value}/api/im/webhook/wechat`);
const qqInboundUrl = computed(() => `${baseUrl.value}/api/im/webhook/qq`);

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    ElMessage.success('已复制 Webhook 地址');
  } catch {
    ElMessage.info(text);
  }
}

function saveConfigs() {
  saveImChannels(channels.value);
  ElMessage.success('已保存微信 / QQ 接入配置');
}

async function testChannel(cfg: ImChannelConfig) {
  if (!cfg.webhookUrl.trim()) {
    ElMessage.warning('请先填写出站 Webhook / API 地址');
    return;
  }
  testingChannel.value = cfg.platform;
  try {
    const res = await tauriApi.imTestConnection({
      channel: cfg.channelType,
      webhookUrl: cfg.webhookUrl.trim(),
      targetId: cfg.targetId.trim() || null,
      accessToken: cfg.accessToken.trim() || null,
    });
    if (res.ok) {
      ElMessage.success(`${cfg.name} 测试通过 (${res.elapsedMs}ms)`);
    } else {
      ElMessage.error(res.message);
    }
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    testingChannel.value = null;
  }
}

async function runSimulatedCommand(raw: string) {
  const text = raw.trim();
  if (!text || simSending.value) return;
  const senderKey = `${simPlatform.value}:demo_user`;
  logs.value = appendImLog({
    channel: simPlatform.value,
    direction: 'inbound',
    senderId: senderKey,
    projectId: props.activeProjectId,
    sessionId: props.activeSessionId,
    text,
  });
  simInput.value = '';

  const parsed = parseProjectSessionCommand({
    input: text,
    projects: props.projects,
    currentProjectId: props.activeProjectId,
    currentSessions: props.currentSessions,
    currentSessionId: props.activeSessionId,
  });

  if (parsed.matched) {
    if (parsed.action === 'switch_project') {
      upsertImBinding(senderKey, { platform: simPlatform.value, projectId: parsed.projectId ?? null });
      emit('switch-project', parsed.projectId ?? null);
    } else if (parsed.action === 'switch_general') {
      upsertImBinding(senderKey, { platform: simPlatform.value, projectId: null });
      emit('switch-project', null);
    } else if (parsed.action === 'switch_session' && parsed.sessionId) {
      upsertImBinding(senderKey, { platform: simPlatform.value, sessionId: parsed.sessionId });
      emit('switch-session', parsed.sessionId);
    } else if (parsed.action === 'new_session') {
      emit('new-session', parsed.newSessionTitle);
    }

    logs.value = appendImLog({
      channel: simPlatform.value,
      direction: 'outbound',
      senderId: 'DevNote Bot',
      projectId: parsed.projectId ?? props.activeProjectId,
      sessionId: parsed.sessionId ?? props.activeSessionId,
      text: parsed.replyText,
    });
    return;
  }

  const curProjName = props.projects.find((p) => p.id === props.activeProjectId)?.name || '自由对话';
  simSending.value = true;
  try {
    const reply = await tauriApi.projectChatWorkspace({
      projectId: props.activeProjectId || 'im-general',
      projectName: curProjName,
      projectRole: 'IM 跨端助手',
      directoryTree: '',
      activeDocPath: '',
      activeDocContent: '',
      docsSnapshot: [],
      history: [],
      userMessage: text,
    });
    logs.value = appendImLog({
      channel: simPlatform.value,
      direction: 'outbound',
      senderId: 'DevNote Bot',
      projectId: props.activeProjectId,
      sessionId: props.activeSessionId,
      text: reply?.trim() || 'AI 未返回内容，请检查当前模型配置。',
    });
  } catch (err) {
    logs.value = appendImLog({
      channel: simPlatform.value,
      direction: 'outbound',
      senderId: 'DevNote Bot',
      projectId: props.activeProjectId,
      sessionId: props.activeSessionId,
      text: `AI 调用失败：${err instanceof Error ? err.message : String(err)}`,
    });
  } finally {
    simSending.value = false;
  }
}

async function refreshServerUrl() {
  try {
    const st = await tauriApi.getWebServerStatus();
    if (st.lanUrl) {
      baseUrl.value = st.lanUrl;
    } else if (st.localUrl) {
      baseUrl.value = st.localUrl;
    }
  } catch {
    // keep default
  }
}

onMounted(refreshServerUrl);
watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      refreshServerUrl();
      logs.value = loadImLogs();
    }
  },
);
</script>
