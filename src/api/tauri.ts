import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen, type UnlistenFn } from '@tauri-apps/api/event';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { ReviewResult, ReviewPatch } from '../utils/gitReview';
import type { TargetList, TestTarget } from '../utils/projectChecks';
import { sanitizeForIpc } from '../utils/unicodeSanitizer';

const TAURI_RUNTIME_AT_LOAD =
  typeof window !== 'undefined' &&
  Boolean((window as unknown as Record<string, unknown>).__TAURI_INTERNALS__);

export function isTauriRuntime(): boolean {
  if (typeof window !== 'undefined') {
    return Boolean((window as unknown as Record<string, unknown>).__TAURI_INTERNALS__);
  }
  return TAURI_RUNTIME_AT_LOAD;
}

const WEB_ACCESS_TOKEN_STORAGE_KEY = 'devnote.web.accessToken';

export function captureWebAccessTokenFromLocation(): string {
  if (typeof window === 'undefined') return '';
  try {
    const url = new URL(window.location.href);
    const tokenFromUrl = (url.searchParams.get('token') || '').trim();
    if (tokenFromUrl) {
      localStorage.setItem(WEB_ACCESS_TOKEN_STORAGE_KEY, tokenFromUrl);
      url.searchParams.delete('token');
      window.history.replaceState({}, '', url.pathname + url.search + url.hash);
      return tokenFromUrl;
    }
    return (localStorage.getItem(WEB_ACCESS_TOKEN_STORAGE_KEY) || '').trim();
  } catch {
    return '';
  }
}

export function getWebAccessToken(): string {
  return captureWebAccessTokenFromLocation();
}

function buildWebAuthHeaders(extra?: Record<string, string>): Record<string, string> {
  const headers: Record<string, string> = { ...(extra || {}) };
  const token = getWebAccessToken();
  if (token) {
    headers['X-DevNote-Token'] = token;
    headers['Authorization'] = `Bearer ${token}`;
  }
  return headers;
}

if (typeof window !== 'undefined' && !isTauriRuntime()) {
  captureWebAccessTokenFromLocation();
}

let sharedSse: EventSource | null = null;
function getSharedEventSource(): EventSource | null {
  if (typeof window === 'undefined' || typeof EventSource === 'undefined') return null;
  if (!sharedSse || sharedSse.readyState === EventSource.CLOSED) {
    const token = getWebAccessToken();
    const sseUrl = token ? `/api/events?token=${encodeURIComponent(token)}` : '/api/events?token=';
    sharedSse = new EventSource(sseUrl);
  }
  return sharedSse;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const safeArgs = args ? sanitizeForIpc(args) : undefined;
  if (isTauriRuntime()) {
    return tauriInvoke<T>(cmd, safeArgs);
  }
  if (args?.agentTarget != null) throw new Error('任务仓库仅支持桌面主窗口');
  const resp = await fetch(`/api/invoke/${encodeURIComponent(cmd)}`, {
    method: 'POST',
    headers: buildWebAuthHeaders({ 'Content-Type': 'application/json' }),
    body: JSON.stringify(safeArgs ?? {}),
  });
  const payload = (await resp.json()) as { ok?: boolean; data?: T; error?: string };
  if (!resp.ok || payload.ok === false) {
    throw new Error(payload.error || `HTTP ${resp.status}`);
  }
  return payload.data as T;
}

async function listen<T>(
  event: string,
  cb: (ev: { payload: T }) => void,
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return tauriListen<T>(event, cb);
  }
  const es = getSharedEventSource();
  if (!es) {
    return () => {};
  }
  const handler = (msg: Event) => {
    try {
      const raw = (msg as MessageEvent).data;
      const parsed = typeof raw === 'string' ? (JSON.parse(raw) as T) : (raw as T);
      cb({ payload: parsed });
    } catch {
      // ignore malformed SSE frame
    }
  };
  es.addEventListener(event, handler);
  return () => {
    es.removeEventListener(event, handler);
  };
}

export interface WebServerStatus {
  running: boolean;
  host: string;
  port: number;
  allowLan: boolean;
  localUrl: string;
  lanUrl: string | null;
  accessToken?: string;
}

export interface LocalCliStatus {
  id: string;
  label: string;
  providerType: string;
  command: string;
  installed: boolean;
  resolvedPath: string;
  version: string;
  installHint: string;
}

export interface AiProviderView {
  id: number;
  name: string;
  providerType: 'openai_api' | 'claude_code' | 'codex' | 'pi' | 'custom_cli';
  baseUrl: string;
  apiKeyMasked: string;
  modelName: string;
  cliCommand: string;
  cliArgs: string;
  workingDir: string;
  timeoutSeconds: number;
  active: boolean;
  updatedAt: string;
}

export interface ProviderTestResult {
  success: boolean;
  elapsedMs: number;
  reply: string;
  message: string;
}

export interface InterviewerView {
  id: number;
  name: string;
  roleTitle: string;
  difficulty: string;
  avatarEmoji: string;
  systemPrompt: string;
  dimensions: string[];
  maxRounds: number;
  ttsVoice: string;
  ttsRate: string;
  boundFolderIds: number[];
  boundDocIds: number[];
  resolvedDocCount: number;
}

export interface FolderItem {
  id: number;
  parentId: number;
  name: string;
  fullPath: string;
  docCount: number;
}

export interface KnowledgeFolderSummary {
  folders: FolderItem[];
  totalDocs: number;
  totalChunks: number;
}

export interface PagedDocsResult {
  items: DocItem[];
  total: number;
}

export interface KnowledgeImportProgress {
  current: number;
  total: number;
  fileName: string;
}

export interface DocItem {
  id: number;
  folderId: number;
  fileName: string;
  relativePath: string;
  fileType: string;
  fileSize: number;
  chunkCount: number;
  createdAt: string;
}

export interface RagHit {
  chunkId: number;
  docId: number;
  headingPath: string;
  content: string;
  score: number;
}

export interface MessageView {
  id: number;
  role: 'USER' | 'ASSISTANT';
  stage: string;
  content: string;
  citations: RagHit[];
  createdAt: string;
}

export interface InterviewSessionDetail {
  sessionId: number;
  interviewer: InterviewerView;
  candidateName: string;
  resumeText: string;
  currentStage: string;
  roundCount: number;
  status: string;
  messages: MessageView[];
}

