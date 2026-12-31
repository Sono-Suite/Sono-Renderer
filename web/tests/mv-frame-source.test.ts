import test from 'node:test';
import assert from 'node:assert/strict';
import { canUseDirectVideoFrame, fitMvFrameSize, mvSampleCacheKey, MvFrameSource } from '../src/lib/renderer/mv-frame-source.ts';

test('MV fit preserves landscape source aspect in a portrait output', () => {
  assert.deepEqual(fitMvFrameSize(1920, 1080, 540, 960), { width: 540, height: 304 });
});

test('MV fit uses output bounds for a landscape output', () => {
  assert.deepEqual(fitMvFrameSize(1920, 1080, 960, 540), { width: 960, height: 540 });
});

test('MV fit accepts already-rotated display dimensions and rejects invalid metadata', () => {
  assert.deepEqual(fitMvFrameSize(1080, 1920, 960, 540), { width: 304, height: 540 });
  assert.throws(() => fitMvFrameSize(0, 1080, 960, 540), /dimensions are invalid/);
});

test('MV cache key changes when timestamp, size, or brightness changes', () => {
  const base = mvSampleCacheKey(1.5, 1280, 720, 100);
  assert.equal(mvSampleCacheKey(1.5, 1280, 720, 100), base);
  assert.notEqual(mvSampleCacheKey(1.516, 1280, 720, 100), base);
  assert.notEqual(mvSampleCacheKey(1.5, 960, 540, 100), base);
  assert.notEqual(mvSampleCacheKey(1.5, 1280, 720, 50), base);
});

test('canUseDirectVideoFrame guards rotation, flip, alpha, PAR, size, and VideoFrame support', () => {
  const prev = globalThis.VideoFrame;
  const mockToVideoFrame = () => ({}) as VideoFrame;
  try {
    (globalThis as Record<string, unknown>).VideoFrame = class MockVideoFrame {};
    const valid = {
      toVideoFrame: mockToVideoFrame,
      rotation: 0,
      flip: false,
      hasAlpha: false,
      codedWidth: 1280,
      codedHeight: 720,
      displayWidth: 1280,
      displayHeight: 720
    };
    assert.equal(canUseDirectVideoFrame(valid), true);
    assert.equal(canUseDirectVideoFrame({ ...valid, hasAlpha: null }), true);
    assert.equal(canUseDirectVideoFrame({ ...valid, rotation: 90 }), false);
    assert.equal(canUseDirectVideoFrame({ ...valid, flip: true }), false);
    assert.equal(canUseDirectVideoFrame({ ...valid, hasAlpha: true }), false);
    assert.equal(canUseDirectVideoFrame({ ...valid, displayWidth: 1920 }), false);
    assert.equal(canUseDirectVideoFrame({ ...valid, codedWidth: 5000, displayWidth: 5000 }), false);
    assert.equal(canUseDirectVideoFrame({ ...valid, toVideoFrame: undefined }), false);

    delete (globalThis as Record<string, unknown>).VideoFrame;
    assert.equal(canUseDirectVideoFrame(valid), false);
  } finally {
    if (prev === undefined) delete (globalThis as Record<string, unknown>).VideoFrame;
    else globalThis.VideoFrame = prev;
  }
});

test('going back after the MV has ended shows the video again', async () => {
  const sample = (timestamp: number) => ({ timestamp, duration: 0.5, displayWidth: 64, displayHeight: 36, close() {} });
  const all = [sample(0), sample(0.5), sample(1), sample(1.5)];
  const sink = {
    getSample: async (time: number) => [...all].reverse().find((entry) => entry.timestamp <= time) ?? null,
    async *samples(from: number) {
      yield* all.filter((entry) => entry.timestamp >= from);
    }
  };
  const source = new MvFrameSource();
  Object.assign(source, { input: {}, sink, renderSampleToCanvas: () => ({ width: 64, height: 36 }) });
  Object.assign(source, {
    context: { getImageData: () => ({ data: new Uint8ClampedArray(64 * 36 * 4) }) }
  });
  const renderer = { set_mv_frame_rgba() {}, set_mv_frame_metadata() {}, clear_mv_frame() {} };
  const at = async (time: number) => (await source.applyAt(time, 64, 36, 100, 0, renderer, () => true, true)).present;

  assert.equal(await at(0.1), true);
  assert.equal(await at(1.6), true);
  assert.equal(await at(5), false, 'past the end of the video');
  assert.equal(await at(0.6), true, 'an earlier time has a frame again');
});

test('a long jump forward seeks instead of decoding every frame in between', async () => {
  let decoded = 0;
  let seeks = 0;
  const frame = (timestamp: number) => ({ timestamp, duration: 0.5, displayWidth: 64, displayHeight: 36, close() {} });
  const sink = {
    async getSample(time: number) { seeks++; return frame(Math.floor(time * 2) / 2); },
    async *samples(start: number) {
      for (let time = start; time < 1000; time += 0.5) { decoded++; yield frame(time); }
    }
  };
  const source = new MvFrameSource();
  Object.assign(source, { input: { dispose() {} }, sink, renderSampleToCanvas: () => ({ width: 64, height: 36 }) });
  const renderer = { set_mv_frame_rgba() {}, set_mv_frame_metadata() {}, clear_mv_frame() {} };
  const show = (time: number) => source.applyAt(time, 64, 36, 100, 0, renderer, () => true, true);
  assert.equal((await show(0)).present, true);
  assert.equal((await show(0.5)).present, true);
  assert.equal(seeks, 1, 'the next frame comes from the running decoder');
  assert.equal((await show(600)).present, true);
  assert.equal(seeks, 2);
  assert.ok(decoded < 10, `decoded ${decoded} frames for a jump`);
  await source.dispose();
});
