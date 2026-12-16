# Specification — model-capabilities-and-office-suite

## 1. Goal
将智面 AI 桌面版（DevNote Studio）升级为具备主流桌面 AI 体验的两大核心能力：
1. **模型级能力精细配置与自动联动**：支持按「供应商 + 模型名」独立设置上下文长度（Context Window）、最大输出、是否支持图片（Vision）与思考等级（Reasoning Effort），并与对话上下文进度条、图片上传/多模态请求、模型思考参数全面联动。
2. **纯本地 PPT / Word / Excel 办公文档生成与处理闭环**：支持真实可编辑的 `.pptx`、`.docx`、`.xlsx` 文件解析、AI 生成、二次加工（改写、汇总、表格提取、跨格式互转）与本地导出，让用户在对话内与独立「办公文档工坊」中直接完成日常办公交付。

## 2. Non-Goals
- 不依赖任何外部付费云端文档转换 API、不引入云端后端服务器或 WPS/Office 本地 COM 自动化依赖（保持纯客户端、跨平台 macOS/Windows 可运行）。
- 不构建完整的 WYSIWYG 富文本/幻灯片像素级拖拽编辑器（如完整版 PowerPoint/Excel 界面）；「办公文档工坊」聚焦 AI 驱动的结构化预览、大纲/表格编辑、改写、格式互转与标准文件导出。
- 不在本特性中改动已暂停的 `real-business-closure-and-behavioral-tests` 任务内容（保留其 `.sdd/` 资产待后续恢复）。

## 3. Requirements

### 3.1 模型能力精细配置（Context / Vision / Thinking）
- **R-1（按模型独立配置 + 主流预设）**：
  - 系统内置主流模型能力预设表（覆盖 OpenAI GPT-4o / GPT-4.1 / o1 / o3 / o4-mini、Anthropic Claude 3.5 / 3.7 / 4、Google Gemini 2.0 / 2.5、DeepSeek R1 / V3、Qwen3 / Qwen2.5-VL、GLM / Kimi 等常见前缀匹配）。
  - 用户可在「AI 引擎设置」与快捷「模型切换器」中，针对当前「供应商 + 模型名」查看并覆盖以下配置：
    - `contextWindow`（上下文窗口，如 32K / 64K / 128K / 200K / 1M，支持自定义整数）
    - `maxOutputTokens`（可选最大输出 token）
    - `supportsVision`（是否支持图片输入，布尔开关）
    - `supportsThinking`（是否支持深度思考，布尔开关）
    - `thinkingLevel`（默认思考等级：`off` | `low` | `medium` | `high`）
  - 配置按 `providerId + modelName` 持久化（支持桌面端与 Web 局域网 KV 同步），切换模型时自动恢复对应配置。
- **R-2（前端交互自动联动）**：
  - 对话区上下文用量条（`contextInspector`）自动采用当前模型的 `contextWindow`，不再写死单一固定上限。
  - 当当前模型 `supportsVision === true` 时，对话输入框展示图片上传/剪贴板粘贴/拖拽图片预览能力；当 `supportsVision === false` 时，明确禁用或提示当前模型不支持图片输入并给出快速开启/切换模型入口。
  - 当当前模型 `supportsThinking === true` 时，对话输入栏展示快捷「思考等级」选择器（`关闭 / 低 / 中 / 高`），支持单次会话实时切换；不支持时自动隐藏或置灰提示。
- **R-3（后端推理请求真实生效）**：
  - OpenAI 兼容 API 请求根据传入的 `thinkingLevel` 自动注入对应思考参数（如 `reasoning_effort` 对 OpenAI/o-series/兼容接口，或 `thinking` budget / `enable_thinking` 兼容字段）；`off` 时不发送或显式关闭。
  - 当消息携带图片附件且当前模型开启视觉能力时，按标准 OpenAI Multimodal `content: [{ type: "text", ... }, { type: "image_url", image_url: { url: "data:image/...;base64,..." } }]` 格式真实发送给模型；图片体积/数量超限时给出清晰错误提示。

### 3.2 PPT / Word / Excel 办公文档生成与处理闭环
- **R-4（真文件解析：对话内 & 工坊通用）**：
  - 支持读取与解析本地 `.docx`（段落、标题层级、表格）、`.xlsx`（多工作表名、行列单元格数据）、`.pptx`（逐页幻灯片标题、文本与备注）、`.csv`、`.pdf` 为结构化文档对象（含元信息、章节/工作表/页列表与纯文本摘要）。
  - 在对话区上传或拖拽上述办公文件时，自动解析结构化内容注入上下文并展示清晰的文件类型卡片（页数/工作表数/字数）。
- **R-5（真文件生成：标准可编辑 `.pptx` / `.docx` / `.xlsx`）**：
  - 生成的文件必须是严格符合 OOXML 标准（ZIP + XML 结构完整、可被 PowerPoint / Word / Excel / WPS / LibreOffice 正常打开编辑）的真实二进制文档，严禁生成伪装 HTML 或纯文本改后缀文件。
  - **PPT（`.pptx`）**：支持封面页、目录/章节页、多要点正文页、双栏对比页、数据表格页、总结页，支持商务简洁配色主题（遵守宪法护眼蓝灰/中性配色，无刺眼紫）。
  - **Word（`.docx`）**：支持文档标题、元信息、多级标题（H1/H2/H3）、正文段落、项目符号/编号列表、标准表格与高亮要点框。
  - **Excel（`.xlsx`）**：支持多工作表（Sheets）、冻结/加粗表头样式、自动列宽、数值/文本/公式单元格（如 `SUM` / `AVERAGE`）与汇总行。
  - 支持在对话中通过自然语言或快捷指令触发 AI 生成办公文档蓝图（JSON Schema），自动渲染预览卡片并提供一键保存/下载真文件。
