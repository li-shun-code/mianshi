<script setup lang="ts">
import { nextTick, onMounted, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import { Download, FullScreen, ZoomIn, ZoomOut } from '@element-plus/icons-vue';
import { marked } from 'marked';
import mermaid from 'mermaid';
import { tauriApi } from '../api/tauri';

const props = withDefaults(
  defineProps<{
    content: string;
    compact?: boolean;
  }>(),
  {
    compact: false,
  },
);

interface BlockSegment {
  type: 'markdown' | 'mermaid';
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
    securityLevel: 'loose',
    theme: 'base',
    themeVariables: {
      primaryColor: '#EFF6FF',
      primaryTextColor: '#0F172A',
      primaryBorderColor: '#2563EB',
      lineColor: '#3B82F6',
      secondaryColor: '#F0F9FF',
      tertiaryColor: '#F8FAFC',
      edgeLabelBackground: '#FFFFFF',
      clusterBkg: '#F8FAFC',
      clusterBorder: '#93C5FD',
      fontFamily: '-apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif',
    },
  });
}

function parseSegments(src: string): BlockSegment[] {
  const text = src || '';
  const regex = /```mermaid[ \t]*\r?\n([\s\S]*?)```/gi;
  const out: BlockSegment[] = [];
  let lastIndex = 0;
  let idx = 0;
  let match: RegExpExecArray | null;

  while ((match = regex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      const mdPart = text.slice(lastIndex, match.index);
      if (mdPart.trim()) {
        out.push({
          type: 'markdown',
          raw: mdPart,
          html: marked.parse(mdPart, { breaks: true }) as string,
          key: `md_${idx++}`,
        });
      }
    }
    const code = (match[1] || '').trim();
    if (code) {
      out.push({
        type: 'mermaid',
        raw: code,
        key: `mmd_${idx++}`,
      });
    }
    lastIndex = regex.lastIndex;
  }

  if (lastIndex < text.length) {
    const rest = text.slice(lastIndex);
    if (rest.trim()) {
      out.push({
        type: 'markdown',
        raw: rest,
        html: marked.parse(rest, { breaks: true }) as string,
        key: `md_${idx++}`,
      });
    }
  }
  return out;
}

const segments = ref<BlockSegment[]>([]);
const diagramStates = ref<Record<string, MermaidState>>({});

// 放大查看弹窗状态
const zoomVisible = ref(false);
const zoomSvg = ref('');
const zoomTitle = ref('图表预览');
const zoomScale = ref(100);
const zoomOptions = [75, 100, 125, 150];

function detectDiagramTitle(code: string): string {
  const first = (code.trim().split('\n')[0] || '').trim().toLowerCase();
  if (first.startsWith('erdiagram')) return '业务表 ER 关系图';
  if (first.startsWith('sequencediagram')) return '业务时序图';
  if (first.startsWith('flowchart') || first.startsWith('graph')) return '业务流程图';
  if (first.startsWith('statediagram')) return '状态机流转图';
  if (first.startsWith('classdiagram')) return '类图 / 领域模型';
  return 'Mermaid 图表';
}

