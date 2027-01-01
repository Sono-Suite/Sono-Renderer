import type { RenderPath } from './webgpu-lifecycle';
import { PRESENTATION_FONT_URL } from './chart-presentation';
import { PJSEKAI_BACKGROUND_DEFAULT_VERSION, type PjsekaiBackgroundVersion } from './pjsekai-background.ts';
import type { RendererBackendAdapter } from './api-contract';
import {
  RESOURCE_NEXT_SEKAI_DEFAULT,
  resourceSelectionWire,
  selectionUsesBundledDefaults,
  type EngineResourceDefaults,
  type ResourceSelection
} from './resource-archive.ts';

/** The bundled Next SEKAI defaults archive and the bundled Next SEKAI engine whose default names it uses. */
export type BundledNextSekai = { defaults: File; engine: File };
import { createBrowserRendererAdapter, type BrowserAdapterOptions } from './browser-adapter';
import {
  createReplayTouchOverlay,
  decodeReplayTouchesFile,
  defaultReplayTouchOverlayConfig,
  type ReplayTouchOverlayConfig,
  type ReplayTouchOverlayHandle,
  type ReplayTouchTrack
} from './replay-touch';

export type RendererSummary = {
  frame_index: number;
  time_seconds: number;
  entities: number;
  active_entities: number;
  skin_draws: number;
  draw_sha1: string;
  skin_rgba_sha1: string;
  background_rgba_sha1: string | null;
  runtime_skin_transform: number[];
  runtime_background_quad: number[];
  particle_instances: number;
  particle_instance_sha1: string;
  particle_draws: number;
  particle_draw_sha1: string;
  particle_draw_corners_sha1: string;
  particle_draw_alpha_sha1: string;
  particle_draw_sprite_color_sha1: string;
  particle_draw_order_sha1: string;
  particle_rgba_sha1: string | null;
  runtime_particle_transform: number[];
  audio_effect_events: number;
  vm_evaluations: number;
  unsupported: string[];
};

export type EffectClipBinding = { id: number; name: string; available: boolean };
export type WatchAudioEvent =
  | { type: 'play'; clip_id: number; minimum_distance: number; requested_at: number }
  | { type: 'startLoop'; instance_id: number; clip_id: number; requested_at: number }
  | { type: 'stopLoop'; instance_id: number; requested_at: number };
export type ScheduledEffect = {
  clip_id: number;
  time: number;
  minimum_distance: number;
  requested_at: number;
  has_required_lead_time: boolean;
};
export type ScheduledLoopStart = {
  instance_id: number;
  clip_id: number;
  start_time: number;
  requested_at: number;
  has_required_lead_time: boolean;
};
export type ScheduledLoopStop = {
  instance_id: number;
  end_time: number;
  requested_at: number;
  has_required_lead_time: boolean;
};
export type ScheduledLifeChange = {
  value: number;
  time: number;
  requested_at: number;
};
export type FrameAudioEvents = {
  frame_index: number;
  time_seconds: number;
  events: WatchAudioEvent[];
  scheduled: ScheduledEffect[];
  loop_starts: ScheduledLoopStart[];
  loop_stops: ScheduledLoopStop[];
};

export type RenderedPixels = {
  width: number;
  height: number;
  rgb?: ArrayBuffer;
  bitmap?: ImageBitmap;
  summary: RendererSummary;
  audioEvents: FrameAudioEvents[];
  scheduledLifeChanges: ScheduledLifeChange[];
  backend: 'cpu' | 'webgpu';
  renderPath?: RenderPath;
  backendReason?: string;
  adapterInfo?: string;
  timings?: {
    evaluationMs: number;
    rasterMs: number;
    presentationMs?: number;
    mvDecodeMs?: number;
    mvCompositeMs?: number;
    mvFrameBytes?: number;
    renderPath?: RenderPath;
    textureUploadMs?: number;
    encodeSubmitMs?: number;
    mapAsyncWaitMs?: number;
    rgbaToRgbCopyMs?: number;
    transferToBitmapMs?: number;
  };
  presentationState?: { gameplay?: { score: number; combo: number; life: number; variables: Record<string, number> }; scoring_status?: string; diagnostics?: string[] } | null;
};

