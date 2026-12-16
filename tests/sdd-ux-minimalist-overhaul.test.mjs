import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(process.cwd());
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

function walkFiles(dir, exts, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walkFiles(full, exts, out);
    } else if (exts.some((ext) => entry.name.endsWith(ext))) {
      out.push(full);
    }
  }
  return out;
}

test('CommandPaletteModal.vue 提供 Cmd+K 模糊搜索与键盘导航', () => {
  const src = read('src/components/CommandPaletteModal.vue');
  assert.match(src, /ArrowDown/);
  assert.match(src, /ArrowUp/);
  assert.match(src, /Enter/);
  assert.match(src, /Escape/);
  assert.match(src, /快捷操作/);
  assert.match(src, /项目/);
  assert.match(src, /对话/);
  assert.match(src, /工具箱/);
});

test('App.vue 完成侧边栏瘦身、Cmd+K 全局快捷键与移动端竖屏抽屉', () => {
  const src = read('src/App.vue');
  assert.match(src, /CommandPaletteModal/);
  assert.match(src, /handleGlobalKeydown/);
  assert.match(src, /mobileSidebarOpen/);
  assert.doesNotMatch(src, /工具箱与扩展/);
  assert.match(src, /aria-label="项目与对话"/);
  assert.match(src, /aria-current/);
  assert.match(src, /toggle-mobile-sidebar/);
  assert.match(src, /open-settings/);
  assert.doesNotMatch(src, /backdrop-blur/);
});

test('AssistantWorkspaceView.vue 完成极简顶栏收纳、首屏模型引导与输入框自适应', () => {
  const src = read('src/views/AssistantWorkspaceView.vue');
  assert.doesNotMatch(src, /工作台工具/);
  assert.match(src, /aria-label="查看工作区改动"/);
  assert.match(src, /尚未配置 AI 模型/);
  assert.match(src, /去配置模型/);
  assert.match(src, /autoResizeTextarea/);
  assert.match(src, /toggle-mobile-sidebar/);
  assert.match(src, /⌘K/);
  assert.doesNotMatch(src, /backdrop-blur/);
});

test('全局前端源码严格遵守零毛玻璃、零紫色系与零原生弹窗规范', () => {
  const files = walkFiles(path.join(ROOT, 'src'), ['.vue', '.ts', '.css']);
  for (const file of files) {
    const rel = path.relative(ROOT, file);
    const content = fs.readFileSync(file, 'utf8');
    assert.doesNotMatch(content, /backdrop-blur/, `${rel} 不应包含毛玻璃样式 backdrop-blur`);
    assert.doesNotMatch(
      content,
      /\b(?:bg|text|border|ring|from|to|via)-(?:purple|indigo|violet)-\d+\b/,
      `${rel} 不应包含紫色系 Tailwind 类`,
    );
    assert.doesNotMatch(
      content,
      /\bwindow\.(?:alert|confirm|prompt)\s*\(/,
      `${rel} 不应调用原生弹窗`,
    );
  }
});
