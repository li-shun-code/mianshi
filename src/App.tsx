import * as React from 'react';
import {
  Blocks,
  BookOpen,
  Globe,
  MessageSquareCode,
  MessageSquareShare,
  Moon,
  Server,
  Settings,
  Sun,
} from 'lucide-react';
import { WorkbenchPage } from '@/features/workbench/WorkbenchPage';
import { KnowledgePage } from '@/features/knowledge/KnowledgePage';
import { ExtensionsPage } from '@/features/extensions/ExtensionsPage';
import { SettingsPage } from '@/features/settings/SettingsPage';
import { GlobalDrawers } from '@/features/drawers/GlobalDrawers';
import { hermesApi } from '@/lib/ipc';
import { useRuntimeSessionStore } from '@/stores/runtimeSessionStore';
import { useUiStore, type NavTab } from '@/stores/uiStore';

const NAV_ITEMS: Array<{ id: NavTab; label: string; icon: React.ComponentType<{ className?: string }> }> = [
  { id: 'workbench', label: '工作台', icon: MessageSquareCode },
  { id: 'knowledge', label: '知识库', icon: BookOpen },
  { id: 'extensions', label: '扩展', icon: Blocks },
  { id: 'settings', label: '设置', icon: Settings },
];

export function App() {
  const {
    theme,
    activeTab,
    setActiveTab,
    setActiveDrawer,
    toggleTheme,
    toastMessage,
    clearToast,
  } = useUiStore();
  const applyEvent = useRuntimeSessionStore((s) => s.applyEvent);

  React.useEffect(() => {
    document.documentElement.classList.toggle('dark', theme === 'dark');
  }, [theme]);

  React.useEffect(() => {
    let unlisten: (() => void) | null = null;
    void hermesApi.onEvent(applyEvent).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [applyEvent]);

  React.useEffect(() => {
    if (!toastMessage) return;
    const t = window.setTimeout(clearToast, 3200);
    return () => window.clearTimeout(t);
  }, [toastMessage, clearToast]);

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-background text-foreground">
      {/* Left Navigation Rail */}
      <nav className="flex w-16 shrink-0 flex-col items-center justify-between border-r bg-card py-3">
        <div className="flex flex-col items-center gap-2">
          <div className="mb-2 flex h-9 w-9 items-center justify-center rounded-lg bg-primary text-xs font-bold text-primary-foreground shadow-sm">
            LS
          </div>
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setActiveTab(item.id)}
                title={item.label}
                className={`flex w-12 flex-col items-center gap-0.5 rounded-lg py-1.5 text-[10px] font-medium transition-colors ${
                  active
                    ? 'bg-primary/12 text-primary'
                    : 'text-muted-foreground hover:bg-accent hover:text-foreground'
                }`}
              >
                <Icon className="h-4 w-4" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>

        <div className="flex flex-col items-center gap-1.5">
          <button
            type="button"
            onClick={() => setActiveDrawer('ssh')}
            title="SSH PTY"
            className="rounded-lg p-2 text-muted-foreground hover:bg-accent hover:text-foreground"
          >
            <Server className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={() => setActiveDrawer('im')}
            title="IM Bridge"
            className="rounded-lg p-2 text-muted-foreground hover:bg-accent hover:text-foreground"
          >
            <MessageSquareShare className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={() => setActiveDrawer('browser')}
            title="内置浏览器"
            className="rounded-lg p-2 text-muted-foreground hover:bg-accent hover:text-foreground"
          >
            <Globe className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={toggleTheme}
            title="切换浅色/深色主题"
            className="rounded-lg p-2 text-muted-foreground hover:bg-accent hover:text-foreground"
          >
            {theme === 'dark' ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
          </button>
        </div>
      </nav>

      {/* Main Content */}
      <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {activeTab === 'workbench' && <WorkbenchPage />}
        {activeTab === 'knowledge' && <KnowledgePage />}
        {activeTab === 'extensions' && <ExtensionsPage />}
        {activeTab === 'settings' && <SettingsPage />}
      </main>

      <GlobalDrawers />

      {toastMessage && (
        <div className="fixed bottom-4 right-4 z-50 rounded-lg border bg-card px-4 py-2.5 text-xs font-medium text-foreground shadow-lg">
          {toastMessage}
        </div>
      )}
    </div>
  );
}

export default App;
