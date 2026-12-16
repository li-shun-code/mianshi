<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import { Download, FullScreen, RefreshLeft, ZoomIn, ZoomOut } from '@element-plus/icons-vue';
import { marked } from 'marked';
import mermaid from 'mermaid';
import DOMPurify from 'dompurify';
import { closedVisualFence, isReplyVisualKind, validateVisual, visualBudget, type ReplyVisualIntent, type ReplyVisualKind } from '../utils/replyVisualPolicy';
import hljs from 'highlight.js';
import 'highlight.js/styles/github.css';
import { tauriApi } from '../api/tauri';
import MarkmapBlock from './MarkmapBlock.vue';
import EchartsBlock from './EchartsBlock.vue';
import InteractiveStudyBlock from './InteractiveStudyBlock.vue';

const props = withDefaults(
  defineProps<{
    content: string;
    compact?: boolean;
    headingIdPrefix?: string;
    fontSize?: 'normal' | 'large';
    visualIntent?: ReplyVisualIntent;
    streaming?: boolean;
  }>(),
  {
    compact: false,
    headingIdPrefix: 'md-heading-',
    fontSize: 'normal',
    visualIntent: 'explicit',
    streaming: false,
  },
);

const emit = defineEmits<{
  (e: 'ask-node', prompt: string): void;
}>();

type VisualBlockType = ReplyVisualKind;

interface BlockSegment {
  type: 'markdown' | 'source' | VisualBlockType;
  raw: string;
  html?: string;
  key: string;
}

interface MermaidState {
  svg: string;
  error: string;
  loading: boolean;
}

let mermaidInitialized = false;
let renderSeq = 0;

function ensureMermaidInit() {
  if (mermaidInitialized) return;
  mermaidInitialized = true;
  mermaid.initialize({
    startOnLoad: false,
    securityLevel: 'strict',
    htmlLabels: false,
    maxTextSize: 10000,
    maxEdges: 80,
    theme: 'base',
    themeVariables: {
      primaryColor: '#F1F5F9',
      primaryTextColor: '#1E293B',
      primaryBorderColor: '#336699',
      lineColor: '#64748B',
      secondaryColor: '#F8FAFC',
      tertiaryColor: '#F8FAFC',
      edgeLabelBackground: '#FFFFFF',
      clusterBkg: '#F8FAFC',
      clusterBorder: '#CBD5E1',
      fontFamily: '-apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif',
    },
  });
}

function injectHeadingIds(html: string, counter: { value: number }, prefix: string): string {
  return html.replace(/<h([1-6])(\b[^>]*)>/gi, (_m, level, attrs) => {
    const id = `${prefix}${counter.value++}`;
    const cleaned = String(attrs || '').replace(/\s+id="[^"]*"/gi, '');
    return `<h${level}${cleaned} id="${id}" data-outline-index="${counter.value - 1}">`;
  });
}

