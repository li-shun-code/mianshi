import type { LearningNodeStatus, ProjectWorkspaceAction } from './projectStore';

export interface ParsedLearningOutlineItem {
  title: string;
  goal?: string;
  status?: LearningNodeStatus;
  summary?: string;
}

export interface ParsedLearningSummary {
  title: string;
  takeaways: string;
  openQuestions?: string;
}

export interface ParsedWorkspaceReply {
  displayMarkdown: string;
  actions: ProjectWorkspaceAction[];
  hasActionBlock: boolean;
  learningOutline?: ParsedLearningOutlineItem[];
  learningOutlineReplace?: boolean;
  learningSummary?: ParsedLearningSummary;
}

export interface StreamingWorkspaceView {
  visibleMarkdown: string;
  inActionBlock: boolean;
  liveHints: string[];
}

const VALID_TYPES = new Set([
  'create_dir',
  'create_doc',
  'update_doc',
  'append_doc',
  'move_doc',
  'rename_dir',
  'delete_doc',
]);

function coerceAction(raw: unknown): ProjectWorkspaceAction | null {
  if (!raw || typeof raw !== 'object') return null;
  const obj = raw as Record<string, unknown>;
  const type = String(obj.type || obj.action || '').trim().toLowerCase();
  if (!VALID_TYPES.has(type)) return null;

  if (type === 'create_dir') {
    const path = String(obj.path || obj.directory || obj.dir || '').trim();
    return path ? { type: 'create_dir', path } : null;
  }

  if (type === 'create_doc' || type === 'update_doc' || type === 'append_doc') {
    const path = typeof obj.path === 'string' ? obj.path.trim() : '';
    const directory =
      typeof obj.directory === 'string'
        ? obj.directory.trim()
        : typeof obj.group === 'string'
          ? obj.group.trim()
          : '';
    const title = typeof obj.title === 'string' ? obj.title.trim() : '';
    const content = typeof obj.content === 'string' ? obj.content : '';
    if (!path && !title) return null;
    return {
      type,
      path: path || undefined,
      directory: directory || undefined,
      title: title || undefined,
      content,
    };
  }

  if (type === 'move_doc') {
    const fromPath = String(obj.fromPath || obj.from || obj.source || '').trim();
    const toPath =
      typeof obj.toPath === 'string'
        ? obj.toPath.trim()
        : typeof obj.to === 'string'
          ? obj.to.trim()
          : '';
    const toDirectory = typeof obj.toDirectory === 'string' ? obj.toDirectory.trim() : undefined;
    const toTitle = typeof obj.toTitle === 'string' ? obj.toTitle.trim() : undefined;
    if (!fromPath || (!toPath && toDirectory === undefined && !toTitle)) return null;
    return { type: 'move_doc', fromPath, toPath: toPath || undefined, toDirectory, toTitle };
  }

  if (type === 'rename_dir') {
    const fromPath = String(obj.fromPath || obj.from || '').trim();
    const toPath = String(obj.toPath || obj.to || '').trim();
    if (!fromPath || !toPath) return null;
    return { type: 'rename_dir', fromPath, toPath };
  }

  if (type === 'delete_doc') {
    const path = String(obj.path || obj.title || '').trim();
    if (!path) return null;
    return { type: 'delete_doc', path };
  }

  return null;
}

function repairLooseJson(input: string): string {
  // 去掉尾随逗号，并将字符串字面量内部的未转义换行符修复为 \n
  let out = '';
  let inStr = false;
  let escaped = false;
  for (let i = 0; i < input.length; i++) {
    const ch = input[i];
    if (inStr) {
      if (escaped) {
        out += ch;
        escaped = false;
      } else if (ch === '\\') {
        out += ch;
        escaped = true;
      } else if (ch === '"') {
        out += ch;
        inStr = false;
      } else if (ch === '\n') {
        out += '\\n';
      } else if (ch === '\r') {
        // drop CR inside JSON string
      } else {
        out += ch;
      }
    } else {
      if (ch === '"') inStr = true;
      out += ch;
    }
  }
  return out.replace(/,\s*([}\]])/g, '$1');
}