export type PreviewFrameResult = {
  presented: boolean;
  fallback?: boolean;
  reason?: string;
  width?: number;
  height?: number;
  summary?: RendererSummary;
  audioEvents?: FrameAudioEvents[];
  scheduledLifeChanges?: ScheduledLifeChange[];
  backend?: 'webgpu';
  renderPath?: RenderPath;
  adapterInfo?: string;
  timings?: RenderedPixels['timings'];
  presentationState?: RenderedPixels['presentationState'];
};

type WorkerReply = {
  id: number;
  ok: boolean;
  result?: unknown;
  error?: string;
  progress?: { frameIndex: number; target: number };
};

type PendingRequest = {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
};

/** Owns the worker that runs the renderer and its synchronous WASM calls. */
export class RendererWorkerClient {
  private chartFontSent = false;
  private nextSekaiSkinLoaded = false;
  private nextSekaiDefaultsLoaded: BundledNextSekai | null = null;
  private readonly worker: Worker | MessagePort;
  /** Set while the export uses this session: requests from here wait until it is handed back. */
  private lent?: Promise<void>;
  private lentFailure?: (error: Error) => void;
  private disposeRequested = false;
  private nextId = 1;
  private readonly pending = new Map<number, PendingRequest>();
  /** Set once the worker reports a fatal error; the worker is then terminated and never reused. */
  private failure: Error | null = null;
  readonly ready: Promise<void>;
  onProgress?: (progress: { frameIndex: number; target: number }) => void;
  backend: 'auto' | 'cpu' | 'webgpu' = 'auto';
  diagnostics = false;
  private replayTouchOverlay: ReplayTouchOverlayHandle | null = null;
  private replayTouchConfig: ReplayTouchOverlayConfig = defaultReplayTouchOverlayConfig();

  /** Base path for same-origin assets fetched by the worker (e.g. the generated background). */
  readonly assetBasePath: string;

  /** With `port`, this is a second client of a session another client lent with `lend`. */
  constructor(basePath: string, port?: MessagePort) {
    this.assetBasePath = basePath;
    this.worker = port ?? new Worker(new URL('./renderer.worker.ts', import.meta.url), { type: 'module' });
    this.worker.onmessage = (event: MessageEvent<WorkerReply>) => {
      if (event.data.progress) { this.onProgress?.(event.data.progress); return; }
      const request = this.pending.get(event.data.id);
      if (!request) return;
      this.pending.delete(event.data.id);
      if (event.data.ok) request.resolve(event.data.result);
      else request.reject(new Error(event.data.error ?? 'Renderer worker failed'));
    };
    if (port) {
      this.ready = Promise.resolve();
      return;
    }
    (this.worker as Worker).onerror = (event) => {
      this.fail(new Error(event.message || 'Renderer worker failed to start'));
    };
    this.ready = this.send('initialize', { basePath }).then(() => undefined);
  }

  /**
   * Hand this session to another client, on another thread. Until `release`, requests made here are
   * held back and `cancelPending` does nothing, so the page cannot disturb an export in progress.
   */
  lend(onFailure: (error: Error) => void): { port: MessagePort; release: () => void } {
    if (this.lent) throw new Error('The renderer is already in use by an export.');
    if (this.failure) throw this.failure;
    const channel = new MessageChannel();
    this.worker.postMessage({ type: 'attach_port', port: channel.port1 }, [channel.port1]);
    let returned!: () => void;
    this.lent = new Promise<void>((resolve) => (returned = resolve));
    this.lentFailure = onFailure;
    return {
      port: channel.port2,
      release: () => {
        this.lent = undefined;
        this.lentFailure = undefined;
        returned();
        if (this.disposeRequested) this.dispose();
      }
    };
  }

