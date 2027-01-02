import { advancePreview, createPreviewTimeline, preloadSlice } from './preview-advance';
import { WebGpuRenderer, type GpuFrame, type MvGpuUpload, type RenderPath } from './webgpu';
import { RecoverableGpuErrorBudget } from './webgpu-lifecycle';
import { MvFrameSource } from './mv-frame-source';
import { PJSEKAI_BACKGROUND_ASSETS, PJSEKAI_BACKGROUND_V3_ASSETS, pjsekaiBackgroundAssetUrl } from './pjsekai-background';

type RendererWorkerRequest = {
  /** Where the reply goes when the request came over an attached port instead of from the page. */
  replyTo?: { postMessage(message: unknown, transfer?: Transferable[]): void };
  /** For `attach_port`: a second client of this session. */
  port?: MessagePort;
  id: number;
  type: string;
  basePath?: string;
  /** Generated-background look for `set_pjsekai_background`: `'v3'` (default) or `'v1'`. */
  version?: string;
  bytes?: ArrayBuffer;
  /** Bundled Next SEKAI engine bytes, read for its default item names (load_next_sekai_defaults only). */
  engineBytes?: ArrayBuffer;
  json?: string;
  /** Watermark image id (file name) for insert/remove_watermark_asset. */
  assetId?: string;
  frameIndex?: number;
  timeSeconds?: number;
  fps?: number;
  width?: number;
  height?: number;
  name?: string;
  skinName?: string;
  resourceSelection?: { skin: string; background: string; effect: string; particle: string };
  stage?: string;
  localSeconds?: number;
  totalSeconds?: number;
  backend?: 'auto' | 'cpu' | 'webgpu';
  diagnostics?: boolean;
  debugValidation?: boolean;
  inspectGpuUiEffects?: boolean;
  experimentalBlurMode?: 'baseline' | 'paired' | 'half-resolution';
  enabled?: boolean;
  animate?: boolean;
  fastHud?: boolean;
  duration?: number;
  source?: File | string;
  canvas?: OffscreenCanvas;
  brightnessPercent?: number;
  followRuntimeBackground?: boolean;
  mediaOffsetSeconds?: number;
};

type RendererSession = {
  chart_end_evidence_json(width: number, height: number): string;
  load_engine(bytes: Uint8Array): void;
  load_next_sekai_skin(bytes: Uint8Array): void;
  load_next_sekai_defaults(bytes: Uint8Array, engineBytes: Uint8Array): void;
  load_level(bytes: Uint8Array): void;
  load_resources(bytes: Uint8Array): void;
  load_resources_with_skin_name(bytes: Uint8Array, skinName: string): void;
  load_resources_with_selection(bytes: Uint8Array, skin: string, background: string, effect: string, particle: string): void;
  set_pjsekai_background(base: Uint8Array, sideMask: Uint8Array, mask: Uint8Array, frame: Uint8Array, jacket: Uint8Array): void;
  set_pjsekai_background_v3(base: Uint8Array, sideCover: Uint8Array, sideMask: Uint8Array, centerCover: Uint8Array, centerMask: Uint8Array, windows: Uint8Array, bottom: Uint8Array, jacket: Uint8Array): void;
  engine_resource_defaults_json(): string;
  render_frame(frameIndex: number, fps: number, width: number, height: number): Uint8Array;
  evaluate_frame(frameIndex: number, fps: number, width: number, height: number): void;
  evaluate_frame_at_time(frameIndex: number, timeSeconds: number, width: number, height: number): void;
  rasterize_last_frame(): Uint8Array;
  load_presentation(bytes: Uint8Array): void;
  set_presentation_options(enabled: boolean, animate: boolean, duration: number): void;
  set_chart_font(bytes: Uint8Array): void;
  render_chart_stage_rgb(stage: string, width: number, height: number, local_seconds: number, total_seconds: number, base?: Uint8Array | null): Uint8Array;
  set_chart_presentation_json(json: string): void;
  presentation_state_json(): string;
  gpu_frame_json(): string;
  gpu_frame_binary_json(): string;
  gpu_instance_data_ptr(): number;
  gpu_instance_data_len(): number;
  texture_info_json(): string;
  texture_bytes(id: number): Uint8Array;
  composite_presentation(pixels: Uint8Array): Uint8Array;
  bgm_offset_seconds(): number;
  engine_configuration_json(): string;
  set_engine_option_overrides_json(json: string): void;
  reset(): void;
  frame_summary_json(): string;
  frame_audio_events_json(): string;
  frame_scheduled_life_changes_json(): string;
  effect_clip_bindings_json(): string;
  effect_clip_bytes(name: string): Uint8Array;
  set_mv_frame_rgba(width: number, height: number, rgba: Uint8Array, brightnessPercent: number): void;
  set_mv_frame_metadata(width: number, height: number): void;
  clear_mv_frame(): void;
  disable_mv(): void;
  save_resume_point(): boolean;
  set_mv_follow_runtime_background(enabled: boolean): void;
  set_diagnostics_enabled(enabled: boolean): void;
  set_watermark_enabled(enabled: boolean): void;
};

/**
 * Watermark config export is newer than some committed WASM bundles. It is kept out of
 * `RendererSession` until `npm --prefix web run renderer:wasm` regenerates the bindings,
 * so the worker probes for it and reports `unsupported` instead of failing.
 */
type OptionalRendererSessionMethods = {
  set_watermark_config_json?: (json: string) => void;
  insert_watermark_asset?: (id: string, bytes: Uint8Array) => void;
  remove_watermark_asset?: (id: string) => void;
  watermark_profile_json?: (json: string) => string;
  watermark_config_json_from_profile?: (bytes: Uint8Array) => string;
};

function optionalSessionMethod<K extends keyof OptionalRendererSessionMethods>(session: RendererSession, name: K): NonNullable<OptionalRendererSessionMethods[K]> {
  const method = (session as unknown as OptionalRendererSessionMethods)[name];
  if (typeof method !== 'function') {
    throw new Error('This renderer build predates watermark images and profiles. Rebuild the renderer WASM with npm --prefix web run renderer:wasm.');
  }
  return method.bind(session) as NonNullable<OptionalRendererSessionMethods[K]>;
}

