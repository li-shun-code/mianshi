<template>
  <el-drawer
    :model-value="modelValue"
    title="内置浏览器 · 实时预览与真实自动化测试"
    size="780px"
    destroy-on-close
    @update:model-value="emit('update:modelValue', $event)"
  >
    <div class="flex h-full flex-col gap-3">
      <!-- 地址栏与视口切换 -->
      <div class="rounded-xl border border-slate-200 bg-slate-50 p-2.5">
        <div class="flex flex-wrap items-center gap-2">
          <input
            v-model="urlInput"
            type="text"
            placeholder="输入要访问或实测的地址，例如：localhost:5173 或 https://example.com"
            class="min-w-[220px] flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs text-slate-800 focus:border-[#336699] focus:outline-none"
            @keyup.enter="handleNavigateAndFetch"
          />
          <button
            class="rounded-lg bg-[#336699] px-3 py-1.5 text-xs font-medium text-white transition hover:bg-[#2a5580] disabled:opacity-50"
            :disabled="fetching"
            @click="handleNavigateAndFetch"
          >
            {{ fetching ? '加载中…' : '访问并探测' }}
          </button>
          <button
            class="rounded-lg border border-[#336699]/40 bg-white px-3 py-1.5 text-xs font-medium text-[#336699] transition hover:bg-[#336699]/5 disabled:opacity-50"
            :disabled="runningTest"
            @click="handleRunAutomation"
          >
            {{ runningTest ? '测试执行中…' : '执行自动化测试' }}
          </button>
        </div>

        <!-- 快捷书签与视口切换 -->
        <div class="mt-2 flex flex-wrap items-center justify-between gap-2 text-[11px]">
          <div class="flex flex-wrap items-center gap-1.5">
            <button
              v-for="bm in browserState.bookmarks"
              :key="bm.url"
              class="rounded-md border border-slate-200 bg-white px-2 py-0.5 text-slate-600 transition hover:border-[#336699] hover:text-[#336699]"
              @click="openBookmark(bm.url)"
            >
              {{ bm.label }}
            </button>
          </div>
          <div class="flex items-center gap-1 rounded-lg border border-slate-200 bg-white p-0.5">
            <button
              v-for="vp in viewports"
              :key="vp.id"
              class="rounded px-2 py-0.5 text-[11px] transition"
              :class="activeViewport === vp.id ? 'bg-[#336699] text-white' : 'text-slate-600 hover:bg-slate-100'"
              @click="activeViewport = vp.id"
            >
              {{ vp.label }}
            </button>
          </div>
        </div>
      </div>

      <el-tabs v-model="activeTab" class="flex-1">
        <!-- Tab 1: 实时交互预览 -->
        <el-tab-pane label="实时预览 (WebView)" name="preview">
          <div class="flex flex-col gap-2">
            <div
              v-if="chromeStatus"
              class="flex flex-wrap items-center justify-between gap-2 rounded-lg border px-2.5 py-1.5 text-[11px]"
              :class="chromeStatus.detected ? 'border-emerald-200 bg-emerald-50/60 text-emerald-800' : 'border-amber-200 bg-amber-50/70 text-amber-800'"
            >
              <span class="font-medium">
                {{ chromeStatus.detected ? '本机 Chrome Headless 已就绪' : '未检测到本机 Chrome · 已自动降级为纯 HTTP 模式' }}
              </span>
              <span class="truncate text-[10.5px] opacity-85">{{ chromeStatus.installHint }}</span>
            </div>

            <div class="flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-500">
              <span class="truncate">当前地址：<span class="font-mono text-slate-700">{{ activeUrl || '未加载' }}</span></span>
              <div class="flex items-center gap-2">
                <span v-if="fetchResult">
                  HTTP {{ fetchResult.status }} · {{ fetchResult.elapsedMs }}ms
                </span>
                <div class="flex items-center rounded-lg border border-slate-200 bg-white p-0.5">
                  <button
                    type="button"
                    class="rounded px-2 py-0.5 text-[10.5px] transition cursor-pointer"
                    :class="previewMode === 'iframe' ? 'bg-[#336699] text-white' : 'text-slate-600 hover:bg-slate-100'"
                    @click="previewMode = 'iframe'"
                  >
                    实时 iframe
                  </button>
                  <button
                    type="button"
                    class="rounded px-2 py-0.5 text-[10.5px] transition cursor-pointer"
                    :class="previewMode === 'readable' ? 'bg-[#336699] text-white' : 'text-slate-600 hover:bg-slate-100'"
                    @click="previewMode = 'readable'"
                  >
                    可读快照预览
                  </button>
                </div>
              </div>
            </div>

            <div v-if="previewMode === 'iframe'" class="flex justify-center overflow-auto rounded-xl border border-slate-200 bg-slate-100 p-2">
              <iframe
                v-if="activeUrl"
                :key="iframeKey"
                :src="activeUrl"
                :style="{ width: viewportWidth, height: '480px' }"
                class="rounded-lg border border-slate-200 bg-white shadow-sm transition-all"
                sandbox="allow-scripts allow-same-origin allow-forms allow-popups"
              />
              <div v-else class="py-16 text-xs text-slate-400">输入网址后点击「访问并探测」即可预览</div>
            </div>

            <div v-else class="rounded-xl border border-slate-200 bg-white p-3.5 space-y-2.5 max-h-[490px] overflow-auto">
              <template v-if="fetchResult">
                <div class="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 pb-2">
                  <div class="text-sm font-semibold text-slate-800">{{ fetchResult.title || fetchResult.finalUrl }}</div>
                  <span class="rounded bg-slate-100 px-2 py-0.5 font-mono text-[10.5px] text-slate-600">HTTP {{ fetchResult.status }}</span>
                </div>
                <div v-if="fetchResult.error" class="rounded-lg border border-rose-200 bg-rose-50 p-2 text-xs text-rose-700">
                  {{ fetchResult.error }}
                </div>
                <pre class="whitespace-pre-wrap font-sans text-xs leading-6 text-slate-700">{{ fetchResult.textSnippet || '（未提取到页面正文）' }}</pre>
                <div v-if="fetchResult.links.length > 0" class="pt-2 border-t border-slate-100 space-y-1">
                  <div class="text-[11px] font-medium text-slate-600">页面快捷链接（{{ fetchResult.links.length }}）</div>
                  <div class="flex flex-wrap gap-1.5">
                    <button
                      v-for="(lk, idx) in fetchResult.links.slice(0, 12)"
                      :key="idx"
                      type="button"
                      class="rounded border border-slate-200 bg-slate-50 px-2 py-0.5 text-[11px] text-[#336699] hover:border-[#336699] cursor-pointer truncate max-w-[240px]"
                      @click="openBookmark(lk.href)"
                    >
                      {{ lk.text || lk.href }}
                    </button>
                  </div>
                </div>
              </template>
              <div v-else class="py-16 text-center text-xs text-slate-400">
                点击「访问并探测」后即可在此查看突破 iframe 限制的可读快照预览
              </div>
            </div>
            <p class="text-[11px] text-slate-500">
              注：若目标站点设置了 X-Frame-Options / CSP 禁止嵌入，请直接切换至「真实探测结果」或「自动化测试」标签页，后端原生 HTTP 与 Headless Chromium 引擎不受 iframe 限制。
            </p>
          </div>
        </el-tab-pane>

        <!-- Tab 2: 自动化测试用例与真实执行结果 -->
        <el-tab-pane label="自动化测试调用" name="automation">
          <div class="space-y-3">
            <div class="rounded-xl border border-slate-200 bg-slate-50/80 p-3">
              <div class="mb-2 flex items-center justify-between">
                <span class="text-xs font-semibold text-slate-800">测试步骤编排</span>
                <div class="flex items-center gap-1.5">
                  <button
                    class="rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] text-slate-700 hover:bg-slate-100"
                    @click="addStep"
                  >
                    + 添加断言/步骤
                  </button>
                  <button
                    class="rounded-lg bg-[#336699] px-3 py-1 text-[11px] font-medium text-white hover:bg-[#2a5580] disabled:opacity-50"
                    :disabled="runningTest"
                    @click="handleRunAutomation"
                  >
                    {{ runningTest ? '执行中…' : '运行真实测试' }}
                  </button>
                </div>
              </div>

              <div class="space-y-1.5">
                <div
                  v-for="(step, idx) in testSteps"
                  :key="step.id"
                  class="flex flex-wrap items-center gap-2 rounded-lg border border-slate-200 bg-white p-2 text-xs"
                >
                  <span class="w-5 text-center font-mono text-[11px] text-slate-400">{{ idx + 1 }}</span>
                  <select
                    v-model="step.action"
                    class="rounded border border-slate-200 bg-slate-50 px-2 py-1 text-xs text-slate-700 focus:border-[#336699] focus:outline-none"
                  >
                    <option value="http_request">自定义 HTTP 请求</option>
                    <option value="assert_status">断言 HTTP 状态码</option>
                    <option value="assert_text">断言页面包含文本</option>
                    <option value="assert_selector">断言 DOM 选择器存在</option>
                    <option value="extract_text">提取页面正文</option>
                    <option value="wait">等待 (ms)</option>
                    <option value="screenshot">Headless 截图</option>
                  </select>
                  <template v-if="step.action === 'http_request'">
                    <select
                      v-model="step.method"
                      class="rounded border border-slate-200 bg-slate-50 px-2 py-1 font-mono text-xs text-slate-700 focus:border-[#336699] focus:outline-none"
                    >
                      <option value="GET">GET</option>
                      <option value="POST">POST</option>
                      <option value="PUT">PUT</option>
                      <option value="DELETE">DELETE</option>
                    </select>
                    <input
                      v-model="step.value"
                      type="text"
                      placeholder="请求 URL（留空默认复用地址栏）"
                      class="min-w-[140px] flex-1 rounded border border-slate-200 px-2 py-1 font-mono text-xs"
                    />
                    <input
                      v-model="step.body"
                      type="text"
                      placeholder="可选 JSON Body，如 {&quot;key&quot;:&quot;val&quot;}"
                      class="min-w-[150px] flex-1 rounded border border-slate-200 px-2 py-1 font-mono text-xs"
                    />
                  </template>
                  <input
                    v-else-if="step.action === 'assert_selector'"
                    v-model="step.selector"
                    type="text"
                    placeholder="CSS 选择器，如 #app / .btn"
                    class="min-w-[140px] flex-1 rounded border border-slate-200 px-2 py-1 font-mono text-xs"
                  />
                  <input
                    v-else-if="step.action === 'assert_status' || step.action === 'assert_text' || step.action === 'wait'"
                    v-model="step.value"
                    type="text"
                    :placeholder="step.action === 'assert_status' ? '200' : step.action === 'wait' ? '300' : '预期出现的关键词'"
                    class="min-w-[140px] flex-1 rounded border border-slate-200 px-2 py-1 text-xs"
                  />
                  <span v-else class="flex-1 text-[11px] text-slate-400">无需额外参数</span>
                  <button
                    class="rounded px-1.5 py-0.5 text-[11px] text-rose-600 hover:bg-rose-50"
                    @click="removeStep(idx)"
                  >
                    删除
                  </button>
                </div>
              </div>
            </div>

            <!-- 测试执行报告 -->
            <div v-if="automationResult" class="space-y-2.5 rounded-xl border border-slate-200 bg-white p-3.5 text-xs">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex items-center gap-2">
                  <span
                    class="rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
                    :class="automationResult.ok ? 'bg-emerald-50 text-emerald-700' : 'bg-rose-50 text-rose-700'"
                  >
                    {{ automationResult.ok ? 'PASS · 全部通过' : 'FAIL · 存在失败项' }}
                  </span>
                  <span class="text-slate-500">
                    引擎：{{ automationResult.engine }} · HTTP {{ automationResult.status }} · {{ automationResult.elapsedMs }}ms
                  </span>
                </div>
                <button
                  class="rounded-lg border border-[#336699]/30 bg-[#336699]/5 px-2.5 py-1 text-[11px] font-medium text-[#336699] hover:bg-[#336699]/10"
                  @click="sendReportToChat"
                >
                  发送测试报告给 AI 分析
                </button>
              </div>

              <div class="space-y-1.5">
                <div
                  v-for="(s, i) in automationResult.steps"
                  :key="i"
                  class="flex items-start justify-between gap-2 rounded-lg border px-2.5 py-1.5"
                  :class="s.ok ? 'border-emerald-200 bg-emerald-50/40' : 'border-rose-200 bg-rose-50/40'"
                >
                  <div class="min-w-0 flex-1">
                    <div class="font-mono text-[11px] font-semibold text-slate-800">
                      {{ i + 1 }}. {{ s.action }}
                      <span v-if="s.selector" class="text-slate-500">({{ s.selector }})</span>
                      <span v-else-if="s.value" class="text-slate-500">({{ s.value }})</span>
                    </div>
                    <div class="mt-0.5 text-[11px] text-slate-600">{{ s.detail }}</div>
                  </div>
                  <span
                    class="shrink-0 rounded px-1.5 py-0.5 text-[10px] font-bold"
                    :class="s.ok ? 'bg-emerald-100 text-emerald-700' : 'bg-rose-100 text-rose-700'"
                  >
                    {{ s.ok ? 'PASS' : 'FAIL' }}
                  </span>
                </div>
              </div>

              <div v-if="automationResult.screenshotBase64" class="space-y-1">
                <div class="text-[11px] font-medium text-slate-600">Headless Chromium 实测截图：</div>
                <img
                  :src="`data:image/png;base64,${automationResult.screenshotBase64}`"
                  alt="Headless screenshot"
                  class="max-h-64 w-full rounded-lg border border-slate-200 object-contain bg-slate-50"
                />
              </div>
            </div>
          </div>
        </el-tab-pane>

        <!-- Tab 3: 真实 HTTP 响应与 DOM 文本 -->
        <el-tab-pane label="真实探测结果 (DOM/HTTP)" name="inspect">
          <div v-if="!fetchResult" class="py-10 text-center text-xs text-slate-400">
            点击上方「访问并探测」获取真实 HTTP 状态、页面标题、文本摘录与链接清单
          </div>
          <div v-else class="space-y-3 text-xs">
            <div class="grid grid-cols-2 gap-2 rounded-xl border border-slate-200 bg-slate-50 p-3">
              <div><span class="text-slate-500">状态码：</span><strong class="text-slate-800">{{ fetchResult.status }}</strong></div>
              <div><span class="text-slate-500">耗时：</span><strong class="text-slate-800">{{ fetchResult.elapsedMs }} ms</strong></div>
              <div class="col-span-2 truncate"><span class="text-slate-500">标题：</span><strong class="text-slate-800">{{ fetchResult.title || '（无标题）' }}</strong></div>
              <div class="col-span-2 truncate"><span class="text-slate-500">Content-Type：</span><span class="font-mono text-slate-700">{{ fetchResult.contentType || '-' }}</span></div>
            </div>

            <div v-if="fetchResult.error" class="rounded-lg border border-rose-200 bg-rose-50 p-2.5 text-rose-700">
              {{ fetchResult.error }}
            </div>

            <div>
              <div class="mb-1 font-medium text-slate-700">页面提取正文：</div>
              <pre class="max-h-56 overflow-auto whitespace-pre-wrap rounded-xl border border-slate-200 bg-slate-900 p-3 font-mono text-[11px] text-slate-100">{{ fetchResult.textSnippet || '（空）' }}</pre>
            </div>

            <div v-if="fetchResult.links.length > 0">
              <div class="mb-1 font-medium text-slate-700">发现页面链接（{{ fetchResult.links.length }}）：</div>
              <div class="max-h-40 space-y-1 overflow-y-auto rounded-xl border border-slate-200 bg-white p-2">
                <div
                  v-for="(lk, i) in fetchResult.links"
                  :key="i"
                  class="flex items-center justify-between gap-2 rounded px-2 py-1 hover:bg-slate-50"
                >
                  <span class="truncate text-slate-700">{{ lk.text }}</span>
                  <span class="shrink-0 font-mono text-[10px] text-slate-400">{{ lk.href }}</span>
                </div>
              </div>
            </div>
          </div>
        </el-tab-pane>
      </el-tabs>
    </div>
  </el-drawer>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import { tauriApi } from '../api/tauri';
