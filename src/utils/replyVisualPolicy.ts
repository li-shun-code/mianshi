import { marked } from 'marked';

/** Presentation policy only; this never authorizes a tool or an operation. */
export type ReplyVisualIntent = 'none' | 'auto' | 'explicit' | 'source';
export type ReplyVisualKind = 'mermaid' | 'markmap' | 'echarts' | 'study_steps' | 'study_quiz';

const diagram = '(?:图表|时序图|流程图|架构图|关系图|状态图|思维导图|示意图|数据图|柱状图|条形图|饼图|折线图|对比图|图解|配图|画图|绘图|出图|mermaid|markmap|echarts|diagrams?|flowcharts?|charts?|mind ?maps?)';
const deny = new RegExp(String.raw`(?:别|不要|不用|不需要|无需|禁止|不必|不想看|不画|不放|no\s+|don['’]t\s+|do not\s+|without\s+)[^，。！？、;\n]{0,25}${diagram}|(?:不要|别(?:加|发|放|画)?|不用|无需)图(?:[，。！；,\s]|$)|(?:${diagram}|图)[^，。！？、;\n]{0,8}(?:不要|不用|不必|先不|先别|别画|算了)|不要渲染|文字就行|只(?:用|要|给)文字|text only`, 'i');
const action = new RegExp(String.raw`(?:我(?:需要|想要|想看)|画|绘制|出(?:一|张|个)?|给我(?:看)?|发(?:一|张|个)?|用|加|生成|做|展示|显示|提供|附|show|draw|plot|visuali[sz]e|make|give|add|render)[^，。！？、;\n]{0,22}${diagram}`, 'i');
const presentation = /给我看|回答里|回复[里中]|讲解|解释(?:一下)?|(?:放|贴|发)在这里|show me|in (?:the|your) (?:answer|reply)/i;
const implementation = /(?:实现|开发|接入|更新|增加|添加|加到|补上|集成|部署|修改|改下|写进|加(?:个|一个)?|给.{0,6}加|add|implement|integrate|install|put).{0,25}(?:前端|页面|网页|项目|组件|应用|面板|工作台|代码|文件|仪表盘|app\b|page\b|component|dashboard|repo|file\b)|(?:前端|页面|网页|项目|组件|应用|面板|工作台|仪表盘|app\b|page\b|component|dashboard).{0,22}(?:加|集成|实现|开发|接入|改|add|implement|integrate)/i;
const sourceRequest = new RegExp(String.raw`${diagram}[^，。！？、;\n]{0,18}(?:源码|源代码|代码块|原文|源文件|source(?: code)?)|(?:源码|代码块|原样|source(?: code)?)[^，。！？、;\n]{0,15}${diagram}`, 'i');
const studyCardRequest = /(?:出|来|给|做|安排|设计|制作|生成).{0,12}(?:随堂自测|自测题|小测|测验)|quiz me|practice quiz/i;

