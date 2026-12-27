import test from 'node:test';
import assert from 'node:assert/strict';
import {
  API_PROTOCOL_VERSION,
  assertCompleteAdapter,
  createApiError,
  isApiError,
  validateRenderConfigPayload,
  type CapturedFrame,
  type ChartLoadResult,
  type ChartResourceBundle,
  type DiagnosticsSnapshot,
  type PreviewInitOptions,
  type PreviewStage,
  type PreviewState,
  type RenderConfigPayload,
  type RenderProfile,
  type RendererApiEvent,
  type RendererBackendAdapter,
  type RendererCapabilities,
  type WatermarkConfigSummary
} from '../src/lib/renderer/api-contract.ts';
import {
  defaultChartPresentationConfig,
  type ChartPresentationConfig
} from '../src/lib/renderer/chart-presentation.ts';
import {
  createReplayTouchOverlay,
  type ReplayTouchTrack
} from '../src/lib/renderer/replay-touch.ts';
import {
  WATERMARK_FONT_WEIGHT,
  WatermarkTypographyCache,
  renderWatermarkTextOnContext
} from '../src/lib/renderer/watermark-typography.ts';
import { computeAspectLayout, type AspectMode } from '../src/lib/renderer/aspect-mode.ts';

/** Deterministic virtual clock — zero wall-clock timers or sleeps. */
class VirtualClock {
  private nowSeconds = 0;

  now(): number {
    return this.nowSeconds;
  }

  advance(deltaSeconds: number): number {
    assert.ok(Number.isFinite(deltaSeconds) && deltaSeconds >= 0, 'deltaSeconds must be finite and >= 0');
    this.nowSeconds += deltaSeconds;
    return this.nowSeconds;
  }

  reset(timeSeconds = 0): void {
    this.nowSeconds = timeSeconds;
  }
}

function sampleConfig(overrides: Partial<RenderConfigPayload> = {}): RenderConfigPayload {
  return {
    protocolVersion: API_PROTOCOL_VERSION,
    backend: 'wgpu',
    executionMode: 'interpreter',
    width: 1280,
    height: 720,
    fps: 60,
    startTime: 0,
    duration: 30,
    wholeChart: true,
    videoCrf: 18,
    playbackSpeed: 1,
    audioSpeedMode: 'preserve-pitch',
    hudMode: 'faithful',
    bgmVolume: 1,
    sfxVolume: 1,
    mvEnabled: true,
    mvBackground: 100,
    hwMvDecode: true,
    hwVideoEncode: true,
    experimentalVmEnabled: false,
    watermark: {
      enabled: true,
      mode: 'stationary_bottom_left',
      showAttribution: true
    },
    presentation: defaultChartPresentationConfig(),
    ...overrides
  };
}

function sampleBundle(): ChartResourceBundle {
  return {
    engine: { kind: 'path_token', token: 'engine-tok', label: 'Next Sekai Engine' },
    resources: { kind: 'path_token', token: 'res-tok', label: 'Skin.scp' },
    level: { kind: 'path_token', token: 'lvl-tok', label: 'Chart.json.gz' }
  };
}

/**
 * Compute a deterministic synthetic RGB24 frame signature derived from every
 * active preview input (stage, timestamp, dimensions, settings, watermark,
 * presentation) so any stale-frame regression is caught immediately.
 */
