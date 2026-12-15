import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const ROOT = path.resolve(import.meta.dirname, '..');
const SRC = path.join(ROOT, 'src');

function createMemoryStorage() {
  const map = new Map();
  return {
    getItem(k) {
      return map.has(k) ? map.get(k) : null;
    },
    setItem(k, v) {
      map.set(k, String(v));
    },
  };
}

test('Nested directories, empty dirs, atomic applyProjectAiActions & revertProjectChangeBatch', async () => {
  const store = await import(pathToFileURL(path.join(SRC, 'utils/projectStore.ts')).href);
  const storage = createMemoryStorage();

  const proj = store.createProject({ name: '云管平台' }, storage);
  assert.equal(proj.docs.length, 1);

  // 1. Direct AI batch: create nested dir + create 2 docs + update same-path doc -> snapshot
  const res1 = store.applyProjectAiActions(
    proj.id,
    [
      { type: 'create_dir', path: '核心架构/订单域' },
      { type: 'create_dir', path: '核心架构/空目录' },
      { type: 'create_doc', path: '核心架构/订单域/支付链路', content: '# 支付链路 v1' },
      { type: 'create_doc', path: '核心架构/订单域/支付链路', content: '# 支付链路 v2' },
    ],
    storage,
  );
  assert.ok(res1, 'applyProjectAiActions must return project and batch');
  assert.ok(res1.project.directories.includes('核心架构'));
  assert.ok(res1.project.directories.includes('核心架构/订单域'));
  assert.ok(res1.project.directories.includes('核心架构/空目录'));

  // Same-path create_doc updates in place without creating duplicates
  const payDocs = res1.project.docs.filter((d) => d.title === '支付链路');
  assert.equal(payDocs.length, 1);
  assert.equal(payDocs[0].group, '核心架构/订单域');
  assert.equal(payDocs[0].content, '# 支付链路 v2');
  assert.equal(payDocs[0].snapshots.length, 1);
  assert.equal(payDocs[0].snapshots[0].content, '# 支付链路 v1');

  // 2. Atomic revert restores exact pre-batch state
  const reverted = store.revertProjectChangeBatch(proj.id, res1.batch, storage);
  assert.equal(reverted.docs.length, 1);
  assert.equal(reverted.directories.length, 0);
});

test('projectAiActions parses zero-escape XML tags with Mermaid quotes, JSON fallback, and streaming folding', async () => {
  const actionsMod = await import(pathToFileURL(path.join(SRC, 'utils/projectAiActions.ts')).href);

  // 1. XML tags with Mermaid quotes & code fences (zero JSON escaping needed)
  const xmlReply = [
    '已直接为你创建裸金属目录并沉淀架构与流程图。',
    '',
    '<workspace_dir path="核心业务/裸金属" />',
    '<workspace_doc action="create" path="核心业务/裸金属/纳管流程">',
    '# 裸金属纳管流程',
    '```mermaid',
    'flowchart TD',
    '  A["用户发起纳管"] --> B["IPMI 校验"]',
    '```',
    '</workspace_doc>',
    '<workspace_doc action="append" path="项目总览">',
    '## 补充说明',
    '已拆分子文档。',
    '</workspace_doc>',
  ].join('\n');

  const parsedXml = actionsMod.parseWorkspaceReply(xmlReply);
  assert.equal(parsedXml.hasActionBlock, true);
  assert.equal(parsedXml.actions.length, 3);
  assert.equal(parsedXml.actions[0].type, 'create_dir');
  assert.equal(parsedXml.actions[1].type, 'create_doc');
  assert.match(parsedXml.actions[1].content, /A\["用户发起纳管"\]/);
  assert.equal(parsedXml.actions[2].type, 'append_doc');
  assert.equal(parsedXml.displayMarkdown, '已直接为你创建裸金属目录并沉淀架构与流程图。');

  // 2. Streaming folding hides unclosed <workspace_doc>
  const partialXml = '正在为你整理...\n<workspace_dir path="核心业务/裸金属" />\n<workspace_doc action="create" path="核心业务/裸金属/纳管流程">\n# 标题';
  const streamXml = actionsMod.splitStreamingWorkspaceReply(partialXml);
  assert.equal(streamXml.inActionBlock, true);
  assert.equal(streamXml.visibleMarkdown, '正在为你整理...');
  assert.ok(streamXml.liveHints.some((h) => h.includes('核心业务/裸金属')));

  // 3. Loose JSON repair (unescaped newlines + trailing comma)
  const looseJsonReply = '已整理：\n<workspace_actions>\n[{"type":"create_doc","path":"订单/流程","content":"第一行\n第二行",},]\n</workspace_actions>';
  const parsedLoose = actionsMod.parseWorkspaceReply(looseJsonReply);
  assert.equal(parsedLoose.actions.length, 1);
  assert.equal(parsedLoose.actions[0].content, '第一行\n第二行');
});

test('chatContextCompactor estimates tokens, triggers auto-compact, and builds local summary', async () => {
  const compactor = await import(pathToFileURL(path.join(SRC, 'utils/chatContextCompactor.ts')).href);

  const msgs = [{ role: 'assistant', content: '欢迎' }];
  for (let i = 0; i < 16; i++) {
    msgs.push({ role: 'user', content: `这是第 ${i} 轮关于分布式事务和裸金属调度的详细讨论内容`.repeat(20) });
    msgs.push({ role: 'assistant', content: `这是第 ${i} 轮架构解答与结论汇总`.repeat(20) });
  }

  const usage = compactor.computeContextUsage({ messages: msgs, compactedCount: 0 });
  assert.ok(usage.usedTokens > 0);
  assert.equal(usage.shouldAutoCompact, true);

  const summary = compactor.buildLocalCompactionSummary('', msgs.slice(1, 10));
  assert.match(summary, /历史对话要点/);
});

test('GLOSSARY.md and ADRs exist and backend registers project_chat_workspace & compact_project_chat', () => {
  assert.ok(fs.existsSync(path.join(ROOT, 'GLOSSARY.md')));
  assert.ok(fs.existsSync(path.join(ROOT, 'docs/adr/0001-provider-agnostic-doc-actions.md')));
  assert.ok(fs.existsSync(path.join(ROOT, 'docs/adr/0002-local-project-docs-readonly-source.md')));

  const libRs = fs.readFileSync(path.join(ROOT, 'src-tauri/src/lib.rs'), 'utf8');
  assert.match(libRs, /commands::project_chat_workspace/);
  assert.match(libRs, /commands::compact_project_chat/);
});