  /** Experimental: compile chart logic for each loaded engine, in the background. */
  async setCompiledLogic(enabled: boolean): Promise<void> {
    await this.ready;
    await this.send('set_compiled_logic', { enabled });
  }

  /** How many callbacks are running compiled; 0 until compilation has finished. */
  async compiledLogicCallbacks(): Promise<number> {
    return this.send('compiled_logic_callbacks', {}) as Promise<number>;
  }

  async loadEngine(file: File): Promise<void> {
    return this.loadFile('load_engine', file);
  }

  async loadNextSekaiSkin(file: File): Promise<void> {
    await this.loadFile('load_next_sekai_skin', file);
    this.nextSekaiSkinLoaded = true;
  }

  /**
   * Keep the bundled Next SEKAI defaults archive, and the item names of the bundled Next SEKAI engine
   * (`engine`), for categories chosen as "Next SEKAI default". Names never come from the selected engine.
   */
  async loadNextSekaiDefaults(defaults: File, engine: File): Promise<void> {
    await this.ready;
    const [defaultsBytes, engineBytes] = await Promise.all([defaults.arrayBuffer(), engine.arrayBuffer()]);
    await this.send('load_next_sekai_defaults', { bytes: defaultsBytes, engineBytes }, [defaultsBytes, engineBytes]);
    this.nextSekaiDefaultsLoaded = { defaults, engine };
  }

  async loadLevel(file: File): Promise<void> {
    return this.loadFile('load_level', file);
  }

  /**
   * Load a resource archive. Without `selection` the engine defaults apply to every
   * category (bundled resources). With `selection`, each category is loaded exactly
   * as chosen: an item name, or `RESOURCE_NONE` to load nothing.
   */
  async loadResources(file: File, skinName = '', selection?: ResourceSelection, bundled?: BundledNextSekai): Promise<void> {
    if (selection) {
      if (selection.skins === RESOURCE_NEXT_SEKAI_DEFAULT && !this.nextSekaiSkinLoaded) {
        throw new Error('The Next SEKAI default skin is not loaded. Reload the page, or choose a skin from the resource archive.');
      }
      if (selectionUsesBundledDefaults(selection)) {
        if (!bundled) throw new Error('The Next SEKAI default needs the bundled Next SEKAI defaults, which are not loaded. Choose a resource archive that has the items, or reload the page.');
        const loaded = this.nextSekaiDefaultsLoaded;
        if (!loaded || loaded.defaults !== bundled.defaults || loaded.engine !== bundled.engine) {
          await this.loadNextSekaiDefaults(bundled.defaults, bundled.engine);
        }
      }
      return this.loadFile('load_resources', file, { resourceSelection: resourceSelectionWire(selection) });
    }
    return this.loadFile('load_resources', file, { skinName });
  }

  /** Whether this renderer build includes the opt-in generated background. */
  async pjsekaiBackgroundSupported(): Promise<boolean> {
    await this.ready;
    return (await this.send('pjsekai_background_supported', {})) === true;
  }

  /**
   * Generate the opt-in background from a square PNG or JPEG jacket and use it as the
   * background image. `version` picks the look: `'v3'` (new UI, the default) or `'v1'` (old UI).
   * The bundled assets are fetched only here. Reload resources to restore the selected background.
   */
  async setPjsekaiBackground(jacket: File, version: PjsekaiBackgroundVersion = PJSEKAI_BACKGROUND_DEFAULT_VERSION): Promise<void> {
    await this.ready;
    const bytes = await jacket.arrayBuffer();
    await this.send('set_pjsekai_background', { bytes, basePath: this.assetBasePath, version }, [bytes]);
  }

  /** Engine metadata default resource names for the engine loaded in the worker. */
  async engineResourceDefaults(): Promise<EngineResourceDefaults> {
    const json = await this.send('engine_resource_defaults', {});
    return JSON.parse(String(json)) as EngineResourceDefaults;
  }