function synthesizeFrameBytes(
  width: number,
  height: number,
  stage: PreviewStage,
  timeSeconds: number,
  config: RenderConfigPayload,
  watermark: WatermarkConfigSummary,
  presentation: ChartPresentationConfig
): Uint8Array {
  const bytes = new Uint8Array(width * height * 3);
  const stageCode = stage === 'intro' ? 37 : stage === 'gameplay' ? 91 : 173;
  const timeByte = Math.round(timeSeconds * 60) & 0xff;
  const settingsByte =
    ((config.hudMode === 'fast' ? 19 : 7) ^
      Math.round(config.mvBackground) ^
      (config.mvEnabled ? 0x55 : 0x00) ^
      (config.width & 0xff) ^
      (config.height & 0xff)) &
    0xff;
  const wmByte =
    ((watermark.enabled ? 0x41 : 0x02) ^
      (watermark.mode === 'moving_background' ? 0x20 : 0x00) ^
      ((watermark.text?.length ?? 0) * 13)) &
    0xff;
  const presByte =
    ((presentation.enabled ? 0x83 : 0x04) ^
      (presentation.introEnabled ? 0x10 : 0x00) ^
      (presentation.resultsEnabled ? 0x20 : 0x00) ^
      Math.round(presentation.intro.durationSeconds * 10)) &
    0xff;

  bytes[0] = stageCode;
  bytes[1] = timeByte;
  bytes[2] = settingsByte;
  const mid = Math.floor((width * height) / 2) * 3;
  bytes[mid] = wmByte;
  bytes[mid + 1] = presByte;
  bytes[mid + 2] = (stageCode ^ timeByte ^ settingsByte ^ wmByte ^ presByte) & 0xff;
  return bytes;
}

interface HeadlessPreviewHarness {
  adapter: RendererBackendAdapter;
  clock: VirtualClock;
  tick(deltaSeconds: number): PreviewState;
  disposedCount(): number;
}

