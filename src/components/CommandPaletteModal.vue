<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import {
  ChatDotRound,
  Connection,
  Cpu,
  Expand,
  Folder,
  FolderOpened,
  Grid,
  MagicStick,
  Plus,
  Search,
  Setting,
  Star,
} from '@element-plus/icons-vue';
import type { ProjectRecord } from '../utils/projectStore';
import type { ChatSessionRecord } from '../utils/resumeChatHistory';

export interface PaletteActionItem {
  id: string;
  group: '快捷操作' | '项目' | '对话' | '工具箱';
  title: string;
  subtitle?: string;
  keywords?: string;
  icon: 'plus' | 'folder' | 'chat' | 'library' | 'cpu' | 'ssh' | 'browser' | 'im' | 'theme' | 'pet' | 'plugin' | 'setting';
  run: () => void;
}

const props = defineProps<{
  modelValue: boolean;
  projects: ProjectRecord[];
  generalSessions: ChatSessionRecord[];
  activeProjectId: string | null;
  projectSessions: Record<string, ChatSessionRecord[]>;
  petVisible: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', v: boolean): void;
  (e: 'new-chat'): void;
  (e: 'new-project'): void;
  (e: 'select-project', projectId: string): void;
  (e: 'select-general-session', sessionId: string): void;
  (e: 'select-project-session', projectId: string, sessionId: string): void;
  (e: 'open-knowledge'): void;
  (e: 'open-memory'): void;
  (e: 'open-ssh'): void;
  (e: 'open-browser'): void;
  (e: 'open-im'): void;
  (e: 'open-theme'): void;
  (e: 'toggle-pet'): void;
  (e: 'open-plugins'): void;
  (e: 'open-settings'): void;
}>();

const visible = computed({
  get: () => props.modelValue,
  set: (v: boolean) => emit('update:modelValue', v),
});

const query = ref('');
const selectedIndex = ref(0);
const inputRef = ref<HTMLInputElement | null>(null);

function closeAndRun(fn: () => void) {
  visible.value = false;
  fn();
}

const allItems = computed<PaletteActionItem[]>(() => {
  const items: PaletteActionItem[] = [
    {
      id: 'act:new-chat',
      group: '快捷操作',
      title: '新建对话',
      subtitle: props.activeProjectId ? '在当前项目开启对话' : '开启一段新的自由对话',
      keywords: 'new chat 新建 聊天',
      icon: 'plus',
      run: () => emit('new-chat'),
    },
    {
      id: 'act:new-project',
      group: '快捷操作',
      title: '新建项目',
      subtitle: '创建项目文件夹并绑定本地代码目录',
      keywords: 'new project 新建 项目 文件夹',
      icon: 'folder',
      run: () => emit('new-project'),
    },
    {
      id: 'act:knowledge',
      group: '快捷操作',
      title: '打开资料库',
      subtitle: '查看本地沉淀文档与全文检索',
      keywords: 'knowledge library docs 资料库 知识库',
      icon: 'library',
      run: () => emit('open-knowledge'),
    },
  ];

  for (const p of props.projects) {
    items.push({
      id: `proj:${p.id}`,
      group: '项目',
      title: p.name,
      subtitle: p.projectDir || '未绑定本地源码目录',
      keywords: `${p.name} ${p.projectDir || ''} project 项目`,
      icon: 'folder',
      run: () => emit('select-project', p.id),
    });
  }

  // The default view shows recent conversations; a query can search the full local index.
  for (const s of (query.value.trim() ? props.generalSessions : props.generalSessions.slice(0, 8))) {
    items.push({
      id: `sess:${s.id}`,
      group: '对话',
      title: s.title || '新对话',
      subtitle: '自由对话',
      keywords: `${s.title} chat session 对话`,
      icon: 'chat',
      run: () => emit('select-general-session', s.id),
    });
  }

  if (query.value.trim()) for (const project of props.projects) {
    for (const session of props.projectSessions[project.id] || []) {
      items.push({
        id: `sess:${project.id}:${session.id}`,
        group: '对话',
        title: session.title,
        subtitle: project.name,
        keywords: `${session.title} ${project.name} chat session 对话`,
        icon: 'chat',
        run: () => emit('select-project-session', project.id, session.id),
      });
    }
  }

  items.push(
    {
      id: 'tool:memory',
      group: '工具箱',
      title: '记忆 · 技能 · MCP · Agent',
      subtitle: '管理长期记忆、自定义 Skill 与 MCP 服务',
      keywords: 'memory skill mcp agent 记忆 技能',
      icon: 'cpu',
      run: () => emit('open-memory'),
    },
    {
      id: 'tool:browser',
      group: '工具箱',
      title: '内置浏览器实测',
      subtitle: '实时访问页面、抓取结构或运行自动化断言',
      keywords: 'browser web test 浏览器 实测',
      icon: 'browser',
      run: () => emit('open-browser'),
    },
    {
      id: 'tool:ssh',
      group: '工具箱',
      title: 'SSH 主机部署与远程文件',
      subtitle: '管理远程主机、执行命令与浏览远程文件',
      keywords: 'ssh deploy server remote 主机 部署',
      icon: 'ssh',
      run: () => emit('open-ssh'),
    },
    {
      id: 'tool:im',
      group: '工具箱',
      title: '微信 / QQ 机器人接入',
      subtitle: '配置 Webhook 桥接与项目维度远程指令',
      keywords: 'wechat qq im bot 微信 机器人',
      icon: 'im',
      run: () => emit('open-im'),
    },
    {
      id: 'tool:theme',
      group: '工具箱',
      title: '主题与外观',
      subtitle: '切换护眼配色与界面排版风格',
      keywords: 'theme appearance 主题 外观',
      icon: 'theme',
      run: () => emit('open-theme'),
    },
    {
      id: 'tool:pet',
      group: '工具箱',
      title: props.petVisible ? '隐藏桌面宠物' : '唤出桌面宠物',
      subtitle: '任务状态提醒与桌面伴侣开关',
      keywords: 'pet 桌面宠物',
      icon: 'pet',
      run: () => emit('toggle-pet'),
    },
    {
      id: 'tool:plugins',
      group: '工具箱',
      title: '插件中心',
      subtitle: '按需启用或停用扩展功能模块',
      keywords: 'plugin extension 插件',
      icon: 'plugin',
      run: () => emit('open-plugins'),
    },
    {
      id: 'tool:settings',
      group: '工具箱',
      title: '模型与系统设置',
      subtitle: '配置 AI 模型、API Key、Web 局域网访问与更新',
      keywords: 'settings model api key 设置 模型',
      icon: 'setting',
      run: () => emit('open-settings'),
    },
  );

  return items;
});

