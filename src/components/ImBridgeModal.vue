<template>
  <el-dialog
    :model-value="modelValue"
    title="微信 / QQ 极简接入"
    width="680px"
    destroy-on-close
    @update:model-value="emit('update:modelValue', $event)"
  >
    <div class="mb-3 grid grid-cols-1 gap-2 sm:grid-cols-2 text-[11.5px]">
      <div class="rounded-xl border border-slate-200 bg-slate-50/90 px-3 py-2">
        <div class="font-semibold text-slate-800">单向 Webhook 推送</div>
        <p class="mt-0.5 text-[11px] text-slate-500">无需公网或内置 Web 服务，粘贴机器人 Webhook 即可把 AI 结论发到群里。</p>
      </div>
      <div class="rounded-xl border px-3 py-2" :class="webServerRunning ? 'border-emerald-200 bg-emerald-50/60' : 'border-amber-200 bg-amber-50/60'">
        <div class="flex items-center justify-between gap-2">
          <span class="font-semibold text-slate-800">双向反向控制（Webhook 回调）</span>
          <span
            class="rounded-full px-2 py-0.5 text-[10px] font-semibold"
            :class="webServerRunning ? 'bg-emerald-100 text-emerald-700' : 'bg-amber-100 text-amber-800'"
          >
            {{ webServerRunning ? 'Web 服务运行中' : 'Web 服务未启动' }}
          </span>
        </div>
        <p class="mt-0.5 text-[11px] text-slate-600 truncate">
          回调基址：<code class="font-mono">{{ baseUrl }}</code>
        </p>
      </div>
    </div>

    <el-tabs v-model="activeTab">
      <!-- Tab 1: 企业微信 / 微信 1 步接入 -->
      <el-tab-pane label="企业微信 / 微信" name="wechat">
        <div class="space-y-4 text-xs">
          <div class="rounded-xl border border-slate-200 bg-slate-50/80 p-3.5 space-y-1">
            <div class="font-semibold text-slate-900">1 步极简接入（企业微信群机器人）</div>
            <p class="text-[11px] text-slate-500">
              在企业微信群点击「群设置 → 添加群机器人」，复制 Webhook 粘贴到下方即可完成接入，无需配置复杂回调与密钥。
            </p>
          </div>

          <div class="space-y-3">
            <div>
              <label class="mb-1 block font-medium text-slate-700">群机器人 Webhook 地址</label>
              <input
                v-model="wechatConfig.webhookUrl"
                type="text"
                placeholder="粘贴企业微信群机器人 Webhook URL"
                class="w-full rounded-lg border border-slate-200 bg-white px-3 py-2 font-mono text-xs text-slate-800 focus:border-[#336699] focus:outline-none"
                @input="autoEnableOnInput(wechatConfig)"
              />
            </div>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label class="mb-1 block font-medium text-slate-700">默认绑定项目（可选）</label>
                <select
                  v-model="wechatConfig.defaultProjectId"
                  class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-2 text-xs text-slate-800"
                >
                  <option value="">自由对话（未绑定项目）</option>
                  <option v-for="p in projects" :key="p.id" :value="p.id">{{ p.name }}</option>
                </select>
              </div>
              <div class="flex items-end pb-1.5">
                <label class="flex items-center gap-2 text-slate-700 cursor-pointer">
                  <input v-model="wechatConfig.enabled" type="checkbox" class="rounded" />
                  <span>启用微信机器人通道</span>
                </label>
              </div>
            </div>
          </div>

          <!-- 折叠高级配置：双向回调 / 通用 Bridge / 鉴权 -->
          <details class="rounded-xl border border-slate-200 bg-slate-50/60 px-3.5 py-2.5">
            <summary class="cursor-pointer select-none font-medium text-slate-600 hover:text-slate-900">
              高级配置（双向回调 / 通用微信 Bridge / 鉴权，普通推送无需填写）
            </summary>
            <div class="mt-3 space-y-3 border-t border-slate-200/80 pt-3">
              <div>
                <div class="mb-1 font-medium text-slate-700">本机入站回调地址（需开启「设置 → Web 访问」）</div>
                <div class="flex items-center gap-2">
                  <code class="flex-1 truncate rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-700">
                    {{ wechatInboundUrl }}
                  </code>
                  <button
                    type="button"
                    class="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-[11px] font-medium text-slate-700 hover:bg-slate-100 cursor-pointer"
                    @click="copyText(wechatInboundUrl)"
                  >
                    复制
                  </button>
                </div>
              </div>
              <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div>
                  <label class="mb-1 block font-medium text-slate-700">通道协议</label>
                  <select
                    v-model="wechatConfig.channelType"
                    class="w-full rounded-lg border border-slate-200 bg-white px-2 py-1.5 text-xs text-slate-800"
                  >
                    <option value="wechat_wecom">企业微信群机器人</option>
                    <option value="wechat_bridge">通用微信 Bridge</option>
                  </select>
                </div>
                <div>
                  <label class="mb-1 block font-medium text-slate-700">目标群 / 成员 ID</label>
                  <input
                    v-model="wechatConfig.targetId"
                    type="text"
                    placeholder="@all 或会话 ID"
                    class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800"
                  />
                </div>
                <div>
                  <label class="mb-1 block font-medium text-slate-700">Access Token</label>
                  <input
                    v-model="wechatConfig.accessToken"
                    type="password"
                    placeholder="可选"
                    class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800"
                  />
                </div>
              </div>
            </div>
          </details>

          <div class="flex items-center justify-end gap-2 pt-1">
            <button
              type="button"
              class="rounded-lg border border-slate-200 bg-white px-3.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 cursor-pointer"
              :disabled="testingChannel === 'wechat'"
              @click="testChannel(wechatConfig)"
            >
              {{ testingChannel === 'wechat' ? '测试中…' : '测试发送' }}
            </button>
            <button
              type="button"
              class="rounded-lg bg-[#336699] px-4 py-1.5 text-xs font-medium text-white hover:bg-[#2a5580] cursor-pointer"
              @click="saveConfigs"
            >
              保存配置
            </button>
          </div>
        </div>
      </el-tab-pane>

      <!-- Tab 2: QQ 机器人 2 选 1 极简预设 -->
      <el-tab-pane label="QQ 机器人" name="qq">
        <div class="space-y-4 text-xs">
          <!-- 2 选 1 模式卡片 -->
          <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <button
              type="button"
              class="rounded-xl border p-3 text-left transition cursor-pointer"
              :class="
                qqPresetMode === 'official'
                  ? 'border-[#336699] bg-[#336699]/[0.05] ring-1 ring-[#336699]/20'
                  : 'border-slate-200 bg-white hover:border-slate-300'
              "
              @click="selectQqPreset('official')"
            >
              <div class="flex items-center justify-between gap-1">
                <span class="font-semibold text-slate-900">QQ 官方机器人（OpenClaw 同款）</span>
                <span class="rounded bg-emerald-50 px-1.5 py-0.5 text-[10px] font-medium text-emerald-700">推荐</span>
              </div>
              <p class="mt-1 text-[11px] text-slate-500">
                在 QQ 开放平台扫码建 Bot，粘贴 AppID:AppSecret 一行自动拆分填入，无需自建协议端。
              </p>
            </button>

            <button
              type="button"
              class="rounded-xl border p-3 text-left transition cursor-pointer"
              :class="
                qqPresetMode === 'napcat'
                  ? 'border-[#336699] bg-[#336699]/[0.05] ring-1 ring-[#336699]/20'
                  : 'border-slate-200 bg-white hover:border-slate-300'
              "
              @click="selectQqPreset('napcat')"
            >
              <div class="flex items-center justify-between gap-1">
                <span class="font-semibold text-slate-900">NapCat / OneBot 本地免配</span>
                <span class="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-medium text-slate-600">本机</span>
              </div>
              <p class="mt-1 text-[11px] text-slate-500">
                一键自动填充本机 3000 端口地址，只需填一个 QQ 号或群号即可直接发送。
              </p>
            </button>
          </div>

          <!-- 预设 A：QQ 官方机器人（OpenClaw 同款） -->
          <div v-if="qqPresetMode === 'official'" class="space-y-3 rounded-xl border border-slate-200 bg-slate-50/60 p-3.5">
            <div class="text-[11px] text-slate-600">
              在 QQ 开放平台扫码创建官方机器人后，直接复制 <code class="font-mono">AppID:AppSecret</code> 粘贴到下方即可自动拆分识别。
            </div>

            <div>
              <label class="mb-1 block font-medium text-slate-700">
                一行快速粘贴（支持 <code class="font-mono">AppID:AppSecret</code> 自动拆分）
              </label>
              <input
                v-model="qqCombinedCredential"
                type="text"
                placeholder="粘贴 AppID:AppSecret，或分别填写下方两项"
                class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs text-slate-800 focus:border-[#336699] focus:outline-none"
                @input="handleCombinedQqPaste"
              />
            </div>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label class="mb-1 block font-medium text-slate-700">AppID</label>
                <input
                  v-model="qqConfig.targetId"
                  type="text"
                  placeholder="例如 1020xxxx"
                  class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs text-slate-800"
                  @input="applyOfficialQqDefaults"
                />
              </div>
              <div>
                <label class="mb-1 block font-medium text-slate-700">AppSecret</label>
                <input
                  v-model="qqConfig.accessToken"
                  type="password"
                  placeholder="复制的 AppSecret"
                  class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs text-slate-800"
                  @input="applyOfficialQqDefaults"
                />
              </div>
            </div>
          </div>

          <!-- 预设 B：NapCat / OneBot 本地免配 -->
          <div v-else class="space-y-3 rounded-xl border border-slate-200 bg-slate-50/60 p-3.5">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <button
                  type="button"
                  class="rounded-md px-2.5 py-1 text-[11px] font-medium border cursor-pointer"
                  :class="
                    qqConfig.channelType === 'qq_onebot_private'
                      ? 'border-[#336699] bg-[#336699] text-white'
                      : 'border-slate-200 bg-white text-slate-700'
                  "
                  @click="applyNapcatPreset('qq_onebot_private')"
                >
                  私聊模式
                </button>
                <button
                  type="button"
                  class="rounded-md px-2.5 py-1 text-[11px] font-medium border cursor-pointer"
                  :class="
                    qqConfig.channelType === 'qq_onebot_group'
                      ? 'border-[#336699] bg-[#336699] text-white'
                      : 'border-slate-200 bg-white text-slate-700'
                  "
                  @click="applyNapcatPreset('qq_onebot_group')"
                >
                  群聊模式
                </button>
              </div>
              <span class="text-[11px] text-slate-500">已自动填入本机 3000 端口</span>
            </div>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label class="mb-1 block font-medium text-slate-700">
                  {{ qqConfig.channelType === 'qq_onebot_group' ? '目标 QQ 群号' : '目标 QQ 号' }}
                </label>
                <input
                  v-model="qqConfig.targetId"
                  type="text"
                  placeholder="纯数字 QQ 号或群号"
                  class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs text-slate-800"
                  @input="autoEnableOnInput(qqConfig)"
                />
              </div>
              <div>
                <label class="mb-1 block font-medium text-slate-700">默认绑定项目（可选）</label>
                <select
                  v-model="qqConfig.defaultProjectId"
                  class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800"
                >
                  <option value="">自由对话（未绑定项目）</option>
                  <option v-for="p in projects" :key="p.id" :value="p.id">{{ p.name }}</option>
                </select>
              </div>
            </div>
          </div>

          <!-- 折叠高级配置：自定义地址 / 双向回调 / Token -->
          <details class="rounded-xl border border-slate-200 bg-slate-50/60 px-3.5 py-2.5">
            <summary class="cursor-pointer select-none font-medium text-slate-600 hover:text-slate-900">
              高级配置（自定义 API 地址 / 双向回调 / Access Token）
            </summary>
            <div class="mt-3 space-y-3 border-t border-slate-200/80 pt-3">
              <div>
                <div class="mb-1 font-medium text-slate-700">本机入站上报地址（配置到 NapCat / QQ 回调）</div>
                <div class="flex items-center gap-2">
                  <code class="flex-1 truncate rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-700">
                    {{ qqInboundUrl }}
                  </code>
                  <button
                    type="button"
                    class="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-[11px] font-medium text-slate-700 hover:bg-slate-100 cursor-pointer"
                    @click="copyText(qqInboundUrl)"
                  >
                    复制
                  </button>
                </div>
              </div>
              <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                  <label class="mb-1 block font-medium text-slate-700">出站 API 地址</label>
                  <input
                    v-model="qqConfig.webhookUrl"
                    type="text"
                    placeholder="本地 OneBot / QQ API 地址"
                    class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 font-mono text-xs text-slate-800"
                  />
                </div>
                <div>
                  <label class="mb-1 block font-medium text-slate-700">Access Token / AppSecret</label>
                  <input
                    v-model="qqConfig.accessToken"
                    type="password"
                    placeholder="可选"
                    class="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs text-slate-800"
                  />
                </div>
              </div>
            </div>
          </details>

          <div class="flex items-center justify-between pt-1">
            <label class="flex items-center gap-2 text-slate-700 cursor-pointer">
              <input v-model="qqConfig.enabled" type="checkbox" class="rounded" />
              <span>启用 QQ 机器人通道</span>
            </label>
            <div class="flex items-center gap-2">
              <button
                type="button"
                class="rounded-lg border border-slate-200 bg-white px-3.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:opacity-50 cursor-pointer"
                :disabled="testingChannel === 'qq'"
                @click="testChannel(qqConfig)"
              >
                {{ testingChannel === 'qq' ? '测试中…' : '测试连接' }}
              </button>
              <button
                type="button"
                class="rounded-lg bg-[#336699] px-4 py-1.5 text-xs font-medium text-white hover:bg-[#2a5580] cursor-pointer"
                @click="saveConfigs"
              >
                保存配置
              </button>
            </div>
          </div>
        </div>
      </el-tab-pane>

      <!-- Tab 3: 命令调试 & 日志 -->
      <el-tab-pane label="命令调试 & 日志" name="simulator">
        <div class="space-y-3 text-xs">
          <div class="rounded-xl border border-slate-200 bg-slate-50 p-3">
            <div class="font-semibold text-slate-800">支持在微信 / QQ 中使用的快捷命令</div>
            <div class="mt-1.5 flex flex-wrap gap-1.5 font-mono text-[11px]">
              <button
                v-for="cmd in quickCommands"
                :key="cmd"
                type="button"
                class="rounded-md border border-slate-200 bg-white px-2 py-0.5 text-slate-700 hover:border-[#336699] hover:text-[#336699] cursor-pointer"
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
              <option value="wechat">模拟微信</option>
              <option value="qq">模拟 QQ</option>
            </select>
            <input
              v-model="simInput"
              type="text"
              placeholder="输入命令（/projects、/project 1、/new）或提问…"
              class="flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-xs text-slate-800 focus:border-[#336699] focus:outline-none"
              @keyup.enter="runSimulatedCommand(simInput)"
            />
            <button
              type="button"
              class="rounded-lg bg-[#336699] px-3 py-1.5 text-xs font-medium text-white hover:bg-[#2a5580] disabled:opacity-50 cursor-pointer"
              :disabled="simSending"
              @click="runSimulatedCommand(simInput)"
            >
              {{ simSending ? '回复中…' : '模拟发送' }}
            </button>
          </div>

          <div class="max-h-56 space-y-1.5 overflow-y-auto rounded-xl border border-slate-200 bg-white p-2.5">
            <div v-if="logs.length === 0" class="py-6 text-center text-slate-400">
              暂无交互记录，点击上方快捷命令即可测试项目与会话切换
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

const LOCAL_PROTO = 'http://';
const SECURE_PROTO = 'https://';
const NAPCAT_BASE = `${LOCAL_PROTO}127.0.0.1:3000`;
const NAPCAT_PRIVATE_URL = `${NAPCAT_BASE}/send_private_msg`;
const NAPCAT_GROUP_URL = `${NAPCAT_BASE}/send_group_msg`;
const QQ_OFFICIAL_API_URL = `${SECURE_PROTO}api.sgroup.qq.com`;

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
const baseUrl = ref(`${LOCAL_PROTO}127.0.0.1:19420`);
const webServerRunning = ref(false);
const testingChannel = ref<string | null>(null);
const simPlatform = ref<'wechat' | 'qq'>('wechat');
const simInput = ref('');
const simSending = ref(false);
const qqPresetMode = ref<'official' | 'napcat'>('official');
const qqCombinedCredential = ref('');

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
      name: 'QQ 机器人',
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

function autoEnableOnInput(cfg: ImChannelConfig) {
  if (cfg.webhookUrl.trim() || cfg.targetId.trim()) {
    cfg.enabled = true;
  }
}

function selectQqPreset(mode: 'official' | 'napcat') {
  qqPresetMode.value = mode;
  if (mode === 'official') {
    applyOfficialQqDefaults();
  } else {
    applyNapcatPreset(qqConfig.value.channelType === 'qq_onebot_group' ? 'qq_onebot_group' : 'qq_onebot_private');
  }
}

function applyOfficialQqDefaults() {
  if (!qqConfig.value.webhookUrl.trim() || qqConfig.value.webhookUrl.includes('127.0.0.1:3000')) {
    qqConfig.value.webhookUrl = QQ_OFFICIAL_API_URL;
  }
  if (qqConfig.value.targetId.trim() && qqConfig.value.accessToken.trim()) {
    qqConfig.value.enabled = true;
  }
}

function handleCombinedQqPaste() {
  const raw = qqCombinedCredential.value.trim();
  if (!raw.includes(':')) return;
  const [appId, ...rest] = raw.split(':');
  const secret = rest.join(':').trim();
  if (appId.trim() && secret) {
    qqConfig.value.targetId = appId.trim();
    qqConfig.value.accessToken = secret;
    applyOfficialQqDefaults();
    ElMessage.success('已自动识别并填入 AppID 与 AppSecret');
  }
}

function applyNapcatPreset(channelType: 'qq_onebot_private' | 'qq_onebot_group') {
  qqConfig.value.channelType = channelType;
  qqConfig.value.webhookUrl =
    channelType === 'qq_onebot_group' ? NAPCAT_GROUP_URL : NAPCAT_PRIVATE_URL;
  qqConfig.value.enabled = true;
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    ElMessage.success('已复制回调地址');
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
    ElMessage.warning('请先填写 Webhook / API 地址或选择一键预设');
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
      senderId: 'ls-agent',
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
      sessionId: props.activeSessionId || 'im-sim',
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
      senderId: 'ls-agent',
      projectId: props.activeProjectId,
      sessionId: props.activeSessionId,
      text: reply?.trim() || 'AI 未返回内容，请检查当前模型配置。',
    });
  } catch (err) {
    logs.value = appendImLog({
      channel: simPlatform.value,
      direction: 'outbound',
      senderId: 'ls-agent',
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
    webServerRunning.value = Boolean(st.running);
    if (st.lanUrl) {
      baseUrl.value = st.lanUrl;
    } else if (st.localUrl) {
      baseUrl.value = st.localUrl;
    }
  } catch {
    // keep default
  }
}

onMounted(() => {
  void refreshServerUrl();
  if (qqConfig.value.webhookUrl.includes('127.0.0.1:3000')) {
    qqPresetMode.value = 'napcat';
  }
});

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      void refreshServerUrl();
      logs.value = loadImLogs();
    }
  },
);
</script>