function tryParseActionsJson(rawJson: string): ProjectWorkspaceAction[] {
  const cleaned = rawJson
    .trim()
    .replace(/^```(?:json)?\s*/i, '')
    .replace(/```\s*$/i, '')
    .trim();
  if (!cleaned) return [];

  let parsed: unknown;
  try {
    parsed = JSON.parse(cleaned);
  } catch {
    try {
      parsed = JSON.parse(repairLooseJson(cleaned));
    } catch {
      return [];
    }
  }

  const list = Array.isArray(parsed)
    ? parsed
    : parsed && typeof parsed === 'object' && Array.isArray((parsed as { actions?: unknown[] }).actions)
      ? (parsed as { actions: unknown[] }).actions
      : parsed && typeof parsed === 'object'
        ? [parsed]
        : [];

  const out: ProjectWorkspaceAction[] = [];
  for (const item of list) {
    const coerced = coerceAction(item);
    if (coerced) out.push(coerced);
  }
  return out;
}

function parseXmlAttr(attrs: string, name: string): string {
  const re = new RegExp(`\\b${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`, 'i');
  const m = attrs.match(re);
  return (m?.[1] ?? m?.[2] ?? '').trim();
}

function parseLearningOutlineBody(body: string): ParsedLearningOutlineItem[] {
  const trimmed = body.trim();
  if (!trimmed) return [];
  try {
    const parsed = JSON.parse(trimmed);
    const arr = Array.isArray(parsed) ? parsed : Array.isArray(parsed?.outline) ? parsed.outline : [];
    return arr
      .filter((x: unknown): x is Record<string, unknown> => Boolean(x && typeof x === 'object'))
      .map((x: Record<string, unknown>) => {
        const rawStatus = String(x.status || 'pending').toLowerCase();
        const status: LearningNodeStatus =
          rawStatus === 'mastered' || rawStatus === 'done'
            ? 'mastered'
            : rawStatus === 'in_progress' || rawStatus === 'learning'
              ? 'in_progress'
              : 'pending';
        return {
          title: String(x.title || '').trim(),
          goal: typeof x.goal === 'string' ? x.goal.trim() : '',
          status,
          summary: typeof x.summary === 'string' ? x.summary.trim() : undefined,
        };
      })
      .filter((x: ParsedLearningOutlineItem) => Boolean(x.title));
  } catch {
    const items: ParsedLearningOutlineItem[] = [];
    for (const line of trimmed.split(/\r?\n/)) {
      const m = line.match(/^\s*(?:[-*]|\d+\.)\s*(?:\[([ xX~])\]\s*)?(.+)$/);
      if (!m) continue;
      const mark = (m[1] || '').toLowerCase();
      const status: LearningNodeStatus =
        mark === 'x' ? 'mastered' : mark === '~' ? 'in_progress' : 'pending';
      const rest = m[2].trim();
      const sepIdx = rest.search(/[:：]/);
      const title = (sepIdx > 0 ? rest.slice(0, sepIdx) : rest).replace(/\*\*/g, '').trim();
      const goal = sepIdx > 0 ? rest.slice(sepIdx + 1).trim() : '';
      if (title) items.push({ title, goal, status });
    }
    return items;
  }
}

