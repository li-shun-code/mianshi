import * as React from 'react';
import { marked } from 'marked';
import DOMPurify from 'dompurify';
import hljs from 'highlight.js';
import { MermaidBlock } from './MermaidBlock';

interface MarkdownSegment {
  type: 'markdown' | 'mermaid';
  content: string;
}

/**
 * Split Markdown into regular Markdown segments and fenced ```mermaid blocks
 * so every Mermaid diagram mounts as a dedicated interactive React component.
 */
export function splitMarkdownSegments(raw: string): MarkdownSegment[] {
  const segments: MarkdownSegment[] = [];
  const regex = /```mermaid\s*\r?\n([\s\S]*?)```/gi;
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = regex.exec(raw)) !== null) {
    if (match.index > lastIndex) {
      segments.push({ type: 'markdown', content: raw.slice(lastIndex, match.index) });
    }
    segments.push({ type: 'mermaid', content: match[1].trim() });
    lastIndex = match.index + match[0].length;
  }

  if (lastIndex < raw.length) {
    segments.push({ type: 'markdown', content: raw.slice(lastIndex) });
  }
  return segments;
}

const renderer = new marked.Renderer();
renderer.code = ({ text, lang }: { text: string; lang?: string }) => {
  const language = lang && hljs.getLanguage(lang) ? lang : 'plaintext';
  const highlighted =
    language !== 'plaintext'
      ? hljs.highlight(text, { language }).value
      : hljs.highlightAuto(text).value;
  return `<pre class="my-2 overflow-x-auto rounded-lg border bg-muted/40 p-3 text-xs"><code class="hljs language-${language}">${highlighted}</code></pre>`;
};

marked.setOptions({
  gfm: true,
  breaks: true,
  renderer,
});

export function MarkdownRenderer({
  content,
  streaming = false,
}: {
  content: string;
  streaming?: boolean;
}) {
  const segments = React.useMemo(() => splitMarkdownSegments(content), [content]);

  return (
    <div className="prose prose-sm max-w-none dark:prose-invert prose-pre:bg-transparent prose-pre:p-0">
      {segments.map((seg, idx) => {
        if (seg.type === 'mermaid') {
          return <MermaidBlock key={`m-${idx}`} code={seg.content} streaming={streaming} />;
        }
        const html = DOMPurify.sanitize(marked.parse(seg.content) as string);
        return <div key={`md-${idx}`} dangerouslySetInnerHTML={{ __html: html }} />;
      })}
    </div>
  );
}
