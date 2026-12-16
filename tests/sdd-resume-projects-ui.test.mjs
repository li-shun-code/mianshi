import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const ROOT = path.resolve(import.meta.dirname, '..');
const SRC = path.join(ROOT, 'src');

function readSrc(relPath) {
  return fs.readFileSync(path.join(SRC, relPath), 'utf8');
}

function walkFiles(dir, exts) {
  const results = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...walkFiles(full, exts));
    } else if (exts.some((ext) => entry.name.endsWith(ext))) {
      results.push(full);
    }
  }
  return results;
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
    clear() {
      map.clear();
    },
  };
}

// AC-1: ResumeView 移除「分析简历」「改写简历」按钮，新增「历史对话」按钮与左侧 el-drawer
test('AC-1: ResumeView removes 分析简历/改写简历 buttons and adds 历史对话 left el-drawer', () => {
  const content = readSrc('views/ResumeView.vue');
  assert.doesNotMatch(content, /quickAnalyzeResume/, 'quickAnalyzeResume should be removed');
  assert.doesNotMatch(content, /quickRewriteResume/, 'quickRewriteResume should be removed');
  assert.doesNotMatch(content, />\s*分析简历\s*</, '分析简历 button should be removed');
  assert.doesNotMatch(content, />\s*改写简历\s*</, '改写简历 button should be removed');
  assert.match(content, /历史对话/, '历史对话 button should be present');
  assert.match(content, /<el-drawer[\s\S]*direction="ltr"/, 'left-side el-drawer (direction="ltr") should exist');
});

// AC-2 & AC-3: resumeChatHistory 多会话持久化、命名空间隔离、自动命名、删除回退与损坏 JSON 容错
test('AC-2 & AC-3: resumeChatHistory supports namespaced CRUD, auto-titling, fallback on delete, and corrupt JSON recovery', async () => {
  const modPath = path.join(SRC, 'utils/resumeChatHistory.ts');
  assert.ok(fs.existsSync(modPath), 'src/utils/resumeChatHistory.ts must exist');
  const mod = await import(pathToFileURL(modPath).href);

  const storage = createMemoryStorage();
  const greeting = { role: 'assistant', content: '你好，我是助手' };

  // 1. 首次加载自动初始化默认会话
  const initState = mod.loadChatSessions('resume:101', greeting, storage);
  assert.equal(initState.sessions.length, 1);
  assert.equal(initState.activeSessionId, initState.sessions[0].id);
  assert.equal(initState.sessions[0].title, '新对话');

  // 2. 自动基于首条用户消息命名（截断 <= 20 字符）
  const longUserText = '请帮我把高并发订单系统的分布式事务亮点改写得更量化更有说服力';
  const updated = mod.upsertSessionMessages(
    'resume:101',
    initState.activeSessionId,
    [greeting, { role: 'user', content: longUserText }],
    greeting,
    storage,
  );
  assert.ok(updated.sessions[0].title.length > 0 && updated.sessions[0].title.length <= 21);
  assert.notEqual(updated.sessions[0].title, '新对话');

  // 3. 新建第二个会话并确认按 updatedAt 倒序排列
  const afterCreate = mod.createChatSession('resume:101', greeting, storage);
  assert.equal(afterCreate.sessions.length, 2);
  assert.equal(afterCreate.activeSessionId, afterCreate.sessions[0].id);

  // 4. 重命名会话（忽略空白名）
  const renamed = mod.renameChatSession('resume:101', afterCreate.activeSessionId, '  微服务深挖讨论  ', greeting, storage);
  assert.equal(renamed.sessions.find((s) => s.id === afterCreate.activeSessionId).title, '微服务深挖讨论');
  const ignoreBlank = mod.renameChatSession('resume:101', afterCreate.activeSessionId, '   ', greeting, storage);
  assert.equal(ignoreBlank.sessions.find((s) => s.id === afterCreate.activeSessionId).title, '微服务深挖讨论');

  // 5. 不同简历/项目命名空间完全隔离
  const otherResume = mod.loadChatSessions('resume:202', greeting, storage);
  assert.equal(otherResume.sessions.length, 1);
  assert.equal(otherResume.sessions[0].title, '新对话');

  // 6. 删除当前活跃会话自动回退到剩余最近会话；全部删空后自动补充默认会话
  const afterDeleteFirst = mod.deleteChatSession('resume:101', afterCreate.activeSessionId, greeting, storage);
  assert.equal(afterDeleteFirst.sessions.length, 1);
  assert.equal(afterDeleteFirst.activeSessionId, afterDeleteFirst.sessions[0].id);

  const afterDeleteAll = mod.deleteChatSession('resume:101', afterDeleteFirst.activeSessionId, greeting, storage);
  assert.equal(afterDeleteAll.sessions.length, 1);
  assert.equal(afterDeleteAll.sessions[0].title, '新对话');

  // 7. 损坏 JSON 容错
  storage.setItem(mod.storageKeyFor('resume:999'), '{not-valid-json');
  const recovered = mod.loadChatSessions('resume:999', greeting, storage);
  assert.equal(recovered.sessions.length, 1);
  assert.equal(recovered.sessions[0].messages[0].content, greeting.content);
});

