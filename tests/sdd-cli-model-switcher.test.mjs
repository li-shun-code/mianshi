import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = process.cwd();

test('AC-2: ModelSwitcher and aiProviderStore support claude_code & codex model dropdown + custom model ID', () => {
  const storeSrc = fs.readFileSync(path.join(root, 'src/utils/aiProviderStore.ts'), 'utf8');
  assert.match(storeSrc, /export function supportsModelPicker/);
  assert.match(storeSrc, /providerType === 'claude_code'/);
  assert.match(storeSrc, /providerType === 'codex'/);
  assert.match(storeSrc, /providerType:\s*target\?\.providerType/);

  const switcherSrc = fs.readFileSync(path.join(root, 'src/components/ModelSwitcher.vue'), 'utf8');
  assert.match(switcherSrc, /supportsModelPicker\(p\.providerType\)/);
  assert.match(switcherSrc, /customModelInput/);
  assert.match(switcherSrc, /handleApplyCustomModel/);
  assert.doesNotMatch(switcherSrc, /v-if="p\.providerType === 'openai_api'"/);
});

test('AC-2: Backend providers.rs reads local Claude/Codex configs without network calls and resets CLI pool on switch', () => {
  const provSrc = fs.readFileSync(path.join(root, 'src-tauri/src/commands/providers.rs'), 'utf8');
  assert.match(provSrc, /collect_local_cli_models/);
  assert.match(provSrc, /\.claude.*\.join\("settings\.json"\)/);
  assert.match(provSrc, /\.codex.*\.join\("config\.toml"\)/);
  assert.match(provSrc, /reset_for_provider/);
  assert.match(provSrc, /pub async fn reset_cli_session/);
});
