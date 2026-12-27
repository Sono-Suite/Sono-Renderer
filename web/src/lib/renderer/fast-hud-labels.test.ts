import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { SETTING_DEFINITIONS } from './settings-schema.ts';

// AUD-006: Fast HUD must be labelled consistently as Experimental everywhere
// it is presented (schema stability, Experiments panel badge, page option).
const webRoot = resolve(import.meta.dirname, '..', '..', '..');
const panelPath = resolve(webRoot, 'src/lib/components/ExperimentsPanel.svelte');

test('fastHud schema stability is experimental, matching its Experimental label', () => {
  const fastHud = SETTING_DEFINITIONS.find((definition) => definition.id === 'fastHud');
  assert.ok(fastHud, 'fastHud setting must exist');
  assert.equal(fastHud.stability, 'experimental');
  assert.equal(fastHud.defaultValue, false);
});

test('ExperimentsPanel labels the Fast HUD row as EXPERIMENTAL, not Stable', () => {
  assert.ok(existsSync(panelPath), 'ExperimentsPanel.svelte must exist');
  const src = readFileSync(panelPath, 'utf8');
  const start = src.indexOf('Fast HUD mode');
  assert.ok(start >= 0, 'Fast HUD row must exist');
  const row = src.slice(start, src.indexOf('</label>', start));
  assert.match(row, /badge-exp">EXPERIMENTAL</);
  assert.doesNotMatch(row, /badge-stable/);
});
