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

export type AssistantMode = 'chat' | 'work' | 'study';

export function normalizeAssistantMode(raw?: string | null): AssistantMode {
  if (raw === 'work' || raw === 'code') return 'work';
  if (raw === 'study') return 'study';
  return 'chat';
}

export function getDefaultAssistantMode(hasProject: boolean): AssistantMode {
  return hasProject ? 'work' : 'chat';
}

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
    | 'show_canvas'
    | 'show_context'
    | 'show_rules'
    | 'show_harness'
    | 'open_office'
    | 'open_ssh'
    | 'deploy_project'
    | 'open_theme'
    | 'toggle_pet'
    | 'open_git'
    | 'open_browser'
    | 'open_im'
    | 'switch_project_cmd'
    | 'switch_session_cmd'
    | 'sdd_workflow'
    | 'bugfix_workflow';
  promptTemplate?: string;
}

export const ASSISTANT_MODES: AssistantModeOption[] = [
  {
    id: 'chat',
    label: '聊天模式',
    shortLabel: '聊天',
    description: '轻量日常技术问答、方案对比与灵感讨论（纯对话，不改代码）',
    placeholder: '问点什么… 输入 / 调用命令或技能，Enter 发送，Shift+Enter 换行',
    starters: [
      {
        title: '技术方案对比',
        desc: '生成结构化对比表与选型建议',
        prompt: '请对比 Redis Cluster 与 Redis Sentinel 在高可用、扩容和运维复杂度上的核心差异，并用表格总结选型建议。',
      },
      {
        title: '拆解认证流程',
        desc: '清晰讲透 OAuth2 / JWT 关键安全边界',
        prompt: '请用简洁清晰的步骤拆解 OAuth2 Authorization Code + PKCE 的完整认证流程与安全防护点。',
      },
      {
        title: '架构权衡讨论',
        desc: '快速评估并发、一致性与运维成本',
        prompt: '在中小规模业务中，消息队列削峰与本地事务表各自适合什么场景？核心权衡点有哪些？',
      },
      {
        title: '沉淀知识笔记',
        desc: '整理零散想法为清晰文档',
        prompt: '帮我把分布式事务（Seata AT、TCC、本地消息表）的适用边界整理成一份简明工程笔记。',
      },
    ],
  },
  {
    id: 'work',
    label: '工作模式',
    shortLabel: '工作',
    description: 'Codex 工程代理：读写本地源码、运行测试、查看 Diff 与实时审批',
    placeholder: '输入开发任务、Bug 排查或代码修改需求（@ 引用文件，/ 快捷命令）…',
    starters: [
      {
        title: '深度剖析当前项目',
        desc: '扫描本地目录梳理模块边界与技术债',
        prompt: '/analyze',
      },
      {
        title: '定位并修复代码 Bug',
        desc: '结合源码定位根因并实施最小修复',
        prompt: '请帮我排查当前项目的核心异常，先定位根因再给出可验证的最小修复方案。',
      },
      {
        title: '绘制系统架构流程图',
        desc: '用 Mermaid 输出可缩放交互式调用链路图',
        prompt: '请帮我用 Mermaid 绘制当前系统的核心模块交互与数据流转架构图。',
      },
      {
        title: '代码评审与重构建议',
        desc: '检查可维护性、性能瓶颈与边界条件',
        prompt: '请对当前项目做一次结构化代码评审，按优先级列出可落地的重构建议。',
      },
    ],
  },
  {
    id: 'study',
    label: '学习模式',
    shortLabel: '学习',
    description: '源码只读伴学：渐进拆解原理、交互式思维导图、分步卡与随堂自测',
    placeholder: '输入你想攻克的源码模块或技术原理… 输入 /outline /mindmap /quiz',
    starters: [
      {
        title: '制定项目学习大纲',
        desc: '按由浅入深拆解阶段目标与里程碑',
        prompt: '我想系统掌握当前项目的核心架构与关键设计，请先帮我拆解一份 5 步渐进式学习大纲。',
      },
      {
        title: '生成知识思维导图',
        desc: '输出可缩放 Markmap 知识全景图',
        prompt: '请用 markmap 思维导图梳理当前模块或 Spring Boot 自动装配的核心脉络。',
      },
      {
        title: '分步原理拆解',
        desc: '把复杂链路拆成可点击步骤卡',
        prompt: '请用 study_steps 分步拆解 MySQL InnoDB 一次 UPDATE 语句经历 Buffer Pool、redo log、undo log 与 binlog 的完整过程。',
      },
      {
        title: '随堂交互自测',
        desc: '当场检验理解并定位知识盲区',
        prompt: '请围绕当前学习主题或 JVM 垃圾回收机制给我出一道高质量的 study_quiz 随堂自测题。',
      },
    ],
  },
];

