import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const ROOT = path.resolve(import.meta.dirname, '..');
const SRC = path.join(ROOT, 'src');

function readFile(relPath) {
  return fs.readFileSync(path.join(ROOT, relPath), 'utf8');
}

function createMemoryStorage() {
  const map = new Map();
  return {
    getItem(k) {
      return map.has(k) ? map.get(k) : null;
    },
    setItem(k, v) {
      map.set(k, String(v));
    },
    removeItem(k) {
      map.delete(k);
    },
  };
}

// AC-1: 侧边栏精简为 6 大工作台 + 2 项设置，新增双聚合工作台
test('AC-1: App.vue consolidates sidebar into 6 primary workspaces + 2 settings and mounts InterviewHubView & QuestionHubView', () => {
  const app = readFile('src/App.vue');
  assert.ok(fs.existsSync(path.join(SRC, 'views/InterviewHubView.vue')), 'InterviewHubView.vue must exist');
  assert.ok(fs.existsSync(path.join(SRC, 'views/QuestionHubView.vue')), 'QuestionHubView.vue must exist');
  assert.match(app, /InterviewHubView/);
  assert.match(app, /QuestionHubView/);

  const primaryBlock = app.match(/const primaryNavItems[\s\S]*?\];/)?.[0] || '';
  const primaryKeys = [...primaryBlock.matchAll(/key:\s*'([^']+)'/g)].map((m) => m[1]);
  assert.deepEqual(primaryKeys, ['today', 'projects', 'resume', 'hall', 'library', 'jobs']);

  const configBlock = app.match(/const configNavItems[\s\S]*?\];/)?.[0] || '';
  const configKeys = [...configBlock.matchAll(/key:\s*'([^']+)'/g)].map((m) => m[1]);
  assert.deepEqual(configKeys, ['knowledge', 'ai-settings']);
});

// AC-2: 项目文档大阅读区（最多两栏）+ AI 覆盖/追加自动快照与一键撤回
test('AC-2: projectStore supports doc snapshots, replaceProjectDocContent & restoreProjectDocSnapshot; ProjectsView defaults AI collapsed with undo & overwrite', async () => {
  const mod = await import(pathToFileURL(path.join(SRC, 'utils/projectStore.ts')).href);
  assert.equal(typeof mod.replaceProjectDocContent, 'function', 'replaceProjectDocContent must be exported');
  assert.equal(typeof mod.restoreProjectDocSnapshot, 'function', 'restoreProjectDocSnapshot must be exported');

  const storage = createMemoryStorage();
  const proj = mod.createProject({ name: '风控引擎' }, storage);
  const docId = proj.docs[0].id;

  const step1 = mod.replaceProjectDocContent(proj.id, docId, '# 第一版架构\n核心规则引擎', '初始写入', storage);
  assert.equal(step1.docs[0].content, '# 第一版架构\n核心规则引擎');

  const step2 = mod.replaceProjectDocContent(proj.id, docId, '# 第二版架构\n重写后的清晰文档', 'AI 覆盖', storage);
  assert.equal(step2.docs[0].content, '# 第二版架构\n重写后的清晰文档');
  assert.ok(Array.isArray(step2.docs[0].snapshots) && step2.docs[0].snapshots.length >= 1, 'overwrite must save snapshot');
  assert.equal(step2.docs[0].snapshots[0].content, '# 第一版架构\n核心规则引擎');

  // 一键撤回上次写入
  const undone = mod.restoreProjectDocSnapshot(proj.id, docId, undefined, storage);
  assert.equal(undone.docs[0].content, '# 第一版架构\n核心规则引擎');

  const projectsVue = readFile('src/views/ProjectsView.vue');
  assert.match(projectsVue, /aiPanelOpen/, 'ProjectsView must control collapsible AI assistant panel');
  assert.match(projectsVue, /覆盖当前文档/, 'ProjectsView must provide 覆盖当前文档 action');
  assert.match(projectsVue, /撤回上次写入/, 'ProjectsView must provide 撤回上次写入 undo action');
  assert.match(projectsVue, /历史版本/, 'ProjectsView must provide 历史版本 drawer/dialog');
});

