# Technical Plan — model-capabilities-and-office-suite

## 1. Architecture & Data Flow

### 1.1 模型能力配置与全链路联动
```
[AiSettingsView / ModelSwitcher]
        │  覆盖/读取 (providerId + modelName)
        ▼
[src/utils/modelCapabilitiesStore.ts] ──► localStorage + syncWebKvSet
        │  输出 EffectiveModelCapability
        ├──► contextInspector.computeContextBreakdown(budgetTokens = contextWindow)
        ├──► AssistantWorkspaceView 图片上传/粘贴/拖拽入口 (supportsVision)
        ├──► AssistantWorkspaceView 思考等级选择器 (supportsThinking / thinkingLevel)
        └──► tauriApi.projectChatWorkspace(..., { thinkingLevel, maxOutputTokens, images })
                   │
                   ▼
             [commands.rs / web_server.rs] ──► StreamOptions { thinking_level, max_output_tokens, user_images }
                   │
                   ▼
             [ai_engine.rs] ──► OpenAI payload: reasoning_effort + max_tokens + image_url multimodal array
```

### 1.2 纯本地 OOXML 办公文档引擎与工坊
```
[本地文件 .pptx/.docx/.xlsx/.csv/.pdf]
        │  (前端 File/ArrayBuffer 或 Rust 磁盘路径)
        ├──► TS 解析器 (src/utils/officeSuiteEngine.ts: ZIP + DecompressionStream + XML)
        └──► Rust 解析命令 (commands.rs::parse_office_document: zip + pdf-extract, ≤25MB)
                   │
                   ▼
        Unified ParsedOfficeDocument { format, title, summary, sections/slides/sheets, plainText }
                   │
        ┌──────────┴──────────┐
        ▼                     ▼
[AssistantWorkspaceView]   [OfficeStudioModal.vue]
  • 对话附件上下文注入        • 模式1: AI 从零生成 (PPT/Word/Excel 蓝图 -> 可视化微调 -> 导出)
  • AI 蓝图卡片一键导出       • 模式2: 导入文档二次处理 (汇总/改写/跨格式互转/表格补公式 -> 导出)
                   │
                   ▼
        TS OOXML 生成器 (buildPptxBytes / buildDocxBytes / buildXlsxBytes)
                   │
                   ├──► 桌面端: tauriApi.saveBinaryFile(path, base64) (commands.rs::save_binary_file)
                   └──► Web端: Blob 浏览器原生下载
```

## 2. Target Files

### 新增文件
- `src/utils/modelCapabilitiesStore.ts`: 主流模型预设能力表、按 `providerId::modelName` 覆写/持久化/KV 同步逻辑与格式化工具。
- `src/utils/officeSuiteEngine.ts`: 零外网依赖的标准 OOXML（`.pptx`/`.docx`/`.xlsx`）二进制生成引擎、ZIP/XML 解析器（含 `.csv`）、AI 办公蓝图提取器与处理 Prompt 构造器。
- `src/components/OfficeStudioModal.vue`: 独立「办公文档工坊」弹窗/工作台（从零生成 + 导入文档二次加工 + 结构化编辑预览 + 导出真文件）。
- `tests/sdd-model-capabilities-and-office-suite.test.mjs`: 真实行为测试套件（覆盖模型预设与覆盖、上下文联动、`.pptx`/`.docx`/`.xlsx` 二进制生成→ZIP/XML 真解压校验→往返解析 round-trip、后端多模态与思考参数契约）。

### 修改文件
- `src-tauri/src/ai_engine.rs`: 扩展 `StreamOptions` 增加 `thinking_level`、`max_output_tokens`、`user_images`；在 OpenAI 普通流与工具循环请求体中注入 `reasoning_effort`、`max_tokens` 与标准 `image_url` 多模态内容数组；增加 Rust 单元测试。
- `src-tauri/src/commands.rs`:
  - `project_chat_workspace` 新增可选参数 `thinking_level`、`max_output_tokens`、`images`（校验图片数量 ≤ 4、单张 ≤ 10MB）。
  - 新增 `parse_office_document(path)`（支持 `.docx`/`.xlsx`/`.pptx`/`.csv`/`.pdf`，限制 ≤ 25MB 与防路径穿越）与 `save_binary_file(path, base64_data)`。
- `src-tauri/src/lib.rs` & `src-tauri/src/web_server.rs`: 注册并分发 `parse_office_document`、`save_binary_file` 与 `project_chat_workspace` 新参数。
- `src/api/tauri.ts`: 新增 `ChatImageInput`、`ParsedOfficeDocument` 接口，更新 `projectChatWorkspace`，新增 `parseOfficeDocument`、`saveBinaryFile`。
- `src/components/ModelSwitcher.vue`: 展示当前模型能力徽标（上下文/视觉/思考）并提供快捷编辑当前模型能力的面板。
- `src/views/AiSettingsView.vue`: 增加模型能力配置区（上下文窗口预设+自定义、最大输出、图片视觉开关、深度思考开关与默认思考等级）。
- `src/views/AssistantWorkspaceView.vue`:
  - 上下文用量条接入当前模型 `contextWindow`。
  - 对话输入区支持图片上传/剪贴板粘贴/拖拽（受 `supportsVision` 联动）与快捷思考等级切换（受 `supportsThinking` 联动）。
  - 对话附件支持 `.pptx`/`.docx`/`.xlsx`/`.csv`/`.pdf` 实时解析与卡片展示；AI 消息中的 `office-pptx` / `office-docx` / `office-xlsx` 蓝图块自动渲染「一键导出真文件 / 在办公工坊中编辑」卡片；顶部工具栏增加「办公工坊」入口。

## 3. Key Interfaces & Contracts

### 3.1 ModelCapability
```ts
export type ThinkingLevel = 'off' | 'low' | 'medium' | 'high';

export interface ModelCapabilityConfig {
  contextWindow: number;       // e.g. 128000, 200000, 1000000
  maxOutputTokens?: number;    // optional max_tokens
  supportsVision: boolean;
  supportsThinking: boolean;
  thinkingLevel: ThinkingLevel;
  customized?: boolean;        // true if user explicitly overrode preset
}
```

### 3.2 Office Blueprints & Parsed Document
```ts
export interface PptSlideSpec {
  layout: 'cover' | 'section' | 'bullets' | 'two-column' | 'table' | 'summary';
  title: string;
  subtitle?: string;
  bullets?: string[];
  rightBullets?: string[];
  tableHeaders?: string[];
  tableRows?: string[][];
  notes?: string;
}

export interface WordBlockSpec {
  type: 'heading1' | 'heading2' | 'heading3' | 'paragraph' | 'bullets' | 'table' | 'callout';
  text?: string;
  items?: string[];
  headers?: string[];
  rows?: string[][];
}

export interface ExcelSheetSpec {
  name: string;
  headers: string[];
  rows: Array<Array<string | number | { formula: string; value?: string | number }>>;
  freezeHeader?: boolean;
}
```

## 4. Constitution Alignment
- **UI 规范**：严格采用 `#0F172A` / `#1E293B` / `#475569` 石板灰文字、`#F7F8FA` / `#FFFFFF` 底色、`#336699` 钢蓝主色；零紫色、零 `backdrop-blur`、零原生 `alert`/`confirm`/`prompt`。
- **安全规范**：图片单张 ≤ 10MB、最多 4 张；办公文件 ≤ 25MB；Rust 侧防 ZIP 炸弹（解压上限保护）且不引入 `.unwrap()` 在不可信路径。
- **零外部依赖**：纯本地 TypeScript + Rust 标准库/`zip`/`pdf-extract`，无云端文档 API 依赖。
