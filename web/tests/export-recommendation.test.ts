import test from 'node:test';
import assert from 'node:assert/strict';
import { recommendEncoderPreference } from '../src/lib/renderer/export-recommendation.ts';
import { buildPreflight, type QuickRenderInput } from '../src/lib/renderer/components/quick-render-preflight.ts';

function input(overrides: Partial<QuickRenderInput> = {}): QuickRenderInput {
  return {
    levelName: 'chart.json',
    engineName: 'Next SEKAI Engine',
    usingBundledEngine: true,
    engineLoading: false,
    engineLoadError: '',
    resourcesAvailable: true,
    usingBundledResources: true,
    width: 1280,
    height: 720,
    fps: 30,
    entireChart: false,
    start: 0,
    end: 10,
    entireChartSeconds: 0,
    exportMode: 'offline',
    webCodecsSupported: true,
    mediaRecorderSupported: true,
    recordingSeconds: 10,
    container: 'webm',
    pipeline: 'direct',
    streamToFile: false,
    savePickerSupported: false,
    mvEnabled: false,
    mvSourceSelected: false,
    replayTouchEnabled: false,
    replayTouchFileSelected: false,
    replayTouchReady: false,
    replayTouchError: '',
    watermarkError: null,
    audioFileName: null,
    audioSpeedMode: 'preserve-pitch',
    playbackSpeed: 1,
    watermarkEnabled: true,
    backendMode: 'auto',
    busy: false,
    exporting: false,
    ...overrides
  };
}

test('recommendation prefers hardware at 1080p60 and above, automatic below', () => {
  assert.equal(recommendEncoderPreference(1920, 1080, 60).preference, 'prefer-hardware');
  assert.equal(recommendEncoderPreference(3840, 2160, 30).preference, 'prefer-hardware');
  assert.equal(recommendEncoderPreference(1280, 720, 60).preference, 'no-preference');
  assert.equal(recommendEncoderPreference(1920, 1080, 30).preference, 'no-preference');
});

test('invalid output size keeps Automatic and says so', () => {
  const rec = recommendEncoderPreference(0, 1080, 60);
  assert.equal(rec.preference, 'no-preference');
  assert.match(rec.reason, /not valid/);
});

test('preflight shows no encoder check when the current preference is not supplied', () => {
  assert.equal(buildPreflight(input()).find((check) => check.id === 'encoder'), undefined);
});

test('preflight confirms a matching preference and warns non-blockingly on a mismatch', () => {
  const matching = buildPreflight(input({ exportHardware: 'no-preference' })).find((check) => check.id === 'encoder');
  assert.equal(matching?.status, 'ok');
  const mismatch = buildPreflight(input({ width: 1920, height: 1080, fps: 60, exportHardware: 'prefer-software' })).find((check) => check.id === 'encoder');
  assert.equal(mismatch?.status, 'warn');
  assert.equal(mismatch?.blocking, false);
  assert.match(mismatch?.action ?? '', /Prefer hardware/);
});

test('encoder recommendation is not shown for recording mode', () => {
  const checks = buildPreflight(input({ exportMode: 'recording', exportHardware: 'prefer-software', width: 1920, height: 1080, fps: 60 }));
  assert.equal(checks.find((check) => check.id === 'encoder'), undefined);
});
