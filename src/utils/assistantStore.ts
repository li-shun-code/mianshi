import {
  createChatSession,
  loadChatSessions,
  type ChatHistoryState,
  type ChatMessageRecord,
  type StorageLike,
} from './resumeChatHistory.ts';
import type { ProjectWorkspaceAction } from './projectStore.ts';

export const GENERAL_CHAT_NAMESPACE = 'general';

export function projectChatNamespace(projectId: string): string {
  return `proj:${projectId}`;
}

export type AssistantMode = 'chat' | 'study' | 'code';

export type PermissionMode = 'plan' | 'ask' | 'accept_edits' | 'bypass';

export interface AssistantModeOption {
  id: AssistantMode;
  label: string;
  shortLabel: string;
  description: string;
  placeholder: string;
  starters: { title: string; desc: string; prompt: string }[];
}

export interface PermissionModeOption {
  id: PermissionMode;
  label: string;
  shortLabel: string;
  description: string;
  tone: 'slate' | 'steel' | 'amber' | 'rose';
}

export interface SlashSkillCandidate {
  slug: string;
  name: string;
  description: string;
  instructions: string;
}

export interface SlashCommandItem {
  command: string;
  label: string;
  description: string;
  category: 'action' | 'skill' | 'plugin';
  pluginId?: string;
  modeSwitch?: AssistantMode;
  actionType?:
    | 'analyze'
    | 'compact'
    | 'new'
    | 'open_plugin'
    | 'open_memory'
    | 'open_skills'
    | 'open_mcp'
    | 'open_agents'
    | 'open_team'
    | 'open_ssh'
    | 'deploy_project'
    | 'open_theme'
    | 'toggle_pet'
    | 'open_git'
    | 'open_browser'
    | 'open_im'
    | 'switch_project_cmd'
    | 'switch_session_cmd';
  promptTemplate?: string;
}

export const ASSISTANT_MODES: AssistantModeOption[] = [
  {
    id: 'chat',
    label: '聊天模式',
    shortLabel: '聊天',
    description: '日常技术问答、方案对比、架构讨论与可视化图解回答',
    placeholder: '问点什么… 输入 / 调用命令或技能，Enter 发送，Shift+Enter 换行',
    starters: [
      {
        title: '技术方案对比',
        desc: '生成结构化对比表与选型建议',
        prompt: '请对比 Redis Cluster 与 Redis Sentinel 在高可用、扩容和运维复杂度上的核心差异，并用表格总结选型建议。',
      },
      {
        title: '绘制架构流程图',
        desc: '用 Mermaid / Markmap 可视化讲解',
        prompt: '请用 Mermaid 时序图拆解 OAuth2 Authorization Code + PKCE 的完整认证流程与安全防护点。',
      },
      {
        title: '分析当前项目',
        desc: '自动梳理模块结构并沉淀至资料库',
        prompt: '/analyze',
      },
      {
        title: '沉淀知识笔记',
        desc: '整理零散想法为清晰文档',
        prompt: '帮我把分布式事务（Seata AT、TCC、本地消息表）的适用边界整理成一份简明工程笔记。',
      },
    ],
  },
  {
    id: 'study',
    label: '学习模式',
    shortLabel: '学习',
    description: '渐进式引导教学、可视化思维导图、分步拆解与随堂自测',
    placeholder: '输入你想攻克的知识点或项目模块… 输入 / 使用 /outline /mindmap /quiz',
    starters: [
      {
        title: '制定学习大纲',
        desc: '按由浅入深拆解阶段目标与里程碑',
        prompt: '我想系统掌握当前项目的核心架构与关键设计，请先帮我拆解一份 5 步渐进式学习大纲。',
      },
      {
        title: '可视化思维导图',
        desc: '输出可缩放 Markmap 知识全景',
        prompt: '请用 markmap 思维导图梳理 Spring Boot 自动装配与 Bean 生命周期的核心脉络。',
      },
      {
        title: '分步交互拆解',
        desc: '把复杂链路拆成可点击步骤卡',
        prompt: '请用 study_steps 分步拆解 MySQL InnoDB 一次 UPDATE 语句经历 Buffer Pool、redo log、undo log 与 binlog 的完整过程。',
      },
      {
        title: '随堂交互自测',
        desc: '检验理解并定位知识盲区',
        prompt: '请围绕 JVM 垃圾回收（G1 / ZGC）给我出一道高质量的 study_quiz 随堂自测题。',
      },
    ],
  },
  {
    id: 'code',
    label: '编码模式',
    shortLabel: '编码',
    description: '面向源码阅读、代码审查、重构方案与最小实现设计',
    placeholder: '描述你想排查的 Bug、重构目标或源码问题… 输入 / 使用 /analyze /code',
    starters: [
      {
        title: '源码架构扫描',
        desc: '深度扫描本地项目目录并生成架构文档',
        prompt: '/analyze',
      },
      {
        title: '代码审查与重构',
        desc: '定位潜在并发、边界与可维护性问题',
        prompt: '请帮我审查一段核心业务代码的异常处理、幂等性保障与性能优化空间，并给出最小改动方案。',
      },
      {
        title: '接口与数据建模',
        desc: '输出清晰的 TypeScript / SQL / UML 设计',
        prompt: '请为一个多租户权限审批模块设计核心表结构（ER 图）与状态机流转方案。',
      },
      {
        title: '疑难 Bug 根因定位',
        desc: '按根因排查清单逐步缩小范围',
        prompt: '生产环境出现偶发接口超时与连接池耗尽，请给出系统性的排查步骤与指标验证命令。',
      },
    ],
  },
];

