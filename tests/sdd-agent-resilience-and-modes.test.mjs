import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('T-001: ai_engine.rs supports OpenAiSseAccumulator and length auto-continuation', () => {
  const rs = read('src-tauri/src/ai_engine.rs');
  assert.match(rs, /struct OpenAiSseAccumulator/);
  assert.match(rs, /fn feed_line(?:<[^>]+>)?\(/);
  assert.match(rs, /fn into_tool_calls\(/);
  assert.match(rs, /const MAX_CONTINUE_ROUNDS:\s*usize\s*=\s*3/);
  assert.match(rs, /fn build_length_continuation_messages\(/);
  assert.match(rs, /finish_reason\.as_deref\(\)\s*==\s*Some\("length"\)/);
});

test('T-002: ai_engine.rs supports 32-round streaming tool loop, history trimming, and isolated delegate_subagent', () => {
  const rs = read('src-tauri/src/ai_engine.rs');
  assert.match(rs, /const MAX_AGENT_ROUNDS:\s*usize\s*=\s*32/);
  assert.match(rs, /const MAX_SUBAGENT_ROUNDS:\s*usize\s*=\s*12/);
  assert.match(rs, /const TOOL_HISTORY_CHAR_BUDGET:\s*usize\s*=\s*48_000/);
  assert.match(rs, /fn trim_tool_history_in_place\(/);
  assert.match(rs, /fn openai_workspace_tools_schema\(include_subagent:\s*bool\)/);
  assert.match(rs, /"delegate_subagent"/);
  assert.match(rs, /Semaphore::new\(3\)/);
  assert.match(rs, /subagent:/);
  assert.match(rs, /subagent_done:/);
  assert.match(rs, /continue:/);

  const cmdRs = read('src-tauri/src/commands.rs');
  assert.match(cmdRs, /delegate_subagent/);
});

test('T-003: ToolActivityTimeline.vue visualizes subagent delegation and auto-continue steps', () => {
  const vue = read('src/components/ToolActivityTimeline.vue');
  assert.match(vue, /head === 'subagent'/);
  assert.match(vue, /head === 'subagent_done'/);
  assert.match(vue, /head === 'subagent_error'/);
  assert.match(vue, /head === 'continue'/);
  assert.match(vue, /委派子 Agent/);
  assert.match(vue, /自动续写/);
});

test('T-004: MarkdownWithMermaid.vue collapses tall code blocks, Mermaid diagrams, and tables', () => {
  const vue = read('src/components/MarkdownWithMermaid.vue');
  assert.match(vue, /mmd-collapsible-pre/);
  assert.match(vue, /mmd-collapsible-table/);
  assert.match(vue, /expandedMermaidKeys/);
  assert.match(vue, /展开全部|展开完整图表/);
  assert.match(vue, /收起/);
});

test('T-005: CollapsibleAiMessage.vue collapses long completed AI replies in AssistantWorkspaceView and ResumeView', () => {
  const comp = read('src/components/CollapsibleAiMessage.vue');
  assert.match(comp, /480/);
  assert.match(comp, /460/);
  assert.match(comp, /streaming/);
  assert.match(comp, /展开完整回复/);
  assert.match(comp, /收起/);

  const workspace = read('src/views/AssistantWorkspaceView.vue');
  assert.match(workspace, /CollapsibleAiMessage/);

  const resume = read('src/views/ResumeView.vue');
  assert.match(resume, /CollapsibleAiMessage/);
});

test('T-006: Study/Interview dual mode hides interview menus and de-interviews PracticeView & TodayView', () => {
  const store = read('src/utils/stealthStore.ts');
  assert.match(store, /'study'\s*\|\s*'interview'/);
  assert.match(store, /devnote\.app\.mode/);
  assert.match(store, /isStudyMode/);
  assert.match(store, /setAppMode/);

  const app = read('src/App.vue');
  assert.match(app, /AssistantWorkspaceView/);
  assert.match(app, /usePluginStore/);

  const settings = read('src/components/SettingsModal.vue');
  assert.match(settings, /使用模式/);
  assert.match(settings, /学习模式/);
  assert.match(settings, /面试模式/);

  const practice = read('src/views/PracticeView.vue');
  assert.match(practice, /isStudyMode/);

  const today = read('src/views/TodayView.vue');
  assert.match(today, /isStudyMode/);
});
