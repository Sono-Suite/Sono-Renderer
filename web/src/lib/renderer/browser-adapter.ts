/**
 * Thin `RendererBackendAdapter` implementation backed by `RendererWorkerClient`.
 *
 * Exposes honest browser capabilities (`directNvenc: false`,
 * `hwMvDecode: false`, `hwVideoEncode: false`, `filesystemAccess: false`,
 * `experimentalVm: false`) and throws typed `unsupported_capability` errors for
 * native-only operations instead of silently ignoring them.
 */

import {
  API_PROTOCOL_VERSION,
  createApiError,
  validateRenderConfigPayload,
  type CapturedFrame,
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
  type ResourceHandle,
  type WatermarkConfigSummary
} from './api-contract.ts';
import type { ChartPresentationConfig } from './chart-presentation.ts';
import { defaultChartPresentationConfig } from './chart-presentation.ts';
import type { BundledNextSekai, RenderedPixels } from './client.ts';
import type { ResourceSelection } from './resource-archive.ts';
import type { HudRenderMode } from './export-types.ts';
import { browserDefaultSettingValue } from './settings-schema.ts';
import {
  DEFAULT_WATERMARK_RUNTIME_SETTINGS,
  WATERMARK_MODE_IDS,
  watermarkModeSwitches,
  watermarkRuntimeConfigJson,
  watermarkRuntimeError,
  type WatermarkRuntimeSettings
} from './components/watermark-runtime.ts';

/** Structural subset of `RendererWorkerClient` required by `BrowserAdapter`. */
export interface BrowserWorkerClientLike {
  readonly ready: Promise<void>;
  backend: 'auto' | 'cpu' | 'webgpu';
  loadEngine(file: File): Promise<void>;
  loadLevel(file: File): Promise<void>;
  loadNextSekaiSkin?(file: File): Promise<void>;
  loadResources(file: File, skinName?: string, selection?: ResourceSelection, bundled?: BundledNextSekai): Promise<void>;
  loadMv(source: File | string): Promise<void>;
  clearMv(): Promise<void>;
  setMvOptions(
    enabled: boolean,
    brightnessPercent: number,
    followRuntimeBackground: boolean,
    mediaOffsetSeconds?: number
  ): Promise<void>;
  setPresentationOptions(
    enabled: boolean,
    animate: boolean,
    duration: number,
    fastHud?: boolean
  ): Promise<void>;
  setChartPresentationJson(json: string): Promise<void>;
  setWatermarkEnabled(enabled: boolean): Promise<void>;
  watermarkConfigSupported(): Promise<boolean>;
  setWatermarkConfigJson(json: string): Promise<void>;
  renderFrame(
    frameIndex: number,
    fps: number,
    width: number,
    height: number
  ): Promise<RenderedPixels>;
  chartEndEvidence(
    width: number,
    height: number
  ): Promise<{ scheduleEnd: number }>;
  cancelPending(): void;
  dispose(): void;
}

export interface BrowserAdapterOptions {
  rendererVersion?: string;
}

function requireBrowserFile(handle: ResourceHandle, field: string): File {
  if (handle.kind !== 'file') {
    throw createApiError(
      'unsupported_capability',
      `Filesystem path token for "${field}" is not supported in browser adapter; supply a File handle`,
      false,
      { field, handleKind: handle.kind }
    );
  }
  return handle.file;
}

/**
 * Legacy presentation timeline length passed as the 3rd argument of
 * `set_presentation_options`. This is NOT the intro duration: renderer-core
 * rejects non-positive values and the worker default is 180. The intro
 * duration is a separate chart-presentation setting and must never be passed here.
 */
export const PRESENTATION_TIMELINE_SECONDS = 180;

/**
 * Settings-level fields that `setSettings` on the browser adapter does not apply.
 * Returns the fields whose value differs from the browser default, so a caller
 * that sets them learns they had no effect here instead of the value vanishing silently.
 * Default values are never reported; the protocol itself is unchanged.
 */