function createHeadlessPreviewHarness(clock: VirtualClock): HeadlessPreviewHarness {
  const caps: RendererCapabilities = {
    protocolVersion: API_PROTOCOL_VERSION,
    rendererVersion: '1.2.0',
    platform: 'browser',
    backends: ['cpu', 'webgpu'],
    executionModes: ['interpreter'],
    hudModes: ['faithful', 'fast'],
    hwMvDecode: false,
    hwVideoEncode: false,
    directNvenc: false,
    filesystemAccess: false,
    experimentalVm: false,
    additiveParticles: true,
    chartPresentation: true,
    watermark: true,
    maxResolution: { width: 3840, height: 2160 },
    maxFps: 120
  };

  let loaded: ChartLoadResult | null = null;
  let initialized = false;
  let disposed = false;
  let disposedCount = 0;
  let playing = false;
  let stage: PreviewStage = 'gameplay';
  let currentTimeSeconds = 0;
  let width = 1280;
  let height = 720;
  let lastPlayClock = 0;
  let config: RenderConfigPayload = sampleConfig();
  let watermark: WatermarkConfigSummary = {
    enabled: true,
    mode: 'stationary_bottom_left',
    showAttribution: true
  };
  let presentation: ChartPresentationConfig = defaultChartPresentationConfig();
  const listeners = new Set<(event: RendererApiEvent) => void>();

  const requireReady = () => {
    if (disposed) {
      throw createApiError('not_loaded', 'Preview has been disposed', false);
    }
    if (!initialized) {
      throw createApiError('not_loaded', 'Preview is not initialized', true);
    }
  };

  const clampTime = (t: number) => {
    const max = loaded?.durationSeconds ?? 0;
    return Math.min(Math.max(0, t), max);
  };

  const syncFromClock = () => {
    if (playing && initialized && !disposed) {
      const now = clock.now();
      const delta = Math.max(0, now - lastPlayClock);
      lastPlayClock = now;
      currentTimeSeconds = clampTime(currentTimeSeconds + delta * config.playbackSpeed);
    }
  };

  const snapshot = (): PreviewState => ({
    initialized,
    playing,
    stage,
    currentTimeSeconds,
    width,
    height
  });

  const adapter: RendererBackendAdapter = {
    async getCapabilities() {
      return structuredClone(caps);
    },

    async loadChartResources(bundle: ChartResourceBundle) {
      if (!bundle.engine || !bundle.resources || !bundle.level) {
        throw createApiError('invalid_argument', 'engine, resources, and level are required', true);
      }
      disposed = false;
      loaded = {
        chartId: 'headless-chart-001',
        durationSeconds: 30,
        title: 'Deterministic Test Chart',
        artists: 'Sono Test',
        difficulty: 'Master',
        level: '30',
        warnings: []
      };
      return structuredClone(loaded);
    },

    async previewInit(options: PreviewInitOptions) {
      if (!loaded) {
        throw createApiError('not_loaded', 'Chart must be loaded before previewInit', true);
      }
      disposed = false;
      initialized = true;
      playing = false;
      stage = options.stage ?? 'gameplay';
      width = options.width;
      height = options.height;
      currentTimeSeconds = clampTime(options.initialTimeSeconds ?? 0);
      lastPlayClock = clock.now();
      return snapshot();
    },

    async previewPlay() {
      requireReady();
      playing = true;
      lastPlayClock = clock.now();
      return snapshot();
    },

    async previewPause() {
      requireReady();
      syncFromClock();
      playing = false;
      return snapshot();
    },

    async previewSeek(timeSeconds: number) {
      requireReady();
      if (!Number.isFinite(timeSeconds) || timeSeconds < 0) {
        throw createApiError('invalid_argument', 'seek time must be finite and >= 0', true);
      }
      currentTimeSeconds = clampTime(timeSeconds);
      lastPlayClock = clock.now();
      return snapshot();
    },

    async previewResize(nextWidth: number, nextHeight: number) {
      requireReady();
      if (!Number.isInteger(nextWidth) || nextWidth <= 0 || !Number.isInteger(nextHeight) || nextHeight <= 0) {
        throw createApiError('invalid_argument', 'dimensions must be positive integers', true);
      }
      width = nextWidth;
      height = nextHeight;
      return snapshot();
    },

    async setSettings(nextConfig: RenderConfigPayload) {
      requireReady();
      const errors = validateRenderConfigPayload(nextConfig);
      if (errors.length > 0) {
        throw createApiError('invalid_config', errors.join('; '), true, { errors });
      }
      syncFromClock();
      config = structuredClone(nextConfig);
    },

    async setWatermark(nextWatermark: WatermarkConfigSummary) {
      requireReady();
      syncFromClock();
      watermark = structuredClone(nextWatermark);
    },

    async setPresentation(nextPresentation: ChartPresentationConfig) {
      requireReady();
      syncFromClock();
      presentation = structuredClone(nextPresentation);
    },

    async setPreviewStage(nextStage: PreviewStage) {
      requireReady();
      syncFromClock();
      stage = nextStage;
      return snapshot();
    },

    async captureFrame(): Promise<CapturedFrame> {
      requireReady();
      syncFromClock();
      return {
        width,
        height,
        timeSeconds: currentTimeSeconds,
        stage,
        format: 'rgb24',
        bytes: synthesizeFrameBytes(width, height, stage, currentTimeSeconds, config, watermark, presentation)
      };
    },

    async previewDispose() {
      if (disposed) return;
      playing = false;
      initialized = false;
      disposed = true;
      disposedCount += 1;
      listeners.clear();
    },

    async listProfiles(): Promise<RenderProfile[]> {
      return [];
    },
    async saveProfile(profile: RenderProfile) {
      return structuredClone(profile);
    },
    async deleteProfile() {},
    async submitExport() {
      return { jobId: 'unused' };
    },
    async cancelExport() {
      return { cancelled: false };
    },
    async getDiagnostics(): Promise<DiagnosticsSnapshot> {
      return {
        protocolVersion: API_PROTOCOL_VERSION,
        activeJobs: 0,
        warnings: [],
        lastError: null,
        hwAccelerationActive: { hwMvDecode: false, hwVideoEncode: false }
      };
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    }
  };

  assertCompleteAdapter(adapter);

  return {
    adapter,
    clock,
    tick(deltaSeconds: number) {
      clock.advance(deltaSeconds);
      syncFromClock();
      return snapshot();
    },
    disposedCount() {
      return disposedCount;
    }
  };
}

