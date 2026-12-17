import { create } from 'zustand';
import {
  hermesApi,
  type HermesEventEnvelope,
  type PermissionDecision,
} from '@/lib/ipc';

export interface ToolCallRecord {
  id: string;
  name: string;
  status: 'running' | 'completed' | 'failed';
  detail: string;
}

export interface ChatMessageItem {
  id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  thought?: string;
  tools: ToolCallRecord[];
  streaming?: boolean;
  createdAt: number;
}

export interface PendingPermissionItem {
  requestId: string;
  toolName: string;
  commandOrPath: string;
  riskLevel: string;
  options: PermissionDecision[];
}

export interface SessionRecord {
  sessionId: string;
  acpSessionId?: string;
  title: string;
  cwd: string;
  running: boolean;
  activeRunId: string | null;
  messages: ChatMessageItem[];
  pendingPermissions: PendingPermissionItem[];
  lastError: string | null;
  updatedAt: number;
}

interface RuntimeSessionState {
  sessions: Record<string, SessionRecord>;
  sessionOrder: string[];
  activeSessionId: string | null;
  ensureSession: (sessionId: string, cwd: string, title?: string) => void;
  createSession: (cwd: string, title?: string) => Promise<string>;
  selectSession: (sessionId: string) => void;
  sendMessage: (sessionId: string, text: string) => Promise<void>;
  cancelSession: (sessionId: string) => Promise<void>;
  closeSession: (sessionId: string) => Promise<void>;
  respondPermission: (
    sessionId: string,
    requestId: string,
    decision: PermissionDecision,
  ) => Promise<void>;
  applyEvent: (ev: HermesEventEnvelope) => void;
}

function extractTextFromPayload(payload: Record<string, unknown>): string {
  const content = payload.content as Record<string, unknown> | undefined;
  if (content && typeof content.text === 'string') return content.text;
  if (typeof payload.text === 'string') return payload.text;
  if (typeof payload.delta === 'string') return payload.delta;
  return '';
}