export function parseWorkspaceReply(raw: string): ParsedWorkspaceReply {
  const text = raw || '';
  const actions: ProjectWorkspaceAction[] = [];
  let hasActionBlock = false;
  let learningOutline: ParsedLearningOutlineItem[] | undefined;
  let learningOutlineReplace = false;
  let learningSummary: ParsedLearningSummary | undefined;
  let stripped = text;

  // 0. 解析 Hermes 式学习大纲与阶段小结标签
  stripped = stripped.replace(
    /<learning_outline\b([^>]*)>([\s\S]*?)<\/learning_outline>/gi,
    (_m, attrs: string, body: string) => {
      const parsed = parseLearningOutlineBody(body);
      if (parsed.length > 0) {
        learningOutline = [...(learningOutline || []), ...parsed];
        if (parseXmlAttr(attrs, 'mode').toLowerCase() === 'replace') {
          learningOutlineReplace = true;
        }
        return '';
      }
      return _m;
    },
  );

  stripped = stripped.replace(
    /<learning_summary\b([^>]*)>([\s\S]*?)<\/learning_summary>/gi,
    (_m, attrs: string, body: string) => {
      const attrTitle = parseXmlAttr(attrs, 'title');
      const trimmed = body.trim();
      if (!trimmed) return _m;
      try {
        const obj = JSON.parse(trimmed) as Record<string, unknown>;
        learningSummary = {
          title: String(obj.title || attrTitle || '阶段学习小结').trim(),
          takeaways: String(obj.takeaways || obj.summary || trimmed).trim(),
          openQuestions: typeof obj.openQuestions === 'string' ? obj.openQuestions.trim() : undefined,
        };
      } catch {
        learningSummary = {
          title: attrTitle || '阶段学习小结',
          takeaways: trimmed,
        };
      }
      return '';
    },
  );

  // 1. 优先解析零转义 XML 标签协议（对长 Markdown / Mermaid 100% 稳定）
  // <workspace_dir path="核心架构/订单域" /> 或 <workspace_dir path="..."></workspace_dir>
  stripped = stripped.replace(
    /<workspace_dir\b([^>]*?)(?:\/>|><\/workspace_dir>)/gi,
    (_m, attrs: string) => {
      const p = parseXmlAttr(attrs, 'path') || parseXmlAttr(attrs, 'dir');
      if (p) {
        hasActionBlock = true;
        actions.push({ type: 'create_dir', path: p });
        return '';
      }
      return _m;
    },
  );

  // <workspace_doc action="create|update|append" path="核心架构/订单域/支付链路">...原生Markdown...</workspace_doc>
  stripped = stripped.replace(
    /<workspace_doc\b([^>]*)>([\s\S]*?)<\/workspace_doc>/gi,
    (_m, attrs: string, body: string) => {
      const p = parseXmlAttr(attrs, 'path') || parseXmlAttr(attrs, 'title');
      const dir = parseXmlAttr(attrs, 'directory') || parseXmlAttr(attrs, 'dir');
      const actRaw = (parseXmlAttr(attrs, 'action') || parseXmlAttr(attrs, 'mode') || 'create').toLowerCase();
      const type: 'create_doc' | 'update_doc' | 'append_doc' =
        actRaw === 'append' || actRaw === 'append_doc'
          ? 'append_doc'
          : actRaw === 'update' || actRaw === 'update_doc'
            ? 'update_doc'
            : 'create_doc';
      if (p) {
        hasActionBlock = true;
        actions.push({
          type,
          path: p,
          directory: dir || undefined,
          content: body.replace(/^\r?\n/, '').replace(/\r?\n$/, ''),
        });
        return '';
      }
      return _m;
    },
  );

  // <workspace_move from="旧路径" to="新路径" />
  stripped = stripped.replace(
    /<workspace_move\b([^>]*?)(?:\/>|><\/workspace_move>)/gi,
    (_m, attrs: string) => {
      const fromPath = parseXmlAttr(attrs, 'from') || parseXmlAttr(attrs, 'fromPath');
      const toPath = parseXmlAttr(attrs, 'to') || parseXmlAttr(attrs, 'toPath');
      if (fromPath && toPath) {
        hasActionBlock = true;
        actions.push({ type: 'move_doc', fromPath, toPath });
        return '';
      }
      return _m;
    },
  );

  // <workspace_rename_dir from="旧目录" to="新目录" />
  stripped = stripped.replace(
    /<workspace_rename_dir\b([^>]*?)(?:\/>|><\/workspace_rename_dir>)/gi,
    (_m, attrs: string) => {
      const fromPath = parseXmlAttr(attrs, 'from') || parseXmlAttr(attrs, 'fromPath');
      const toPath = parseXmlAttr(attrs, 'to') || parseXmlAttr(attrs, 'toPath');
      if (fromPath && toPath) {
        hasActionBlock = true;
        actions.push({ type: 'rename_dir', fromPath, toPath });
        return '';
      }
      return _m;
    },
  );

  // <workspace_delete path="核心架构/已废弃文档" />
  stripped = stripped.replace(
    /<workspace_delete\b([^>]*?)(?:\/>|><\/workspace_delete>)/gi,
    (_m, attrs: string) => {
      const p = parseXmlAttr(attrs, 'path') || parseXmlAttr(attrs, 'title');
      if (p) {
        hasActionBlock = true;
        actions.push({ type: 'delete_doc', path: p });
        return '';
      }
      return _m;
    },
  );

  // 2. 兼容 <workspace_actions>...</workspace_actions> 与 ```workspace-actions ... ```
  stripped = stripped.replace(
    /<workspace_actions>([\s\S]*?)<\/workspace_actions>/gi,
    (_m, inner: string) => {
      hasActionBlock = true;
      actions.push(...tryParseActionsJson(inner));
      return '';
    },
  );

  stripped = stripped.replace(
    /```workspace-actions[ \t]*\r?\n([\s\S]*?)```/gi,
    (_m, inner: string) => {
      hasActionBlock = true;
      actions.push(...tryParseActionsJson(inner));
      return '';
    },
  );

  // 3. 兜底：若模型把动作数组放在普通 ```json 块里，自动识别并提取
  if (actions.length === 0) {
    stripped = stripped.replace(/```json[ \t]*\r?\n([\s\S]*?)```/gi, (fullMatch, inner: string) => {
      const parsed = tryParseActionsJson(inner);
      if (parsed.length > 0) {
        hasActionBlock = true;
        actions.push(...parsed);
        return '';
      }
      return fullMatch;
    });
  }

  const displayMarkdown = stripped.replace(/\n{3,}/g, '\n\n').trim();
  return {
    displayMarkdown,
    actions,
    hasActionBlock,
    learningOutline,
    learningOutlineReplace,
    learningSummary,
  };
}

