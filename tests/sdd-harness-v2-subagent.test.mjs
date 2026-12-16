import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = '/Users/ls/code/mianshi';
const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');

test('T-004 (AC-6, AC-8): ai_core/sse.rs, web_search.rs, subagent.rs are extracted and exported in ai_core/mod.rs', () => {
  const modRs = read('src-tauri/src/ai_core/mod.rs');
  for (const sub of ['sse', 'web_search', 'subagent']) {
    assert.match(modRs, new RegExp(`pub\\s+mod\\s+${sub};`), `ai_core/mod.rs must export ${sub}`);
  }

  const sseRs = read('src-tauri/src/ai_core/sse.rs');
  assert.match(sseRs, /pub\s+fn\s+parse_sse_delta|pub\s+fn\s+extract_sse_data_lines/, 'sse.rs must expose SSE parsing helpers');

  const webRs = read('src-tauri/src/ai_core/web_search.rs');
  assert.match(webRs, /pub\s+async\s+fn\s+run_web_search/, 'web_search.rs must expose run_web_search');

  const subagentRs = read('src-tauri/src/ai_core/subagent.rs');
  assert.match(subagentRs, /pub\s+const\s+MAX_CONCURRENT_SUBAGENTS/, 'subagent.rs must cap concurrent subagents');
  assert.match(subagentRs, /explorer/, 'subagent.rs must support explorer role');
  assert.match(subagentRs, /reviewer/, 'subagent.rs must support reviewer role');
  assert.match(subagentRs, /auditor/, 'subagent.rs must support auditor role');
  assert.match(subagentRs, /\.agents/, 'subagent.rs must discover custom .agents/agents/*.md profiles');
  assert.match(subagentRs, /pub\s+fn\s+resolve_subagent_role_prompt\s*\(/, 'subagent.rs must expose resolve_subagent_role_prompt');
  assert.match(subagentRs, /#\[cfg\(test\)\]/, 'subagent.rs must include Rust unit tests');
});