test('headless preview initializes deterministically, plays, pauses, resumes, and seeks', async () => {
  const clock = new VirtualClock();
  const harness = createHeadlessPreviewHarness(clock);
  const { adapter } = harness;

  const loaded = await adapter.loadChartResources(sampleBundle());
  assert.equal(loaded.durationSeconds, 30);

  const init = await adapter.previewInit({ width: 1280, height: 720, initialTimeSeconds: 0 });
  assert.equal(init.initialized, true);
  assert.equal(init.playing, false);
  assert.equal(init.currentTimeSeconds, 0);

  // Start playback and advance virtual clock.
  await adapter.previewPlay();
  assert.equal(harness.tick(2.5).currentTimeSeconds, 2.5);

  // Pause holds time steady even as virtual clock advances.
  assert.equal((await adapter.previewPause()).currentTimeSeconds, 2.5);
  assert.equal(harness.tick(5.0).currentTimeSeconds, 2.5);

  // Resume continues cleanly from 2.5s.
  await adapter.previewPlay();
  assert.equal(harness.tick(1.5).currentTimeSeconds, 4.0);

  // Repeated seeks: forward, backward, exact boundary, clamped beyond duration.
  assert.equal((await adapter.previewSeek(12.0)).currentTimeSeconds, 12.0);
  assert.equal((await adapter.previewSeek(0.0)).currentTimeSeconds, 0.0);
  assert.equal((await adapter.previewSeek(30.0)).currentTimeSeconds, 30.0);
  assert.equal((await adapter.previewSeek(99.0)).currentTimeSeconds, 30.0);

  await assert.rejects(
    () => adapter.previewSeek(-1.0),
    (err: unknown) => isApiError(err) && err.code === 'invalid_argument'
  );
});

test('dynamic settings, watermark, and presentation updates reflect immediately in captured frames', async () => {
  const clock = new VirtualClock();
  const harness = createHeadlessPreviewHarness(clock);
  const { adapter } = harness;

  await adapter.loadChartResources(sampleBundle());
  await adapter.previewInit({ width: 640, height: 360, stage: 'gameplay', initialTimeSeconds: 5.0 });

  const baseline = await adapter.captureFrame();

  // While paused: update render settings -> frame changes.
  await adapter.setSettings(sampleConfig({ hudMode: 'fast', mvBackground: 50 }));
  const afterSettings = await adapter.captureFrame();
  assert.notDeepEqual(afterSettings.bytes, baseline.bytes);

  // While paused: update watermark -> frame changes.
  await adapter.setWatermark({ enabled: true, mode: 'moving_background', text: 'Sono' });
  const afterWatermark = await adapter.captureFrame();
  assert.notDeepEqual(afterWatermark.bytes, afterSettings.bytes);

  // While playing: update presentation -> frame changes without stale bytes.
  await adapter.previewPlay();
  harness.tick(1.0);
  const beforePresentation = await adapter.captureFrame();
  const nextPresentation = defaultChartPresentationConfig();
  nextPresentation.enabled = true;
  nextPresentation.intro.durationSeconds = 2.0;
  await adapter.setPresentation(nextPresentation);
  const afterPresentation = await adapter.captureFrame();
  assert.notDeepEqual(afterPresentation.bytes, beforePresentation.bytes);
});

test('stage switching (intro, gameplay, results) and aspect/resolution matrix work cleanly', async () => {
  const clock = new VirtualClock();
  const harness = createHeadlessPreviewHarness(clock);
  const { adapter } = harness;

  await adapter.loadChartResources(sampleBundle());
  await adapter.previewInit({ width: 1280, height: 720, stage: 'intro', initialTimeSeconds: 1.0 });

  const stageFrames: CapturedFrame[] = [];
  for (const stage of ['intro', 'gameplay', 'results'] as const) {
    assert.equal((await adapter.setPreviewStage(stage)).stage, stage);
    const frame = await adapter.captureFrame();
    assert.equal(frame.stage, stage);
    stageFrames.push(frame);
  }
  assert.notDeepEqual(stageFrames[0].bytes, stageFrames[1].bytes);
  assert.notDeepEqual(stageFrames[1].bytes, stageFrames[2].bytes);
  assert.notDeepEqual(stageFrames[0].bytes, stageFrames[2].bytes);

  for (const [w, h] of [
    [1920, 1080],
    [1280, 720],
    [1024, 768],
    [640, 360]
  ] as const) {
    const resized = await adapter.previewResize(w, h);
    assert.equal(resized.width, w);
    assert.equal(resized.height, h);
    const frame = await adapter.captureFrame();
    assert.equal(frame.width, w);
    assert.equal(frame.height, h);
    assert.equal(frame.bytes.length, w * h * 3);
  }
});

