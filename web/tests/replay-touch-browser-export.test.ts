import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import test from 'node:test';
import { decodeReplayTouchesFile, MAX_REPLAY_TOUCH_FILE_BYTES } from '../src/lib/renderer/replay-touch.ts';

const webRoot = resolve(import.meta.dirname, '..');
const pagePath = resolve(webRoot, 'src/routes/(site)/_site/renderer/+page.svelte');
const panelPath = resolve(webRoot, 'src/lib/components/ExperimentsPanel.svelte');
const workerExportPath = resolve(webRoot, 'src/lib/renderer/worker-export.ts');
const exportTypesPath = resolve(webRoot, 'src/lib/renderer/export-types.ts');

async function gzipBytes(text: string): Promise<Blob> {
  const raw = new TextEncoder().encode(text);
  const stream = new Blob([raw.buffer]).stream().pipeThrough(new CompressionStream('gzip'));
  return new Response(stream).blob();
}

const validReplay = JSON.stringify({
  playArea: { width: 16, height: 9 },
  touches: { l: [2, 2], t: [500, 250, 750, 250], x: [1, 1, 1, 1], y: [2, 2, 2, 2] },
});

test('decodeReplayTouchesFile decodes a gzip replay data file into an authentic-structure touch track', async () => {
  const file = new File([await gzipBytes(validReplay)], 'replay.json.gz');
  const track = await decodeReplayTouchesFile(file);
  assert.equal(track.touches.length, 2);
  assert.deepEqual(track.playArea, { width: 16, height: 9 });
});

test('decodeReplayTouchesFile rejects non-gzip files with a clear message', async () => {
  const file = new File([new TextEncoder().encode(validReplay)], 'replay.json');
  await assert.rejects(decodeReplayTouchesFile(file), /missing 0x1f 0x8b magic bytes/);
});

test('decodeReplayTouchesFile rejects oversized files before reading them', async () => {
  const file = new File([await gzipBytes(validReplay)], 'replay.json.gz');
  await assert.rejects(decodeReplayTouchesFile(file, 4), /exceeds 4-byte limit/);
  assert.equal(MAX_REPLAY_TOUCH_FILE_BYTES, 64 * 1024 * 1024);
});

test('decodeReplayTouchesFile yields no touches when the file has no touch arrays, and the page rejects that file', async () => {
  const file = new File([await gzipBytes(JSON.stringify({ playArea: { width: 16, height: 9 } }))], 'replay.json.gz');
  const track = await decodeReplayTouchesFile(file);
  assert.equal(track.touches.length, 0);
  const page = readFileSync(pagePath, 'utf8');
  assert.match(page, /if \(track\.touches\.length === 0\) throw new Error\('the file contains no touch data/);
});

test('decodeReplayTouchesFile rejects mismatched touch arrays', async () => {
  const bad = JSON.stringify({ playArea: { width: 16, height: 9 }, touches: { l: [1], t: [1, 2], x: [0], y: [0] } });
  await assert.rejects(decodeReplayTouchesFile(new File([await gzipBytes(bad)], 'r.json.gz')), /mismatched array lengths/);
});

test('export types carry an optional replay file and an opt-in overlay flag', () => {
  const types = readFileSync(exportTypesPath, 'utf8');
  assert.match(types, /replayTouches\?: File \| null/);
  assert.match(types, /replayTouchOverlay\?: boolean/);
});

test('page passes the replay file and overlay flag only when the experiment is enabled', () => {
  const page = readFileSync(pagePath, 'utf8');
  assert.match(page, /const replayTouchOverlayActive = \$derived\(replayTouchEnabled && replayTouchFile !== null\);/);
  assert.match(page, /replayTouches: replayTouchOverlayActive \? replayTouchFile : null/);
  assert.match(page, /replayTouchOverlay: replayTouchOverlayActive,/);
  assert.match(page, /if \(replayTouchOverlayActive && !replayTouchTrack\) throw new Error/);
});

test('page decodes the file with client.loadReplayTouchFile and attaches it for preview via setReplayTouchTrack', () => {
  const page = readFileSync(pagePath, 'utf8');
  assert.match(page, /await client\.loadReplayTouchFile\(file\)/);
  assert.match(page, /client\.setReplayTouchTrack\(enabled && track \? track : null\)/);
  assert.match(page, /client\.setReplayTouchConfig\(\{ \.\.\.defaultReplayTouchOverlayConfig\(\), enabled \}\)/);
});

test('removing the replay file clears the track and the preview overlay', () => {
  const page = readFileSync(pagePath, 'utf8');
  const fn = page.slice(page.indexOf('async function chooseReplayTouchFile'), page.indexOf('// Keeps the preview overlay'));
  assert.match(fn, /replayTouchTrack = null;/);
  assert.match(fn, /if \(!file\) return;/);
  assert.match(page, /replayTouchFileName=\{replayTouchFile\?\.name \?\? null\}/);
});

test('bad replay files surface a clear error and detach the file', () => {
  const page = readFileSync(pagePath, 'utf8');
  assert.match(page, /replayTouchFileError = `Replay file rejected: \$\{/);
  assert.match(page, /replayTouchFile = null;\r?\n\s+replayTouchFileError/);
});

test('worker export decodes and composites the replay track only when the overlay flag is set', () => {
  const worker = readFileSync(workerExportPath, 'utf8');
  assert.match(worker, /if \(settings\.replayTouchOverlay\) \{[\s\S]*?client\.loadReplayTouchFile\(files\.replayTouches\)[\s\S]*?client\.setReplayTouchTrack\(track\);/);
  assert.match(worker, /if \(settings\.replayTouchOverlay && !rendered\.rgb\) throw new Error/);
});

test('ExperimentsPanel shows the replay file input only when the experiment is enabled, without claiming real-file compatibility', () => {
  const panel = readFileSync(panelPath, 'utf8');
  const block = panel.slice(panel.indexOf('{#if replayTouchEnabled}'), panel.indexOf('</div>', panel.indexOf('replay-file-input')) );
  assert.match(block, /type="file"/);
  assert.match(block, /accept="\.gz,/);
  assert.doesNotMatch(panel, /authentic/i);
  assert.match(panel, /Compatibility with real Sonolus replay files is not verified/);
});
