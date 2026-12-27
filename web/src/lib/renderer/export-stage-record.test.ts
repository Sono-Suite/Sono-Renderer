import assert from 'node:assert/strict';
import test from 'node:test';
import { EXPORT_STAGE_RECORD_SCHEMA, buildExportStageRecord, createExportStageAccumulator } from './export-stage-record.ts';
import type { ExportSettings } from './export-types.ts';

const settings = { container: 'webm', videoCodec: 'vp9', pipeline: 'direct', width: 320, height: 180, fps: 60, bitrate: 2000000, audioBitrate: 128000, crf: 30, hardwareAcceleration: 'prefer-hardware', audio: true, hud: false, animateScore: false, presentationDuration: 0, start: 0, end: 1, entireChart: false, leadIn: 0, tail: 0, mvEnabled: false, mvBrightness: 100, mvFollowRuntimeBackground: false, bgmVolume: 1, sfxVolume: 1, backend: 'auto', options: [] } as unknown as ExportSettings;

test('stage accumulator starts at zero and every field is numeric', () => {
  const stages = createExportStageAccumulator();
  for (const value of Object.values(stages)) assert.equal(value, 0);
});

test('record carries stage, queue, browser and settings fields', () => {
  const stages = { ...createExportStageAccumulator(), startupMs: 12.34, renderWaitMs: 100.04, renderCount: 60, videoQueueWaitMs: 5, videoQueueWaits: 2, maxVideoQueueDepth: 8, videoQueueDepthSum: 90, videoQueueDepthSamples: 60, muxMs: 3, muxFinalizeMs: 4, flushMs: 6, audioMs: 7, ffmpegMs: 0 };
  const record = buildExportStageRecord({ stages, totalMs: 1000, frames: 60, fps: 60, codec: 'vp9', extension: 'webm', audio: true, settings, environment: { userAgent: 'UA/1', hardwareConcurrency: 8 }, diagnostics: { watchdogWarnings: 0, adapterInfo: 'adapter', videoEncodeCallMs: 2.5, encodeSubmitMs: 1, mapAsyncWaitMs: 4, textureUploadMs: 0, rgbaToRgbCopyMs: 0, transferToBitmapMs: 0 }, evaluationMs: 30, rasterMs: 40, backend: 'cpu' });
  assert.equal(record.schema, EXPORT_STAGE_RECORD_SCHEMA);
  assert.equal(record.browser.userAgent, 'UA/1');
  assert.equal(record.browser.hardwareConcurrency, 8);
  assert.equal(record.browser.deviceMemoryGiB, undefined);
  assert.equal(record.browser.adapterInfo, 'adapter');
  assert.equal(record.frames, 60);
  assert.equal(record.msPerFrame, 16.667);
  assert.equal(record.stagesMs.frameRenderWait, 100);
  assert.equal(record.stagesMs.encodeCall, 2.5);
  assert.equal(record.stagesMs.startup, 12.3);
  assert.equal(record.workerStagesMs.evaluation, 30);
  assert.equal(record.workerStagesMs.raster, 40);
  assert.equal(record.workerStagesMs.mapAsyncWait, 4);
  assert.deepEqual(record.queue, { maxVideoDepth: 8, meanVideoDepth: 1.5, videoWaits: 2 });
  assert.equal(record.settings.container, 'webm');
  assert.equal(record.settings.fps, 60);
  assert.equal(record.settings.renderPrefetch, true);
  assert.equal(record.codec, 'vp9');
  assert.equal(record.backend, 'cpu');
});

test('zero frames and absent diagnostics produce finite, null-safe values', () => {
  const record = buildExportStageRecord({ stages: createExportStageAccumulator(), totalMs: 0, frames: 0, fps: 60, codec: 'avc', extension: 'mp4', audio: false, settings, environment: {}, diagnostics: { watchdogWarnings: 0 }, evaluationMs: 0, rasterMs: 0 });
  assert.equal(record.msPerFrame, null);
  assert.equal(record.queue.meanVideoDepth, null);
  for (const value of [...Object.values(record.stagesMs), ...Object.values(record.workerStagesMs)]) assert.ok(Number.isFinite(value));
  assert.equal(JSON.parse(JSON.stringify(record)).schema, EXPORT_STAGE_RECORD_SCHEMA);
});
