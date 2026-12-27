import test from 'node:test';
import assert from 'node:assert/strict';
import {
  API_PROTOCOL_VERSION,
  assertCompleteAdapter,
  isApiError,
  type RenderConfigPayload
} from '../src/lib/renderer/api-contract.ts';
import {
  createBrowserRendererAdapter,
  type BrowserWorkerClientLike
} from '../src/lib/renderer/browser-adapter.ts';
import { defaultChartPresentationConfig } from '../src/lib/renderer/chart-presentation.ts';
import type { RenderedPixels } from '../src/lib/renderer/client.ts';

function createStubClient() {
  const calls: Array<{ method: string; args: unknown[] }> = [];
  const client: BrowserWorkerClientLike = {
    ready: Promise.resolve(),
    backend: 'auto',
    async loadEngine(file) {
      calls.push({ method: 'loadEngine', args: [file.name] });
    },
    async loadLevel(file) {
      calls.push({ method: 'loadLevel', args: [file.name] });
    },
    async loadResources(file, skinName = '') {
      calls.push({ method: 'loadResources', args: [file.name, skinName] });
    },
    async loadMv(source) {
      calls.push({ method: 'loadMv', args: [typeof source === 'string' ? source : source.name] });
    },
    async clearMv() {
      calls.push({ method: 'clearMv', args: [] });
    },
    async setMvOptions(enabled, brightnessPercent, followRuntimeBackground) {
      calls.push({
        method: 'setMvOptions',
        args: [enabled, brightnessPercent, followRuntimeBackground]
      });
    },
    async setChartPresentationJson() {},
    async setPresentationOptions(enabled, animate, duration, fastHud = false) {
      calls.push({
        method: 'setPresentationOptions',
        args: [enabled, animate, duration, fastHud]
      });
    },
    async setWatermarkEnabled(enabled) {
      calls.push({ method: 'setWatermarkEnabled', args: [enabled] });
    },
    async watermarkConfigSupported() {
      return false;
    },
    async setWatermarkConfigJson(json) {
      calls.push({ method: 'setWatermarkConfigJson', args: [json] });
    },
    async renderFrame(frameIndex, fps, width, height) {
      calls.push({ method: 'renderFrame', args: [frameIndex, fps, width, height] });
      const rgb = new Uint8Array([1, 2, 3]).buffer;
      return { width, height, rgb, backend: 'webgpu' } as unknown as RenderedPixels;
    },
    async chartEndEvidence() {
      return { scheduleEnd: 42.5 };
    },
    cancelPending() {
      calls.push({ method: 'cancelPending', args: [] });
    },
    dispose() {
      calls.push({ method: 'dispose', args: [] });
    }
  };
  return { client, calls };
}

function sampleConfig(overrides: Partial<RenderConfigPayload> = {}): RenderConfigPayload {
  return {
    protocolVersion: API_PROTOCOL_VERSION,
    backend: 'webgpu',
    executionMode: 'interpreter',
    width: 1280,
    height: 720,
    fps: 60,
    startTime: 0,
    duration: 10,
    wholeChart: true,
    videoCrf: 18,
    playbackSpeed: 1,
    audioSpeedMode: 'preserve-pitch',
    hudMode: 'faithful',
    bgmVolume: 1,
    sfxVolume: 1,
    mvEnabled: true,
    mvBackground: 80,
    hwMvDecode: false,
    hwVideoEncode: false,
    experimentalVmEnabled: false,
    ...overrides
  };
}

test('createBrowserRendererAdapter satisfies complete contract and advertises honest browser capabilities', async () => {
  const { client } = createStubClient();
  const adapter = createBrowserRendererAdapter(client, { rendererVersion: '1.2.0' });
  assert.doesNotThrow(() => assertCompleteAdapter(adapter));

  const caps = await adapter.getCapabilities();
  assert.equal(caps.protocolVersion, API_PROTOCOL_VERSION);
  assert.equal(caps.platform, 'browser');
  assert.equal(caps.directNvenc, false);
  assert.equal(caps.hwMvDecode, false);
  assert.equal(caps.hwVideoEncode, false);
  assert.equal(caps.filesystemAccess, false);
  assert.equal(caps.experimentalVm, false);
  assert.equal(caps.chartPresentation, true);
  assert.equal(caps.watermark, true);
});