test('previewDispose releases resources idempotently and rejects post-dispose operations', async () => {
  const clock = new VirtualClock();
  const harness = createHeadlessPreviewHarness(clock);
  const { adapter } = harness;

  await adapter.loadChartResources(sampleBundle());
  await adapter.previewInit({ width: 640, height: 360 });
  await adapter.previewPlay();

  await adapter.previewDispose();
  await adapter.previewDispose();
  assert.equal(harness.disposedCount(), 1, 'dispose must be idempotent');

  for (const op of [
    () => adapter.previewPlay(),
    () => adapter.previewPause(),
    () => adapter.previewSeek(1.0),
    () => adapter.previewResize(800, 600),
    () => adapter.setPreviewStage('intro'),
    () => adapter.setSettings(sampleConfig()),
    () => adapter.setWatermark({ enabled: false, mode: 'stationary_bottom_left' }),
    () => adapter.setPresentation(defaultChartPresentationConfig()),
    () => adapter.captureFrame()
  ]) {
    await assert.rejects(op, (err: unknown) => isApiError(err) && err.code === 'not_loaded');
  }
});

test('headless preview controlled-clock playback composites real replay-touch rings deterministically', async () => {
  const clock = new VirtualClock();
  const harness = createHeadlessPreviewHarness(clock);
  const { adapter } = harness;
  const [w, h] = [160, 120];
  const track: ReplayTouchTrack = {
    playArea: { width: 16, height: 9 },
    touches: [{ startTime: 1.0, lifetime: 1.0, x: 0.0, y: 0.0 }]
  };
  const overlay = createReplayTouchOverlay(track, {
    enabled: true,
    opacity: 0.65,
    radius: 28,
    thickness: 4
  });

  await adapter.loadChartResources(sampleBundle());
  await adapter.previewInit({ width: w, height: h, initialTimeSeconds: 0 });
  const captureWithOverlay = async () => {
    const frame = await adapter.captureFrame();
    const rgb = frame.bytes.slice();
    overlay.applyToRgb24(rgb, w, h, frame.timeSeconds);
    return { time: frame.timeSeconds, rgb };
  };

  const ringIdx = (Math.floor(h / 2) * w + (Math.floor(w / 2) + 28)) * 3;
  const centerIdx = (Math.floor(h / 2) * w + Math.floor(w / 2)) * 3;

  // play -> advance(0.5s) (before touch)
  await adapter.previewPlay();
  harness.tick(0.5);
  const t05 = await captureWithOverlay();
  assert.equal(t05.time, 0.5);
  assert.equal(t05.rgb[ringIdx], 0);

  // advance(1.0s) -> t=1.5s (touch active, ring composited, center transparent)
  harness.tick(1.0);
  const t15 = await captureWithOverlay();
  assert.equal(t15.time, 1.5);
  assert.ok(t15.rgb[ringIdx] > 100 && t15.rgb[ringIdx] < 160);
  assert.equal(t15.rgb[centerIdx], 0);

  // pause -> advance clock -> time frozen, identical ring pixels
  await adapter.previewPause();
  harness.tick(5.0);
  const t15Paused = await captureWithOverlay();
  assert.equal(t15Paused.time, 1.5);
  assert.deepEqual(t15Paused.rgb, t15.rgb);

  // seek past touch -> ring gone, seek back -> bit-identical to t=1.5s
  await adapter.previewSeek(2.5);
  const t25 = await captureWithOverlay();
  assert.equal(t25.rgb[ringIdx], 0);

  await adapter.previewSeek(1.5);
  const t15Sought = await captureWithOverlay();
  assert.deepEqual(t15Sought.rgb, t15.rgb);
});