type RendererBindings = {
  default: (input?: URL) => Promise<{ memory?: WebAssembly.Memory }>;
  RendererSession: new () => RendererSession;
};

type WorkerScope = {
  addEventListener(type: 'message', listener: (event: MessageEvent<RendererWorkerRequest>) => void): void;
  postMessage(message: unknown, transfer?: Transferable[]): void;
  location: { origin: string };
};

const scope = self as unknown as WorkerScope;
let session: RendererSession | undefined;
let rendererMemory: WebAssembly.Memory | undefined;
const gpuTextureSnapshotCache = new Map<number, { signature: string; pixels: Uint8Array }>();
let initializePromise: Promise<void> | undefined;
let pending = Promise.resolve();
let epoch = 0;
const timeline = createPreviewTimeline();
let preloadGeneration = 0;
let gpu: WebGpuRenderer | undefined;
let previewCanvas: OffscreenCanvas | undefined;
let gpuFailure: string | undefined;
const gpuRecoverableErrors = new RecoverableGpuErrorBudget(3);
let presentationEnabled = false;
let fastHud = false;
let displayCanvas: OffscreenCanvas | undefined;
let displayContext: OffscreenCanvasRenderingContext2D | null | undefined;
let displayImage: ImageData | undefined;
let wasmMemory: WebAssembly.Memory | undefined;
// Experimental compiled chart logic: off unless asked for.
let wasmExports: Record<string, unknown> | undefined;
let wasmLocation: { moduleUrl: string; wasmUrl: string } | undefined;
let compiledLogic = false;
let compiledEngine: Uint8Array | undefined;
let compileWorker: Worker | undefined;
let compiledCallbacks = 0;
let compiledLogicFaulted = false;
const mvSource = new MvFrameSource();
let mvLoaded = false;
let mvEnabled = false;
let mvBrightness = 100;
let mvMediaOffsetSeconds = 0;
let mvFrameActive = false;

const replyTo = (request: RendererWorkerRequest) => request.replyTo ?? scope;

scope.addEventListener('message', (event) => {
  const request = event.data;
  if (request.type === 'attach_port') {
    // The export borrows this session, so it does not load everything a second time.
    const port = request.port!;
    port.onmessage = (message: MessageEvent<RendererWorkerRequest>) => accept({ ...message.data, replyTo: port });
    return;
  }
  accept(request);
});

function accept(request: RendererWorkerRequest) {
  if (request.type === 'cancel') { epoch++; preloadGeneration++; return; }
  // Any request ends background loading; the page starts it again when it is idle.
  preloadGeneration++;
  if (request.type === 'preload') {
    schedulePreload(preloadGeneration, { limit: request.frameIndex ?? 0, width: request.width ?? 0, height: request.height ?? 0 });
    replyTo(request).postMessage({ id: request.id, ok: true, result: true });
    return;
  }
  const requestedEpoch = epoch;
  pending = pending.then(() => handleRequest(request, requestedEpoch));
}

/** One slice per queue entry, so a request never overlaps a slice and waits for at most one. */
function schedulePreload(generation: number, request: { limit: number; width: number; height: number }) {
  setTimeout(() => {
    pending = pending.then(() => {
      if (generation !== preloadGeneration) return;
      try {
        if (preloadSlice(requireSession(), timeline, request)) schedulePreload(generation, request);
      } catch (error) {
        compiledLogicFaulted ||= isCompiledLogicFault(error, compiledCallbacks);
        // The next request starts from a clean session and reports the failure itself.
        timeline.lastFrame = undefined;
      }
    });
  }, 0);
}

