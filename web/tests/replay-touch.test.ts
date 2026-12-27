import test from 'node:test';
import assert from 'node:assert/strict';
import {
  activeTouchesAt,
  createReplayTouchOverlay,
  decodeReplayTouches,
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

test('decodeReplayTouches decodes delta-encoded t/x/y and raw lifetime l', () => {
  const track = decodeReplayTouches({
    playArea: { width: 16, height: 9 },
    touches: {
      l: [0.5, 1.0, 0.25],
      t: [1.0, 0.2, 0.8],
      x: [2.0, -3.0, 1.0],
      y: [1.0, 2.0, -1.5]
    }
  });
  assert.deepEqual(track.playArea, { width: 16, height: 9 });
  assert.deepEqual(track.touches, [
    { startTime: 1.0, lifetime: 0.5, x: 2.0, y: 1.0 },
    { startTime: 1.2, lifetime: 1.0, x: -1.0, y: 3.0 },
    { startTime: 2.0, lifetime: 0.25, x: 0.0, y: 1.5 }
  ]);
});

test('decodeReplayTouches returns empty track when touches is absent and rejects mismatched lengths', () => {
  const empty = decodeReplayTouches({ playArea: { width: 4, height: 3 } });
  assert.deepEqual(empty.playArea, { width: 4, height: 3 });
  assert.deepEqual(empty.touches, []);

  assert.throws(
    () =>
      decodeReplayTouches({
        touches: { l: [0.5, 0.5], t: [1.0], x: [0.0, 0.0], y: [0.0, 0.0] }
      }),
    /mismatched array lengths/
  );
  assert.throws(
    () =>
      decodeReplayTouches({
        touches: { l: [0.5], t: [Number.NaN], x: [0.0], y: [0.0] }
      }),
    /non-finite/
  );
});

test('activeTouchesAt supports simultaneous touches, lifetimes, and backward/forward seeking', () => {
  const track = decodeReplayTouches({
    playArea: { width: 16, height: 9 },
    touches: {
      l: [1.0, 0.5],
      t: [1.0, 0.25],
      x: [-2.0, 4.0],
      y: [0.0, 0.0]
    }
  });

  assert.equal(activeTouchesAt(track, 0.99).length, 0);
  assert.equal(activeTouchesAt(track, 1.0).length, 1);
  assert.equal(activeTouchesAt(track, 1.5).length, 2);
  // Seek backward then forward: purely time-indexed.
  assert.equal(activeTouchesAt(track, 1.1).length, 1);
  assert.equal(activeTouchesAt(track, 1.75).length, 2);
  assert.equal(activeTouchesAt(track, 2.0).length, 1);
  assert.equal(activeTouchesAt(track, 2.01).length, 0);
});

test('mapTouchToPx preserves aspect ratio and flips +Y up to pixel +Y down', () => {
  const area = { width: 16, height: 9 };
  // 16:9 exact fit at 1920x1080 -> scale = 120.
  assert.deepEqual(mapTouchToPx({ x: 0, y: 0 }, area, 1920, 1080), { x: 960, y: 540 });
  assert.deepEqual(mapTouchToPx({ x: 2, y: 1.5 }, area, 1920, 1080), { x: 1200, y: 360 });
  assert.deepEqual(mapTouchToPx({ x: -2, y: -1.5 }, area, 1920, 1080), { x: 720, y: 720 });

  // 4:3 letterboxed 16:9 play area -> scale limited by width (1024 / 16 = 64).
  assert.deepEqual(mapTouchToPx({ x: 0, y: 0 }, area, 1024, 768), { x: 512, y: 384 });
  assert.deepEqual(mapTouchToPx({ x: 8, y: 4.5 }, area, 1024, 768), { x: 1024, y: 96 });
});

test('renderReplayTouchesRgb24 is strict no-op when disabled and keeps ring center transparent', () => {
  const track = decodeReplayTouches({
    playArea: { width: 16, height: 9 },
    touches: { l: [1.0], t: [0.0], x: [0.0], y: [0.0] }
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
    touches: { l: [0.5], t: [1.25], x: [3.0], y: [-1.0] }
  });
  const raw = new TextEncoder().encode(payload);
  const compressedStream = new Blob([raw.buffer]).stream().pipeThrough(new CompressionStream('gzip'));
  const compressed = new Uint8Array(await new Response(compressedStream).arrayBuffer());

  const track = await decodeReplayTouchesGzip(compressed);
  assert.deepEqual(track.playArea, { width: 16, height: 9 });
  assert.deepEqual(track.touches, [{ startTime: 1.25, lifetime: 0.5, x: 3.0, y: -1.0 }]);

  // Rejects non-gzip magic bytes.
  await assert.rejects(() => decodeReplayTouchesGzip(raw), /magic bytes/);

  // Rejects truncated/corrupt gzip payload even with valid magic bytes.
  await assert.rejects(() => decodeReplayTouchesGzip(new Uint8Array([0x1f, 0x8b, 0x08, 0x00, 0xff])));

  // Rejects decompressed payload exceeding maxBytes cap.
  await assert.rejects(() => decodeReplayTouchesGzip(compressed, 16), /exceeds 16 bytes/);
});

test('createReplayTouchOverlay supports disabled no-op, enabled rendering, and dynamic setConfig', () => {
  const track = decodeReplayTouches({
    playArea: { width: 16, height: 9 },
    touches: { l: [1.0], t: [0.0], x: [0.0], y: [0.0] }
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