import {
  loadBrowserState,
  normalizeBrowserUrl,
  saveBrowserState,
  type BrowserTestStep,
} from '../utils/builtinBrowserStore';

const props = defineProps<{
  modelValue: boolean;
  initialUrl?: string;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', v: boolean): void;
  (e: 'send-to-chat', markdownSummary: string): void;
}>();

const browserState = ref(loadBrowserState());
const urlInput = ref(browserState.value.lastUrl);
const activeUrl = ref('');
const iframeKey = ref(0);
const activeTab = ref<'preview' | 'automation' | 'inspect'>('preview');
const activeViewport = ref<'desktop' | 'tablet' | 'mobile'>('desktop');
const previewMode = ref<'iframe' | 'readable'>('iframe');
const chromeStatus = ref<{ detected: boolean; executablePath?: string | null; installHint: string } | null>(null);

const viewports = [
  { id: 'desktop' as const, label: '桌面' },
  { id: 'tablet' as const, label: '平板' },
  { id: 'mobile' as const, label: '手机' },
];

const viewportWidth = computed(() => {
  if (activeViewport.value === 'mobile') return '390px';
  if (activeViewport.value === 'tablet') return '720px';
  return '100%';
});

const fetching = ref(false);
const runningTest = ref(false);
const fetchResult = ref<Awaited<ReturnType<typeof tauriApi.browserFetchPage>> | null>(null);
const automationResult = ref<Awaited<ReturnType<typeof tauriApi.browserRunAutomation>> | null>(null);