  /**
   * Renders one frame. Without `watchTimeSeconds` the frame is `frameIndex / fps` (the normal grid). With it,
   * the runtime is evaluated at that exact watch time, which variable-speed export needs; `frameIndex` is then informational.
   */
  /** `forceCpu` renders this one frame on the CPU raster path (used to capture a frame shown by the WebGPU path). */
  async renderFrame(frameIndex: number, fps: number, width: number, height: number, watchTimeSeconds?: number, forceCpu = false): Promise<RenderedPixels> {
    await this.ready;
    // The replay touch overlay composites onto RGB frames only, so it forces the CPU raster path.
    const overlayActive = this.replayTouchOverlay !== null && this.replayTouchConfig.enabled;
    const cpu = overlayActive || forceCpu;
    const result = (await this.send('render_frame', { frameIndex, fps, width, height, timeSeconds: watchTimeSeconds, backend: cpu ? 'cpu' : this.backend, diagnostics: this.diagnostics })) as RenderedPixels;
    if (this.replayTouchOverlay && this.replayTouchConfig.enabled && result.rgb) {
      const rgb = new Uint8Array(result.rgb);
      const timeSeconds = watchTimeSeconds ?? frameIndex / Math.max(1, fps);
      this.replayTouchOverlay.applyToRgb24(rgb, result.width, result.height, timeSeconds);
      result.rgb = rgb.buffer;
    }
    return result;
  }

  /** Attach or clear the authentic Sonolus 1.1.5 replay touch track for preview & export compositing. */
  setReplayTouchTrack(track: ReplayTouchTrack | null): void {
    this.replayTouchOverlay = track ? createReplayTouchOverlay(track, this.replayTouchConfig) : null;
  }

  /**
   * Decode a user-selected Sonolus replay `.json.gz` File into a touch track using the
   * same 64 MiB compressed/decompressed limits as native loading. Does not attach the
   * track; callers pass the result to `setReplayTouchTrack`.
   */
  loadReplayTouchFile(file: File): Promise<ReplayTouchTrack> {
    return decodeReplayTouchesFile(file);
  }

  /** Update replay touch overlay settings (strict no-op when `config.enabled` is `false`). */
  setReplayTouchConfig(config: ReplayTouchOverlayConfig): void {
    this.replayTouchConfig = { ...config };
    this.replayTouchOverlay?.setConfig(this.replayTouchConfig);
  }

  getReplayTouchConfig(): ReplayTouchOverlayConfig {
    return { ...this.replayTouchConfig };
  }

  async attachPreviewCanvas(canvas: OffscreenCanvas): Promise<{ attached: boolean; reason?: string }> {
    await this.ready;
    return this.send('attach_preview_canvas', { canvas }, [canvas]) as Promise<{ attached: boolean; reason?: string }>;
  }

  async presentPreviewFrame(frameIndex: number, fps: number, width: number, height: number): Promise<PreviewFrameResult> {
    await this.ready;
    // Direct WebGPU presentation cannot carry the RGB-only replay touch overlay; callers fall back to renderFrame.
    if (this.replayTouchOverlay !== null && this.replayTouchConfig.enabled) {
      return { presented: false, fallback: true, reason: 'Replay touch overlay is drawn on the CPU RGB path.' };
    }
    return this.send('present_preview', { frameIndex, fps, width, height, backend: this.backend, diagnostics: this.diagnostics }) as Promise<PreviewFrameResult>;
  }

  async loadPresentation(file: File): Promise<void> { return this.loadFile('load_presentation', file); }

  async loadMv(source: File | string): Promise<void> {
    await this.ready;
    await this.send('load_mv', { source });
  }

  async clearMv(): Promise<void> {
    await this.ready;
    await this.send('clear_mv', {});
  }