export const PERMISSION_MODES: PermissionModeOption[] = [
  {
    id: 'plan',
    label: '只读规划 (Plan)',
    shortLabel: '只读规划',
    description: '只做只读分析、回答与方案规划，不执行任何写入或命令动作',
    tone: 'slate',
  },
  {
    id: 'ask',
    label: '逐项审批 (Ask)',
    shortLabel: '逐项审批',
    description: '默认模式：源码写入、终端命令、外部调用需确认（支持单次或本会话允许）',
    tone: 'steel',
  },
  {
    id: 'accept_edits',
    label: '智能放行 (Smart)',
    shortLabel: '智能放行',
    description: '自动同意编辑源码及安全只读/测试命令，仅中高风险命令需审批',
    tone: 'amber',
  },
  {
    id: 'bypass',
    label: '完全自主 (Full Auto)',
    shortLabel: '完全自主',
    description: 'Hermes 全自动模式：自动执行编辑与命令无需审批（灾难性红线与项目 deny 规则仍生效）',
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
  return normalizeAssistantMode(raw);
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

// Used for the context budget estimate only, not sent as model instructions.
export function getReplyBudgetHint(mode: AssistantMode): string {
  return mode === 'work' ? '工程上下文、工具说明、批准的计划和验证' :
    mode === 'study' ? '学习进度、只读工程上下文和分步练习' : '普通对话和只读上下文';
}

const BUILTIN_SLASH_COMMANDS: SlashCommandItem[] = [
  {
    command: '/sdd',
    label: 'SDD+TDD 工程工作流',
    description: '按 Spec -> Plan -> TDD Red -> TDD Green -> Verify 门禁推进需求开发',
    category: 'action',
    actionType: 'sdd_workflow',
  },
  {
    command: '/bugfix',
    label: 'SDD 根因修 Bug',
    description: '按 复现 -> 根因定位 -> 回归红测 -> 最小修复 -> 复盘 流程修复缺陷',
    category: 'action',
    actionType: 'bugfix_workflow',
  },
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
    command: '/work',
    label: '切换工作模式',
    description: '切至工作模式（仅限首轮消息前），开启完整源码读写与工程代理',
    category: 'skill',
    modeSwitch: 'work',
  },
  {
    command: '/learn',
    label: '切换学习模式',
    description: '切至学习模式（仅限首轮消息前），开启源码只读伴学与交互自测',
    category: 'skill',
    modeSwitch: 'study',
  },
  {
    command: '/chat',
    label: '切换聊天模式',
    description: '切至聊天模式（仅限首轮消息前），开启清爽纯对话问答',
    category: 'skill',
    modeSwitch: 'chat',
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
    command: '/canvas',
    label: '项目画布',
    description: '打开当前项目的文档和学习大纲',
    category: 'action',
    actionType: 'show_canvas',
  },
  {
    command: '/context',
    label: '会话上下文',
    description: '按需查看当前会话的用量和组成',
    category: 'action',
    actionType: 'show_context',
  },
  {
    command: '/rules',
    label: '项目规范',
    description: '管理对话使用的规范 · 项目规则文件',
    category: 'action',
    actionType: 'show_rules',
  },
  {
    command: '/harness',
    label: '项目记忆与技能',
    description: '打开当前项目的 Hermes 设置和记忆',
    category: 'plugin',
    actionType: 'show_harness',
  },
  {
    command: '/office',
    label: '办公文档工坊',
    description: '打开独立的文档、表格与幻灯片工具',
    category: 'plugin',
    actionType: 'open_office',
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
