import * as React from 'react';
import { BookOpen, RefreshCw, Search } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Card, Input } from '@/components/ui/primitives';
import { isTauriEnv, tauriInvoke } from '@/lib/ipc';

export function KnowledgePage() {
  const [query, setQuery] = React.useState('');
  const [overview, setOverview] = React.useState<string>('');
  const [hits, setHits] = React.useState<string>('');
  const [loading, setLoading] = React.useState(false);

  const loadOverview = React.useCallback(async () => {
    if (!isTauriEnv()) return;
    try {
      const res = await tauriInvoke<unknown>('get_knowledge_overview');
      setOverview(JSON.stringify(res, null, 2));
    } catch (err) {
      setOverview(err instanceof Error ? err.message : String(err));
    }
  }, []);

  React.useEffect(() => {
    void loadOverview();
  }, [loadOverview]);

  const handleSearch = async () => {
    if (!query.trim() || !isTauriEnv()) return;
    setLoading(true);
    try {
      const res = await tauriInvoke<unknown>('search_knowledge_rag', {
        query: query.trim(),
        topK: 8,
      });
      setHits(JSON.stringify(res, null, 2));
    } catch (err) {
      setHits(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="mx-auto flex h-full w-full max-w-5xl flex-col gap-4 overflow-y-auto p-6">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <BookOpen className="h-5 w-5 text-primary" />
          <h1 className="text-base font-semibold">本地 RAG 知识库</h1>
        </div>
        <Button type="button" variant="outline" size="sm" onClick={() => void loadOverview()}>
          <RefreshCw className="h-3.5 w-3.5" />
          刷新索引
        </Button>
      </div>

      <Card className="flex items-center gap-2 p-3">
        <Input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && void handleSearch()}
          placeholder="检索本地知识库切片..."
        />
        <Button type="button" onClick={() => void handleSearch()} disabled={loading}>
          <Search className="h-4 w-4" />
          检索
        </Button>
      </Card>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card className="p-4">
          <h2 className="mb-2 text-xs font-semibold uppercase text-muted-foreground">知识库概览</h2>
          <pre className="max-h-96 overflow-auto text-xs text-muted-foreground">
            {overview || '暂无知识库数据，可在桌面端导入本地 Markdown / PDF / 代码文档。'}
          </pre>
        </Card>
        <Card className="p-4">
          <h2 className="mb-2 text-xs font-semibold uppercase text-muted-foreground">RAG 检索命中</h2>
          <pre className="max-h-96 overflow-auto text-xs text-muted-foreground">
            {hits || '输入关键词点击检索查看匹配片段。'}
          </pre>
        </Card>
      </div>
    </div>
  );
}