export const PERMISSION_MODES: PermissionModeOption[] = [
  {
    id: 'plan',
    label: '只读规划 (Plan)',
    shortLabel: '只读规划',
    description: '只做只读分析、回答与方案规划，不执行任何写入或修改动作',
    tone: 'slate',
  },
  {
    id: 'ask',
    label: '逐项审批 (Ask)',
    shortLabel: '逐项审批',
    description: '默认模式：所有文档写入、修改、删除操作先展示预览卡片，确认后生效',
    tone: 'steel',
  },
  {
    id: 'accept_edits',
    label: '自动同意编辑 (Accept Edits)',
    shortLabel: '自动编辑',
    description: '自动应用新增与编辑文档动作；删除操作与敏感文件仍强制弹窗确认',
    tone: 'amber',
  },
  {
    id: 'bypass',
    label: '全自动放行 (Bypass)',
    shortLabel: '全自动',
    description: '高信任模式：自动执行常规工作区写操作；敏感文件与删除操作仍受保护',
    tone: 'rose',
  },
];

const MODE_STORAGE_KEY = 'mianshi.assistant.mode.v1';
const PERMISSION_STORAGE_KEY = 'mianshi.assistant.permission.v1';

function resolveStorage(storage?: StorageLike): StorageLike | null {
  if (storage) return storage;
  if (typeof globalThis !== 'undefined' && 'localStorage' in globalThis && globalThis.localStorage) {
    return globalThis.localStorage;
  }
  return null;
}

export function loadAssistantMode(storage?: StorageLike): AssistantMode {
  const store = resolveStorage(storage);
  const raw = store?.getItem(MODE_STORAGE_KEY);
  if (raw === 'chat' || raw === 'study' || raw === 'code') return raw;
  return 'chat';
}

export function saveAssistantMode(mode: AssistantMode, storage?: StorageLike): void {
  const store = resolveStorage(storage);
  store?.setItem(MODE_STORAGE_KEY, mode);
}

export function loadPermissionMode(storage?: StorageLike): PermissionMode {
  const store = resolveStorage(storage);
  const raw = store?.getItem(PERMISSION_STORAGE_KEY);
  if (raw === 'plan' || raw === 'ask' || raw === 'accept_edits' || raw === 'bypass') {
    return raw;
  }
  return 'ask';
}

export function savePermissionMode(mode: PermissionMode, storage?: StorageLike): void {
  const store = resolveStorage(storage);
  store?.setItem(PERMISSION_STORAGE_KEY, mode);
}

export function shouldAutoApplyActions(
  permission: PermissionMode,
  actions: ProjectWorkspaceAction[],
): boolean {
  if (!Array.isArray(actions) || actions.length === 0) return false;
  if (permission === 'plan' || permission === 'ask') return false;
  // Non-bypassable red line: delete_doc ALWAYS requires explicit user confirmation modal
  if (actions.some((a) => a.type === 'delete_doc')) return false;
  return permission === 'accept_edits' || permission === 'bypass';
}

export function getModePromptPrefix(mode: AssistantMode, permission: PermissionMode): string {
  const modeHint =
    mode === 'study'
      ? '【当前模式：学习模式】请用循序渐进、通俗清晰的方式教学，在合适时主动使用 markmap、mermaid、echarts、study_steps 或 study_quiz 可视化块，并在项目学习中按需更新学习大纲。'
      : mode === 'code'
        ? '【当前模式：编码模式】请聚焦工程实现、源码路径、边界条件、性能与可维护性，给出结构化代码方案或精确改造步骤。'
        : '【当前模式：聊天模式】请直接、清晰、有条理地回答问题，复杂结构可辅以表格或可视化图表。';

  const permHint =
    permission === 'plan'
      ? '【权限模式：只读规划 (plan)】严禁输出 <workspace_doc>、<workspace_delete> 等写入/删除操作标签，仅输出分析与计划。'
      : permission === 'ask'
        ? '【权限模式：逐项审批 (ask)】如需修改或新增项目文档，请先在回复中说明变更内容，由用户确认后生效。'
        : '【权限模式：允许编辑】可按需沉淀清晰的项目文档，但涉及删除操作必须明确提示并等待用户确认。';

  return `${modeHint}\n${permHint}`;
}

