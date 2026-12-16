import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import ts from 'typescript';

const ROOT = process.cwd();
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

function loadTsModule(relPath) {
  const absPath = path.join(ROOT, relPath);
  const source = fs.readFileSync(absPath, 'utf8');
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: {
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
      esModuleInterop: true,
    },
    fileName: absPath,
  });
  const mod = { exports: {} };
  const fn = new Function('exports', 'require', 'module', '__filename', '__dirname', outputText);
  fn(mod.exports, () => ({}), mod, absPath, path.dirname(absPath));
  return mod.exports;
}

test('T-003 / AC-5: MultiEngineTeamModal uses responsive width and scrollable max-height for 1024x680 viewport', () => {
  const vue = read('src/components/MultiEngineTeamModal.vue');
  assert.match(
    vue,
    /width="min\([^"]*vw\)"/,
    'MultiEngineTeamModal must use responsive min(..., ...vw) width',
  );
  assert.match(
    vue,
    /max-h-\[6[0-8]vh\][^"]*overflow-y-auto/,
    'MultiEngineTeamModal body must be height-constrained with overflow-y-auto to fit 680px viewport',
  );
});

test('T-003 / AC-5: OfficeStudioModal uses responsive width instead of fixed 1020px and constrains inner height', () => {
  const vue = read('src/components/OfficeStudioModal.vue');
  assert.equal(
    vue.includes('width="1020px"'),
    false,
    'OfficeStudioModal must not hardcode fixed width="1020px"',
  );
  assert.match(
    vue,
    /width="min\([^"]*vw\)"/,
    'OfficeStudioModal must use responsive min(..., ...vw) width',
  );
  assert.match(
    vue,
    /max-h-\[7[0-6]vh\][^"]*overflow-y-auto/,
    'OfficeStudioModal must constrain inner container height with overflow-y-auto for 680px viewport',
  );
});

test('T-003 / AC-5: parseOfficeBuffer gracefully parses readable PDF text in web mode without ZIP corruption error', async () => {
  const engine = loadTsModule('src/utils/officeSuiteEngine.ts');
  const samplePdf = [
    '%PDF-1.4',
    '1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj',
    '2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj',
    '3 0 obj << /Type /Page /Parent 2 0 R /Contents 4 0 R >> endobj',
    '4 0 obj << /Length 64 >>',
    'stream',
    'BT /F1 12 Tf 72 720 Td (DevNote Studio Web PDF Report) Tj ET',
    'endstream',
    'endobj',
    '%%EOF',
  ].join('\n');

  const bytes = new TextEncoder().encode(samplePdf);
  const parsed = await engine.parseOfficeBuffer('report.pdf', bytes);
  assert.equal(parsed.format, 'pdf');
  assert.ok(
    parsed.markdown.includes('DevNote Studio Web PDF Report') ||
      parsed.plainText.includes('DevNote Studio Web PDF Report'),
    'parseOfficeBuffer should extract readable PDF text operators',
  );
});

test('T-003 / AC-5: parseOfficeBuffer handles scanned/encrypted PDF gracefully without throwing ZIP error', async () => {
  const engine = loadTsModule('src/utils/officeSuiteEngine.ts');
  const scannedPdf = '%PDF-1.4\n1 0 obj << /Length 8 >>\nstream\n\x00\x01\x02\x03\nendstream\nendobj\n%%EOF';
  const bytes = new TextEncoder().encode(scannedPdf);

  const parsed = await engine.parseOfficeBuffer('scanned.pdf', bytes);
  assert.equal(parsed.format, 'pdf');
  assert.match(
    parsed.plainText + '\n' + parsed.markdown,
    /桌面端|Tauri|扫描|文本/,
    'scanned PDF should return clear non-crash guidance instead of ZIP error',
  );
});