async function handleRequest(request: RendererWorkerRequest, requestedEpoch: number) {
  let pendingBitmap: ImageBitmap | undefined;
  try {
    if (compiledLogicFaulted) throw new Error(COMPILED_LOGIC_FAULT);
    let result: unknown;
    let transfer: Transferable[] = [];
    switch (request.type) {
      case 'memory_info':
        result = { wasmBytes: wasmMemory?.buffer.byteLength };
        break;
      case 'chart_end':
        result = JSON.parse(requireSession().chart_end_evidence_json(request.width ?? 320, request.height ?? 180));
        break;
      case 'initialize':
        await initialize(request.basePath ?? '');
        result = true;
        break;
      case 'load_engine': {
        const engine = new Uint8Array(requireBytes(request));
        // Loading may detach the request's bytes, so the copy is taken first.
        compiledEngine = engine.slice();
        requireSession().load_engine(engine);
        compileLogic();
        result = true;
        timeline.lastFrame = undefined;
        gpu?.clearTextures();
        break;
      }
      case 'set_compiled_logic':
        compiledLogic = request.enabled ?? false;
        compileLogic();
        result = true;
        break;
      case 'compiled_logic_callbacks':
        result = compiledCallbacks;
        break;
      case 'load_next_sekai_defaults':
        if (!request.engineBytes) throw new Error('No bundled Next SEKAI engine bytes were received');
        requireSession().load_next_sekai_defaults(new Uint8Array(requireBytes(request)), new Uint8Array(request.engineBytes));
        result = true;
        timeline.lastFrame = undefined;
        break;
      case 'load_next_sekai_skin':
        gpuTextureSnapshotCache.clear();
        requireSession().load_next_sekai_skin(new Uint8Array(requireBytes(request)));
        result = true;
        gpu?.clearTextures();
        timeline.lastFrame = undefined;
        break;
      case 'load_level':
        requireSession().load_level(new Uint8Array(requireBytes(request)));
        result = true;
        timeline.lastFrame = undefined;
        break;
      case 'load_resources':
        gpuTextureSnapshotCache.clear();
        if (request.resourceSelection) {
          const { skin, background, effect, particle } = request.resourceSelection;
          requireSession().load_resources_with_selection(new Uint8Array(requireBytes(request)), skin, background, effect, particle);
        } else {
          requireSession().load_resources_with_skin_name(new Uint8Array(requireBytes(request)), request.skinName ?? '');
        }
        result = true;
        timeline.lastFrame = undefined;
        gpu?.clearTextures();
        break;
      case 'pjsekai_background_supported':
        result = typeof requireSession().set_pjsekai_background === 'function' && typeof requireSession().set_pjsekai_background_v3 === 'function';
        break;
      case 'set_pjsekai_background': {
        const session = requireSession();
        if (typeof session.set_pjsekai_background !== 'function' || typeof session.set_pjsekai_background_v3 !== 'function') throw new Error('This renderer build does not include the generated background. Rebuild the renderer WASM.');
        const jacket = new Uint8Array(requireBytes(request));
        if (request.version === 'v1') {
          const [base, sideMask, mask, frame] = await Promise.all(PJSEKAI_BACKGROUND_ASSETS.map((name) => fetchPjsekaiAsset(request.basePath ?? '', name)));
          session.set_pjsekai_background(base, sideMask, mask, frame, jacket);
        } else {
          const [base, sideCover, sideMask, centerCover, centerMask, windows, bottom] = await Promise.all(PJSEKAI_BACKGROUND_V3_ASSETS.map((name) => fetchPjsekaiAsset(request.basePath ?? '', name)));
          session.set_pjsekai_background_v3(base, sideCover, sideMask, centerCover, centerMask, windows, bottom, jacket);
        }
        result = true;
        gpuTextureSnapshotCache.clear();
        timeline.lastFrame = undefined;
        gpu?.clearTextures();
        break;
      }
      case 'engine_resource_defaults':
        result = requireSession().engine_resource_defaults_json();
        break;
      case 'load_mv': {
        if (!request.source) throw new Error('Choose a local MV file or enter a remote MV URL.');
        requireSession().clear_mv_frame();
        mvFrameActive = false;
        await mvSource.load(request.source);
        mvLoaded = true;
        result = true;
        break;
      }
      case 'clear_mv':
        await mvSource.dispose();
        mvLoaded = false;
        mvEnabled = false;
        mvFrameActive = false;
        requireSession().disable_mv();
        result = true;
        break;
      case 'set_mv_options': {
        const enabled = request.enabled ?? false;
        const brightness = request.brightnessPercent ?? 100;
        const mediaOffset = request.mediaOffsetSeconds ?? 0;
        if (!Number.isFinite(brightness) || brightness < 0 || brightness > 200) throw new Error('MV brightness must be between 0 and 200 percent.');
        if (!Number.isFinite(mediaOffset)) throw new Error('Level media offset must be finite.');
        if (enabled && !mvLoaded) throw new Error('MV is enabled, but no readable MV source has been loaded.');
        requireSession().set_mv_follow_runtime_background(request.followRuntimeBackground ?? false);
        mvEnabled = enabled;
        mvBrightness = brightness;
        mvMediaOffsetSeconds = mediaOffset;
        result = true;
        break;
      }
      case 'load_presentation':
        requireSession().load_presentation(new Uint8Array(requireBytes(request)));
        presentationEnabled = true;
        result = true;
        break;
      case 'set_presentation_options':
        requireSession().set_presentation_options(request.enabled ?? false, request.animate ?? false, request.duration ?? 180);
        presentationEnabled = request.enabled ?? false;
        fastHud = request.fastHud === true;
        result = true;
        break;
      case 'render_chart_stage': {
        const base = request.bytes ? new Uint8Array(request.bytes) : undefined;
        const rgb = requireSession().render_chart_stage_rgb(request.stage ?? 'intro', request.width ?? 0, request.height ?? 0, request.localSeconds ?? 0, request.totalSeconds ?? 1, base);
        const buffer = rgb.slice().buffer;
        result = buffer;
        transfer = [buffer];
        break;
      }
      case 'set_chart_font':
        requireSession().set_chart_font(new Uint8Array(requireBytes(request)));
        result = true;
        break;
      case 'set_chart_presentation_json':
        requireSession().set_chart_presentation_json(request.json ?? '{}');
        result = true;
        break;
      case 'set_watermark_enabled':
        requireSession().set_watermark_enabled(request.enabled ?? true);
        result = true;
        break;
      case 'watermark_config_support':
        result = typeof (requireSession() as unknown as OptionalRendererSessionMethods).set_watermark_config_json === 'function';
        break;
      case 'set_watermark_config': {
        const session = requireSession();
        const setConfig = (session as unknown as OptionalRendererSessionMethods).set_watermark_config_json;
        if (typeof setConfig !== 'function') {
          throw new Error('This renderer build predates watermark text and size controls. Rebuild the renderer WASM with npm --prefix web run renderer:wasm.');
        }
        setConfig.call(session, request.json ?? '');
        result = true;
        break;
      }
      case 'insert_watermark_asset':
        optionalSessionMethod(requireSession(), 'insert_watermark_asset')(request.assetId ?? '', new Uint8Array(requireBytes(request)));
        result = true;
        break;
      case 'remove_watermark_asset':
        optionalSessionMethod(requireSession(), 'remove_watermark_asset')(request.assetId ?? '');
        result = true;
        break;
      case 'watermark_profile_json':
        result = optionalSessionMethod(requireSession(), 'watermark_profile_json')(request.json ?? '');
        break;
      case 'watermark_config_from_profile':
        result = optionalSessionMethod(requireSession(), 'watermark_config_json_from_profile')(new Uint8Array(requireBytes(request)));
        break;
      case 'attach_preview_canvas':
        previewCanvas = request.canvas;
        if (gpu) {
          try {
            gpu.setDirectCanvas(previewCanvas);
          } catch (error) {
            previewCanvas = undefined;
            result = { attached: false, reason: error instanceof Error ? error.message : String(error) };
            break;
          }
        }
        result = { attached: Boolean(previewCanvas) };
        break;
      case 'present_preview': {
        if (!previewCanvas) {
          result = { presented: false, fallback: true, reason: 'No preview OffscreenCanvas is attached.' };
          break;
        }
        if (request.backend === 'cpu') {
          result = { presented: false, fallback: true, reason: 'CPU renderer selected.' };
          break;
        }
        if (gpuFailure) {
          result = { presented: false, fallback: true, reason: `WebGPU fallback: ${gpuFailure}` };
          break;
        }
        const renderer = requireSession();
        renderer.set_diagnostics_enabled(request.diagnostics === true);
        const width = request.width ?? 0;
        const height = request.height ?? 0;
        const started = performance.now();
        let mvDecodeMs = 0, mvCompositeMs = 0, mvFrameBytes = 0;
        let mvGpu: MvGpuUpload | undefined;
        let mvVideoFrame: VideoFrame | undefined;
        const mvPromise = mvEnabled
          ? mvSource.applyAt(
              mediaTimeSeconds(request), width, height, mvBrightness, mvMediaOffsetSeconds, renderer,
              () => requestedEpoch === epoch, true, false
            )
          : undefined;
        mvPromise?.catch(() => undefined);
        if (!mvEnabled) {
          renderer.disable_mv();
          mvFrameActive = false;
        }
        const audioEvents = await advance(request, requestedEpoch);
        try {
          if (mvPromise) {
            const mv = await mvPromise;
            mvDecodeMs = mv.decodeMs; mvCompositeMs = mv.compositeMs; mvFrameBytes = mv.frameBytes;
            mvVideoFrame = mv.gpuVideoFrame;
            if (mv.gpuWidth && mv.gpuHeight) {
              mvGpu = { source: mv.gpuSource, width: mv.gpuWidth, height: mv.gpuHeight, brightnessPercent: mvBrightness, changed: mv.changed, frameToken: mv.frameToken, fallbackToCanvas: mv.fallbackToCanvas };
            }
            mvFrameActive = mv.present;
          }
          const evaluated = performance.now();
          try {
            gpu ??= await WebGpuRenderer.create();
            gpu.setDirectCanvas(previewCanvas);
            gpu.setDebugValidation(false);
            gpu.setExperimentalBlurMode('baseline');
            gpu.setFastHud(fastHud);
            const prepared = prepareBinaryGpuFrame(renderer, false, Boolean(mvGpu));
            const gpuFrame = prepared.frame;
            if (presentationEnabled && !gpuFrame.ui) {
              result = { presented: false, fallback: true, renderPath: 'cpu-fallback', reason: 'Presentation HUD requires CPU fallback.' };
              break;
            }
            await gpu.render(gpuFrame, prepared.source, true, false, mvGpu, true);
            gpuRecoverableErrors.recordSuccess();
          } catch (error) {
            const message = error instanceof Error ? error.message : String(error);
            if (gpuRecoverableErrors.shouldFallbackOnly(error, Boolean(gpu?.isDeviceLost))) {
              gpu?.invalidateCanvasConfig();
              result = { presented: false, fallback: true, renderPath: 'cpu-fallback', reason: `WebGPU recoverable fallback: ${message}` };
            } else {
              gpuFailure = message;
              gpu?.destroy(); gpu = undefined;
              result = { presented: false, fallback: true, renderPath: 'cpu-fallback', reason: `WebGPU fallback: ${gpuFailure}` };
            }
            break;
          }
          if (requestedEpoch !== epoch) throw new Error('Rendering cancelled.');
          const summary = JSON.parse(renderer.frame_summary_json());
          summary.unsupported = summary.unsupported.filter((feature: string) => feature !== 'web_gpu');
          const scheduledLifeChanges = JSON.parse(renderer.frame_scheduled_life_changes_json());
          const gpuTimings = gpu?.stageTimings;
          result = {
            presented: true,
            width,
            height,
            summary,
            audioEvents,
            scheduledLifeChanges,
            backend: 'webgpu',
            renderPath: gpuTimings?.renderPath ?? 'direct-bitmap',
            adapterInfo: gpu?.adapterInfo,
            timings: {
              evaluationMs: Math.max(0, evaluated - started - mvDecodeMs - mvCompositeMs),
              rasterMs: performance.now() - evaluated,
              mvDecodeMs,
              mvCompositeMs,
              mvFrameBytes,
              renderPath: gpuTimings?.renderPath ?? 'direct-bitmap',
              textureUploadMs: gpuTimings?.textureUploadMs ?? 0,
              encodeSubmitMs: gpuTimings?.encodeSubmitMs ?? 0,
              mapAsyncWaitMs: gpuTimings?.mapAsyncWaitMs ?? 0,
              rgbaToRgbCopyMs: gpuTimings?.rgbaToRgbCopyMs ?? 0,
              transferToBitmapMs: gpuTimings?.transferToBitmapMs ?? 0
            },
            presentationState: JSON.parse(renderer.presentation_state_json())
          };
        } finally {
          mvVideoFrame?.close();
        }
        break;
      }
      case 'lose_device':
        gpu?.destroy();
        gpuFailure = 'WebGPU device was destroyed for the recovery test.';
        result = true;
        break;
      case 'bgm_offset':
        result = requireSession().bgm_offset_seconds();
        break;
      case 'engine_configuration':
        result = requireSession().engine_configuration_json();
        break;
      case 'effect_clip_bindings':
        result = JSON.parse(requireSession().effect_clip_bindings_json());
        break;
      case 'effect_clip': {
        const bytes = requireSession().effect_clip_bytes(request.name ?? '');
        const buffer = bytes.slice().buffer;
        result = buffer;
        transfer = [buffer];
        break;
      }
      case 'set_engine_option_overrides':
        requireSession().set_engine_option_overrides_json(request.json ?? '[]');
        result = true;
        timeline.lastFrame = undefined;
        break;
      case 'reset':
        requireSession().reset();
        timeline.lastFrame = undefined;
        result = true;
        break;
      case 'evaluate_frame':
        result = await advance(request, requestedEpoch);
        break;
      case 'evaluate_frame_at_time': {
        const renderer = requireSession();
        renderer.evaluate_frame_at_time(
          request.frameIndex ?? 0,
          request.timeSeconds ?? 0,
          request.width ?? 0,
          request.height ?? 0
        );
        timeline.lastFrame = undefined;
        result = JSON.parse(renderer.frame_audio_events_json());
        break;
      }
      case 'render_frame': {
        const renderer = requireSession();
        renderer.set_diagnostics_enabled(request.diagnostics === true);
        const width = request.width ?? 0;
        const height = request.height ?? 0;
        const started = performance.now();
        let mvDecodeMs = 0, mvCompositeMs = 0, mvFrameBytes = 0;
        let mvGpu: MvGpuUpload | undefined;
        let mvVideoFrame: VideoFrame | undefined;
        const useMvGpuUpload = Boolean(request.backend && request.backend !== 'cpu' && !gpuFailure);
        const mvPromise = mvEnabled
          ? mvSource.applyAt(
              mediaTimeSeconds(request), width, height, mvBrightness, mvMediaOffsetSeconds, renderer,
              () => requestedEpoch === epoch, useMvGpuUpload, request.debugValidation === true
            )
          : undefined;
        mvPromise?.catch(() => undefined);
        if (!mvEnabled) {
          renderer.disable_mv();
          mvFrameActive = false;
        }
        const audioEvents = await advance(request, requestedEpoch);
        let evaluated = started;
        let pixels: Uint8Array | undefined;
        let directBitmap: ImageBitmap | undefined;
        let readbackBatchParity: unknown;
        let debugGpuEffects: unknown;
        let legacyGpuParity: unknown;
        let backend: 'cpu' | 'webgpu' = 'cpu';
        let renderPath: RenderPath = 'cpu-fallback';
        let backendReason: string | undefined;
        let gpuStageTimings: { textureUploadMs: number; encodeSubmitMs: number; mapAsyncWaitMs: number; rgbaToRgbCopyMs: number; transferToBitmapMs: number } | undefined;
        try {
          if (mvPromise) {
            const mv = await mvPromise;
            mvDecodeMs = mv.decodeMs; mvCompositeMs = mv.compositeMs; mvFrameBytes = mv.frameBytes;
            mvVideoFrame = mv.gpuVideoFrame;
            if (mv.gpuWidth && mv.gpuHeight) {
              mvGpu = { source: mv.gpuSource, width: mv.gpuWidth, height: mv.gpuHeight, brightnessPercent: mvBrightness, changed: mv.changed, frameToken: mv.frameToken, fallbackToCanvas: mv.fallbackToCanvas };
            }
            mvFrameActive = mv.present;
          }
          evaluated = performance.now();
          if (request.backend && request.backend !== 'cpu') {
            try {
              if (gpuFailure) throw new Error(gpuFailure);
              gpu ??= await WebGpuRenderer.create();
              gpu.setDebugValidation(request.debugValidation === true);
              gpu.setExperimentalBlurMode(request.debugValidation ? (request.experimentalBlurMode ?? 'baseline') : 'baseline');
              gpu.setFastHud(fastHud);
              const prepared = prepareBinaryGpuFrame(renderer, request.debugValidation === true && request.experimentalBlurMode === undefined, Boolean(mvGpu) && !request.debugValidation);
              const gpuFrame = prepared.frame;
              const cpuReference = request.debugValidation ? renderer.rasterize_last_frame().slice() : undefined;
              if (request.debugValidation || request.inspectGpuUiEffects) {
                debugGpuEffects = (gpuFrame.ui?.plan.commands ?? []).flatMap((command) => command.kind === 'end-layer'
                  ? command.effects.filter((effect) => effect.kind === 'glow' || effect.kind === 'backlight').map((effect) => ({ kind: effect.kind, radius: effect.radius, sigma: effect.sigma }))
                  : []);
              }
              if (request.debugValidation && gpuFrame.ui) {
                const legacyFrame = JSON.parse(renderer.gpu_frame_json()) as GpuFrame;
                const legacyPixels = await gpu.render(legacyFrame, prepared.source) as Uint8Array;
                legacyGpuParity = compareRgb(cpuReference!, legacyPixels);
              }
              if (request.debugValidation) {
                const variantInfos = (JSON.parse(prepared.source.texture_info_json()) as Array<{ id: number; width: number; height: number; revision?: number }>).map((info) => ({ ...info, revision: (info.revision ?? 0) + 1 }));
                const variantPixels = new Map<number, Uint8Array>();
                for (const info of variantInfos) {
                  const pixels = prepared.source.texture_bytes(info.id).slice();
                  for (let offset = 0; offset + 3 < pixels.length; offset += 4) {
                    pixels[offset] = 255 - pixels[offset]; pixels[offset + 1] = 255 - pixels[offset + 1]; pixels[offset + 2] = 255 - pixels[offset + 2];
                  }
                  variantPixels.set(info.id, pixels);
                }
                const variantSource = {
                  texture_info_json: () => JSON.stringify(variantInfos),
                  texture_bytes: (id: number) => { const pixels = variantPixels.get(id); if (!pixels) throw new Error(`Missing diagnostic texture ${id}.`); return pixels; }
                };
                const variantFrame = { ...gpuFrame, base: gpuFrame.base.map((value) => 255 - value) };
                const readbacks = await gpu.renderReadbackBatch([{ frame: gpuFrame, source: prepared.source }, { frame: variantFrame, source: variantSource }]);
                const cpuMetrics = compareRgb(cpuReference!, readbacks[0]);
                const firstReference = gpuFrame.ui ? await gpu.render(gpuFrame, prepared.source) as Uint8Array : cpuReference!;
                const firstMetrics = compareRgb(firstReference, readbacks[0]);
                const orderedReference = await gpu.render(variantFrame, variantSource) as Uint8Array;
                const secondMetrics = compareRgb(orderedReference, readbacks[1]);
                let orderDistinctPixels = 0;
                for (let i = 0; i < readbacks[0].length; i++) if (readbacks[0][i] !== readbacks[1][i]) orderDistinctPixels++;
                const firstPass = gpuFrame.ui ? firstMetrics.maxErr === 0 && firstMetrics.gt1 === 0 : cpuMetrics.maxErr <= 2 && cpuMetrics.gt2 === 0;
                if (!firstPass || secondMetrics.maxErr > 0 || secondMetrics.gt1 > 0 || orderDistinctPixels === 0) {
                  throw new Error(`Two-slot ordered readback parity failed: ${JSON.stringify({ firstMetrics, cpuMetrics, secondMetrics, orderDistinctPixels })}.`);
                }
                readbackBatchParity = { frames: readbacks.length, maxSlots: gpu.observedReadbackSlotHighWater, metrics: [firstMetrics, secondMetrics], cpuMetrics, cpuParityPass: cpuMetrics.maxErr <= 2 && cpuMetrics.gt2 === 0, orderDistinctPixels };
              }
              if (!presentationEnabled || gpuFrame.ui) {
                directBitmap = await gpu.render(gpuFrame, prepared.source, true, false, mvGpu) as ImageBitmap;
                renderPath = 'direct-bitmap';
              } else {
                pixels = await gpu.render(gpuFrame, prepared.source, false, false, mvGpu) as Uint8Array;
                pixels = renderer.composite_presentation(pixels);
                renderPath = 'readback-composite';
              }
              gpuStageTimings = gpu.stageTimings;
              gpuRecoverableErrors.recordSuccess();
              backend = 'webgpu';
              if (directBitmap) pendingBitmap = directBitmap;
            } catch (error) {
              const message = error instanceof Error ? error.message : String(error);
              if (gpuRecoverableErrors.shouldFallbackOnly(error, Boolean(gpu?.isDeviceLost))) {
                gpu?.invalidateCanvasConfig();
                backendReason = `WebGPU recoverable fallback: ${message}`;
              } else {
                gpuFailure = message;
                gpu?.destroy(); gpu = undefined;
                backendReason = `WebGPU fallback: ${gpuFailure}`;
              }
              renderPath = 'cpu-fallback';
              if (mvGpu) {
                mvVideoFrame?.close();
                mvVideoFrame = undefined;
                await mvSource.applyAt(mediaTimeSeconds(request), width, height, mvBrightness, mvMediaOffsetSeconds, renderer, () => requestedEpoch === epoch, false);
                mvGpu = undefined;
              }
            }
          }
        } finally {
          mvVideoFrame?.close();
        }
        if (!directBitmap) pixels ??= renderer.rasterize_last_frame();
        if (requestedEpoch !== epoch) throw new Error('Rendering cancelled.');
        const summary = JSON.parse(renderer.frame_summary_json());
        const scheduledLifeChanges = JSON.parse(renderer.frame_scheduled_life_changes_json());
        if (backend === 'webgpu') summary.unsupported = summary.unsupported.filter((feature: string) => feature !== 'web_gpu');
        let transferToBitmapMs = gpuStageTimings?.transferToBitmapMs ?? 0;
        let bitmap = directBitmap;
        if (!bitmap) {
          const bitmapStarted = performance.now();
          bitmap = bitmapFromRgb(pixels!, width, height);
          transferToBitmapMs += performance.now() - bitmapStarted;
        }
        const metadata = {
          backend,
          renderPath,
          backendReason,
          adapterInfo: gpu?.adapterInfo,
          timings: {
            evaluationMs: Math.max(0, evaluated - started - mvDecodeMs - mvCompositeMs),
            rasterMs: performance.now() - evaluated,
            mvDecodeMs,
            mvCompositeMs,
            mvFrameBytes,
            renderPath,
            textureUploadMs: gpuStageTimings?.textureUploadMs ?? 0,
            encodeSubmitMs: gpuStageTimings?.encodeSubmitMs ?? 0,
            mapAsyncWaitMs: gpuStageTimings?.mapAsyncWaitMs ?? 0,
            rgbaToRgbCopyMs: gpuStageTimings?.rgbaToRgbCopyMs ?? 0,
            transferToBitmapMs
          },
          presentationState: JSON.parse(renderer.presentation_state_json()),
          ...(readbackBatchParity ? { readbackBatchParity } : {}),
          ...(debugGpuEffects ? { debugGpuEffects } : {}),
          ...(legacyGpuParity ? { legacyGpuParity } : {})
        };
        if (!bitmap && !pixels) throw new Error('Renderer produced neither a bitmap nor RGB pixels.');
        if (bitmap) {
          result = { width, height, bitmap, summary, audioEvents, scheduledLifeChanges, ...metadata };
          transfer = [bitmap];
        } else {
          const framePixels = pixels!;
          const buffer = new ArrayBuffer(framePixels.byteLength);
          new Uint8Array(buffer).set(framePixels);
          result = { width, height, rgb: buffer, summary, audioEvents, scheduledLifeChanges, ...metadata };
          transfer = [buffer];
        }
        break;
      }
      default:
        throw new Error(`Unknown renderer worker operation: ${request.type}`);
    }
    replyTo(request).postMessage({ id: request.id, ok: true, result }, transfer);
    pendingBitmap = undefined;
  } catch (error) {
    pendingBitmap?.close();
    if (request.type === 'render_frame' || request.type === 'evaluate_frame') {
      // A cancelled frame leaves the session and its checkpoints usable; a failure may not.
      if (error instanceof Error && error.message === 'Rendering cancelled.') timeline.resendAudio = true;
      else timeline.lastFrame = undefined;
    }
    compiledLogicFaulted ||= isCompiledLogicFault(error, compiledCallbacks);
    replyTo(request).postMessage({
      id: request.id,
      ok: false,
      error: compiledLogicFaulted ? COMPILED_LOGIC_FAULT : error instanceof Error ? error.message : String(error)
    });
  }
}

