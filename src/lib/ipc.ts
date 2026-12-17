import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type PermissionDecision = 'allow_once' | 'allow_session' | 'allow_always' | 'deny';

export interface HermesRuntimeStatus {
  available: boolean;
  source: 'bundled_resource' | 'dev_runtime' | 'system_path' | 'missing';
  program_path: string | null;
  hermes_home: string;
  message: string;
}

export interface HermesSessionSummary {
  session_id: string;
  acp_session_id: string;
  cwd: string;
  running: boolean;
  pending_permissions: number;
}

export interface HermesEventEnvelope {
  session_id: string;
  run_id: string;
  seq: number;
  kind:
    | 'session_ready'
    | 'message_chunk'
    | 'thought_chunk'
    | 'tool_call'
    | 'tool_call_update'
    | 'plan_update'
    | 'permission_request'
    | 'turn_finished'
    | 'session_error'
    | string;
  payload: Record<string, unknown>;
}

export interface HermesConfigView {
  provider: string;
  model: string;
  base_url: string;
  api_key_masked: string;
  approvals_mode: 'manual' | 'smart' | 'off' | string;
  max_iterations: number;
  redact_secrets: boolean;
}

export interface HermesConfigPatch {
  provider?: string;
  model?: string;
  base_url?: string;
  api_key?: string;
  approvals_mode?: string;
  max_iterations?: number;
  redact_secrets?: boolean;
}

export interface HermesExtensionsOverview {
  skills: string[];
  memories: string[];
  mcp_servers: string[];
}

export function isTauriEnv(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriEnv()) {
    throw new Error(`Tauri runtime unavailable for command: ${cmd}`);
  }
  return invoke<T>(cmd, args);
}

export const hermesApi = {
  runtimeStatus: () => tauriInvoke<HermesRuntimeStatus>('hermes_runtime_status'),
  createSession: (cwd: string, sessionId?: string) =>
    tauriInvoke<HermesSessionSummary>('hermes_session_create', {
      cwd,
      sessionId: sessionId ?? null,
    }),
  sendPrompt: (sessionId: string, text: string) =>
    tauriInvoke<string>('hermes_session_send', { sessionId, text }),
  cancelSession: (sessionId: string) =>
    tauriInvoke<void>('hermes_session_cancel', { sessionId }),
  listSessions: () => tauriInvoke<HermesSessionSummary[]>('hermes_session_list'),
  closeSession: (sessionId: string) =>
    tauriInvoke<void>('hermes_session_close', { sessionId }),
  respondPermission: (sessionId: string, requestId: string, decision: PermissionDecision) =>
    tauriInvoke<void>('hermes_permission_respond', { sessionId, requestId, decision }),
  getConfig: () => tauriInvoke<HermesConfigView>('hermes_config_get'),
  saveConfig: (patch: HermesConfigPatch) =>
    tauriInvoke<HermesConfigView>('hermes_config_save', { patch }),
  listExtensions: () => tauriInvoke<HermesExtensionsOverview>('hermes_extensions_list'),
  onEvent: async (handler: (ev: HermesEventEnvelope) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) {
      return () => {};
    }
    return listen<HermesEventEnvelope>('hermes://event', (event) => {
      handler(event.payload);
    });
  },
};