export function splitStreamingWorkspaceReply(raw: string): StreamingWorkspaceView {
  const text = raw || '';
  const liveHints: string[] = [];
  const addHint = (hint: string) => {
    if (hint && !liveHints.includes(hint)) liveHints.push(hint);
  };

  let visible = text;
  let inActionBlock = false;

  visible = visible.replace(/<learning_outline\b[^>]*>[\s\S]*?<\/learning_outline>/gi, () => {
    addHint('更新持久化学习大纲');
    return '';
  });
  visible = visible.replace(/<learning_summary\b[^>]*>[\s\S]*?<\/learning_summary>/gi, () => {
    addHint('沉淀阶段学习小结');
    return '';
  });
  const unclosedLearn = visible.match(/<(?:learning_outline|learning_summary)\b[^>]*>/i);
  if (unclosedLearn && typeof unclosedLearn.index === 'number') {
    inActionBlock = true;
    addHint('正在记录学习进度与小结');
    visible = visible.slice(0, unclosedLearn.index);
  }

  // 提取 XML 标签动作进度并从聊天气泡折叠
  visible = visible.replace(/<workspace_dir\b([^>]*?)(?:\/>|><\/workspace_dir>)/gi, (_m, attrs: string) => {
    const p = parseXmlAttr(attrs, 'path') || parseXmlAttr(attrs, 'dir');
    if (p) addHint(`创建目录：${p}`);
    return '';
  });

  visible = visible.replace(/<workspace_doc\b([^>]*)>[\s\S]*?<\/workspace_doc>/gi, (_m, attrs: string) => {
    const p = parseXmlAttr(attrs, 'path') || parseXmlAttr(attrs, 'title');
    const act = (parseXmlAttr(attrs, 'action') || 'create').toLowerCase();
    const label = act === 'append' ? '追加文档' : act === 'update' ? '更新文档' : '写入文档';
    if (p) addHint(`${label}：${p}`);
    return '';
  });

  visible = visible.replace(/<workspace_move\b([^>]*?)(?:\/>|><\/workspace_move>)/gi, (_m, attrs: string) => {
    const to = parseXmlAttr(attrs, 'to') || parseXmlAttr(attrs, 'toPath');
    if (to) addHint(`移动文档 → ${to}`);
    return '';
  });

  visible = visible.replace(/<workspace_rename_dir\b([^>]*?)(?:\/>|><\/workspace_rename_dir>)/gi, (_m, attrs: string) => {
    const to = parseXmlAttr(attrs, 'to') || parseXmlAttr(attrs, 'toPath');
    if (to) addHint(`重命名目录 → ${to}`);
    return '';
  });

  visible = visible.replace(/<workspace_delete\b([^>]*?)(?:\/>|><\/workspace_delete>)/gi, (_m, attrs: string) => {
    const p = parseXmlAttr(attrs, 'path') || parseXmlAttr(attrs, 'title');
    if (p) addHint(`待确认删除文档：${p}`);
    return '';
  });

  // 处理尚未闭合的 <workspace_doc ...> 流式块
  const unclosedDoc = visible.match(/<workspace_doc\b([^>]*)>/i);
  if (unclosedDoc && typeof unclosedDoc.index === 'number') {
    inActionBlock = true;
    const p = parseXmlAttr(unclosedDoc[1] || '', 'path') || parseXmlAttr(unclosedDoc[1] || '', 'title');
    if (p) addHint(`正在准备文档变更：${p}`);
    visible = visible.slice(0, unclosedDoc.index);
  }

  // 兼容 <workspace_actions> 与 ```workspace-actions
  const blockTexts: string[] = [];
  const fullBlockRe = /<workspace_actions>([\s\S]*?)<\/workspace_actions>/gi;
  let m: RegExpExecArray | null;
  while ((m = fullBlockRe.exec(visible)) !== null) {
    blockTexts.push(m[1]);
  }
  visible = visible.replace(fullBlockRe, '');
  visible = visible.replace(/```workspace-actions[ \t]*\r?\n([\s\S]*?)```/gi, (_f, inner: string) => {
    blockTexts.push(inner);
    return '';
  });

  const openTagIdx = visible.toLowerCase().indexOf('<workspace_actions>');
  if (openTagIdx >= 0) {
    inActionBlock = true;
    blockTexts.push(visible.slice(openTagIdx + '<workspace_actions>'.length));
    visible = visible.slice(0, openTagIdx);
  }
  const openFenceIdx = visible.toLowerCase().indexOf('```workspace-actions');
  if (openFenceIdx >= 0) {
    inActionBlock = true;
    blockTexts.push(visible.slice(openFenceIdx));
    visible = visible.slice(0, openFenceIdx);
  }

  const combined = blockTexts.join('\n');
  const pairRe =
    /"type"\s*:\s*"(create_dir|create_doc|update_doc|append_doc|move_doc|rename_dir|delete_doc)"[\s\S]{0,160}?"(?:path|title|toPath|fromPath)"\s*:\s*"([^"]+)"/g;
  const labelMap: Record<string, string> = {
    create_dir: '创建目录',
    create_doc: '创建文档',
    update_doc: '更新文档',
    append_doc: '追加文档',
    move_doc: '移动文档',
    rename_dir: '重命名目录',
    delete_doc: '删除文档',
  };
  let pm: RegExpExecArray | null;
  while ((pm = pairRe.exec(combined)) !== null) {
    addHint(`${labelMap[pm[1]] || pm[1]}：${pm[2]}`);
  }

  return {
    visibleMarkdown: visible.trim(),
    inActionBlock,
    liveHints: liveHints.slice(-6),
  };
}
