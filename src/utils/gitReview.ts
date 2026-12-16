/** Only the desktop review panel uses these projections. Never put them in a model request. */
export type ReviewSide = 'staged' | 'unstaged' | 'untracked' | 'conflict';
export type ReviewFile = { side: ReviewSide; path: string; previous: string | null; status: string };
export type ReviewRepo = { root: string; ticket: string; branch: string; files: ReviewFile[]; issue: string | null; hidden: number };
export type ReviewResult = { repos: ReviewRepo[]; limited: boolean };
export type ReviewPatch = { text: string; hint: string | null };

export const sideNames = {
  unstaged: ['未暂存', '暂存区', '工作区'],
  staged: ['已暂存', 'HEAD', '暂存区'],
  untracked: ['未跟踪', '空文件', '工作区'],
  conflict: ['冲突', '当前分支', '待合并'],
} as const;

type Cell = { n: number; text: string; noNewline?: boolean; emphasis?: [string, string, string] };
function emphasize(left: Cell, right: Cell) {
  // Compare by Unicode code point; never split a surrogate when highlighting a replacement.
  if (left.text === right.text || left.text.length + right.text.length > 4096) return;
  const a = Array.from(left.text), b = Array.from(right.text);
  const common = Math.min(a.length, b.length);
  let start = 0, end = 0;
  while (start < common && a[start] === b[start]) start++;
  while (end < common - start && a[a.length - end - 1] === b[b.length - end - 1]) end++;
  if (!start && !end) return;
  for (const [cell, chars] of [[left, a], [right, b]] as const) {
    const stop = chars.length - end;
    cell.emphasis = [chars.slice(0, start).join(''), chars.slice(start, stop).join(''), chars.slice(stop).join('')];
  }
}
type Row = { left?: Cell; right?: Cell; change: boolean };
export type Hunk = { label: string; rows: Row[] };
export function splitPatch(raw: string): Hunk[] {
  const hunks: Hunk[] = [];
  let block: Hunk | undefined;
  let left = 0, right = 0;
  let last: Cell | undefined;
  const removed: Cell[] = [], added: Cell[] = [];
  function flush() {
    for (let i = 0, count = Math.max(removed.length, added.length); i < count; i++) {
      if (removed[i] && added[i]) emphasize(removed[i], added[i]);
      block?.rows.push({ left: removed[i], right: added[i], change: true });
    }
    added.length = removed.length = 0;
  }
  for (const line of raw.split('\n')) {
    const match = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(line);
    if (match) {
      flush();
      left = Number(match[1]);
      right = Number(match[2]);
      block = { label: line, rows: [] };
      hunks.push(block);
      last = undefined;
      continue;
    }
    if (!block || !line) continue;
    const text = line.slice(1).replace(/\r$/, '');
    switch (line[0]) {
      case '-': removed.push(last = { n: left++, text }); break;
      case '+': added.push(last = { n: right++, text }); break;
      case ' ':
        flush();
        block.rows.push({ left: { n: left++, text }, right: { n: right++, text }, change: false });
        last = undefined;
        break;
      case '\\': if (last) last.noNewline = true; break;
    }
  }
  flush();
  return hunks;
}

export function reviewKey(root: string, entry: ReviewFile) {
  return JSON.stringify([root, entry.side, entry.path, entry.previous]);
}
export function baseName(path: string) {
  return path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || path;
}
export function reviewRoots(project: string, directory: string, storage: Storage) {
  // Do not reuse projectDir, extraProjectDirs, or a key synced to the Web/IM bridge.
  // Choosing a review folder never gives the agent more read or write permissions.
  const key = 'ls-agent.review-roots.v1:' + JSON.stringify([project, directory]);
  return {
    load(): string[] {
      if (!project) return [];
      try {
        const list: unknown = JSON.parse(storage.getItem(key) || '[]');
        if (Array.isArray(list)) return [...new Set(list.filter((x): x is string => typeof x === 'string' && !!x && x !== directory))].slice(0, 16);
      } catch { /* Corrupt data must not prevent inspection of the primary folder. */ }
      return [];
    },
    save(list: string[]) {
      if (project) storage.setItem(key, JSON.stringify(list));
    },
  };
}
