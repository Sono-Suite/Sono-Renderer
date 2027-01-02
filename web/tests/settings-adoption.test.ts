import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const webRoot = resolve(import.meta.dirname, '..');
const read = (rel: string) => readFileSync(resolve(webRoot, rel), 'utf8');
const pagePath = 'src/routes/(site)/_site/renderer/+page.svelte';
const panelPath = 'src/lib/components/ExperimentsPanel.svelte';
const desktopPath = 'src/lib/components/DesktopRenderer.svelte';

test('browser renderer page adopts canonical settings schema for defaults and restore validation', () => {
  const src = read(pagePath);
  assert.match(src, /import \{ defaultSettingValue, validateSettingValue \} from '\$lib\/renderer\/settings-schema';/);
  for (const id of ['width', 'height', 'fps', 'backend', 'exportHardware', 'videoCrf', 'aspectMode', 'replayTouchEnabled']) {
    assert.match(src, new RegExp(`defaultSettingValue[<(][^)]*\\)?\\('${id}'\\)`), `page must read ${id} default from schema`);
  }
  for (const id of ['width', 'height', 'fps', 'backend', 'exportHardware', 'videoCrf']) {
    assert.match(src, new RegExp(`validateSettingValue\\('${id}'`), `page must validate restored ${id} via schema`);
  }
  // Hardware default must come from the schema (which mirrors DEFAULT_HARDWARE_ACCELERATION), not a literal.
  assert.doesNotMatch(src, /DEFAULT_HARDWARE_ACCELERATION/);
  assert.doesNotMatch(src, /\$state\((960|540|60|18)\)/);
});

test('ExperimentsPanel defaults come from the schema and keep experiments disabled', () => {
  const src = read(panelPath);
  assert.match(src, /import \{ defaultSettingValue \} from '\$lib\/renderer\/settings-schema';/);
  assert.match(src, /experimentalHalfResolutionBlur = \$bindable\(defaultSettingValue<boolean>\('experimentalHalfResolutionBlur'\)\)/);
  assert.match(src, /replayTouchEnabled = \$bindable\(defaultSettingValue<boolean>\('replayTouchEnabled'\)\)/);
  assert.doesNotMatch(src, /DEFAULT_ASPECT_MODE/);
});

test('DesktopRenderer playback config reads shared defaults where the desktop shares them', () => {
  const src = read(desktopPath);
  assert.match(src, /import \{ defaultSettingValue \} from '\$lib\/renderer\/settings-schema';/);
  assert.match(src, /fps: defaultSettingValue<number>\('fps'\)/);
  assert.match(src, /videoCrf: defaultSettingValue<number>\('videoCrf'\)/);
  assert.match(src, /executionMode: defaultSettingValue</);
  // Desktop-only overrides stay explicit: the native default output is 1920x1080 (user-editable in the shell). Hardware video is on, as the GPU policy requires.
  assert.match(src, /let outputWidth = \$state\(1920\);/);
  assert.match(src, /width: outputWidth,/);
  assert.match(src, /hwVideoEncode: true,/);
  assert.match(src, /hwMvDecode: true,/);
});

test('DesktopRenderer export label is derived from the submitted configuration, not hard-coded', () => {
  const src = read(desktopPath);
  assert.doesNotMatch(src, /Export \(1920×1080, 60 fps, CPU\)/);
  assert.match(src, /function exportButtonLabel\(\): string \{\s*const config = playbackConfig\(\);/);
  assert.match(src, /\{exportButtonLabel\(\)\}/);
  // startExport must submit the same playbackConfig() the label reads from.
  assert.match(src, /const config = playbackConfig\(\);\s*await api\.setSettings\(config\);\s*const \{ jobId \} = await api\.submitExport\(\{ output, config \}\);/);
});

test('the gameplay HUD default comes from the schema and stays on, separate from intro/ending', async () => {
  const { defaultSettingValue } = await import('../src/lib/renderer/settings-schema.ts');
  assert.equal(defaultSettingValue('hudEnabled'), true);
  assert.equal(defaultSettingValue('presentationEnabled'), false);
  const page = readFileSync(new URL('../src/routes/(site)/_site/renderer/+page.svelte', import.meta.url), 'utf8');
  assert.equal(page.match(/hudEnabled = \$state\(defaultSettingValue<boolean>\('hudEnabled'\)\)/g)?.length, 1);
  assert.doesNotMatch(page, /hudEnabled = (true|false)\b/);
  // A saved explicit choice still wins over the default.
  assert.match(page, /if \(typeof p\.hudEnabled === 'boolean'\) hudEnabled = p\.hudEnabled;/);
});
