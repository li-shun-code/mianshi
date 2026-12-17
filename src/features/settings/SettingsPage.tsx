import * as React from 'react';
import { CheckCircle2, RefreshCw, Save, ShieldCheck, AlertTriangle } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Badge, Card, Input } from '@/components/ui/primitives';
import { hermesApi, type HermesConfigView, type HermesRuntimeStatus } from '@/lib/ipc';
import { useUiStore } from '@/stores/uiStore';

export function SettingsPage() {
  const { theme, toggleTheme, showToast } = useUiStore();
  const [status, setStatus] = React.useState<HermesRuntimeStatus | null>(null);
  const [cfg, setCfg] = React.useState<HermesConfigView>({
    provider: 'openai',
    model: 'deepseek-v4.1-flash',
    base_url: '',
    api_key_masked: '',
    approvals_mode: 'manual',
    max_iterations: 90,
    redact_secrets: true,
  });
  const [apiKeyInput, setApiKeyInput] = React.useState('');
  const [saving, setSaving] = React.useState(false);

  const loadAll = React.useCallback(async () => {
    try {
      const [st, c] = await Promise.all([hermesApi.runtimeStatus(), hermesApi.getConfig()]);
      setStatus(st);
      setCfg(c);
    } catch {
      // Non-Tauri browser preview mode.
    }
  }, []);

  React.useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      const next = await hermesApi.saveConfig({
        provider: cfg.provider,
        model: cfg.model,
        base_url: cfg.base_url,
        api_key: apiKeyInput.trim() ? apiKeyInput.trim() : undefined,
        approvals_mode: cfg.approvals_mode,
        max_iterations: Number(cfg.max_iterations),
        redact_secrets: cfg.redact_secrets,
      });
      setCfg(next);
      setApiKeyInput('');
      showToast('Hermes 配置已保存（新会话立即生效）');
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="mx-auto flex h-full w-full max-w-4xl flex-col gap-4 overflow-y-auto p-6">
      <div className="flex items-center justify-between">
        <h1 className="text-base font-semibold">Hermes 运行时与 AI 设置</h1>
        <div className="flex items-center gap-2">
          <Button type="button" variant="outline" size="sm" onClick={toggleTheme}>
            主题：{theme === 'dark' ? 'Codex Dark' : 'Codex Light'}
          </Button>
          <Button type="button" variant="outline" size="sm" onClick={() => void loadAll()}>
            <RefreshCw className="h-3.5 w-3.5" />
            刷新状态
          </Button>
        </div>
      </div>

      {/* Runtime Health Card */}
      <Card className="p-4">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 text-sm font-semibold">
            {status?.available ? (
              <CheckCircle2 className="h-4 w-4 text-emerald-600" />
            ) : (
              <AlertTriangle className="h-4 w-4 text-amber-600" />
            )}
            <span>离线内嵌 Hermes ACP 运行时状态</span>
          </div>
          <Badge variant={status?.available ? 'success' : 'destructive'}>
            {status?.source ?? 'detecting'}
          </Badge>
        </div>
        <p className="mt-2 text-xs text-muted-foreground">
          {status?.message ?? '等待检测内置 Hermes 运行时...'}
        </p>
        {status?.program_path && (
          <div className="mt-1.5 font-mono text-[11px] text-muted-foreground">
            可执行入口：{status.program_path}
          </div>
        )}
        {status?.hermes_home && (
          <div className="mt-0.5 font-mono text-[11px] text-muted-foreground">
            隔离 HERMES_HOME：{status.hermes_home}
          </div>
        )}
      </Card>

      {/* Hermes Config Form */}
      <form onSubmit={handleSave} className="space-y-4">
        <Card className="space-y-4 p-4">
          <h2 className="text-sm font-semibold">模型与 Provider</h2>
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="mb-1 block text-xs text-muted-foreground">Provider</label>
              <select
                value={cfg.provider}
                onChange={(e) => setCfg({ ...cfg, provider: e.target.value })}
                className="flex h-9 w-full rounded-md border border-input bg-card px-3 text-sm"
              >
                <option value="openai">OpenAI / 兼容接口</option>
                <option value="anthropic">Anthropic</option>
                <option value="openrouter">OpenRouter</option>
                <option value="gemini">Google Gemini</option>
              </select>
            </div>
            <div>
              <label className="mb-1 block text-xs text-muted-foreground">默认模型</label>
              <Input
                value={cfg.model}
                onChange={(e) => setCfg({ ...cfg, model: e.target.value })}
                placeholder="例如 deepseek-v4.1-flash / claude-sonnet-4"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs text-muted-foreground">Base URL（可选）</label>
              <Input
                value={cfg.base_url}
                onChange={(e) => setCfg({ ...cfg, base_url: e.target.value })}
                placeholder="自定义 OpenAI 兼容网关地址"
              />
            </div>
            <div>
              <label className="mb-1 block text-xs text-muted-foreground">
                API Key（当前：{cfg.api_key_masked || '未配置'}）
              </label>
              <Input
                type="password"
                value={apiKeyInput}
                onChange={(e) => setApiKeyInput(e.target.value)}
                placeholder="留空则保持原密钥不变"
              />
            </div>
          </div>
        </Card>

        <Card className="space-y-4 p-4">
          <div className="flex items-center gap-2">
            <ShieldCheck className="h-4 w-4 text-primary" />
            <h2 className="text-sm font-semibold">权限审批、轮次上限与安全脱敏</h2>
          </div>
          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <div>
              <label className="mb-1 block text-xs text-muted-foreground">审批模式</label>
              <select
                value={cfg.approvals_mode}
                onChange={(e) => setCfg({ ...cfg, approvals_mode: e.target.value })}
                className="flex h-9 w-full rounded-md border border-input bg-card px-3 text-sm"
              >
                <option value="manual">manual（高危操作弹出审批卡片）</option>
                <option value="smart">smart（辅助模型智能放行低风险）</option>
                <option value="off">off（全自动 YOLO）</option>
              </select>
            </div>
            <div>
              <label className="mb-1 block text-xs text-muted-foreground">
                最大工具轮次（32 ~ 300，默认 90）
              </label>
              <Input
                type="number"
                min={32}
                max={300}
                value={cfg.max_iterations}
                onChange={(e) => setCfg({ ...cfg, max_iterations: Number(e.target.value) || 90 })}
              />
            </div>
            <div className="flex items-end pb-1">
              <label className="flex cursor-pointer items-center gap-2 text-xs">
                <input
                  type="checkbox"
                  checked={cfg.redact_secrets}
                  onChange={(e) => setCfg({ ...cfg, redact_secrets: e.target.checked })}
                  className="h-4 w-4 rounded border-input"
                />
                <span>开启密钥输出自动脱敏（redact_secrets）</span>
              </label>
            </div>
          </div>
        </Card>

        <div className="flex justify-end">
          <Button type="submit" disabled={saving}>
            <Save className="h-4 w-4" />
            {saving ? '保存中...' : '保存 Hermes 配置'}
          </Button>
        </div>
      </form>
    </div>
  );
}
