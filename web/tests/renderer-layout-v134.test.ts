import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

// Layout pins for the Quick Render page and the shared RangeField (v1.3.4 UI pass). These read source text,
// like the other page tests; the browser checks measure real overlap and wrapping.
const webDir = join(dirname(fileURLToPath(import.meta.url)), '..');
const read = (path: string) => readFileSync(join(webDir, path), 'utf8');
const page = read('src/routes/(site)/_site/renderer/+page.svelte');
const field = read('src/lib/components/RangeField.svelte');

function sectionText(name: string, endName?: string): string {
  const start = page.indexOf(`data-settings-section="${name}"`);
  assert.ok(start > 0, `section ${name} must exist`);
  // Nested <details> close before the section does, so a section ends at the next named sibling when one is given.
  const end = endName ? page.indexOf(`data-settings-section="${endName}"`, start) : page.indexOf('</details>', start) + '</details>'.length;
  assert.ok(end > start, `section ${name} must end before ${endName}`);
  return page.slice(page.lastIndexOf('<details', start), end);
}

test('RangeField: the name and the controls wrap onto separate lines instead of overlapping', () => {
  assert.match(field, /class="flex min-w-0 flex-wrap items-center justify-between gap-x-2 gap-y-1"/);
  assert.match(field, /class="min-w-0 flex-auto break-words text-sm font-semibold leading-tight">\{label\}<\/span>/);
  assert.match(field, /class="ml-auto flex flex-none items-center gap-1\.5"/);
});

test('RangeField: Reset keeps its space while hidden, so the row does not shift', () => {
  assert.match(field, /class="\{isDefault \? 'invisible' : ''\} min-h-8/);
  assert.match(field, /<!-- Keeps its space while hidden/);
});

test('preview row: loading statuses sit on their own fixed-height line, outside the buttons', () => {
  assert.match(page, /aria-label="Preview presentation FPS mode">[\s\S]*?<\/label>\s*<\/div>\s*<!--[^>]*-->\s*<div class="-mt-2 min-h-5">\s*<LoadingStatus task=\{\$loading\.preview \?\? \$loading\.render\} \/>\s*<LoadingStatus task=\{\$loading\.image\} \/>/);
  assert.doesNotMatch(page, /basis-full' : ''\} task=\{\$loading\.(preview|image)/);
  // Both live regions stay in the DOM (LoadingStatus always renders role="status").
  assert.match(read('src/lib/components/LoadingStatus.svelte'), /role="status" aria-live="polite"/);
});

test('sections appear in the target order: Inputs, Output, Look & sound, Advanced', () => {
  const order = ['inputs', 'output', 'look', 'advanced'].map((name) => page.indexOf(`data-settings-section="${name}"`));
  assert.ok(order.every((index) => index > 0), 'all four sections must exist');
  assert.deepEqual([...order].sort((a, b) => a - b), order);
});

test('Inputs holds level, music, the background control and a collapsed MV', () => {
  const inputs = sectionText('inputs', 'output');
  const background = inputs.indexOf('data-background-control');
  assert.ok(background > inputs.indexOf('<span>Level</span>'), 'background comes after level');
  assert.ok(background > inputs.indexOf('<span>Music / BGM</span>'), 'background comes after music');
  assert.ok(background < inputs.indexOf('data-settings-section="mv"'), 'background comes before the MV disclosure');
  assert.match(page, /<details[^>]*data-settings-section="mv"[^>]*bind:open=\{mvDetailsOpen\}/);
  assert.match(page, /let mvDetailsOpen = \$state\(false\);/);
});

test('the generated background is a normal control: no experimental wording, same restrictions', () => {
  const inputs = sectionText('inputs', 'output');
  const block = inputs.slice(inputs.indexOf('data-background-control'));
  assert.doesNotMatch(block, /xperimental|Off by default/);
  assert.match(block, /<option value="default">Default background<\/option>/);
  assert.match(block, /<option value="generated">Generated from a square image<\/option>/);
  assert.match(block, /onPjsekaiToggle\(\)/, 'choosing generated keeps the Next SEKAI default restriction');
  assert.match(block, /<option value="v3">v3 \(new UI, default\)<\/option>/);
  assert.match(block, /<option value="v1">v1 \(old UI\)<\/option>/);
  assert.match(block, /data-pjsekai-jacket/);
  // The background control is gone from Advanced > Custom resources.
  assert.doesNotMatch(sectionText('custom-resources'), /data-pjsekai-background|data-pjsekai-toggle/);
});

test('Look & sound shows Note Speed, watermark mode, HUD and volume; rare options sit in a collapsed More look', () => {
  const look = sectionText('look', 'advanced');
  const more = look.indexOf('data-settings-section="more-look"');
  assert.ok(more > 0, 'More look options must exist inside Look & sound');
  assert.match(look, /<details[^>]*data-settings-section="more-look"[^>]*bind:open=\{moreLookOpen\}/);
  assert.doesNotMatch(look.slice(0, more), /<details[^>]*more-look[^>]*open/);
  assert.match(page, /let moreLookOpen = \$state\(false\);/);
  const visible = look.slice(0, more);
  for (const marker of ['Note Speed', 'data-watermark-mode', 'Show presentation HUD', 'Background music volume', 'Watch sound effects volume']) {
    assert.ok(visible.includes(marker), `${marker} must be visible before More look options`);
  }
  const hidden = look.slice(more);
  for (const marker of ['Rendering backend', 'HUD render mode', 'data-watermark-controls', 'data-settings-section="moving-watermark"', 'Animate score transitions']) {
    assert.ok(hidden.includes(marker), `${marker} must sit in More look options`);
  }
});

test('Note Speed is moved, not duplicated: it is rendered once and not in Advanced', () => {
  const advanced = sectionText('advanced', 'performance');
  assert.doesNotMatch(advanced, /noteSpeedOption|Note Speed \(engine\)/);
  assert.equal(page.match(/\{@const noteSpeedOption = engineOptions\[noteSpeedIndex\]\}/g)?.length, 1);
  assert.match(page, /const noteSpeedIndex = \$derived\(engineOptions\.findIndex\(isNoteSpeedOption\)\);/);
  assert.match(sectionText('look', 'advanced'), /bind:value=\{optionValues\[noteSpeedIndex\]\}/);
});

test('the how-to line sits at the top of the settings column', () => {
  const aside = page.indexOf('<aside class="grid min-w-0 grid-cols-1 content-start gap-3" aria-label="Render settings">');
  const howTo = page.indexOf('data-how-to');
  assert.ok(aside > 0 && howTo > aside && howTo < page.indexOf('data-settings-section="inputs"'));
  assert.match(page, /How to make a video:<\/strong> choose a level, optionally add music and a background, check the preview, then export\./);
});

test('saved-settings keys and open-state variables are unchanged by the layout pass', () => {
  assert.match(page, /let chartSectionOpen = \$state\(true\);/);
  assert.match(page, /let previewSectionOpen = \$state\(true\);/);
  assert.match(page, /let advancedOpen = \$state\(false\);/);
  assert.match(page, /const PREFS_KEY = 'sono-renderer-browser-prefs-v1';/);
});
