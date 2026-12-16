export interface MentionCandidate {
  id: string;
  kind: 'file' | 'git-diff' | 'git-status';
  label: string;
  path: string;
  description: string;
}

export interface MentionAttachment {
  id: string;
  kind: 'file' | 'git-diff' | 'git-status';
  label: string;
  path: string;
  content: string;
}

export interface ContextSegment {
  key: 'system' | 'memory' | 'skills' | 'mentions' | 'history';
  label: string;
  tokens: number;
  percent: number;
}

export interface ContextBreakdown {
  totalTokens: number;
  budgetTokens: number;
  usagePercent: number;
  level: 'safe' | 'warn' | 'critical';
  segments: ContextSegment[];
}

export function isSensitiveMentionPath(relPath: string): boolean {
  const lower = String(relPath || '').replace(/\\/g, '/').toLowerCase();
  const fileName = lower.split('/').pop() || lower;
  return (
    fileName === '.env' ||
    fileName.startsWith('.env.') ||
    fileName.endsWith('.env') ||
    fileName.endsWith('.key') ||
    fileName.endsWith('.pem') ||
    fileName.endsWith('.p12') ||
    fileName.endsWith('.pfx') ||
    fileName === 'id_rsa' ||
    fileName === 'id_ed25519' ||
    fileName.includes('secret') ||
    fileName.includes('credential')
  );
}

export function estimateTokensRough(text: string): number {
  const s = String(text || '');
  if (!s) return 0;
  let cjk = 0;
  let other = 0;
  for (let i = 0; i < s.length; i += 1) {
    const code = s.charCodeAt(i);
    if (code >= 0x4e00 && code <= 0x9fff) {
      cjk += 1;
    } else {
      other += 1;
    }
  }
  return Math.ceil(cjk * 1.5 + other / 4);
}

export function filterMentionCandidates(
  query: string,
  workspaceFiles: string[],
  hasGitRepo = true,
  limit = 12,
): MentionCandidate[] {
  const q = String(query || '').trim().replace(/^@+/, '').toLowerCase();
  const builtIn: MentionCandidate[] = hasGitRepo
    ? [
        {
          id: 'virtual:git-diff',
          kind: 'git-diff',
          label: '@git-diff',
          path: 'git-diff',
          description: '注入当前工作区未提交的 Git Diff',
        },
        {
          id: 'virtual:git-status',
          kind: 'git-status',
          label: '@git-status',
          path: 'git-status',
          description: '注入当前 Git 分支与变更文件清单',
        },
      ]
    : [];

  const fileCandidates: MentionCandidate[] = (workspaceFiles || [])
    .filter((f) => !isSensitiveMentionPath(f))
    .map((f) => ({
      id: `file:${f}`,
      kind: 'file' as const,
      label: `@${f}`,
      path: f,
      description: '项目源码文件',
    }));

  const all = [...builtIn, ...fileCandidates];
  if (!q) return all.slice(0, limit);

  return all
    .filter(
      (item) =>
        item.path.toLowerCase().includes(q) ||
        item.label.toLowerCase().includes(q) ||
        item.description.toLowerCase().includes(q),
    )
    .slice(0, limit);
}

export function extractTrailingAtQuery(inputText: string): { active: boolean; query: string; startIndex: number } {
  const raw = String(inputText || '');
  const match = /(^|\s)@([^\s@]*)$/.exec(raw);
  if (!match) {
    return { active: false, query: '', startIndex: -1 };
  }
  const atIndex = raw.lastIndexOf('@');
  return {
    active: true,
    query: match[2] || '',
    startIndex: atIndex,
  };
}

export function formatMentionAttachmentsPrompt(attachments: MentionAttachment[]): string {
  if (!attachments || attachments.length === 0) return '';
  const blocks = attachments.map((att) => {
    const header =
      att.kind === 'git-diff'
        ? '【引用上下文：@git-diff 当前未提交变更】'
        : att.kind === 'git-status'
          ? '【引用上下文：@git-status 当前仓库状态】'
          : `【引用源码文件：@${att.path}】`;
    const body = String(att.content || '').slice(0, 16000);
    return `${header}\n\`\`\`\n${body}\n\`\`\``;
  });
  return blocks.join('\n\n');
}

export function computeContextBreakdown(params: {
  systemText: string;
  memoryText: string;
  skillsText: string;
  mentionsText: string;
  historyText: string;
  budgetTokens?: number;
}): ContextBreakdown {
  const budgetTokens = Math.max(4000, params.budgetTokens || 32000);
  const raw: Array<{ key: ContextSegment['key']; label: string; tokens: number }> = [
    { key: 'system', label: '系统与模式提示', tokens: estimateTokensRough(params.systemText) },
    { key: 'memory', label: '长期记忆 (USER/MEMORY)', tokens: estimateTokensRough(params.memoryText) },
    { key: 'skills', label: '技能与 MCP 目录', tokens: estimateTokensRough(params.skillsText) },
    { key: 'mentions', label: '@文件与附件引用', tokens: estimateTokensRough(params.mentionsText) },
    { key: 'history', label: '历史对话消息', tokens: estimateTokensRough(params.historyText) },
  ];
  const totalTokens = raw.reduce((acc, item) => acc + item.tokens, 0);
  const usagePercent = Math.min(100, Math.round((totalTokens / budgetTokens) * 100));
  const level: ContextBreakdown['level'] =
    usagePercent >= 80 ? 'critical' : usagePercent >= 55 ? 'warn' : 'safe';

  const segments: ContextSegment[] = raw.map((item) => ({
    ...item,
    percent: totalTokens > 0 ? Math.round((item.tokens / totalTokens) * 100) : 0,
  }));

  return {
    totalTokens,
    budgetTokens,
    usagePercent,
    level,
    segments,
  };
}