const BUILTIN_SLASH_COMMANDS: SlashCommandItem[] = [
  {
    command: '/analyze',
    label: '分析项目源码',
    description: '扫描当前项目目录生成架构文档，并自动沉淀到资料库',
    category: 'action',
    actionType: 'analyze',
  },
  {
    command: '/compact',
    label: '压缩对话上下文',
    description: '总结早期对话历史以节省 Token 并保持长程记忆清晰',
    category: 'action',
    actionType: 'compact',
  },
  {
    command: '/new',
    label: '新建对话',
    description: '在当前项目或自由对话区开启一条全新会话',
    category: 'action',
    actionType: 'new',
  },
  {
    command: '/code',
    label: '切换编码模式',
    description: '切至编码模式，聚焦源码分析、架构设计与代码审查',
    category: 'skill',
    modeSwitch: 'code',
  },
  {
    command: '/learn',
    label: '切换学习模式',
    description: '切至学习模式，开启渐进式引导教学与可视化知识卡片',
    category: 'skill',
    modeSwitch: 'study',
  },
  {
    command: '/outline',
    label: '生成学习大纲',
    description: '针对当前主题或项目生成结构化渐进学习路线',
    category: 'skill',
    promptTemplate: '请针对当前主题或项目，为我生成一份循序渐进的学习大纲（包含阶段目标与关键知识点）。',
  },
  {
    command: '/mindmap',
    label: '生成思维导图',
    description: '将当前核心内容整理为可交互缩放的 Markmap 脑图',
    category: 'skill',
    promptTemplate: '请用 ```markmap 代码块将当前讨论的核心知识整理成一份结构清晰的交互式思维导图。',
  },
  {
    command: '/quiz',
    label: '随堂交互自测',
    description: '基于当前知识点生成一道可作答、带解析的自测卡',
    category: 'skill',
    promptTemplate: '请基于当前讨论的核心知识点，用 ```study_quiz 代码块为我出一道高质量随堂自测题。',
  },
  {
    command: '/memory',
    label: '记忆与规范中心',
    description: '管理 Hermes 跨会话记忆（USER.md / MEMORY.md）与冻结快照',
    category: 'action',
    actionType: 'open_memory',
  },
  {
    command: '/skills',
    label: 'Skills 技能管理',
    description: '自动扫描本机 Claude / Codex / Agents Skills 或自定义技能',
    category: 'action',
    actionType: 'open_skills',
  },
  {
    command: '/mcp',
    label: 'MCP 服务管理',
    description: '自动扫描并管理本机 stdio / HTTP / SSE MCP 服务',
    category: 'action',
    actionType: 'open_mcp',
  },
  {
    command: '/agents',
    label: 'Agent 角色管理',
    description: '管理专家 Agent 角色与本地 Claude / Codex / Pi CLI 引擎',
    category: 'action',
    actionType: 'open_agents',
  },
  {
    command: '/team',
    label: '多引擎协同编排',
    description: '调度 Claude / Codex / Pi / API 按角色分工协作（规划→编码→审查）',
    category: 'action',
    actionType: 'open_team',
  },
  {
    command: '/ssh',
    label: 'SSH 主机管理',
    description: '管理远程 SSH 主机、自动扫描 ~/.ssh/config 与测试连通性',
    category: 'action',
    actionType: 'open_ssh',
  },
  {
    command: '/deploy',
    label: '一键部署项目',
    description: '将当前项目代码通过 SSH / rsync 一键部署至已配置的远程主机',
    category: 'action',
    actionType: 'deploy_project',
  },
  {
    command: '/theme',
    label: '主题与外观',
    description: '一键切换护眼预设主题或打开自定义配色编辑器',
    category: 'action',
    actionType: 'open_theme',
  },
  {
    command: '/pet',
    label: '桌面宠物开关',
    description: '唤出或收起桌面陪伴宠物（任务进度播报、完成桌面通知与日常卖萌）',
    category: 'action',
    actionType: 'toggle_pet',
  },
  {
    command: '/diff',
    label: 'Git 变更审核与回滚',
    description: '打开 Git 工作区抽屉：查看 Diff、创建/恢复 Checkpoint 快照与管理 Worktree',
    category: 'action',
    actionType: 'open_git',
  },
  {
    command: '/git',
    label: 'Git 工作区与 Worktree',
    description: '管理当前项目的 Git 分支变更、快照与隔离工作树',
    category: 'action',
    actionType: 'open_git',
  },
  {
    command: '/browser',
    label: '内置浏览器与真测引擎',
    description: '打开内置浏览器访问本地/线上页面并执行自动化测试断言（支持 /browser <URL>）',
    category: 'action',
    actionType: 'open_browser',
  },
  {
    command: '/im',
    label: '微信 / QQ 机器人接入',
    description: '配置微信/QQ Webhook、项目维度对话路由与跨端命令切换模拟器',
    category: 'action',
    actionType: 'open_im',
  },
  {
    command: '/project',
    label: '切换或列出项目',
    description: '输入 /project 查看全部项目，或 /project <序号或名称> 立即切换项目',
    category: 'action',
    actionType: 'switch_project_cmd',
  },
  {
    command: '/session',
    label: '切换或列出当前项目会话',
    description: '输入 /session 查看当前项目全部会话，或 /session <序号或标题> 立即切换会话',
    category: 'action',
    actionType: 'switch_session_cmd',
  },
];

