# Technical Research — 开源可视化、阅读排版与交互组件选型

## 1. Research Goal
调研成熟开源的 Vue 3 / Web 组件库，替代自研简陋实现，重点解决：
1. **丰富且可交互的可视化图表**（思维导图、关系图、数据/进度图表、架构流程图）。
2. **高质量长文阅读体验**（专业排版、行距呼吸感、代码语法高亮）。

## 2. Codebase Findings
- `package.json` 当前仅安装了 `marked` (`^15.0.6`) 与 `mermaid` (`^12.4.1`)，缺少专业代码高亮库（`highlight.js`）、专业排版插件（`@tailwindcss/typography`）、交互式思维导图（`markmap`）与交互式数据/关系图表库（`echarts`）。
- 现有 `MarkdownWithMermaid.vue` 已具备 Mermaid 渲染、缩放弹窗与 SVG 导出，适合作为流程/时序/ER/状态图底座，但缺乏节点点击交互与思维导图折叠交互。

## 3. Option Comparison

### A. 交互式思维导图 / 知识大纲可视化
| 方案 | 优点 | 缺点/风险 | 结论 |
|---|---|---|---|
| **`markmap-lib` + `markmap-view`** | 专为 Markdown 设计，直接将 `# / ## / -` 转为可点击折叠/展开、缩放拖拽、自适应的交互式 SVG 思维导图，AI 生成零门槛 | 需注意 v0.18 与 `@markmap/*` 包版本兼容性 | **【推荐】** |
| 仅用 Mermaid `mindmap` | 零新增依赖 | 静态渲染，无法点击折叠/展开分支，长图体验差 | 保留作兜底 |

### B. 丰富交互式图表（知识图谱、雷达图、关系图、趋势图）
| 方案 | 优点 | 缺点/风险 | 结论 |
|---|---|---|---|
| **`echarts` (Apache ECharts)** | 成熟度最高，原生支持 `graph` 关系图、`tree` 树图、`radar` 能力雷达图、`sankey` 流向图、`bar/line` 趋势图，自带悬停 Tooltip/缩放/图例交互；AI 仅输出 JSON Option 即可自动布局 | 需按需引入或动态 import 控制首屏体积 | **【推荐】** |
| **`@vue-flow/core`** | Vue 3 节点拖拽画布体验极佳 | 必须提供每个节点的 `(x, y)` 坐标，AI 生成容易节点重叠，需额外引入 dagre 自动布局 | 暂不引入，后期如需可拖拽白板再加 |

### C. 深度阅读排版与代码高亮
| 方案 | 优点 | 缺点/风险 | 结论 |
|---|---|---|---|
| **`@tailwindcss/typography` + `highlight.js`** | Tailwind 官方 `prose` 排版体系（舒适行宽/行高/字号档位），搭配 `highlight.js` 为所有代码块提供专业语法高亮 | 需在 `tailwind.config.js` 注册插件并引入高亮主题 CSS | **【推荐】** |
| 替换 `marked` 为重型编辑器（如 `md-editor-v3`） | 开箱即用 | 与现有 `MarkdownWithMermaid` 缩放/折叠/交互块定制深度耦合，改造成本高 | 不推荐 |

## 4. Risks & Open Questions
- 安装 `echarts` 与 `markmap` 后，建议在组件内按需引入或使用动态 `import()`，保持主包构建体积可控。
- 需确认用户是否同意安装上述 4 个开源包（`@tailwindcss/typography`、`highlight.js`、`markmap-lib` + `markmap-view`、`echarts`），确认后即可锁定技术方案并开始实现。
