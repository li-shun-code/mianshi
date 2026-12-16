import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import ts from 'typescript';

const ROOT = path.resolve(import.meta.dirname, '..');

function read(relPath) {
  return __readMod(ROOT, relPath);
}

function loadTsModule(relPath, extraGlobals = {}) {
  const fullPath = path.join(ROOT, relPath);
  const source = fs.readFileSync(fullPath, 'utf8');
  const transpiled = ts.transpileModule(source, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
      esModuleInterop: true,
    },
  }).outputText;

  const storageMap = new Map();
  const mockLocalStorage = {
    getItem: (k) => (storageMap.has(k) ? storageMap.get(k) : null),
    setItem: (k, v) => storageMap.set(k, String(v)),
    removeItem: (k) => storageMap.delete(k),
    clear: () => storageMap.clear(),
  };

  const moduleObj = { exports: {} };
  const sandbox = {
    module: moduleObj,
    exports: moduleObj.exports,
    require: (id) => {
      if (id === '../api/tauri' || id === './tauri') {
        return {
          tauriApi: {
            syncWebKvSet: async () => {},
            syncWebKvGet: async () => ({}),
          },
        };
      }
      return {};
    },
    console,
    TextEncoder,
    TextDecoder,
    Uint8Array,
    ArrayBuffer,
    DataView,
    DecompressionStream: globalThis.DecompressionStream,
    CompressionStream: globalThis.CompressionStream,
    ReadableStream: globalThis.ReadableStream,
    Response: globalThis.Response,
    Blob: globalThis.Blob,
    localStorage: mockLocalStorage,
    window: {
      localStorage: mockLocalStorage,
      dispatchEvent: () => true,
    },
    CustomEvent: class CustomEvent {
      constructor(type, init) {
        this.type = type;
        this.detail = init?.detail;
      }
    },
    ...extraGlobals,
  };

  vm.runInNewContext(transpiled, sandbox, { filename: fullPath });
  return { exports: moduleObj.exports, storageMap };
}

// ============================================================================
// T-001 / AC-1: 模型能力配置中心（预设推导 + 按模型覆盖持久化 + 重置 + 格式化）
// ============================================================================
test('T-001 / AC-1: modelCapabilitiesStore 真实执行主流预设推导、按模型覆盖与持久化切换', () => {
  const { exports: store } = loadTsModule('src/utils/modelCapabilitiesStore.ts');

  // 1. 主流模型预设推导
  const gpt4o = store.inferModelCapabilityPreset('gpt-4o');
  assert.equal(gpt4o.contextWindow, 128000);
  assert.equal(gpt4o.supportsVision, true);
  assert.equal(gpt4o.supportsThinking, false);

  const o3 = store.inferModelCapabilityPreset('o3-mini');
  assert.equal(o3.contextWindow, 200000);
  assert.equal(o3.supportsThinking, true);
  assert.equal(o3.thinkingLevel, 'medium');

  const claude37 = store.inferModelCapabilityPreset('claude-3-7-sonnet-20250219');
  assert.equal(claude37.contextWindow, 200000);
  assert.equal(claude37.supportsVision, true);
  assert.equal(claude37.supportsThinking, true);

  const gemini25 = store.inferModelCapabilityPreset('gemini-2.5-pro');
  assert.equal(gemini25.contextWindow, 1000000);
  assert.equal(gemini25.supportsVision, true);
  assert.equal(gemini25.supportsThinking, true);

  const deepseekR1 = store.inferModelCapabilityPreset('deepseek-reasoner');
  assert.equal(deepseekR1.contextWindow, 128000);
  assert.equal(deepseekR1.supportsVision, false);
  assert.equal(deepseekR1.supportsThinking, true);

  // 2. 按 providerId + modelName 独立覆盖与隔离
  store.saveModelCapabilityOverride(1, 'gpt-4o', {
    contextWindow: 64000,
    maxOutputTokens: 8192,
    supportsVision: false,
    supportsThinking: true,
    thinkingLevel: 'high',
  });
  store.saveModelCapabilityOverride(1, 'deepseek-chat', {
    contextWindow: 32000,
    supportsVision: false,
    supportsThinking: false,
    thinkingLevel: 'off',
  });

  const capGpt = store.getEffectiveModelCapability(1, 'gpt-4o');
  assert.equal(capGpt.contextWindow, 64000);
  assert.equal(capGpt.maxOutputTokens, 8192);
  assert.equal(capGpt.supportsVision, false);
  assert.equal(capGpt.supportsThinking, true);
  assert.equal(capGpt.thinkingLevel, 'high');
  assert.equal(capGpt.customized, true);

  // 同供应商另一个模型互不串扰
  const capDs = store.getEffectiveModelCapability(1, 'deepseek-chat');
  assert.equal(capDs.contextWindow, 32000);
  assert.equal(capDs.thinkingLevel, 'off');

  // 不同供应商同名模型也互不串扰
  const capOtherProvider = store.getEffectiveModelCapability(2, 'gpt-4o');
  assert.equal(capOtherProvider.contextWindow, 128000);
  assert.equal(capOtherProvider.supportsVision, true);
  assert.equal(capOtherProvider.customized, false);

  // 3. 重置恢复预设
  store.resetModelCapabilityOverride(1, 'gpt-4o');
  const resetCap = store.getEffectiveModelCapability(1, 'gpt-4o');
  assert.equal(resetCap.contextWindow, 128000);
  assert.equal(resetCap.supportsVision, true);
  assert.equal(resetCap.customized, false);

  // 4. 上下文标签格式化
  assert.equal(store.formatContextWindowLabel(128000), '128K');
  assert.equal(store.formatContextWindowLabel(1000000), '1M');
  assert.equal(store.formatContextWindowLabel(32768), '32K');
});