const PLUGIN_SLASH_COMMANDS: SlashCommandItem[] = [
  {
    command: '/resume',
    label: '打开简历中心',
    description: '前往「简历中心」插件优化简历、导入导出与 AI 润色',
    category: 'plugin',
    pluginId: 'resume-studio',
    actionType: 'open_plugin',
  },
  {
    command: '/interview',
    label: '进入模拟面试',
    description: '前往「模拟面试 & 求职」插件进行实战演练与复盘',
    category: 'plugin',
    pluginId: 'mock-interview',
    actionType: 'open_plugin',
  },
  {
    command: '/review',
    label: '打开知识巩固',
    description: '前往「知识巩固」插件按遗忘曲线温习核心要点',
    category: 'plugin',
    pluginId: 'knowledge-review',
    actionType: 'open_plugin',
  },
];

export function listSlashCommands(
  enabledPluginIds: string[],
  customSkills: SlashSkillCandidate[] = [],
): SlashCommandItem[] {
  const enabledSet = new Set(enabledPluginIds);
  const pluginCmds = PLUGIN_SLASH_COMMANDS.filter(
    (item) => item.pluginId && enabledSet.has(item.pluginId),
  );
  const existingCmds = new Set(
    [...BUILTIN_SLASH_COMMANDS, ...pluginCmds].map((c) => c.command.toLowerCase()),
  );
  const skillCmds: SlashCommandItem[] = [];
  for (const sk of customSkills) {
    const cleanSlug = (sk.slug || '').trim().replace(/^\/+/, '');
    if (!cleanSlug) continue;
    const cmd = `/${cleanSlug}`;
    if (existingCmds.has(cmd.toLowerCase())) continue;
    existingCmds.add(cmd.toLowerCase());
    skillCmds.push({
      command: cmd,
      label: sk.name || cleanSlug,
      description: sk.description || '自定义技能',
      category: 'skill',
      promptTemplate: `【调用技能：${sk.name || cleanSlug} (${cmd})】\n请严格遵循以下技能规范执行任务：\n${sk.instructions}`,
    });
  }
  return [...BUILTIN_SLASH_COMMANDS, ...skillCmds, ...pluginCmds];
}

export function filterSlashCommands(
  inputText: string,
  enabledPluginIds: string[],
  customSkills: SlashSkillCandidate[] = [],
): SlashCommandItem[] {
  const all = listSlashCommands(enabledPluginIds, customSkills);
  const trimmed = (inputText || '').trim();
  if (!trimmed.startsWith('/')) return [];
  const token = trimmed.split(/\s+/)[0].toLowerCase();
  if (token === '/') return all;
  return all.filter(
    (item) =>
      item.command.toLowerCase().includes(token) ||
      item.label.toLowerCase().includes(token.slice(1)) ||
      item.description.toLowerCase().includes(token.slice(1)),
  );
}

export const DEFAULT_ASSISTANT_GREETING: ChatMessageRecord = {
  role: 'assistant',
  content: '',
};

export function loadGeneralSessions(storage?: StorageLike): ChatHistoryState {
  return loadChatSessions(GENERAL_CHAT_NAMESPACE, DEFAULT_ASSISTANT_GREETING, storage);
}

export function createGeneralSession(storage?: StorageLike): ChatHistoryState {
  return createChatSession(GENERAL_CHAT_NAMESPACE, DEFAULT_ASSISTANT_GREETING, storage);
}

export function loadProjectSessions(projectId: string, storage?: StorageLike): ChatHistoryState {
  return loadChatSessions(projectChatNamespace(projectId), DEFAULT_ASSISTANT_GREETING, storage);
}

export function createProjectSession(projectId: string, storage?: StorageLike): ChatHistoryState {
  return createChatSession(projectChatNamespace(projectId), DEFAULT_ASSISTANT_GREETING, storage);
}