const testSteps = ref<BrowserTestStep[]>([
  { id: 'st-1', action: 'assert_status', value: '200' },
  { id: 'st-2', action: 'assert_selector', selector: 'body' },
  { id: 'st-3', action: 'extract_text' },
  { id: 'st-4', action: 'screenshot' },
]);

function addStep() {
  testSteps.value.push({
    id: `st-${Date.now()}`,
    action: 'assert_text',
    value: '',
  });
}

function removeStep(idx: number) {
  testSteps.value.splice(idx, 1);
}

function openBookmark(url: string) {
  urlInput.value = url;
  handleNavigateAndFetch();
}

async function handleNavigateAndFetch() {
  const norm = normalizeBrowserUrl(urlInput.value);
  if (!norm.valid) {
    ElMessage.warning(norm.reason || '网址格式无效');
    return;
  }
  urlInput.value = norm.url;
  activeUrl.value = norm.url;
  iframeKey.value += 1;
  browserState.value.lastUrl = norm.url;
  saveBrowserState(browserState.value);

  fetching.value = true;
  try {
    fetchResult.value = await tauriApi.browserFetchPage({ url: norm.url });
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    fetching.value = false;
  }
}

async function handleRunAutomation() {
  const norm = normalizeBrowserUrl(urlInput.value);
  if (!norm.valid) {
    ElMessage.warning(norm.reason || '网址格式无效');
    return;
  }
  activeTab.value = 'automation';
  runningTest.value = true;
  try {
    const res = await tauriApi.browserRunAutomation({
      url: norm.url,
      actions: testSteps.value.map((s) => ({
        action: s.action,
        selector: s.selector,
        value: s.value,
        method: s.action === 'http_request' ? s.method || 'GET' : undefined,
        headers: s.headers,
        body: s.action === 'http_request' ? s.body : undefined,
      })),
      headless: true,
    });
    automationResult.value = res;
    if (res.ok) {
      ElMessage.success(`自动化测试全部通过 (${res.elapsedMs}ms · ${res.engine})`);
    } else {
      ElMessage.warning('自动化测试完成，存在未通过断言，请查看详情');
    }
  } catch (err) {
    ElMessage.error(String(err));
  } finally {
    runningTest.value = false;
  }
}