export function findUnappliedBrowserSettings(config: RenderConfigPayload): string[] {
  const unapplied: string[] = [];
  const schemaFields: Array<[string, unknown]> = [
    ['width', config.width],
    ['height', config.height],
    ['videoCrf', config.videoCrf],
    ['bgmVolume', config.bgmVolume],
    ['sfxVolume', config.sfxVolume],
    ['hwMvDecode', config.hwMvDecode],
    ['hwVideoEncode', config.hwVideoEncode]
  ];
  for (const [id, value] of schemaFields) {
    if (value !== browserDefaultSettingValue(id)) unapplied.push(id);
  }
  if (config.playbackSpeed !== 1) unapplied.push('playbackSpeed');
  if (config.audioSpeedMode !== 'preserve-pitch') unapplied.push('audioSpeedMode');
  return unapplied;
}

/** Presentation fields the browser forwards to the worker: the on/off switch and the score-animation preset. */
const FORWARDED_PRESENTATION_PATHS: ReadonlySet<string> = new Set(['enabled', 'style.animationPreset']);

function collectPresentationDifferences(actual: unknown, expected: unknown, path: string, out: string[]): void {
  if (Array.isArray(expected)) {
    if (JSON.stringify(actual) !== JSON.stringify(expected)) out.push(path);
    return;
  }
  if (expected !== null && typeof expected === 'object') {
    const actualRecord = (actual !== null && typeof actual === 'object' ? actual : {}) as Record<string, unknown>;
    const expectedRecord = expected as Record<string, unknown>;
    const keys = new Set([...Object.keys(expectedRecord), ...Object.keys(actualRecord)]);
    for (const key of keys) {
      collectPresentationDifferences(actualRecord[key], expectedRecord[key], path ? `${path}.${key}` : key, out);
    }
    return;
  }
  if (actual !== expected) out.push(path);
}

/**
 * Chart-presentation fields that differ from the default and that the browser cannot apply.
 * Only `enabled` and `style.animationPreset` reach the renderer; intro/results timing, metadata,
 * styling and aspect layout are not rendered by the browser WASM (`chart_presentation` is not
 * compiled into renderer-core), so they are reported instead of being dropped silently.
 */
export function findUnappliedPresentationFields(config: ChartPresentationConfig): string[] {
  const differences: string[] = [];
  collectPresentationDifferences(config, defaultChartPresentationConfig(), '', differences);
  return differences.filter((path) => !FORWARDED_PRESENTATION_PATHS.has(path));
}

