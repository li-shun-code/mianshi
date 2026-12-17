<script setup lang="ts">
import { ref, watch } from 'vue';
import type {
  BgProcessDetailEntry,
  BgProcessSummaryEntry,
  McpPoolSessionEntry,
  ProjectMemoryState,
  ProjectSettingsHooksState,
  RuntimeSkillEntry,
} from '../../composables/useWorkspaceAgentFeatures';

const props = defineProps<{
  drawerVisible: boolean;
  projectDir: string;
  runtimeSkills: RuntimeSkillEntry[];
  loadedSkillPreview: { slug: string; name: string; content: string; source: string } | null;
  projectMemory: ProjectMemoryState;
  settingsAndHooks: ProjectSettingsHooksState;
  mcpPoolSessions?: McpPoolSessionEntry[];
  bgProcesses?: BgProcessSummaryEntry[];
  bgProcessDetail?: BgProcessDetailEntry | null;
  loading?: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:drawerVisible', val: boolean): void;
  (e: 'refresh-all'): void;
  (e: 'inspect-skill', slug: string): void;
  (e: 'select-memory-topic', topic: string): void;
  (e: 'save-memory', payload: { topic: string; content: string; summary: string }): void;
  (e: 'save-settings-hooks', payload: { settingsJson: string; hooksJson: string }): void;
  (e: 'refresh-mcp-pool'): void;
  (e: 'reset-mcp-pool', sessionKey?: string): void;
  (e: 'refresh-bg-processes'): void;
  (e: 'inspect-bg-process', taskId: string): void;
  (e: 'kill-bg-process', taskId: string): void;
}>();

const activeTab = ref<'skills' | 'memory' | 'policy' | 'mcp' | 'bg'>('skills');
const memTopicDraft = ref('');
const memSummaryDraft = ref('');
const memContentDraft = ref('');
const settingsDraft = ref('{}');
const hooksDraft = ref('{}');

watch(
  () => props.settingsAndHooks,
  (val) => {
    settingsDraft.value = val?.settingsJson || '{}';
    hooksDraft.value = val?.hooksJson || '{}';
  },
  { immediate: true, deep: true },
);

watch(
  () => props.projectMemory.activeTopicContent,
  (val) => {
    if (props.projectMemory.activeTopic) {
      memTopicDraft.value = props.projectMemory.activeTopic;
      memContentDraft.value = val || '';
    }
  },
);

function handleSaveMemory() {
  const topic = memTopicDraft.value.trim();
  if (!topic) return;
  emit('save-memory', {
    topic,
    content: memContentDraft.value,
    summary: memSummaryDraft.value.trim(),
  });
}

function handleSavePolicy() {
  emit('save-settings-hooks', {
    settingsJson: settingsDraft.value,
    hooksJson: hooksDraft.value,
  });
}
</script>

