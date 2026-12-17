import * as React from 'react';
import { Globe, MessageSquareShare, Server } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Card, Input, Modal } from '@/components/ui/primitives';
import { useUiStore } from '@/stores/uiStore';
import { isTauriEnv, tauriInvoke } from '@/lib/ipc';

export function GlobalDrawers() {
  const { activeDrawer, setActiveDrawer } = useUiStore();
  const [sshHosts, setSshHosts] = React.useState<string>('');
  const [browserUrl, setBrowserUrl] = React.useState('https://github.com/NousResearch/hermes-agent');
  const [browserPreview, setBrowserPreview] = React.useState('');
  const [imStatus, setImStatus] = React.useState('');

  React.useEffect(() => {
    if (activeDrawer === 'ssh' && isTauriEnv()) {
      tauriInvoke<unknown>('scan_local_ssh_hosts')
        .then((res) => setSshHosts(JSON.stringify(res, null, 2)))
        .catch((e) => setSshHosts(String(e)));
    }
  }, [activeDrawer]);

  const fetchBrowser = async () => {
    if (!isTauriEnv() || !browserUrl.trim()) return;
    try {
      const res = await tauriInvoke<unknown>('browser_fetch_page', { url: browserUrl.trim() });
      setBrowserPreview(typeof res === 'string' ? res : JSON.stringify(res, null, 2));
    } catch (e) {
      setBrowserPreview(String(e));
    }
  };

  const testIm = async () => {
    if (!isTauriEnv()) return;
    try {
      const res = await tauriInvoke<unknown>('im_test_connection', { config: {} });
      setImStatus(JSON.stringify(res, null, 2));
    } catch (e) {
      setImStatus(String(e));
    }
  };

  return (
    <>
      <Modal
        open={activeDrawer === 'ssh'}
        onClose={() => setActiveDrawer('none')}
        title="SSH 远程主机与真实 PTY"
        maxWidthClass="max-w-3xl"
      >
        <div className="space-y-3">
          <div className="flex items-center gap-2 text-xs text-muted-foreground">
            <Server className="h-4 w-4 text-primary" />
            <span>已复用 Rust 后端 ssh_pty_* 与 scan_local_ssh_hosts 能力。</span>
          </div>
          <Card className="p-3">
            <pre className="max-h-80 overflow-auto font-mono text-xs text-muted-foreground">
              {sshHosts || '未发现 ~/.ssh/config 主机或当前处于非桌面预览模式。'}
            </pre>
          </Card>
        </div>
      </Modal>

      <Modal
        open={activeDrawer === 'im'}
        onClose={() => setActiveDrawer('none')}
        title="IM Bridge（消息桥接 / Hermes Gateway）"
        maxWidthClass="max-w-2xl"
      >
        <div className="space-y-3">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-2 text-xs text-muted-foreground">
              <MessageSquareShare className="h-4 w-4 text-primary" />
              支持连接飞书 / 钉钉 / Telegram / Discord 渠道并联动 Hermes Gateway。
            </span>
            <Button type="button" size="sm" variant="outline" onClick={() => void testIm()}>
              测试连接
            </Button>
          </div>
          <Card className="p-3">
            <pre className="max-h-60 overflow-auto font-mono text-xs text-muted-foreground">
              {imStatus || '点击「测试连接」检查 IM 通道配置状态。'}
            </pre>
          </Card>
        </div>
      </Modal>

      <Modal
        open={activeDrawer === 'browser'}
        onClose={() => setActiveDrawer('none')}
        title="内置浏览器抽屉"
        maxWidthClass="max-w-4xl"
      >
        <div className="space-y-3">
          <div className="flex items-center gap-2">
            <Globe className="h-4 w-4 text-primary" />
            <Input
              value={browserUrl}
              onChange={(e) => setBrowserUrl(e.target.value)}
              placeholder="输入网址..."
            />
            <Button type="button" size="sm" onClick={() => void fetchBrowser()}>
              抓取预览
            </Button>
          </div>
          <Card className="p-3">
            <pre className="max-h-96 overflow-auto text-xs text-muted-foreground">
              {browserPreview || '输入地址后点击「抓取预览」调用 Rust browser_fetch_page。'}
            </pre>
          </Card>
        </div>
      </Modal>
    </>
  );
}
