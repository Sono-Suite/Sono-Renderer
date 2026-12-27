import test from 'node:test';
import assert from 'node:assert/strict';
import { checkFrameNumber, checkPlaybackSpeed, MAX_FRAME_NUMBER } from '../src/lib/renderer/components/playback-input-checks.ts';
import { DEFAULT_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED } from '../src/lib/renderer/export-types.ts';

test('a negative frame number is rejected to frame 0 with a visible message', () => {
  const check = checkFrameNumber(-5);
  assert.equal(check.value, 0);
  assert.match(check.problem ?? '', /start at 0/);
  assert.match(check.problem ?? '', /-5/);
});

test('frame numbers above the limit and fractional frames are reported', () => {
  assert.deepEqual(checkFrameNumber(MAX_FRAME_NUMBER + 10).value, MAX_FRAME_NUMBER);
  assert.notEqual(checkFrameNumber(MAX_FRAME_NUMBER + 10).problem, null);
  const fractional = checkFrameNumber(12.7);
  assert.equal(fractional.value, 12);
  assert.notEqual(fractional.problem, null);
});

test('valid frame numbers pass through silently', () => {
  assert.deepEqual(checkFrameNumber(0), { value: 0, problem: null });
  assert.deepEqual(checkFrameNumber('250'), { value: 250, problem: null });
  assert.deepEqual(checkFrameNumber(MAX_FRAME_NUMBER), { value: MAX_FRAME_NUMBER, problem: null });
});

test('a non-numeric frame number is replaced by frame 0 with a message', () => {
  const check = checkFrameNumber('abc');
  assert.equal(check.value, 0);
  assert.notEqual(check.problem, null);
});

test('zero and negative playback speeds are rejected to the default with a message', () => {
  for (const raw of [0, -1, -0.5, Number.NaN]) {
    const check = checkPlaybackSpeed(raw);
    assert.equal(check.value, DEFAULT_PLAYBACK_SPEED, `raw=${raw}`);
    assert.match(check.problem ?? '', /above 0/, `raw=${raw}`);
  }
});

test('speeds outside the supported range are clamped with a message', () => {
  const slow = checkPlaybackSpeed(0.001);
  assert.equal(slow.value, MIN_PLAYBACK_SPEED);
  assert.notEqual(slow.problem, null);
  const fast = checkPlaybackSpeed(500);
  assert.equal(fast.value, MAX_PLAYBACK_SPEED);
  assert.notEqual(fast.problem, null);
});

test('valid playback speeds pass through silently', () => {
  assert.deepEqual(checkPlaybackSpeed(1.5), { value: 1.5, problem: null });
  assert.deepEqual(checkPlaybackSpeed(MIN_PLAYBACK_SPEED), { value: MIN_PLAYBACK_SPEED, problem: null });
  assert.deepEqual(checkPlaybackSpeed(MAX_PLAYBACK_SPEED), { value: MAX_PLAYBACK_SPEED, problem: null });
});