async function advance(request: RendererWorkerRequest, requestedEpoch: number): Promise<unknown[]> {
  const renderer = requireSession();
  const target = request.frameIndex ?? 0;
  const fps = request.fps ?? 60;
  const width = request.width ?? 0;
  const height = request.height ?? 0;
  if (!Number.isInteger(target) || target < 0 || target > 1000000) throw new Error('Frame index is outside the browser limit.');
  if (request.timeSeconds !== undefined) {
    // Time-addressed evaluation for variable-speed export: one call steps the runtime to the exact watch time
    // (substepped at 1/60 s, as the native export does). The frame index is informational only here.
    if (!Number.isFinite(request.timeSeconds) || request.timeSeconds < 0) throw new Error('Watch time must be finite and non-negative.');
    if (requestedEpoch !== epoch) throw new Error('Rendering cancelled.');
    renderer.evaluate_frame_at_time(target, request.timeSeconds, width, height);
    // Exact-frame bookkeeping no longer describes the runtime; the next exact call must start from a clean state.
    timeline.lastFrame = undefined;
    const timed: unknown[] = [];
    let timedEventCount = 0;
    for (const frame of JSON.parse(renderer.frame_audio_events_json())) {
      const count = frame.events.length + frame.scheduled.length + frame.loop_starts.length + frame.loop_stops.length;
      timedEventCount += count;
      if (timedEventCount > 200000) throw new Error('Watch audio event count exceeds the browser request limit.');
      if (count) timed.push(frame);
    }
    return timed;
  }
  return advancePreview(renderer, timeline, { target, fps, width, height }, {
    cancelled: () => requestedEpoch !== epoch,
    yieldAfter: async (frameIndex) => {
      replyTo(request).postMessage({ id: request.id, progress: { frameIndex, target } });
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
  });
}

/** Media (MV) time for a request: the explicit watch time when given, otherwise frame index over fps. */
function mediaTimeSeconds(request: RendererWorkerRequest): number {
  return request.timeSeconds ?? (request.frameIndex ?? 0) / (request.fps ?? 60);
}

/**
 * Restart compilation for the current engine and setting. The interpreter keeps
 * rendering until the compiled callbacks arrive, and stays on any failure.
 */
function compileLogic(): void {
  compileWorker?.terminate();
  compileWorker = undefined;
  compiledCallbacks = 0;
  if (!session || !wasmExports) return;
  const target = session as unknown as CompiledLogicSession;
  if (typeof target.jit_compile !== 'function') return;
  removeCompiledLogic(target, wasmExports);
  if (!compiledLogic || !compiledEngine || !wasmLocation) return;
  const generation = target.jit_generation();
  const worker = new Worker(new URL('./compiled-logic.worker.ts', import.meta.url), { type: 'module' });
  compileWorker = worker;
  const finish = (reason?: unknown) => {
    if (reason) console.warn('Compiled chart logic is unavailable; using the interpreter.', reason);
    worker.terminate();
    if (compileWorker === worker) compileWorker = undefined;
  };
  worker.onerror = (event) => finish(event.message);
  worker.onmessage = (event: MessageEvent<{ module?: Uint8Array; error?: string }>) => {
    const { module, error } = event.data;
    if (!module?.length) return finish(error ?? 'no module');
    // Queued with the requests, so that installation never splits one.
    pending = pending.then(async () => {
      if (compileWorker !== worker) return;
      compiledCallbacks = await installCompiledLogic(target, wasmExports!, module, generation);
      finish();
    }).catch(finish);
  };
  worker.postMessage({ ...wasmLocation, engine: compiledEngine });
}

function requireSession(): RendererSession {
  if (!session) throw new Error('Renderer WebAssembly module is not initialized');
  return session;
}

function prepareBinaryGpuFrame(renderer: RendererSession, verifyLegacyJson = false, omitMvTextureBytes = false): { frame: GpuFrame; source: { texture_info_json(): string; texture_bytes(id: number): Uint8Array } } {
  const metadata = JSON.parse(renderer.gpu_frame_binary_json()) as Omit<GpuFrame, 'instance_data'>;
  const infoJson = renderer.texture_info_json();
  const textureInfo = JSON.parse(infoJson) as Array<{ id: number; width: number; height: number; revision?: number }>;
  const textureBytes = new Map<number, Uint8Array>();
  for (const info of textureInfo) {
    if (omitMvTextureBytes && info.id === 1) continue;
    const signature = `${info.width}x${info.height}@${info.revision ?? 0}`;
    const cached = gpuTextureSnapshotCache.get(info.id);
    if (cached?.signature === signature) textureBytes.set(info.id, cached.pixels);
    else {
      const pixels = renderer.texture_bytes(info.id).slice();
      gpuTextureSnapshotCache.set(info.id, { signature, pixels });
      textureBytes.set(info.id, pixels);
    }
  }
  const source = {
    texture_info_json: () => infoJson,
    texture_bytes: (id: number) => {
      const pixels = textureBytes.get(id);
      if (!pixels) throw new Error(`Missing snapshotted GPU texture ${id}.`);
      return pixels;
    }
  };
  if (!rendererMemory) throw new Error('Renderer WASM memory export is unavailable.');
  const legacy = verifyLegacyJson ? JSON.parse(renderer.gpu_frame_json()) as GpuFrame : undefined;
  const instance_data = new Float32Array(rendererMemory.buffer, renderer.gpu_instance_data_ptr(), renderer.gpu_instance_data_len());
  if (verifyLegacyJson) {
    const draws = legacy!.draws ?? [];
    const metadataMismatches = {
      width: metadata.width !== legacy!.width,
      height: metadata.height !== legacy!.height,
      base: JSON.stringify(metadata.base) !== JSON.stringify(legacy!.base),
      ui: !jsonStructurallyEqual(metadata.ui ?? null, legacy!.ui ?? null),
      uiDifference: findJsonDifference(metadata.ui ?? null, legacy!.ui ?? null),
      instanceLength: instance_data.length !== draws.length * 36,
      binaryInstanceLength: instance_data.length,
      jsonInstanceLength: draws.length * 36
    };
    if (metadataMismatches.width || metadataMismatches.height || metadataMismatches.base || metadataMismatches.ui || metadataMismatches.instanceLength) {
      throw new Error(`Binary GPU frame metadata differs from the JSON oracle: ${JSON.stringify(metadataMismatches)}.`);
    }
    const hasBlendColumn = (metadata.batches ?? []).some((batch) => batch.length >= 4);
    const expectedBatches: ([number, number, number] | [number, number, number, number])[] = [];
    for (let index = 0; index < draws.length; index++) {
      const draw = draws[index];
      const blendMode = draw.blend_mode ?? 0;
      const prior = expectedBatches[expectedBatches.length - 1];
      if (prior && prior[0] === draw.texture && (!hasBlendColumn || (prior[3] ?? 0) === blendMode)) prior[2]++;
      else if (hasBlendColumn) expectedBatches.push([draw.texture, index, 1, blendMode]);
      else expectedBatches.push([draw.texture, index, 1]);
      for (let value = 0; value < 36; value++) {
        const binary = instance_data[index * 36 + value], jsonF32 = Math.fround(draw.params[value]);
        if (!Object.is(binary, jsonF32)) throw new Error(`Binary GPU draw differs from JSON at draw ${index}, float ${value}: WASM ${binary}, JSON f32 ${jsonF32}, ptr=${renderer.gpu_instance_data_ptr()}, len=${instance_data.length}.`);
      }
    }
    if (JSON.stringify(metadata.batches) !== JSON.stringify(expectedBatches)) throw new Error('Binary GPU texture batches differ from the JSON oracle.');
  }
  return { frame: { ...metadata, instance_data }, source };
}

function findJsonDifference(a: unknown, b: unknown, path = '$'): { path: string; binary: unknown; json: unknown } | undefined {
  if (Object.is(a, b)) return undefined;
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) return { path: `${path}.length`, binary: a.length, json: b.length };
    for (let index = 0; index < a.length; index++) {
      const difference = findJsonDifference(a[index], b[index], `${path}[${index}]`);
      if (difference) return difference;
    }
    return undefined;
  }
  if (a && b && typeof a === 'object' && typeof b === 'object') {
    const aKeys = Object.keys(a).sort(), bKeys = Object.keys(b).sort();
    if (aKeys.length !== bKeys.length || aKeys.some((key, index) => key !== bKeys[index])) return { path: `${path}.__keys`, binary: aKeys, json: bKeys };
    for (const key of aKeys) {
      const difference = findJsonDifference((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key], `${path}.${key}`);
      if (difference) return difference;
    }
    return undefined;
  }
  return { path, binary: a, json: b };
}