async function renderAllMermaid() {
  const parsed = parseSegments(props.content);
  segments.value = parsed;
  const nextStates: Record<string, MermaidState> = {};
  for (const seg of parsed) {
    if (seg.type === 'mermaid') {
      nextStates[seg.key] = { svg: '', error: '', loading: true };
    }
  }
  diagramStates.value = nextStates;

  const mermaidSegments = parsed.filter((s) => s.type === 'mermaid');
  if (!mermaidSegments.length) return;

  ensureMermaidInit();
  await nextTick();

  for (const seg of mermaidSegments) {
    const id = `mmd_svg_${Date.now().toString(36)}_${++renderSeq}`;
    try {
      const { svg } = await mermaid.render(id, seg.raw);
      diagramStates.value = {
        ...diagramStates.value,
        [seg.key]: { svg, error: '', loading: false },
      };
    } catch (err) {
      // 清理 mermaid 失败时可能残留的临时节点
      const orphan = document.getElementById(`d${id}`);
      if (orphan) orphan.remove();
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
}

function openZoom(seg: BlockSegment) {
  const state = diagramStates.value[seg.key];
  if (!state?.svg) return;
  zoomSvg.value = state.svg;
  zoomTitle.value = detectDiagramTitle(seg.raw);
  zoomScale.value = 100;
  zoomVisible.value = true;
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

watch(() => props.content, () => {
  void renderAllMermaid();
});

onMounted(() => {
  void renderAllMermaid();
});
</script>

<template>
  <div class="mmd-container space-y-3">
    <template v-for="seg in segments" :key="seg.key">
      <div
        v-if="seg.type === 'markdown'"
        class="md-body text-slate-700 leading-relaxed"
        :class="compact ? 'text-[13px]' : 'text-[13.5px]'"
        v-html="seg.html"
      />

      <div
        v-else
        class="rounded-xl border border-blue-200/80 bg-white overflow-hidden shadow-2xs"
      >
        <div class="px-3 py-1.5 bg-blue-50/70 border-b border-blue-100 flex items-center justify-between gap-2">
          <span class="text-[11px] font-semibold text-blue-700 flex items-center gap-1.5">
            <span class="w-1.5 h-1.5 rounded-full bg-blue-500" />
            {{ detectDiagramTitle(seg.raw) }}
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
          class="p-3 bg-amber-50/60 space-y-2"
        >
          <div class="text-xs text-amber-700 font-medium">
            Mermaid 语法解析失败，已保留源码展示：{{ diagramStates[seg.key].error }}
          </div>
          <pre class="text-xs font-mono text-slate-700 bg-white border border-amber-200/80 rounded-lg p-2.5 overflow-x-auto whitespace-pre">{{ seg.raw }}</pre>
        </div>

        <div
          v-else-if="diagramStates[seg.key]?.svg"
          class="mmd-svg-wrap p-3 overflow-x-auto bg-white flex justify-center cursor-zoom-in"
          @click="openZoom(seg)"
          v-html="diagramStates[seg.key].svg"
        />
      </div>
    </template>

    <!-- 放大查看弹窗 -->
    <el-dialog
      v-model="zoomVisible"
      :title="zoomTitle"
      width="86%"
      top="5vh"
      destroy-on-close
      append-to-body
    >
      <div class="flex items-center justify-between gap-2 pb-3 mb-3 border-b border-slate-100">
        <div class="flex items-center gap-1.5">
          <el-button
            size="small"
            :disabled="zoomScale <= 75"
            @click="zoomScale = Math.max(75, zoomScale - 25)"
          >
            <el-icon><ZoomOut /></el-icon>
          </el-button>
          <el-button
            v-for="s in zoomOptions"
            :key="s"
            size="small"
            :type="zoomScale === s ? 'primary' : 'default'"
            :plain="zoomScale !== s"
            @click="zoomScale = s"
          >
            {{ s }}%
          </el-button>
          <el-button
            size="small"
            :disabled="zoomScale >= 150"
            @click="zoomScale = Math.min(150, zoomScale + 25)"
          >
            <el-icon><ZoomIn /></el-icon>
          </el-button>
        </div>
        <el-button
          size="small"
          type="primary"
          plain
          @click="downloadSvg(zoomSvg, zoomTitle)"
        >
          <el-icon class="mr-1"><Download /></el-icon>
          下载 SVG
        </el-button>
      </div>

      <div class="max-h-[72vh] overflow-auto rounded-xl border border-slate-200 bg-slate-50/40 p-6 flex justify-center items-start">
        <div
          class="mmd-zoom-canvas origin-top transition-transform duration-150"
          :style="{ transform: `scale(${zoomScale / 100})` }"
          v-html="zoomSvg"
        />
      </div>
    </el-dialog>
  </div>
</template>

<style scoped>
.mmd-svg-wrap :deep(svg) {
  max-width: 100%;
  height: auto;
}

.mmd-zoom-canvas :deep(svg) {
  max-width: none;
  height: auto;
}
</style>
