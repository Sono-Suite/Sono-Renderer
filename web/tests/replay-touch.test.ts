import test from 'node:test';
import assert from 'node:assert/strict';
import {
  activeTouchesAt,
  createReplayTouchOverlay,
  decodeReplayTouches,
  decodeReplayTouchesFile,
  decodeReplayTouchesGzip,
  defaultReplayTouchOverlayConfig,
  mapTouchToPx,
  renderReplayTouchesRgb24
} from '../src/lib/renderer/replay-touch.ts';

test('defaultReplayTouchOverlayConfig matches Sonolus replay touch defaults', () => {
  const cfg = defaultReplayTouchOverlayConfig();
  assert.deepEqual(cfg, {
    enabled: false,
    opacity: 0.65,
    radius: 28,
    thickness: 4
  });
});

test('decodeReplayTouches decodes per-stroke delta samples into intervals', () => {
  // SYNTHETIC FIXTURE: two strokes of 3 and 2 samples; deltas restart per stroke.
  const track = decodeReplayTouches({
    playArea: { width: 1600, height: 900 },
    touches: {
      l: [3, 2],
      t: [1000, 16, 17, 1010, 500],
      x: [-200, 400, -100, 50, 5],
      y: [150, -300, 50, -20, 0]
    }
  });
  assert.deepEqual(track.playArea, { width: 1600, height: 900 });
  assert.deepEqual(track.touches, [
    { startTime: 1.0, endTime: 1.016, x: 200, y: -150 },
    { startTime: 1.016, endTime: 1.033, x: 100, y: -100 },
    { startTime: 1.01, endTime: 1.51, x: 55, y: -20 }
  ]);

  // A single-sample stroke has no interval.
  const single = { playArea: { width: 16, height: 9 }, touches: { l: [1], t: [5], x: [0], y: [0] } };
  assert.deepEqual(decodeReplayTouches(single).touches, []);
});

test('decodeReplayTouches returns empty track when touches is absent and rejects malformed input', () => {
  const empty = decodeReplayTouches({ playArea: { width: 4, height: 3 } });
  assert.deepEqual(empty.playArea, { width: 4, height: 3 });
  assert.deepEqual(empty.touches, []);

  const playArea = { width: 16, height: 9 };
  const reject = (touches: unknown, pattern: RegExp) =>
    assert.throws(() => decodeReplayTouches({ playArea, touches }), pattern);
  reject({ l: [2], t: [1], x: [0], y: [0] }, /mismatched array lengths/);
  reject({ l: [1], t: [1, 2], x: [0], y: [0] }, /mismatched array lengths/);
  reject({ l: [-1], t: [], x: [], y: [] }, /negative sample count/);
  reject({ l: [1], t: [1.5], x: [0], y: [0] }, /32-bit integer/);
  reject({ l: [1], t: [Number.NaN], x: [0], y: [0] }, /32-bit integer/);
  reject({ l: [1], t: [2 ** 31], x: [0], y: [0] }, /32-bit integer/);
  assert.throws(() => decodeReplayTouches({ touches: { l: [1], t: [1], x: [0], y: [0] } }), /no playArea/);
});

test('activeTouchesAt supports simultaneous strokes, half-open intervals, and seeking', () => {
  const track = decodeReplayTouches({
    playArea: { width: 16, height: 9 },
    touches: {
      l: [2, 2],
      t: [1000, 1000, 1250, 500],
      x: [-2, 0, 4, 0],
      y: [0, 0, 0, 0]
    }
  });

  assert.equal(activeTouchesAt(track, 0.99).length, 0);
  assert.equal(activeTouchesAt(track, 1.0).length, 1);
  assert.equal(activeTouchesAt(track, 1.5).length, 2);
  // Seek backward then forward: purely time-indexed.
  assert.equal(activeTouchesAt(track, 1.1).length, 1);
  assert.equal(activeTouchesAt(track, 1.74).length, 2);
  assert.equal(activeTouchesAt(track, 1.75).length, 1);
  assert.equal(activeTouchesAt(track, 2.0).length, 0);
});

test('mapTouchToPx stretches the play area per axis and flips +Y up to pixel +Y down', () => {
  const area = { width: 16, height: 9 };
  // 16:9 exact fit at 1920x1080 -> scale = 120.
  assert.deepEqual(mapTouchToPx({ x: 0, y: 0 }, area, 1920, 1080), { x: 960, y: 540 });
  assert.deepEqual(mapTouchToPx({ x: 2, y: 1.5 }, area, 1920, 1080), { x: 1200, y: 360 });
  assert.deepEqual(mapTouchToPx({ x: -2, y: -1.5 }, area, 1920, 1080), { x: 720, y: 720 });

  // A 4:3 frame stretches each axis of a 16:9 play area independently.
  assert.deepEqual(mapTouchToPx({ x: 0, y: 0 }, area, 1024, 768), { x: 512, y: 384 });
  assert.deepEqual(mapTouchToPx({ x: 8, y: 4.5 }, area, 1024, 768), { x: 1024, y: 0 });
});

