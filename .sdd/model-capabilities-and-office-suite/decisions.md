# Decisions — model-capabilities-and-office-suite

## DEC-001: 暂停旧任务并优先启动「模型能力配置 + 办公文档套件」
- **Date**: 2026-12-16
- **Context**: 上一个 SDD 任务 `real-business-closure-and-behavioral-tests` 刚进入 `TDD_RED` 阶段（尚未修改任何业务代码），此时用户提出高优先级新需求。
- **Decision**: 暂存 `real-business-closure-and-behavioral-tests` 至 `state.json` 历史记录以便后续恢复，优先切换到新特性 `model-capabilities-and-office-suite`。
- **Rejected Alternatives**: 先完成旧任务 T-001~T-006 再启动新功能；合并为单一庞大任务。
- **Impact**: `.sdd/state.json` 切换 `active_feature` 为 `model-capabilities-and-office-suite`。

## DEC-002: 按「供应商 + 模型名」粒度独立配置模型能力并内置主流预设
- **Date**: 2026-12-16
- **Context**: 同一 AI 供应商（如 OpenRouter / OneAPI / OpenAI / Anthropic / Google / DeepSeek）下往往挂载多个不同能力模型，仅按 Provider 维度配置无法精确控制上下文、视觉与思考等级。
- **Decision**: 参考 Cherry Studio / Cursor 的「供应商 + 模型名」独立能力配置模式，内置主流模型默认能力表（GPT-4o/4.1/o1/o3/o4、Claude 3.5/3.7/4、Gemini 2.5/2.0、DeepSeek R1/V3、Qwen3/2.5-VL 等），允许用户对任意模型手动覆盖「上下文窗口（tokens）」「最大输出（max_tokens）」「是否支持图片（Vision）」「是否支持深度思考与默认思考等级（off/low/medium/high）」，并在切换模型时自动联动上下文进度条、图片上传/粘贴入口及后端请求参数。
- **Rejected Alternatives**: 仅按 Provider 级别配置一组参数。
- **Impact**: 模型配置存储、`ModelSwitcher`、`AiSettingsView`、上下文监测条、对话图片附件逻辑及 `ai_engine.rs` 推理请求参数。

## DEC-003: 纯本地完整办公文档读写与处理闭环（PPT / Word / Excel）
- **Date**: 2026-12-16
- **Context**: 用户需要参考市面主流桌面 AI 办公助手（WPS AI / Kimi / ChatGPT / Claude / Manus），同时覆盖「生成」与「处理」PPT / Word / Excel 办公文件。
- **Decision**: 构建纯本地、零云端依赖的完整真文件闭环：
  1. 对话内支持直接上传/拖拽/选择 `.pptx`、`.docx`、`.xlsx`、`.csv`、`.pdf` 文件并提取结构化文本/表格/幻灯片内容作为上下文；
  2. 支持在对话及独立「办公文档工坊」面板中，由 AI 或结构化模板生成标准、可被 PowerPoint / Word / Excel / WPS / LibreOffice 正常打开编辑的真实 `.pptx`、`.docx`、`.xlsx` 文件（非伪装 HTML/纯文本改后缀）；
  3. 独立「办公文档工坊」支持对已导入的办公文档执行 AI 处理（内容改写/润色、要点汇总、提取结构化表格、格式互转如 Word↔PPT / Excel→汇报PPT / 数据清洗重排）并导出为新文件。
- **Rejected Alternatives**: 仅在对话内单向导出、不做独立处理面板。
- **Impact**: Rust 后端办公文档解析/导出命令与 Web 局域网接口、前端办公文档生成器与处理工坊、对话附件上传与图片多模态入口。

## DEC-004: 锁定需求规格进入技术设计
- **Date**: 2026-12-16
- **Context**: 用户确认 `spec.md`（AC-1 ~ AC-7）与全部需求范围（“都做”）。
- **Decision**: 锁定 `.sdd/model-capabilities-and-office-suite/spec.md`，进入 `PLAN_DRAFTING` / `PLAN_REVIEW` 阶段。
- **Rejected Alternatives**: 无。
- **Impact**: `spec_approved = true`，起草 `plan.md` 与 `tasks.md`。

## DEC-005: 锁定技术方案与原子任务，启动 TDD 执行
- **Date**: 2026-12-16
- **Context**: 用户回复“确认”通过 `plan.md` 与 `tasks.md`（T-001 ~ T-006）。
- **Decision**: 锁定方案，`plan_approved = true`，从 `T-001` 开始执行 Per-Task Red → Green → Review 循环。
- **Rejected Alternatives**: 无。
- **Impact**: 进入 `TDD_RED`，当前任务 `T-001`。