// AC-4: 全站零紫/靛色类名及硬编码紫靛色值
test('AC-4: entire src/ has zero indigo/purple/violet classes and hardcoded purple/indigo hex codes', () => {
  const files = walkFiles(SRC, ['.vue', '.ts', '.css']);
  const forbiddenPatterns = [
    /\bindigo\b/i,
    /\bpurple\b/i,
    /\bviolet\b/i,
    /#4845c8/i,
    /#3631a7/i,
    /#5857db/i,
    /#bbbff9/i,
    /#8c91e7/i,
    /#656acd/i,
    /#383d89/i,
    /#dcdefd/i,
    /#e6ebff/i,
    /#323474/i,
    /#555d9b/i,
  ];
  const violations = [];
  for (const file of files) {
    const text = fs.readFileSync(file, 'utf8');
    for (const pat of forbiddenPatterns) {
      if (pat.test(text)) {
        violations.push(`${path.relative(ROOT, file)} matched ${pat}`);
      }
    }
  }
  assert.deepEqual(violations, [], `Found forbidden purple/indigo styles:\n${violations.join('\n')}`);
});

// AC-5: 替换原生日期输入与原生 details 折叠控件
test('AC-5: TodayView/JobsView use el-date-picker and App/LibraryView replace raw <details>', () => {
  const today = readSrc('views/TodayView.vue');
  const jobs = readSrc('views/JobsView.vue');
  const app = readSrc('App.vue');
  const library = readSrc('views/LibraryView.vue');

  assert.doesNotMatch(today, /<input[^>]+type="date"/i, 'TodayView should not use native input[type=date]');
  assert.match(today, /<el-date-picker/, 'TodayView should use el-date-picker');

  assert.doesNotMatch(jobs, /<input[^>]+type="datetime-local"/i, 'JobsView should not use native input[type=datetime-local]');
  assert.match(jobs, /<el-date-picker/, 'JobsView should use el-date-picker');

  assert.doesNotMatch(app, /<details\b/i, 'App.vue sidebar should not use raw <details>');
  assert.doesNotMatch(library, /<details\b/i, 'LibraryView should not use raw <details>');
});

