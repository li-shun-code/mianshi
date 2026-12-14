<script setup lang="ts">
import { computed, onActivated, ref } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { Delete, Download } from '@element-plus/icons-vue';
import { marked } from 'marked';
import {
  tauriApi,
  type HistoryItem,
  type InterviewReportView,
  type InterviewSessionDetail,
} from '../api/tauri';

const props = defineProps<{ finishedId: number | null }>();
const emit = defineEmits<{
  (e: 'opened'): void;
  (e: 'resume-session', id: number): void;
  (e: 'collect', question: string, answer: string): void;
}>();

function collectQuestion(question: string, index: number) {
  const reply = activeDetail.value?.messages[index + 1];
  reportDrawer.value = false;
  emit('collect', question, reply?.role === 'USER' ? reply.content : '');
}

const items = ref<HistoryItem[]>([]);
const statusFilter = ref<'ALL' | 'FINISHED' | 'IN_PROGRESS'>('ALL');
const reportDrawer = ref(false);
const drawerTab = ref<'report' | 'transcript'>('report');
const activeReport = ref<InterviewReportView | null>(null);
const activeDetail = ref<InterviewSessionDetail | null>(null);

const filteredItems = computed(() => {
  if (statusFilter.value === 'ALL') return items.value;
  return items.value.filter((i) => i.status === statusFilter.value);
});

async function loadHistory() {
  items.value = await tauriApi.listInterviewHistory();
}

async function openDrawer(sessionId: number, defaultTab: 'report' | 'transcript' = 'report') {
  const [rep, detail] = await Promise.all([
    tauriApi.getInterviewReport(sessionId),
    tauriApi.getInterviewSession(sessionId).catch(() => null),
  ]);
  if (!rep && !detail) {
    ElMessage.warning('未找到该场面试数据');
    return;
  }
  activeReport.value = rep;
  activeDetail.value = detail;
  drawerTab.value = rep && defaultTab === 'report' ? 'report' : 'transcript';
  reportDrawer.value = true;
}