  async setMvOptions(enabled: boolean, brightnessPercent: number, followRuntimeBackground: boolean, mediaOffsetSeconds = 0): Promise<void> {
    await this.ready;
    await this.send('set_mv_options', { enabled, brightnessPercent, followRuntimeBackground, mediaOffsetSeconds });
  }

  async setPresentationOptions(enabled: boolean, animate: boolean, duration: number, fastHud = false): Promise<void> {
    await this.ready;
    await this.send('set_presentation_options', { enabled, animate, duration, fastHud });
  }

  /** Renders an intro or results stage frame (RGB24). `base` is the frozen frame the stage draws over; omit for black. */
  async renderChartStage(stage: 'intro' | 'results', width: number, height: number, localSeconds: number, totalSeconds: number, base?: Uint8Array): Promise<Uint8Array> {
    await this.ready;
    const bytes = base ? base.slice().buffer : undefined;
    const buffer = await this.send('render_chart_stage', { stage, width, height, localSeconds, totalSeconds, bytes }, bytes ? [bytes] : []) as ArrayBuffer;
    return new Uint8Array(buffer);
  }

  /** Forwards the intro/results chart presentation config as JSON. Gameplay output is unchanged; stages render only on request. */
  async setChartPresentationJson(json: string): Promise<void> {
    await this.ready;
    await this.ensureChartFont();
    await this.send('set_chart_presentation_json', { json });
  }

  /**
   * Installs the bundled Noto Sans JP font in the wasm renderer once. Native builds embed it, so the
   * call is only needed before intro/results stages and the default moving text render on wasm32.
   */
  async ensureChartFont(): Promise<void> {
    await this.ready;
    if (this.chartFontSent) return;
    const response = await fetch(PRESENTATION_FONT_URL);
    if (!response.ok) throw new Error('Chart font could not be loaded: HTTP ' + response.status);
    const bytes = await response.arrayBuffer();
    await this.send('set_chart_font', { bytes }, [bytes]).then(() => undefined);
    this.chartFontSent = true;
  }

  async setWatermarkEnabled(enabled: boolean): Promise<void> {
    await this.ready;
    await this.send('set_watermark_enabled', { enabled });
  }

  /** True when the loaded renderer WASM exposes `set_watermark_config_json` (older bundles do not). */
  async watermarkConfigSupported(): Promise<boolean> {
    await this.ready;
    return (await this.send('watermark_config_support', {})) === true;
  }

  /** Replace the attribution/moving watermark configuration with a `WatermarkConfig` JSON document. */
  async setWatermarkConfigJson(json: string): Promise<void> {
    await this.ready;
    await this.send('set_watermark_config', { json });
  }

  /** Store a watermark PNG under `id` (the file name). Replaces an earlier image with the same id. */
  async insertWatermarkAsset(id: string, bytes: ArrayBuffer): Promise<void> {
    await this.ready;
    await this.send('insert_watermark_asset', { assetId: id, bytes }, [bytes]);
  }

  /** Drop a watermark image; the renderer refuses while the moving watermark draws it. */
  async removeWatermarkAsset(id: string): Promise<void> {
    await this.ready;
    await this.send('remove_watermark_asset', { assetId: id });
  }

  /** Profile document (desktop format) for a `WatermarkConfig` JSON document. */
  async watermarkProfileJson(configJson: string): Promise<string> {
    await this.ready;
    return String(await this.send('watermark_profile_json', { json: configJson }));
  }

  /** `WatermarkConfig` JSON for a profile document; the renderer validates the format and schema. */
  async watermarkConfigJsonFromProfile(bytes: ArrayBuffer): Promise<string> {
    await this.ready;
    return String(await this.send('watermark_config_from_profile', { bytes }, [bytes]));
  }

  async evaluateFrame(frameIndex: number, fps: number, width: number, height: number): Promise<FrameAudioEvents[]> {
    await this.ready;
    return this.send('evaluate_frame', { frameIndex, fps, width, height }) as Promise<FrameAudioEvents[]>;
  }