function jsonStructurallyEqual(a: unknown, b: unknown, field?: string, parent?: Record<string, unknown>): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a === 'number' && typeof b === 'number') {
    const gpuFloat = field === 'matrix' || field === 'rect' || field === 'color' || field === 'opacity' || field === 'radius' && parent?.kind === 'quad' || field === 'border' || field === 'sigma' || field === 'amount' || field === 'factor';
    return gpuFloat ? Object.is(Math.fround(a), Math.fround(b)) : false;
  }
  if (Array.isArray(a) || Array.isArray(b)) return Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((value, index) => jsonStructurallyEqual(value, b[index], field, parent));
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return false;
  const aKeys = Object.keys(a).sort(), bKeys = Object.keys(b).sort();
  return aKeys.length === bKeys.length && aKeys.every((key, index) => key === bKeys[index] && jsonStructurallyEqual((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key], key, a as Record<string, unknown>));
}

function compareRgb(expected: Uint8Array, actual: Uint8Array) {
  if (expected.length !== actual.length) throw new Error('Parity frame sizes differ.');
  let maxErr = 0, sumErr = 0, gt1 = 0, gt2 = 0;
  for (let i = 0; i < actual.length; i++) { const error = Math.abs(actual[i] - expected[i]); maxErr = Math.max(maxErr, error); sumErr += error; if (error > 1) gt1++; if (error > 2) gt2++; }
  return { maxErr, mae: sumErr / actual.length, gt1, gt2 };
}

