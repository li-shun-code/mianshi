import { readSourceWithSubmodules as __readMod } from './_moduleReader.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const read = (rel) => __readMod(ROOT, rel);

test('T-001: Hermes-style persistent learning memory (learningState, anchor, outline & summary tags)', () => {
  const store = read('src/utils/projectStore.ts');
  assert.match(store, /export interface ProjectLearningState/);
  assert.match(store, /export interface LearningOutlineNode/);
  assert.match(store, /export interface LearningSummaryRecord/);
  assert.match(store, /export function upsertProjectLearningOutline\(/);
  assert.match(store, /export function setLearningOutlineNodeStatus\(/);
  assert.match(store, /export function addProjectLearningSummary\(/);
  assert.match(store, /export function buildLearningAnchorText\(/);

  const actions = read('src/utils/projectAiActions.ts');
  assert.match(actions, /learningOutline/);
  assert.match(actions, /learningSummary/);
  assert.match(actions, /<learning_outline\b/i);
  assert.match(actions, /<learning_summary\b/i);
});

test('T-002: Backend project_chat_workspace injects learningAnchor and visual guided-learning prompts', () => {
  const commands = read('src-tauri/src/commands.rs');
  const prompts = read('src-tauri/src/ai_core/prompts.rs');
  const backendPromptSources = `${commands}\n${prompts}`;
  assert.match(commands, /learning_anchor:\s*Option<String>/);
  assert.match(backendPromptSources, /长期学习进度锚点/);
  assert.match(backendPromptSources, /```markmap/);
  assert.match(backendPromptSources, /```echarts/);
  assert.match(backendPromptSources, /```study_steps/);
  assert.match(backendPromptSources, /```study_quiz/);
  assert.match(backendPromptSources, /<learning_outline>/);
  assert.match(backendPromptSources, /<learning_summary/);

  const tauriApi = read('src/api/tauri.ts');
  assert.match(tauriApi, /learningAnchor\?:\s*string \| null/);
  assert.match(tauriApi, /learningAnchor:\s*params\.learningAnchor \?\? null/);
});

test('T-003: Open-source interactive chart & study card components (Markmap, ECharts, InteractiveStudyBlock)', () => {
  const markmap = read('src/components/MarkmapBlock.vue');
  assert.match(markmap, /from\s+['"]markmap-lib['"]/);
  assert.match(markmap, /from\s+['"]markmap-view['"]/);
  assert.match(markmap, /fit\(/);

  const echarts = read('src/components/EchartsBlock.vue');
  assert.match(echarts, /from\s+['"]echarts['"]/);
  assert.match(echarts, /ResizeObserver/);
  assert.match(echarts, /safeChartOption\(raw\)/);
  assert.match(read("src/utils/replyVisualPolicy.ts"), /JSON\.parse\(code\)/);

  const study = read('src/components/InteractiveStudyBlock.vue');
  assert.match(study, /study_steps/);
  assert.match(study, /study_quiz/);
  assert.match(study, /answerIndex/);
});

test('T-004: MarkdownWithMermaid integrates typography, highlight.js, Markmap/ECharts/StudyBlock, and Mermaid node ask-node', () => {
  const tw = read('tailwind.config.js');
  assert.match(tw, /@tailwindcss\/typography/);

  const mmd = read('src/components/MarkdownWithMermaid.vue');
  assert.match(mmd, /highlight\.js/);
  assert.match(mmd, /MarkmapBlock/);
  assert.match(mmd, /EchartsBlock/);
  assert.match(mmd, /InteractiveStudyBlock/);
  assert.match(mmd, /fontSize/);
  assert.match(mmd, /ask-node/);
  assert.match(mmd, /study_steps/);
  assert.match(mmd, /study_quiz/);
});

test('T-005: AssistantWorkspaceView learning memory, confirm-before-write & confirmed delete_doc', () => {
  const store = read('src/utils/projectStore.ts');
  assert.match(store, /type:\s*['"]delete_doc['"]/);

  const actions = read('src/utils/projectAiActions.ts');
  assert.match(actions, /<workspace_delete\b/i);
  assert.match(actions, /delete_doc/);

  const commands = read('src-tauri/src/commands.rs');
  const prompts = read('src-tauri/src/ai_core/prompts.rs');
  const backendPromptSources = `${commands}\n${prompts}`;
  assert.match(backendPromptSources, /<workspace_delete\b/);
  assert.match(backendPromptSources, /先.*确认/);

  const ws = read('src/views/AssistantWorkspaceView.vue');
  assert.match(ws, /buildLearningAnchorText/);
  assert.match(ws, /upsertProjectLearningOutline/);
  assert.match(ws, /addProjectLearningSummary/);
  assert.match(ws, /pendingActions/);
  assert.match(ws, /confirmPendingActions/);
  assert.match(ws, /@ask-node/);
});

test('T-006: Study mode consolidates library (知识巩固), hides interview jumps, and upgrades TodayView learning overview', () => {
  const app = read('src/App.vue');
  assert.match(app, /knowledge-review/);
  assert.match(app, /QuestionHubView/);

  const practice = read('src/views/PracticeView.vue');
  assert.match(practice, /isStudyMode/);
  assert.match(practice, /v-if="!isStudyMode"/);

  const today = read('src/views/TodayView.vue');
  assert.match(today, /learningState/);
  assert.match(today, /知识巩固/);
});

test('T-007: KnowledgeView supports AI visual mindmap extraction and save-to-project-doc', () => {
  const kb = read('src/views/KnowledgeView.vue');
  assert.match(kb, /projectChatWorkspace/);
  assert.match(kb, /loadProjects/);
  assert.match(kb, /extractMindmap|generateVisualMindmap|aiMindmap/i);
  assert.match(kb, /saveToProject|saveMindmapToProject|存为项目文档/);
  assert.match(kb, /markmap/i);
});