export interface InterviewReportView {
  sessionId: number;
  overallScore: number;
  recommendation: string;
  reportMarkdown: string;
  createdAt: string;
}

export interface HistoryItem {
  sessionId: number;
  interviewerName: string;
  interviewerEmoji: string;
  candidateName: string;
  status: string;
  currentStage: string;
  roundCount: number;
  overallScore: number | null;
  recommendation: string | null;
  createdAt: string;
}

export interface ResumeVersionItem {
  id: number;
  resumeId: number;
  versionNo: number;
  versionTag: string;
  sourceType: string;
  templateCode: string;
  themeColor: string;
  changeSummary: string;
  contentJson: string;
  createdAt: string;
}

export interface ResumeSummary {
  id: number;
  title: string;
  targetRole: string;
  targetJd: string;
  templateCode: string;
  themeColor: string;
  currentVersionId: number | null;
  currentVersionNo: number;
  updatedAt: string;
  versions: ResumeVersionItem[];
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseName: string;
  releaseNotes: string;
  publishedAt: string;
  releaseUrl: string;
  assetName: string;
  downloadUrl: string;
  assetSize: number;
}

export interface UpdateDownloadProgress {
  downloaded: number;
  total: number;
  percent: number;
}

export interface ProjectLangStat {
  language: string;
  count: number;
  lines: number;
}

export interface ProjectModuleStat {
  name: string;
  path: string;
  fileCount: number;
  lineCount: number;
  primaryLanguage: string;
  role: string;
}

export interface ScannedFileDigest {
  relativePath: string;
  modulePath: string;
  category: string;
  language: string;
  lineCount: number;
  symbols: string[];
  snippet: string;
  score: number;
}

export interface ProjectScanSummary {
  projectName: string;
  rootPath: string;
  fileCount: number;
  totalLines: number;
  languages: ProjectLangStat[];
  modules: ProjectModuleStat[];
  techStack: string[];
  directoryTree: string;
  keyFiles: string[];
  apiEndpoints: string[];
  dataModels: string[];
  coreFiles: ScannedFileDigest[];
  gitCommits: string[];
  promptContext: string;
}

export interface SimpleChatTurn {
  role: 'user' | 'assistant';
  content: string;
}

export interface ProjectCheckResult {
  runId?: string;
  status: 'succeeded' | 'failed' | 'timeout' | 'cancelled';
  exitCode: number | null;
  stdout: string;
  stderr: string;
  elapsedMs: number;
  truncated: boolean;
}

export type ToolApprovalDecision = 'allow_once' | 'allow_session' | 'deny';

export interface ToolApprovalRequestPayload {
  sessionId: string;
  approvalId: string;
  toolName: string;
  category: string;
  summary: string;
  detail: string;
  riskLevel: 'low' | 'medium' | 'high' | string;
  cwd?: string | null;
}

export interface ChatAttachmentInput {
  name: string;
  content: string;
}

export interface ChatImageInput {
  name: string;
  mimeType: string;
  dataBase64: string;
}

export interface ResumeChatReply {
  reply: string;
  updatedResumeJson: string | null;
}

export interface ProjectItemScanDelta {
  key: string;
  delta: string;
}

export interface QuizQuestionItem {
  id: string;
  title: string;
  category: string;
  difficulty: string;
  sourceType: string;
  knowledgeRef: string;
  keyPoints: string[];
  hint: string;
}

export interface QuizGenerateResult {
  questions: QuizQuestionItem[];
  matchedDocs: string[];
}

export interface QuizEvaluationResult {
  score: number;
  verdict: string;
  strengths: string[];
  gaps: string[];
  standardAnswer: string;
  deepExplanation: string;
}

export interface QuizSessionView {
  id: number;
  title: string;
  difficulty: string;
  focusTopic: string;
  resumeText: string;
  folderId: number;
  matchedDocsJson: string;
  questionsJson: string;
  statesJson: string;
  activeIndex: number;
  createdAt: string;
  updatedAt: string;
}

export const STREAM_CANCELLED_ERR = '__STREAM_CANCELLED__';

export function isStreamCancelled(err: unknown): boolean {
  return String(err).includes(STREAM_CANCELLED_ERR);
}

export interface AgentTarget {
  root: string;
  revision: string;
}

const callWorkspaceChat = (params: {
    projectId: string;
    projectName: string;
    projectRole: string;
    directoryTree: string;
    activeDocPath: string;
    activeDocContent: string;
    docsSnapshot: Array<{ path: string; content: string }>;
    contextSummary?: string | null;
    learningAnchor?: string | null;
    history: SimpleChatTurn[];
    userMessage: string;
    projectPaths?: string[] | null;
    agentTarget?: AgentTarget | null;
    attachments?: ChatAttachmentInput[] | null;
    thinkingLevel?: string | null;
    maxOutputTokens?: number | null;
    images?: ChatImageInput[] | null;
    assistantMode?: string | null;
    responseVisualIntent?: import("../utils/replyVisualPolicy").ReplyVisualIntent;
    permissionMode?: string | null;
    sessionId?: string | null;
    enabledRuleFiles?: string[] | null;
    postEditHook?: string | null;
    activePlanContext?: string | null;
    sddPhaseHint?: string | null;
  }) =>
    invoke<{ text: string; finishReason?: 'length' }>('project_chat_workspace', {
      projectId: params.projectId,
      projectName: params.projectName,
      projectRole: params.projectRole,
      directoryTree: params.directoryTree,
      activeDocPath: params.activeDocPath,
      activeDocContent: params.activeDocContent,
      docsSnapshot: params.docsSnapshot,
      contextSummary: params.contextSummary ?? null,
      learningAnchor: params.learningAnchor ?? null,
      history: params.history,
      userMessage: params.userMessage,
      projectPaths: params.projectPaths ?? null,
      agentTarget: params.agentTarget ?? null,
      attachments: params.attachments ?? null,
      thinkingLevel: params.thinkingLevel ?? null,
      maxOutputTokens: params.maxOutputTokens ?? null,
      images: params.images ?? null,
      assistantMode: params.assistantMode ?? null,
      responseVisualIntent: params.responseVisualIntent ?? null,
      permissionMode: params.permissionMode ?? null,
      sessionId: params.sessionId ?? null,
      enabledRuleFiles: params.enabledRuleFiles ?? null,
      postEditHook: params.postEditHook ?? null,
      activePlanContext: params.activePlanContext ?? null,
      sddPhaseHint: params.sddPhaseHint ?? null,
    });

