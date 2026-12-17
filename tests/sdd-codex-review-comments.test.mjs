import test from 'node:test';
import assert from 'node:assert/strict';

test('AC-4: parseNumberedDiff computes accurate old/new line numbers and classifies diff lines', async () => {
  const mod = await import('../src/utils/codexReviewComments.ts');
  assert.equal(typeof mod.parseNumberedDiff, 'function');

  const sampleDiff = [
    'diff --git a/src/demo.ts b/src/demo.ts',
    '--- a/src/demo.ts',
    '+++ b/src/demo.ts',
    '@@ -10,4 +10,5 @@ export function demo() {',
    ' const a = 1;',
    '-const b = 0;',
    '+const b = Number(input);',
    '+if (Number.isNaN(b)) return 0;',
    ' return a + b;',
  ].join('\n');

  const lines = mod.parseNumberedDiff(sampleDiff);
  const delLine = lines.find((l) => l.type === 'del');
  const addLines = lines.filter((l) => l.type === 'add');
  const ctxLines = lines.filter((l) => l.type === 'ctx');

  assert.equal(ctxLines[0].oldLine, 10);
  assert.equal(ctxLines[0].newLine, 10);
  assert.equal(delLine.oldLine, 11);
  assert.equal(delLine.newLine, null);
  assert.equal(addLines.length, 2);
  assert.equal(addLines[0].oldLine, null);
  assert.equal(addLines[0].newLine, 11);
  assert.equal(addLines[1].newLine, 12);
  assert.equal(ctxLines[1].oldLine, 12);
  assert.equal(ctxLines[1].newLine, 13);
});

test('AC-4: buildInlineReviewPrompt produces structured file+line AI fix instructions', async () => {
  const mod = await import('../src/utils/codexReviewComments.ts');
  assert.equal(typeof mod.buildInlineReviewPrompt, 'function');

  const prompt = mod.buildInlineReviewPrompt(
    [
      {
        id: 'c1',
        filePath: 'src/demo.ts',
        lineNumber: 11,
        lineSide: 'new',
        lineContent: '+const b = Number(input);',
        comment: '这里不要吃掉 0，保留空字符串与数字 0 的区分',
        createdAt: '2026-12-17T01:40:00Z',
      },
      {
        id: 'c2',
        filePath: 'src/app.ts',
        lineNumber: 42,
        lineSide: 'old',
        lineContent: '-oldCall();',
        comment: '确认移除后不会破坏旧调用方',
        createdAt: '2026-12-17T01:41:00Z',
      },
    ],
    'feat/codex-ui',
  );

  assert.match(prompt, /feat\/codex-ui/);
  assert.match(prompt, /src\/demo\.ts:11/);
  assert.match(prompt, /保留空字符串与数字 0 的区分/);
  assert.match(prompt, /src\/app\.ts:42/);
  assert.match(prompt, /确认移除后不会破坏旧调用方/);
});
