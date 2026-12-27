import test from 'node:test';
import assert from 'node:assert/strict';
import {
  API_PROTOCOL_VERSION,
  type RenderConfigPayload
} from '../src/lib/renderer/api-contract.ts';
import {
  createBrowserRendererAdapter,
  PRESENTATION_TIMELINE_SECONDS,
  type BrowserWorkerClientLike
} from '../src/lib/renderer/browser-adapter.ts';
import { defaultChartPresentationConfig } from '../src/lib/renderer/chart-presentation.ts';

type PresentationCall = { enabled: boolean; animate: boolean; duration: number; fastHud: boolean };

function createPresentationStub() {
  const presentationCalls: PresentationCall[] = [];
  const client: BrowserWorkerClientLike = {
    ready: Promise.resolve(),
    backend: 'auto',
    async loadEngine() {},
    async loadLevel() {},
    async loadResources() {},
    async loadMv() {},
    async clearMv() {},
    async setMvOptions() {},
    async setChartPresentationJson() {},
    async setPresentationOptions(enabled, animate, duration, fastHud = false) {
      // Mirror renderer-core: the legacy timeline duration must be positive and finite.
      if (!(Number.isFinite(duration) && duration > 0)) {
        throw new Error('presentation timeline duration must be positive');
      }
      presentationCalls.push({ enabled, animate, duration, fastHud });
    },
    async watermarkConfigSupported() { return false; },
    async setWatermarkConfigJson() {},
    async setWatermarkEnabled() {},
    async renderFrame(_frameIndex, _fps, width, height) {
      return { width, height, rgb: new Uint8Array([1, 2, 3]).buffer, backend: 'webgpu' } as never;
    },
    async chartEndEvidence() {
      return { scheduleEnd: 10 };
    },
    cancelPending() {},
    dispose() {}
  };
  return { client, presentationCalls };
}

function sampleConfig(): RenderConfigPayload {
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
    mvEnabled: false,
    mvBackground: 80,
    hwMvDecode: false,
    hwVideoEncode: false,
    experimentalVmEnabled: false
  };
}

async function loadAndInit(adapter: ReturnType<typeof createBrowserRendererAdapter>) {
  await adapter.loadChartResources({
    engine: { kind: 'file', file: new File([], 'engine.zip') },
    resources: { kind: 'file', file: new File([], 'skin.scp') },
    level: { kind: 'file', file: new File([], 'chart.json.gz') }
  });
  await adapter.previewInit({ width: 640, height: 360, stage: 'gameplay', initialTimeSeconds: 0 });
}

test('intro duration of 0 is valid and never reaches the legacy timeline argument', async () => {
  const { client, presentationCalls } = createPresentationStub();
  const adapter = createBrowserRendererAdapter(client);
  await loadAndInit(adapter);

  const pres = defaultChartPresentationConfig();
  pres.enabled = true;
  pres.intro.durationSeconds = 0;
  await assert.doesNotReject(() => adapter.setPresentation(pres));

  assert.equal(presentationCalls.length, 1);
  assert.equal(presentationCalls[0].enabled, true);
  assert.equal(presentationCalls[0].duration, PRESENTATION_TIMELINE_SECONDS);
});

test('intro duration does not shorten the legacy presentation timeline', async () => {
  const { client, presentationCalls } = createPresentationStub();
  const adapter = createBrowserRendererAdapter(client);
  await loadAndInit(adapter);

  const pres = defaultChartPresentationConfig();
  pres.enabled = true;
  pres.intro.durationSeconds = 5;
  await adapter.setPresentation(pres);
  await adapter.setSettings(sampleConfig());

  assert.equal(presentationCalls.length, 2);
  for (const call of presentationCalls) {
    assert.equal(call.duration, 180);
    assert.notEqual(call.duration, 5);
  }
});

test('timeline argument stays positive for every intro duration including 0', async () => {
  for (const intro of [0, 0.001, 2.5, 5, 60]) {
    const { client, presentationCalls } = createPresentationStub();
    const adapter = createBrowserRendererAdapter(client);
    await loadAndInit(adapter);
    const pres = defaultChartPresentationConfig();
    pres.enabled = true;
    pres.intro.durationSeconds = intro;
    await adapter.setPresentation(pres);
    assert.equal(presentationCalls.at(-1)?.duration, PRESENTATION_TIMELINE_SECONDS, `intro=${intro}`);
  }
});