export function createBrowserRendererAdapter(
  client: BrowserWorkerClientLike,
  options: BrowserAdapterOptions = {}
): RendererBackendAdapter {
  const caps: RendererCapabilities = {
    protocolVersion: API_PROTOCOL_VERSION,
    rendererVersion: options.rendererVersion ?? '1.2.0',
    platform: 'browser',
    backends: ['cpu', 'webgpu'],
    executionModes: ['interpreter'],
    hudModes: ['faithful', 'fast'],
    // Capability flags come from the shared schema's browser default, so the adapter and the settings registry cannot disagree.
    hwMvDecode: browserDefaultSettingValue<boolean>('hwMvDecode'),
    hwVideoEncode: browserDefaultSettingValue<boolean>('hwVideoEncode'),
    directNvenc: false,
    filesystemAccess: false,
    experimentalVm: false,
    additiveParticles: true,
    chartPresentation: true,
    watermark: true,
    maxResolution: { width: 3840, height: 2160 },
    maxFps: 120
  };

  let loaded = false;
  let disposed = false;
  let initialized = false;
  let playing = false;
  let stage: PreviewStage = 'gameplay';
  let currentTimeSeconds = 0;
  let width = 1280;
  let height = 720;
  let fps = 60;
  let hudMode: HudRenderMode = 'faithful';
  let presentation: ChartPresentationConfig = defaultChartPresentationConfig();
  // Last watermark values applied through the adapter; mode changes keep the rest of the configuration.
  let watermarkState: WatermarkRuntimeSettings = { ...DEFAULT_WATERMARK_RUNTIME_SETTINGS };
  const profiles = new Map<string, RenderProfile>();
  const listeners = new Set<(event: RendererApiEvent) => void>();
  const warnings: string[] = [];

  const requireReady = () => {
    if (disposed) {
      throw createApiError('not_loaded', 'Browser preview adapter has been disposed', false);
    }
    if (!initialized) {
      throw createApiError('not_loaded', 'Preview is not initialized', true);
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

  return {
    async getCapabilities() {
      return structuredClone(caps);
    },

    async loadChartResources(bundle: ChartResourceBundle): Promise<ChartLoadResult> {
      if (disposed) {
        throw createApiError('not_loaded', 'Browser preview adapter has been disposed', false);
      }
      const engineFile = requireBrowserFile(bundle.engine, 'engine');
      const resourcesFile = requireBrowserFile(bundle.resources, 'resources');
      const levelFile = requireBrowserFile(bundle.level, 'level');
      const mvFile = bundle.mv ? requireBrowserFile(bundle.mv, 'mv') : null;

      const nextSekai = bundle.nextSekai
        ? {
            skin: requireBrowserFile(bundle.nextSekai.skin, 'Next SEKAI skin'),
            defaults: requireBrowserFile(bundle.nextSekai.defaults, 'Next SEKAI defaults'),
            engine: requireBrowserFile(bundle.nextSekai.engine, 'Next SEKAI engine')
          }
        : null;

      await client.ready;
      if (nextSekai) {
        if (!client.loadNextSekaiSkin) throw createApiError('unsupported_capability', 'This renderer cannot load the bundled Next SEKAI skin', false);
        await client.loadNextSekaiSkin(nextSekai.skin);
      }
      await client.loadEngine(engineFile);
      await client.loadResources(resourcesFile, bundle.skinName ?? '', bundle.resourceSelection, nextSekai ? { defaults: nextSekai.defaults, engine: nextSekai.engine } : undefined);
      await client.loadLevel(levelFile);
      if (mvFile) {
        await client.loadMv(mvFile);
      } else {
        await client.clearMv();
      }
      loaded = true;

      let durationSeconds = 0;
      try {
        const evidence = await client.chartEndEvidence(width, height);
        if (Number.isFinite(evidence.scheduleEnd) && evidence.scheduleEnd >= 0) {
          durationSeconds = evidence.scheduleEnd;
        }
      } catch {
        // Optional duration probe; leave at 0 when unavailable.
      }

      return {
        chartId: levelFile.name || 'browser-chart',
        durationSeconds,
        warnings: [...warnings]
      };
    },

    async previewInit(options: PreviewInitOptions) {
      if (disposed) {
        throw createApiError('not_loaded', 'Browser preview adapter has been disposed', false);
      }
      if (!loaded) {
        throw createApiError('not_loaded', 'Load chart resources before initializing preview', true);
      }
      initialized = true;
      playing = false;
      stage = options.stage ?? 'gameplay';
      currentTimeSeconds = Math.max(0, options.initialTimeSeconds ?? 0);
      width = options.width;
      height = options.height;
      return snapshot();
    },

    async previewPlay() {
      requireReady();
      playing = true;
      return snapshot();
    },

    async previewPause() {
      requireReady();
      playing = false;
      return snapshot();
    },

    async previewSeek(timeSeconds: number) {
      requireReady();
      if (!Number.isFinite(timeSeconds) || timeSeconds < 0) {
        throw createApiError('invalid_argument', 'seek time must be finite and >= 0', true);
      }
      currentTimeSeconds = timeSeconds;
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

    async setSettings(config: RenderConfigPayload) {
      const errors = validateRenderConfigPayload(config);
      if (errors.length > 0) {
        throw createApiError('invalid_config', errors.join('; '), true, { errors });
      }
      if (config.experimentalVmEnabled) {
        throw createApiError(
          'unsupported_capability',
          'experimentalVm is not supported in browser adapter',
          true
        );
      }
      if (config.executionMode === 'sono-gcc') {
        throw createApiError(
          'unsupported_capability',
          'sono-gcc execution mode is not supported in browser adapter',
          true
        );
      }
      const unapplied = findUnappliedBrowserSettings(config);
      if (unapplied.length > 0) {
        console.warn(`[renderer] browser setSettings does not apply non-default fields: ${unapplied.join(', ')}`);
      }
      fps = config.fps;
      hudMode = config.hudMode;
      client.backend = config.backend === 'cpu' ? 'cpu' : 'webgpu';
      await client.setMvOptions(config.mvEnabled, config.mvBackground, true);
      await client.setPresentationOptions(
        presentation.enabled,
        presentation.style.animationPreset !== 'none',
        PRESENTATION_TIMELINE_SECONDS,
        hudMode === 'fast'
      );
    },

    async setWatermark(config: WatermarkConfigSummary) {
      // Legacy callers that only set the master switch keep the previous behavior.
      if (config.mode === undefined) {
        await client.setWatermarkEnabled(config.enabled);
        return;
      }
      const mode = config.mode === 'stationary_bottom_left' ? 'default'
        : config.mode === 'moving_background' ? 'custom_with_default'
        : config.mode;
      if (!WATERMARK_MODE_IDS.includes(mode)) {
        throw createApiError('invalid_argument', `Unknown watermark mode: ${String(config.mode)}`, false);
      }
      const switches = watermarkModeSwitches(mode);
      switches.enabled &&= config.enabled;
      if (!(await client.watermarkConfigSupported())) {
        await client.setWatermarkEnabled(switches.enabled);
        return;
      }
      const next: WatermarkRuntimeSettings = {
        ...watermarkState,
        ...switches,
        movingText: config.text ?? watermarkState.movingText,
        attributionOpacity: config.opacity ?? watermarkState.attributionOpacity
      };
      const problem = watermarkRuntimeError(next);
      if (problem) throw createApiError('invalid_argument', problem, false);
      watermarkState = next;
      await client.setWatermarkConfigJson(watermarkRuntimeConfigJson(next));
    },

    async setPresentation(config: ChartPresentationConfig) {
      const unapplied = findUnappliedPresentationFields(config);
      if (unapplied.length > 0) {
        console.warn(`[renderer] browser setPresentation does not apply non-default fields: ${unapplied.join(', ')}`);
      }
      presentation = structuredClone(config);
      await client.setPresentationOptions(
        presentation.enabled,
        presentation.style.animationPreset !== 'none',
        PRESENTATION_TIMELINE_SECONDS,
        hudMode === 'fast'
      );
      await client.setChartPresentationJson(JSON.stringify(presentation));
    },

    async setPreviewStage(nextStage: PreviewStage) {
      requireReady();
      stage = nextStage;
      return snapshot();
    },

    async captureFrame(): Promise<CapturedFrame> {
      requireReady();
      const frameIndex = Math.max(0, Math.round(currentTimeSeconds * fps));
      const rendered = await client.renderFrame(frameIndex, fps, width, height);
      const bytes = rendered.rgb ? new Uint8Array(rendered.rgb) : new Uint8Array(0);
      return {
        width: rendered.width,
        height: rendered.height,
        timeSeconds: currentTimeSeconds,
        stage,
        format: 'rgb24',
        bytes
      };
    },

    async previewDispose() {
      if (disposed) return;
      disposed = true;
      initialized = false;
      playing = false;
      listeners.clear();
      client.dispose();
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

    async submitExport(_request: ExportSubmitRequest) {
      throw createApiError(
        'unsupported_capability',
        'Direct adapter submitExport is not wired for browser worker; use export-manager.ts',
        false
      );
    },

    async cancelExport(_jobId: ExportJobId) {
      client.cancelPending();
      return { cancelled: false };
    },

    async getDiagnostics(): Promise<DiagnosticsSnapshot> {
      return {
        protocolVersion: API_PROTOCOL_VERSION,
        activeJobs: 0,
        warnings: [...warnings],
        lastError: null,
        hwAccelerationActive: {
          hwMvDecode: false,
          hwVideoEncode: false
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
