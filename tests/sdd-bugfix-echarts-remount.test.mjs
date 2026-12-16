import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('EchartsBlock removes redundant 查看配置 and 复制 JSON buttons and dead state', () => {
  const src = read('src/components/EchartsBlock.vue');
  assert.doesNotMatch(src, /查看配置/, '查看配置 button must be removed');
  assert.doesNotMatch(src, /查看图表/, '查看图表 toggle label must be removed');
  assert.doesNotMatch(src, /复制\s*JSON/, '复制 JSON button must be removed');
  assert.doesNotMatch(src, /\bshowRaw\b/, 'showRaw state must be removed');
  assert.doesNotMatch(src, /\bcopySource\b/, 'copySource handler must be removed');
  assert.match(src, /全屏/, '全屏 button must remain available');
});

test('EchartsBlock disposes stale ECharts instance and re-observes DOM when chart container remounts', () => {
  const src = read('src/components/EchartsBlock.vue');
  // Must detect detached/replaced DOM element or disposed instance before reusing chartInst
  assert.match(
    src,
    /chartInst\.getDom\(\)\s*!==\s*el/,
    'renderChart must check chartInst.getDom() !== el so remounted DOM never reuses a detached instance',
  );
  assert.match(
    src,
    /chartInst\.isDisposed\(\)/,
    'renderChart must guard against disposed ECharts instances',
  );
  // ResizeObserver must be attached to the live element (not only once in onMounted)
  assert.match(
    src,
    /function\s+observeChartElement\(|resizeObserver\.disconnect\(\)/,
    'ResizeObserver must reconnect when chart element remounts',
  );
});
