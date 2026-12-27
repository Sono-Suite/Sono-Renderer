import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const webRoot = resolve(import.meta.dirname, '..');
const panelPath = resolve(webRoot, 'src/lib/components/ExperimentsPanel.svelte');
const routePath = resolve(webRoot, 'src/routes/(site)/_site/renderer/+page.svelte');

test('ExperimentsPanel.svelte exposes expected props, warning alert, and apply badges', () => {
  assert.ok(existsSync(panelPath), 'ExperimentsPanel.svelte must exist');
  const src = readFileSync(panelPath, 'utf8');

  assert.match(src, /AUTO_SCALING_WARNING/);
  assert.match(src, /\$lib\/renderer\/aspect-mode/);
  for (const prop of [
    'aspectMode',
    'experimentalHalfResolutionBlur',
    'fastHud',
    'replayTouchEnabled',
    'onResetDefaults'
  ]) {
    assert.match(src, new RegExp(`\\b${prop}\\b`), `ExperimentsPanel.svelte missing ${prop}`);
  }
  assert.match(src, /ULTRA EXPERIMENTAL/);
  assert.match(src, /role="alert"/);
  assert.match(src, /Hot/);
  assert.match(src, /Rebuild/);
  assert.match(src, /Restart/);
});

test('browser renderer route mounts ExperimentsPanel with bound experiment controls', () => {
  assert.ok(existsSync(routePath), 'renderer/+page.svelte must exist');
  const src = readFileSync(routePath, 'utf8');

  assert.match(src, /import\s+ExperimentsPanel\s+from\s+'\$lib\/components\/ExperimentsPanel\.svelte'/);
  assert.match(src, /<ExperimentsPanel[\s\S]*?\/>/);
  assert.match(src, /bind:aspectMode/);
  assert.match(src, /bind:experimentalHalfResolutionBlur/);
  assert.match(src, /bind:replayTouchEnabled/);
  assert.match(src, /bind:fastHud/);
  assert.match(src, /onResetDefaults=/);
});