// ============================================================================
// T-002 / AC-3: Rust 后端多模态图片与思考等级参数透传契约
// ============================================================================
test('T-002 / AC-3: Rust ai_engine / commands / web_server / tauri.ts 完整透传 thinkingLevel、maxOutputTokens 与 image_url 多模态消息', () => {
  const aiEngineRs = read('src-tauri/src/ai_engine.rs');
  const samplingRs = read('src-tauri/src/ai_core/sampling.rs');
  const aiCoreEngine = `${aiEngineRs}\n${samplingRs}`;
  const commandsRs = read('src-tauri/src/commands.rs');
  const webServerRs = read('src-tauri/src/web_server.rs');
  const tauriTs = read('src/api/tauri.ts');

  // 1. ai_engine.rs + ai_core/sampling.rs 结构体与多模态/思考参数注入
  assert.match(aiEngineRs, /pub struct ChatImageInput/);
  assert.match(aiEngineRs, /pub thinking_level:\s*Option<String>/);
  assert.match(aiEngineRs, /pub max_output_tokens:\s*Option<u32>/);
  assert.match(aiEngineRs, /pub user_images:\s*Vec<ChatImageInput>/);
  assert.match(aiCoreEngine, /reasoning_effort/);
  assert.match(aiEngineRs, /image_url/);
  assert.match(aiEngineRs, /fn build_openai_messages_json/);
  assert.match(aiEngineRs, /fn apply_openai_model_options/);

  // 2. commands.rs project_chat_workspace 接收并校验 images / thinking_level / max_output_tokens
  assert.match(commandsRs, /thinking_level:\s*Option<String>/);
  assert.match(commandsRs, /max_output_tokens:\s*Option<u32>/);
  assert.match(commandsRs, /images:\s*Option<Vec<ai_engine::ChatImageInput>>/);

  // 3. web_server.rs 透传给 commands::project_chat_workspace
  assert.match(webServerRs, /thinkingLevel/);
  assert.match(webServerRs, /maxOutputTokens/);
  assert.match(webServerRs, /"images"/);

  // 4. tauri.ts 类型与调用签名
  assert.match(tauriTs, /export interface ChatImageInput/);
  assert.match(tauriTs, /thinkingLevel\?:/);
  assert.match(tauriTs, /maxOutputTokens\?:/);
  assert.match(tauriTs, /images\?:\s*ChatImageInput\[\]\s*\|\s*null/);
});

