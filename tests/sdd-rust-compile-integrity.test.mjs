import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const SRC_TAURI = path.join(ROOT, 'src-tauri', 'src');
const COMMANDS_DIR = path.join(SRC_TAURI, 'commands');

function readText(relPath) {
  return fs.readFileSync(path.join(SRC_TAURI, relPath), 'utf8');
}

test('commands/*.rs cross-submodule references never target private items', () => {
  const files = fs
    .readdirSync(COMMANDS_DIR)
    .filter((f) => f.endsWith('.rs'))
    .sort();

  const defs = new Map();
  const contents = new Map();

  for (const file of files) {
    const text = fs.readFileSync(path.join(COMMANDS_DIR, file), 'utf8');
    contents.set(file, text);
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i++) {
      const m = lines[i].match(
        /^(pub(?:\([^)]+\))?\s+)?(?:async\s+)?(fn|struct|enum|const|static|type)\s+([A-Za-z0-9_]+)/
      );
      if (m) {
        const vis = (m[1] || 'private').trim();
        defs.set(m[3], { file, vis, kind: m[2], line: i + 1 });
      }
    }
  }

  const violations = [];
  for (const [file, text] of contents.entries()) {
    for (const [sym, info] of defs.entries()) {
      if (info.file === file) continue;
      if (info.vis !== 'private') continue;
      const re = new RegExp(`\\b${sym}\\b`);
      if (re.test(text)) {
        violations.push(`${file} references private ${info.kind} \`${sym}\` defined in ${info.file}:${info.line}`);
      }
    }
  }

  assert.deepEqual(
    violations,
    [],
    `Found cross-submodule references to private items:\n${violations.join('\n')}`
  );

  // Also ensure TextStreamDelta and its `delta` field are crate-visible for resume.rs
  const workspaceChat = contents.get('workspace_chat.rs');
  assert.match(
    workspaceChat,
    /pub\(crate\)\s+struct\s+TextStreamDelta\s*\{\s*pub\(crate\)\s+delta:\s*String,?\s*\}/,
    'TextStreamDelta and its delta field must be pub(crate) for cross-module construction in resume.rs'
  );
});

test('all StreamOptions struct literals initialize all fields or use ..Default::default()', () => {
  const aiEngine = readText('ai_engine.rs');
  const structMatch = aiEngine.match(/pub struct StreamOptions\s*\{([\s\S]*?)\n\}/);
  assert.ok(structMatch, 'StreamOptions struct definition must exist in ai_engine.rs');

  const requiredFields = [...structMatch[1].matchAll(/pub\s+([a-zA-Z0-9_]+)\s*:/g)].map((m) => m[1]);
  assert.ok(requiredFields.length >= 15, 'StreamOptions should declare expected fields');

  const filesToCheck = ['ai_engine.rs', 'commands/workspace_chat.rs'];
  const missingReport = [];

  for (const rel of filesToCheck) {
    const text = readText(rel);
    const re = /StreamOptions\s*\{/g;
    let match;
    while ((match = re.exec(text)) !== null) {
      // Find matching closing brace
      let depth = 1;
      let i = match.index + match[0].length;
      while (i < text.length && depth > 0) {
        if (text[i] === '{') depth++;
        else if (text[i] === '}') depth--;
        i++;
      }
      const body = text.slice(match.index + match[0].length, i - 1);
      if (body.includes('..Default::default()')) continue;
      const lineNum = text.slice(0, match.index).split('\n').length;
      const missing = requiredFields.filter(
        (field) => !new RegExp(`\\b${field}\\s*[,:]`).test(body)
      );
      if (missing.length > 0) {
        missingReport.push(`${rel}:${lineNum} missing fields: ${missing.join(', ')}`);
      }
    }
  }

  assert.deepEqual(
    missingReport,
    [],
    `Found incomplete StreamOptions initializers:\n${missingReport.join('\n')}`
  );
});

test('ai_core/sse.rs does not call .pointer() on serde_json::Map', () => {
  const sse = readText('ai_core/sse.rs');
  assert.doesNotMatch(
    sse,
    /\busage\.pointer\(/,
    'serde_json::Map does not implement .pointer(); use .get("prompt_tokens_details").and_then(|v| v.get("cached_tokens"))'
  );
  assert.match(
    sse,
    /usage\s*\.get\("prompt_tokens_details"\)\s*\.and_then\(\|v\|\s*v\.get\("cached_tokens"\)\)/,
    'sse.rs should read prompt_tokens_details.cached_tokens via Map::get + Value::get'
  );
});

test('no known compiler warnings in ai_engine.rs and browser_im.rs', () => {
  const aiEngine = readText('ai_engine.rs');
  assert.doesNotMatch(
    aiEngine,
    /^use crate::ai_core::web_search::\{parse_ddg_search_results,\s*run_web_search\};/m,
    'parse_ddg_search_results is test-only and should not be imported unconditionally at top level'
  );

  const browserIm = readText('commands/browser_im.rs');
  assert.doesNotMatch(
    browserIm,
    /#\[cfg\(test\)\]\s*mod tests/,
    'workspace_chat helper tests should live in commands/workspace_chat.rs rather than browser_im.rs'
  );
});
