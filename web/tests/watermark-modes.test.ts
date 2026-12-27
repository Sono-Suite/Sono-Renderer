import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_WATERMARK_RUNTIME_SETTINGS,
  watermarkMasterEnabled,
  watermarkModeFromSwitches,
  watermarkModeLabel,
  watermarkRuntimeConfigJson,
  watermarkSwitchesFromSavedPrefs,
  type WatermarkModeId
} from '../src/lib/renderer/components/watermark-runtime.ts';
import { buildRenderSummary, type QuickRenderInput } from '../src/lib/renderer/components/quick-render-preflight.ts';

// The page derives the renderer settings from the two visibility switches exactly as below.
function pageMode(attributionEnabled: boolean, movingEnabled: boolean) {
  const master = watermarkMasterEnabled(attributionEnabled, movingEnabled);
  const mode = watermarkModeFromSwitches(master, movingEnabled, attributionEnabled);
  const config = JSON.parse(watermarkRuntimeConfigJson({
    ...DEFAULT_WATERMARK_RUNTIME_SETTINGS,
    enabled: master,
    attributionEnabled,
    movingEnabled,
    movingText: 'Sono-Renderer'
  }));
  return { master, mode, config };
}

const EXPECTED: ReadonlyArray<[attribution: boolean, moving: boolean, mode: WatermarkModeId]> = [
  [true, false, 'default'],
  [true, true, 'custom_with_default'],
  [false, true, 'custom_only'],
  [false, false, 'none']
];

test('all four watermark modes are reachable from the two page switches', () => {
  const reached = new Set<WatermarkModeId>();
  for (const [attribution, moving, mode] of EXPECTED) {
    const { mode: actual } = pageMode(attribution, moving);
    assert.equal(actual, mode, `attribution=${attribution} moving=${moving}`);
    reached.add(actual);
  }
  assert.equal(reached.size, 4);
});

test('custom only renders the moving layer without attribution, in preview and export config alike', () => {
  const { master, config } = pageMode(false, true);
  assert.equal(master, true, 'master switch must stay on so the moving layer renders');
  assert.equal(config.enabled, true);
  assert.equal(config.attribution.enabled, false);
  assert.equal(config.moving.enabled, true);
});

test('none turns the master switch off and every other mode keeps it on', () => {
  assert.equal(pageMode(false, false).config.enabled, false);
  for (const [attribution, moving] of [[true, false], [true, true], [false, true]] as const) {
    assert.equal(pageMode(attribution, moving).config.enabled, true);
  }
});

test('the default watermark mode is unchanged from the previous browser behaviour', () => {
  const { mode, config } = pageMode(true, false);
  assert.equal(mode, 'default');
  assert.equal(config.attribution.enabled, true);
  assert.equal(config.moving.enabled, false);
});

test('profiles saved before the attribution switch existed load to the same rendered result', () => {
  const fallback = { attributionEnabled: true, movingEnabled: false };
  // Attribution on, moving off: default.
  let s = watermarkSwitchesFromSavedPrefs({ watermarkEnabled: true, watermarkMovingEnabled: false }, fallback);
  assert.equal(watermarkModeFromSwitches(watermarkMasterEnabled(s.attributionEnabled, s.movingEnabled), s.movingEnabled, s.attributionEnabled), 'default');
  // Attribution on, moving on: custom with default.
  s = watermarkSwitchesFromSavedPrefs({ watermarkEnabled: true, watermarkMovingEnabled: true }, fallback);
  assert.equal(watermarkMasterEnabled(s.attributionEnabled, s.movingEnabled), true);
  assert.equal(watermarkModeFromSwitches(true, s.movingEnabled, s.attributionEnabled), 'custom_with_default');
  // Attribution off (old master-off) with moving on rendered nothing before, and must still render nothing.
  s = watermarkSwitchesFromSavedPrefs({ watermarkEnabled: false, watermarkMovingEnabled: true }, fallback);
  assert.equal(s.attributionEnabled, false);
  assert.equal(s.movingEnabled, false);
  assert.equal(watermarkMasterEnabled(s.attributionEnabled, s.movingEnabled), false);
  // A profile with no watermark keys keeps the current defaults.
  assert.deepEqual(watermarkSwitchesFromSavedPrefs({}, fallback), fallback);
});

test('profiles saved with the attribution switch keep custom only, which the old key cannot express', () => {
  const fallback = { attributionEnabled: true, movingEnabled: false };
  const s = watermarkSwitchesFromSavedPrefs(
    { watermarkEnabled: false, watermarkAttributionEnabled: false, watermarkMovingEnabled: true },
    fallback
  );
  assert.deepEqual(s, { attributionEnabled: false, movingEnabled: true });
  assert.equal(watermarkModeFromSwitches(true, s.movingEnabled, s.attributionEnabled), 'custom_only');
});

test('the mode label names every mode for the render summary', () => {
  assert.equal(watermarkModeLabel(true, false), 'Attribution on');
  assert.equal(watermarkModeLabel(true, true), 'Attribution and moving text');
  assert.equal(watermarkModeLabel(false, true), 'Moving text only (attribution off)');
  assert.equal(watermarkModeLabel(false, false), 'Off');
});

test('the render summary reports the selected watermark mode', () => {
  const base = {
    levelName: 'a.json', engineName: 'e', usingBundledEngine: true, engineLoading: false, engineLoadError: '',
    resourcesAvailable: true, usingBundledResources: true, width: 1920, height: 1080, fps: 60, entireChart: false,
    start: 0, end: 10, entireChartSeconds: 0, exportMode: 'offline', webCodecsSupported: true, mediaRecorderSupported: true,
    container: 'mp4', pipeline: 'fast', streamToFile: false, savePickerSupported: true, mvEnabled: false, mvSourceSelected: false,
    replayTouchEnabled: false, replayTouchFileSelected: false, replayTouchReady: false, replayTouchError: '', watermarkError: null,
    audioFileName: null, audioSpeedMode: 'preserve-pitch', playbackSpeed: 1, backendMode: 'auto', busy: false, exporting: false
  } as unknown as QuickRenderInput;
  const summaryValue = (input: Partial<QuickRenderInput>) =>
    buildRenderSummary({ ...base, ...input } as QuickRenderInput).find((row) => row.label === 'Watermark')?.value;
  assert.equal(summaryValue({ watermarkEnabled: false, watermarkAttributionEnabled: false, watermarkMovingEnabled: true }), 'Moving text only (attribution off)');
  assert.equal(summaryValue({ watermarkEnabled: false, watermarkAttributionEnabled: false, watermarkMovingEnabled: false }), 'Off');
  assert.equal(summaryValue({ watermarkEnabled: true, watermarkAttributionEnabled: true, watermarkMovingEnabled: true }), 'Attribution and moving text');
});

test('the renderer page passes the master and attribution switches to the mode mapping', async () => {
  const { readFileSync } = await import('node:fs');
  const page = readFileSync(new URL('../src/routes/(site)/_site/renderer/+page.svelte', import.meta.url), 'utf8');
  // Regression: the page used the attribution switch as the master switch, so attribution-off never reached custom only.
  assert.doesNotMatch(page, /watermarkModeFromSwitches\(watermarkEnabled, watermarkMovingEnabled\)/);
  assert.match(page, /watermarkModeFromSwitches\(watermarkMasterOn, watermarkMovingEnabled, watermarkEnabled\)/);
  assert.match(page, /watermark: watermarkMasterOn,/);
});