async function deleteSession(row: HistoryItem) {
  try {
    await ElMessageBox.confirm(`确认删除「${row.interviewerName} · ${row.candidateName}」的面试记录与原对话吗？`, '删除记录', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteInterviewSession(row.sessionId);
    await loadHistory();
    ElMessage.success('已删除面试记录');
  } catch {
    // cancelled
  }
}

async function exportReportMd() {
  if (!activeReport.value) return;
  const path = await tauriApi.pickSavePath(`面试复盘报告-${activeReport.value.sessionId}.md`, 'md');
  if (!path) return;
  await tauriApi.saveTextFile(path, activeReport.value.reportMarkdown);
  ElMessage.success('已导出复盘报告 Markdown');
}

function renderMd(md: string): string {
  return marked.parse(md || '', { async: false }) as string;
}

function scoreTagType(score: number): 'success' | 'primary' | 'warning' {
  if (score >= 85) return 'success';
  if (score >= 70) return 'primary';
  return 'warning';
}

onActivated(async () => {
  try {
    const id = props.finishedId;
    if (id) {
      await openDrawer(id);
      emit('opened');
    }
    await loadHistory();
  } catch (error) {
    ElMessage.error(String(error));
  }
});
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 py-6 space-y-5">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div>
        <h1 class="text-xl font-bold text-slate-900 tracking-tight">复盘历史记录</h1>
        <p class="text-xs text-slate-500 mt-1">所有面试对话与复盘报告均保存在本地 SQLite 数据库中，支持查看完整问答原记录</p>
      </div>
      <div class="flex items-center gap-1 p-1 rounded-xl bg-white border border-slate-200/80 text-xs">
        <button
          v-for="opt in [
            { key: 'ALL', label: `全部 (${items.length})` },
            { key: 'FINISHED', label: '已完成' },
            { key: 'IN_PROGRESS', label: '进行中' },
          ]"
          :key="opt.key"
          type="button"
          class="px-3 py-1 rounded-lg transition cursor-pointer"
          :class="statusFilter === opt.key ? 'bg-blue-600 text-white font-semibold' : 'text-slate-600 hover:bg-slate-50'"
          @click="statusFilter = opt.key as typeof statusFilter"
        >
          {{ opt.label }}
        </button>
      </div>
    </div>

    <div class="app-card overflow-hidden">
      <div v-if="filteredItems.length === 0" class="py-14">
        <el-empty description="暂无符合条件的面试记录，去「模拟面试」开启模拟面试吧" />
      </div>

      <el-table v-else :data="filteredItems" stripe>
        <el-table-column label="面试官" min-width="150">
          <template #default="{ row }">
            <div class="flex items-center gap-2">
              <span class="w-6 h-6 rounded-lg bg-blue-50 text-blue-700 border border-blue-100 inline-flex items-center justify-center text-xs font-bold">
                {{ row.interviewerName.slice(0, 1) }}
              </span>
              <span class="font-medium text-slate-800">{{ row.interviewerName }}</span>
            </div>
          </template>
        </el-table-column>
        <el-table-column prop="candidateName" label="候选人" width="110" />
        <el-table-column label="状态" width="100">
          <template #default="{ row }">
            <el-tag :type="row.status === 'FINISHED' ? 'success' : 'warning'" size="small" effect="light" round>
              {{ row.status === 'FINISHED' ? '已完成' : '进行中' }}
            </el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="roundCount" label="轮次" width="76" />
        <el-table-column label="综合评分" min-width="165">
          <template #default="{ row }">
            <el-tag v-if="row.overallScore !== null" :type="scoreTagType(row.overallScore)" effect="light" class="tabular-nums">
              {{ row.overallScore }} 分 · {{ row.recommendation }}
            </el-tag>
            <span v-else class="text-slate-500 text-xs">—</span>
          </template>
        </el-table-column>
        <el-table-column prop="createdAt" label="时间" width="165" />
        <el-table-column label="操作" width="230" align="right">
          <template #default="{ row }">
            <div class="flex items-center justify-end gap-1">
              <el-button v-if="row.status !== 'FINISHED'" size="small" type="primary" @click="emit('resume-session', row.sessionId)">
                继续面试
              </el-button>
              <el-button v-else size="small" type="primary" plain @click="openDrawer(row.sessionId, 'report')">
                复盘报告
              </el-button>
              <el-button size="small" text type="primary" @click="openDrawer(row.sessionId, 'transcript')">
                原对话
              </el-button>
              <el-button size="small" text type="danger" :icon="Delete" @click="deleteSession(row)" />
            </div>
          </template>
        </el-table-column>
      </el-table>
    </div>

    <el-drawer v-model="reportDrawer" title="面试复盘与完整原对话" size="700px">
      <div class="space-y-4">
        <div class="flex items-center gap-1 p-1 rounded-xl bg-slate-100 w-fit">
          <button
            v-if="activeReport"
            type="button"
            class="px-3.5 py-1.5 rounded-lg text-xs transition cursor-pointer"
            :class="drawerTab === 'report' ? 'bg-white text-blue-700 font-semibold shadow-xs' : 'text-slate-600'"
            @click="drawerTab = 'report'"
          >
            AI 复盘报告
          </button>
          <button
            type="button"
            class="px-3.5 py-1.5 rounded-lg text-xs transition cursor-pointer"
            :class="drawerTab === 'transcript' ? 'bg-white text-blue-700 font-semibold shadow-xs' : 'text-slate-600'"
            @click="drawerTab = 'transcript'"
          >
            完整问答原对话 ({{ activeDetail?.messages.length || 0 }})
          </button>
        </div>

        <template v-if="drawerTab === 'report' && activeReport">
          <div class="rounded-xl bg-blue-50/70 border border-blue-100 p-4 flex items-center justify-between">
            <div>
              <div class="text-xs text-slate-500">综合评估结果</div>
              <div class="text-xl font-bold text-slate-900 mt-1 tabular-nums">
                <span class="text-blue-700 font-mono">{{ activeReport.overallScore }} 分</span>
                <span class="mx-2 text-slate-300">·</span>
                <span>{{ activeReport.recommendation }}</span>
              </div>
            </div>
            <el-button type="primary" plain size="small" :icon="Download" @click="exportReportMd">
              导出 Markdown
            </el-button>
          </div>

          <div class="md-body text-sm leading-relaxed text-slate-700" v-html="renderMd(activeReport.reportMarkdown)" />
        </template>

        <div v-else-if="activeDetail" class="space-y-3">
          <div
            v-for="(msg, index) in activeDetail.messages"
            :key="msg.id"
            class="rounded-2xl p-3.5 text-xs leading-relaxed"
            :class="
              msg.role === 'USER'
                ? 'bg-blue-600 text-white ml-8'
                : 'bg-slate-50 border border-slate-200/80 text-slate-800 mr-8 md-body'
            "
          >
            <div class="text-[11px] mb-1 opacity-75 flex items-center justify-between">
              <span>{{ msg.role === 'USER' ? activeDetail.candidateName : activeDetail.interviewer.name }}</span>
              <span class="font-mono">{{ msg.createdAt }}</span>
            </div>
            <div v-if="msg.role === 'USER'" class="whitespace-pre-wrap">{{ msg.content }}</div>
            <div v-else v-html="renderMd(msg.content)" />
            <el-button v-if="msg.role === 'ASSISTANT'" size="small" type="primary" plain class="mt-2" @click="collectQuestion(msg.content, index)">加入背题</el-button>
          </div>
        </div>
      </div>
    </el-drawer>
  </div>
</template>
