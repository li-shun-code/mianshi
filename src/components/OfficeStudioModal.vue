<template>
  <el-dialog
    :model-value="modelValue"
    title="办公文档工坊（纯本地 PPT / Word / Excel）"
    width="min(1020px, 94vw)"
    top="4vh"
    :close-on-click-modal="false"
    @update:model-value="(val: boolean) => emit('update:modelValue', val)"
  >
    <div class="office-studio text-[#0F172A] max-h-[74vh] overflow-y-auto pr-1">
      <!-- 顶部模式切换 -->
      <div class="mb-4 flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 pb-3">
        <div class="flex items-center gap-2">
          <button
            type="button"
            class="rounded-lg px-3.5 py-1.5 text-sm font-medium transition-colors"
            :class="
              activeTab === 'create'
                ? 'bg-[#336699] text-white'
                : 'bg-slate-100 text-slate-600 hover:bg-slate-200'
            "
            @click="activeTab = 'create'"
          >
            从零生成（PPT / Word / Excel）
          </button>
          <button
            type="button"
            class="rounded-lg px-3.5 py-1.5 text-sm font-medium transition-colors"
            :class="
              activeTab === 'process'
                ? 'bg-[#336699] text-white'
                : 'bg-slate-100 text-slate-600 hover:bg-slate-200'
            "
            @click="activeTab = 'process'"
          >
            导入文档处理与互转
          </button>
        </div>
        <div class="text-xs text-slate-500">
          零云端依赖 · 输出标准 OOXML（PowerPoint / Word / Excel / WPS 可直接编辑）
        </div>
      </div>

      <!-- TAB 1: 从零生成 -->
      <div v-if="activeTab === 'create'" class="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <!-- 左侧：生成控制与蓝图编辑 -->
        <div class="flex flex-col gap-3 lg:col-span-6">
          <div class="rounded-xl border border-slate-200 bg-[#F7F8FA] p-3.5">
            <div class="mb-2 text-xs font-semibold text-slate-600">1. 选择目标办公格式</div>
            <div class="grid grid-cols-3 gap-2">
              <button
                v-for="opt in formatOptions"
                :key="opt.kind"
                type="button"
                class="flex flex-col items-start rounded-lg border px-3 py-2 text-left transition-colors"
                :class="
                  targetKind === opt.kind
                    ? 'border-[#336699] bg-white text-[#0F172A] shadow-sm'
                    : 'border-slate-200 bg-slate-50 text-slate-600 hover:bg-white'
                "
                @click="switchTargetKind(opt.kind)"
              >
                <span class="text-sm font-semibold">{{ opt.label }}</span>
                <span class="text-[11px] text-slate-500">{{ opt.ext }}</span>
              </button>
            </div>
          </div>

          <div class="rounded-xl border border-slate-200 bg-white p-3.5">
            <div class="mb-2 flex items-center justify-between">
              <span class="text-xs font-semibold text-slate-600">2. AI 智能生成蓝图（或使用离线模板）</span>
              <button
                type="button"
                class="text-xs text-[#336699] hover:underline"
                @click="loadPresetTemplate(targetKind)"
              >
                重置为示例模板
              </button>
            </div>
            <el-input
              v-model="genTopic"
              placeholder="输入主题，如：2026 Q4 平台架构升级汇报 / 季度预算明细表 / 接口设计方案"
              class="mb-2"
            />
            <el-input
              v-model="genInstructions"
              type="textarea"
              :rows="2"
              placeholder="补充要求（可选）：页数、受众、重点章节、需要计算的 Excel 公式等"
              class="mb-2.5"
            />
            <div class="flex flex-wrap items-center gap-2">
              <el-button
                type="primary"
                :loading="aiGenerating"
                :disabled="!genTopic.trim()"
                @click="generateWithAi"
              >
                {{ aiGenerating ? 'AI 正在生成结构化蓝图...' : 'AI 生成结构化蓝图' }}
              </el-button>
              <el-button :disabled="aiGenerating" @click="exportCurrentBlueprint">
                直接导出 {{ currentExtLabel }}
              </el-button>
            </div>
          </div>

          <div class="rounded-xl border border-slate-200 bg-white p-3.5">
            <div class="mb-1.5 flex items-center justify-between">
              <span class="text-xs font-semibold text-slate-600">3. 结构化蓝图 JSON（可离线手工微调）</span>
              <span
                class="text-[11px]"
                :class="blueprintParseError ? 'text-rose-600' : 'text-emerald-700'"
              >
                {{ blueprintParseError ? 'JSON 格式有误' : '格式校验通过' }}
              </span>
            </div>
            <el-input
              v-model="blueprintJson"
              type="textarea"
              :rows="11"
              class="font-mono text-xs"
            />
            <div v-if="blueprintParseError" class="mt-1.5 text-xs text-rose-600">
              {{ blueprintParseError }}
            </div>
          </div>
        </div>

        <!-- 右侧：实时结构预览 -->
        <div class="flex flex-col rounded-xl border border-slate-200 bg-[#F7F8FA] p-4 lg:col-span-6">
          <div class="mb-3 flex items-center justify-between border-b border-slate-200 pb-2">
            <div>
              <div class="text-sm font-semibold text-[#0F172A]">实时结构预览</div>
              <div class="text-xs text-slate-500">
                {{ previewSubtitle }}
              </div>
            </div>
            <el-button
              type="primary"
              size="small"
              :disabled="Boolean(blueprintParseError)"
              @click="exportCurrentBlueprint"
            >
              导出 {{ currentExtLabel }}
            </el-button>
          </div>

          <div class="max-h-[470px] flex-1 space-y-2.5 overflow-y-auto pr-1">
            <!-- PPTX 预览 -->
            <template v-if="targetKind === 'pptx' && parsedPptxSpec">
              <div
                v-for="(slide, idx) in parsedPptxSpec.slides"
                :key="idx"
                class="rounded-lg border border-slate-200 bg-white p-3 shadow-sm"
              >
                <div class="mb-1 flex items-center justify-between">
                  <span class="rounded bg-slate-100 px-1.5 py-0.5 text-[11px] font-medium text-slate-600">
                    Slide {{ idx + 1 }} · {{ slide.layout || 'bullets' }}
                  </span>
                </div>
                <div class="text-sm font-semibold text-[#0F172A]">{{ slide.title }}</div>
                <div v-if="slide.subtitle" class="mt-0.5 text-xs text-slate-500">{{ slide.subtitle }}</div>
                <ul v-if="slide.bullets?.length" class="mt-1.5 list-disc space-y-0.5 pl-4 text-xs text-slate-700">
                  <li v-for="(b, bi) in slide.bullets" :key="bi">{{ b }}</li>
                </ul>
                <div v-if="slide.leftBullets?.length || slide.rightBullets?.length" class="mt-1.5 grid grid-cols-2 gap-2 text-xs">
                  <div class="rounded bg-slate-50 p-2">
                    <div class="font-semibold text-[#336699]">{{ slide.leftTitle || '左栏' }}</div>
                    <div v-for="(lb, li) in slide.leftBullets || []" :key="li" class="text-slate-700">• {{ lb }}</div>
                  </div>
                  <div class="rounded bg-slate-50 p-2">
                    <div class="font-semibold text-[#336699]">{{ slide.rightTitle || '右栏' }}</div>
                    <div v-for="(rb, ri) in slide.rightBullets || []" :key="ri" class="text-slate-700">• {{ rb }}</div>
                  </div>
                </div>
                <div v-if="slide.headers?.length" class="mt-2 overflow-x-auto">
                  <table class="w-full border-collapse text-xs">
                    <thead>
                      <tr class="bg-[#336699] text-white">
                        <th v-for="(h, hi) in slide.headers" :key="hi" class="border border-slate-300 px-2 py-1 text-left">{{ h }}</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr v-for="(r, ri) in (slide.rows || []).slice(0, 5)" :key="ri" class="odd:bg-white even:bg-slate-50">
                        <td v-for="(c, ci) in r" :key="ci" class="border border-slate-200 px-2 py-1 text-slate-700">{{ c }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div v-if="slide.notes" class="mt-1.5 border-t border-slate-100 pt-1 text-[11px] text-slate-500">
                  备注：{{ slide.notes }}
                </div>
              </div>
            </template>

            <!-- DOCX 预览 -->
            <template v-else-if="targetKind === 'docx' && parsedDocxSpec">
              <div class="rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
                <div class="text-lg font-bold text-[#0F172A]">{{ parsedDocxSpec.title }}</div>
                <div v-if="parsedDocxSpec.subtitle" class="mt-0.5 text-xs text-slate-500">
                  {{ parsedDocxSpec.subtitle }}
                </div>
                <div class="mt-3 space-y-2.5">
                  <template v-for="(blk, bi) in parsedDocxSpec.blocks" :key="bi">
                    <div
                      v-if="blk.type === 'heading'"
                      class="font-semibold text-[#336699]"
                      :class="blk.level === 1 ? 'text-base' : blk.level === 2 ? 'text-sm' : 'text-xs'"
                    >
                      {{ blk.text }}
                    </div>
                    <p v-else-if="blk.type === 'paragraph'" class="text-xs leading-relaxed text-slate-700">
                      {{ blk.text }}
                    </p>
                    <ul v-else-if="blk.type === 'bullets'" class="list-disc space-y-0.5 pl-4 text-xs text-slate-700">
                      <li v-for="(it, ii) in blk.items" :key="ii">{{ it }}</li>
                    </ul>
                    <div
                      v-else-if="blk.type === 'callout'"
                      class="rounded border-l-4 border-[#336699] bg-slate-50 px-3 py-2 text-xs text-slate-700"
                    >
                      <span v-if="blk.title" class="font-semibold text-[#0F172A]">{{ blk.title }}：</span>{{ blk.text }}
                    </div>
                    <div v-else-if="blk.type === 'table'" class="overflow-x-auto">
                      <table class="w-full border-collapse text-xs">
                        <thead>
                          <tr class="bg-[#336699] text-white">
                            <th v-for="(h, hi) in blk.headers" :key="hi" class="border border-slate-300 px-2 py-1 text-left">{{ h }}</th>
                          </tr>
                        </thead>
                        <tbody>
                          <tr v-for="(r, ri) in blk.rows" :key="ri" class="odd:bg-white even:bg-slate-50">
                            <td v-for="(c, ci) in r" :key="ci" class="border border-slate-200 px-2 py-1 text-slate-700">{{ c }}</td>
                          </tr>
                        </tbody>
                      </table>
                    </div>
                  </template>
                </div>
              </div>
            </template>

            <!-- XLSX 预览 -->
            <template v-else-if="targetKind === 'xlsx' && parsedXlsxSpec">
              <div
                v-for="(sheet, si) in parsedXlsxSpec.sheets"
                :key="si"
                class="rounded-lg border border-slate-200 bg-white p-3 shadow-sm"
              >
                <div class="mb-2 flex items-center justify-between">
                  <span class="text-xs font-semibold text-[#336699]">工作表：{{ sheet.name }}</span>
                  <span class="text-[11px] text-slate-500">
                    {{ sheet.headers.length }} 列 × {{ sheet.rows.length }} 行
                  </span>
                </div>
                <div class="overflow-x-auto">
                  <table class="w-full border-collapse text-xs">
                    <thead>
                      <tr class="bg-[#336699] text-white">
                        <th v-for="(h, hi) in sheet.headers" :key="hi" class="border border-slate-300 px-2 py-1 text-left">{{ h }}</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr v-for="(r, ri) in sheet.rows" :key="ri" class="odd:bg-white even:bg-slate-50">
                        <td
                          v-for="(c, ci) in r"
                          :key="ci"
                          class="border border-slate-200 px-2 py-1"
                          :class="String(c ?? '').startsWith('=') ? 'font-mono font-semibold text-emerald-700' : 'text-slate-700'"
                        >
                          {{ c }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </div>
            </template>

            <div v-else class="rounded-lg border border-dashed border-slate-300 bg-white p-6 text-center text-xs text-slate-500">
              请在左侧输入主题并点击「AI 生成结构化蓝图」，或修复 JSON 格式后预览。
            </div>
          </div>
        </div>
      </div>

      <!-- TAB 2: 导入文档处理与互转 -->
      <div v-else class="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <!-- 左侧：导入与原始解析内容 -->
        <div class="flex flex-col gap-3 lg:col-span-5">
          <div class="rounded-xl border border-slate-200 bg-[#F7F8FA] p-4">
            <div class="mb-2 text-xs font-semibold text-slate-600">1. 导入本地办公文档（≤ 25MB）</div>
            <div class="mb-2.5 text-xs text-slate-500">
              支持 <span class="font-mono">.pptx</span>、<span class="font-mono">.docx</span>、<span class="font-mono">.xlsx</span>、<span class="font-mono">.csv</span>、<span class="font-mono">.pdf</span>、<span class="font-mono">.md</span>、<span class="font-mono">.txt</span>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <el-button type="primary" :loading="importingDoc" @click="triggerOfficeFileImport">
                选择本地办公文件
              </el-button>
              <input
                ref="browserFileInputRef"
                type="file"
                class="hidden"
                accept=".pptx,.docx,.xlsx,.csv,.pdf,.md,.txt"
                @change="onBrowserFileSelected"
              />
              <el-button
                v-if="importedDoc"
                size="small"
                @click="sendImportedToChat"
              >
                发送到当前对话
              </el-button>
            </div>
          </div>

          <div class="flex-1 rounded-xl border border-slate-200 bg-white p-3.5">
            <div class="mb-2 flex items-center justify-between">
              <span class="text-xs font-semibold text-slate-600">已解析内容预览</span>
              <span v-if="importedDoc" class="rounded bg-slate-100 px-2 py-0.5 text-[11px] text-slate-600">
                {{ importedDoc.fileName }} · {{ importedDoc.plainText.length }} 字
              </span>
            </div>
            <div v-if="importedDoc" class="space-y-2">
              <div class="rounded bg-slate-50 px-2.5 py-1.5 text-xs text-[#336699]">
                {{ importedDoc.summary }}
              </div>
              <pre class="max-h-[340px] overflow-y-auto whitespace-pre-wrap rounded-lg border border-slate-200 bg-[#F7F8FA] p-2.5 font-mono text-xs text-slate-700">{{ importedDoc.plainText.slice(0, 6000) }}</pre>
            </div>
            <div v-else class="py-12 text-center text-xs text-slate-400">
              尚未导入文档，点击上方按钮选择本地 PPT / Word / Excel / CSV / PDF 文件。
            </div>
          </div>
        </div>

        <!-- 右侧：一键加工与跨格式互转 -->
        <div class="flex flex-col gap-3 lg:col-span-7">
          <div class="rounded-xl border border-slate-200 bg-white p-4">
            <div class="mb-2 text-xs font-semibold text-slate-600">2. 选择加工动作或跨格式互转</div>
            <div class="mb-3 grid grid-cols-2 gap-2 sm:grid-cols-3">
              <button
                v-for="act in transformActions"
                :key="act.action"
                type="button"
                class="rounded-lg border px-2.5 py-2 text-left text-xs transition-colors"
                :class="
                  selectedAction === act.action
                    ? 'border-[#336699] bg-[#F7F8FA] font-semibold text-[#0F172A]'
                    : 'border-slate-200 bg-white text-slate-600 hover:bg-slate-50'
                "
                @click="selectedAction = act.action"
              >
                <div>{{ act.label }}</div>
                <div class="mt-0.5 text-[11px] font-normal text-slate-400">{{ act.desc }}</div>
              </button>
            </div>
            <el-input
              v-model="transformCustomInstruction"
              placeholder="附加加工要求（可选）：如「面向高管汇报，突出 ROI 与风险控制」"
              class="mb-2.5"
            />
            <div class="flex flex-wrap items-center gap-2">
              <el-button
                type="primary"
                :loading="transforming"
                :disabled="!importedDoc"
                @click="runDocumentTransform"
              >
                {{ transforming ? 'AI 正在加工处理...' : '开始处理文档' }}
              </el-button>
              <el-button
                v-if="transformResult"
                @click="sendTransformResultToChat"
              >
                将结果发到对话
              </el-button>
            </div>
          </div>

          <div class="flex-1 rounded-xl border border-slate-200 bg-[#F7F8FA] p-4">
            <div class="mb-2 flex items-center justify-between">
              <span class="text-xs font-semibold text-slate-600">3. 处理结果与真文件导出</span>
              <span v-if="extractedBlueprints.length" class="text-xs font-medium text-emerald-700">
                已识别 {{ extractedBlueprints.length }} 个可导出办公蓝图
              </span>
            </div>

            <!-- 识别到的可导出办公蓝图卡片 -->
            <div v-if="extractedBlueprints.length" class="mb-3 space-y-2">
              <div
                v-for="(bp, idx) in extractedBlueprints"
                :key="idx"
                class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[#336699]/30 bg-white px-3 py-2.5"
              >
                <div>
                  <div class="text-sm font-semibold text-[#0F172A]">{{ bp.title }}</div>
                  <div class="text-xs text-slate-500">
                    格式：.{{ bp.kind }} · 可直接导出真实可编辑办公文件
                  </div>
                </div>
                <div class="flex items-center gap-2">
                  <el-button size="small" @click="loadBlueprintIntoEditor(bp)">
                    载入编辑器微调
                  </el-button>
                  <el-button type="primary" size="small" @click="exportBlueprintDirect(bp)">
                    一键导出 .{{ bp.kind }}
                  </el-button>
                </div>
              </div>
            </div>

            <pre
              v-if="transformResult"
              class="max-h-[260px] overflow-y-auto whitespace-pre-wrap rounded-lg border border-slate-200 bg-white p-3 text-xs leading-relaxed text-slate-700"
            >{{ transformResult }}</pre>
            <div v-else class="py-12 text-center text-xs text-slate-400">
              导入文档并选择「总结提炼 / 润色改写 / 翻译 / 跨格式互转」后，结果与导出按钮将在此显示。
            </div>
          </div>
        </div>
      </div>
    </div>
  </el-dialog>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ElMessage } from 'element-plus';
import { isTauriRuntime, tauriApi } from '../api/tauri';
import {
  buildDocxBuffer,
  buildOfficeGenerationPrompt,
  buildOfficeTransformPrompt,
  buildPptxBuffer,
  buildXlsxBuffer,
  downloadBinaryInBrowser,
  extractOfficeBlueprintsFromMarkdown,
  MAX_OFFICE_FILE_BYTES,
  parseOfficeBuffer,
  uint8ArrayToBase64,
  type DocxDocumentSpec,
  type OfficeBlueprint,
  type OfficeTransformAction,
  type ParsedOfficeDocument,
  type PptxDeckSpec,
  type XlsxWorkbookSpec,
} from '../utils/officeSuiteEngine';

const props = defineProps<{
  modelValue: boolean;
  projectId?: string;
  projectName?: string;
  thinkingLevel?: string;
  maxOutputTokens?: number;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', val: boolean): void;
  (e: 'send-to-chat', payload: { title: string; content: string }): void;
}>();

const activeTab = ref<'create' | 'process'>('create');
const targetKind = ref<'pptx' | 'docx' | 'xlsx'>('pptx');
const genTopic = ref('');
const genInstructions = ref('');
const aiGenerating = ref(false);
const blueprintJson = ref('');

const formatOptions: Array<{ kind: 'pptx' | 'docx' | 'xlsx'; label: string; ext: string }> = [
  { kind: 'pptx', label: 'PPT 演示文稿', ext: '.pptx（16:9 宽屏）' },
  { kind: 'docx', label: 'Word 正式文档', ext: '.docx（标题/表格/提示框）' },
  { kind: 'xlsx', label: 'Excel 电子表格', ext: '.xlsx（多表/真实公式）' },
];

const transformActions: Array<{ action: OfficeTransformAction; label: string; desc: string }> = [
  { action: 'summarize', label: '总结提炼', desc: '核心摘要与待办行动项' },
  { action: 'rewrite', label: '专业润色改写', desc: '优化结构并导出新 Word' },
  { action: 'translate_en', label: '中英专业翻译', desc: '翻译为地道英文 Word' },
  { action: 'to_pptx', label: '跨格式转 PPT', desc: '提炼为 6-10 页演示文稿' },
  { action: 'to_docx', label: '跨格式转 Word', desc: '扩写为排版规范报告' },
  { action: 'to_xlsx_formulas', label: '转 Excel（含公式）', desc: '表格清洗与 SUM/AVG 公式' },
];

const DEFAULT_TEMPLATES: Record<'pptx' | 'docx' | 'xlsx', object> = {
  pptx: {
    title: '2026 项目架构与业务进展汇报',
    subtitle: '纯本地零云端依赖方案 · DevNote Studio',
    theme: 'steel',
    slides: [
      {
        layout: 'cover',
        title: '2026 项目架构与业务进展汇报',
        subtitle: '核心能力升级与交付路线图',
        notes: '开场概述本次汇报的核心目标与业务背景',
      },
      {
        layout: 'bullets',
        title: '核心交付成果',
        bullets: [
          '支持按模型配置上下文窗口、视觉图片与思考等级',
          '纯本地零云端依赖办公文档工坊（PPT / Word / Excel）',
          '文档解析、AI 润色与跨格式互转全链路闭环',
        ],
        notes: '重点介绍零隐私外泄与标准 OOXML 兼容性',
      },
      {
        layout: 'two-column',
        title: '方案前后对比',
        leftTitle: '升级前',
        leftBullets: ['固定上下文预算，难以适配 1M 模型', '对话只能输出纯 Markdown 文本'],
        rightTitle: '升级后',
        rightBullets: ['按模型独立持久化能力参数', '一键导出可编辑 .pptx/.docx/.xlsx'],
      },
      {
        layout: 'table',
        title: '关键里程碑与状态',
        headers: ['模块', '核心能力', '交付状态'],
        rows: [
          ['模型能力中心', '上下文/视觉/思考等级', '已完成'],
          ['办公文档工坊', 'OOXML 双向生成与解析', '已就绪'],
        ],
      },
      {
        layout: 'summary',
        title: '下一步行动计划',
        bullets: ['结合实际项目资料生成季度汇报 PPT', '建立团队常用 Word/Excel 业务模板'],
      },
    ],
  },
  docx: {
    title: '项目技术方案与实施报告',
    subtitle: 'DevNote Studio 纯本地导出',
    blocks: [
      { type: 'heading', level: 1, text: '一、背景与建设目标' },
      { type: 'paragraph', text: '本方案旨在构建纯本地、零云端依赖的多模型能力管理与办公文档处理体系，满足日常汇报、方案撰写与数据分析需求。' },
      { type: 'heading', level: 2, text: '二、核心能力清单' },
      { type: 'bullets', items: ['按供应商与模型维度精细配置上下文窗口与多模态能力', '支持本地解析 PPT/Word/Excel/CSV/PDF 并执行 AI 改写与互转', '直接导出符合 OOXML 标准的二进制办公文件'] },
      { type: 'callout', title: '安全与合规说明', text: '所有文档解析与打包均在本机完成，单文件上限 25MB，防止超大文件或异常压缩包影响稳定性。' },
      {
        type: 'table',
        headers: ['格式', '支持能力', '兼容软件'],
        rows: [
          ['.pptx', '16:9 宽屏、双栏、表格、备注', 'PowerPoint / Keynote / WPS'],
          ['.docx', '多级标题、列表、提示框、表格', 'Word / Pages / WPS'],
          ['.xlsx', '多工作表、冻结首行、真实 Excel 公式', 'Excel / Numbers / WPS'],
        ],
      },
    ],
  },
  xlsx: {
    title: '季度预算与研发进度台账',
    sheets: [
      {
        name: '预算明细',
        headers: ['预算项', '计划金额(元)', '实际支出(元)', '差额(公式)', '备注'],
        rows: [
          ['研发算力与测试环境', 24000, 21500, '=B2-C2', '按月结算'],
          ['数据存储与备份', 8000, 7200, '=B3-C3', '本地与归档'],
          ['第三方接口调用', 12000, 9800, '=B4-C4', '多模型路由'],
          ['合计', '=SUM(B2:B4)', '=SUM(C2:C4)', '=SUM(D2:D4)', '自动汇总'],
        ],
        freezeHeader: true,
      },
      {
        name: '交付排期',
        headers: ['任务编号', '模块名称', '负责人', '状态'],
        rows: [
          ['T-001', '模型能力配置中心', '前端团队', '已完成'],
          ['T-002', '办公文档工坊', '全栈团队', '已完成'],
        ],
        freezeHeader: true,
      },
    ],
  },
};

function loadPresetTemplate(kind: 'pptx' | 'docx' | 'xlsx') {
  blueprintJson.value = JSON.stringify(DEFAULT_TEMPLATES[kind], null, 2);
}

function switchTargetKind(kind: 'pptx' | 'docx' | 'xlsx') {
  targetKind.value = kind;
  loadPresetTemplate(kind);
}

loadPresetTemplate('pptx');

const parsedBlueprintObj = computed<{ data: unknown; error: string }>(() => {
  try {
    const parsed = JSON.parse(blueprintJson.value);
    return { data: parsed, error: '' };
  } catch (err) {
    return { data: null, error: err instanceof Error ? err.message : String(err) };
  }
});

const blueprintParseError = computed(() => parsedBlueprintObj.value.error);
const parsedPptxSpec = computed(() =>
  targetKind.value === 'pptx' && parsedBlueprintObj.value.data
    ? (parsedBlueprintObj.value.data as PptxDeckSpec)
    : null,
);
const parsedDocxSpec = computed(() =>
  targetKind.value === 'docx' && parsedBlueprintObj.value.data
    ? (parsedBlueprintObj.value.data as DocxDocumentSpec)
    : null,
);
const parsedXlsxSpec = computed(() =>
  targetKind.value === 'xlsx' && parsedBlueprintObj.value.data
    ? (parsedBlueprintObj.value.data as XlsxWorkbookSpec)
    : null,
);

const currentExtLabel = computed(() => `.${targetKind.value}`);
const previewSubtitle = computed(() => {
  if (targetKind.value === 'pptx' && parsedPptxSpec.value) {
    return `共 ${parsedPptxSpec.value.slides?.length || 0} 页幻灯片 · 16:9 宽屏`;
  }
  if (targetKind.value === 'docx' && parsedDocxSpec.value) {
    return `共 ${parsedDocxSpec.value.blocks?.length || 0} 个排版内容块`;
  }
  if (targetKind.value === 'xlsx' && parsedXlsxSpec.value) {
    return `共 ${parsedXlsxSpec.value.sheets?.length || 0} 个工作表（含 Excel 公式）`;
  }
  return '等待有效蓝图';
});

async function callOfficeAi(prompt: string): Promise<string> {
  return tauriApi.projectChatWorkspace({
    projectId: props.projectId || 'office-studio',
    projectName: props.projectName || '办公文档工坊',
    projectRole: '专业办公文档架构师',
    directoryTree: '',
    activeDocPath: '',
    activeDocContent: '',
    docsSnapshot: [],
    history: [],
    userMessage: prompt,
    thinkingLevel: props.thinkingLevel || null,
    maxOutputTokens: props.maxOutputTokens || null,
  });
}

async function generateWithAi() {
  if (!genTopic.value.trim()) return;
  aiGenerating.value = true;
  try {
    const prompt = buildOfficeGenerationPrompt(targetKind.value, genTopic.value.trim(), genInstructions.value.trim());
    const reply = await callOfficeAi(prompt);
    const bps = extractOfficeBlueprintsFromMarkdown(reply);
    const matched = bps.find((b) => b.kind === targetKind.value) || bps[0];
    if (matched) {
      targetKind.value = matched.kind;
      blueprintJson.value = JSON.stringify(matched.spec, null, 2);
      ElMessage.success(`AI 已生成「${matched.title}」蓝图，可直接预览并导出 .${matched.kind}`);
    } else {
      ElMessage.warning('AI 返回内容未包含标准蓝图代码块，请重试或补充要求');
    }
  } catch (err) {
    ElMessage.error(`AI 生成蓝图失败：${String(err)}`);
  } finally {
    aiGenerating.value = false;
  }
}

async function exportBinaryArtifact(kind: 'pptx' | 'docx' | 'xlsx', title: string, bytes: Uint8Array) {
  const safeBase = (title || 'office-document').replace(/[\\/:*?"<>|]+/g, '_').trim() || 'office-document';
  const fileName = `${safeBase}.${kind}`;
  const mimeMap = {
    pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
    docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
    xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  };

  if (isTauriRuntime()) {
    const savePath = await tauriApi.pickSavePath(fileName, kind);
    if (!savePath) return;
    await tauriApi.saveBinaryFile(savePath, uint8ArrayToBase64(bytes));
    ElMessage.success(`已导出真实办公文件：${savePath}`);
  } else {
    downloadBinaryInBrowser(fileName, bytes, mimeMap[kind]);
    ElMessage.success(`已触发浏览器下载：${fileName}`);
  }
}

async function exportBlueprintDirect(bp: OfficeBlueprint) {
  try {
    if (bp.kind === 'pptx') {
      await exportBinaryArtifact('pptx', bp.title, buildPptxBuffer(bp.spec));
    } else if (bp.kind === 'docx') {
      await exportBinaryArtifact('docx', bp.title, buildDocxBuffer(bp.spec));
    } else {
      await exportBinaryArtifact('xlsx', bp.title, buildXlsxBuffer(bp.spec));
    }
  } catch (err) {
    ElMessage.error(`导出失败：${String(err)}`);
  }
}

async function exportCurrentBlueprint() {
  if (blueprintParseError.value || !parsedBlueprintObj.value.data) {
    ElMessage.warning('请先修复蓝图 JSON 格式错误');
    return;
  }
  const raw = parsedBlueprintObj.value.data as Record<string, unknown>;
  const title = String(raw.title || genTopic.value || '办公文档');
  if (targetKind.value === 'pptx') {
    await exportBlueprintDirect({ kind: 'pptx', title, spec: raw as unknown as PptxDeckSpec });
  } else if (targetKind.value === 'docx') {
    await exportBlueprintDirect({ kind: 'docx', title, spec: raw as unknown as DocxDocumentSpec });
  } else {
    await exportBlueprintDirect({ kind: 'xlsx', title, spec: raw as unknown as XlsxWorkbookSpec });
  }
}

// ============================================================================
// Tab 2: 导入本地办公文档处理与跨格式互转
// ============================================================================
const browserFileInputRef = ref<HTMLInputElement | null>(null);
const importingDoc = ref(false);
const importedDoc = ref<ParsedOfficeDocument | null>(null);
const selectedAction = ref<OfficeTransformAction>('summarize');
const transformCustomInstruction = ref('');
const transforming = ref(false);
const transformResult = ref('');
const extractedBlueprints = computed(() => extractOfficeBlueprintsFromMarkdown(transformResult.value));

async function triggerOfficeFileImport() {
  if (isTauriRuntime()) {
    importingDoc.value = true;
    try {
      const files = await tauriApi.pickFiles(false, ['pptx', 'docx', 'xlsx', 'csv', 'pdf', 'md', 'txt']);
      const filePath = files[0];
      if (!filePath) return;
      const fileName = filePath.split(/[\\/]/).pop() || filePath;
      const ext = (fileName.split('.').pop() || 'docx').toLowerCase();
      const text = await tauriApi.parseOfficeDocument(filePath);
      const kind = (['pptx', 'docx', 'xlsx', 'csv', 'pdf'].includes(ext) ? ext : 'docx') as ParsedOfficeDocument['kind'];
      importedDoc.value = {
        fileName,
        kind,
        plainText: text,
        summary: `已通过本地引擎解析 ${fileName}（${text.length} 字）`,
        slides: [],
        sheets: [],
        paragraphs: text.split(/\n+/).filter(Boolean),
      };
      transformResult.value = '';
      ElMessage.success(`已解析本地文档：${fileName}`);
    } catch (err) {
      ElMessage.error(`解析文档失败：${String(err)}`);
    } finally {
      importingDoc.value = false;
    }
    return;
  }
  browserFileInputRef.value?.click();
}

async function onBrowserFileSelected(ev: Event) {
  const input = ev.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) return;
  if (file.size > MAX_OFFICE_FILE_BYTES) {
    ElMessage.warning('文件体积超过 25MB 限制，请拆分后再导入');
    return;
  }
  importingDoc.value = true;
  try {
    const lower = file.name.toLowerCase();
    if (lower.endsWith('.md') || lower.endsWith('.txt')) {
      const text = await file.text();
      importedDoc.value = {
        fileName: file.name,
        kind: 'docx',
        plainText: text,
        summary: `文本文档：共 ${text.length} 字`,
        slides: [],
        sheets: [],
        paragraphs: text.split(/\n+/).filter(Boolean),
      };
    } else {
      const buf = new Uint8Array(await file.arrayBuffer());
      importedDoc.value = await parseOfficeBuffer(file.name, buf);
    }
    transformResult.value = '';
    ElMessage.success(`已解析文档：${file.name}`);
  } catch (err) {
    ElMessage.error(`解析文档失败：${String(err)}`);
  } finally {
    importingDoc.value = false;
  }
}

async function runDocumentTransform() {
  if (!importedDoc.value) return;
  transforming.value = true;
  try {
    const prompt = buildOfficeTransformPrompt(
      importedDoc.value,
      selectedAction.value,
      transformCustomInstruction.value.trim(),
    );
    transformResult.value = await callOfficeAi(prompt);
    ElMessage.success('文档加工处理完成');
  } catch (err) {
    ElMessage.error(`文档处理失败：${String(err)}`);
  } finally {
    transforming.value = false;
  }
}

function loadBlueprintIntoEditor(bp: OfficeBlueprint) {
  targetKind.value = bp.kind;
  blueprintJson.value = JSON.stringify(bp.spec, null, 2);
  activeTab.value = 'create';
  ElMessage.success(`已载入「${bp.title}」到编辑器，可微调后导出`);
}

function sendImportedToChat() {
  if (!importedDoc.value) return;
  emit('send-to-chat', {
    title: importedDoc.value.fileName,
    content: importedDoc.value.plainText,
  });
  emit('update:modelValue', false);
}

function sendTransformResultToChat() {
  if (!transformResult.value) return;
  emit('send-to-chat', {
    title: importedDoc.value ? `${importedDoc.value.fileName} 处理结果` : '办公文档处理结果',
    content: transformResult.value,
  });
  emit('update:modelValue', false);
}

watch(
  () => props.modelValue,
  (open) => {
    if (open && !blueprintJson.value) {
      loadPresetTemplate(targetKind.value);
    }
  },
);
</script>
