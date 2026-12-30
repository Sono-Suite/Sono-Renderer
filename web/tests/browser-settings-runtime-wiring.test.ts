import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

// Static wiring guards for the browser renderer page (FP-5-07, FP-3-12, CA-3-84).
// A setting that the page sends to export but that the export runtime never reads is silently ignored,
// so every key of the export settings object must be consumed by the export runtime. The page source is
// read directly because it is a Svelte component; the runtime sources are the worker export modules.

const webRoot = resolve(import.meta.dirname, '..');
const read = (rel: string) => readFileSync(resolve(webRoot, rel), 'utf8');
const pagePath = 'src/routes/(site)/_site/renderer/+page.svelte';
const page = read(pagePath);
const exportRuntime = read('src/lib/renderer/worker-export.ts') + '\n' + read('src/lib/renderer/export-manager.ts');

/** Returns the source of the object literal that starts at `openIndex` (the index of its "{"). */
function objectLiteralBody(source: string, openIndex: number): string {
  let depth = 0;
  for (let index = openIndex; index < source.length; index += 1) {
    const char = source[index];
    if (char === '{' || char === '(' || char === '[') depth += 1;
    if (char === '}' || char === ')' || char === ']') {
      depth -= 1;
      if (depth === 0) return source.slice(openIndex + 1, index);
    }
  }
  throw new Error('unterminated object literal');
}

/** Top-level property keys of an object literal body, split on commas outside nested brackets. */
function topLevelKeys(body: string): string[] {
  const entries: string[] = [];
  let depth = 0;
  let current = '';
  for (const char of body) {
    if (char === '{' || char === '(' || char === '[') depth += 1;
    if (char === '}' || char === ')' || char === ']') depth -= 1;
    if (char === ',' && depth === 0) {
      entries.push(current);
      current = '';
    } else {
      current += char;
    }
  }
  if (current.trim()) entries.push(current);
  return entries
    .map((entry) => entry.trim())
    .filter((entry) => entry.length > 0)
    .map((entry) => entry.split(':')[0].trim())
    .filter((key) => /^[A-Za-z_]\w*$/.test(key));
}

function exportSettingsKeys(): string[] {
  const marker = 'const exportSettings: ExportSettings & { watermarkConfig?: WatermarkRuntimeSettings } = {';
  const start = page.indexOf(marker);
  assert.ok(start > 0, 'exportSettings literal not found in the browser renderer page');
  return topLevelKeys(objectLiteralBody(page, start + marker.length - 1));
}

test('every export setting the page sends is read by the export runtime', () => {
  const keys = exportSettingsKeys();
  assert.ok(keys.length >= 30, `expected the full export settings object, found ${keys.length} keys`);
  const unread = keys.filter((key) => !new RegExp(`\\bsettings\\.${key}\\b`).test(exportRuntime));
  assert.deepEqual(unread, [], `export settings never read by the export runtime (silently ignored): ${unread.join(', ')}`);
});

test('export-time speed and audio mode are sent to export and drive the export runtime', () => {
  const keys = exportSettingsKeys();
  assert.ok(keys.includes('playbackSpeed'), 'playbackSpeed must be sent to export');
  assert.ok(keys.includes('audioSpeedMode'), 'audioSpeedMode must be sent to export');
  assert.match(read('src/lib/renderer/worker-export.ts'), /const playbackSpeed = settings\.playbackSpeed \?\? 1;/);
  assert.match(read('src/lib/renderer/worker-export.ts'), /const audioSpeedMode: AudioSpeedMode = settings\.audioSpeedMode \?\? 'preserve-pitch';/);
});

test('the audio speed mode select is usable and the "not applied" note is gone', () => {
  const start = page.indexOf('bind:value={audioSpeedMode}');
  assert.ok(start > 0, 'audio speed mode select is missing');
  const tagStart = page.lastIndexOf('<select', start);
  const tag = page.slice(tagStart, page.indexOf('>', start) + 1);
  assert.doesNotMatch(tag, /\bdisabled\b(?!=\{busy\})/, 'audio speed mode select must not be permanently disabled');
  assert.doesNotMatch(page, /not applied to browser exports/i, 'the stale not-applied note must be removed');
});

test('the export estimate uses the selected playback speed, matching what export now renders', () => {
  const start = page.indexOf('const speedEstimate = $derived.by(() => {');
  assert.ok(start > 0, 'speed estimate is missing');
  const block = page.slice(start, page.indexOf('});', start));
  assert.match(block, /const speed = currentPlaybackRate\(\);/);
});

test('preview settings reach the renderer client calls', () => {
  // Each preview control that the page owns must reach one of these runtime calls.
  const calls = [
    'client.setPresentationOptions(!!activePresentation && hudEnabled, animateScore, Number(presentationDuration), hudRenderMode === \'fast\')',
    'client.setWatermarkConfigJson(watermarkRuntimeConfigJson(watermarkSettings))',
    'client.setReplayTouchConfig({',
    'client.setMvOptions(mvEnabled, Number(mvBrightness), mvEnabled && mvFollowRuntimeBackground, bgmOffset)',
    'client.backend = backendMode;',
    'client.diagnostics = !optInCompiledFastPath;',
    'client.setEngineOptionOverrides(overrides)',
    'client.setChartPresentationJson(stageSettingsJson)'
  ];
  for (const call of calls) {
    assert.ok(page.includes(call), `preview runtime call missing: ${call}`);
  }
});

test('export runtime reads the watermark, presentation and HUD settings it is sent', () => {
  assert.match(exportRuntime, /setPresentationOptions\(settings\.hud, settings\.animateScore, settings\.presentationDuration, settings\.hudRenderMode === 'fast'\)/);
  assert.match(exportRuntime, /setWatermarkConfigJson\(watermarkRuntimeConfigJson\(watermarkConfig\)\)/);
  assert.match(exportRuntime, /setMvOptions\(settings\.mvEnabled, settings\.mvBrightness, settings\.mvEnabled && settings\.mvFollowRuntimeBackground, bgmOffset\)/);
});

test('the watermark is offered as four modes, including custom-only, with no independent attribution or moving toggle', () => {
  assert.match(page, /data-watermark-mode/);
  for (const mode of ['default', 'custom_with_default', 'custom_only', 'none']) {
    assert.ok(page.includes(`<option value="${mode}"`), `watermark mode option ${mode} is missing`);
  }
  assert.doesNotMatch(page, /bind:checked=\{watermarkEnabled\}/, 'the attribution checkbox must not allow custom-only');
  assert.doesNotMatch(page, /bind:checked=\{watermarkMovingEnabled\}/, 'the moving checkbox must not be an independent toggle');
  assert.match(page, /<option value="custom_only">/, 'custom-only must be selectable so the project attribution can be hidden');
  assert.doesNotMatch(page, /<option value="custom_only" disabled>/);
});

test('the moving watermark text limit matches the native 1024-character limit', () => {
  assert.match(read('src/lib/components/MovingWatermarkControls.svelte'), /maxlength="1024"/);
  assert.match(read('src/lib/renderer/components/moving-watermark.ts'), /text\.length > 1024/);
  assert.match(read('src/lib/renderer/components/watermark-runtime.ts'), /movingWatermarkError/);
});

test('export posts a plain copy of the resource choices, not the reactive object', () => {
  // A Svelte $state proxy cannot be posted to a worker, so custom archive exports never started.
  assert.match(page, /resourceSelection: resourceSelectionSnapshot\(\)/);
  assert.match(page, /function resourceSelectionSnapshot\(\): ResourceSelection \{\s*return \{ skins: resourceSelection\.skins,/);
});