export const useRuntimeSessionStore = create<RuntimeSessionState>((set, get) => ({
  sessions: {},
  sessionOrder: [],
  activeSessionId: null,

  ensureSession: (sessionId, cwd, title) =>
    set((state) => {
      if (state.sessions[sessionId]) return state;
      const now = Date.now();
      return {
        sessions: {
          ...state.sessions,
          [sessionId]: {
            sessionId,
            title: title || '新对话',
            cwd,
            running: false,
            activeRunId: null,
            messages: [],
            pendingPermissions: [],
            lastError: null,
            updatedAt: now,
          },
        },
        sessionOrder: [sessionId, ...state.sessionOrder],
        activeSessionId: state.activeSessionId ?? sessionId,
      };
    }),

  createSession: async (cwd, title) => {
    const localId = `sess-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    get().ensureSession(localId, cwd, title || '新对话');
    set({ activeSessionId: localId });
    try {
      const summary = await hermesApi.createSession(cwd, localId);
      set((state) => {
        const cur = state.sessions[localId];
        if (!cur) return state;
        return {
          sessions: {
            ...state.sessions,
            [localId]: {
              ...cur,
              acpSessionId: summary.acp_session_id,
              cwd: summary.cwd,
            },
          },
        };
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set((state) => {
        const cur = state.sessions[localId];
        if (!cur) return state;
        return {
          sessions: {
            ...state.sessions,
            [localId]: { ...cur, lastError: msg },
          },
        };
      });
    }
    return localId;
  },

  // CRITICAL INVARIANT (DEC-003): Switching active session NEVER cancels background tasks.
  selectSession: (sessionId) =>
    set((state) => (state.sessions[sessionId] ? { activeSessionId: sessionId } : state)),

  sendMessage: async (sessionId, text) => {
    const trimmed = text.trim();
    if (!trimmed) return;
    const now = Date.now();
    const userMsg: ChatMessageItem = {
      id: `u-${now}`,
      role: 'user',
      content: trimmed,
      tools: [],
      createdAt: now,
    };
    const assistantMsg: ChatMessageItem = {
      id: `a-${now + 1}`,
      role: 'assistant',
      content: '',
      thought: '',
      tools: [],
      streaming: true,
      createdAt: now + 1,
    };

    set((state) => {
      const cur = state.sessions[sessionId];
      if (!cur) return state;
      const nextTitle = cur.messages.length === 0 ? trimmed.slice(0, 28) : cur.title;
      return {
        sessions: {
          ...state.sessions,
          [sessionId]: {
            ...cur,
            title: nextTitle,
            running: true,
            lastError: null,
            messages: [...cur.messages, userMsg, assistantMsg],
            updatedAt: now,
          },
        },
      };
    });

    try {
      const runId = await hermesApi.sendPrompt(sessionId, trimmed);
      set((state) => {
        const cur = state.sessions[sessionId];
        if (!cur) return state;
        return {
          sessions: {
            ...state.sessions,
            [sessionId]: { ...cur, activeRunId: runId },
          },
        };
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set((state) => {
        const cur = state.sessions[sessionId];
        if (!cur) return state;
        const msgs = cur.messages.map((m, idx) =>
          idx === cur.messages.length - 1 ? { ...m, streaming: false } : m,
        );
        return {
          sessions: {
            ...state.sessions,
            [sessionId]: {
              ...cur,
              running: false,
              lastError: msg,
              messages: msgs,
            },
          },
        };
      });
    }
  },

  cancelSession: async (sessionId) => {
    await hermesApi.cancelSession(sessionId);
    set((state) => {
      const cur = state.sessions[sessionId];
      if (!cur) return state;
      return {
        sessions: {
          ...state.sessions,
          [sessionId]: {
            ...cur,
            running: false,
            messages: cur.messages.map((m) => (m.streaming ? { ...m, streaming: false } : m)),
          },
        },
      };
    });
  },

  closeSession: async (sessionId) => {
    try {
      await hermesApi.closeSession(sessionId);
    } catch {
      // Ignore if session was never spawned on backend.
    }
    set((state) => {
      const nextSessions = { ...state.sessions };
      delete nextSessions[sessionId];
      const nextOrder = state.sessionOrder.filter((id) => id !== sessionId);
      const nextActive =
        state.activeSessionId === sessionId ? (nextOrder[0] ?? null) : state.activeSessionId;
      return {
        sessions: nextSessions,
        sessionOrder: nextOrder,
        activeSessionId: nextActive,
      };
    });
  },

  respondPermission: async (sessionId, requestId, decision) => {
    await hermesApi.respondPermission(sessionId, requestId, decision);
    set((state) => {
      const cur = state.sessions[sessionId];
      if (!cur) return state;
      return {
        sessions: {
          ...state.sessions,
          [sessionId]: {
            ...cur,
            pendingPermissions: cur.pendingPermissions.filter((p) => p.requestId !== requestId),
          },
        },
      };
    });
  },

  applyEvent: (ev) =>
    set((state) => {
      const cur = state.sessions[ev.session_id];
      if (!cur) return state;

      const messages = [...cur.messages];
      const ensureAssistant = () => {
        const last = messages[messages.length - 1];
        if (!last || last.role !== 'assistant') {
          messages.push({
            id: `a-${Date.now()}`,
            role: 'assistant',
            content: '',
            thought: '',
            tools: [],
            streaming: true,
            createdAt: Date.now(),
          });
        }
        return messages.length - 1;
      };

      if (ev.kind === 'message_chunk') {
        const idx = ensureAssistant();
        const delta = extractTextFromPayload(ev.payload);
        messages[idx] = { ...messages[idx], content: messages[idx].content + delta, streaming: true };
        return {
          sessions: {
            ...state.sessions,
            [ev.session_id]: { ...cur, messages, updatedAt: Date.now() },
          },
        };
      }

      if (ev.kind === 'thought_chunk') {
        const idx = ensureAssistant();
        const delta = extractTextFromPayload(ev.payload);
        messages[idx] = {
          ...messages[idx],
          thought: (messages[idx].thought || '') + delta,
          streaming: true,
        };
        return {
          sessions: {
            ...state.sessions,
            [ev.session_id]: { ...cur, messages, updatedAt: Date.now() },
          },
        };
      }

      if (ev.kind === 'tool_call' || ev.kind === 'tool_call_update') {
        const idx = ensureAssistant();
        const toolId = String(ev.payload.toolCallId ?? ev.payload.id ?? `tool-${ev.seq}`);
        const name = String(ev.payload.title ?? ev.payload.name ?? 'tool');
        const rawStatus = String(ev.payload.status ?? 'running').toLowerCase();
        const status: ToolCallRecord['status'] =
          rawStatus.includes('fail') || rawStatus.includes('err')
            ? 'failed'
            : rawStatus.includes('complete') || rawStatus.includes('done')
              ? 'completed'
              : 'running';
        const detail =
          typeof ev.payload.rawInput === 'string'
            ? ev.payload.rawInput
            : JSON.stringify(ev.payload.rawInput ?? ev.payload.content ?? '');

        const existingTools = [...messages[idx].tools];
        const found = existingTools.findIndex((t) => t.id === toolId);
        if (found >= 0) {
          existingTools[found] = { ...existingTools[found], status, detail };
        } else {
          existingTools.push({ id: toolId, name, status, detail });
        }
        messages[idx] = { ...messages[idx], tools: existingTools };
        return {
          sessions: {
            ...state.sessions,
            [ev.session_id]: { ...cur, messages, updatedAt: Date.now() },
          },
        };
      }

      if (ev.kind === 'permission_request') {
        const req: PendingPermissionItem = {
          requestId: String(ev.payload.request_id ?? `perm-${ev.seq}`),
          toolName: String(ev.payload.tool_name ?? 'terminal'),
          commandOrPath: String(ev.payload.command_or_path ?? ''),
          riskLevel: String(ev.payload.risk_level ?? 'high'),
          options: Array.isArray(ev.payload.options)
            ? (ev.payload.options as PermissionDecision[])
            : ['allow_once', 'allow_session', 'allow_always', 'deny'],
        };
        return {
          sessions: {
            ...state.sessions,
            [ev.session_id]: {
              ...cur,
              pendingPermissions: [...cur.pendingPermissions, req],
            },
          },
        };
      }

      if (ev.kind === 'turn_finished') {
        const finalized = messages.map((m) => (m.streaming ? { ...m, streaming: false } : m));
        return {
          sessions: {
            ...state.sessions,
            [ev.session_id]: {
              ...cur,
              running: false,
              activeRunId: null,
              messages: finalized,
              updatedAt: Date.now(),
            },
          },
        };
      }

      if (ev.kind === 'session_error') {
        const finalized = messages.map((m) => (m.streaming ? { ...m, streaming: false } : m));
        const errText = String(ev.payload.message ?? 'Hermes session error');
        return {
          sessions: {
            ...state.sessions,
            [ev.session_id]: {
              ...cur,
              running: false,
              activeRunId: null,
              lastError: errText,
              messages: finalized,
              updatedAt: Date.now(),
            },
          },
        };
      }

      return state;
    }),
}));
