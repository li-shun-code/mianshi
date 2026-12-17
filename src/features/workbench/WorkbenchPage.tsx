import * as React from 'react';
import {
  FolderGit2,
  GitBranch,
  Plus,
  Send,
  Square,
  Terminal,
  Trash2,
  Wrench,
  ChevronDown,
  ChevronRight,
  RefreshCw,
} from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Badge, Card, Input, Textarea } from '@/components/ui/primitives';
import { MarkdownRenderer } from '@/components/markdown/MarkdownRenderer';
import { PermissionApprovalCard } from './PermissionApprovalCard';
import { useRuntimeSessionStore } from '@/stores/runtimeSessionStore';
import { useUiStore } from '@/stores/uiStore';
import { tauriInvoke, isTauriEnv } from '@/lib/ipc';

export function WorkbenchPage() {
  const {
    sessions,
    sessionOrder,
    activeSessionId,
    createSession,
    selectSession,
    sendMessage,
    cancelSession,
    closeSession,
    respondPermission,
  } = useRuntimeSessionStore();

  const {
    workspaceDir,
    setWorkspaceDir,
    rightPanel,
    setRightPanel,
    terminalOpen,
    toggleTerminal,
  } = useUiStore();

  const [draft, setDraft] = React.useState('');
  const [gitStatusText, setGitStatusText] = React.useState<string>('');
  const [expandedThoughts, setExpandedThoughts] = React.useState<Record<string, boolean>>({});
  const [termInput, setTermInput] = React.useState('');
  const [termLines, setTermLines] = React.useState<string[]>([
    '[ls-agent] 底部终端已就绪（按 Ctrl+J / ⌘J 折叠）',
  ]);

  const activeSession = activeSessionId ? sessions[activeSessionId] : null;
  const endRef = React.useRef<HTMLDivElement | null>(null);

  React.useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [activeSession?.messages.length, activeSession?.messages.at(-1)?.content.length]);

  React.useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'j') {
        e.preventDefault();
        toggleTerminal();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [toggleTerminal]);

  const refreshGitStatus = React.useCallback(async () => {
    if (!isTauriEnv() || !workspaceDir.trim()) return;
    try {
      const res = await tauriInvoke<unknown>('git_workspace_status', { dir: workspaceDir.trim() });
      setGitStatusText(typeof res === 'string' ? res : JSON.stringify(res, null, 2));
    } catch (err) {
      setGitStatusText(err instanceof Error ? err.message : String(err));
    }
  }, [workspaceDir]);

  const handleNewSession = async () => {
    await createSession(workspaceDir.trim() || '.', '新对话');
  };

  const handleSend = async () => {
    const text = draft.trim();
    if (!text) return;
    let targetId = activeSessionId;
    if (!targetId) {
      targetId = await createSession(workspaceDir.trim() || '.', text.slice(0, 24));
    }
    setDraft('');
    await sendMessage(targetId, text);
  };

  return (
    <div className="flex h-full min-h-0 flex-1 overflow-hidden">
      {/* Left: Multi-Session Sidebar */}
      <aside className="flex w-64 shrink-0 flex-col border-r bg-card/70">
        <div className="flex items-center justify-between border-b px-3 py-2.5">
          <span className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
            并发会话 ({sessionOrder.length})
          </span>
          <Button type="button" size="sm" onClick={handleNewSession}>
            <Plus className="h-3.5 w-3.5" />
            新建
          </Button>
        </div>
        <div className="flex-1 space-y-1 overflow-y-auto p-2">
          {sessionOrder.length === 0 ? (
            <div className="rounded-lg border border-dashed p-4 text-center text-xs text-muted-foreground">
              点击「新建」启动独立 Hermes ACP 会话，支持多会话并发运行，切换对话绝不中断后台任务。
            </div>
          ) : (
            sessionOrder.map((id) => {
              const s = sessions[id];
              if (!s) return null;
              const isActive = id === activeSessionId;
              return (
                <div
                  key={id}
                  onClick={() => selectSession(id)}
                  className={`group flex cursor-pointer items-center justify-between rounded-md px-2.5 py-2 text-xs transition-colors ${
                    isActive
                      ? 'bg-primary/12 text-foreground ring-1 ring-primary/30'
                      : 'hover:bg-accent/70 text-muted-foreground'
                  }`}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      {s.running && (
                        <span
                          className="h-2 w-2 shrink-0 animate-pulse rounded-full bg-emerald-500"
                          title="后台运行中"
                        />
                      )}
                      <span className="truncate font-medium text-foreground">{s.title}</span>
                    </div>
                    <div className="mt-0.5 truncate text-[11px] text-muted-foreground">
                      {s.cwd || '.'}
                      {s.pendingPermissions.length > 0 && (
                        <span className="ml-1.5 text-amber-600 dark:text-amber-400">
                          · {s.pendingPermissions.length} 待审批
                        </span>
                      )}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      void closeSession(id);
                    }}
                    className="ml-1 hidden rounded p-1 text-muted-foreground hover:bg-destructive/15 hover:text-destructive group-hover:block"
                    aria-label="关闭会话"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              );
            })
          )}
        </div>
      </aside>

      {/* Center + Bottom Terminal */}
      <div className="flex min-w-0 flex-1 flex-col">
        {/* Top Workspace Bar */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b bg-card px-4 py-2">
          <div className="flex min-w-0 flex-1 items-center gap-2">
            <FolderGit2 className="h-4 w-4 shrink-0 text-primary" />
            <Input
              value={workspaceDir}
              onChange={(e) => setWorkspaceDir(e.target.value)}
              placeholder="输入项目工作目录（如 E:\code\project\mianshi）"
              className="h-8 max-w-md text-xs"
            />
          </div>
          <div className="flex items-center gap-1.5">
            <Button
              type="button"
              size="sm"
              variant={rightPanel === 'diff' ? 'default' : 'outline'}
              onClick={() => {
                setRightPanel(rightPanel === 'diff' ? 'none' : 'diff');
                void refreshGitStatus();
              }}
            >
              <GitBranch className="h-3.5 w-3.5" />
              Diff 审查
            </Button>
            <Button
              type="button"
              size="sm"
              variant={terminalOpen ? 'default' : 'outline'}
              onClick={toggleTerminal}
            >
              <Terminal className="h-3.5 w-3.5" />
              终端
            </Button>
          </div>
        </div>

        {/* Main Chat Stream */}
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">
          {!activeSession ? (
            <div className="mx-auto mt-16 max-w-lg text-center">
              <h2 className="text-lg font-semibold text-foreground">
                Hermes Agent 原生工作台
              </h2>
              <p className="mt-2 text-sm text-muted-foreground">
                离线内置 Hermes ACP 引擎：多会话真并发隔离、细粒度权限审批、90+ 轮次、原生 Mermaid 图表渲染。
              </p>
              <Button type="button" className="mt-4" onClick={handleNewSession}>
                <Plus className="h-4 w-4" />
                开启新会话
              </Button>
            </div>
          ) : (
            <div className="mx-auto max-w-4xl space-y-4">
              {activeSession.messages.map((msg) => (
                <div
                  key={msg.id}
                  className={msg.role === 'user' ? 'flex justify-end' : 'flex justify-start'}
                >
                  <div
                    className={
                      msg.role === 'user'
                        ? 'max-w-[82%] rounded-xl bg-primary px-4 py-2.5 text-sm text-primary-foreground shadow-sm'
                        : 'w-full rounded-xl border bg-card px-4 py-3 text-sm shadow-sm'
                    }
                  >
                    {msg.role === 'assistant' && msg.thought && (
                      <div className="mb-2 rounded-md border bg-muted/40 px-2.5 py-1.5 text-xs">
                        <button
                          type="button"
                          onClick={() =>
                            setExpandedThoughts((prev) => ({ ...prev, [msg.id]: !prev[msg.id] }))
                          }
                          className="flex items-center gap-1 font-medium text-muted-foreground"
                        >
                          {expandedThoughts[msg.id] ? (
                            <ChevronDown className="h-3.5 w-3.5" />
                          ) : (
                            <ChevronRight className="h-3.5 w-3.5" />
                          )}
                          思考过程
                        </button>
                        {expandedThoughts[msg.id] && (
                          <pre className="mt-1.5 whitespace-pre-wrap text-muted-foreground">
                            {msg.thought}
                          </pre>
                        )}
                      </div>
                    )}

                    {msg.role === 'assistant' && msg.tools.length > 0 && (
                      <div className="mb-2 flex flex-wrap gap-1.5">
                        {msg.tools.map((t) => (
                          <Badge
                            key={t.id}
                            variant={
                              t.status === 'failed'
                                ? 'destructive'
                                : t.status === 'completed'
                                  ? 'success'
                                  : 'secondary'
                            }
                            className="gap-1"
                          >
                            <Wrench className="h-3 w-3" />
                            {t.name}
                          </Badge>
                        ))}
                      </div>
                    )}

                    {msg.role === 'user' ? (
                      <div className="whitespace-pre-wrap">{msg.content}</div>
                    ) : (
                      <MarkdownRenderer content={msg.content} streaming={msg.streaming} />
                    )}
                  </div>
                </div>
              ))}

              {activeSession.pendingPermissions.map((perm) => (
                <PermissionApprovalCard
                  key={perm.requestId}
                  item={perm}
                  onRespond={(decision) =>
                    void respondPermission(activeSession.sessionId, perm.requestId, decision)
                  }
                />
              ))}

              {activeSession.lastError && (
                <Card className="border-destructive/40 bg-destructive/10 p-3 text-xs text-destructive">
                  {activeSession.lastError}
                </Card>
              )}
              <div ref={endRef} />
            </div>
          )}
        </div>

        {/* Composer */}
        <div className="border-t bg-card p-3">
          <div className="mx-auto flex max-w-4xl items-end gap-2">
            <Textarea
              rows={2}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.shiftKey) {
                  e.preventDefault();
                  void handleSend();
                }
              }}
              placeholder="输入任务指令（Enter 发送，Shift+Enter 换行）..."
              className="min-h-[44px] flex-1 resize-none"
            />
            {activeSession?.running ? (
              <Button
                type="button"
                variant="destructive"
                onClick={() => void cancelSession(activeSession.sessionId)}
              >
                <Square className="h-3.5 w-3.5" />
                停止
              </Button>
            ) : (
              <Button type="button" onClick={() => void handleSend()}>
                <Send className="h-3.5 w-3.5" />
                发送
              </Button>
            )}
          </div>
        </div>

        {/* Collapsible Bottom Terminal Dock */}
        {terminalOpen && (
          <div className="flex h-48 shrink-0 flex-col border-t bg-slate-950 text-slate-100">
            <div className="flex items-center justify-between border-b border-slate-800 px-3 py-1 text-xs text-slate-400">
              <span>工作区终端 · {workspaceDir || '.'}</span>
              <button
                type="button"
                onClick={toggleTerminal}
                className="text-slate-400 hover:text-slate-100"
              >
                收起 (Ctrl+J)
              </button>
            </div>
            <div className="flex-1 overflow-y-auto p-2 font-mono text-xs">
              {termLines.map((l, idx) => (
                <div key={idx}>{l}</div>
              ))}
            </div>
            <form
              className="flex border-t border-slate-800"
              onSubmit={(e) => {
                e.preventDefault();
                if (!termInput.trim()) return;
                setTermLines((prev) => [...prev, `$ ${termInput}`]);
                setTermInput('');
              }}
            >
              <input
                value={termInput}
                onChange={(e) => setTermInput(e.target.value)}
                placeholder="输入命令..."
                className="flex-1 bg-transparent px-3 py-1.5 font-mono text-xs text-slate-100 outline-none"
              />
            </form>
          </div>
        )}
      </div>

      {/* Right Panel: Codex Diff & Worktree */}
      {rightPanel !== 'none' && (
        <aside className="flex w-80 shrink-0 flex-col border-l bg-card/60">
          <div className="flex items-center justify-between border-b px-3 py-2 text-xs font-semibold">
            <span>Codex Diff · Git 状态</span>
            <Button type="button" variant="ghost" size="icon" onClick={() => void refreshGitStatus()}>
              <RefreshCw className="h-3.5 w-3.5" />
            </Button>
          </div>
          <pre className="flex-1 overflow-auto p-3 font-mono text-xs text-muted-foreground">
            {gitStatusText || '输入项目目录后点击刷新查看 Git 变更与 Worktree。'}
          </pre>
        </aside>
      )}
    </div>
  );
}
