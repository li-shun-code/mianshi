// Native desktop evidence only. Do not reuse this as conversation history or model context.
export const agentTestPresets = {
  'npm-test': 'Node 测试',
  'cargo-test': 'Rust 测试',
  'maven-test': 'Java 测试',
} as const;
type Preset = keyof typeof agentTestPresets;
type Phase = 'baseline' | 'after_edit';
export const agentRunLabels = {
  awaiting: '等待审批',
  running: '运行中',
  succeeded: '通过',
  failed: '失败',
  cancelled: '已停止',
  denied: '未批准',
  rejected: '已拦截',
  timeout: '超时',
  unconfirmed: '未确认',
} as const;
type DisplayStatus = keyof typeof agentRunLabels;
type TerminalStatus = Exclude<DisplayStatus, 'awaiting' | 'running'>;

export interface AgentRun {
  runId: string;
  phase: Phase;
  workspaceKey: string;
  workspaceRoot: string;
  preset: Preset;
  status: DisplayStatus;
  stdout: string;
  stderr: string;
  exitCode: number | null;
  truncated: boolean;
}

type Scope = Pick<AgentRun, 'phase' | 'workspaceKey' | 'workspaceRoot' | 'preset'> & {
  baselineRunId?: string;
};
type WireEvent = {
  engine: string;
  runId: string;
  seq: number;
  owner?: { threadId: string; turnId: string; toolCallId: string };
} & (
  | { kind: 'started'; agentScope?: Scope }
  | { kind: 'process_starting'; processId: string }
  | { kind: 'process_output'; processId: string; stderr: boolean; bytes: number[] }
  | { kind: 'finished'; status: string; exitCode: number | null; truncated: boolean }
  | { kind: 'approval_requested' | 'approval_closed' }
);
type Entry = { row: AgentRun; seq: number; toolCallId: string; processId?: string; decoders: [TextDecoder, TextDecoder]; finished: boolean };
const terminalStatuses = new Set<string>(['succeeded', 'failed', 'cancelled', 'denied', 'rejected', 'timeout', 'unconfirmed']);
const textLimit = 64 * 1024;
const isHex = (value: unknown, width: number) => typeof value === 'string' && value.length === width && /^[a-f0-9]+$/.test(value);

/** The view supplies a fresh token generated before this desktop chat request; no old thread-only fallback. */
export function createAgentRunEvidence(threadId: string, turnId: string) {
  const entries: Entry[] = [];
  let closed = false;
  function receive(payload: unknown): boolean {
    if (!payload || typeof payload !== 'object') return false;
    const e = payload as WireEvent;
    if (e.engine !== 'native' || e.owner?.threadId !== threadId || e.owner?.turnId !== turnId ||
        typeof e.owner?.toolCallId !== 'string' || !e.owner.toolCallId ||
        !isHex(e.runId, 32) || !Number.isSafeInteger(e.seq) || e.seq <= 0) return false;

    const previous = entries.find(item => item.row.runId === e.runId);
    if (e.kind === 'started') {
      const proof = e.agentScope;
      if (closed || previous || e.seq !== 1 || !proof || !isHex(proof.workspaceKey, 64) ||
          typeof proof.workspaceRoot !== 'string' || !proof.workspaceRoot ||
          !Object.prototype.hasOwnProperty.call(agentTestPresets, proof.preset) ||
          entries.some(item => item.toolCallId === e.owner?.toolCallId)) return false;
      if (proof.phase === 'baseline') {
        if (entries.length !== 0 || proof.baselineRunId !== undefined) return false;
      } else if (proof.phase === 'after_edit') {
        const first = entries[0];
        if (entries.length !== 1 || !first.finished || first.row.status !== 'failed' ||
            first.row.exitCode === null || first.row.exitCode === 0 ||
            proof.baselineRunId !== first.row.runId || proof.workspaceKey !== first.row.workspaceKey ||
            proof.workspaceRoot !== first.row.workspaceRoot || proof.preset !== first.row.preset) return false;
      } else return false;
      entries.push({
        row: { runId: e.runId, phase: proof.phase, workspaceKey: proof.workspaceKey, workspaceRoot: proof.workspaceRoot,
          preset: proof.preset, status: 'awaiting', stdout: '', stderr: '', exitCode: null, truncated: false },
        toolCallId: e.owner.toolCallId, seq: e.seq, decoders: [new TextDecoder(), new TextDecoder()], finished: false,
      });
      return true;
    }

    if (!previous || previous.finished || previous.toolCallId !== e.owner.toolCallId || e.seq <= previous.seq) return false;
    if (e.kind === 'process_starting') {
      if (closed || previous.processId || !isHex(e.processId, 32)) return false;
      previous.processId = e.processId;
      previous.row.status = 'running';
    } else if (e.kind === 'process_output') {
      if (closed || !previous.processId || previous.processId !== e.processId || !Array.isArray(e.bytes)) return false;
      append(previous, e.stderr ? 'stderr' : 'stdout', previous.decoders[e.stderr ? 1 : 0].decode(new Uint8Array(e.bytes), { stream: true }));
    } else if (e.kind === 'finished') {
      append(previous, 'stdout', previous.decoders[0].decode());
      append(previous, 'stderr', previous.decoders[1].decode());
      const exit = typeof e.exitCode === 'number' && Number.isInteger(e.exitCode) ? e.exitCode : null;
      const terminal = terminalStatuses.has(e.status) ? e.status as TerminalStatus : 'unconfirmed';
      // Inconsistent success is not advertised as verified. Failed-without-exit reports a launcher failure.
      previous.row.status = terminal === 'succeeded' && (!previous.processId || exit !== 0) ? 'unconfirmed' : terminal;
      previous.row.exitCode = exit;
      previous.row.truncated ||= e.truncated === true;
      previous.finished = true;
    } else if (e.kind !== 'approval_closed' && e.kind !== 'approval_requested') return false;
    previous.seq = e.seq;
    return true;
  }
  function append(entry: Entry, side: 'stdout' | 'stderr', part: string) {
    const room = textLimit - entry.row[side].length;
    entry.row[side] += part.slice(0, room);
    entry.row.truncated ||= part.length > room;
  }
  return {
    receive,
    endTurn() {
      closed = true;
      for (const entry of entries) {
        if (!entry.finished) entry.row.status = 'unconfirmed';
      }
    },
    rows: () => entries.map(entry => ({ ...entry.row })),
  };
}