// ============================================================================
// T-003 / AC-1 & AC-2: 前端模型能力配置 UI 与对话上下文/图片/思考等级联动
// ============================================================================
test('T-003 / AC-1 & AC-2: ModelSwitcher、AiSettingsView 与 AssistantWorkspaceView 完成上下文、视觉图片与思考等级全链路联动', () => {
  const { exports: capStore } = loadTsModule('src/utils/modelCapabilitiesStore.ts');
  const { exports: ctxInspector } = loadTsModule('src/utils/contextInspector.ts');

  // 真实行为：不同模型上下文上限联动 contextInspector 进度条计算
  capStore.saveModelCapabilityOverride(1, 'small-model', { contextWindow: 16000 });
  capStore.saveModelCapabilityOverride(1, 'large-model', { contextWindow: 200000 });
  const bigHistory = '架构设计与分布式事务分析'.repeat(900);
  const smallCap = capStore.getEffectiveModelCapability(1, 'small-model');
  const largeCap = capStore.getEffectiveModelCapability(1, 'large-model');
  const smallBreakdown = ctxInspector.computeContextBreakdown({
    systemText: '',
    memoryText: '',
    skillsText: '',
    mentionsText: '',
    historyText: bigHistory,
    budgetTokens: smallCap.contextWindow,
  });
  const largeBreakdown = ctxInspector.computeContextBreakdown({
    systemText: '',
    memoryText: '',
    skillsText: '',
    mentionsText: '',
    historyText: bigHistory,
    budgetTokens: largeCap.contextWindow,
  });
  assert.equal(smallBreakdown.budgetTokens, 16000);
  assert.equal(largeBreakdown.budgetTokens, 200000);
  assert.ok(smallBreakdown.usagePercent > largeBreakdown.usagePercent, '小上下文模型的使用率必须高于大上下文模型');

  // UI 接线校验
  const switcher = read('src/components/ModelSwitcher.vue');
  const settings = read('src/views/AiSettingsView.vue');
  const workspace = read('src/views/AssistantWorkspaceView.vue');

  assert.match(switcher, /getEffectiveModelCapability/);
  assert.match(switcher, /saveModelCapabilityOverride/);
  assert.match(switcher, /formatContextWindowLabel/);

  assert.match(settings, /getEffectiveModelCapability/);
  assert.match(settings, /saveModelCapabilityOverride/);
  assert.match(settings, /supportsVision/);
  assert.match(settings, /thinkingLevel/);

  assert.match(workspace, /getEffectiveModelCapability/);
  assert.match(workspace, /budgetTokens:\s*activeModelCapability\.value\.contextWindow/);
  assert.match(workspace, /pendingImages/);
  assert.match(workspace, /selectedThinkingLevel/);
  assert.match(workspace, /thinkingLevel:/);
  assert.match(workspace, /images:/);
});

