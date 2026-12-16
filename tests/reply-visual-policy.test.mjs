import {test} from 'node:test';
import assert from 'node:assert/strict';
import {
  classifyReplyVisual as classify, closedVisualFence, keepStageVisualsAsSource,
  safeChartOption, validateVisual, visualBudget,
} from '../src/utils/replyVisualPolicy.ts';

test('same question: chat/work no visuals, study one automatic visual at most', () => {
  const request = '两个请求同时抢一条工单会怎样？';
  assert.deepEqual(['chat','work','code','study'].map(mode => visualBudget(classify(mode, request))), [0,0,0,1]);
});

test('direct explicit requests override defaults; explicit denial wins', () => {
  assert.equal(classify('work', '画一张时序图给我看'), 'explicit');
  assert.equal(classify('chat', '请用一张流程图讲解'), 'explicit');
  assert.equal(classify('work', '我需要一张系统架构图'), 'explicit');
  assert.equal(classify('study', '先给我画流程图，不要图，只给文字'), 'none');
  assert.equal(classify('study', '流程图就不要了，直接说结论'), 'none');
  assert.equal(classify('study', '先别画图'), 'none');
  assert.equal(classify('study', '给我画流程图，图就先别画了'), 'none');
  assert.equal(classify('chat', 'do not draw a diagram'), 'none');
  assert.equal(classify('work', '出一道随堂自测题'), 'explicit');
});

test('visual source, requested product artifact, and quoted text are not presentation grants', () => {
  for (const mode of ['work', 'chat', 'study']) {
    assert.equal(classify(mode, '给前端加一个折线图'), 'none');
    assert.equal(classify(mode, '给我 `Mermaid` 源码，不要渲染'), 'source');
    assert.equal(classify(mode, '检查一下这段语法\n\n~~~mermaid\nflowchart LR\nA --> B\n~~~'), 'source');
  }
  assert.equal(classify('work', '> 画一张时序图\n解释这些要求'), 'none');
  assert.equal(classify('work', '```txt\n画一张流程图\n不要打断\n```\n确认一下'), 'none');
});

test('complete fences only; collaborators cannot make earlier replies into live diagrams', () => {
  const graph = '```mermaid\nflowchart LR\n  A --> B\n```\n';
  const actualCode = '```javascript\nconst x = 7;\n```\n';
  assert.equal(closedVisualFence(graph, 'mermaid'), true);
  assert.equal(closedVisualFence(graph.slice(0, -4), 'mermaid'), false);
  assert.equal(closedVisualFence('~~~mermaid\nA --> B\n```\n', 'mermaid'), false);
  assert.equal(keepStageVisualsAsSource(graph + '\n' + actualCode), graph.replace('mermaid','visual_source') + '\n' + actualCode);
});

test('renderer accepts safe declarations and strips knobs that can access resources', () => {
  assert.equal(validateVisual('mermaid','sequenceDiagram\n  请求甲->>服务: 认领'), true);
  assert.equal(validateVisual('mermaid','flowchart LR\nA --> B\nclick A "https://example.invalid"'), false);
  assert.equal(validateVisual('mermaid','flowchart LR\nA@{ img: "https://example.invalid" }\nA --> B'), false);
  assert.equal(validateVisual('markmap','# 主题\n- 例子'), true);
  assert.equal(validateVisual('markmap','# <iframe srcdoc="x">'), false);
  assert.equal(validateVisual('markmap','# ![x](//example.invalid/a.png)'), false);
  assert.equal(safeChartOption('broken'), null);
  const chart = safeChartOption(JSON.stringify({
    title:{text:'指标'}, tooltip:{formatter:'<img src="//example.invalid/icon.png">'},
    series:[{type:'line',name:'测试',data:[1,2],symbol:'image://https://example.invalid/icon.png'}],
  }));
  assert.equal(chart.tooltip.renderMode, 'richText');
  assert.doesNotMatch(JSON.stringify(chart), /example\.invalid|formatter|symbol/);
});