function sanitizeMarkdown(markdown: string): string {
  return DOMPurify.sanitize(marked.parse(markdown, { breaks: true }) as string, {
    ALLOWED_TAGS: ['p','br','strong','em','del','s','blockquote','pre','code','hr','ul','ol','li','a','table','thead','tbody','tr','th','td','h1','h2','h3','h4','h5','h6'],
    ALLOWED_ATTR: ['href','title','start','class','align'],
    ALLOWED_URI_REGEXP: /^(?:https?:\/\/|mailto:|#)/i,
    ALLOW_DATA_ATTR: false,
  });
}

function sanitizeSvg(raw: string): string {
  const safe = DOMPurify.sanitize(raw, {
    USE_PROFILES: { svg: true },
    FORBID_TAGS: ['script','style','foreignObject','image','use','a','animate','animateTransform','set','feImage'],
    FORBID_ATTR: ['style','href','xlink:href','src','srcset'],
    ALLOW_DATA_ATTR: false,
    RETURN_DOM_FRAGMENT: true,
  });
  const svg = safe?.querySelector('svg');
  if (!svg) return '';
  for (const el of [svg, ...svg.querySelectorAll('*')]) {
    for (const attr of [...el.attributes]) {
      const value = attr.value.trim();
      const ns = attr.name === 'xmlns' || attr.name === 'xmlns:xlink';
      if (!ns && (/^(?:on|xml:base)/i.test(attr.name) ||
          /(?:https?:|javascript:|vbscript:|data:|file:|^\/\/)/i.test(value) ||
          (/url\s*\(/i.test(value) && !/^url\(#[\w:.-]+\)$/i.test(value)))) el.removeAttribute(attr.name);
    }
  }
  // Since all SVG CSS from the renderer has been stripped, provide local inert styles.
  const sheet = document.createElementNS('http://www.w3.org/2000/svg', 'style');
  sheet.textContent = '.node rect,.node circle,.node polygon,.node path,.actor,.labelBox,.cluster rect{fill:#f1f5f9;stroke:#52647a}.flowchart-link,.messageLine0,.messageLine1,.actor-line,.transition,.relationshipLine,.edge-thickness-normal,.edge-thickness-thick{fill:none;stroke:#52647a}.arrowMarkerPath,.marker,.arrowheadPath{fill:#52647a;stroke:#52647a} text{fill:#172638;font-family:system-ui,sans-serif;font-size:14px}';
  svg.prepend(sheet);
  return new XMLSerializer().serializeToString(svg);
}

function parseSegments(src: string): BlockSegment[] {
  const out: BlockSegment[] = [];
  const headingCounter = { value: 0 };
  const suppressed: string[] = [];
  let pending = '';
  let shown = 0;
  const budget = visualBudget(props.visualIntent);
  const flushMarkdown = () => {
    if (!pending.trim()) { pending = ''; return; }
    out.push({ type: 'markdown', raw: pending,
      html: injectHeadingIds(sanitizeMarkdown(pending), headingCounter, props.headingIdPrefix),
      key: 'md_' + out.length });
    pending = '';
  };

  // Only top-level Markdown code tokens are candidates. A nested example or a larger
  // outer code fence containing Mermaid must remain normal, copyable source.
  for (const token of marked.lexer(src)) {
    const kind = token.type === 'code' ? (token.lang || '').trim().toLowerCase() : '';
    if (token.type === 'code' && kind === 'visual_source') {
      suppressed.push(token.text);
      pending += '\n\n';
      continue;
    }
    if (token.type !== 'code' || !isReplyVisualKind(kind) || props.visualIntent === 'source') {
      pending += token.raw;
      continue;
    }
    const closed = closedVisualFence(token.raw, kind);
    if (!closed && props.streaming) continue;
    if (!closed || shown >= budget || !validateVisual(kind, token.text.trim())) {
      suppressed.push(token.raw.trimEnd());
      pending += '\n\n';
      continue;
    }
    flushMarkdown();
    out.push({ type: kind, raw: token.text.trim(), key: kind + '_' + out.length });
    shown++;
  }
  flushMarkdown();
  if (suppressed.length) out.push({type: 'source', raw: suppressed.join('\n\n'), key: 'visual_source'});
  return out;
}

const segments = ref<BlockSegment[]>([]);
const diagramStates = ref<Record<string, MermaidState>>({});
const containerRef = ref<HTMLElement | null>(null);
const expandedMermaidKeys = ref<Record<string, boolean>>({});
const tallMermaidKeys = ref<Record<string, boolean>>({});
const selectedMermaidNodes = ref<Record<string, string>>({});

// 放大查看弹窗状态（矢量清晰缩放 + 拖拽平移 + 滚轮缩放）
const zoomVisible = ref(false);
const zoomSvgRaw = ref('');
const zoomTitle = ref('图表预览');
const zoomScale = ref(100);
const zoomBaseWidth = ref(960);
const zoomNaturalRatio = ref(0.6);
const zoomViewportRef = ref<HTMLElement | null>(null);
const isPanning = ref(false);
const panStart = ref({ x: 0, y: 0, scrollLeft: 0, scrollTop: 0 });
const zoomOptions = [75, 100, 150, 200, 300];

const proseSizeClass = computed(() => {
  if (props.compact) return 'mmd-prose-compact text-[13px]';
  return props.fontSize === 'large'
    ? 'mmd-prose-doc mmd-prose-large text-[16px]'
    : 'mmd-prose-doc text-[14.5px]';
});

function extractSvgDimensions(svg: string): { width: number; height: number } {
  const vb = svg.match(/viewBox=["']\s*([-\d.]+)[\s,]+([-\d.]+)[\s,]+([-\d.]+)[\s,]+([-\d.]+)\s*["']/i);
  if (vb) {
    const w = parseFloat(vb[3]);
    const h = parseFloat(vb[4]);
    if (w > 0 && h > 0) return { width: w, height: h };
  }
  const wm = svg.match(/\bwidth=["']([\d.]+)(?:px)?["']/i);
  const hm = svg.match(/\bheight=["']([\d.]+)(?:px)?["']/i);
  const w = wm ? parseFloat(wm[1]) : 960;
  const h = hm ? parseFloat(hm[1]) : 540;
  return { width: w > 0 ? w : 960, height: h > 0 ? h : 540 };
}

function prepareZoomSvg(svg: string): string {
  return svg.replace(/<svg\b([^>]*)>/i, (_full, attrs: string) => {
    const cleaned = attrs
      .replace(/\bstyle="[^"]*"/gi, '')
      .replace(/\bstyle='[^']*'/gi, '')
      .replace(/\bwidth="[^"]*"/gi, '')
      .replace(/\bheight="[^"]*"/gi, '')
      .replace(/\bpreserveAspectRatio="[^"]*"/gi, '')
      .replace(/\bpreserveAspectRatio='[^']*'/gi, '');
    return `<svg${cleaned} preserveAspectRatio="xMidYMid meet" width="100%" height="100%" style="display:block;width:100%;height:100%;max-width:none;">`;
  });
}

const zoomSvgDisplay = computed(() => (zoomSvgRaw.value ? prepareZoomSvg(zoomSvgRaw.value) : ''));

const zoomCanvasStyle = computed(() => {
  const w = Math.round((zoomBaseWidth.value * zoomScale.value) / 100);
  const h = Math.round(w * zoomNaturalRatio.value);
  return {
    width: `${w}px`,
    height: `${h}px`,
    minWidth: `${w}px`,
    minHeight: `${h}px`,
  };
});

function setZoomScale(next: number) {
  zoomScale.value = Math.max(50, Math.min(400, Math.round(next)));
}

function fitZoomToViewport() {
  const vp = zoomViewportRef.value;
  if (!vp) {
    zoomScale.value = 100;
    return;
  }
  const availW = Math.max(360, vp.clientWidth - 48);
  const availH = Math.max(260, vp.clientHeight - 48);
  const scaleByW = (availW / zoomBaseWidth.value) * 100;
  const scaleByH = (availH / (zoomBaseWidth.value * zoomNaturalRatio.value)) * 100;
  const best = Math.min(scaleByW, scaleByH);
  const chosen = best < 80 && scaleByW >= 90 ? scaleByW : best;
  setZoomScale(Math.max(85, Math.min(220, chosen)));
}

function handleZoomWheel(e: WheelEvent) {
  if (!e.ctrlKey && !e.metaKey) return;
  e.preventDefault();
  const delta = e.deltaY < 0 ? 15 : -15;
  setZoomScale(zoomScale.value + delta);
}

function startPan(e: MouseEvent) {
  const vp = zoomViewportRef.value;
  if (!vp) return;
  isPanning.value = true;
  panStart.value = {
    x: e.clientX,
    y: e.clientY,
    scrollLeft: vp.scrollLeft,
    scrollTop: vp.scrollTop,
  };
}

function onPanMove(e: MouseEvent) {
  if (!isPanning.value || !zoomViewportRef.value) return;
  const dx = e.clientX - panStart.value.x;
  const dy = e.clientY - panStart.value.y;
  zoomViewportRef.value.scrollLeft = panStart.value.scrollLeft - dx;
  zoomViewportRef.value.scrollTop = panStart.value.scrollTop - dy;
}

function stopPan() {
  isPanning.value = false;
}

function detectDiagramTitle(code: string): string {
  const first = (code.trim().split('\n')[0] || '').trim().toLowerCase();
  if (first.startsWith('erdiagram')) return '业务表 ER 关系图';
  if (first.startsWith('sequencediagram')) return '业务时序图';
  if (first.startsWith('flowchart') || first.startsWith('graph')) return '业务流程图';
  if (first.startsWith('statediagram')) return '状态机流转图';
  if (first.startsWith('classdiagram')) return '类图 / 领域模型';
  return 'Mermaid 图表';
}

function toggleMermaidExpand(key: string) {
  expandedMermaidKeys.value = {
    ...expandedMermaidKeys.value,
    [key]: !expandedMermaidKeys.value[key],
  };
}

function handleMermaidClick(seg: BlockSegment, event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (target) {
    const nodeEl = target.closest(
      '.node, .actor, .entityBox, .cluster-label, .nodeLabel, .edgeLabel, g[id*="flowchart"], g[id*="entity"]',
    ) as HTMLElement | null;
    const rawLabel = (nodeEl?.textContent || '').replace(/\s+/g, ' ').trim();
    if (rawLabel && rawLabel.length <= 80) {
      selectedMermaidNodes.value = {
        ...selectedMermaidNodes.value,
        [seg.key]: rawLabel,
      };
      return;
    }
  }
  openZoom(seg);
}

function clearSelectedMermaidNode(key: string) {
  const next = { ...selectedMermaidNodes.value };
  delete next[key];
  selectedMermaidNodes.value = next;
}

async function copyNodeLabel(label: string) {
  try {
    await navigator.clipboard.writeText(label);
    ElMessage.success(`已复制节点：${label}`);
  } catch {
    ElMessage.warning('复制失败，请手动复制');
  }
}

function askAboutMermaidNode(seg: BlockSegment, label: string) {
  const title = detectDiagramTitle(seg.raw);
  emit(
    'ask-node',
    `在「${title}」中，请结合当前项目或源码深入讲解节点「${label}」的职责、上下游交互以及关键实现细节。`,
  );
}

function decorateOverflowBlocks() {
  const root = containerRef.value;
  if (!root) return;

  // 0) 使用 highlight.js 对代码块进行语法高亮
  root.querySelectorAll<HTMLElement>('.mmd-prose pre code').forEach((codeEl) => {
    if (codeEl.dataset.hljsDone === '1') return;
    try {
      hljs.highlightElement(codeEl);
      codeEl.dataset.hljsDone = '1';
    } catch {
      // ignore highlight errors on unknown languages
    }
  });

  // 1) 超长代码块（> 320px）限高折叠 + 一键复制 + 展开全部/收起
  const preNodes = root.querySelectorAll<HTMLPreElement>('.mmd-prose pre');
  preNodes.forEach((pre) => {
    if (pre.closest('.mmd-collapsible-pre')) return;
    if (pre.scrollHeight <= 320) return;
    const parent = pre.parentNode;
    if (!parent) return;

    const wrapper = document.createElement('div');
    wrapper.className = 'mmd-collapsible-pre mmd-collapsed';

    const copyBtn = document.createElement('button');
    copyBtn.type = 'button';
    copyBtn.className = 'mmd-block-copy-btn';
    copyBtn.textContent = '复制代码';
    copyBtn.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(pre.innerText || '');
        copyBtn.textContent = '已复制';
        window.setTimeout(() => {
          copyBtn.textContent = '复制代码';
        }, 1400);
      } catch {
        ElMessage.warning('复制失败，请手动选中复制');
      }
    });

    const footer = document.createElement('div');
    footer.className = 'mmd-block-footer';
    const toggleBtn = document.createElement('button');
    toggleBtn.type = 'button';
    toggleBtn.className = 'mmd-block-toggle-btn';
    toggleBtn.textContent = '展开全部';
    toggleBtn.addEventListener('click', () => {
      const collapsed = wrapper.classList.toggle('mmd-collapsed');
      toggleBtn.textContent = collapsed ? '展开全部' : '收起';
    });
    footer.appendChild(toggleBtn);

    parent.insertBefore(wrapper, pre);
    wrapper.appendChild(copyBtn);
    wrapper.appendChild(pre);
    wrapper.appendChild(footer);
  });

  // 2) 超长表格（> 360px）限高折叠 + 展开全部/收起
  const tableNodes = root.querySelectorAll<HTMLTableElement>('.mmd-prose table');
  tableNodes.forEach((table) => {
    if (table.closest('.mmd-collapsible-table')) return;
    if (table.scrollHeight <= 360) return;
    const parent = table.parentNode;
    if (!parent) return;

    const wrapper = document.createElement('div');
    wrapper.className = 'mmd-collapsible-table mmd-collapsed';

    const scroller = document.createElement('div');
    scroller.className = 'mmd-table-scroller';

    const footer = document.createElement('div');
    footer.className = 'mmd-block-footer';
    const toggleBtn = document.createElement('button');
    toggleBtn.type = 'button';
    toggleBtn.className = 'mmd-block-toggle-btn';
    toggleBtn.textContent = '展开全部';
    toggleBtn.addEventListener('click', () => {
      const collapsed = wrapper.classList.toggle('mmd-collapsed');
      toggleBtn.textContent = collapsed ? '展开全部' : '收起';
    });
    footer.appendChild(toggleBtn);

    parent.insertBefore(wrapper, table);
    scroller.appendChild(table);
    wrapper.appendChild(scroller);
    wrapper.appendChild(footer);
  });

  // 3) 测量超高 Mermaid 图表（正文 > 420px / 紧凑模式 > 300px）
  const mmdThreshold = props.compact ? 300 : 420;
  const nextTall: Record<string, boolean> = {};
  root.querySelectorAll<HTMLElement>('[data-mmd-key]').forEach((el) => {
    const key = el.getAttribute('data-mmd-key') || '';
    if (!key) return;
    if (el.scrollHeight > mmdThreshold) {
      nextTall[key] = true;
    }
  });
  tallMermaidKeys.value = nextTall;
}

let renderGeneration = 0;
async function renderAllMermaid() {
  const generation = ++renderGeneration;
  const parsed = parseSegments(props.content);
  segments.value = parsed;
  const nextStates: Record<string, MermaidState> = {};
  for (const seg of parsed) {
    if (seg.type === 'mermaid') {
      nextStates[seg.key] = { svg: '', error: '', loading: true };
    }
  }
  diagramStates.value = nextStates;

  await nextTick();
  decorateOverflowBlocks();

  const mermaidSegments = parsed.filter((s) => s.type === 'mermaid');
  if (!mermaidSegments.length) return;

  ensureMermaidInit();
  await nextTick();

  for (const seg of mermaidSegments) {
    if (generation !== renderGeneration) return;
    const id = `mmd_svg_${Date.now().toString(36)}_${++renderSeq}`;
    try {
      const diagram = await mermaid.render(id, seg.raw);
      if (generation !== renderGeneration) return;
      const svg = sanitizeSvg(diagram.svg);
      if (!svg) throw new Error('未生成有效 SVG');
      diagramStates.value = {
        ...diagramStates.value,
        [seg.key]: { svg, error: '', loading: false },
      };
    } catch (err) {
      const orphan = document.getElementById(`d${id}`);
      if (orphan) orphan.remove();
      if (generation !== renderGeneration) return;
      diagramStates.value = {
        ...diagramStates.value,
        [seg.key]: {
          svg: '',
          error: err instanceof Error ? err.message : String(err),
          loading: false,
        },
      };
    }
  }

  await nextTick();
  decorateOverflowBlocks();
}

function openZoom(seg: BlockSegment) {
  const state = diagramStates.value[seg.key];
  if (!state?.svg) return;
  zoomSvgRaw.value = state.svg;
  zoomTitle.value = detectDiagramTitle(seg.raw);
  const dim = extractSvgDimensions(state.svg);
  zoomBaseWidth.value = Math.max(dim.width, 1040);
  zoomNaturalRatio.value = Math.max(0.15, Math.min(3.0, dim.height / dim.width));
  zoomScale.value = 100;
  zoomVisible.value = true;
  void nextTick(() => {
    window.setTimeout(() => fitZoomToViewport(), 40);
  });
}

async function downloadSvg(svgContent: string, title = 'diagram') {
  if (!svgContent) return;
  const safeName = `${title.replace(/[\\/:*?"<>|\s]+/g, '_')}_${Date.now().toString(36)}.svg`;
  try {
    const picked = await tauriApi.pickSavePath(safeName, 'svg');
    if (picked) {
      await tauriApi.saveTextFile(picked, svgContent);
      ElMessage.success(`SVG 已保存：${picked}`);
      return;
    }
  } catch {
    // 浏览器环境降级为 Blob 下载
  }
  try {
    const blob = new Blob([svgContent], { type: 'image/svg+xml;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = safeName;
    a.click();
    URL.revokeObjectURL(url);
    ElMessage.success('已开始下载 SVG');
  } catch (err) {
    ElMessage.error(`导出 SVG 失败：${String(err)}`);
  }
}

watch(() => [props.content, props.visualIntent, props.streaming], () => {
  void renderAllMermaid();
});

onMounted(() => {
  void renderAllMermaid();
});
</script>

<template>
  <div ref="containerRef" class="mmd-container space-y-4">
    <template v-for="seg in segments" :key="seg.key">
      <div
        v-if="seg.type === 'markdown'"
        class="mmd-prose md-body prose prose-slate max-w-none text-slate-800"
        :class="proseSizeClass"
        v-html="seg.html"
      />

      <details v-else-if="seg.type === 'source'" class="text-xs text-slate-500" data-visual-source>
        <summary class="cursor-pointer">图表未预览 · 查看源码</summary>
        <pre class="mt-2 whitespace-pre-wrap break-words select-text">{{ seg.raw }}</pre>
      </details>

      <MarkmapBlock
        v-else-if="seg.type === 'markmap'"
        :code="seg.raw"
        :height-px="compact ? 300 : 400"
      />

      <EchartsBlock
        v-else-if="seg.type === 'echarts'"
        :code="seg.raw"
        :height-px="compact ? 280 : 360"
      />

      <InteractiveStudyBlock
        v-else-if="seg.type === 'study_steps' || seg.type === 'study_quiz'"
        :kind="seg.type"
        :code="seg.raw"
        @ask-node="(prompt) => emit('ask-node', prompt)"
      />

      <div
        v-else
        class="rounded-xl border border-slate-200 bg-white overflow-hidden shadow-2xs"
      >
        <div class="px-3.5 py-2 bg-slate-50 border-b border-slate-200/80 flex items-center justify-between gap-2">
          <span class="text-xs font-semibold text-slate-700 flex items-center gap-1.5">
            <span class="w-1.5 h-1.5 rounded-full bg-[#336699]" />
            {{ detectDiagramTitle(seg.raw) }}
            <span class="hidden sm:inline text-[11px] font-normal text-slate-500">· 点击节点可追问 AI</span>
          </span>
          <div class="flex items-center gap-1">
            <el-button
              v-if="diagramStates[seg.key]?.svg"
              size="small"
              text
              type="primary"
              @click="openZoom(seg)"
            >
              <el-icon class="mr-0.5"><FullScreen /></el-icon>
              放大查看
            </el-button>
            <el-button
              v-if="diagramStates[seg.key]?.svg"
              size="small"
              text
              type="primary"
              @click="downloadSvg(diagramStates[seg.key].svg, detectDiagramTitle(seg.raw))"
            >
              <el-icon class="mr-0.5"><Download /></el-icon>
              下载 SVG
            </el-button>
          </div>
        </div>

        <div v-if="diagramStates[seg.key]?.loading" class="p-4 text-xs text-slate-400 text-center">
          正在渲染图表...
        </div>

        <div
          v-else-if="diagramStates[seg.key]?.error"
          class="p-3.5 bg-amber-50/60 space-y-2"
        >
          <div class="text-xs text-amber-700 font-medium">
            Mermaid 语法解析失败，已保留源码展示：{{ diagramStates[seg.key].error }}
          </div>
          <pre class="text-xs font-mono text-slate-700 bg-white border border-amber-200/80 rounded-lg p-3 overflow-x-auto whitespace-pre max-h-72 overflow-y-auto">{{ seg.raw }}</pre>
        </div>

        <div
          v-else-if="diagramStates[seg.key]?.svg"
          class="relative"
        >
          <div
            :data-mmd-key="seg.key"
            class="mmd-svg-wrap p-4 overflow-x-auto bg-white flex justify-center cursor-pointer transition-all"
            :class="
              tallMermaidKeys[seg.key] && !expandedMermaidKeys[seg.key]
                ? compact
                  ? 'max-h-[300px] overflow-y-hidden'
                  : 'max-h-[420px] overflow-y-hidden'
                : ''
            "
            @click="handleMermaidClick(seg, $event)"
            v-html="diagramStates[seg.key].svg"
          />

          <div
            v-if="selectedMermaidNodes[seg.key]"
            class="px-3.5 py-2 bg-slate-50 border-t border-slate-200/80 flex flex-wrap items-center justify-between gap-2 text-xs"
          >
            <div class="text-slate-700 truncate max-w-[60%]">
              已选节点：<span class="font-semibold text-slate-900">{{ selectedMermaidNodes[seg.key] }}</span>
            </div>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                class="px-2 py-1 rounded-md bg-white border border-slate-200 text-slate-600 hover:text-slate-900 hover:border-slate-300 transition"
                @click.stop="copyNodeLabel(selectedMermaidNodes[seg.key])"
              >复制节点名</button>
              <button
                type="button"
                class="px-2.5 py-1 rounded-md bg-[#336699] text-white font-medium hover:bg-[#2a547d] transition"
                @click.stop="askAboutMermaidNode(seg, selectedMermaidNodes[seg.key])"
              >让 AI 深入讲解</button>
              <button
                type="button"
                class="px-1.5 py-1 text-slate-400 hover:text-slate-600"
                @click.stop="clearSelectedMermaidNode(seg.key)"
              >关闭</button>
            </div>
          </div>

          <div
            v-if="tallMermaidKeys[seg.key] && !expandedMermaidKeys[seg.key]"
            class="pointer-events-none absolute inset-x-0 bottom-8 h-12 bg-gradient-to-t from-white to-transparent"
          />
          <div
            v-if="tallMermaidKeys[seg.key]"
            class="px-3 py-1.5 border-t border-slate-100 bg-slate-50/90 flex items-center justify-center"
          >
            <button
              type="button"
              class="text-[11px] font-medium text-slate-600 hover:text-slate-900 cursor-pointer px-2 py-0.5 rounded hover:bg-slate-200/60 transition"
              @click.stop="toggleMermaidExpand(seg.key)"
            >
              {{ expandedMermaidKeys[seg.key] ? '收起' : '展开完整图表' }}
            </button>
          </div>
        </div>
      </div>
    </template>

    <!-- 放大查看弹窗（清晰矢量缩放 + 滚轮缩放 + 拖拽平移） -->
    <el-dialog
      v-model="zoomVisible"
      :title="zoomTitle"
      width="92%"
      top="3vh"
      destroy-on-close
      append-to-body
    >
      <div class="flex flex-wrap items-center justify-between gap-2 pb-3 mb-3 border-b border-slate-100">
        <div class="flex flex-wrap items-center gap-1.5">
          <el-tooltip content="缩小 (-25%)" placement="top">
            <el-button
              size="small"
              :disabled="zoomScale <= 50"
              @click="setZoomScale(zoomScale - 25)"
            >
              <el-icon><ZoomOut /></el-icon>
            </el-button>
          </el-tooltip>
          <el-button
            v-for="s in zoomOptions"
            :key="s"
            size="small"
            :type="zoomScale === s ? 'primary' : 'default'"
            :plain="zoomScale !== s"
            @click="setZoomScale(s)"
          >
            {{ s }}%
          </el-button>
          <el-tooltip content="放大 (+25%)" placement="top">
            <el-button
              size="small"
              :disabled="zoomScale >= 400"
              @click="setZoomScale(zoomScale + 25)"
            >
              <el-icon><ZoomIn /></el-icon>
            </el-button>
          </el-tooltip>
          <span class="text-xs font-mono text-slate-500 px-1.5">{{ zoomScale }}%</span>
          <el-button size="small" plain @click="fitZoomToViewport">适应窗口</el-button>
          <el-tooltip content="重置 100%" placement="top">
            <el-button size="small" plain :icon="RefreshLeft" @click="setZoomScale(100)" />
          </el-tooltip>
        </div>
        <div class="flex items-center gap-2">
          <span class="hidden sm:inline text-[11px] text-slate-400">滚轮滚动 · Ctrl/⌘+滚轮缩放 · 按住左键拖拽平移</span>
          <el-button
            size="small"
            type="primary"
            plain
            @click="downloadSvg(zoomSvgRaw, zoomTitle)"
          >
            <el-icon class="mr-1"><Download /></el-icon>
            下载 SVG
          </el-button>
        </div>
      </div>

      <div
        ref="zoomViewportRef"
        class="h-[72vh] min-h-[360px] max-h-[calc(100vh-190px)] overflow-auto rounded-xl border border-slate-200 bg-white p-6 select-none"
        :class="isPanning ? 'cursor-grabbing' : 'cursor-grab'"
        @wheel="handleZoomWheel"
        @mousedown="startPan"
        @mousemove="onPanMove"
        @mouseup="stopPan"
        @mouseleave="stopPan"
      >
        <div class="w-max min-w-full min-h-full flex items-start">
          <div
            class="mmd-zoom-canvas shrink-0 mx-auto"
            :style="zoomCanvasStyle"
            v-html="zoomSvgDisplay"
          />
        </div>
      </div>
    </el-dialog>
  </div>
</template>

<style scoped>
.mmd-svg-wrap :deep(svg) {
  max-width: 100%;
  height: auto;
}

.mmd-svg-wrap :deep(.node),
.mmd-svg-wrap :deep(.actor) {
  cursor: pointer;
}

.mmd-zoom-canvas :deep(svg) {
  max-width: none;
  height: auto;
}

/* 舒适长文阅读排版增强 */
.mmd-prose-doc {
  line-height: 1.85;
  color: #1e293b;
}

.mmd-prose-large {
  line-height: 1.95;
}

.mmd-prose-doc :deep(h1) {
  font-size: 1.5rem;
  font-weight: 700;
  color: #0f172a;
  margin: 0.25rem 0 1rem;
  padding-bottom: 0.5rem;
  border-bottom: 1px solid #e2e8f0;
}

.mmd-prose-doc :deep(h2) {
  font-size: 1.2rem;
  font-weight: 700;
  color: #0f172a;
  margin: 1.5rem 0 0.75rem;
  padding-bottom: 0.35rem;
  border-bottom: 1px solid #f1f5f9;
}

.mmd-prose-doc :deep(h3) {
  font-size: 1.02rem;
  font-weight: 700;
  color: #1e293b;
  margin: 1.15rem 0 0.5rem;
}

.mmd-prose-doc :deep(p) {
  margin: 0.65rem 0;
}

.mmd-prose-doc :deep(ul),
.mmd-prose-doc :deep(ol) {
  margin: 0.65rem 0;
  padding-left: 1.5rem;
}

.mmd-prose-doc :deep(li) {
  margin: 0.3rem 0;
}

.mmd-prose-doc :deep(blockquote) {
  margin: 0.9rem 0;
  padding: 0.65rem 1rem;
  border-left: 3px solid #94a3b8;
  background: #f8fafc;
  border-radius: 0 0.5rem 0.5rem 0;
  color: #334155;
}

.mmd-prose-doc :deep(pre) {
  margin: 0.9rem 0;
  padding: 0.9rem 1rem;
  border-radius: 0.75rem;
  background: #f8fafc;
  border: 1px solid #e2e8f0;
  overflow-x: auto;
  font-size: 13px;
  line-height: 1.65;
}

.mmd-prose-doc :deep(code) {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
}

.mmd-prose-doc :deep(:not(pre) > code) {
  background: #f1f5f9;
  color: #334155;
  padding: 0.1rem 0.35rem;
  border-radius: 0.35rem;
  font-size: 0.9em;
}

.mmd-prose-doc :deep(table) {
  width: 100%;
  border-collapse: collapse;
  margin: 1rem 0;
  font-size: 13.5px;
}

.mmd-prose-doc :deep(th) {
  background: #f8fafc;
  color: #1e293b;
  font-weight: 600;
  text-align: left;
  padding: 0.55rem 0.75rem;
  border: 1px solid #e2e8f0;
}

.mmd-prose-doc :deep(td) {
  padding: 0.55rem 0.75rem;
  border: 1px solid #e2e8f0;
  vertical-align: top;
}

.mmd-prose-doc :deep(tr:nth-child(even) td) {
  background: #f8fafc;
}

/* 超长代码块与超长表格统一限高收敛样式 */
:deep(.mmd-collapsible-pre),
:deep(.mmd-collapsible-table) {
  position: relative;
  margin: 0.75rem 0;
  border: 1px solid #e2e8f0;
  border-radius: 0.75rem;
  background: #f8fafc;
  overflow: hidden;
}

:deep(.mmd-collapsible-pre pre) {
  margin: 0 !important;
  border: none !important;
  border-radius: 0 !important;
  padding-top: 2rem;
}

:deep(.mmd-collapsible-pre.mmd-collapsed pre) {
  max-height: 300px;
  overflow-y: auto;
}

:deep(.mmd-collapsible-table .mmd-table-scroller) {
  overflow-x: auto;
}

:deep(.mmd-collapsible-table.mmd-collapsed .mmd-table-scroller) {
  max-height: 340px;
  overflow-y: auto;
}

:deep(.mmd-collapsible-table table) {
  margin: 0 !important;
}

:deep(.mmd-block-copy-btn) {
  position: absolute;
  top: 0.45rem;
  right: 0.55rem;
  z-index: 2;
  padding: 0.15rem 0.55rem;
  font-size: 11px;
  color: #475569;
  background: rgba(255, 255, 255, 0.92);
  border: 1px solid #cbd5e1;
  border-radius: 0.4rem;
  cursor: pointer;
}

:deep(.mmd-block-copy-btn:hover) {
  color: #336699;
  border-color: #94a3b8;
}

:deep(.mmd-block-footer) {
  display: flex;
  justify-content: center;
  padding: 0.35rem 0.75rem;
  background: linear-gradient(180deg, rgba(248, 250, 252, 0.85), #f8fafc);
  border-top: 1px solid #e2e8f0;
}

:deep(.mmd-block-toggle-btn) {
  font-size: 11px;
  font-weight: 500;
  color: #336699;
  background: transparent;
  border: none;
  padding: 0.15rem 0.65rem;
  border-radius: 0.4rem;
  cursor: pointer;
}

:deep(.mmd-block-toggle-btn:hover) {
  background: #f1f5f9;
}
</style>
