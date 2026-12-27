import test from 'node:test';
import assert from 'node:assert/strict';
import {
  createReplayTouchOverlay,
  decodeReplayTouchesGzip,
  defaultReplayTouchOverlayConfig,
  type ReplayTouchOverlayConfig,
  type ReplayTouchTrack
} from '../src/lib/renderer/replay-touch.ts';
import {
  createBrowserRendererAdapter,
  type BrowserWorkerClientLike
} from '../src/lib/renderer/browser-adapter.ts';
import { API_PROTOCOL_VERSION } from '../src/lib/renderer/api-contract.ts';
import { defaultChartPresentationConfig } from '../src/lib/renderer/chart-presentation.ts';

async function gzipJson(payload: unknown): Promise<Uint8Array> {
  const raw = new TextEncoder().encode(JSON.stringify(payload));
  const stream = new Blob([raw.buffer]).stream().pipeThrough(new CompressionStream('gzip'));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

test('replay-touch export pipeline composites rings deterministically across sequential and sought frames', async () => {
  const gz = await gzipJson({
    playArea: { width: 16, height: 9 },
    touches: {
      l: [2],
      t: [500, 500],
      x: [0, 0],
      y: [0, 0]
    }
  });
  const track = await decodeReplayTouchesGzip(gz);
  const [w, h, fps] = [160, 120, 10];
  const base = new Uint8Array(w * h * 3).fill(24);
  const ringIdx = (Math.floor(h / 2) * w + (Math.floor(w / 2) + 28)) * 3;
  const centerIdx = (Math.floor(h / 2) * w + Math.floor(w / 2)) * 3;

  // Disabled overlay is a strict no-op for every frame.
  const disabled = createReplayTouchOverlay(track, defaultReplayTouchOverlayConfig());
  for (let frame = 0; frame <= 15; frame++) {
    const rgb = base.slice();
    disabled.applyToRgb24(rgb, w, h, frame / fps);
    assert.deepEqual(rgb, base, `disabled frame ${frame} must remain unchanged`);
  }

  // Enabled overlay composites only within [0.5s, 1.0s) (frames 5..=9).
  const overlay = createReplayTouchOverlay(track, {
    enabled: true,
    opacity: 0.65,
    radius: 28,
    thickness: 4
  });
  const sequential = new Map<number, Uint8Array>();
  for (let frame = 0; frame <= 15; frame++) {
    const rgb = base.slice();
    overlay.applyToRgb24(rgb, w, h, frame / fps);
    sequential.set(frame, rgb);
    if (frame >= 5 && frame < 10) {
      assert.ok(rgb[ringIdx] > 100 && rgb[ringIdx] < 160, `frame ${frame} should show ring`);
      assert.equal(rgb[centerIdx], 24, `frame ${frame} center must remain transparent`);
    } else {
      assert.deepEqual(rgb, base, `frame ${frame} outside the interval must stay untouched`);
    }
  }

  // Out-of-order seeking matches sequential export bit-for-bit.
  for (const frame of [12, 7, 0, 10, 5, 15, 6]) {
    const sought = base.slice();
    overlay.applyToRgb24(sought, w, h, frame / fps);
    assert.deepEqual(sought, sequential.get(frame), `seek frame ${frame} must match sequential`);
  }
});

test('browser adapter captureFrame inherits replay-touch overlay compositing from client', async () => {
  const [w, h] = [160, 120];
  const base = new Uint8Array(w * h * 3).fill(24);
  const track: ReplayTouchTrack = {
    playArea: { width: 16, height: 9 },
    touches: [{ startTime: 0.0, endTime: 2.0, x: 0.0, y: 0.0 }]
  };
  let cfg: ReplayTouchOverlayConfig = defaultReplayTouchOverlayConfig();
  const overlay = createReplayTouchOverlay(track, cfg);

  const mockClient: BrowserWorkerClientLike = {
    ready: Promise.resolve(),
    backend: 'cpu',
    async loadEngine() {},
    async loadLevel() {},
    async loadResources() {},
    async loadMv() {},
    async clearMv() {},
    async setMvOptions() {},
    async setChartPresentationJson() {},
    async setPresentationOptions() {},
    async watermarkConfigSupported() { return false; },
    async setWatermarkConfigJson() {},
    async setWatermarkEnabled() {},
    async renderFrame(frameIndex, fps, width, height) {
      const rgb = base.slice();
      overlay.applyToRgb24(rgb, width, height, frameIndex / Math.max(1, fps));
      return {
        width,
        height,
        rgb: rgb.buffer,
        summary: {} as import('../src/lib/renderer/client.ts').RendererSummary,
        audioEvents: [],
        scheduledLifeChanges: [],
        backend: 'cpu'
      };
    },
    async chartEndEvidence() {
      return { scheduleEnd: 2.0 };
    },
    cancelPending() {},
    dispose() {}
  };

  const adapter = createBrowserRendererAdapter(mockClient);
  const fakeFile = new File([new Uint8Array([1])], 'test.bin');
  await adapter.loadChartResources({
    engine: { kind: 'file', file: fakeFile },
    resources: { kind: 'file', file: fakeFile },
    level: { kind: 'file', file: fakeFile }
  });
  await adapter.previewInit({ width: w, height: h, initialTimeSeconds: 0.5 });
  await adapter.setSettings({
    protocolVersion: API_PROTOCOL_VERSION,
    backend: 'cpu',
    executionMode: 'interpreter',
    width: w,
    height: h,
    fps: 60,
    startTime: 0,
    duration: 2,
    wholeChart: false,
    videoCrf: 18,
    playbackSpeed: 1,
    audioSpeedMode: 'preserve-pitch',
    hudMode: 'faithful',
    bgmVolume: 1,
    sfxVolume: 1,
    mvEnabled: false,
    mvBackground: 100,
    hwMvDecode: false,
    hwVideoEncode: false,
    experimentalVmEnabled: false,
    additiveParticles: false,
    watermark: { enabled: true, mode: 'stationary_bottom_left', showAttribution: true },
    presentation: defaultChartPresentationConfig()
  });

  const ringIdx = (Math.floor(h / 2) * w + (Math.floor(w / 2) + 28)) * 3;
  const offFrame = await adapter.captureFrame();
  assert.equal(offFrame.bytes[ringIdx], 24);

  cfg = { enabled: true, opacity: 0.65, radius: 28, thickness: 4 };
  overlay.setConfig(cfg);
  const onFrame = await adapter.captureFrame();
  assert.ok(onFrame.bytes[ringIdx] > 100 && onFrame.bytes[ringIdx] < 160);
});

test('replay-touch overlay handles simultaneous multi-touch rings across 4:3 and 16:9 letterboxing', () => {
  const track: ReplayTouchTrack = {
    playArea: { width: 16, height: 9 },
    touches: [
      { startTime: 0.0, endTime: 1.0, x: -4.0, y: 0.0 },
      { startTime: 0.0, endTime: 1.0, x: 4.0, y: 0.0 }
    ]
  };
  const disabled = createReplayTouchOverlay(track, defaultReplayTouchOverlayConfig());
  const enabled = createReplayTouchOverlay(track, {
    enabled: true,
    opacity: 0.65,
    radius: 28,
    thickness: 4
  });

  // Check both 1280x720 (16:9, scale = 80) and 1440x1080 (4:3, scale = 90 limited by width).
  for (const [w, h, scale] of [
    [1280, 720, 80],
    [1440, 1080, 90]
  ] as const) {
    const base = new Uint8Array(w * h * 3).fill(20);
    const disabledBuf = base.slice();
    disabled.applyToRgb24(disabledBuf, w, h, 0.5);
    assert.deepEqual(disabledBuf, base, `disabled must be strict no-op at ${w}x${h}`);

    const enabledBuf = base.slice();
    enabled.applyToRgb24(enabledBuf, w, h, 0.5);

    const cy = Math.floor(h * 0.5);
    const leftCx = Math.round(w * 0.5 - 4.0 * scale);
    const rightCx = Math.round(w * 0.5 + 4.0 * scale);

    // Both left and right rings are rendered simultaneously with transparent interiors.
    const leftRingIdx = (cy * w + (leftCx + 28)) * 3;
    const rightRingIdx = (cy * w + (rightCx - 28)) * 3;
    const leftCenterIdx = (cy * w + leftCx) * 3;
    const rightCenterIdx = (cy * w + rightCx) * 3;

    assert.ok(enabledBuf[leftRingIdx] > 100 && enabledBuf[leftRingIdx] < 160, `left ring missing at ${w}x${h}`);
    assert.ok(enabledBuf[rightRingIdx] > 100 && enabledBuf[rightRingIdx] < 160, `right ring missing at ${w}x${h}`);
    assert.equal(enabledBuf[leftCenterIdx], 20, `left center must stay transparent at ${w}x${h}`);
    assert.equal(enabledBuf[rightCenterIdx], 20, `right center must stay transparent at ${w}x${h}`);
  }
});
