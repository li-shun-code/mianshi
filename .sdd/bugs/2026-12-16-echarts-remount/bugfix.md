# Bugfix Record — 2026-12-16-echarts-remount

## Symptom & Reproduction
- **Symptom**: 在对话工作台的 ECharts 图表卡片（`EchartsBlock.vue`）中，点击「查看配置」后，再点「查看图表」切回时图表区域变为空白无法渲染；同时用户反馈「查看配置」和「复制 JSON」两个按钮无实际意义，应直接移除。
- **Reproduction**:
  1. 渲染任意 `echarts` 代码块。
  2. 点击卡片右上角「查看配置」（触发 `showRaw = true`），再点击「查看图表」（触发 `showRaw = false`）。
  3. 图表容器空白不渲染（同样会在流式输出从 `parseError` 恢复为合法 JSON 时触发）。

## Root Cause
- **File**: `src/components/EchartsBlock.vue`
- **Mechanism**:
  1. 模板使用 `<div v-if="parseError || showRaw">` 与 `<div v-else><div ref="chartRef" /></div>`，切换条件分支时 Vue 会卸载并销毁原 `<div ref="chartRef">` DOM 节点，切回时挂载全新 DOM 节点。
  2. 原 `renderChart()` 仅判断 `if (!chartInst)`，未检查 `chartInst.isDisposed()` 或 `chartInst.getDom() !== el`，导致缓存的 `chartInst` 仍指向已脱离 DOM 树的旧节点，`setOption()` 渲染结果不可见。
  3. `ResizeObserver` 仅在 `onMounted` 中绑定过一次，DOM 重挂载后未重新 `observe` 新节点。
- **Blast Radius**: 排查 `src/components/` 下全部图表组件，仅 `EchartsBlock.vue` 存在 `showRaw` 条件切换与缓存实例未校验 `getDom()` 问题。

## Regression Test
- **File**: `tests/sdd-bugfix-echarts-remount.test.mjs`
- **Tests**:
  - `EchartsBlock removes redundant 查看配置 and 复制 JSON buttons and dead state`
  - `EchartsBlock disposes stale ECharts instance and re-observes DOM when chart container remounts`
- **Red Failure Summary**: 修复前两条测试均失败（检测到残留「查看配置」按钮，且缺少 `chartInst.getDom() !== el` 检查）。

## Fix & Verification
- **Changed Files**:
  - `src/components/EchartsBlock.vue`:
    - 移除「查看配置」（`showRaw`）与「复制 JSON」（`copied`/`copySource`）按钮及相关死代码，仅保留「全屏」操作；
    - 新增 `disposeMainChart()` 与 `observeChartElement(el)`；
    - 在 `renderChart()` 中检查 `chartInst.isDisposed() || chartInst.getDom() !== el`，当 DOM 节点重建或解析失败时自动销毁旧实例、在 `nextTick()` 后绑定新 DOM 并重新挂载 `ResizeObserver`。
  - `tests/sdd-bugfix-echarts-remount.test.mjs`: 新增回归测试。
- **Verification Output**:
  - `node --test tests/sdd-bugfix-echarts-remount.test.mjs tests/sdd-guided-visual-learning.test.mjs` -> `9/9 pass, 0 fail`
  - `npm run build` (`vue-tsc --noEmit && vite build`) -> exit code 0 (`✓ built in 12.91s`)
