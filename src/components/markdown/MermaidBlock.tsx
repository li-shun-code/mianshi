import * as React from 'react';
import mermaid from 'mermaid';
import { Code2, Copy, Download, Eye, Maximize2, ZoomIn, ZoomOut, RotateCcw } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Modal } from '@/components/ui/primitives';
import { useUiStore } from '@/stores/uiStore';

let mermaidCounter = 0;

/**
 * Normalize common LLM Mermaid syntax quirks (such as unquoted parentheses or colons
 * inside square-bracket node labels like `A[Step 1 (Init)]`) without altering valid syntax.
 */
export function sanitizeMermaidSource(raw: string): string {
  const cleaned = raw
    .replace(/^\uFEFF/, '')
    .replace(/[\u200B-\u200D]/g, '')
    .trim();

  return cleaned
    .split('\n')
    .map((line) => {
      // Skip comments, directives, subgraph, style, classDef
      if (/^\s*(%%|subgraph|end|style|classDef|linkStyle|click)\b/.test(line)) {
        return line;
      }
      // Quote square-bracket labels that contain parentheses or colons and are not already quoted
      return line.replace(
        /(\b[A-Za-z0-9_-]+)\[([^\]"\n]*[():：][^\]"\n]*)\]/g,
        (_m, id: string, label: string) => `${id}["${label.replace(/"/g, "'")}"]`,
      );
    })
    .join('\n');
}

export interface MermaidBlockProps {
  code: string;
  streaming?: boolean;
}

export function MermaidBlock({ code, streaming = false }: MermaidBlockProps) {
  const theme = useUiStore((s) => s.theme);
  const [svg, setSvg] = React.useState<string>('');
  const [error, setError] = React.useState<string | null>(null);
  const [viewMode, setViewMode] = React.useState<'preview' | 'source'>('preview');
  const [fullscreen, setFullscreen] = React.useState(false);
  const [zoom, setZoom] = React.useState(1);
  const [copied, setCopied] = React.useState(false);

  React.useEffect(() => {
    let cancelled = false;
    const normalized = sanitizeMermaidSource(code);
    if (!normalized) {
      setSvg('');
      setError('Mermaid 源码为空');
      return;
    }

    const renderDelay = streaming ? 260 : 0;
    const timer = window.setTimeout(async () => {
      try {
        mermaid.initialize({
          startOnLoad: false,
          securityLevel: 'loose',
          theme: theme === 'dark' ? 'dark' : 'default',
          flowchart: { htmlLabels: true, curve: 'basis' },
        });
        mermaidCounter += 1;
        const id = `ls-mermaid-${mermaidCounter}`;
        const result = await mermaid.render(id, normalized);
        if (!cancelled) {
          setSvg(result.svg);
          setError(null);
        }
      } catch (err) {
        if (!cancelled) {
          const msg = err instanceof Error ? err.message : String(err);
          setError(msg);
          setSvg('');
        }
      }
    }, renderDelay);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [code, theme, streaming]);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      // Clipboard unavailable in headless test environments.
    }
  };

  const handleDownloadSvg = () => {
    if (!svg) return;
    const blob = new Blob([svg], { type: 'image/svg+xml;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `diagram-${Date.now()}.svg`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div className="my-3 overflow-hidden rounded-lg border bg-card shadow-sm">
      <div className="flex items-center justify-between border-b bg-muted/50 px-3 py-1.5 text-xs">
        <span className="font-medium text-muted-foreground">Mermaid 图表</span>
        <div className="flex items-center gap-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="h-7 px-2 text-xs"
            onClick={() => setViewMode((m) => (m === 'preview' ? 'source' : 'preview'))}
          >
            {viewMode === 'preview' ? (
              <>
                <Code2 className="h-3.5 w-3.5" />
                源码
              </>
            ) : (
              <>
                <Eye className="h-3.5 w-3.5" />
                预览
              </>
            )}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="h-7 px-2 text-xs"
            onClick={handleCopy}
          >
            <Copy className="h-3.5 w-3.5" />
            {copied ? '已复制' : '复制'}
          </Button>
          {svg && (
            <>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                className="h-7 px-2 text-xs"
                onClick={handleDownloadSvg}
              >
                <Download className="h-3.5 w-3.5" />
                SVG
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                className="h-7 px-2 text-xs"
                onClick={() => {
                  setZoom(1);
                  setFullscreen(true);
                }}
              >
                <Maximize2 className="h-3.5 w-3.5" />
                放大
              </Button>
            </>
          )}
        </div>
      </div>

      {viewMode === 'source' ? (
        <pre className="overflow-x-auto bg-muted/30 p-3 text-xs leading-relaxed">
          <code>{code}</code>
        </pre>
      ) : error ? (
        <div className="space-y-2 p-3">
          <div className="rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-xs text-destructive">
            图表语法渲染失败：{error}
          </div>
          <pre className="overflow-x-auto rounded-md bg-muted/40 p-3 text-xs leading-relaxed">
            <code>{code}</code>
          </pre>
        </div>
      ) : svg ? (
        <div
          className="mermaid-svg-container flex justify-center overflow-x-auto p-4"
          dangerouslySetInnerHTML={{ __html: svg }}
        />
      ) : (
        <div className="p-4 text-center text-xs text-muted-foreground">正在渲染 Mermaid 图表...</div>
      )}

      <Modal
        open={fullscreen}
        onClose={() => setFullscreen(false)}
        title="Mermaid 图表全屏查看"
        maxWidthClass="max-w-6xl"
      >
        <div className="mb-3 flex items-center gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => setZoom((z) => Math.max(0.4, Number((z - 0.2).toFixed(2))))}
          >
            <ZoomOut className="h-3.5 w-3.5" />
            缩小
          </Button>
          <span className="min-w-12 text-center text-xs text-muted-foreground">
            {Math.round(zoom * 100)}%
          </span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => setZoom((z) => Math.min(3, Number((z + 0.2).toFixed(2))))}
          >
            <ZoomIn className="h-3.5 w-3.5" />
            放大
          </Button>
          <Button type="button" variant="ghost" size="sm" onClick={() => setZoom(1)}>
            <RotateCcw className="h-3.5 w-3.5" />
            重置
          </Button>
        </div>
        <div className="min-h-[60vh] overflow-auto rounded-lg border bg-background p-6">
          <div
            style={{ transform: `scale(${zoom})`, transformOrigin: 'top left' }}
            dangerouslySetInnerHTML={{ __html: svg }}
          />
        </div>
      </Modal>
    </div>
  );
}
