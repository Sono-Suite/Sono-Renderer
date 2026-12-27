import test from 'node:test';
import assert from 'node:assert/strict';
import {
  API_PROTOCOL_VERSION,
  REQUIRED_API_METHODS,
  assertCompleteAdapter,
  createApiError,
  findMissingApiMethods,
  isApiError,
  isCapabilitySupported,
  validateRenderConfigPayload,
  type ApiError,
  type ChartLoadResult,
  type ChartResourceBundle,
  type DiagnosticsSnapshot,
  type ExportJobId,
  type ExportSubmitRequest,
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
  createBrowserRendererAdapter,
  type BrowserWorkerClientLike
} from '../src/lib/renderer/browser-adapter.ts';

function sampleConfig(overrides: Partial<RenderConfigPayload> = {}): RenderConfigPayload {
  return {
    protocolVersion: API_PROTOCOL_VERSION,
    backend: 'wgpu',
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
    mvBackground: 100,
    hwMvDecode: true,
    hwVideoEncode: true,
    experimentalVmEnabled: false,
    additiveParticles: false,
    watermark: {
      enabled: true,
      mode: 'default',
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

interface MockAdapterOptions {
  capabilities?: Partial<RendererCapabilities>;
}

/**
 * Reference conforming mock adapter. Future `BrowserAdapter` and
 * `DesktopAdapter` implementations can be checked with the same assertions.
 */
function createMockRendererAdapter(opts: MockAdapterOptions = {}): RendererBackendAdapter {
  const caps: RendererCapabilities = {
    protocolVersion: API_PROTOCOL_VERSION,
    rendererVersion: '1.2.0',
    platform: 'desktop',
    backends: ['cpu', 'wgpu'],
    executionModes: ['interpreter', 'sono-gcc'],
    hudModes: ['faithful', 'fast'],
    hwMvDecode: true,
    hwVideoEncode: true,
    directNvenc: true,
    filesystemAccess: true,
    experimentalVm: false,
    additiveParticles: true,
    chartPresentation: true,
    watermark: true,
    maxResolution: { width: 8192, height: 8192 },
    maxFps: 240,
    ...opts.capabilities
  };

  let loaded: ChartLoadResult | null = null;
  let preview: PreviewState = {
    initialized: false,
    playing: false,
    stage: 'gameplay',
    currentTimeSeconds: 0,
    width: 1280,
    height: 720
  };
  let currentConfig: RenderConfigPayload = sampleConfig();
  let currentWatermark: WatermarkConfigSummary = {
    enabled: true,
    mode: 'default'
  };
  let currentPresentation: ChartPresentationConfig = defaultChartPresentationConfig();
  const profiles = new Map<string, RenderProfile>();
  const listeners = new Set<(event: RendererApiEvent) => void>();
  const warnings: string[] = [];
  let lastError: ApiError | null = null;
  let jobCounter = 0;
  const jobs = new Map<ExportJobId, { cancelled: boolean; terminal: boolean }>();

  const emit = (event: RendererApiEvent) => {
    for (const listener of listeners) {
      listener(event);
    }
  };

  return {
    async getCapabilities() {
      return structuredClone(caps);
    },

    async loadChartResources(bundle: ChartResourceBundle) {
      if (!bundle.engine || !bundle.resources || !bundle.level) {
        const err = createApiError('invalid_argument', 'engine, resources, and level are required', true);
        lastError = err;
        throw err;
      }
      loaded = {
        chartId: 'chart-001',
        durationSeconds: 120,
        title: 'Test Chart',
        artists: 'Composer',
        difficulty: 'Master',
        level: '31',
        warnings: []
      };
      return structuredClone(loaded);
    },

    async previewInit(options: PreviewInitOptions) {
      if (!loaded) {
        const err = createApiError('not_loaded', 'Load chart resources before initializing preview', true);
        lastError = err;
        throw err;
      }
      preview = {
        initialized: true,
        playing: false,
        stage: options.stage ?? 'gameplay',
        currentTimeSeconds: Math.max(0, options.initialTimeSeconds ?? 0),
        width: options.width,
        height: options.height
      };
      return { ...preview };
    },

    async previewPlay() {
      if (!preview.initialized) throw createApiError('not_loaded', 'Preview not initialized', true);
      preview.playing = true;
      return { ...preview };
    },

    async previewPause() {
      if (!preview.initialized) throw createApiError('not_loaded', 'Preview not initialized', true);
      preview.playing = false;
      return { ...preview };
    },

    async previewSeek(timeSeconds: number) {
      if (!preview.initialized) throw createApiError('not_loaded', 'Preview not initialized', true);
      if (!Number.isFinite(timeSeconds) || timeSeconds < 0) {
        throw createApiError('invalid_argument', 'seek time must be finite and >= 0', true);
      }
      preview.currentTimeSeconds = timeSeconds;
      return { ...preview };
    },

    async previewResize(width: number, height: number) {
      if (!preview.initialized) throw createApiError('not_loaded', 'Preview not initialized', true);
      preview.width = width;
      preview.height = height;
      return { ...preview };
    },

    async setSettings(config: RenderConfigPayload) {
      const errors = validateRenderConfigPayload(config);
      if (errors.length > 0) {
        const err = createApiError('invalid_config', errors.join('; '), true, { errors });
        lastError = err;
        throw err;
      }
      if (config.experimentalVmEnabled && !isCapabilitySupported(caps, 'experimentalVm')) {
        const err = createApiError('unsupported_capability', 'experimentalVm is not supported on this adapter', true);
        lastError = err;
        throw err;
      }
      currentConfig = structuredClone(config);
    },

    async setWatermark(config: WatermarkConfigSummary) {
      if (!isCapabilitySupported(caps, 'watermark')) {
        throw createApiError('unsupported_capability', 'watermark is not supported on this adapter', true);
      }
      currentWatermark = structuredClone(config);
    },

    async setPresentation(config: ChartPresentationConfig) {
      if (!isCapabilitySupported(caps, 'chartPresentation')) {
        throw createApiError('unsupported_capability', 'chartPresentation is not supported on this adapter', true);
      }
      currentPresentation = structuredClone(config);
    },

    async setPreviewStage(stage: PreviewStage) {
      if (!preview.initialized) throw createApiError('not_loaded', 'Preview not initialized', true);
      preview.stage = stage;
      return { ...preview };
    },

    async captureFrame() {
      if (!preview.initialized) throw createApiError('not_loaded', 'Preview not initialized', true);
      return {
        width: preview.width,
        height: preview.height,
        timeSeconds: preview.currentTimeSeconds,
        stage: preview.stage,
        format: 'rgb24',
        bytes: new Uint8Array(preview.width * preview.height * 3)
      };
    },

    async previewDispose() {
      preview.initialized = false;
      preview.playing = false;
    },

    async listProfiles() {
      return [...profiles.values()].map((p) => structuredClone(p));
    },

    async saveProfile(profile: RenderProfile) {
      const errors = validateRenderConfigPayload(profile.config);
      if (errors.length > 0) {
        throw createApiError('invalid_config', errors.join('; '), true, { errors });
      }
      const saved = structuredClone(profile);
      profiles.set(saved.id, saved);
      return structuredClone(saved);
    },

    async deleteProfile(id: string) {
      if (!profiles.delete(id)) {
        throw createApiError('not_found', `Profile not found: ${id}`, true);
      }
    },

    async submitExport(request: ExportSubmitRequest) {
      if (!loaded) {
        const err = createApiError('not_loaded', 'Load chart resources before exporting', true);
        lastError = err;
        throw err;
      }
      const errors = validateRenderConfigPayload(request.config);
      if (errors.length > 0) {
        const err = createApiError('invalid_config', errors.join('; '), true, { errors });
        lastError = err;
        throw err;
      }
      if (request.config.experimentalVmEnabled && !isCapabilitySupported(caps, 'experimentalVm')) {
        const err = createApiError('unsupported_capability', 'experimentalVm is not supported', true);
        lastError = err;
        throw err;
      }

      const jobId = `job-${++jobCounter}`;
      const state = { cancelled: false, terminal: false };
      jobs.set(jobId, state);

      setTimeout(() => {
        if (state.terminal) return;
        emit({
          protocolVersion: API_PROTOCOL_VERSION,
          event: 'started',
          jobId,
          width: request.config.width,
          height: request.config.height,
          fps: request.config.fps
        });
        emit({
          protocolVersion: API_PROTOCOL_VERSION,
          event: 'progress',
          jobId,
          phase: 'rendering',
          completedFrames: 30,
          totalFrames: 60,
          percentage: 50,
          elapsedSeconds: 0.5,
          framesPerSecond: 60,
          etaSeconds: 0.5
        });
        if (state.cancelled) {
          state.terminal = true;
          emit({
            protocolVersion: API_PROTOCOL_VERSION,
            event: 'cancelled',
            jobId,
            completedFrames: 30
          });
          return;
        }
        state.terminal = true;
        emit({
          protocolVersion: API_PROTOCOL_VERSION,
          event: 'completed',
          jobId,
          submittedFrames: 60,
          durationSeconds: 1.0,
          rgbSha1: '0000000000000000000000000000000000000000'
        });
      }, 0);

      void currentConfig;
      void currentWatermark;
      void currentPresentation;
      return { jobId };
    },

    async cancelExport(jobId: ExportJobId) {
      const state = jobs.get(jobId);
      if (!state || state.terminal) {
        return { cancelled: false };
      }
      state.cancelled = true;
      return { cancelled: true };
    },

    async getDiagnostics(): Promise<DiagnosticsSnapshot> {
      return {
        protocolVersion: API_PROTOCOL_VERSION,
        activeJobs: [...jobs.values()].filter((j) => !j.terminal).length,
        warnings: [...warnings],
        lastError: lastError ? { ...lastError } : null,
        hwAccelerationActive: {
          hwMvDecode: caps.hwMvDecode && currentConfig.hwMvDecode,
          hwVideoEncode: caps.hwVideoEncode && currentConfig.hwVideoEncode
        }
      };
    },

    subscribe(listener: (event: RendererApiEvent) => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    }
  };
}

test('assertCompleteAdapter detects missing or invalid adapter methods', () => {
  const adapter = createMockRendererAdapter();
  assert.doesNotThrow(() => assertCompleteAdapter(adapter));
  assert.deepEqual(findMissingApiMethods(adapter), []);

  assert.deepEqual(findMissingApiMethods(null), [...REQUIRED_API_METHODS]);
  const partial: Partial<RendererBackendAdapter> = {
    getCapabilities: adapter.getCapabilities
  };
  const missing = findMissingApiMethods(partial);
  assert.ok(missing.includes('submitExport'));
  assert.ok(missing.includes('cancelExport'));
  assert.throws(() => assertCompleteAdapter(partial), (err: unknown) => {
    return isApiError(err) && err.code === 'internal_error';
  });
});

test('config, watermark, presentation, and profile payloads round-trip cleanly via JSON', async () => {
  const adapter = createMockRendererAdapter();
  const cfg = sampleConfig();
  cfg.presentation!.enabled = true;
  cfg.presentation!.intro = { durationSeconds: 2.0, transitionSeconds: 0.4 };

  const roundTripped: RenderConfigPayload = JSON.parse(JSON.stringify(cfg));
  assert.deepEqual(validateRenderConfigPayload(roundTripped), []);
  assert.deepEqual(roundTripped, cfg);

  const saved = await adapter.saveProfile({
    id: 'p1',
    name: 'Master 1080p60',
    updatedAtIso: '2026-12-26T00:00:00Z',
    config: roundTripped
  });
  assert.deepEqual(saved.config, roundTripped);
  assert.equal((await adapter.listProfiles()).length, 1);

  await adapter.deleteProfile('p1');
  assert.equal((await adapter.listProfiles()).length, 0);
  await assert.rejects(() => adapter.deleteProfile('p1'), (err: unknown) => {
    return isApiError(err) && err.code === 'not_found';
  });
});

test('capability gating explicitly rejects unsupported features instead of silently ignoring', async () => {
  const adapter = createMockRendererAdapter({
    capabilities: { experimentalVm: false, chartPresentation: false, watermark: false }
  });
  const caps = await adapter.getCapabilities();
  assert.equal(caps.protocolVersion, API_PROTOCOL_VERSION);
  assert.equal(isCapabilitySupported(caps, 'experimentalVm'), false);

  await assert.rejects(
    () => adapter.setSettings(sampleConfig({ experimentalVmEnabled: true })),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
  await assert.rejects(
    () => adapter.setPresentation(defaultChartPresentationConfig()),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
  await assert.rejects(
    () => adapter.setWatermark({ enabled: true, mode: 'default' }),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
});

test('preview lifecycle covers init, play, pause, seek, resize, stage switch, capture, and dispose', async () => {
  const adapter = createMockRendererAdapter();
  await assert.rejects(
    () => adapter.previewInit({ width: 640, height: 360 }),
    (err: unknown) => isApiError(err) && err.code === 'not_loaded'
  );

  await adapter.loadChartResources(sampleBundle());
  const initState = await adapter.previewInit({ width: 640, height: 360, stage: 'intro' });
  assert.equal(initState.initialized, true);
  assert.equal(initState.stage, 'intro');

  assert.equal((await adapter.previewPlay()).playing, true);
  assert.equal((await adapter.previewPause()).playing, false);
  assert.equal((await adapter.previewSeek(12.5)).currentTimeSeconds, 12.5);
  assert.equal((await adapter.previewResize(1280, 720)).width, 1280);
  assert.equal((await adapter.setPreviewStage('results')).stage, 'results');

  const frame = await adapter.captureFrame();
  assert.equal(frame.width, 1280);
  assert.equal(frame.height, 720);
  assert.equal(frame.stage, 'results');
  assert.equal(frame.bytes.length, 1280 * 720 * 3);

  await adapter.previewDispose();
  await assert.rejects(
    () => adapter.captureFrame(),
    (err: unknown) => isApiError(err) && err.code === 'not_loaded'
  );
});

test('export event ordering emits started -> progress -> completed with hashes', async () => {
  const adapter = createMockRendererAdapter();
  await adapter.loadChartResources(sampleBundle());

  const events: RendererApiEvent[] = [];
  const unsubscribe = adapter.subscribe((event) => events.push(event));

  const { jobId } = await adapter.submitExport({ config: sampleConfig() });
  await new Promise((resolve) => setTimeout(resolve, 10));
  unsubscribe();

  assert.deepEqual(
    events.map((e) => e.event),
    ['started', 'progress', 'completed']
  );
  assert.equal(events[0].protocolVersion, API_PROTOCOL_VERSION);
  assert.equal('jobId' in events[0] ? events[0].jobId : '', jobId);
  assert.equal(events[2].event === 'completed' ? events[2].submittedFrames : 0, 60);
  assert.equal((await adapter.getDiagnostics()).activeJobs, 0);
});

test('cancellation produces terminal cancelled event and never emits completed', async () => {
  const adapter = createMockRendererAdapter();
  await adapter.loadChartResources(sampleBundle());

  const events: RendererApiEvent[] = [];
  const unsubscribe = adapter.subscribe((event) => events.push(event));

  const { jobId } = await adapter.submitExport({ config: sampleConfig() });
  const cancelResult = await adapter.cancelExport(jobId);
  assert.equal(cancelResult.cancelled, true);

  await new Promise((resolve) => setTimeout(resolve, 10));
  unsubscribe();

  assert.deepEqual(
    events.map((e) => e.event),
    ['started', 'progress', 'cancelled']
  );
  assert.equal((await adapter.cancelExport(jobId)).cancelled, false);
});

test('invalid config is rejected with typed invalid_config error', async () => {
  const adapter = createMockRendererAdapter();
  await adapter.loadChartResources(sampleBundle());

  const invalid = sampleConfig({ width: 0, fps: 999, bgmVolume: 2.0 });
  const errors = validateRenderConfigPayload(invalid);
  assert.ok(errors.length >= 3);

  await assert.rejects(
    () => adapter.submitExport({ config: invalid }),
    (err: unknown) => isApiError(err) && err.code === 'invalid_config'
  );
});

test('real BrowserRendererAdapter satisfies full contract, capability gating, ordering, and errors', async () => {
  const calls: string[] = [];
  const mockClient: BrowserWorkerClientLike = {
    ready: Promise.resolve(),
    backend: 'cpu',
    async loadEngine() { calls.push('loadEngine'); },
    async loadLevel() { calls.push('loadLevel'); },
    async loadResources() { calls.push('loadResources'); },
    async loadMv() { calls.push('loadMv'); },
    async clearMv() { calls.push('clearMv'); },
    async setMvOptions() { calls.push('setMvOptions'); },
    async setChartPresentationJson() {},
    async setPresentationOptions() { calls.push('setPresentationOptions'); },
    async watermarkConfigSupported() { return false; },
    async setWatermarkConfigJson() {},
    async setWatermarkEnabled() { calls.push('setWatermarkEnabled'); },
    async renderFrame(_frameIndex, _fps, width, height) {
      calls.push('renderFrame');
      return {
        width,
        height,
        rgb: new Uint8Array(width * height * 3).buffer,
        summary: {} as import('../src/lib/renderer/client.ts').RendererSummary,
        audioEvents: [],
        scheduledLifeChanges: [],
        backend: 'cpu'
      };
    },
    async chartEndEvidence() {
      calls.push('chartEndEvidence');
      return { scheduleEnd: 10 };
    },
    cancelPending() { calls.push('cancelPending'); },
    dispose() { calls.push('dispose'); }
  };

  const adapter = createBrowserRendererAdapter(mockClient, { rendererVersion: '1.2.0' });
  assertCompleteAdapter(adapter);

  const caps = await adapter.getCapabilities();
  assert.equal(caps.platform, 'browser');
  assert.equal(caps.protocolVersion, API_PROTOCOL_VERSION);
  assert.equal(caps.directNvenc, false);
  assert.equal(caps.filesystemAccess, false);
  assert.equal(caps.experimentalVm, false);

  // Rejects native path tokens with typed unsupported_capability error.
  await assert.rejects(
    () => adapter.loadChartResources(sampleBundle()),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );

  // Accepts File handles and enforces preview lifecycle ordering.
  const file = new File([new Uint8Array([1, 2, 3])], 'sample.bin');
  await adapter.loadChartResources({
    engine: { kind: 'file', file },
    resources: { kind: 'file', file },
    level: { kind: 'file', file }
  });
  await adapter.previewInit({ width: 320, height: 180, initialTimeSeconds: 0 });
  const sought = await adapter.previewSeek(1.5);
  assert.equal(sought.currentTimeSeconds, 1.5);
  const frame = await adapter.captureFrame();
  assert.equal(frame.width, 320);
  assert.equal(frame.height, 180);

  // Rejects invalid seek time and unsupported execution mode.
  await assert.rejects(
    () => adapter.previewSeek(-1),
    (err: unknown) => isApiError(err) && err.code === 'invalid_argument'
  );
  await assert.rejects(
    () => adapter.setSettings(sampleConfig({ executionMode: 'sono-gcc' })),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );

  // Round-trips valid browser settings cleanly.
  await adapter.setSettings(sampleConfig({ backend: 'cpu', executionMode: 'interpreter' }));
  await adapter.previewDispose();
  assert.ok(calls.includes('dispose'));
});