test('headless preview dynamic watermark updates exercise real WatermarkTypographyCache and renderWatermarkTextOnContext', async () => {
  const cache = new WatermarkTypographyCache<string>(4);
  const drawnFonts: string[] = [];
  const drawnTexts: string[] = [];
  const mockCtx = {
    font: '',
    fillStyle: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    globalAlpha: 1,
    save() {},
    restore() {},
    translate() {},
    rotate() {},
    scale() {},
    measureText(text: string) {
      return { width: text.length * 14 };
    },
    fillText(text: string) {
      drawnFonts.push(mockCtx.font);
      drawnTexts.push(text);
    }
  } as unknown as CanvasRenderingContext2D;

  const renderFor = (text: string, fontSize: number, resScale: number) =>
    cache.getOrCreate(text, fontSize, resScale, () => {
      renderWatermarkTextOnContext(mockCtx, Math.round(1280 * resScale), Math.round(720 * resScale), {
        text,
        fontSize: fontSize * resScale,
        opacity: 0.72
      });
      return `${text}@${fontSize}@${resScale}`;
    });

  // Initial miss, repeated identical frame hits cache without redrawing.
  renderFor('Sono-Renderer', 24, 1.0);
  renderFor('Sono-Renderer', 24, 1.0);
  assert.equal(cache.stats().misses, 1);
  assert.equal(cache.stats().hits, 1);
  assert.equal(drawnTexts.length, 1);
  assert.ok(drawnFonts[0].includes(`${WATERMARK_FONT_WEIGHT}`));
  assert.ok(drawnFonts[0].includes('Noto Sans JP'));

  // Text change invalidates cache.
  renderFor('テスト', 24, 1.0);
  assert.equal(cache.stats().misses, 2);
  assert.equal(drawnTexts.length, 2);

  // Resolution change invalidates cache.
  renderFor('テスト', 24, 1.5);
  assert.equal(cache.stats().misses, 3);
  assert.equal(drawnTexts.length, 3);
});

test('headless preview switches stages (intro, gameplay, results), aspect modes (16:9, 4:3, auto), and disposes idempotently', async () => {
  const clock = new VirtualClock();
  const harness = createHeadlessPreviewHarness(clock);
  const { adapter } = harness;

  await adapter.loadChartResources(sampleBundle());
  await adapter.previewInit({ width: 1280, height: 720, stage: 'intro', initialTimeSeconds: 0.5 });

  const aspectModes: readonly AspectMode[] = ['16:9', '4:3', 'auto'];
  const stageSignatures = new Set<string>();

  for (const mode of aspectModes) {
    const layout = computeAspectLayout(mode === '4:3' ? 1440 : 1920, 1080, mode);
    if (mode === 'auto') {
      assert.equal(layout.autoScaling, true);
      assert.ok(layout.warning && layout.warning.includes('ULTRA EXPERIMENTAL'));
    } else if (mode === '4:3') {
      assert.equal(layout.isFourThree, true);
      assert.equal(layout.offsetY, 135);
    } else {
      assert.equal(layout.isFourThree, false);
      assert.equal(layout.offsetY, 0);
    }

    await adapter.previewResize(
      Math.round(layout.referenceWidth),
      Math.round(layout.referenceHeight)
    );
    for (const stage of ['intro', 'gameplay', 'results'] as const) {
      await adapter.setPreviewStage(stage);
      const frame = await adapter.captureFrame();
      assert.equal(frame.stage, stage);
      stageSignatures.add(`${mode}:${stage}:${frame.bytes[0]}:${frame.bytes[2]}`);
    }
  }

  assert.equal(stageSignatures.size, 9);
  await adapter.previewDispose();
  await adapter.previewDispose();
  assert.equal(harness.disposedCount(), 1);
});
