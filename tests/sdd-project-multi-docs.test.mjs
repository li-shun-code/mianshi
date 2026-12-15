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

// AC-1: 新建项目默认无分组目录，顶层为 1 篇「项目总览」；旧 businessNotes 无损迁移
test('AC-1: new project initializes with top-level 项目总览 (no default group) and migrates legacy businessNotes', async () => {
  const mod = await import(pathToFileURL(path.join(SRC, 'utils/projectStore.ts')).href);
  const storage = createMemoryStorage();

  const created = mod.createProject({ name: '订单中台' }, storage);
  assert.ok(Array.isArray(created.docs), 'project.docs must be an array');
  assert.equal(created.docs.length, 1);
  assert.equal(created.docs[0].title, '项目总览');
  assert.equal(created.docs[0].group, '');
  assert.equal(created.activeDocId, created.docs[0].id);
  assert.deepEqual(mod.listProjectDocGroups(created), []);

  // 模拟老版本仅含 businessNotes 无 docs 字段的历史数据
  storage.setItem(
    mod.PROJECTS_STORAGE_KEY,
    JSON.stringify([
      {
        id: 'legacy_1',
        name: '老项目',
        role: '后端',
        period: '2025',
        techStack: 'Java',
        projectDir: '',
        description: '旧项目描述',
        highlights: ['亮点A'],
        businessNotes: '# 既有业务说明\n下单 -> 扣库存 -> 支付',
        linkedResumeIds: [],
        createdAt: '2026-01-01T00:00:00Z',
        updatedAt: '2026-01-01T00:00:00Z',
      },
    ]),
  );
  const migrated = mod.loadProjects(storage)[0];
  assert.equal(migrated.docs.length, 1);
  assert.equal(migrated.docs[0].title, '项目总览');
  assert.equal(migrated.docs[0].group, '');
  assert.match(migrated.docs[0].content, /下单 -> 扣库存 -> 支付/);
});

// AC-2: 多文档与自定义分组 CRUD、重命名分组、删除回退兜底与 Markdown 汇总导出
test('AC-2: projectStore supports multi-doc & custom group CRUD, group rename, delete fallback, and Markdown export', async () => {
  const mod = await import(pathToFileURL(path.join(SRC, 'utils/projectStore.ts')).href);
  const storage = createMemoryStorage();

  const proj = mod.createProject({ name: '电商系统', techStack: 'Spring Boot / MySQL' }, storage);
  const overviewId = proj.docs[0].id;

  // 在自定义业务分组下新建两篇文档
  const afterDoc1 = mod.createProjectDoc(proj.id, '下单流程图', '```mermaid\nflowchart TD\nA-->B\n```', '订单业务', storage);
  assert.equal(afterDoc1.docs.length, 2);
  const orderFlowDoc = afterDoc1.docs.find((d) => d.title === '下单流程图');
  assert.ok(orderFlowDoc);
  assert.equal(orderFlowDoc.group, '订单业务');
  assert.equal(afterDoc1.activeDocId, orderFlowDoc.id);

  const afterDoc2 = mod.createProjectDoc(proj.id, '订单表结构', '```mermaid\nerDiagram\nORDER ||--o{ ORDER_ITEM : has\n```', '订单业务', storage);
  assert.deepEqual(mod.listProjectDocGroups(afterDoc2), ['订单业务']);

  // 追加内容到指定文档
  const afterAppend = mod.appendToProjectDoc(proj.id, overviewId, '## 系统背景\n核心交易链路', storage);
  assert.match(afterAppend.docs.find((d) => d.id === overviewId).content, /核心交易链路/);

  // 修改文档标题与分组
  const afterUpdate = mod.updateProjectDoc(proj.id, orderFlowDoc.id, { title: '核心下单链路', group: '交易链路' }, storage);
  assert.equal(afterUpdate.docs.find((d) => d.id === orderFlowDoc.id).title, '核心下单链路');
  assert.deepEqual(mod.listProjectDocGroups(afterUpdate), ['交易链路', '订单业务']);

  // 重命名分组
  const afterRenameGroup = mod.renameProjectDocGroup(proj.id, '订单业务', '订单中心', storage);
  assert.deepEqual(mod.listProjectDocGroups(afterRenameGroup), ['交易链路', '订单中心']);

  // 导出整项目 Markdown（含顶层 + 分组）
  const md = mod.exportProjectDocsToMarkdown(afterRenameGroup);
  assert.match(md, /# 电商系统/);
  assert.match(md, /项目总览/);
  assert.match(md, /交易链路/);
  assert.match(md, /订单中心/);
  assert.match(md, /erDiagram/);

  // 删除所有文档后自动兜底保留 1 篇顶层「项目总览」
  let cur = afterRenameGroup;
  for (const d of [...cur.docs]) {
    cur = mod.deleteProjectDoc(proj.id, d.id, storage);
  }
  assert.equal(cur.docs.length, 1);
  assert.equal(cur.docs[0].title, '项目总览');
  assert.equal(cur.docs[0].group, '');
  assert.equal(cur.activeDocId, cur.docs[0].id);
});

// AC-3: 安装 mermaid 依赖并封装 MarkdownWithMermaid.vue（支持放大查看与下载 SVG）
test('AC-3: mermaid dependency and MarkdownWithMermaid component exist with zoom & SVG download', () => {
  const pkg = JSON.parse(readFile('package.json'));
  assert.ok(pkg.dependencies && pkg.dependencies.mermaid, 'package.json dependencies must include mermaid');

  const compPath = path.join(SRC, 'components/MarkdownWithMermaid.vue');
  assert.ok(fs.existsSync(compPath), 'src/components/MarkdownWithMermaid.vue must exist');
  const comp = fs.readFileSync(compPath, 'utf8');
  assert.match(comp, /mermaid/i);
  assert.match(comp, /放大查看/);
  assert.match(comp, /下载 SVG/);
});

// AC-4: ProjectsView 集成多文档自定义分组、搜索、Mermaid 渲染、模板插入、导出 Markdown 与另存为新文档
test('AC-4: ProjectsView integrates top-level overview, custom groups, Mermaid rendering, templates, export, and save-as-new-doc', () => {
  const vue = readFile('src/views/ProjectsView.vue');
  assert.match(vue, /MarkdownWithMermaid/, 'ProjectsView must use MarkdownWithMermaid');
  assert.match(vue, /导出 Markdown/, 'ProjectsView must provide 导出 Markdown button');
  assert.match(vue, /applyProjectAiActions/, 'ProjectsView must auto-apply AI workspace actions');
  assert.match(vue, /handleRevertChangeBatch/, 'ProjectsView must support reverting AI change batch');
  assert.match(vue, /插入流程图模板/, 'ProjectsView must provide flowchart template button');
  assert.match(vue, /插入业务表 ER 图模板/, 'ProjectsView must provide ER diagram template button');
  assert.doesNotMatch(vue, /一键扫描/, 'ProjectsView must still not have one-click scan button');
});

// AC-5: App.vue 支持左侧菜单栏一键收缩与持久化
test('AC-5: App.vue supports collapsible sidebar with localStorage persistence and tooltips', () => {
  const app = readFile('src/App.vue');
  assert.match(app, /sidebarCollapsed/, 'App.vue must track sidebarCollapsed state');
  assert.match(app, /mianshi\.sidebar\.collapsed/, 'App.vue must persist sidebar collapse state');
  assert.match(app, /el-tooltip/, 'App.vue must use el-tooltip for collapsed nav items');
});
