import test from 'node:test';
import assert from 'node:assert/strict';
import {
  PREVIEW_FRAME_INTERVAL_MS,
  msUntilNextFrame,
  playbackFinished,
  playbackPosition
} from './desktop-playback.ts';

test('playback position follows the wall clock from the origin', () => {
  assert.equal(playbackPosition(2, 1000, 1500, 10), 2.5);
  assert.equal(playbackPosition(0, 1000, 1000, 10), 0);
});

test('playback position clamps to the chart duration and never goes negative', () => {
  assert.equal(playbackPosition(9, 0, 5000, 10), 10);
  assert.equal(playbackPosition(0, 2000, 1000, 10), 0);
  assert.equal(playbackPosition(Number.NaN, 1000, 1000, 10), 0);
  assert.equal(playbackPosition(0, 0, 1000, -5), 0);
});

test('slow renders skip ahead on the clock instead of lagging', () => {
  // A 500 ms render at 30 fps must land on the current time, not the next frame index.
  assert.equal(playbackPosition(0, 0, 500, 10), 0.5);
  assert.equal(msUntilNextFrame(0, 500), 0);
});

test('frames are paced to the preview interval', () => {
  assert.equal(PREVIEW_FRAME_INTERVAL_MS, 1000 / 30);
  assert.equal(msUntilNextFrame(100, 100), PREVIEW_FRAME_INTERVAL_MS);
  assert.ok(Math.abs(msUntilNextFrame(100, 110) - (PREVIEW_FRAME_INTERVAL_MS - 10)) < 1e-9);
  assert.equal(msUntilNextFrame(0, 1000), 0);
});

test('playback finishes exactly at the duration', () => {
  assert.equal(playbackFinished(9.99, 10), false);
  assert.equal(playbackFinished(10, 10), true);
});