export const tauriApi = {
  // Stream Control
  // Never forward a local task to the remote web API.
  onProjectCheckOutput: (cb: (payload: { taskId: string; stderr: boolean; bytes: number[] }) => void) =>
    tauriListen<{ taskId: string; stderr: boolean; bytes: number[] }>('project-check-output', ev => cb(ev.payload)),
  projectAgentTargets: (projectDir: string) =>
    tauriInvoke<{ targets: AgentTarget[]; limited: boolean; skipped: number }>('project_agent_targets', { projectDir }),
  projectTestTargets: (projectDir: string, preset: string) =>
    tauriInvoke<TargetList>('project_test_targets', { projectDir, preset }),
  runProjectCheck: (projectDir: string, taskId: string, preset: string, testTarget?: TestTarget) =>
    tauriInvoke<ProjectCheckResult>('run_project_check', { projectDir, taskId, preset, testTarget }),
  cancelAiStream: (streamKey: string) => invoke<boolean>('cancel_ai_stream', { streamKey }),

  // AI Providers & Local CLIs
  detectLocalClis: () => invoke<LocalCliStatus[]>('detect_local_ai_clis'),
  listAiProviders: () => invoke<AiProviderView[]>('list_ai_providers'),
  saveAiProvider: (req: Record<string, unknown>) => invoke<AiProviderView>('save_ai_provider', { req }),
  activateAiProvider: (id: number) => invoke<void>('activate_ai_provider', { id }),
  switchActiveProviderModel: (id: number, modelName?: string | null) =>
    invoke<AiProviderView>('switch_active_provider_model', { id, modelName: modelName ?? null }),
  fetchAiProviderModels: (req: {
    id?: number | null;
    providerType?: string;
    baseUrl?: string;
    apiKey?: string;
    timeoutSeconds?: number;
  }) => invoke<string[]>('fetch_ai_provider_models', { req }),
  resetCliSession: (sessionKey?: string | null) =>
    invoke<number>('reset_cli_session', { sessionKey: sessionKey ?? null }),
  listCliSessions: () =>
    invoke<
      Array<{
        sessionKey: string;
        providerType: string;
        modelName: string;
        pid?: number | null;
        remoteSessionId?: string | null;
        idleSeconds: number;
      }>
    >('list_cli_sessions'),
  deleteAiProvider: (id: number) => invoke<void>('delete_ai_provider', { id }),
  testAiProvider: (req: Record<string, unknown>) => invoke<ProviderTestResult>('test_ai_provider', { req }),

  // Interviewers
  listInterviewers: () => invoke<InterviewerView[]>('list_interviewers'),
  saveInterviewer: (req: Record<string, unknown>) => invoke<number>('save_interviewer', { req }),
  deleteInterviewer: (id: number) => invoke<void>('delete_interviewer', { id }),

  // Knowledge Base (Paginated & Async Batch)
  getKnowledgeOverview: () => invoke<{ folders: FolderItem[]; docs: DocItem[] }>('get_knowledge_overview'),
  listKnowledgeFolders: () => invoke<KnowledgeFolderSummary>('list_knowledge_folders'),
  listKnowledgeDocs: (folderId: number, keyword = '', page = 1, pageSize = 30) =>
    invoke<PagedDocsResult>('list_knowledge_docs', { folderId, keyword, page, pageSize }),
  createKnowledgeFolder: (parentId: number, name: string) =>
    invoke<number>('create_knowledge_folder', { parentId, name }),
  syncProjectDocToKnowledge: (projectName: string, docTitle: string, content: string) =>
    invoke<number>('sync_project_doc_to_knowledge', { projectName, docTitle, content }),
  scanLocalMcpServers: (projectDir?: string | null) =>
    invoke<
      Array<{
        id: string;
        name: string;
        transport: 'stdio' | 'http' | 'sse';
        command?: string;
        args?: string[];
        url?: string;
        envKeys?: string[];
        source: string;
      }>
    >('scan_local_mcp_servers', { projectDir: projectDir ?? null }),
  scanLocalSkills: (projectDir?: string | null) =>
    invoke<
      Array<{
        slug: string;
        name: string;
        description: string;
        instructions: string;
        source: string;
        filePath: string;
      }>
    >('scan_local_skills', { projectDir: projectDir ?? null }),
  scanLocalSshHosts: () =>
    invoke<
      Array<{
        alias: string;
        host: string;
        port: number;
        username: string;
        identityFile?: string;
      }>
    >('scan_local_ssh_hosts'),
  testSshHost: (params: {
    host: string;
    port?: number;
    username: string;
    identityFile?: string | null;
    password?: string | null;
  }) =>
    invoke<{
      success: boolean;
      elapsedMs: number;
      message: string;
      stdout: string;
      stderr: string;
    }>('test_ssh_host', {
      host: params.host,
      port: params.port ?? 22,
      username: params.username,
      identityFile: params.identityFile ?? null,
      password: params.password ?? null,
    }),
  runSshCommand: (params: {
    host: string;
    port?: number;
    username: string;
    identityFile?: string | null;
    password?: string | null;
    remoteCommand: string;
    timeoutSeconds?: number;
  }) =>
    invoke<{
      success: boolean;
      exitCode: number;
      elapsedMs: number;
      stdout: string;
      stderr: string;
    }>('run_ssh_command', {
      host: params.host,
      port: params.port ?? 22,
      username: params.username,
      identityFile: params.identityFile ?? null,
      password: params.password ?? null,
      remoteCommand: params.remoteCommand,
      timeoutSeconds: params.timeoutSeconds ?? 60,
    }),
  deployProjectViaSsh: (params: {
    host: string;
    port?: number;
    username: string;
    identityFile?: string | null;
    password?: string | null;
    localDir: string;
    remoteDir: string;
    excludePatterns?: string[] | null;
    postDeployCmd?: string | null;
  }) =>
    invoke<{
      success: boolean;
      elapsedMs: number;
      steps: string[];
      stdout: string;
      stderr: string;
      message: string;
    }>('deploy_project_via_ssh', {
      host: params.host,
      port: params.port ?? 22,
      username: params.username,
      identityFile: params.identityFile ?? null,
      password: params.password ?? null,
      localDir: params.localDir,
      remoteDir: params.remoteDir,
      excludePatterns: params.excludePatterns ?? null,
      postDeployCmd: params.postDeployCmd ?? null,
    }),
  deleteKnowledgeFolder: (folderId: number) => invoke<void>('delete_knowledge_folder', { folderId }),
  clearKnowledgeBase: () => invoke<void>('clear_knowledge_base'),
  importKnowledgeFiles: (folderId: number, paths: string[]) =>
    invoke<number>('import_knowledge_files', { folderId, paths }),
  importKnowledgeDirectory: (folderId: number, dirPath: string) =>
    invoke<number>('import_knowledge_directory', { folderId, dirPath }),
  onKnowledgeImportProgress: (cb: (payload: KnowledgeImportProgress) => void): Promise<UnlistenFn> =>
    listen<KnowledgeImportProgress>('knowledge-import-progress', (ev) => cb(ev.payload)),
  deleteKnowledgeDoc: (docId: number) => invoke<void>('delete_knowledge_doc', { docId }),
  getDocChunks: (docId: number) =>
    invoke<Array<{ id: number; chunkIndex: number; headingPath: string; content: string }>>('get_doc_chunks', {
      docId,
    }),
  searchKnowledgeRag: (query: string, folderId?: number, topK = 5) =>
    invoke<RagHit[]>('search_knowledge_rag', { query, folderId: folderId || null, topK }),

  // Interview Room & History
  startInterview: (interviewerId: number, candidateName: string, resumeText: string) =>
    invoke<number>('start_interview', { interviewerId, candidateName, resumeText }),
  generateInterviewOpening: (sessionId: number) =>
    invoke<string>('generate_interview_opening', { sessionId }),
  getInterviewSession: (sessionId: number) => invoke<InterviewSessionDetail>('get_interview_session', { sessionId }),
  sendInterviewMessage: (sessionId: number, userContent: string) =>
    invoke<{ reply: string; stage: string; roundCount: number; finished: boolean; citations: RagHit[] }>(
      'send_interview_message',
      { sessionId, userContent },
    ),
  retryLastInterviewReply: (sessionId: number) =>
    invoke<{ reply: string; stage: string; roundCount: number; finished: boolean; citations: RagHit[] }>(
      'retry_last_interview_reply',
      { sessionId },
    ),
  finishInterview: (sessionId: number) => invoke<InterviewReportView>('finish_interview', { sessionId }),
  synthesizeInterviewTts: (params: { text: string; voice?: string | null; rate?: string | null }) =>
    invoke<{
      audioDataUrl: string;
      engine: string;
      voice: string;
      rate: string;
    }>('synthesize_interview_tts', {
      text: params.text,
      voice: params.voice ?? null,
      rate: params.rate ?? null,
    }),
  listInterviewHistory: () => invoke<HistoryItem[]>('list_interview_history'),
  getInterviewReport: (sessionId: number) => invoke<InterviewReportView | null>('get_interview_report', { sessionId }),
  deleteInterviewSession: (sessionId: number) => invoke<void>('delete_interview_session', { sessionId }),
  onInterviewStream: (cb: (payload: { sessionId: number; delta: string }) => void): Promise<UnlistenFn> =>
    listen<{ sessionId: number; delta: string }>('interview-stream', (ev) => cb(ev.payload)),

  // Resume Studio
  listResumes: () => invoke<ResumeSummary[]>('list_resumes'),
  createResume: (title: string, targetRole: string, contentJson?: string, sourceType?: string) =>
    invoke<number>('create_resume', {
      title,
      targetRole,
      contentJson: contentJson ?? null,
      sourceType: sourceType ?? null,
    }),
  saveResumeVersion: (params: {
    resumeId: number;
    title: string;
    targetRole: string;
    targetJd: string;
    templateCode: string;
    themeColor: string;
    versionTag: string;
    changeSummary: string;
    sourceType: string;
    contentJson: string;
    createNewVersion: boolean;
  }) => invoke<number>('save_resume_version', params),
  rollbackResumeVersion: (resumeId: number, targetVersionId: number) =>
    invoke<number>('rollback_resume_version', { resumeId, targetVersionId }),
  deleteResume: (resumeId: number) => invoke<void>('delete_resume', { resumeId }),
  aiGenerateResume: (title: string, targetRole: string, targetJd: string, rawBackground: string) =>
    invoke<number>('ai_generate_resume', { title, targetRole, targetJd, rawBackground }),
  aiOptimizeResume: (targetRole: string, targetJd: string, contentJson: string) =>
    invoke<{
      diagnosisScore: number;
      summaryComment: string;
      missingKeywords: string[];
      suggestions: Array<{
        id: string;
        section: string;
        label: string;
        reason: string;
        before: string;
        after: string;
      }>;
    }>('ai_optimize_resume', { targetRole, targetJd, contentJson }),

  // Local Project Scanner & Resume Co-Pilot Chat
  scanLocalProject: (path: string) => invoke<ProjectScanSummary>('scan_local_project', { path }),
  aiScanProjectDirectory: (path: string, targetRole: string) =>
    invoke<string>('ai_scan_project_directory', { path, targetRole }),
  aiScanProjectItem: (params: {
    path: string;
    targetRole: string;
    currentProjectJson?: string | null;
    itemKey?: string | null;
  }) =>
    invoke<string>('ai_scan_project_item', {
      path: params.path,
      targetRole: params.targetRole,
      currentProjectJson: params.currentProjectJson ?? null,
      itemKey: params.itemKey ?? null,
    }),
  onProjectItemScanStream: (cb: (payload: ProjectItemScanDelta) => void): Promise<UnlistenFn> =>
    listen<ProjectItemScanDelta>('project-item-scan-stream', (ev) => cb(ev.payload)),
  onProjectItemScanActivity: (cb: (payload: ProjectItemScanDelta) => void): Promise<UnlistenFn> =>
    listen<ProjectItemScanDelta>('project-item-scan-activity', (ev) => cb(ev.payload)),
  extractResumeAttachmentText: (path: string) => invoke<string>('extract_resume_attachment_text', { path }),
  onProjectAiScanStream: (cb: (payload: { delta: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string }>('project-ai-scan-stream', (ev) => cb(ev.payload)),
  onProjectAiScanActivity: (cb: (payload: { delta: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string }>('project-ai-scan-activity', (ev) => cb(ev.payload)),
  analyzeProjectArchitecture: (projectContext: string, targetRole: string) =>
    invoke<string>('analyze_project_architecture', { projectContext, targetRole }),
  onProjectAnalysisStream: (cb: (payload: { delta: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string }>('project-analysis-stream', (ev) => cb(ev.payload)),
  onResumeGenerateStream: (cb: (payload: { delta: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string }>('resume-generate-stream', (ev) => cb(ev.payload)),
  resumeChatRefine: (params: {
    resumeJson: string;
    targetRole: string;
    history: SimpleChatTurn[];
    userMessage: string;
    projectContext?: string | null;
    projectPaths?: string[] | null;
    attachments?: ChatAttachmentInput[] | null;
  }) =>
    invoke<ResumeChatReply>('resume_chat_refine', {
      resumeJson: params.resumeJson,
      targetRole: params.targetRole,
      history: params.history,
      userMessage: params.userMessage,
      projectContext: params.projectContext ?? null,
      projectPaths: params.projectPaths ?? null,
      attachments: params.attachments ?? null,
    }),
  onResumeChatStream: (cb: (payload: { delta: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string }>('resume-chat-stream', (ev) => cb(ev.payload)),
  onResumeChatActivity: (cb: (payload: { delta: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string }>('resume-chat-activity', (ev) => cb(ev.payload)),

  projectChatWorkspace: (params: Parameters<typeof callWorkspaceChat>[0]): Promise<string> =>
    callWorkspaceChat(params).then((reply) => reply.text),
  projectChatWorkspaceWithOutcome: callWorkspaceChat,
  respondToolApproval: (approvalId: string, decision: ToolApprovalDecision, sessionId: string) =>
    invoke<boolean>('respond_tool_approval', { approvalId, decision, sessionId }),
  onToolApprovalRequest: (cb: (payload: ToolApprovalRequestPayload) => void): Promise<UnlistenFn> =>
    listen<ToolApprovalRequestPayload>('tool-approval-request', (ev) => cb(ev.payload)),
  compactProjectChat: (params: {
    projectName: string;
    existingSummary?: string | null;
    history: SimpleChatTurn[];
  }) =>
    invoke<string>('compact_project_chat', {
      projectName: params.projectName,
      existingSummary: params.existingSummary ?? null,
      history: params.history,
    }),
  onProjectChatStream: (cb: (payload: { delta: string; sessionId?: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string; sessionId?: string }>('project-chat-stream', (ev) => cb(ev.payload)),
  onProjectChatActivity: (cb: (payload: { delta: string; sessionId?: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string; sessionId?: string }>('project-chat-activity', (ev) => cb(ev.payload)),
  onProjectChatUsage: (
    cb: (payload: {
      sessionId?: string;
      promptTokens: number;
      completionTokens: number;
      totalTokens: number;
    }) => void
  ): Promise<UnlistenFn> =>
    listen<{
      sessionId?: string;
      promptTokens: number;
      completionTokens: number;
      totalTokens: number;
    }>('project-chat-usage', (ev) => cb(ev.payload)),
  readProjectRuleFiles: (projectDir: string) =>
    invoke<
      Array<{
        fileName: string;
        relativePath: string;
        byteSize: number;
        defaultEnabled: boolean;
        truncated: boolean;
        preview: string;
        content: string;
      }>
    >('read_project_rule_files', { projectDir }),
  readProjectSddState: (projectDir: string) =>
    invoke<{
      initialized: boolean;
      hasConstitution: boolean;
      constitutionPreview: string;
      activeFeature: string | null;
      phase: string;
      specApproved: boolean;
      planApproved: boolean;
      tasksCompleted: number;
      tasksTotal: number;
      updatedAt: string;
    }>('read_project_sdd_state', { projectDir }),
  initProjectSddConstitution: (projectDir: string, content: string) =>
    invoke<{
      initialized: boolean;
      hasConstitution: boolean;
      constitutionPreview: string;
      activeFeature: string | null;
      phase: string;
      specApproved: boolean;
      planApproved: boolean;
      tasksCompleted: number;
      tasksTotal: number;
      updatedAt: string;
    }>('init_project_sdd_constitution', { projectDir, content }),

  // Resume + Knowledge Base Quiz & Coaching
  generateQuizQuestions: (params: {
    resumeText: string;
    folderId?: number | null;
    count?: number;
    difficulty?: string;
    focusTopic?: string;
  }) =>
    invoke<QuizGenerateResult>('generate_quiz_questions', {
      resumeText: params.resumeText,
      folderId: params.folderId ?? null,
      count: params.count ?? 5,
      difficulty: params.difficulty ?? '中高级',
      focusTopic: params.focusTopic ?? '',
    }),
  evaluateQuizAnswer: (params: {
    question: string;
    keyPoints: string[];
    userAnswer: string;
    resumeText?: string | null;
  }) =>
    invoke<QuizEvaluationResult>('evaluate_quiz_answer', {
      question: params.question,
      keyPoints: params.keyPoints,
      userAnswer: params.userAnswer,
      resumeText: params.resumeText ?? null,
    }),
  explainQuizFollowup: (params: {
    question: string;
    standardAnswer: string;
    history: SimpleChatTurn[];
    userQuestion: string;
  }) => invoke<string>('explain_quiz_followup', params),
  onQuizExplainStream: (cb: (payload: { delta: string }) => void): Promise<UnlistenFn> =>
    listen<{ delta: string }>('quiz-explain-stream', (ev) => cb(ev.payload)),
  listQuizSessions: () => invoke<QuizSessionView[]>('list_quiz_sessions'),
  saveQuizSession: (req: {
    id?: number | null;
    title: string;
    difficulty: string;
    focusTopic: string;
    resumeText: string;
    folderId: number;
    matchedDocsJson: string;
    questionsJson: string;
    statesJson: string;
    activeIndex: number;
  }) => invoke<number>('save_quiz_session', { req }),
  deleteQuizSession: (id: number) => invoke<void>('delete_quiz_session', { id }),

  // Native Desktop File & Directory Dialogs
  pickDirectory: async (): Promise<string | null> => {
    const selected = await open({
      directory: true,
      multiple: false,
    });
    if (!selected) return null;
    return Array.isArray(selected) ? selected[0] ?? null : selected;
  },
  pickFiles: async (multiple: boolean, extensions: string[]): Promise<string[]> => {
    const selected = await open({
      multiple,
      filters: [{ name: '支持的文件', extensions }],
    });
    if (!selected) return [];
    return Array.isArray(selected) ? selected : [selected];
  },
  pickSavePath: async (defaultPath: string, extension: string): Promise<string | null> => {
    return save({ defaultPath, filters: [{ name: extension.toUpperCase(), extensions: [extension] }] });
  },
  readLocalTextFile: (path: string) => invoke<string>('read_local_text_file', { path }),
  saveTextFile: (path: string, content: string) => invoke<void>('save_text_file', { path, content }),
  saveBinaryFile: (path: string, base64Data: string) =>
    invoke<void>('save_binary_file', { path, base64Data }),
  parseOfficeDocument: (path: string) => invoke<string>('parse_office_document', { path }),

  // GitHub Releases Auto-Updater
  getAppVersion: () => invoke<string>('get_app_version'),
  checkGithubUpdate: (proxyMode?: string, customProxy?: string) =>
    invoke<UpdateCheckResult>('check_github_update', {
      proxyMode: proxyMode ?? 'auto',
      customProxy: customProxy ?? null,
    }),
  downloadAndInstallUpdate: (
    downloadUrl: string,
    assetName: string,
    proxyMode?: string,
    customProxy?: string,
  ) =>
    invoke<string>('download_and_install_update', {
      downloadUrl,
      assetName,
      proxyMode: proxyMode ?? 'auto',
      customProxy: customProxy ?? null,
    }),
  openExternalUrl: async (url: string) => {
    if (isTauriRuntime()) {
      return invoke<void>('open_external_url', { url });
    }
    if (typeof window !== 'undefined') {
      window.open(url, '_blank', 'noopener,noreferrer');
    }
  },
  onUpdateDownloadProgress: (cb: (payload: UpdateDownloadProgress) => void): Promise<UnlistenFn> =>
    listen<UpdateDownloadProgress>('update-download-progress', (ev) => cb(ev.payload)),

  // Local Web Access Server & Cross-Origin Workspace KV Sync
  isTauriRuntime,
  startWebServer: (port?: number, allowLan?: boolean) =>
    invoke<WebServerStatus>('start_web_server', {
      port: port ?? 19420,
      allowLan: allowLan ?? false,
    }),
  stopWebServer: () => invoke<WebServerStatus>('stop_web_server'),
  getWebServerStatus: () => invoke<WebServerStatus>('get_web_server_status'),
  syncWebKvGet: async (): Promise<Record<string, string>> => {
    if (isTauriRuntime()) {
      return invoke<Record<string, string>>('sync_web_kv_get');
    }
    const resp = await fetch('/api/kv', {
      headers: buildWebAuthHeaders(),
    });
    if (!resp.ok) return {};
    return (await resp.json()) as Record<string, string>;
  },
  syncWebKvSet: async (entries: Record<string, string>): Promise<void> => {
    if (isTauriRuntime()) {
      await invoke<void>('sync_web_kv_set', { entries });
      return;
    }
    await fetch('/api/kv', {
      method: 'POST',
      headers: buildWebAuthHeaders({ 'Content-Type': 'application/json' }),
      body: JSON.stringify(entries),
    });
  },

  // Module A: Git Workspace (Diff / Checkpoint / Worktree) & @Mentions
  // Review snapshots stay on the desktop. No web relay, command strings or model context.
  gitReviewIndex: (source: string, children: boolean) =>
    tauriInvoke<ReviewResult>('git_review_index', sanitizeForIpc({ source, children })),
  gitReviewPatch: (ticket: string, row: number) =>
    tauriInvoke<ReviewPatch>('git_review_patch', { ticket, row }),
  gitWorkspaceStatus: (repoDir: string) =>
    invoke<{
      isGitRepo: boolean;
      repoRoot: string;
      branch: string;
      files: Array<{
        path: string;
        status: string;
        additions: number;
        deletions: number;
        untracked: boolean;
      }>;
      clean: boolean;
    }>('git_workspace_status', { repoDir }),
  gitFileDiff: (repoDir: string, filePath?: string | null) =>
    invoke<string>('git_file_diff', { repoDir, filePath: filePath ?? null }),
  gitCreateCheckpoint: (repoDir: string, label?: string | null) =>
    invoke<{
      id: string;
      label: string;
      refName: string;
      commitHash: string;
      branch: string;
      fileCount: number;
      createdAt: string;
    }>('git_create_checkpoint', { repoDir, label: label ?? null }),
  gitListWorktrees: (repoDir: string) =>
    invoke<Array<{ path: string; branch: string; head: string; isMain: boolean }>>(
      'git_list_worktrees',
      { repoDir },
    ),
  gitCreateWorktree: (repoDir: string, branchName: string) =>
    invoke<{ path: string; branch: string; head: string; isMain: boolean }>('git_create_worktree', {
      repoDir,
      branchName,
    }),
  gitRemoveWorktree: (repoDir: string, worktreePath: string, force?: boolean) =>
    invoke<string>('git_remove_worktree', { repoDir, worktreePath, force: force ?? false }),
  gitCommitAll: (repoDir: string, message: string) =>
    invoke<string>('git_commit_all', { repoDir, message }),
  gitDiscardFile: (repoDir: string, filePath: string, untracked?: boolean) =>
    invoke<string>('git_discard_file', { repoDir, filePath, untracked: untracked ?? false }),
  listWorkspaceFilesForMention: (projectDir: string, maxFiles?: number) =>
    invoke<string[]>('list_workspace_files_for_mention', { projectDir, maxFiles: maxFiles ?? 450 }),
  readWorkspaceFileForMention: (projectDir: string, relPath: string) =>
    invoke<string>('read_workspace_file_for_mention', { projectDir, relPath }),

  // Module B: Live MCP Client (JSON-RPC 2.0)
  probeMcpServer: (params: {
    transport: string;
    command?: string | null;
    args?: string[] | null;
    url?: string | null;
    env?: Record<string, string> | null;
  }) =>
    invoke<{
      success: boolean;
      serverName: string;
      tools: Array<{ name: string; description: string; inputSchema: Record<string, unknown> }>;
      elapsedMs: number;
      message: string;
    }>('probe_mcp_server', {
      transport: params.transport,
      command: params.command ?? null,
      args: params.args ?? null,
      url: params.url ?? null,
      env: params.env ?? null,
    }),
  callMcpTool: (params: {
    transport: string;
    command?: string | null;
    args?: string[] | null;
    url?: string | null;
    env?: Record<string, string> | null;
    toolName: string;
    argumentsJson?: string | null;
  }) =>
    invoke<{
      success: boolean;
      isError: boolean;
      content: string;
      elapsedMs: number;
    }>('call_mcp_tool', {
      transport: params.transport,
      command: params.command ?? null,
      args: params.args ?? null,
      url: params.url ?? null,
      env: params.env ?? null,
      toolName: params.toolName,
      argumentsJson: params.argumentsJson ?? null,
    }),

  // Module C: SSH Remote File Browser
  listSshDir: (params: {
    host: string;
    port?: number;
    username: string;
    identityFile?: string | null;
    password?: string | null;
    remotePath?: string | null;
  }) =>
    invoke<
      Array<{
        name: string;
        isDir: boolean;
        size: string;
        permissions: string;
        modified: string;
      }>
    >('list_ssh_dir', {
      host: params.host,
      port: params.port ?? 22,
      username: params.username,
      identityFile: params.identityFile ?? null,
      password: params.password ?? null,
      remotePath: params.remotePath ?? '~',
    }),
  readSshFile: (params: {
    host: string;
    port?: number;
    username: string;
    identityFile?: string | null;
    password?: string | null;
    remotePath: string;
  }) =>
    invoke<string>('read_ssh_file', {
      host: params.host,
      port: params.port ?? 22,
      username: params.username,
      identityFile: params.identityFile ?? null,
      password: params.password ?? null,
      remotePath: params.remotePath,
    }),
  uploadFileViaSsh: (params: {
    host: string;
    port?: number;
    username: string;
    identityFile?: string | null;
    password?: string | null;
    localFile: string;
    remoteDir: string;
  }) =>
    invoke<string>('upload_file_via_ssh', {
      host: params.host,
      port: params.port ?? 22,
      username: params.username,
      identityFile: params.identityFile ?? null,
      password: params.password ?? null,
      localFile: params.localFile,
      remoteDir: params.remoteDir,
    }),
  sshPtyOpen: (params: {
    host: string;
    port?: number;
    username: string;
    identityFile?: string | null;
    password?: string | null;
    cols?: number;
    rows?: number;
  }) =>
    invoke<{ sessionId: string; cols: number; rows: number }>('ssh_pty_open', {
      host: params.host,
      port: params.port ?? 22,
      username: params.username,
      identityFile: params.identityFile ?? null,
      password: params.password ?? null,
      cols: params.cols ?? 100,
      rows: params.rows ?? 28,
    }),
  sshPtyWrite: (sessionId: string, data: string) =>
    invoke<void>('ssh_pty_write', { sessionId, data }),
  sshPtyResize: (sessionId: string, cols: number, rows: number) =>
    invoke<void>('ssh_pty_resize', { sessionId, cols, rows }),
  sshPtyClose: (sessionId: string) =>
    invoke<void>('ssh_pty_close', { sessionId }),

  // Module D: Built-in Browser & Real Automated Test Runner
  browserDetectChrome: () =>
    invoke<{
      detected: boolean;
      executablePath?: string | null;
      installHint: string;
    }>('browser_detect_chrome'),
  browserFetchPage: (params: {
    url: string;
    method?: string;
    headers?: Record<string, string>;
    body?: string;
    timeoutSeconds?: number;
  }) =>
    invoke<{
      ok: boolean;
      status: number;
      finalUrl: string;
      title: string;
      contentType: string;
      textSnippet: string;
      htmlSnippet: string;
      links: Array<{ text: string; href: string }>;
      elapsedMs: number;
      error?: string | null;
    }>('browser_fetch_page', {
      url: params.url,
      method: params.method ?? 'GET',
      headers: params.headers ?? null,
      body: params.body ?? null,
      timeoutSeconds: params.timeoutSeconds ?? 15,
    }),
  browserRunAutomation: (params: {
    url: string;
    actions: Array<{
      action: string;
      selector?: string;
      value?: string;
      method?: string;
      headers?: Record<string, string>;
      body?: string;
    }>;
    headless?: boolean;
  }) =>
    invoke<{
      ok: boolean;
      engine: string;
      url: string;
      finalUrl: string;
      title: string;
      status: number;
      elapsedMs: number;
      steps: Array<{
        action: string;
        selector?: string | null;
        value?: string | null;
        ok: boolean;
        detail: string;
        extractedText?: string | null;
      }>;
      consoleErrors: string[];
      screenshotBase64?: string | null;
      pageTextSnippet: string;
      error?: string | null;
    }>('browser_run_automation', {
      url: params.url,
      actions: params.actions,
      headless: params.headless ?? true,
    }),

  // Module E: WeChat & QQ IM Bridge
  imSendMessage: (params: {
    channel: string;
    webhookUrl: string;
    targetId?: string | null;
    text: string;
    accessToken?: string | null;
  }) =>
    invoke<{ ok: boolean; status: number; message: string; elapsedMs: number }>('im_send_message', {
      channel: params.channel,
      webhookUrl: params.webhookUrl,
      targetId: params.targetId ?? null,
      text: params.text,
      accessToken: params.accessToken ?? null,
    }),
  imTestConnection: (params: {
    channel: string;
    webhookUrl: string;
    targetId?: string | null;
    accessToken?: string | null;
  }) =>
    invoke<{ ok: boolean; status: number; message: string; elapsedMs: number }>(
      'im_test_connection',
      {
        channel: params.channel,
        webhookUrl: params.webhookUrl,
        targetId: params.targetId ?? null,
        accessToken: params.accessToken ?? null,
      },
    ),
  listRuntimeSkills: (projectDir?: string | null) =>
    invoke<
      Array<{
        slug: string;
        name: string;
        description: string;
        source: 'project' | 'user' | 'builtin';
        path?: string | null;
        hasResources: boolean;
      }>
    >('list_runtime_skills', { projectDir: projectDir ?? null }),
  loadRuntimeSkill: (params: {
    projectDir?: string | null;
    slug: string;
    resourcePath?: string | null;
  }) =>
    invoke<{
      meta: {
        slug: string;
        name: string;
        description: string;
        source: string;
        path?: string | null;
        hasResources: boolean;
      };
      content: string;
      resourcePath?: string | null;
      availableResources: string[];
    }>('load_runtime_skill', {
      projectDir: params.projectDir ?? null,
      slug: params.slug,
      resourcePath: params.resourcePath ?? null,
    }),
  readProjectMemory: (projectDir: string, topic?: string | null) =>
    invoke<{
      index: { memoryMd: string; topics: string[]; lineCount: number; truncated: boolean };
      topicContent?: string | null;
    }>('read_project_memory', { projectDir, topic: topic ?? null }),
  writeProjectMemory: (params: {
    projectDir: string;
    topic: string;
    content: string;
    summary?: string | null;
  }) =>
    invoke<string>('write_project_memory', {
      projectDir: params.projectDir,
      topic: params.topic,
      content: params.content,
      summary: params.summary ?? null,
    }),
  readProjectSettingsAndHooks: (projectDir: string) =>
    invoke<{
      settings: {
        allow: string[];
        deny: string[];
        defaultMode?: string | null;
        verifyCommand?: string | null;
        loadedFiles: string[];
        rawMergedJson: string;
      };
      hooks: {
        PreToolUse: Array<{ matcher?: string | null; command: string; blocking?: boolean | null }>;
        PostToolUse: Array<{ matcher?: string | null; command: string; blocking?: boolean | null }>;
        Stop: Array<{ matcher?: string | null; command: string; blocking?: boolean | null }>;
        rawJson: string;
      };
    }>('read_project_settings_and_hooks', { projectDir }),
  saveProjectSettingsAndHooks: (params: {
    projectDir: string;
    settingsJson: string;
    hooksJson: string;
  }) =>
    invoke<{
      settings: {
        allow: string[];
        deny: string[];
        defaultMode?: string | null;
        verifyCommand?: string | null;
        loadedFiles: string[];
        rawMergedJson: string;
      };
      hooks: {
        PreToolUse: Array<{ matcher?: string | null; command: string; blocking?: boolean | null }>;
        PostToolUse: Array<{ matcher?: string | null; command: string; blocking?: boolean | null }>;
        Stop: Array<{ matcher?: string | null; command: string; blocking?: boolean | null }>;
        rawJson: string;
      };
    }>('save_project_settings_and_hooks', {
      projectDir: params.projectDir,
      settingsJson: params.settingsJson,
      hooksJson: params.hooksJson,
    }),

  // Agent Harness v3: Persistent MCP Pool, Resources/Prompts & Background Processes
  mcpPoolStatus: () =>
    invoke<
      Array<{
        sessionKey: string;
        serverId: string;
        command: string;
        args: string[];
        pid?: number | null;
        requestCount: number;
        idleSeconds: number;
        alive: boolean;
      }>
    >('mcp_pool_status'),
  mcpPoolReset: (sessionKey?: string | null) =>
    invoke<number>('mcp_pool_reset', { sessionKey: sessionKey ?? null }),
  mcpListResources: (params: {
    transport: string;
    serverId?: string | null;
    command?: string | null;
    args?: string[] | null;
    url?: string | null;
    env?: Record<string, string> | null;
  }) =>
    invoke<
      Array<{
        uri: string;
        name: string;
        description: string;
        mimeType?: string | null;
      }>
    >('mcp_list_resources', {
      transport: params.transport,
      serverId: params.serverId ?? null,
      command: params.command ?? null,
      args: params.args ?? null,
      url: params.url ?? null,
      env: params.env ?? null,
    }),
  mcpReadResource: (params: {
    transport: string;
    serverId?: string | null;
    command?: string | null;
    args?: string[] | null;
    url?: string | null;
    env?: Record<string, string> | null;
    uri: string;
  }) =>
    invoke<{
      success: boolean;
      uri: string;
      mimeType?: string | null;
      content: string;
      elapsedMs: number;
    }>('mcp_read_resource', {
      transport: params.transport,
      serverId: params.serverId ?? null,
      command: params.command ?? null,
      args: params.args ?? null,
      url: params.url ?? null,
      env: params.env ?? null,
      uri: params.uri,
    }),
  mcpListPrompts: (params: {
    transport: string;
    serverId?: string | null;
    command?: string | null;
    args?: string[] | null;
    url?: string | null;
    env?: Record<string, string> | null;
  }) =>
    invoke<
      Array<{
        name: string;
        description: string;
        arguments: Array<{ name: string; description: string; required: boolean }>;
      }>
    >('mcp_list_prompts', {
      transport: params.transport,
      serverId: params.serverId ?? null,
      command: params.command ?? null,
      args: params.args ?? null,
      url: params.url ?? null,
      env: params.env ?? null,
    }),
  mcpGetPrompt: (params: {
    transport: string;
    serverId?: string | null;
    command?: string | null;
    args?: string[] | null;
    url?: string | null;
    env?: Record<string, string> | null;
    name: string;
    argumentsJson?: string | null;
  }) =>
    invoke<{
      success: boolean;
      name: string;
      description: string;
      content: string;
      elapsedMs: number;
    }>('mcp_get_prompt', {
      transport: params.transport,
      serverId: params.serverId ?? null,
      command: params.command ?? null,
      args: params.args ?? null,
      url: params.url ?? null,
      env: params.env ?? null,
      name: params.name,
      argumentsJson: params.argumentsJson ?? null,
    }),
  bgProcessList: () =>
    invoke<
      Array<{
        taskId: string;
        label: string;
        command: string;
        cwd: string;
        status: 'running' | 'exited' | 'killed' | string;
        exitCode?: number | null;
        pid?: number | null;
        startedAt: string;
        elapsedMs: number;
        outputBytes: number;
      }>
    >('bg_process_list'),
  bgProcessStatus: (params: {
    taskId: string;
    tailLines?: number | null;
    projectDir?: string | null;
  }) =>
    invoke<{
      summary: {
        taskId: string;
        label: string;
        command: string;
        cwd: string;
        status: string;
        exitCode?: number | null;
        pid?: number | null;
        startedAt: string;
        elapsedMs: number;
        outputBytes: number;
      };
      outputTail: string;
      offloadedPath?: string | null;
    }>('bg_process_status', {
      taskId: params.taskId,
      tailLines: params.tailLines ?? 80,
      projectDir: params.projectDir ?? null,
    }),
  bgProcessKill: (taskId: string) =>
    invoke<{
      taskId: string;
      label: string;
      command: string;
      cwd: string;
      status: string;
      exitCode?: number | null;
      pid?: number | null;
      startedAt: string;
      elapsedMs: number;
      outputBytes: number;
    }>('bg_process_kill', { taskId }),
};
