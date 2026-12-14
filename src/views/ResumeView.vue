<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { tauriApi, type ResumeSummary } from '../api/tauri';
import { renderResumeHtml, resumeToPlainText, type ResumeContent } from '../utils/resumeTemplates';

const emit = defineEmits<{
  (e: 'launch-interview', payload: { candidateName: string; resumeText: string }): void;
}>();

const resumes = ref<ResumeSummary[]>([]);
const activeResumeId = ref<number | null>(null);
const activeTab = ref<'edit' | 'optimize' | 'versions'>('edit');
const previewScale = ref(0.82);

const doc = ref({
  title: '',
  targetRole: '',
  targetJd: '',
  templateCode: 'modern-minimal',
  themeColor: '#2563eb',
  currentVersionId: null as number | null,
  currentVersionNo: 1,
});

const content = ref<ResumeContent>({
  basicInfo: { name: '', title: '', yearsOfExp: '', location: '', phone: '', email: '', website: '' },
  summary: '',
  skillGroups: [],
  workExperiences: [],
  projectExperiences: [],
  educations: [],
  certifications: [],
});

const activeVersions = computed(() => resumes.value.find((r) => r.id === activeResumeId.value)?.versions || []);
const previewHtml = computed(() => renderResumeHtml(content.value, doc.value.templateCode, doc.value.themeColor));
const previewFrameRef = ref<HTMLIFrameElement | null>(null);

const genDialogVisible = ref(false);
const generating = ref(false);
const genForm = ref({ title: '', targetRole: '', targetJd: '', rawBackground: '' });

const optimizing = ref(false);
const optResult = ref<{
  diagnosisScore: number;
  summaryComment: string;
  missingKeywords: string[];
  suggestions: Array<{ id: string; section: string; label: string; reason: string; before: string; after: string }>;
} | null>(null);

const colorPresets = ['#2563eb', '#0284c7', '#1d4ed8', '#0f766e', '#0891b2', '#1e293b'];
const templateOptions = [
  { code: 'modern-minimal', label: '现代极简' },
  { code: 'executive-two-col', label: '高管双栏' },
  { code: 'tech-dev', label: '技术极客' },
  { code: 'classic-clean', label: '经典名校' },
];

async function refreshList(selectId?: number) {
  resumes.value = await tauriApi.listResumes();
  const target = selectId
    ? resumes.value.find((r) => r.id === selectId)
    : resumes.value.find((r) => r.id === activeResumeId.value) || resumes.value[0];
  if (target) {
    selectResume(target);
  } else {
    activeResumeId.value = null;
  }
}

function selectResume(r: ResumeSummary) {
  activeResumeId.value = r.id;
  doc.value = {
    title: r.title,
    targetRole: r.targetRole,
    targetJd: r.targetJd,
    templateCode: r.templateCode,
    themeColor: r.themeColor,
    currentVersionId: r.currentVersionId,
    currentVersionNo: r.currentVersionNo,
  };
  const latest = r.versions[0];
  if (latest) {
    try {
      content.value = JSON.parse(latest.contentJson) as ResumeContent;
    } catch {
      // ignore
    }
  }
  optResult.value = null;
}

async function createBlank() {
  const id = await tauriApi.createResume('我的专业简历', '高级 Java 后端开发工程师');
  await refreshList(id);
  ElMessage.success('已创建示例简历');
}

async function saveDraft(createNewVersion = false) {
  if (!activeResumeId.value) return;
  let versionTag = '';
  let changeSummary = '';
  if (createNewVersion) {
    try {
      const { value } = await ElMessageBox.prompt('请输入新版本标签（将保留历史版本快照）：', '存为新版本', {
        inputValue: `v${doc.value.currentVersionNo + 1} 修订版`,
        confirmButtonText: '保存新版本',
        cancelButtonText: '取消',
      });
      versionTag = value;
      changeSummary = '手动保存版本快照';
    } catch {
      return;
    }
  }

  await tauriApi.saveResumeVersion({
    resumeId: activeResumeId.value,
    title: doc.value.title,
    targetRole: doc.value.targetRole,
    targetJd: doc.value.targetJd,
    templateCode: doc.value.templateCode,
    themeColor: doc.value.themeColor,
    versionTag,
    changeSummary,
    sourceType: 'MANUAL_SAVE',
    contentJson: JSON.stringify(content.value),
    createNewVersion,
  });
  await refreshList(activeResumeId.value);
  ElMessage.success(createNewVersion ? '已生成全新不可变版本快照' : '草稿已保存');
}

