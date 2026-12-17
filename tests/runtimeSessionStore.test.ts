import { describe, expect, it, vi, beforeEach } from 'vitest';
import { useRuntimeSessionStore } from '../src/stores/runtimeSessionStore';
import { hermesApi } from '../src/lib/ipc';

describe('runtimeSessionStore multi-session concurrency', () => {
  beforeEach(() => {
    useRuntimeSessionStore.setState({
      sessions: {},
      sessionOrder: [],
      activeSessionId: null,
    });
  });

  it('switching active session never cancels background running tasks and routes events strictly by session_id', async () => {
    const cancelSpy = vi.spyOn(hermesApi, 'cancelSession').mockResolvedValue();
    const store = useRuntimeSessionStore.getState();

    store.ensureSession('sess-A', 'E:\\repoA', 'Task A');
    store.ensureSession('sess-B', 'E:\\repoB', 'Task B');
    useRuntimeSessionStore.setState((s) => ({
      sessions: {
        ...s.sessions,
        'sess-A': { ...s.sessions['sess-A'], running: true, activeRunId: 'run-1' },
        'sess-B': { ...s.sessions['sess-B'], running: true, activeRunId: 'run-2' },
      },
      activeSessionId: 'sess-A',
    }));

    // Switch to sess-B while sess-A is running
    useRuntimeSessionStore.getState().selectSession('sess-B');
    expect(useRuntimeSessionStore.getState().activeSessionId).toBe('sess-B');
    expect(cancelSpy).not.toHaveBeenCalled();
    expect(useRuntimeSessionStore.getState().sessions['sess-A'].running).toBe(true);

    // Events for sess-A keep landing cleanly in sess-A without leaking into sess-B
    useRuntimeSessionStore.getState().applyEvent({
      session_id: 'sess-A',
      run_id: 'run-1',
      seq: 1,
      kind: 'message_chunk',
      payload: { content: { type: 'text', text: 'background A output' } },
    });
    useRuntimeSessionStore.getState().applyEvent({
      session_id: 'sess-B',
      run_id: 'run-2',
      seq: 1,
      kind: 'message_chunk',
      payload: { content: { type: 'text', text: 'foreground B output' } },
    });

    const after = useRuntimeSessionStore.getState();
    expect(after.sessions['sess-A'].messages[0].content).toBe('background A output');
    expect(after.sessions['sess-B'].messages[0].content).toBe('foreground B output');
  });

  it('queues permission_request and clears it after respondPermission', async () => {
    const permSpy = vi.spyOn(hermesApi, 'respondPermission').mockResolvedValue();
    useRuntimeSessionStore.getState().ensureSession('sess-P', 'E:\\repo', 'Perm Test');

    useRuntimeSessionStore.getState().applyEvent({
      session_id: 'sess-P',
      run_id: 'run-9',
      seq: 1,
      kind: 'permission_request',
      payload: {
        request_id: 'perm-1',
        tool_name: 'terminal',
        command_or_path: 'git status',
        risk_level: 'low',
        options: ['allow_once', 'allow_session', 'deny'],
      },
    });

    expect(useRuntimeSessionStore.getState().sessions['sess-P'].pendingPermissions).toHaveLength(1);

    await useRuntimeSessionStore
      .getState()
      .respondPermission('sess-P', 'perm-1', 'allow_session');

    expect(permSpy).toHaveBeenCalledWith('sess-P', 'perm-1', 'allow_session');
    expect(useRuntimeSessionStore.getState().sessions['sess-P'].pendingPermissions).toHaveLength(0);
  });
});
