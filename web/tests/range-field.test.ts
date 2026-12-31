import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { formatRangeValue, parseRangeDraft, snapRangeValue } from '../src/lib/renderer/range-field.ts';

const webDir = join(dirname(fileURLToPath(import.meta.url)), '..');
const read = (path: string) => readFileSync(join(webDir, path), 'utf8');

const opacity = { min: 0, max: 1, step: 0.01 };
const fontSize = { min: 6, max: 96, step: 1 };

test('typed values clamp to the slider range', () => {
  assert.equal(parseRangeDraft('150', fontSize), 96);
  assert.equal(parseRangeDraft('-4', fontSize), 6);
  assert.equal(parseRangeDraft('2', opacity), 1);
});

test('typed values snap to the slider step grid anchored at min', () => {
  assert.equal(parseRangeDraft('0.456', opacity), 0.46);
  assert.equal(parseRangeDraft('12.6', fontSize), 13);
  assert.equal(snapRangeValue(7.4, { min: 6, max: 96, step: 2 }), 8);
});

test('empty or non-numeric text is rejected so the caller restores the old value', () => {
  assert.equal(parseRangeDraft('', fontSize), null);
  assert.equal(parseRangeDraft('   ', fontSize), null);
  assert.equal(parseRangeDraft('abc', fontSize), null);
  assert.equal(parseRangeDraft('Infinity', fontSize), null);
  assert.equal(parseRangeDraft('NaN', fontSize), null);
});

test('a typed number is not clamped while the user is still typing its digits', () => {
  // The component commits only on Enter or blur, so "150" is never seen as "1".
  // Here we check the final committed value.
  assert.equal(parseRangeDraft('150', { min: 0, max: 200, step: 1 }), 150);
});

test('the number box text matches the slider precision', () => {
  assert.equal(formatRangeValue(0.5, opacity), '0.5');
  assert.equal(formatRangeValue(100, { min: 0, max: 200, step: 1 }), '100');
  assert.equal(formatRangeValue(0.1 + 0.2, opacity), '0.3');
  assert.equal(formatRangeValue(Number.NaN, opacity), '');
});

test('the shared field is used for every slider in the renderer page and the desktop panel', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  const desktop = read('src/lib/components/DesktopRenderer.svelte');
  const field = read('src/lib/components/RangeField.svelte');
  // The video player's scrubber and volume are player controls, not settings sliders.
  const settings = page.replace(/<input type="range"[^\n]*data-player-[a-z]+ \/>/g, '');
  assert.doesNotMatch(settings, /type="range"/, 'page must not contain a bare range input');
  assert.doesNotMatch(desktop, /type="range"/, 'desktop panel must not contain a bare range input');
  assert.match(field, /type="range"/);
  assert.equal((page.match(/<RangeField/g) ?? []).length, 7);
  assert.equal((desktop.match(/<RangeField/g) ?? []).length, 1);
});

test('the field keeps the handlers, labels and disabled state of the sliders it replaces', () => {
  const field = read('src/lib/components/RangeField.svelte');
  assert.match(field, /aria-label="\{ariaLabel\} value"/);
  assert.match(field, /slider\.dispatchEvent\(new Event\('input', \{ bubbles: true \}\)\)/);
  assert.match(field, /slider\.dispatchEvent\(new Event\('change', \{ bubbles: true \}\)\)/);
  assert.match(field, /if \(event\.key === 'Enter'\)/);
  assert.match(field, /if \(!editing\) draft = text;/);
  assert.match(field, /touch-action: pan-y/);
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  assert.match(page, /data-changed-settings/);
});
