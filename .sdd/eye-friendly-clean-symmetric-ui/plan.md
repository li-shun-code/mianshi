# Technical Plan — eye-friendly-clean-symmetric-ui

## 1. Architecture & Design Strategy
1. **全局 Design Token 降饱和（`src/styles/main.css`）**：
   - 将 Element Plus 主色 `--el-color-primary` 从高饱和钴蓝 `#2563eb` 统一收敛为柔和护眼钢蓝 `#336699`（衍生色：`light-3: #5b87b2`, `light-5: #85a8ca`, `light-7: #b4cbe0`, `light-8: #dce7f2`, `light-9: #f0f5fa`, `dark-2: #28527a`）。
   - 全局背景 `.bg-blue-mesh` 与 `body` 改为温和中性浅灰白 `#f7f8fa`，去掉冷色调蓝色径向渐变光斑；`.app-card` 统一 `1px solid #e5e7eb` 与极轻阴影；`.md-body code` 改为柔和中性灰底深灰字（`#f1f5f9` / `#334155`）。
   - 同步更新 `.sdd/constitution.md` 的 UI 标准条款，保持零紫色与零原生弹窗红线不变。
2. **阅读与图表组件去蓝字刺眼（`MarkdownWithMermaid.vue` + 3 个交互块组件）**：
   - `MarkdownWithMermaid.vue`：`h3` 改为 `#1e293b`；行内 `code` 改为 `#f1f5f9` 底 + `#334155` 字 + `1px solid #e2e8f0`；表格 `th` 改为 `#f8fafc` 底 + `#334155` 字；引用块改为灰蓝细线 `#94a3b8`。
   - Mermaid `themeVariables` 改为柔和中性灰白节点 + `#64748b` / `#475569` 连线与边框 + `#0f172a` 文字。
   - `MarkmapBlock.vue`、`EchartsBlock.vue`、`InteractiveStudyBlock.vue` 及 Mermaid 容器顶栏统一为 `bg-slate-50/90` + `border-slate-200` + `text-slate-700`，彻底消除大面积蓝底蓝字。
3. **侧栏与高频工作台清爽对称重构**：
   - `App.vue`：导航激活态采用 `bg-slate-100/90 text-slate-900 font-semibold` + 左侧 `3px` 钢蓝指示条（`bg-[#336699]`），图标采用柔和灰/钢蓝；收口 Brand 与底部设置卡片的留白与徽标配色。
   - `ProjectsView.vue`：统一左/中/右三栏顶栏为等高 `h-12`（`48px`）与 `border-b border-slate-200/80`；文档顶栏仅保留核心高频操作，将导出 Markdown、关联简历、编辑项目、删除文档收进 `el-dropdown`「更多」菜单；聊天快捷芯片改为单行轻量横向胶囊；清除目录树/大纲/小结中的刺眼蓝字。
   - `TodayView.vue` / `KnowledgeView.vue` / `PracticeView.vue` / `LibraryView.vue`：指标卡等高对称网格，`KnowledgeView` 顶栏次要按钮收入 `el-dropdown`「更多」菜单、左侧目录选中态改用柔和浅灰高对比，抽屉与卡片全面消除刺眼蓝字。

## 2. Target Files
- `.sdd/constitution.md`
- `src/styles/main.css`
- `src/components/MarkdownWithMermaid.vue`
- `src/components/MarkmapBlock.vue`
- `src/components/EchartsBlock.vue`
- `src/components/InteractiveStudyBlock.vue`
- `src/App.vue`
- `src/views/ProjectsView.vue`
- `src/views/TodayView.vue`
- `src/views/KnowledgeView.vue`
- `src/views/PracticeView.vue`
- `src/views/LibraryView.vue`
- `tests/sdd-eye-friendly-clean-symmetric-ui.test.mjs`（新建本特性契约测试）
- `tests/sdd-ui-stealth-outline-updater.test.mjs`（若顶栏圆形按钮收敛至下拉菜单需对齐断言，保留等价能力校验）

## 3. Constitution & Consistency Audit (Analyze)
- **AC Coverage**: AC-1 → T-001；AC-2 → T-002；AC-3 → T-003；AC-4 → T-004；AC-5 & AC-6 → T-005（100% 覆盖）。
- **Decision Compliance**: 完整落实 DEC-001（石墨灰+钢蓝）、DEC-002（全局核心工作台）、DEC-003（顶栏收敛+三栏等高对称+单行芯片）、DEC-004（独立先做护眼 UI）。
- **Security & Red Lines**: 零紫色、零原生弹窗、不改 Rust 后端与沙箱边界。
