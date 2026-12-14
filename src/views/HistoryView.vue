<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { ElMessage } from 'element-plus';
import { marked } from 'marked';
import { tauriApi, type HistoryItem, type InterviewReportView } from '../api/tauri';

const emit = defineEmits<{ (e: 'resume-session', id: number): void }>();

const items = ref<HistoryItem[]>([]);
const reportDrawer = ref(false);
const activeReport = ref<InterviewReportView | null>(null);

async function loadHistory() {
  items.value = await tauriApi.listInterviewHistory();
}

async function openReport(sessionId: number) {
  const rep = await tauriApi.getInterviewReport(sessionId);
  if (!rep) {
    ElMessage.warning('该场面试尚未生成复盘报告');
    return;
  }
  activeReport.value = rep;
  reportDrawer.value = true;
}

async function exportReportMd() {
  if (!activeReport.value) return;
  const path = await tauriApi.pickSavePath(`面试复盘报告-${activeReport.value.sessionId}.md`, 'md');
  if (!path) return;
  await tauriApi.saveTextFile(path, activeReport.value.reportMarkdown);
  ElMessage.success('已导出复盘报告 Markdown');
}

function renderMd(md: string): string {
  return marked.parse(md || '') as string;
}

onMounted(loadHistory);
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 py-7 space-y-6">
    <div>
      <h1 class="text-2xl font-bold text-slate-900">复盘历史记录</h1>
      <p class="text-xs text-slate-500 mt-1">所有面试对话与复盘报告均保存在本地 SQLite 数据库中</p>
    </div>

    <div class="bg-white rounded-2xl border border-blue-100 overflow-hidden shadow-xs">
      <el-empty v-if="items.length === 0" description="暂无面试记录，去「面试大厅」开启第一场模拟面试吧" />

      <el-table v-else :data="items" stripe>
        <el-table-column label="面试官" min-width="150">
          <template #default="{ row }">{{ row.interviewerEmoji }} {{ row.interviewerName }}</template>
        </el-table-column>
        <el-table-column prop="candidateName" label="候选人" width="120" />
        <el-table-column label="状态" width="140">
          <template #default="{ row }">
            <el-tag :type="row.status === 'FINISHED' ? 'success' : 'warning'" size="small" round>
              {{ row.status === 'FINISHED' ? '已完成' : '进行中' }}
            </el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="roundCount" label="轮次" width="80" />
        <el-table-column label="综合评分" min-width="170">
          <template #default="{ row }">
            <el-tag v-if="row.overallScore !== null" type="primary" effect="plain">
              {{ row.overallScore }} 分 · {{ row.recommendation }}
            </el-tag>
            <span v-else class="text-slate-400 text-xs">—</span>
          </template>
        </el-table-column>
        <el-table-column prop="createdAt" label="时间" width="170" />
        <el-table-column label="操作" width="140" align="right">
          <template #default="{ row }">
            <el-button v-if="row.status !== 'FINISHED'" size="small" type="primary" @click="emit('resume-session', row.sessionId)">
              继续面试
            </el-button>
            <el-button v-else size="small" type="primary" plain @click="openReport(row.sessionId)">
              查看报告
            </el-button>
          </template>
        </el-table-column>
      </el-table>
    </div>

    <el-drawer v-model="reportDrawer" title="模拟面试复盘报告" size="680px">
      <div v-if="activeReport" class="space-y-5">
        <div class="rounded-2xl bg-gradient-to-br from-blue-700 to-sky-500 text-white p-5 flex items-center justify-between">
          <div>
            <div class="text-xs text-blue-100">综合评估结果</div>
            <div class="text-2xl font-bold mt-1">{{ activeReport.overallScore }} 分 · {{ activeReport.recommendation }}</div>
          </div>
          <el-button class="!bg-white !text-blue-700 !border-none" size="small" @click="exportReportMd">
            📥 导出 Markdown
          </el-button>
        </div>

        <div class="md-body text-sm leading-relaxed text-slate-700" v-html="renderMd(activeReport.reportMarkdown)" />
      </div>
    </el-drawer>
  </div>
</template>
