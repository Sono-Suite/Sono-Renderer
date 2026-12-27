import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import {
  createBrowserRendererAdapter,
  findUnappliedPresentationFields,
  PRESENTATION_TIMELINE_SECONDS,
  type BrowserWorkerClientLike
} from '../src/lib/renderer/browser-adapter.ts';
import { defaultChartPresentationConfig } from '../src/lib/renderer/chart-presentation.ts';
import { watermarkRuntimeConfigJson, DEFAULT_WATERMARK_RUNTIME_SETTINGS } from '../src/lib/renderer/components/watermark-runtime.ts';

const webRoot = resolve(import.meta.dirname, '..');
const read = (rel: string) => readFileSync(resolve(webRoot, rel), 'utf8');

function createStub() {
  const presentationCalls: Array<{ enabled: boolean; animate: boolean; duration: number; fastHud: boolean }> = [];
  const watermarkJson: string[] = [];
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
      presentationCalls.push({ enabled, animate, duration, fastHud });
    },
    async watermarkConfigSupported() { return true; },
    async setWatermarkConfigJson(json: string) { watermarkJson.push(json); },
    async setWatermarkEnabled() {},
    async renderFrame(_i, _f, width, height) {
      return { width, height, rgb: new Uint8Array([1, 2, 3]).buffer, backend: 'webgpu' } as never;
    },
    async chartEndEvidence() { return { scheduleEnd: 10 }; },
    cancelPending() {},
    dispose() {}
  };
  return { client, presentationCalls, watermarkJson };
}

test('a default chart presentation config reports nothing unapplied', () => {
  assert.deepEqual(findUnappliedPresentationFields(defaultChartPresentationConfig()), []);
});

test('intro, results, metadata and aspect changes are reported as not applied by the browser', () => {
  const config = defaultChartPresentationConfig();
  config.enabled = true;
  config.intro.durationSeconds = 7;
  config.metadataOverrides = { title: 'Song' } as never;
  config.aspectMode = '4:3';
  const unapplied = findUnappliedPresentationFields(config);
  assert.ok(unapplied.includes('intro.durationSeconds'));
  assert.ok(unapplied.includes('aspectMode'));
  assert.ok(unapplied.some((path) => path.startsWith('metadataOverrides')));
  assert.ok(!unapplied.includes('enabled'), 'enabled is forwarded, so it is never reported');
});

test('enabled and the score animation preset reach the worker, and the timeline stays fixed', async () => {
  const { client, presentationCalls } = createStub();
  const adapter = createBrowserRendererAdapter(client);
  const config = defaultChartPresentationConfig();
  config.enabled = true;
  config.style.animationPreset = 'none';
  await adapter.setPresentation(config);
  assert.deepEqual(presentationCalls, [{ enabled: true, animate: false, duration: PRESENTATION_TIMELINE_SECONDS, fastHud: false }]);
  assert.deepEqual(findUnappliedPresentationFields(config), []);
});

test('the browser watermark config reaches the runtime through the adapter with its text and opacity', async () => {
  const { client, watermarkJson } = createStub();
  const adapter = createBrowserRendererAdapter(client);
  await adapter.setWatermark({ enabled: true, mode: 'custom_with_default', text: 'Hello', opacity: 0.5 });
  assert.equal(watermarkJson.length, 1);
  const payload = JSON.parse(watermarkJson[0]);
  assert.equal(payload.enabled, true);
  assert.equal(payload.moving.enabled, true);
  assert.equal(payload.moving.content.text, 'Hello');
  assert.equal(payload.attribution.opacity, 0.5);
});

test('preview and export both send the watermark settings through setWatermarkConfigJson', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  assert.match(page, /client\.setWatermarkConfigJson\(watermarkRuntimeConfigJson\(watermarkSettings\)\)/);
  const exporter = read('src/lib/renderer/worker-export.ts');
  assert.match(exporter, /client\.setWatermarkConfigJson\(watermarkRuntimeConfigJson\(watermarkConfig\)\)/);
});

test('default watermark runtime JSON keeps the fixed attribution on and the moving text off', () => {
  const payload = JSON.parse(watermarkRuntimeConfigJson({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS }));
  assert.equal(payload.attribution.enabled, true);
  assert.equal(payload.moving.enabled, false);
});
