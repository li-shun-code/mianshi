import * as React from 'react';
import { Blocks, Brain, Plug, RefreshCw } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Badge, Card } from '@/components/ui/primitives';
import { hermesApi, type HermesExtensionsOverview } from '@/lib/ipc';

export function ExtensionsPage() {
  const [data, setData] = React.useState<HermesExtensionsOverview>({
    skills: [],
    memories: [],
    mcp_servers: [],
  });
  const [error, setError] = React.useState<string | null>(null);

  const load = React.useCallback(async () => {
    try {
      const res = await hermesApi.listExtensions();
      setData(res);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  React.useEffect(() => {
    void load();
  }, [load]);

  return (
    <div className="mx-auto flex h-full w-full max-w-5xl flex-col gap-4 overflow-y-auto p-6">
      <div className="flex items-center justify-between">
        <h1 className="text-base font-semibold">Hermes 扩展中心（Skills / Memory / MCP）</h1>
        <Button type="button" variant="outline" size="sm" onClick={() => void load()}>
          <RefreshCw className="h-3.5 w-3.5" />
          重新扫描
        </Button>
      </div>

      {error && (
        <Card className="border-destructive/40 bg-destructive/10 p-3 text-xs text-destructive">
          {error}
        </Card>
      )}

      <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
        <Card className="p-4">
          <div className="mb-3 flex items-center justify-between">
            <span className="flex items-center gap-1.5 text-sm font-semibold">
              <Blocks className="h-4 w-4 text-primary" />
              Skills
            </span>
            <Badge variant="secondary">{data.skills.length}</Badge>
          </div>
          {data.skills.length === 0 ? (
            <p className="text-xs text-muted-foreground">暂无已安装 Skill（位于隔离 HERMES_HOME/skills）。</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {data.skills.map((s) => (
                <li key={s} className="rounded border bg-muted/40 px-2.5 py-1.5 font-medium">
                  {s}
                </li>
              ))}
            </ul>
          )}
        </Card>

        <Card className="p-4">
          <div className="mb-3 flex items-center justify-between">
            <span className="flex items-center gap-1.5 text-sm font-semibold">
              <Brain className="h-4 w-4 text-primary" />
              Memories
            </span>
            <Badge variant="secondary">{data.memories.length}</Badge>
          </div>
          {data.memories.length === 0 ? (
            <p className="text-xs text-muted-foreground">暂无记忆文件（Hermes 运行中自动沉淀至 memories/）。</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {data.memories.map((m) => (
                <li key={m} className="rounded border bg-muted/40 px-2.5 py-1.5 font-medium">
                  {m}
                </li>
              ))}
            </ul>
          )}
        </Card>

        <Card className="p-4">
          <div className="mb-3 flex items-center justify-between">
            <span className="flex items-center gap-1.5 text-sm font-semibold">
              <Plug className="h-4 w-4 text-primary" />
              MCP Servers
            </span>
            <Badge variant="secondary">{data.mcp_servers.length}</Badge>
          </div>
          {data.mcp_servers.length === 0 ? (
            <p className="text-xs text-muted-foreground">暂无 MCP 服务器配置（HERMES_HOME/mcp.json）。</p>
          ) : (
            <ul className="space-y-1.5 text-xs">
              {data.mcp_servers.map((m) => (
                <li key={m} className="rounded border bg-muted/40 px-2.5 py-1.5 font-medium">
                  {m}
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>
    </div>
  );
}