export function classifyReplyVisual(mode: string, rawUserText: string): ReplyVisualIntent {
  // Never infer an authorization from an attachment, prior answer or collaborator.
  const tokens = marked.lexer(rawUserText.normalize('NFKC'));
  const pastedVisual = tokens.some(token => token.type === 'code' && isReplyVisualKind((token.lang || '').trim().toLowerCase()));
  const visible = tokens.filter(token => !['blockquote', 'code', 'html'].includes(token.type))
    .map(token => token.raw).join('')
    .replace(/`(?!`)([^`\r\n]+)`/g, (_match, term: string) => /^(?:mermaid|markmap|echarts)$/i.test(term.trim()) ? term : '')
    .trim();
  if (pastedVisual && /报错|语法|原样|修|改|检查|fix|debug|repair/i.test(visible)) return 'source';
  const wantsSource = sourceRequest.test(visible) || /\b(?:mermaid|markmap|echarts)\b.{0,12}(?:语法|模板)/i.test(visible);
  if (deny.test(visible)) return wantsSource ? 'source' : 'none';
  if (wantsSource) return 'source';
  if (studyCardRequest.test(visible)) return 'explicit';
  for (const clause of visible.split(/[，。！？；,\n]/)) {
    if (action.test(clause) && (!implementation.test(clause) || presentation.test(clause))) return 'explicit';
  }
  return mode === 'study' && !(implementation.test(visible) && new RegExp(diagram, 'i').test(visible)) ? 'auto' : 'none';
}

export function visualBudget(intent: ReplyVisualIntent): number {
  return intent === 'auto' ? 1 : intent === 'explicit' ? 4 : 0;
}

// A collaborator's reply is context, not an authorization to render its visuals.
export function keepStageVisualsAsSource(markdown: string): string {
  return marked.lexer(markdown).map(token => {
    if (token.type !== 'code' || !isReplyVisualKind((token.lang || '').trim().toLowerCase())) return token.raw;
    return token.raw.replace(/^( {0,3}(?:`{3,}|~{3,})[ \t]*)\w+/i, '$1visual_source');
  }).join('');
}

export function isReplyVisualKind(input: string): input is ReplyVisualKind {
  return ['mermaid', 'markmap', 'echarts', 'study_steps', 'study_quiz'].includes(input);
}

export function closedVisualFence(raw: string, kind: ReplyVisualKind): boolean {
  const lines = raw.trimEnd().split(/\r?\n/);
  const opening = /^ {0,3}(`{3,}|~{3,})[ \t]*([a-z_]+)[ \t]*$/i.exec(lines[0] ?? '');
  if (lines.length < 3 || !opening || opening[2].toLowerCase() !== kind) return false;
  const closing = /^ {0,3}(`{3,}|~{3,})[ \t]*$/.exec(lines[lines.length - 1] ?? '')?.[1];
  return !!closing && closing[0] === opening[1][0] && closing.length >= opening[1].length;
}

const safeLabel = (value: unknown): value is string =>
  typeof value === 'string' && value.length <= 160 && !/[<>\u0000-\u001f\u007f]/.test(value);

const record = (value: unknown): Record<string, unknown> | null =>
  value !== null && typeof value === 'object' && !Array.isArray(value) ? value as Record<string, unknown> : null;

/** Pick known fields; never pass model-provided options through to ECharts. */
export function safeChartOption(code: string): Record<string, unknown> | null {
  if (code.length > 10000) return null;
  let input: unknown;
  try { input = JSON.parse(code); } catch { return null; }
  const model = record(input);
  const sourceSeries = model?.series;
  if (!model || !Array.isArray(sourceSeries) || !sourceSeries.length || sourceSeries.length > 6) return null;
  const result: Record<string, unknown> = { tooltip: { trigger: 'item', renderMode: 'richText' } };
  const title = record(model.title)?.text;
  if (safeLabel(title)) result.title = { text: title };
  if (model.legend) result.legend = {};
  let needsAxes = false;
  const series: Record<string, unknown>[] = [];
  for (const raw of sourceSeries) {
    const item = record(raw);
    if (!item || !['bar', 'line', 'pie', 'scatter'].includes(String(item.type)) ||
        !Array.isArray(item.data) || !item.data.length || item.data.length > 120) return null;
    const values: unknown[] = [];
    for (const d of item.data) {
      if (typeof d === 'number' && Number.isFinite(d)) values.push(d);
      else if (Array.isArray(d) && d.length === 2 && d.every(n => typeof n === 'number' && Number.isFinite(n))) values.push([...d]);
      else {
        const datum = record(d);
        if (!datum || typeof datum.value !== 'number' || !Number.isFinite(datum.value) || !safeLabel(datum.name)) return null;
        values.push({ name: datum.name, value: datum.value });
      }
    }
    if (item.type !== 'pie') needsAxes = true;
    series.push({ type: item.type, data: values, ...(safeLabel(item.name) ? {name: item.name} : {}) });
  }
  if (needsAxes) {
    for (const name of ['xAxis', 'yAxis']) {
      const axis = record(model[name]);
      const categories = axis?.data;
      if (categories !== undefined && (!Array.isArray(categories) || categories.length > 120 || !categories.every(safeLabel))) return null;
      result[name] = {
        type: Array.isArray(categories) || axis?.type === 'category' ? 'category' : 'value',
        ...(Array.isArray(categories) ? {data: [...categories]} : {}),
        ...(safeLabel(axis?.name) ? {name: axis.name} : {}),
      };
    }
  }
  return {...result, series};
}

export function validateVisual(kind: ReplyVisualKind, code: string): boolean {
  if (!code || code.length > 10000 || code.split(/\r?\n/).length > 150) return false;
  if (kind === 'echarts') return safeChartOption(code) !== null;
  if (kind === 'mermaid') {
    return /^(?:flowchart|graph|sequenceDiagram|stateDiagram(?:-v2)?|classDiagram|erDiagram|mindmap|journey|gantt|pie|timeline)\b/.test(code)
      && !/(?:^[ \t]*---|%%|@\{|(?:^|;)\s*(?:click|link|links|style|classDef|linkStyle)\b|https?\s*:|(?:javascript|vbscript|data|file)\s*:|url\s*\(|!\[|&(?:[a-zA-Z]+|#\w+);|\\)/im.test(code)
      && !/<(?![->])|\bsrc\s*=|\b(?:img|icon):/i.test(code);
  }
  if (kind === 'markmap') {
    return code.split(/\r?\n/).every(line => !line.trim() ||
      /^\s{0,24}(?:#{1,6}|[-*+]|\d{1,3}\.)\s+[^<>\[\]\\&]{1,150}$/.test(line) && !/(?:https?|javascript|data|file)\s*:/i.test(line));
  }
  try {
    const item = record(JSON.parse(code));
    const list = kind === 'study_steps' ? item?.steps : (item?.questions ?? item?.options);
    return Array.isArray(list) && list.length > 0 && list.length <= 12;
  } catch { return false; }
}