async function fetchPjsekaiAsset(basePath: string, name: (typeof PJSEKAI_BACKGROUND_ASSETS)[number] | (typeof PJSEKAI_BACKGROUND_V3_ASSETS)[number]): Promise<Uint8Array> {
  const response = await fetch(pjsekaiBackgroundAssetUrl(basePath, name));
  if (!response.ok) throw new Error(`The generated background asset ${name} could not be loaded (HTTP ${response.status}).`);
  return new Uint8Array(await response.arrayBuffer());
}

function requireBytes(request: RendererWorkerRequest): ArrayBuffer {
  if (!request.bytes) throw new Error('No input file bytes were received');
  return request.bytes;
}

function bitmapFromRgb(rgb: Uint8Array, width: number, height: number): ImageBitmap | undefined {
  if (typeof OffscreenCanvas === 'undefined') return undefined;
  try {
    if (!displayCanvas || displayCanvas.width !== width || displayCanvas.height !== height) {
      displayCanvas = new OffscreenCanvas(width, height);
      displayContext = displayCanvas.getContext('2d');
      displayImage = displayContext?.createImageData(width, height);
    }
    if (!displayContext || !displayImage) return undefined;
    const rgba = displayImage.data;
    for (let source = 0, target = 0; source < rgb.length; source += 3, target += 4) {
      rgba[target] = rgb[source];
      rgba[target + 1] = rgb[source + 1];
      rgba[target + 2] = rgb[source + 2];
      rgba[target + 3] = 255;
    }
    displayContext.putImageData(displayImage, 0, 0);
    return displayCanvas.transferToImageBitmap();
  } catch {
    return undefined;
  }
}

