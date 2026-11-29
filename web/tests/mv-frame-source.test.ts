import test from 'node:test';
import assert from 'node:assert/strict';
import { fitMvFrameSize } from '../src/lib/renderer/mv-frame-source.ts';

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