- **R-6（独立「办公文档工坊」处理面板）**：
  - 在工作台提供独立入口打开「办公文档工坊」面板（支持桌面端与 Web 端）。
  - 支持两大核心模式：
    1. **AI 从零生成**：输入主题/需求或粘贴素材，选择目标格式（PPT / Word / Excel）、页数或结构风格，由 AI 生成可编辑的结构化大纲/表格预览，用户微调后一键导出标准真文件。
    2. **导入文档二次处理**：导入本地 `.pptx` / `.docx` / `.xlsx` / `.csv` / `.pdf`，展示结构化预览（幻灯片列表 / 章节与表格 / 多工作表网格），支持一键执行主流办公 AI 操作：
       - **智能汇总/提炼**（生成会议纪要、执行摘要、核心洞察）
       - **内容改写/润色/扩写/翻译**（保留原有结构）
       - **跨格式互转**（Word/PDF → PPT 汇报大纲、Excel 数据 → PPT 分析汇报或 Word 报告、Word/PPT → Excel 结构化台账）
       - **表格清洗与公式补充**（Excel 补齐汇总行、分类统计、异常提示）
       - 处理完成后支持直接导出为目标格式的标准 `.pptx` / `.docx` / `.xlsx` 真文件。

## 4. Edge Cases & Constraints
- **宪法合规**：UI 严格遵循护眼石板灰配色（`#0F172A` / `#1E293B` / `#475569` + `#F7F8FA` / `#FFFFFF` + `#336699`），**零紫色、零 `backdrop-blur`、零原生 `alert`/`confirm`/`prompt`**（统一使用 Element Plus）。
- **安全边界**：解析办公文档与保存文件时校验路径与文件大小上限（单文件默认 ≤ 25MB，单张图片 ≤ 10MB），防止 ZIP 炸弹或恶意路径穿越；Rust 侧严禁对不可信输入使用 `.unwrap()`。
- **向后兼容**：老用户的已有 AI Provider 无需迁移即可自动匹配内置模型默认能力表；未配置自定义覆盖时无缝回退到预设值或安全默认值（128K 上下文、视觉按模型推断、思考等级按模型推断）。
- **无 AI 引擎降级**：当未配置可用 AI 引擎时，「办公文档工坊」仍允许手动编辑模板/导入解析/直接导出真实 `.pptx`/`.docx`/`.xlsx` 文件，并在触发 AI 生成/改写时给出明确配置引导。

## 5. Acceptance Criteria
- **AC-1（模型能力配置与预设推导）**：给定任意 `providerId + modelName`，系统能正确返回内置预设能力（如 `gpt-4o` 默认 128K + 视觉开启、`deepseek-reasoner` 默认支持思考、`claude-3-7-sonnet` 默认 200K + 视觉 + 思考），用户手动覆盖上下文/视觉/思考等级后持久化生效，切换模型后自动切换回各自配置。
- **AC-2（前端上下文、图片与思考等级联动）**：切换不同模型配置后，对话区上下文进度条上限实时同步为该模型的 `contextWindow`；`supportsVision` 切换实时控制图片上传/粘贴入口可用性；`supportsThinking` 与 `thinkingLevel` 实时控制输入栏思考等级选择器并透传到请求参数。
- **AC-3（后端多模态图片与思考等级透传）**：Rust `ai_engine.rs` 与 `commands.rs` 在构建请求体时，当传入 `thinking_level`（`low`/`medium`/`high`）时正确注入思考参数；当传入图片附件且允许视觉时构建标准 `image_url` 多模态消息体，并在取消流时正常响应中断。
- **AC-4（真文件解析闭环）**：解析真实的 `.docx`、`.xlsx`、`.pptx`、`.csv` 文件，能准确提取出标题、段落、表格行列、工作表名称及逐页幻灯片文案，并在损坏文件或超大文件时返回清晰错误而非崩溃。
- **AC-5（真文件生成与 OOXML 真实性校验）**：生成 `.pptx`、`.docx`、`.xlsx` 文件并写出二进制流后，用真实的 ZIP/XML 解压校验验证其为标准 OOXML 结构（包含 `[Content_Types].xml`、对应 `ppt/slides/slide1.xml` / `word/document.xml` / `xl/worksheets/sheet1.xml` 且包含用户实际内容，Excel 公式与多工作表完整），而非伪造文本文件。
- **AC-6（办公文档工坊与对话联动）**：用户既可在对话区直接上传办公文件或通过 AI 蓝图卡片一键导出真文件，也可打开「办公文档工坊」完成「从零生成」与「导入 → 改写/汇总/跨格式互转 → 导出」完整交互，且 Web 局域网模式同样支持相关命令。
- **AC-7（真实行为测试与构建门禁）**：新增真实行为测试套件验证模型能力 store 推导/覆盖/持久化、上下文上限联动、真实生成并解压校验 `.pptx`/`.docx`/`.xlsx` 二进制内容与往返解析（generate → parse round-trip）、以及后端协议契约；全量 `node --test tests/sdd-*.test.mjs` 与 `npm run build`（`vue-tsc --noEmit && vite build`）100% 通过。