test('renderReplayTouchesRgb24 is strict no-op when disabled and keeps ring center transparent', () => {
  const track = decodeReplayTouches({
    playArea: { width: 16, height: 9 },
    touches: { l: [2], t: [0, 1000], x: [0, 0], y: [0, 0] }
  });
  const [w, h] = [160, 120];
  const base = new Uint8Array(w * h * 3).fill(20);

  const disabledRgb = base.slice();
  renderReplayTouchesRgb24(disabledRgb, w, h, track, 0.5, defaultReplayTouchOverlayConfig());
  assert.deepEqual(disabledRgb, base, 'disabled overlay must be a strict no-op');

  const enabledCfg = { enabled: true, opacity: 0.65, radius: 28, thickness: 4 };
  const rgb = base.slice();
  renderReplayTouchesRgb24(rgb, w, h, track, 0.5, enabledCfg);

  // Center pixel stays untouched (transparent interior).
  const centerIdx = (Math.floor(h / 2) * w + Math.floor(w / 2)) * 3;
  assert.equal(rgb[centerIdx], 20);
  assert.equal(rgb[centerIdx + 1], 20);
  assert.equal(rgb[centerIdx + 2], 20);

  // Ring edge pixel at (cx + radius, cy) blends toward grey (192) at ~0.65 opacity.
  const ringIdx = (Math.floor(h / 2) * w + (Math.floor(w / 2) + 28)) * 3;
  assert.ok(rgb[ringIdx] > 100 && rgb[ringIdx] < 160, `expected blended grey, got ${rgb[ringIdx]}`);
  assert.equal(rgb[ringIdx], rgb[ringIdx + 1]);
  assert.equal(rgb[ringIdx + 1], rgb[ringIdx + 2]);
});

test('decodeReplayTouchesGzip roundtrips valid gzip and rejects invalid streams', async () => {
  const payload = JSON.stringify({
    playArea: { width: 16, height: 9 },
    touches: { l: [2], t: [1250, 500], x: [3, 0], y: [-1, 0] }
  });
  const raw = new TextEncoder().encode(payload);
  const compressedStream = new Blob([raw.buffer]).stream().pipeThrough(new CompressionStream('gzip'));
  const compressed = new Uint8Array(await new Response(compressedStream).arrayBuffer());

  const track = await decodeReplayTouchesGzip(compressed);
  assert.deepEqual(track.playArea, { width: 16, height: 9 });
  assert.deepEqual(track.touches, [{ startTime: 1.25, endTime: 1.75, x: 3, y: -1 }]);

  // Rejects non-gzip magic bytes.
  await assert.rejects(() => decodeReplayTouchesGzip(raw), /magic bytes/);

  // Rejects truncated/corrupt gzip payload even with valid magic bytes.
  await assert.rejects(() => decodeReplayTouchesGzip(new Uint8Array([0x1f, 0x8b, 0x08, 0x00, 0xff])));

  // Rejects decompressed payload exceeding maxBytes cap.
  await assert.rejects(() => decodeReplayTouchesGzip(compressed, 16), /exceeds 16 bytes/);
});

test('decodeReplayTouchesFile loads a synthetic gzip File and enforces the file size limit', async () => {
  // SYNTHETIC FIXTURE (not captured from Sonolus): exercises the File loader only.
  const payload = JSON.stringify({
    playArea: { width: 16, height: 9 },
    touches: { l: [2], t: [1250, 500], x: [3, 0], y: [-1, 0] }
  });
  const raw = new TextEncoder().encode(payload);
  const compressedStream = new Blob([raw.buffer]).stream().pipeThrough(new CompressionStream('gzip'));
  const compressed = new Uint8Array(await new Response(compressedStream).arrayBuffer());

  const file = new Blob([compressed.buffer], { type: 'application/gzip' });
  const track = await decodeReplayTouchesFile(file);
  assert.deepEqual(track.touches, [{ startTime: 1.25, endTime: 1.75, x: 3, y: -1 }]);

  // Oversized files are rejected by declared size before any bytes are read.
  await assert.rejects(() => decodeReplayTouchesFile(file, 8), /exceeds 8-byte limit/);

  // Non-gzip content is rejected by the shared magic-byte check.
  await assert.rejects(() => decodeReplayTouchesFile(new Blob([raw.buffer])), /magic bytes/);
});

test('createReplayTouchOverlay supports disabled no-op, enabled rendering, and dynamic setConfig', () => {
  const track = decodeReplayTouches({
    playArea: { width: 16, height: 9 },
    touches: { l: [2], t: [0, 1000], x: [0, 0], y: [0, 0] }
  });
  const [w, h] = [160, 120];
  const base = new Uint8Array(w * h * 3).fill(20);
  const overlay = createReplayTouchOverlay(track);

  assert.equal(overlay.getConfig().enabled, false);
  const bufDisabled = base.slice();
  overlay.applyToRgb24(bufDisabled, w, h, 0.5);
  assert.deepEqual(bufDisabled, base);

  overlay.setConfig({ enabled: true, opacity: 0.65, radius: 28, thickness: 4 });
  assert.equal(overlay.getConfig().enabled, true);
  const bufEnabled = base.slice();
  overlay.applyToRgb24(bufEnabled, w, h, 0.5);
  const ringIdx = (Math.floor(h / 2) * w + (Math.floor(w / 2) + 28)) * 3;
  assert.ok(bufEnabled[ringIdx] > 100 && bufEnabled[ringIdx] < 160);
});