async function submitAiGenerate() {
  if (!genForm.value.targetRole.trim() || !genForm.value.rawBackground.trim()) {
    ElMessage.warning('请填写目标岗位和个人背景草稿');
    return;
  }
  generating.value = true;
  try {
    const id = await tauriApi.aiGenerateResume(
      genForm.value.title,
      genForm.value.targetRole,
      genForm.value.targetJd,
      genForm.value.rawBackground,
    );
    genDialogVisible.value = false;
    genForm.value = { title: '', targetRole: '', targetJd: '', rawBackground: '' };
    await refreshList(id);
    ElMessage.success('AI 已按 STAR 法则生成结构化简历');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    generating.value = false;
  }
}

async function runAiOptimize() {
  if (!activeResumeId.value) return;
  optimizing.value = true;
  try {
    optResult.value = await tauriApi.aiOptimizeResume(
      doc.value.targetRole,
      doc.value.targetJd,
      JSON.stringify(content.value),
    );
    ElMessage.success('AI 简历诊断已完成');
  } catch (e: unknown) {
    ElMessage.error(String(e));
  } finally {
    optimizing.value = false;
  }
}

async function rollbackVersion(versionId: number, versionNo: number) {
  if (!activeResumeId.value) return;
  try {
    await ElMessageBox.confirm(`确认无损回滚至 v${versionNo}？系统会生成全新版本，不丢失任何历史记录。`, '无损回滚', {
      type: 'info',
      confirmButtonText: '确认回滚',
      cancelButtonText: '取消',
    });
    await tauriApi.rollbackResumeVersion(activeResumeId.value, versionId);
    await refreshList(activeResumeId.value);
    ElMessage.success(`已无损回滚自 v${versionNo}`);
  } catch {
    // cancelled
  }
}