function sendReportToChat() {
  if (!automationResult.value) return;
  const r = automationResult.value;
  const lines = r.steps.map(
    (s, i) => `${i + 1}. [${s.ok ? 'PASS' : 'FAIL'}] ${s.action}: ${s.detail}`,
  );
  const summary = `【内置浏览器真实测试报告】\n- 测试地址：${r.url}\n- 执行引擎：${r.engine} | HTTP ${r.status} | 耗时 ${r.elapsedMs}ms\n- 总结论：${r.ok ? 'PASS' : 'FAIL'}\n\n步骤结果：\n${lines.join('\n')}\n\n页面正文摘录：\n\`\`\`\n${(r.pageTextSnippet || '').slice(0, 800)}\n\`\`\`\n\n请帮我分析上述实测结果并给出修复或优化建议。`;
  emit('send-to-chat', summary);
  emit('update:modelValue', false);
}

async function refreshChromeStatus() {
  try {
    chromeStatus.value = await tauriApi.browserDetectChrome();
  } catch {
    chromeStatus.value = null;
  }
}

watch(
  () => [props.modelValue, props.initialUrl],
  ([open, initUrl]) => {
    if (open) {
      void refreshChromeStatus();
    }
    if (open && typeof initUrl === 'string' && initUrl.trim()) {
      urlInput.value = initUrl.trim();
      handleNavigateAndFetch();
    }
  },
);
</script>
