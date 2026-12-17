import { ShieldAlert } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Badge, Card } from '@/components/ui/primitives';
import type { PermissionDecision } from '@/lib/ipc';
import type { PendingPermissionItem } from '@/stores/runtimeSessionStore';

const LABELS: Record<PermissionDecision, string> = {
  allow_once: '允许一次',
  allow_session: '本会话允许',
  allow_always: '始终允许',
  deny: '拒绝',
};

export function PermissionApprovalCard({
  item,
  onRespond,
}: {
  item: PendingPermissionItem;
  onRespond: (decision: PermissionDecision) => void;
}) {
  return (
    <Card className="my-2 border-amber-500/40 bg-amber-50/70 p-3 dark:bg-amber-950/20">
      <div className="mb-2 flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 text-xs font-semibold text-amber-800 dark:text-amber-300">
          <ShieldAlert className="h-4 w-4" />
          <span>Hermes 权限审批请求 · {item.toolName}</span>
        </div>
        <Badge variant="outline">{item.riskLevel}</Badge>
      </div>
      <pre className="mb-3 overflow-x-auto rounded bg-card/80 p-2 text-xs text-foreground">
        <code>{item.commandOrPath}</code>
      </pre>
      <div className="flex flex-wrap gap-2">
        {item.options.map((opt) => (
          <Button
            key={opt}
            type="button"
            size="sm"
            variant={opt === 'deny' ? 'destructive' : opt === 'allow_once' ? 'default' : 'outline'}
            onClick={() => onRespond(opt)}
          >
            {LABELS[opt] ?? opt}
          </Button>
        ))}
      </div>
    </Card>
  );
}
