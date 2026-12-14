<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { ElMessage } from 'element-plus';
import { Download } from '@element-plus/icons-vue';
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
  return marked.parse(md || '', { async: false }) as string;
}

function scoreTagType(score: number): 'success' | 'primary' | 'warning' {
  if (score >= 85) return 'success';
  if (score >= 70) return 'primary';
  return 'warning';
}

onMounted(loadHistory);
</script>

<template>
  <div class="max-w-6xl mx-auto px-6 py-6 space-y-5">
    <div>
      <h1 class="text-xl font-bold text-slate-900 tracking-tight">复盘历史记录</h1>
      <p class="text-xs text-slate-500 mt-1">所有面试对话与复盘报告均保存在本地 SQLite 数据库中</p>
    </div>

    <div class="app-card overflow-hidden">
      <div v-if="items.length === 0" class="py-14">
        <el-empty description="暂无面试记录，去「面试大厅」开启第一场模拟面试吧" />
      </div>

      <el-table v-else :data="items" stripe>
        <el-table-column label="面试官" min-width="160">
          <template #default="{ row }">
            <div class="flex items-center gap-2">
              <span class="w-6 h-6 rounded-lg bg-blue-50 text-blue-700 border border-blue-100 inline-flex items-center justify-center text-xs font-bold">
                {{ row.interviewerName.slice(0, 1) }}
              </span>
              <span class="font-medium text-slate-800">{{ row.interviewerName }}</span>
            </div>
          </template>
        </el-table-column>
        <el-table-column prop="candidateName" label="候选人" width="120" />
        <el-table-column label="状态" width="120">
          <template #default="{ row }">
            <el-tag :type="row.status === 'FINISHED' ? 'success' : 'warning'" size="small" effect="light" round>
              {{ row.status === 'FINISHED' ? '已完成' : '进行中' }}
            </el-tag>
          </template>
        </el-table-column>
        <el-table-column prop="roundCount" label="轮次" width="80" />
        <el-table-column label="综合评分" min-width="170">
          <template #default="{ row }">
            <el-tag v-if="row.overallScore !== null" :type="scoreTagType(row.overallScore)" effect="light" class="tabular-nums">
              {{ row.overallScore }} 分 · {{ row.recommendation }}
            </el-tag>
            <span v-else class="text-slate-500 text-xs">—</span>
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
        <div class="rounded-xl bg-blue-50/70 border border-blue-100 p-4 flex items-center justify-between">
          <div>
            <div class="text-xs text-slate-500">综合评估结果</div>
            <div class="text-xl font-bold text-slate-900 mt-1">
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
      </div>
    </el-drawer>
  </div>
</template>