// ============================================================================
// T-004 / AC-4 & AC-5: 纯本地 OOXML 办公文档生成、真实 ZIP/XML 解压校验与往返解析
// ============================================================================
test('T-004 / AC-4 & AC-5: officeSuiteEngine 生成真 OOXML (.pptx/.docx/.xlsx) 并通过 ZIP/XML 解压与往返解析校验，后端注册 parse_office_document 与 save_binary_file', async () => {
  const { exports: office } = loadTsModule('src/utils/officeSuiteEngine.ts');

  // 1. 生成真实 .pptx 并解压校验 + 往返解析
  const pptxBytes = office.buildPptxBuffer({
    title: '2026 平台架构升级汇报',
    subtitle: '纯本地零云端依赖方案',
    theme: 'steel',
    slides: [
      { layout: 'cover', title: '2026 平台架构升级汇报', subtitle: '纯本地零云端依赖方案', notes: '开场致谢与背景概述' },
      { layout: 'bullets', title: '核心能力矩阵', bullets: ['按模型配置上下文窗口', '视觉图片多模态透传', '纯本地 OOXML 办公工坊'], notes: '重点强调零云端依赖' },
      { layout: 'two-column', title: '前后架构对比', leftTitle: '旧架构', leftBullets: ['固定 32K 上下文', '无法导出真实 PPT'], rightTitle: '新架构', rightBullets: ['按模型自定义 1M 上下文', '真 OOXML 双向解析与生成'] },
      { layout: 'table', title: '关键指标达成', headers: ['模块', '目标', '状态'], rows: [['模型能力', '100% 隔离', '已完成'], ['办公工坊', 'PPT/Word/Excel', '进行中']] },
    ],
  });
  assert.ok(pptxBytes instanceof Uint8Array && pptxBytes.length > 500, 'PPTX 二进制不能为空');
  assert.equal(pptxBytes[0], 0x50, 'ZIP magic P');
  assert.equal(pptxBytes[1], 0x4b, 'ZIP magic K');
  const pptxEntries = await office.readZipEntries(pptxBytes);
  assert.ok(pptxEntries.has('[Content_Types].xml'), 'PPTX 必须包含 [Content_Types].xml');
  assert.ok(pptxEntries.has('ppt/presentation.xml'), 'PPTX 必须包含 ppt/presentation.xml');
  assert.ok(pptxEntries.has('ppt/slides/slide1.xml'), 'PPTX 必须包含 ppt/slides/slide1.xml');
  assert.ok(pptxEntries.has('ppt/slides/slide4.xml'), 'PPTX 必须包含 4 页幻灯片');
  const parsedPptx = await office.parseOfficeBuffer('report.pptx', pptxBytes);
  assert.equal(parsedPptx.kind, 'pptx');
  assert.equal(parsedPptx.slides.length, 4);
  assert.match(parsedPptx.plainText, /2026 平台架构升级汇报/);
  assert.match(parsedPptx.plainText, /核心能力矩阵/);
  assert.match(parsedPptx.plainText, /纯本地 OOXML 办公工坊/);

  // 2. 生成真实 .docx 并解压校验 + 往返解析
  const docxBytes = office.buildDocxBuffer({
    title: '研发周报与技术方案',
    subtitle: '2026 Q4',
    blocks: [
      { type: 'heading', level: 1, text: '一、本周核心进展' },
      { type: 'paragraph', text: '完成了模型能力配置中心与多模态图片透传。' },
      { type: 'bullets', items: ['支持自定义上下文窗口', '支持思考等级 reasoning_effort'] },
      { type: 'callout', title: '风险提示', text: '请确保办公文档单文件不超过 25MB。' },
      { type: 'table', headers: ['任务', '负责人', '进度'], rows: [['T-001', '前端', '100%'], ['T-004', '引擎', '开发测试中']] },
    ],
  });
  assert.equal(docxBytes[0], 0x50);
  assert.equal(docxBytes[1], 0x4b);
  const docxEntries = await office.readZipEntries(docxBytes);
  assert.ok(docxEntries.has('[Content_Types].xml'), 'DOCX 必须包含 [Content_Types].xml');
  assert.ok(docxEntries.has('word/document.xml'), 'DOCX 必须包含 word/document.xml');
  const parsedDocx = await office.parseOfficeBuffer('weekly.docx', docxBytes);
  assert.equal(parsedDocx.kind, 'docx');
  assert.match(parsedDocx.plainText, /本周核心进展/);
  assert.match(parsedDocx.plainText, /多模态图片透传/);
  assert.match(parsedDocx.plainText, /风险提示/);

  // 3. 生成真实 .xlsx（多 Sheet + 真实 Excel SUM 公式）并解压校验 + 往返解析
  const xlsxBytes = office.buildXlsxBuffer({
    title: 'Q4 预算明细',
    sheets: [
      {
        name: '费用明细',
        headers: ['项目', '金额', '备注'],
        rows: [
          ['算力集群', 12000, 'GPU 节点'],
          ['存储扩容', 4500, 'SSD'],
          ['合计', '=SUM(B2:B3)', '自动公式汇总'],
        ],
        freezeHeader: true,
      },
      {
        name: '汇总说明',
        headers: ['指标', '值'],
        rows: [['预算状态', '正常']],
      },
    ],
  });
  const xlsxEntries = await office.readZipEntries(xlsxBytes);
  assert.ok(xlsxEntries.has('[Content_Types].xml'));
  assert.ok(xlsxEntries.has('xl/workbook.xml'));
  assert.ok(xlsxEntries.has('xl/worksheets/sheet1.xml'));
  assert.ok(xlsxEntries.has('xl/worksheets/sheet2.xml'));
  const sheet1Xml = new TextDecoder().decode(xlsxEntries.get('xl/worksheets/sheet1.xml'));
  assert.match(sheet1Xml, /<f>SUM\(B2:B3\)<\/f>/, 'XLSX 必须写入真实 Excel 公式标签 <f>');
  const parsedXlsx = await office.parseOfficeBuffer('budget.xlsx', xlsxBytes);
  assert.equal(parsedXlsx.kind, 'xlsx');
  assert.equal(parsedXlsx.sheets.length, 2);
  assert.equal(parsedXlsx.sheets[0].name, '费用明细');
  assert.match(parsedXlsx.plainText, /算力集群/);
  assert.match(parsedXlsx.plainText, /=SUM\(B2:B3\)/);

  // 4. CSV 解析与异常/超限文件拦截
  const csvBytes = new TextEncoder().encode('\uFEFF名称,描述,金额\n"项目A","含逗号,说明",300\n');
  const parsedCsv = await office.parseOfficeBuffer('data.csv', csvBytes);
  assert.equal(parsedCsv.kind, 'csv');
  assert.equal(parsedCsv.sheets[0].rows[0][1], '含逗号,说明');

  await assert.rejects(
    () => office.parseOfficeBuffer('broken.docx', new Uint8Array([1, 2, 3, 4])),
    /损坏|ZIP|有效/,
  );

  // 5. AI 办公蓝图块提取
  const mdWithBlueprint = '好的，已为你生成 PPT 蓝图：\n```office-pptx\n{"title":"演示","slides":[{"layout":"cover","title":"演示"}]}\n```\n';
  const blueprints = office.extractOfficeBlueprintsFromMarkdown(mdWithBlueprint);
  assert.equal(blueprints.length, 1);
  assert.equal(blueprints[0].kind, 'pptx');
  assert.equal(blueprints[0].spec.title, '演示');

  // 6. Rust 后端与前端 API 契约校验
  const commandsRs = read('src-tauri/src/commands.rs');
  const libRs = read('src-tauri/src/lib.rs');
  const webServerRs = read('src-tauri/src/web_server.rs');
  const tauriTs = read('src/api/tauri.ts');

  assert.match(commandsRs, /pub async fn parse_office_document/);
  assert.match(commandsRs, /pub async fn save_binary_file/);
  assert.match(libRs, /commands::parse_office_document/);
  assert.match(libRs, /commands::save_binary_file/);
  assert.match(webServerRs, /"parse_office_document"/);
  assert.match(webServerRs, /"save_binary_file"/);
  assert.match(tauriTs, /parseOfficeDocument/);
  assert.match(tauriTs, /saveBinaryFile/);
});