async function removeCurrentResume() {
  if (!activeResumeId.value) return;
  try {
    await ElMessageBox.confirm('确认删除当前简历及全部历史版本吗？删除后无法恢复。', '删除简历', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    await tauriApi.deleteResume(activeResumeId.value);
    activeResumeId.value = null;
    await refreshList();
    ElMessage.success('已删除简历');
  } catch {
    // cancelled
  }
}

async function exportHtml() {
  const path = await tauriApi.pickSavePath(`${doc.value.title || 'resume'}.html`, 'html');
  if (!path) return;
  await tauriApi.saveTextFile(path, previewHtml.value);
  ElMessage.success('已导出 HTML 简历');
}

async function exportMarkdown() {
  const path = await tauriApi.pickSavePath(`${doc.value.title || 'resume'}.md`, 'md');
  if (!path) return;
  await tauriApi.saveTextFile(path, resumeToPlainText(content.value));
  ElMessage.success('已导出 Markdown 简历');
}

function printPdf() {
  previewFrameRef.value?.contentWindow?.print();
}

function launchInterview() {
  emit('launch-interview', {
    candidateName: content.value.basicInfo?.name || '候选人',
    resumeText: resumeToPlainText(content.value),
  });
}

onMounted(() => refreshList());
</script>

<template>
  <div class="p-4 space-y-4">
    <!-- 顶部工具栏 -->
    <div class="bg-white rounded-2xl border border-blue-100 px-4 py-3 flex flex-wrap items-center justify-between gap-3 shadow-xs">
      <div class="flex flex-wrap items-center gap-2">
        <el-select
          v-if="resumes.length > 0"
          :model-value="activeResumeId"
          style="width: 220px"
          @change="(id: number) => { const r = resumes.find(x => x.id === id); if (r) selectResume(r); }"
        >
          <el-option v-for="r in resumes" :key="r.id" :label="`${r.title} · v${r.currentVersionNo}`" :value="r.id" />
        </el-select>
        <el-button size="small" @click="createBlank">+ 新建示例简历</el-button>
        <el-button size="small" type="primary" @click="genDialogVisible = true">✨ AI 从零生成</el-button>
      </div>

      <div v-if="activeResumeId" class="flex flex-wrap items-center gap-2">
        <el-button size="small" @click="saveDraft(false)">💾 保存草稿</el-button>
        <el-button size="small" type="success" @click="saveDraft(true)">🏷️ 存为新版本</el-button>
        <el-button size="small" type="primary" plain @click="launchInterview">🎯 用此简历模拟面试</el-button>
        <el-button size="small" type="danger" text @click="removeCurrentResume">删除</el-button>
      </div>
    </div>

    <el-empty v-if="!activeResumeId" description="还没有简历，点击上方「AI 从零生成」或「新建示例简历」开始打造高分简历" />

    <!-- 主工作台 -->
    <div v-else class="grid grid-cols-1 lg:grid-cols-12 gap-4 items-start">
      <!-- 左侧编辑/诊断/版本 -->
      <div class="lg:col-span-5 bg-white rounded-2xl border border-blue-100 p-4 shadow-xs max-h-[calc(100vh-140px)] overflow-y-auto">
        <el-tabs v-model="activeTab">
          <el-tab-pane label="✏️ 内容编辑" name="edit">
            <div class="space-y-3 text-xs">
              <div class="grid grid-cols-2 gap-2.5">
                <el-input v-model="doc.title" placeholder="简历标题" size="small" />
                <el-input v-model="doc.targetRole" placeholder="目标岗位" size="small" />
              </div>

              <div class="font-bold text-slate-800 pt-1">基本信息</div>
              <div class="grid grid-cols-2 gap-2">
                <el-input v-model="content.basicInfo.name" placeholder="姓名" size="small" />
                <el-input v-model="content.basicInfo.title" placeholder="求职头衔" size="small" />
                <el-input v-model="content.basicInfo.yearsOfExp" placeholder="工作年限" size="small" />
                <el-input v-model="content.basicInfo.location" placeholder="城市" size="small" />
                <el-input v-model="content.basicInfo.phone" placeholder="电话" size="small" />
                <el-input v-model="content.basicInfo.email" placeholder="邮箱" size="small" />
              </div>

              <div class="font-bold text-slate-800 pt-1">个人简介</div>
              <el-input v-model="content.summary" type="textarea" :rows="3" size="small" />

              <div class="flex items-center justify-between pt-1">
                <span class="font-bold text-slate-800">工作经历</span>
                <el-button size="small" type="primary" text @click="content.workExperiences.push({ company: '', role: '', period: '', highlights: [''] })">+ 添加</el-button>
              </div>
              <div v-for="(w, wi) in content.workExperiences" :key="wi" class="p-3 rounded-xl bg-blue-50/40 border border-blue-100 space-y-2">
                <div class="grid grid-cols-3 gap-1.5">
                  <el-input v-model="w.company" placeholder="公司" size="small" />
                  <el-input v-model="w.role" placeholder="职位" size="small" />
                  <el-input v-model="w.period" placeholder="时间段" size="small" />
                </div>
                <el-input
                  v-for="(_, hi) in w.highlights"
                  :key="hi"
                  v-model="w.highlights[hi]"
                  type="textarea"
                  :rows="2"
                  size="small"
                />
                <el-button size="small" type="primary" text @click="w.highlights.push('')">+ 添加亮点</el-button>
              </div>

              <div class="flex items-center justify-between pt-1">
                <span class="font-bold text-slate-800">项目经历</span>
                <el-button size="small" type="primary" text @click="content.projectExperiences.push({ name: '', role: '', period: '', techStack: '', description: '', highlights: [''] })">+ 添加</el-button>
              </div>
              <div v-for="(p, pi) in content.projectExperiences" :key="pi" class="p-3 rounded-xl bg-blue-50/40 border border-blue-100 space-y-2">
                <div class="grid grid-cols-3 gap-1.5">
                  <el-input v-model="p.name" placeholder="项目名" size="small" />
                  <el-input v-model="p.role" placeholder="角色" size="small" />
                  <el-input v-model="p.period" placeholder="时间段" size="small" />
                </div>
                <el-input v-model="p.techStack" placeholder="技术栈" size="small" />
                <el-input v-model="p.description" placeholder="项目背景" size="small" />
                <el-input
                  v-for="(_, hi) in p.highlights"
                  :key="hi"
                  v-model="p.highlights[hi]"
                  type="textarea"
                  :rows="2"
                  size="small"
                />
              </div>
            </div>
          </el-tab-pane>

          <el-tab-pane label="🤖 AI 诊断" name="optimize">
            <div class="space-y-3">
              <el-input v-model="doc.targetRole" placeholder="目标岗位" />
              <el-input v-model="doc.targetJd" type="textarea" :rows="4" placeholder="粘贴目标岗位 JD，AI 将精准检测 ATS 缺失关键词并给出 STAR 改写建议..." />
              <el-button type="primary" class="w-full" :loading="optimizing" @click="runAiOptimize">
                🚀 开始 AI 简历诊断与优化
              </el-button>

              <div v-if="optResult" class="space-y-3 pt-2">
                <el-alert :title="`JD 匹配度：${optResult.diagnosisScore} 分`" :description="optResult.summaryComment" type="info" show-icon :closable="false" />
                <div v-if="optResult.missingKeywords?.length" class="flex flex-wrap gap-1.5">
                  <el-tag v-for="kw in optResult.missingKeywords" :key="kw" type="warning" size="small">{{ kw }}</el-tag>
                </div>
                <div v-for="s in optResult.suggestions" :key="s.id" class="p-3 rounded-xl border border-blue-100 bg-blue-50/30 space-y-1.5 text-xs">
                  <div class="font-bold text-slate-900">{{ s.label }} <el-tag size="small" class="ml-1">{{ s.section }}</el-tag></div>
                  <div class="text-slate-500">💡 {{ s.reason }}</div>
                  <div class="p-2 rounded-lg bg-rose-50 text-rose-800 line-through">{{ s.before }}</div>
                  <div class="p-2 rounded-lg bg-emerald-50 text-emerald-900 font-medium">{{ s.after }}</div>
                </div>
              </div>
            </div>
          </el-tab-pane>

          <el-tab-pane :label="`🕒 版本 (${activeVersions.length})`" name="versions">
            <div class="space-y-2.5">
              <div v-for="v in activeVersions" :key="v.id" class="p-3 rounded-xl border border-blue-100 bg-white flex items-center justify-between gap-2 text-xs">
                <div>
                  <div class="font-bold text-blue-700">
                    v{{ v.versionNo }} · {{ v.versionTag || '快照' }}
                    <el-tag v-if="v.id === doc.currentVersionId" size="small" type="success" class="ml-1">当前最新</el-tag>
                  </div>
                  <div class="text-slate-500 mt-0.5">{{ v.changeSummary }}</div>
                  <div class="text-[10px] text-slate-400 font-mono mt-0.5">{{ v.createdAt }}</div>
                </div>
                <div class="flex gap-1">
                  <el-button size="small" @click="content = JSON.parse(v.contentJson)">预览</el-button>
                  <el-button v-if="v.id !== doc.currentVersionId" size="small" type="warning" plain @click="rollbackVersion(v.id, v.versionNo)">
                    回滚
                  </el-button>
                </div>
              </div>
            </div>
          </el-tab-pane>
        </el-tabs>
      </div>

      <!-- 右侧模板切换 + A4 画布 -->
      <div class="lg:col-span-7 space-y-3">
        <div class="bg-white rounded-2xl border border-blue-100 p-3.5 shadow-xs space-y-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-1.5">
              <el-button
                v-for="t in templateOptions"
                :key="t.code"
                size="small"
                :type="doc.templateCode === t.code ? 'primary' : 'default'"
                @click="doc.templateCode = t.code"
              >
                {{ t.label }}
              </el-button>
            </div>
            <div class="flex items-center gap-1.5">
              <button
                v-for="c in colorPresets"
                :key="c"
                type="button"
                :style="{ background: c }"
                class="w-5 h-5 rounded-full cursor-pointer transition"
                :class="doc.themeColor === c ? 'ring-2 ring-offset-2 ring-blue-600 scale-110' : ''"
                @click="doc.themeColor = c"
              />
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-slate-100">
            <div class="flex items-center gap-1.5">
              <el-button size="small" :type="previewScale === 0.72 ? 'primary' : 'default'" plain @click="previewScale = 0.72">72%</el-button>
              <el-button size="small" :type="previewScale === 0.82 ? 'primary' : 'default'" plain @click="previewScale = 0.82">82%</el-button>
              <el-button size="small" :type="previewScale === 0.95 ? 'primary' : 'default'" plain @click="previewScale = 0.95">95%</el-button>
            </div>
            <div class="flex items-center gap-1.5">
              <el-button size="small" type="primary" @click="printPdf">🖨️ 导出 PDF</el-button>
              <el-button size="small" @click="exportHtml">导出 HTML</el-button>
              <el-button size="small" @click="exportMarkdown">导出 Markdown</el-button>
            </div>
          </div>
        </div>

        <div class="canvas-dots rounded-2xl p-4 flex justify-center overflow-auto max-h-[calc(100vh-250px)] border border-blue-200/70">
          <div :style="{ transform: `scale(${previewScale})`, transformOrigin: 'top center', width: '794px' }">
            <iframe
              ref="previewFrameRef"
              :srcdoc="previewHtml"
              class="w-[794px] min-h-[1123px] bg-white shadow-xl rounded-sm border border-slate-200"
            />
          </div>
        </div>
      </div>
    </div>

    <el-dialog v-model="genDialogVisible" title="✨ AI 从零生成 STAR 结构化简历" width="560px">
      <el-form label-position="top">
        <div class="grid grid-cols-2 gap-3">
          <el-form-item label="简历标题">
            <el-input v-model="genForm.title" placeholder="例如：Java架构师-2026" />
          </el-form-item>
          <el-form-item label="目标岗位 *">
            <el-input v-model="genForm.targetRole" placeholder="高级 Java 后端工程师" />
          </el-form-item>
        </div>
        <el-form-item label="目标 JD（可选）">
          <el-input v-model="genForm.targetJd" type="textarea" :rows="3" />
        </el-form-item>
        <el-form-item label="个人经历草稿 *">
          <el-input v-model="genForm.rawBackground" type="textarea" :rows="5" placeholder="简单写下你的工作年限、学校、核心项目与技术栈..." />
        </el-form-item>
      </el-form>
      <template #footer>
        <el-button @click="genDialogVisible = false">取消</el-button>
        <el-button type="primary" :loading="generating" @click="submitAiGenerate">立即生成</el-button>
      </template>
    </el-dialog>
  </div>
</template>
