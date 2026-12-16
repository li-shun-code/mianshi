# Atomic Tasks — ai-agent-resilience-subagent-and-long-block-collapse

- [x] T-001: 实现 OpenAI SSE 流式聚合解析与 `length` 截断自动续写
  - **ACs**: AC-1, AC-2
  - **Files**: `src-tauri/src/ai_engine.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml openai_sse`
  - **Depends on**: None

- [x] T-002: 升级 OpenAI 工具循环至 32 轮全程流式、旧工具输出裁剪与自主 `delegate_subagent`（隔离上下文 + 受限并行）
  - **ACs**: AC-1, AC-3, AC-4
  - **Files**: `src-tauri/src/ai_engine.rs`, `src-tauri/src/commands.rs`
  - **Verify**: `cargo test --manifest-path src-tauri/Cargo.toml`
  - **Depends on**: T-001

- [x] T-003: 升级 `ToolActivityTimeline.vue` 支持子 Agent 委派与自动续写步骤可视化
  - **ACs**: AC-5
  - **Files**: `src/components/ToolActivityTimeline.vue`, `tests/sdd-agent-resilience-and-modes.test.mjs`
  - **Verify**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs`
  - **Depends on**: None

- [x] T-004: 实现 `MarkdownWithMermaid.vue` 超长代码块、Mermaid 图表与表格统一限高及展开/收起
  - **ACs**: AC-6
  - **Files**: `src/components/MarkdownWithMermaid.vue`, `tests/sdd-agent-resilience-and-modes.test.mjs`
  - **Verify**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs`
  - **Depends on**: None

- [x] T-005: 实现聊天区超长 AI 回复折叠收敛（`CollapsibleAiMessage.vue` 接入 `ProjectsView.vue` & `ResumeView.vue`）
  - **ACs**: AC-7
  - **Files**: `src/components/CollapsibleAiMessage.vue`, `src/views/ProjectsView.vue`, `src/views/ResumeView.vue`, `tests/sdd-agent-resilience-and-modes.test.mjs`
  - **Verify**: `node --test tests/sdd-agent-resilience-and-modes.test.mjs`
  - **Depends on**: T-004

- [x] T-006: 将隐身模式升级为「学习模式 / 面试模式」双模式并实现菜单隐藏、项目管理与总览去面试化
  - **ACs**: AC-8, AC-9, AC-7
  - **Files**: `src/utils/stealthStore.ts`, `src/App.vue`, `src/components/SettingsModal.vue`, `src/views/ProjectsView.vue`, `src/views/TodayView.vue`, `tests/sdd-agent-resilience-and-modes.test.mjs`
  - **Verify**: `node --test tests/sdd-*.test.mjs && npm run build && cargo test --manifest-path src-tauri/Cargo.toml`
  - **Depends on**: None
