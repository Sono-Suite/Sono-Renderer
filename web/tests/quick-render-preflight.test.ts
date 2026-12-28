import test from 'node:test';
import assert from 'node:assert/strict';
import {
  blockingChecks,
  buildPreflight,
  buildRenderSummary,
  canStartRender,
  exportRangeSeconds,
  type QuickRenderInput
} from '../src/lib/renderer/components/quick-render-preflight.ts';

function ready(overrides: Partial<QuickRenderInput> = {}): QuickRenderInput {
  return {
    levelName: 'displayholic.json.gz',
    engineName: 'Next SEKAI Engine',
    usingBundledEngine: true,
    engineLoading: false,
    engineLoadError: '',
    resourcesAvailable: true,
    usingBundledResources: true,
    width: 1920,
    height: 1080,
    fps: 60,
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

const byId = (checks: ReturnType<typeof buildPreflight>, id: string) => {
  const check = checks.find((entry) => entry.id === id);
  assert.ok(check, `missing check ${id}`);
  return check;
};

test('a fully specified job passes preflight and enables rendering', () => {
  const checks = buildPreflight(ready());
  assert.equal(canStartRender(checks), true);
  assert.deepEqual(blockingChecks(checks), []);
  assert.equal(byId(checks, 'size').message, '1920×1080');
});

test('a missing chart is blocking and tells the user where to fix it', () => {
  const checks = buildPreflight(ready({ levelName: null }));
  const level = byId(checks, 'level');
  assert.equal(level.status, 'error');
  assert.equal(level.blocking, true);
  assert.match(level.action ?? '', /Inputs/);
  assert.equal(canStartRender(checks), false);
});

test('engine load errors and in-progress engine loads block rendering with an action', () => {
  const failed = byId(buildPreflight(ready({ engineLoadError: 'Could not load engine settings (bad zip).' })), 'engine');
  assert.equal(failed.status, 'error');
  assert.match(failed.message, /bad zip/);
  assert.ok(failed.action);

  const loading = byId(buildPreflight(ready({ engineLoading: true })), 'engine');
  assert.equal(loading.status, 'warn');
  assert.equal(loading.blocking, true);
});

test('invalid dimensions, frame rate and pixel budget are rejected with the page limits', () => {
  assert.equal(byId(buildPreflight(ready({ width: 0 })), 'size').blocking, true);
  assert.equal(byId(buildPreflight(ready({ height: 4097 })), 'size').blocking, true);
  // 4096×4096 is exactly the pixel budget (the page rejects only values above it), so it is a warning, not an error.
  assert.equal(byId(buildPreflight(ready({ width: 4096, height: 4096 })), 'size').status, 'warn');
  assert.equal(byId(buildPreflight(ready({ fps: 241 })), 'fps').blocking, true);
  assert.equal(byId(buildPreflight(ready({ fps: 59.5 })), 'fps').blocking, true);
});

test('4K output is a non-blocking warning, not an error', () => {
  const checks = buildPreflight(ready({ width: 3840, height: 2160 }));
  const size = byId(checks, 'size');
  assert.equal(size.status, 'warn');
  assert.equal(size.blocking, false);
  assert.equal(canStartRender(checks), true);
});

test('an empty or reversed range is blocking, while entire chart needs a known duration', () => {
  assert.equal(byId(buildPreflight(ready({ start: 5, end: 5 })), 'range').blocking, true);
  assert.equal(exportRangeSeconds({ entireChart: false, start: 2, end: 12, entireChartSeconds: 0 }), 10);
  assert.equal(exportRangeSeconds({ entireChart: true, start: 0, end: 0, entireChartSeconds: 0 }), null);
  assert.equal(exportRangeSeconds({ entireChart: true, start: 0, end: 0, entireChartSeconds: 42 }), 42);
});

test('real-time recording enforces the 600 second and 120,000 frame limits', () => {
  const long = buildPreflight(ready({ exportMode: 'recording', start: 0, end: 601 }));
  assert.equal(byId(long, 'range').blocking, true);
  const manyFrames = buildPreflight(ready({ exportMode: 'recording', start: 0, end: 600, fps: 240 }));
  assert.match(byId(manyFrames, 'range').message, /120,000 frames/);
  assert.equal(canStartRender(buildPreflight(ready({ exportMode: 'recording', start: 0, end: 60 }))), true);
});

test('missing WebCodecs or MediaRecorder explains the fallback instead of failing late', () => {
  const offline = byId(buildPreflight(ready({ webCodecsSupported: false })), 'codec');
  assert.equal(offline.blocking, true);
  assert.match(offline.action ?? '', /real-time recording/);
  const recording = byId(buildPreflight(ready({ exportMode: 'recording', mediaRecorderSupported: false })), 'codec');
  assert.equal(recording.blocking, true);
});

test('music video on without a source and a rejected replay file block rendering', () => {
  assert.equal(byId(buildPreflight(ready({ mvEnabled: true, mvSourceSelected: false })), 'mv').blocking, true);
  const rejected = byId(buildPreflight(ready({
    replayTouchEnabled: true,
    replayTouchFileSelected: true,
    replayTouchError: 'Replay file rejected: no touch data'
  })), 'touch');
  assert.equal(rejected.status, 'error');
  assert.match(rejected.message, /no touch data/);
});

test('replay touches enabled without a file are a warning only', () => {
  const touch = byId(buildPreflight(ready({ replayTouchEnabled: true })), 'touch');
  assert.equal(touch.status, 'warn');
  assert.equal(touch.blocking, false);
});

test('watermark control errors block rendering and point to the Look group', () => {
  const checks = buildPreflight(ready({ watermarkError: 'Moving watermark text needs text.' }));
  const watermark = byId(checks, 'watermark');
  assert.equal(watermark.blocking, true);
  assert.match(watermark.action ?? '', /Look/);
  assert.equal(canStartRender(checks), false);
});

test('entire chart without a known length is a non-blocking warning', () => {
  const checks = buildPreflight(ready({ entireChart: true, entireChartSeconds: 0 }));
  assert.equal(byId(checks, 'range').blocking, false);
  assert.equal(canStartRender(checks), true);
  assert.equal(buildRenderSummary(ready({ entireChart: true, entireChartSeconds: 0 })).find((row) => row.label === 'Length')?.value, 'Entire chart (found during export)');
});

test('a running render blocks a second start', () => {
  assert.equal(canStartRender(buildPreflight(ready({ busy: true }))), false);
  const exporting = byId(buildPreflight(ready({ exporting: true })), 'busy');
  assert.match(exporting.message, /export is already running/);
});

test('stream-to-file without browser support is blocking with a clear fallback', () => {
  const save = byId(buildPreflight(ready({ streamToFile: true, savePickerSupported: false })), 'save');
  assert.equal(save.blocking, true);
  assert.match(save.action ?? '', /download/);
});

test('the summary states what will be produced', () => {
  const rows = buildRenderSummary(ready({ audioFileName: 'song.mp3', mvEnabled: true, mvSourceSelected: true, container: 'mp4' }));
  const value = (label: string) => rows.find((row) => row.label === label)?.value;
  assert.equal(value('Chart'), 'displayholic.json.gz');
  assert.equal(value('Engine'), 'Next SEKAI Engine (bundled)');
  assert.equal(value('Music'), 'song.mp3');
  assert.equal(value('Background video'), 'On');
  assert.equal(value('Output'), '1920×1080 · 60 fps');
  assert.equal(value('Format'), 'MP4 (offline)');
  assert.equal(value('Length'), '10.00 s · about 600 frames');
  assert.equal(value('Watermark'), 'Attribution on');
});

test('a custom archive with a missing resource choice blocks rendering and does not show resources as OK', () => {
  const checks = buildPreflight(ready({
    usingBundledResources: false,
    resourceChoiceProblems: ['Choose a background from the resource archive, or None.']
  }));
  const resources = checks.find((check) => check.id === 'resources');
  assert.ok(resources);
  assert.equal(resources.status, 'error');
  assert.equal(resources.blocking, true);
  assert.match(resources.message, /Choose a background/);
  assert.equal(canStartRender(checks), false);
});

test('a custom archive with a complete selection shows resources as OK', () => {
  const checks = buildPreflight(ready({ usingBundledResources: false, resourceChoiceProblems: [] }));
  const resources = checks.find((check) => check.id === 'resources');
  assert.equal(resources?.status, 'ok');
  assert.equal(resources?.message, 'Custom resource archive');
});
