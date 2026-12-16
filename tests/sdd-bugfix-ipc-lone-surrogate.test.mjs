import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');
const require = createRequire(import.meta.url);
const ts = require('typescript');

function loadTsModule(relPath) {
  const absPath = path.join(repoRoot, relPath);
  const source = fs.readFileSync(absPath, 'utf8');
  const transpiled = ts.transpileModule(source, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
    },
    fileName: absPath,
  }).outputText;

  const mod = { exports: {} };
  const localRequire = (spec) => {
    if (spec.startsWith('./') || spec.startsWith('../')) {
      const resolvedBase = path.resolve(path.dirname(absPath), spec);
      const candidates = [resolvedBase, `${resolvedBase}.ts`, `${resolvedBase}.js`];
      for (const c of candidates) {
        if (fs.existsSync(c) && fs.statSync(c).isFile()) {
          return loadTsModule(path.relative(repoRoot, c));
        }
      }
    }
    return require(spec);
  };

  const fn = new Function('require', 'module', 'exports', transpiled);
  fn(localRequire, mod, mod.exports);
  return mod.exports;
}

/**
 * Checks whether a JSON-serialized string contains any unpaired UTF-16 surrogate
 * escape (which causes Rust serde_json / Tauri v2 IPC to fail with
 * "unexpected end of hex escape" or "lone leading surrogate in hex escape").
 */
function hasUnpairedSurrogateEscape(jsonText) {
  // Valid pair: \ud800..\udbff immediately followed by \udc00..\udfff
  const stripped = jsonText.replace(/\\u[dD][89abAB][0-9a-fA-F]{2}\\u[dD][c-fC-F][0-9a-fA-F]{2}/g, '');
  return /\\u[dD][89a-fA-F][0-9a-fA-F]{2}/.test(stripped);
}

test('buildSkillCatalogPrompt does not split emoji surrogate pairs at 80-unit boundary', () => {
  const { buildSkillCatalogPrompt } = loadTsModule('src/utils/skillStore.ts');
  // 79 ASCII chars + 🚀 (2 UTF-16 code units: index 79 = 0xD83D, index 80 = 0xDE80)
  const descWithEmojiAtBoundary = `${'a'.repeat(79)}🚀后续说明`;
  const prompt = buildSkillCatalogPrompt([
    {
      slug: 'emoji-skill',
      name: '测试技能',
      description: descWithEmojiAtBoundary,
      instructions: 'do stuff',
      enabled: true,
    },
  ]);

  assert.equal(prompt.isWellFormed(), true, 'prompt must not contain lone UTF-16 surrogates');
  const json = JSON.stringify({ userMessage: prompt });
  assert.equal(
    hasUnpairedSurrogateEscape(json),
    false,
    `JSON payload must not contain unpaired surrogate hex escape: ${json}`,
  );
});

test('sanitizeMemoryContent does not split emoji surrogate pairs at maxChars boundary', () => {
  const { sanitizeMemoryContent } = loadTsModule('src/utils/hermesMemoryStore.ts');
  const raw = `${'x'.repeat(19)}🔥超长记忆内容`;
  const cleaned = sanitizeMemoryContent(raw, 20);
  assert.equal(cleaned.isWellFormed(), true);
  assert.equal(hasUnpairedSurrogateEscape(JSON.stringify({ mem: cleaned })), false);
});

test('truncateToolOutput does not split emoji surrogate pairs at head/tail boundaries', () => {
  const { truncateToolOutput } = loadTsModule('src/utils/promptCacheOptimizer.ts');
  // maxChars = 100 -> headLen = 65, tailLen = 25
  const raw = `${'a'.repeat(64)}🚀${'b'.repeat(50)}🔥${'c'.repeat(24)}`;
  const truncated = truncateToolOutput(raw, 100);
  assert.equal(truncated.isWellFormed(), true);
  assert.equal(hasUnpairedSurrogateEscape(JSON.stringify({ out: truncated })), false);
});

test('sanitizeForIpc repairs pre-existing lone high/low surrogates in nested Tauri IPC args', () => {
  const { sanitizeForIpc, sanitizeLoneSurrogates, safeSliceUnicode } = loadTsModule(
    'src/utils/unicodeSanitizer.ts',
  );
  const brokenHigh = `prefix${'\uD83D'}\nsuffix`;
  const brokenLow = `head${'\uDE80'}tail`;
  const validEmoji = '正常🚀表情';

  assert.equal(sanitizeLoneSurrogates(validEmoji), validEmoji);
  assert.equal(sanitizeLoneSurrogates(brokenHigh).isWellFormed(), true);
  assert.equal(sanitizeLoneSurrogates(brokenLow).isWellFormed(), true);
  assert.equal(safeSliceUnicode('ab🚀cd', 3), 'ab');
  assert.equal(safeSliceUnicode('ab🚀cd', 4), 'ab🚀');

  const payload = sanitizeForIpc({
    userMessage: brokenHigh,
    history: [{ role: 'user', content: brokenLow }],
    nested: { ok: validEmoji, count: 42, flag: true, nil: null },
  });

  const serialized = JSON.stringify(payload);
  assert.equal(hasUnpairedSurrogateEscape(serialized), false);
  assert.equal(payload.nested.ok, validEmoji);
  assert.equal(payload.nested.count, 42);
  assert.equal(payload.nested.flag, true);
  assert.equal(payload.nested.nil, null);
});

test('src/api/tauri.ts sanitizes invoke args before calling tauriInvoke and fetch', () => {
  const tauriTs = fs.readFileSync(path.join(repoRoot, 'src/api/tauri.ts'), 'utf8');
  assert.match(tauriTs, /sanitizeForIpc/, 'tauri.ts must import and apply sanitizeForIpc');
  assert.match(
    tauriTs,
    /tauriInvoke<T>\(cmd,\s*safeArgs/,
    'tauriInvoke must receive sanitized args to protect Tauri v2 serde_json IPC',
  );
});