// AC-3: 模拟面试支持关联项目管理文档深挖
test('AC-3: HallView allows selecting project library docs to inject into interview context', () => {
  const hall = readFile('src/views/HallView.vue');
  assert.match(hall, /loadProjects/, 'HallView must load projects from projectStore');
  assert.match(hall, /exportProjectDocsToMarkdown/, 'HallView must export selected project docs');
  assert.match(hall, /关联项目深度文档/, 'HallView must inject project docs section into startInterview');
});

// AC-4: 求职管理数据层兼容旧数据 + 阶段筛选 + AI JD 押题
test('AC-4: jobStore migrates legacy jobs, summarizes stages, finds upcoming interviews; JobsView supports stage filter & AI JD prediction', async () => {
  const storePath = path.join(SRC, 'utils/jobStore.ts');
  assert.ok(fs.existsSync(storePath), 'src/utils/jobStore.ts must exist');
  const mod = await import(pathToFileURL(storePath).href);
  const storage = createMemoryStorage();

  storage.setItem(
    mod.JOBS_STORAGE_KEY,
    JSON.stringify([
      {
        company: '字节跳动',
        role: '后端开发',
        jd: '熟悉 Go / MySQL / Redis',
        stage: '待面试',
        date: '2099-05-01 14:00',
        notes: '一面',
      },
      {
        company: '阿里云',
        role: 'Java 工程师',
        jd: '高并发分布式',
        stage: '已获 Offer',
        date: '',
        notes: '',
      },
    ]),
  );

  const loaded = mod.loadJobs(storage);
  assert.equal(loaded.length, 2);
  assert.ok(loaded[0].id, 'migrated job must get a stable id');
  const stageMap = mod.summarizeJobStages(loaded);
  assert.equal(stageMap['待面试'], 1);
  assert.equal(stageMap['已获 Offer'], 1);

  const upcoming = mod.findUpcomingInterviews(loaded, Date.parse('2026-12-15T00:00:00Z'));
  assert.equal(upcoming.length, 1);
  assert.equal(upcoming[0].company, '字节跳动');

  const jobsVue = readFile('src/views/JobsView.vue');
  assert.match(jobsVue, /AI 押题/, 'JobsView must provide AI JD prediction button');
  assert.match(jobsVue, /加入背题/, 'JobsView predicted questions must allow adding to flashcards');
});

// AC-5: 背题训练支持 Markdown、删题与 AI 点评；题库融合薄弱筛选与掌握度
test('AC-5: PracticeView renders MarkdownWithMermaid, supports deleting cards & AI answer evaluation; LibraryView integrates mastery & weak filter', () => {
  const practice = readFile('src/views/PracticeView.vue');
  assert.match(practice, /MarkdownWithMermaid/, 'PracticeView must render answers with MarkdownWithMermaid');
  assert.match(practice, /AI 点评/, 'PracticeView must support AI answer evaluation');
  assert.match(practice, /evaluateQuizAnswer/, 'PracticeView must call evaluateQuizAnswer');
  assert.match(practice, /删除题卡/, 'PracticeView must support deleting cards');

  const library = readFile('src/views/LibraryView.vue');
  assert.match(library, /薄弱/, 'LibraryView must integrate weak-card filtering');
  assert.match(library, /掌握/, 'LibraryView must show category mastery overview');
});

// AC-6: 今日总览移除大面积装饰 SVG 并聚合全局实时指标
test('AC-6: TodayView removes oversized decorative landscape SVG and aggregates projects, jobs, practice & interview metrics', () => {
  const today = readFile('src/views/TodayView.vue');
  assert.doesNotMatch(today, /class="landscape"/, 'TodayView must remove oversized decorative landscape hero');
  assert.match(today, /loadProjects/, 'TodayView must aggregate project metrics');
  assert.match(today, /loadJobs|findUpcomingInterviews/, 'TodayView must aggregate upcoming interviews');
  assert.match(today, /listInterviewHistory/, 'TodayView must aggregate recent mock interview scores');
});
