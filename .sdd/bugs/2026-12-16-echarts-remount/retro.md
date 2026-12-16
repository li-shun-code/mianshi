# Bugfix Retrospective — 2026-12-16-echarts-remount

## Bug Summary
`EchartsBlock.vue` 在条件分支（`v-if` / `v-else`）导致图表容器 DOM 卸载重挂载后，复用了绑定在已脱离 DOM 节点上的旧 `ECharts` 实例，造成图表切回空白；同时按用户要求清除了无意义的「查看配置」与「复制 JSON」按钮。

## Root Cause & Escape Analysis
- **Root Cause Category**: 第三方命令式 DOM 实例生命周期与 Vue `v-if` 条件渲染不同步（Detached DOM Instance Reuse）。
- **Why It Escaped Earlier**: 既有测试（`tests/sdd-guided-visual-learning.test.mjs`）仅静态断言了 `echarts` / `ResizeObserver` / `JSON.parse` 的存在，未覆盖 `v-if` 切换或流式 `parseError` 恢复后 DOM 重挂载的实例一致性检查。
- **Blast Radius Check**: 已检索 `src/components/` 中全部图表/渲染组件，`showRaw` 仅存在于 `EchartsBlock.vue`；但未来新增任何封装 Canvas/SVG 命令式库（ECharts、Markmap、Mermaid、XTerm 等）的组件都可能踩中同类坑。

## Regression Coverage Added
- `tests/sdd-bugfix-echarts-remount.test.mjs`：锁定「查看配置 / 复制 JSON」已移除，并强制断言 `chartInst.getDom() !== el`、`chartInst.isDisposed()` 与 `ResizeObserver` 重绑定逻辑。

## Similar-Risk Checklist
- 任何在 Vue 组件中持有 `echarts.init` / `Markmap.create` / `ResizeObserver` 引用的组件，凡外层存在 `v-if` 条件分支（含 `loading` / `parseError` 占位分支），每次渲染前必须校验目标 DOM 与已绑定 DOM 是否一致，并在卸载分支时及时 `dispose()` / `disconnect()`。

## Proposed Constitution Updates
1. **【推荐】命令式 DOM 实例重挂载防呆规范**（Status: Applied）：封装 ECharts / Markmap / Canvas 等命令式渲染库且存在 `v-if` 占位分支的 Vue 组件，初始化前必须校验 `inst.isDisposed() || inst.getDom() !== el` 并在不一致时先 `dispose()` 再重建，同时同步重绑定 `ResizeObserver`。
