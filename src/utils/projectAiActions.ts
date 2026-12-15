import type { ProjectWorkspaceAction } from './projectStore';

export interface ParsedWorkspaceReply {
  displayMarkdown: string;
  actions: ProjectWorkspaceAction[];
  hasActionBlock: boolean;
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
    const directory = typeof obj.directory === 'string' ? obj.directory.trim() : (typeof obj.group === 'string' ? obj.group.trim() : '');
    const title = typeof obj.title === 'string' ? obj.title.trim() : '';
    const content = typeof obj.content === 'string' ? obj.content : '';
    if (!path && !title) return null;
    return { type, path: path || undefined, directory: directory || undefined, title: title || undefined, content };
  }

  if (type === 'move_doc') {
    const fromPath = String(obj.fromPath || obj.from || obj.source || '').trim();
    const toPath = typeof obj.toPath === 'string' ? obj.toPath.trim() : (typeof obj.to === 'string' ? obj.to.trim() : '');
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

  return null;
}

function tryParseActionsJson(rawJson: string): ProjectWorkspaceAction[] {
  const cleaned = rawJson
    .trim()
    .replace(/^```(?:json)?\s*/i, '')
    .replace(/```\s*$/i, '')
    .trim();
  if (!cleaned) return [];
  try {
    const parsed = JSON.parse(cleaned) as unknown;
    const list = Array.isArray(parsed)
      ? parsed
      : parsed && typeof parsed === 'object' && Array.isArray((parsed as { actions?: unknown[] }).actions)
        ? (parsed as { actions: unknown[] }).actions
        : [];
    const out: ProjectWorkspaceAction[] = [];
    for (const item of list) {
      const coerced = coerceAction(item);
      if (coerced) out.push(coerced);
    }
    return out;
  } catch {
    return [];
  }
}

export function parseWorkspaceReply(raw: string): ParsedWorkspaceReply {
  const text = raw || '';
  const actions: ProjectWorkspaceAction[] = [];
  let hasActionBlock = false;

  // 支持 <workspace_actions>...</workspace_actions> 与 ```workspace-actions ... ```
  let stripped = text.replace(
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

  const displayMarkdown = stripped.replace(/\n{3,}/g, '\n\n').trim();
  return { displayMarkdown, actions, hasActionBlock };
}

export function splitStreamingWorkspaceReply(raw: string): StreamingWorkspaceView {
  const text = raw || '';
  const liveHints: string[] = [];

  // 提取尚未闭合或已闭合的动作块里的路径提示，向用户展示实时进度
  const blockTexts: string[] = [];
  const fullBlockRe = /<workspace_actions>([\s\S]*?)<\/workspace_actions>/gi;
  let m: RegExpExecArray | null;
  while ((m = fullBlockRe.exec(text)) !== null) {
    blockTexts.push(m[1]);
  }

  let visible = text.replace(fullBlockRe, '');
  visible = visible.replace(/```workspace-actions[ \t]*\r?\n([\s\S]*?)```/gi, (_f, inner: string) => {
    blockTexts.push(inner);
    return '';
  });

  let inActionBlock = false;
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
  const pairRe = /"type"\s*:\s*"(create_dir|create_doc|update_doc|append_doc|move_doc|rename_dir)"[\s\S]{0,160}?"(?:path|title|toPath|fromPath)"\s*:\s*"([^"]+)"/g;
  const labelMap: Record<string, string> = {
    create_dir: '创建目录',
    create_doc: '创建文档',
    update_doc: '更新文档',
    append_doc: '追加文档',
    move_doc: '移动文档',
    rename_dir: '重命名目录',
  };
  let pm: RegExpExecArray | null;
  while ((pm = pairRe.exec(combined)) !== null) {
    const hint = `${labelMap[pm[1]] || pm[1]}：${pm[2]}`;
    if (!liveHints.includes(hint)) liveHints.push(hint);
  }

  return {
    visibleMarkdown: visible.trim(),
    inActionBlock,
    liveHints: liveHints.slice(-6),
  };
}