import { COMPILED_LOGIC_FAULT, installCompiledLogic, isCompiledLogicFault, removeCompiledLogic, type CompiledLogicSession } from './compiled-logic.ts';
import { assertCompatibleRendererSession, buildRendererWasmUrls } from './wasm-compat.ts';

declare const __SONO_RENDERER_WASM_JS_DIGEST__: string;
declare const __SONO_RENDERER_WASM_BINARY_DIGEST__: string;
declare const __SONO_RENDERER_SESSION_INTERFACE_DIGEST__: string;

function initialize(basePath: string): Promise<void> {
  if (!initializePromise) {
    initializePromise = (async () => {
      if (typeof WebAssembly === 'undefined') throw new Error('This browser does not support WebAssembly');
      const jsDigest = typeof __SONO_RENDERER_WASM_JS_DIGEST__ === 'string' ? __SONO_RENDERER_WASM_JS_DIGEST__ : '';
      const wasmDigest = typeof __SONO_RENDERER_WASM_BINARY_DIGEST__ === 'string' ? __SONO_RENDERER_WASM_BINARY_DIGEST__ : '';
      const interfaceDigest = typeof __SONO_RENDERER_SESSION_INTERFACE_DIGEST__ === 'string' ? __SONO_RENDERER_SESSION_INTERFACE_DIGEST__ : '';
      const { moduleUrl, wasmUrl } = buildRendererWasmUrls(basePath, scope.location.origin, jsDigest, wasmDigest);
      let bindings: RendererBindings;
      try {
        bindings = await import(/* @vite-ignore */ moduleUrl.href) as RendererBindings;
      } catch (error) {
        const cause = error instanceof Error ? error.message : String(error);
        throw new Error(`Could not load the renderer: ${cause}. Check the connection and reload. In a local checkout, the WASM files may be missing; from /web, run npm run renderer:wasm.`);
      }
      const wasm = await bindings.default(wasmUrl);
      wasmExports = wasm as unknown as Record<string, unknown>;
      wasmLocation = { moduleUrl: moduleUrl.href, wasmUrl: wasmUrl.href };
      wasmMemory = wasm.memory;
      rendererMemory = wasm.memory;
      if (!rendererMemory) throw new Error('Renderer WebAssembly did not expose its memory export.');
      const nextSession = new bindings.RendererSession();
      assertCompatibleRendererSession(nextSession, interfaceDigest);
      session = nextSession;
    })();
  }
  return initializePromise;
}
