import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_FFMPEG_INPUT_LIMIT_MIB,
  MAX_FFMPEG_INPUT_LIMIT_MIB,
  FFMPEG_STAGING_WORKING_SET_LIMIT_BYTES,
  checkFfmpegInputBudget
} from '../src/lib/renderer/ffmpeg-input-budget.ts';

const MiB = 1024 * 1024;

test('default FFmpeg cap accepts bounded legacy inputs', () => {
  const budget = checkFfmpegInputBudget(80 * MiB, 24 * MiB, 100 * MiB);
  assert.equal(DEFAULT_FFMPEG_INPUT_LIMIT_MIB, 128);
  assert.ok(budget.estimatedWorkingSetBytes < FFMPEG_STAGING_WORKING_SET_LIMIT_BYTES);
});

test('input ceiling can be configured through the one-GiB target', () => {
  assert.equal(MAX_FFMPEG_INPUT_LIMIT_MIB, 1024);
  const budget = checkFfmpegInputBudget(160 * MiB, 0, 160 * MiB, 1024);
  assert.ok(budget.estimatedWorkingSetBytes < FFMPEG_STAGING_WORKING_SET_LIMIT_BYTES);
  assert.throws(() => checkFfmpegInputBudget(129 * MiB, 0, 129 * MiB), /configured 128 MiB limit/);
});

test('projected multi-gigabyte FFmpeg staging is rejected before allocation', () => {
  assert.throws(
    () => checkFfmpegInputBudget(1024 * MiB, 0, 1024 * MiB, 1024),
    /projected working-set guard/,
  );
});

test('PCM file size participates in both the selected ceiling and working-set estimate', () => {
  assert.throws(() => checkFfmpegInputBudget(100 * MiB, 40 * MiB, 100 * MiB), /configured 128 MiB limit/);
  assert.throws(() => checkFfmpegInputBudget(0, 512 * MiB, 0, 1024), /projected working-set guard/);
});