<template>
  <div class="workspace-right-canvas contents">
    <slot />

    <el-drawer
      :model-value="drawerVisible"
      title="Agent Harness 运行时中心"
      size="520px"
      destroy-on-close
      @update:model-value="$emit('update:drawerVisible', $event)"
    >
      <div class="flex h-full flex-col gap-3 text-slate-800">
        <div class="flex items-center justify-between rounded-lg border border-slate-200 bg-[#F7F8FA] px-3 py-2 text-xs">
          <span class="truncate text-slate-600">工作区：{{ projectDir || '未绑定本地源码目录' }}</span>
          <el-button size="small" @click="$emit('refresh-all')">刷新</el-button>
        </div>

        <el-tabs v-model="activeTab" class="flex-1 overflow-auto">
          <el-tab-pane label="运行时技能 (SKILL.md)" name="skills">
            <div class="space-y-2">
              <div
                v-for="skill in runtimeSkills"
                :key="skill.slug"
                class="flex items-start justify-between gap-2 rounded-lg border border-slate-200 bg-white p-2.5"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    <span class="font-mono text-xs font-semibold text-slate-900">/{{ skill.slug }}</span>
                    <span class="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] text-slate-600">{{ skill.source }}</span>
                  </div>
                  <div class="mt-0.5 text-xs text-slate-600">{{ skill.description }}</div>
                </div>
                <el-button size="small" plain @click="$emit('inspect-skill', skill.slug)">查看</el-button>
              </div>
              <div
                v-if="loadedSkillPreview"
                class="mt-3 rounded-lg border border-slate-200 bg-[#F7F8FA] p-3"
              >
                <div class="mb-1.5 text-xs font-semibold text-slate-900">
                  {{ loadedSkillPreview.name }} ({{ loadedSkillPreview.slug }})
                </div>
                <pre class="max-h-56 overflow-auto whitespace-pre-wrap text-[11px] leading-relaxed text-slate-700">{{ loadedSkillPreview.content }}</pre>
              </div>
            </div>
          </el-tab-pane>

          <el-tab-pane label="跨会话记忆 (MEMORY)" name="memory">
            <div class="space-y-3">
              <div class="rounded-lg border border-slate-200 bg-[#F7F8FA] p-2.5">
                <div class="mb-1 text-xs font-semibold text-slate-900">
                  MEMORY.md 索引（{{ projectMemory.lineCount }} 行）
                </div>
                <pre class="max-h-36 overflow-auto whitespace-pre-wrap text-[11px] text-slate-700">{{ projectMemory.memoryMd || '（暂无项目持久化记忆）' }}</pre>
              </div>
              <div v-if="projectMemory.topics.length" class="flex flex-wrap gap-1.5">
                <el-tag
                  v-for="topic in projectMemory.topics"
                  :key="topic"
                  class="cursor-pointer"
                  size="small"
                  @click="$emit('select-memory-topic', topic)"
                >
                  {{ topic }}.md
                </el-tag>
              </div>
              <div class="space-y-2 rounded-lg border border-slate-200 bg-white p-3">
                <div class="text-xs font-semibold text-slate-900">写入或更新主题记忆</div>
                <el-input v-model="memTopicDraft" size="small" placeholder="主题名（如 architecture / conventions）" />
                <el-input v-model="memSummaryDraft" size="small" placeholder="一句话索引摘要（写入 MEMORY.md）" />
                <el-input
                  v-model="memContentDraft"
                  type="textarea"
                  :rows="5"
                  placeholder="Markdown 记忆正文"
                />
                <div class="flex justify-end">
                  <el-button type="primary" size="small" @click="handleSaveMemory">保存记忆</el-button>
                </div>
              </div>
            </div>
          </el-tab-pane>

          <el-tab-pane label="Hooks 与分层权限" name="policy">
            <div class="space-y-3">
              <div class="rounded-lg border border-slate-200 bg-[#F7F8FA] p-2.5 text-xs text-slate-600">
                <div>已生效 Allow 规则：{{ settingsAndHooks.allowRules.length }} 条 | Deny 规则：{{ settingsAndHooks.denyRules.length }} 条</div>
              </div>
              <div>
                <div class="mb-1 text-xs font-semibold text-slate-900">.devnote/settings.json</div>
                <el-input v-model="settingsDraft" type="textarea" :rows="6" />
              </div>
              <div>
                <div class="mb-1 text-xs font-semibold text-slate-900">.devnote/hooks.json (PreToolUse / PostToolUse / Stop)</div>
                <el-input v-model="hooksDraft" type="textarea" :rows="7" />
              </div>
              <div class="flex justify-end">
                <el-button type="primary" size="small" :loading="loading" @click="handleSavePolicy">保存配置</el-button>
              </div>
            </div>
          </el-tab-pane>

          <el-tab-pane label="MCP 连接池" name="mcp">
            <div class="space-y-2.5">
              <div class="flex items-center justify-between rounded-lg border border-slate-200 bg-[#F7F8FA] px-3 py-2 text-xs text-slate-600">
                <span>当前活跃持久连接：{{ (mcpPoolSessions || []).length }} 个</span>
                <div class="flex items-center gap-1.5">
                  <el-button size="small" plain @click="$emit('refresh-mcp-pool')">刷新</el-button>
                  <el-button
                    size="small"
                    type="warning"
                    plain
                    :disabled="!(mcpPoolSessions && mcpPoolSessions.length)"
                    @click="$emit('reset-mcp-pool')"
                  >
                    重置全部
                  </el-button>
                </div>
              </div>
              <div
                v-if="!(mcpPoolSessions && mcpPoolSessions.length)"
                class="rounded-lg border border-dashed border-slate-200 bg-white px-3 py-6 text-center text-xs text-slate-500"
              >
                暂无活跃的 stdio MCP 持久会话
              </div>
              <div
                v-for="sess in mcpPoolSessions || []"
                :key="sess.sessionKey"
                class="rounded-lg border border-slate-200 bg-white p-2.5 text-xs"
              >
                <div class="flex items-center justify-between gap-2">
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-1.5">
                      <span class="font-mono font-semibold text-slate-900">{{ sess.serverId || sess.command }}</span>
                      <span
                        class="rounded px-1.5 py-0.5 text-[10px]"
                        :class="sess.alive ? 'bg-emerald-50 text-emerald-700' : 'bg-slate-100 text-slate-500'"
                      >
                        {{ sess.alive ? '运行中' : '已退出' }}
                      </span>
                    </div>
                    <div class="mt-0.5 truncate font-mono text-[11px] text-slate-500">
                      {{ sess.command }} {{ sess.args.join(' ') }}
                    </div>
                    <div class="mt-1 text-[11px] text-slate-500">
                      PID: {{ sess.pid ?? '-' }} · 请求: {{ sess.requestCount }} 次 · 空闲: {{ sess.idleSeconds }}s
                    </div>
                  </div>
                  <el-button size="small" plain @click="$emit('reset-mcp-pool', sess.sessionKey)">重置</el-button>
                </div>
              </div>
            </div>
          </el-tab-pane>

          <el-tab-pane label="后台进程" name="bg">
            <div class="space-y-2.5">
              <div class="flex items-center justify-between rounded-lg border border-slate-200 bg-[#F7F8FA] px-3 py-2 text-xs text-slate-600">
                <span>已托管后台任务：{{ (bgProcesses || []).length }} 个</span>
                <el-button size="small" plain @click="$emit('refresh-bg-processes')">刷新</el-button>
              </div>
              <div
                v-if="!(bgProcesses && bgProcesses.length)"
                class="rounded-lg border border-dashed border-slate-200 bg-white px-3 py-6 text-center text-xs text-slate-500"
              >
                暂无托管中的后台进程（Agent 可通过 bg_start 启动）
              </div>
              <div
                v-for="proc in bgProcesses || []"
                :key="proc.taskId"
                class="rounded-lg border border-slate-200 bg-white p-2.5 text-xs"
              >
                <div class="flex items-start justify-between gap-2">
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-1.5">
                      <span class="font-mono font-semibold text-slate-900">{{ proc.label || proc.taskId }}</span>
                      <span
                        class="rounded px-1.5 py-0.5 text-[10px]"
                        :class="proc.status === 'running' ? 'bg-sky-50 text-sky-700' : 'bg-slate-100 text-slate-600'"
                      >
                        {{ proc.status }}
                      </span>
                    </div>
                    <div class="mt-0.5 truncate font-mono text-[11px] text-slate-600">{{ proc.command }}</div>
                    <div class="mt-1 text-[11px] text-slate-500">
                      ID: {{ proc.taskId }} · PID: {{ proc.pid ?? '-' }} · 输出: {{ proc.outputBytes }}B
                    </div>
                  </div>
                  <div class="flex shrink-0 items-center gap-1">
                    <el-button size="small" plain @click="$emit('inspect-bg-process', proc.taskId)">查看输出</el-button>
                    <el-button
                      v-if="proc.status === 'running'"
                      size="small"
                      type="danger"
                      plain
                      @click="$emit('kill-bg-process', proc.taskId)"
                    >
                      终止
                    </el-button>
                  </div>
                </div>
              </div>
              <div
                v-if="bgProcessDetail"
                class="mt-2 rounded-lg border border-slate-200 bg-[#F7F8FA] p-3"
              >
                <div class="mb-1 flex items-center justify-between text-xs font-semibold text-slate-900">
                  <span>输出日志：{{ bgProcessDetail.summary.label || bgProcessDetail.summary.taskId }}</span>
                  <span class="font-mono text-[10px] text-slate-500">{{ bgProcessDetail.summary.status }}</span>
                </div>
                <div v-if="bgProcessDetail.offloadedPath" class="mb-1.5 truncate font-mono text-[10px] text-slate-500">
                  落盘路径：{{ bgProcessDetail.offloadedPath }}
                </div>
                <pre class="max-h-56 overflow-auto whitespace-pre-wrap font-mono text-[11px] leading-relaxed text-slate-700">{{ bgProcessDetail.outputTail || '（暂无输出）' }}</pre>
              </div>
            </div>
          </el-tab-pane>
        </el-tabs>
      </div>
    </el-drawer>
  </div>
</template>