  async evaluateFrameAtTime(frameIndex: number, timeSeconds: number, width: number, height: number): Promise<FrameAudioEvents[]> {
    await this.ready;
    return this.send('evaluate_frame_at_time', { frameIndex, timeSeconds, width, height }) as Promise<FrameAudioEvents[]>;
  }

  /** Load checkpoints up to `lastFrame` in the background; any other request stops it. */
  async preload(lastFrame: number, width: number, height: number): Promise<void> {
    await this.ready;
    await this.send('preload', { frameIndex: lastFrame, width, height });
  }

  cancelPending(): void {
    if (this.lent) return;
    this.worker.postMessage({ id: 0, type: 'cancel' });
  }

  async bgmOffsetSeconds(): Promise<number> {
    await this.ready;
    return this.send('bgm_offset', {}) as Promise<number>;
  }

  async chartEndEvidence(width: number, height: number): Promise<{ scheduleEnd: number; finiteEntities: number; persistentEntities: number; audio: FrameAudioEvents; policy: string }> {
    await this.ready;
    return this.send('chart_end', { width, height }) as Promise<{ scheduleEnd: number; finiteEntities: number; persistentEntities: number; audio: FrameAudioEvents; policy: string }>;
  }

  async loseDevice(): Promise<void> { await this.send('lose_device', {}); }
  async memoryInfo(): Promise<{ wasmBytes?: number }> { return this.send('memory_info', {}) as Promise<{ wasmBytes?: number }>; }

  async engineConfiguration(): Promise<string> {
    await this.ready;
    return this.send('engine_configuration', {}) as Promise<string>;
  }

  async effectClipBindings(): Promise<EffectClipBinding[]> {
    await this.ready;
    return this.send('effect_clip_bindings', {}) as Promise<EffectClipBinding[]>;
  }

  async effectClipBytes(name: string): Promise<ArrayBuffer> {
    await this.ready;
    return this.send('effect_clip', { name }) as Promise<ArrayBuffer>;
  }

  async setEngineOptionOverrides(overrides: Array<[number, number]>): Promise<void> {
    await this.ready;
    await this.send('set_engine_option_overrides', { json: JSON.stringify(overrides) });
  }

  async reset(): Promise<void> {
    await this.ready;
    await this.send('reset', {});
  }

  /** Expose this worker client through the standardized `RendererBackendAdapter` contract. */
  asAdapter(options?: BrowserAdapterOptions): RendererBackendAdapter {
    return createBrowserRendererAdapter(this, options);
  }

  private stop(): void {
    if ('terminate' in this.worker) this.worker.terminate();
    else this.worker.close();
  }

  dispose(): void {
    // Leaving the page must not end an export that runs on this session; `release` disposes it.
    if (this.lent) {
      this.disposeRequested = true;
      return;
    }
    this.stop();
    const error = new Error('Renderer worker was closed');
    for (const request of this.pending.values()) request.reject(error);
    this.pending.clear();
  }

  private async loadFile(type: string, file: File, extraPayload: Record<string, unknown> = {}): Promise<void> {
    await this.ready;
    const bytes = await file.arrayBuffer();
    return this.send(type, { bytes, ...extraPayload }, [bytes]).then(() => undefined);
  }

  /** Reject everything in flight and make later requests fail fast instead of waiting on a dead worker. */
  private fail(error: Error): void {
    this.failure ??= error;
    this.lentFailure?.(error);
    this.stop();
    for (const request of this.pending.values()) request.reject(error);
    this.pending.clear();
  }

  private send(type: string, payload: Record<string, unknown>, transfer: Transferable[] = []): Promise<unknown> {
    if (this.failure) return Promise.reject(this.failure);
    if (this.lent) return this.lent.then(() => this.send(type, payload, transfer));
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.worker.postMessage({ id, type, ...payload }, transfer);
    });
  }
}