// AC-6: projectStore CRUD、学习笔记追加与项目↔简历双向同步纯函数
test('AC-6: projectStore supports CRUD, note appending, and bidirectional resume merge without duplication', async () => {
  const modPath = path.join(SRC, 'utils/projectStore.ts');
  assert.ok(fs.existsSync(modPath), 'src/utils/projectStore.ts must exist');
  const mod = await import(pathToFileURL(modPath).href);

  const storage = createMemoryStorage();
  assert.deepEqual(mod.loadProjects(storage), []);

  const created = mod.createProject(
    {
      name: '智面 AI 桌面端',
      role: '全栈负责人',
      period: '2026.01 - 2026.12',
      techStack: 'Tauri v2 / Rust / Vue 3 / SQLite',
      projectDir: '/Users/ls/code/mianshi',
      description: '纯客户端 AI 模拟面试与简历优化工具',
      highlights: ['设计 Rust 嵌入式 SQLite + FTS5 检索链路，离线检索 P99 < 20ms'],
      businessNotes: '# 业务概览\n核心流程：简历 -> 面试 -> 复盘',
    },
    storage,
  );
  assert.ok(created.id);
  assert.equal(mod.loadProjects(storage).length, 1);

  // 追加业务学习笔记
  const noted = mod.appendProjectNote(created.id, '## 追问点\n如何保障多模型流式取消？', storage);
  assert.match(noted.businessNotes, /如何保障多模型流式取消/);

  // 转换为简历项目经历
  const exp = mod.projectToResumeExperience(noted);
  assert.equal(exp.name, '智面 AI 桌面端');
  assert.equal(exp.projectDir, '/Users/ls/code/mianshi');
  assert.equal(exp.highlights.length, 1);

  // 合并到简历内容：首次追加，二次同目录/同名更新不重复，且保留其他项目
  const baseResume = {
    basicInfo: { name: '张三', title: '', yearsOfExp: '', location: '', phone: '', email: '', website: '' },
    summary: '',
    skillGroups: [],
    workExperiences: [],
    projectExperiences: [
      {
        name: '已有旧项目',
        role: '后端',
        period: '2024',
        techStack: 'Java',
        projectDir: '/tmp/old',
        description: '旧项目',
        highlights: ['亮点1'],
      },
    ],
    educations: [],
    certifications: [],
  };

  const merged1 = mod.mergeProjectIntoResumeContent(baseResume, noted);
  assert.equal(merged1.projectExperiences.length, 2);
  assert.equal(merged1.projectExperiences[0].name, '已有旧项目');
  assert.equal(merged1.projectExperiences[1].name, '智面 AI 桌面端');

  const updatedProj = mod.updateProject(
    created.id,
    { role: '架构师', highlights: ['重构流式取消机制', '实现多会话持久化'] },
    storage,
  );
  const merged2 = mod.mergeProjectIntoResumeContent(merged1, updatedProj);
  assert.equal(merged2.projectExperiences.length, 2, 'should update in place instead of duplicating');
  assert.equal(merged2.projectExperiences[1].role, '架构师');
  assert.equal(merged2.projectExperiences[1].highlights.length, 2);

  // 关联简历 ID 记录与去重
  const linked = mod.markProjectLinkedResume(created.id, 42, storage);
  assert.deepEqual(linked.linkedResumeIds, [42]);
  const linkedAgain = mod.markProjectLinkedResume(created.id, 42, storage);
  assert.deepEqual(linkedAgain.linkedResumeIds, [42]);

  // 删除项目
  mod.deleteProject(created.id, storage);
  assert.equal(mod.loadProjects(storage).length, 0);
});

// AC-7: App.vue 集成项目文件夹工作区与主对话舞台，ProjectsView 纯对话式 AI + 同步到简历，ResumeView 支持从项目库导入
test('AC-7: App.vue mounts AssistantWorkspaceView & projects sidebar, ProjectsView provides conversational AI & resume sync, ResumeView imports from project library', () => {
  const app = readSrc('App.vue');
  assert.match(app, /新建项目/, 'App.vue should provide project folder management in sidebar');
  assert.match(app, /AssistantWorkspaceView/, 'App.vue should import and render AssistantWorkspaceView');

  const projectsPath = path.join(SRC, 'views/ProjectsView.vue');
  assert.ok(fs.existsSync(projectsPath), 'src/views/ProjectsView.vue must exist');
  const projectsVue = fs.readFileSync(projectsPath, 'utf8');
  assert.match(projectsVue, /applyProjectAiActions/, 'ProjectsView should auto-apply AI workspace document/directory actions');
  assert.match(projectsVue, /同步到简历/, 'ProjectsView should support syncing project to resume');
  assert.match(projectsVue, /<el-drawer[\s\S]*direction="ltr"/, 'ProjectsView should have left history drawer');
  assert.doesNotMatch(projectsVue, /一键扫描/, 'ProjectsView must not include one-click scan button per DEC-005');

  const resumeVue = readSrc('views/ResumeView.vue');
  assert.match(resumeVue, /从项目库导入/, 'ResumeView should support importing project from project library');
});