const filteredItems = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return allItems.value.filter(item => item.group !== '工具箱' && item.id !== 'act:knowledge');
  return allItems.value.filter((item) => {
    const hay = `${item.title} ${item.subtitle || ''} ${item.keywords || ''} ${item.group}`.toLowerCase();
    return hay.includes(q);
  });
});

watch(filteredItems, () => {
  selectedIndex.value = 0;
});

watch(visible, async (v) => {
  if (v) {
    query.value = '';
    selectedIndex.value = 0;
    await nextTick();
    inputRef.value?.focus();
  }
});

function handleKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.preventDefault();
    visible.value = false;
    return;
  }
  if (!filteredItems.value.length) return;
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    selectedIndex.value = (selectedIndex.value + 1) % filteredItems.value.length;
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    selectedIndex.value = (selectedIndex.value - 1 + filteredItems.value.length) % filteredItems.value.length;
  } else if (e.key === 'Enter') {
    e.preventDefault();
    const target = filteredItems.value[selectedIndex.value];
    if (target) closeAndRun(target.run);
  }
}
</script>

<template>
  <el-dialog
    v-model="visible"
    :show-close="false"
    width="560px"
    top="12vh"
    class="command-palette-dialog"
    @opened="inputRef?.focus()"
    destroy-on-close
  >
    <div class="rounded-2xl overflow-hidden bg-white">
      <div class="flex items-center gap-2.5 px-4 py-3 border-b border-slate-200/80">
        <el-icon :size="16" class="text-slate-400 shrink-0"><Search /></el-icon>
        <input
          ref="inputRef"
          v-model="query"
          type="text"
          placeholder="搜索项目、对话或命令…"
          class="flex-1 bg-transparent border-0 text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none"
          @keydown="handleKeydown"
        />
        <span class="text-[10px] font-mono px-1.5 py-0.5 rounded bg-slate-100 text-slate-500 shrink-0">
          ESC
        </span>
      </div>

      <div class="max-h-[380px] overflow-y-auto py-2">
        <div v-if="filteredItems.length === 0" class="py-10 text-center text-xs text-slate-400">
          没有找到匹配的项目、对话或命令
        </div>

        <button
          v-for="(item, idx) in filteredItems"
          :key="item.id"
          type="button"
          class="w-full px-4 py-2.5 flex items-center justify-between gap-3 text-left transition cursor-pointer"
          :class="idx === selectedIndex ? 'bg-[#336699]/8 text-[#1F2937]' : 'text-slate-700 hover:bg-slate-50'"
          @mouseenter="selectedIndex = idx"
          @click="closeAndRun(item.run)"
        >
          <div class="flex items-center gap-3 min-w-0">
            <div
              class="w-7 h-7 rounded-lg flex items-center justify-center shrink-0"
              :class="idx === selectedIndex ? 'bg-[#336699] text-white' : 'bg-slate-100 text-[#336699]'"
            >
              <el-icon :size="14">
                <Plus v-if="item.icon === 'plus'" />
                <Folder v-else-if="item.icon === 'folder'" />
                <ChatDotRound v-else-if="item.icon === 'chat' || item.icon === 'im'" />
                <FolderOpened v-else-if="item.icon === 'library'" />
                <Cpu v-else-if="item.icon === 'cpu'" />
                <Connection v-else-if="item.icon === 'ssh'" />
                <Expand v-else-if="item.icon === 'browser'" />
                <MagicStick v-else-if="item.icon === 'theme'" />
                <Star v-else-if="item.icon === 'pet'" />
                <Grid v-else-if="item.icon === 'plugin'" />
                <Setting v-else />
              </el-icon>
            </div>
            <div class="min-w-0">
              <div class="text-[13px] font-medium truncate">{{ item.title }}</div>
              <div v-if="item.subtitle" class="text-[11px] text-slate-400 truncate">
                {{ item.subtitle }}
              </div>
            </div>
          </div>

          <span class="text-[10px] px-1.5 py-0.5 rounded bg-slate-100 text-slate-500 shrink-0">
            {{ item.group }}
          </span>
        </button>
      </div>

      <div class="px-4 py-2 border-t border-slate-100 bg-slate-50/70 flex items-center justify-between text-[11px] text-slate-400">
        <span>↑↓ 移动 · Enter 打开 · Esc 关闭</span>
        <span class="font-mono">⌘K / Ctrl+K</span>
      </div>
    </div>
  </el-dialog>
</template>