// ============================================================================
// T-005 / AC-6: 独立「办公文档工坊」OfficeStudioModal.vue 与对话区办公集成
// ============================================================================
test('T-005 / AC-6: OfficeStudioModal 支持从零生成与导入文档处理/互转，AssistantWorkspaceView 接入附件解析、AI 蓝图一键导出与工坊入口', () => {
  const modalPath = path.join(ROOT, 'src/components/OfficeStudioModal.vue');
  assert.ok(fs.existsSync(modalPath), '必须存在 src/components/OfficeStudioModal.vue');
  const modal = read('src/components/OfficeStudioModal.vue');
  const workspace = read('src/views/AssistantWorkspaceView.vue');

  // 1. OfficeStudioModal 覆盖从零生成 PPT/Word/Excel + 导入文档处理（总结/润色/翻译/互转）+ 真文件导出
  assert.match(modal, /buildPptxBuffer/);
  assert.match(modal, /buildDocxBuffer/);
  assert.match(modal, /buildXlsxBuffer/);
  assert.match(modal, /parseOfficeBuffer|parseOfficeDocument/);
  assert.match(modal, /buildOfficeGenerationPrompt/);
  assert.match(modal, /buildOfficeTransformPrompt/);
  assert.match(modal, /extractOfficeBlueprintsFromMarkdown/);
  assert.match(modal, /saveBinaryFile|downloadBinaryInBrowser/);
  assert.match(modal, /总结|摘要/);
  assert.match(modal, /润色|改写/);
  assert.match(modal, /翻译/);
  assert.match(modal, /互转|转 PPT|转 Excel|转 Word/);

  // 宪章样式合规：严禁紫色渐变、backdrop-blur 与原生弹窗
  assert.doesNotMatch(modal, /backdrop-blur/);
  assert.doesNotMatch(modal, /\b(purple|violet|indigo|fuchsia)-/);
  assert.doesNotMatch(modal, /\bwindow\.(alert|confirm|prompt)\(/);

  // 2. AssistantWorkspaceView 接线：OfficeStudioModal、办公附件解析、AI 蓝图一键导出卡
  assert.match(workspace, /OfficeStudioModal/);
  assert.match(workspace, /showOfficeStudio/);
  assert.match(workspace, /extractOfficeBlueprintsFromMarkdown/);
  assert.match(workspace, /exportOfficeBlueprint/);
  assert.match(workspace, /pptx/);
  assert.match(workspace, /xlsx/);
  assert.match(workspace, /parseOfficeDocument/);
});
