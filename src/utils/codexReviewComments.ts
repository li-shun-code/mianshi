export interface NumberedDiffLine {
  type: 'meta' | 'hunk' | 'add' | 'del' | 'ctx';
  content: string;
  oldLine: number | null;
  newLine: number | null;
}

export interface InlineReviewComment {
  id: string;
  filePath: string;
  lineNumber: number;
  lineSide: 'new' | 'old';
  lineContent: string;
  comment: string;
  createdAt: string;
}

const HUNK_RE = /^@@\s+-(\d+)(?:,\d+)?\s+\+(\d+)(?:,\d+)?\s+@@/;
const STORAGE_PREFIX = 'devnote.codex_review_comments.v1.';

export function parseNumberedDiff(diffText: string): NumberedDiffLine[] {
  const raw = String(diffText || '');
  if (!raw.trim()) return [];
  const lines = raw.split(/\r?\n/);
  const result: NumberedDiffLine[] = [];
  let oldLine = 0;
  let newLine = 0;
  let inHunk = false;

  for (const line of lines) {
    if (line.startsWith('@@')) {
      const m = HUNK_RE.exec(line);
      if (m) {
        oldLine = Number(m[1]) || 1;
        newLine = Number(m[2]) || 1;
        inHunk = true;
      }
      result.push({ type: 'hunk', content: line, oldLine: null, newLine: null });
      continue;
    }

    if (
      !inHunk ||
      line.startsWith('diff --git ') ||
      line.startsWith('index ') ||
      line.startsWith('--- ') ||
      line.startsWith('+++ ') ||
      line.startsWith('\\ No newline')
    ) {
      result.push({ type: 'meta', content: line, oldLine: null, newLine: null });
      continue;
    }

    if (line.startsWith('+')) {
      result.push({ type: 'add', content: line, oldLine: null, newLine });
      newLine += 1;
      continue;
    }

    if (line.startsWith('-')) {
      result.push({ type: 'del', content: line, oldLine, newLine: null });
      oldLine += 1;
      continue;
    }

    result.push({ type: 'ctx', content: line, oldLine, newLine });
    oldLine += 1;
    newLine += 1;
  }

  return result;
}

export function buildInlineReviewPrompt(
  comments: InlineReviewComment[],
  repoBranch?: string,
): string {
  const valid = comments.filter((c) => c.filePath.trim() && c.comment.trim());
  if (!valid.length) return '';

  const header = repoBranch
    ? `请根据以下针对当前分支 \`${repoBranch}\` 的代码审查行内评论逐条修改代码，并在修改后说明每条评论的处理结果：`
    : '请根据以下代码审查行内评论逐条修改代码，并在修改后说明每条评论的处理结果：';

  const items = valid.map((c, idx) => {
    const sideLabel = c.lineSide === 'old' ? '旧行' : '新行';
    const snippet = c.lineContent.trim().slice(0, 140);
    return [
      `${idx + 1}. \`${c.filePath}:${c.lineNumber}\`（${sideLabel}）`,
      snippet ? `   - 代码行：\`${snippet}\`` : '',
      `   - 审查意见：${c.comment.trim()}`,
    ]
      .filter(Boolean)
      .join('\n');
  });

  return `${header}\n\n${items.join('\n\n')}`;
}

export function reviewCommentsStorageKey(sessionKey: string, repoDir: string): string {
  return `${STORAGE_PREFIX}${sessionKey}::${repoDir}`;
}

export function loadScopedReviewComments(
  sessionKey: string,
  repoDir: string,
): InlineReviewComment[] {
  if (typeof localStorage === 'undefined' || !sessionKey || !repoDir) return [];
  try {
    const raw = localStorage.getItem(reviewCommentsStorageKey(sessionKey, repoDir));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export function saveScopedReviewComments(
  sessionKey: string,
  repoDir: string,
  comments: InlineReviewComment[],
): void {
  if (typeof localStorage === 'undefined' || !sessionKey || !repoDir) return;
  try {
    localStorage.setItem(
      reviewCommentsStorageKey(sessionKey, repoDir),
      JSON.stringify(comments),
    );
  } catch {
    // ignore quota errors
  }
}

export function clearScopedReviewComments(sessionKey: string, repoDir: string): void {
  if (typeof localStorage === 'undefined' || !sessionKey || !repoDir) return;
  try {
    localStorage.removeItem(reviewCommentsStorageKey(sessionKey, repoDir));
  } catch {
    // ignore
  }
}
