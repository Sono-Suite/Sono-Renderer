// SYNTHETIC FIXTURE (not captured from Sonolus). Mirrors the Rust test
// `synthetic_replay_overlay_changes_pixels_only_when_enabled_and_active` in
// src/replay_touch.rs so both implementations are checked against the same data.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import test from 'node:test';
import {
  activeTouchesAt,
  createReplayTouchOverlay,
  decodeReplayTouches,
  decodeReplayTouchesGzip,
  defaultReplayTouchOverlayConfig,
  renderReplayTouchesRgb24
} from '../src/lib/renderer/replay-touch.ts';

const webRoot = resolve(import.meta.dirname, '..');
const workerExportPath = resolve(webRoot, 'src/lib/renderer/worker-export.ts');

const syntheticReplay = {
  playArea: { width: 16, height: 9 },
  touches: { l: [3], t: [0, 500, 500], x: [0, 4, 4], y: [0, 0, 0] }
};

function sha256(bytes: Uint8Array): string {
  return createHash('sha256').update(bytes).digest('hex');
}

test('synthetic replay decodes to the same intervals as the native decoder', async () => {
  const track = decodeReplayTouches(syntheticReplay);
  assert.deepEqual(track.touches, [
    { startTime: 0, endTime: 0.5, x: 4, y: 0 },
    { startTime: 0.5, endTime: 1, x: 8, y: 0 }
  ]);
  assert.equal(activeTouchesAt(track, 0.25).length, 1);
  assert.equal(activeTouchesAt(track, 1).length, 0);

  const gzip = await new Response(
    new Blob([new TextEncoder().encode(JSON.stringify(syntheticReplay)).buffer])
      .stream()
      .pipeThrough(new CompressionStream('gzip'))
  ).arrayBuffer();
  assert.deepEqual(await decodeReplayTouchesGzip(new Uint8Array(gzip)), track);
});

test('synthetic replay overlay is a no-op when off and draws a ring when a touch is active', () => {
  const track = decodeReplayTouches(syntheticReplay);
  const width = 64;
  const height = 36;
  const baseline = new Uint8Array(width * height * 3);
  const baselineHash = sha256(baseline);

  const off = defaultReplayTouchOverlayConfig();
  const offBuf = baseline.slice();
  renderReplayTouchesRgb24(offBuf, width, height, track, 0.25, off);
  assert.equal(sha256(offBuf), baselineHash);

  const on = { enabled: true, opacity: 1, radius: 6, thickness: 2 };
  const idleBuf = baseline.slice();
  renderReplayTouchesRgb24(idleBuf, width, height, track, 2, on);
  assert.equal(sha256(idleBuf), baselineHash);

  const buf = baseline.slice();
  const overlay = createReplayTouchOverlay(track, on);
  overlay.applyToRgb24(buf, width, height, 0.25);
  assert.notEqual(sha256(buf), baselineHash);
  const at = (x: number, y: number) => {
    const idx = (y * width + x) * 3;
    return [buf[idx], buf[idx + 1], buf[idx + 2]];
  };
  assert.deepEqual(at(53, 18), [192, 192, 192]);
  assert.deepEqual(at(48, 18), [0, 0, 0]);
});

test('browser export detaches any preview replay track when the overlay is off', () => {
  const source = readFileSync(workerExportPath, 'utf8').replace(/\r\n/g, '\n');
  assert.match(source, /if \(settings\.replayTouchOverlay\) \{[\s\S]*?setReplayTouchTrack\(track\);\n\s*\} else \{\n\s*\/\/[^\n]*\n\s*client\.setReplayTouchTrack\(null\);/);
});
