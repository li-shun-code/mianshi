import { describe, expect, it } from 'vitest';
import { sanitizeMermaidSource } from '../src/components/markdown/MermaidBlock';
import { splitMarkdownSegments } from '../src/components/markdown/MarkdownRenderer';

describe('MermaidBlock & MarkdownRenderer helpers', () => {
  it('auto-quotes node labels containing parentheses or colons', () => {
    const raw = 'graph TD\n  A[Agent 循环 (run_openai_tool_agent)] --> B[权限判定: approval.rs]';
    const clean = sanitizeMermaidSource(raw);
    expect(clean).toContain('A["Agent 循环 (run_openai_tool_agent)"]');
    expect(clean).toContain('B["权限判定: approval.rs"]');
  });

  it('splits 5+ mermaid blocks cleanly alongside markdown headings', () => {
    const md = [
      '### 1. 架构图',
      '```mermaid\ngraph TD\nA-->B\n```',
      '### 2. 循环图',
      '```mermaid\ngraph LR\nC-->D\n```',
      '### 3. 权限图',
      '```mermaid\ngraph TD\nE-->F\n```',
      '### 4. 会话池',
      '```mermaid\ngraph TD\nG-->H\n```',
      '### 5. 对比图',
      '```mermaid\ngraph TD\nI-->J\n```',
    ].join('\n\n');

    const segments = splitMarkdownSegments(md);
    const mermaidCount = segments.filter((s) => s.type === 'mermaid').length;
    expect(mermaidCount).toBe(5);
  });
});