test('browser adapter rejects native-only path tokens, experimentalVm, sono-gcc, and direct submitExport', async () => {
  const { client } = createStubClient();
  const adapter = createBrowserRendererAdapter(client);

  await assert.rejects(
    () =>
      adapter.loadChartResources({
        engine: { kind: 'path_token', token: 'e' },
        resources: { kind: 'file', file: new File([], 'r.scp') },
        level: { kind: 'file', file: new File([], 'l.zip') }
      }),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
  await assert.rejects(
    () => adapter.setSettings(sampleConfig({ experimentalVmEnabled: true })),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
  await assert.rejects(
    () => adapter.setSettings(sampleConfig({ executionMode: 'sono-gcc' })),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
  await assert.rejects(
    () => adapter.submitExport({ config: sampleConfig() }),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
});

test('browser adapter applies all four watermark modes through the renderer config JSON', async () => {
  const { client, calls } = createStubClient();
  const supported = { ...client, async watermarkConfigSupported() { return true; } };
  const adapter = createBrowserRendererAdapter(supported);
  await adapter.setWatermark({ enabled: true, mode: 'custom_only', text: 'Only Mark' });
  const json = JSON.parse(String(calls.find((c) => c.method === 'setWatermarkConfigJson')?.args[0]));
  assert.equal(json.enabled, true);
  assert.equal(json.attribution.enabled, false);
  assert.equal(json.moving.enabled, true);
  assert.deepEqual(json.moving.content, { kind: 'text', text: 'Only Mark' });
  await adapter.setWatermark({ enabled: true, mode: 'default' });
  const restored = JSON.parse(String(calls.filter((c) => c.method === 'setWatermarkConfigJson').at(-1)?.args[0]));
  assert.equal(restored.attribution.enabled, true);
  assert.equal(restored.moving.enabled, false);
  await assert.rejects(adapter.setWatermark({ enabled: true, mode: 'bogus' as never }), { code: 'invalid_argument' });
});

test('browser adapter delegates load, watermark, presentation, settings, captureFrame, cancel, and dispose', async () => {
  const { client, calls } = createStubClient();
  const adapter = createBrowserRendererAdapter(client);

  const loaded = await adapter.loadChartResources({
    engine: { kind: 'file', file: new File([], 'engine.zip') },
    resources: { kind: 'file', file: new File([], 'skin.scp') },
    level: { kind: 'file', file: new File([], 'chart.json.gz') },
    skinName: 'Next SEKAI'
  });
  assert.equal(loaded.durationSeconds, 42.5);
  assert.equal(loaded.chartId, 'chart.json.gz');

  await adapter.previewInit({ width: 640, height: 360, stage: 'gameplay', initialTimeSeconds: 2.0 });
  await adapter.setWatermark({ enabled: false, mode: 'none' });

  const pres = defaultChartPresentationConfig();
  pres.enabled = true;
  pres.intro.durationSeconds = 2.5;
  await adapter.setPresentation(pres);
  await adapter.setSettings(sampleConfig({ hudMode: 'fast', mvEnabled: false, mvBackground: 40 }));

  const frame = await adapter.captureFrame();
  assert.equal(frame.width, 640);
  assert.equal(frame.height, 360);
  assert.deepEqual([...frame.bytes], [1, 2, 3]);

  await adapter.cancelExport('any-job');
  await adapter.previewDispose();

  const methods = calls.map((c) => c.method);
  assert.deepEqual(methods, [
    'loadEngine',
    'loadResources',
    'loadLevel',
    'clearMv',
    'setWatermarkEnabled',
    'setPresentationOptions',
    'setMvOptions',
    'setPresentationOptions',
    'renderFrame',
    'cancelPending',
    'dispose'
  ]);
});

test('browser adapter keeps legacy mode names and honors the master switch', async () => {
  const { client, calls } = createStubClient();
  const adapter = createBrowserRendererAdapter(client);
  await adapter.setWatermark({ enabled: false, mode: 'stationary_bottom_left' });
  await adapter.setWatermark({ enabled: true, mode: 'moving_background' });
  assert.deepEqual(
    calls.filter((c) => c.method === 'setWatermarkEnabled').map((c) => c.args[0]),
    [false, true]
  );
});
