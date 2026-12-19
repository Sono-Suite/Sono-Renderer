import { WebGpuRenderer, type GpuFrame } from './webgpu';
import { MvFrameSource } from './mv-frame-source';

type RendererWorkerRequest = {
  id: number;
  type: string;
  basePath?: string;
  bytes?: ArrayBuffer;
  json?: string;
  frameIndex?: number;
  fps?: number;
  width?: number;
  height?: number;
  name?: string;
  skinName?: string;
  backend?: 'auto' | 'cpu' | 'webgpu';
  enabled?: boolean;
  animate?: boolean;
  duration?: number;
  source?: File | string;
  brightnessPercent?: number;
  followRuntimeBackground?: boolean;
  mediaOffsetSeconds?: number;
};

type RendererSession = {
  chart_end_evidence_json(width: number, height: number): string;
  load_engine(bytes: Uint8Array): void;
  load_next_sekai_skin(bytes: Uint8Array): void;
  load_level(bytes: Uint8Array): void;
  load_resources(bytes: Uint8Array): void;
  load_resources_with_skin_name(bytes: Uint8Array, skinName: string): void;
  render_frame(frameIndex: number, fps: number, width: number, height: number): Uint8Array;
  evaluate_frame(frameIndex: number, fps: number, width: number, height: number): void;
  rasterize_last_frame(): Uint8Array;
  load_presentation(bytes: Uint8Array): void;
  set_presentation_options(enabled: boolean, animate: boolean, duration: number): void;
  presentation_state_json(): string;
  gpu_frame_json(): string;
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
  clear_mv_frame(): void;
  set_mv_follow_runtime_background(enabled: boolean): void;
};

type RendererBindings = {
  default: (input?: URL) => Promise<unknown>;
  RendererSession: new () => RendererSession;
};

type WorkerScope = {
  addEventListener(type: 'message', listener: (event: MessageEvent<RendererWorkerRequest>) => void): void;
  postMessage(message: unknown, transfer?: Transferable[]): void;
  location: { origin: string };
};

const scope = self as unknown as WorkerScope;
let session: RendererSession | undefined;
let initializePromise: Promise<void> | undefined;
let pending = Promise.resolve();
let epoch = 0;
let lastFrame: number | undefined;
let lastFps = 0;
let lastAspect = 0;
let gpu: WebGpuRenderer | undefined;
let gpuFailure: string | undefined;
let presentationEnabled = false;
let displayCanvas: OffscreenCanvas | undefined;
let displayContext: OffscreenCanvasRenderingContext2D | null | undefined;
let displayImage: ImageData | undefined;
let wasmMemory: WebAssembly.Memory | undefined;
const mvSource = new MvFrameSource();
let mvLoaded = false;
let mvEnabled = false;
let mvBrightness = 100;
let mvMediaOffsetSeconds = 0;
let mvFrameActive = false;

scope.addEventListener('message', (event) => {
  const request = event.data;
  if (request.type === 'cancel') { epoch++; return; }
  const requestedEpoch = epoch;
  pending = pending.then(() => handleRequest(request, requestedEpoch));
});

async function handleRequest(request: RendererWorkerRequest, requestedEpoch: number) {
  try {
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
      case 'load_engine':
        requireSession().load_engine(new Uint8Array(requireBytes(request)));
        result = true;
        lastFrame = undefined;
        gpu?.clearTextures();
        break;
      case 'load_next_sekai_skin':
        requireSession().load_next_sekai_skin(new Uint8Array(requireBytes(request)));
        result = true;
        gpu?.clearTextures();
        break;
      case 'load_level':
        requireSession().load_level(new Uint8Array(requireBytes(request)));
        result = true;
        lastFrame = undefined;
        break;
      case 'load_resources':
        requireSession().load_resources_with_skin_name(new Uint8Array(requireBytes(request)), request.skinName ?? '');
        result = true;
        lastFrame = undefined;
        gpu?.clearTextures();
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
        requireSession().clear_mv_frame();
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
        result = true;
        break;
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
        lastFrame = undefined;
        break;
      case 'reset':
        requireSession().reset();
        lastFrame = undefined;
        result = true;
        break;
      case 'evaluate_frame':
        result = await advance(request, requestedEpoch);
        break;
      case 'render_frame': {
        const renderer = requireSession();
        const width = request.width ?? 0;
        const height = request.height ?? 0;
        const started = performance.now();
        let mvDecodeMs = 0, mvCompositeMs = 0, mvFrameBytes = 0;
        if (mvEnabled) {
          const mv = await mvSource.applyAt(
            (request.frameIndex ?? 0) / (request.fps ?? 60), width, height, mvBrightness, mvMediaOffsetSeconds, renderer,
            () => requestedEpoch === epoch
          );
          mvDecodeMs = mv.decodeMs; mvCompositeMs = mv.compositeMs; mvFrameBytes = mv.frameBytes;
          mvFrameActive = mv.present;
        } else if (mvFrameActive) {
          renderer.clear_mv_frame();
          mvFrameActive = false;
        }
        const audioEvents = await advance(request, requestedEpoch);
        const evaluated = performance.now();
        let pixels: Uint8Array | undefined;
        let backend: 'cpu' | 'webgpu' = 'cpu';
        let backendReason: string | undefined;
        if (request.backend && request.backend !== 'cpu') {
          try {
            if (gpuFailure) throw new Error(gpuFailure);
            gpu ??= await WebGpuRenderer.create();
            const gpuFrame = JSON.parse(renderer.gpu_frame_json()) as GpuFrame;
            pixels = await gpu.render(gpuFrame, renderer);
            if (presentationEnabled && !gpuFrame.ui) pixels = renderer.composite_presentation(pixels);
            backend = 'webgpu';
          } catch (error) {
            gpuFailure = error instanceof Error ? error.message : String(error);
            gpu?.destroy(); gpu = undefined;
            backendReason = `WebGPU fallback: ${gpuFailure}`;
          }
        }
        pixels ??= renderer.rasterize_last_frame();
        if (requestedEpoch !== epoch) throw new Error('Rendering cancelled.');
        const summary = JSON.parse(renderer.frame_summary_json());
        const scheduledLifeChanges = JSON.parse(renderer.frame_scheduled_life_changes_json());
        if (backend === 'webgpu') summary.unsupported = summary.unsupported.filter((feature: string) => feature !== 'web_gpu');
        const metadata = { backend, backendReason, adapterInfo: gpu?.adapterInfo, timings: { evaluationMs: evaluated - started - mvDecodeMs - mvCompositeMs, rasterMs: performance.now() - evaluated, mvDecodeMs, mvCompositeMs, mvFrameBytes }, presentationState: JSON.parse(renderer.presentation_state_json()) };
        const bitmap = bitmapFromRgb(pixels, width, height);
        if (bitmap) {
          result = { width, height, bitmap, summary, audioEvents, scheduledLifeChanges, ...metadata };
          transfer = [bitmap];
        } else {
          const buffer = new ArrayBuffer(pixels.byteLength);
          new Uint8Array(buffer).set(pixels);
          result = { width, height, rgb: buffer, summary, audioEvents, scheduledLifeChanges, ...metadata };
          transfer = [buffer];
        }
        break;
      }
      default:
        throw new Error(`Unknown renderer worker operation: ${request.type}`);
    }
    scope.postMessage({ id: request.id, ok: true, result }, transfer);
  } catch (error) {
    if (request.type === 'render_frame' || request.type === 'evaluate_frame') lastFrame = undefined;
    scope.postMessage({
      id: request.id,
      ok: false,
      error: error instanceof Error ? error.message : String(error)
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
  const aspect = width / height;
  if (lastFrame !== undefined && (target <= lastFrame || fps !== lastFps || aspect !== lastAspect)) {
    renderer.reset();
    lastFrame = undefined;
  }
  const audio: unknown[] = [];
  let eventCount = 0;
  for (let next = lastFrame === undefined ? 0 : lastFrame + 1; next <= target;) {
    if (requestedEpoch !== epoch) throw new Error('Rendering cancelled.');
    const end = next === 0 ? 0 : Math.min(target, next + 31);
    renderer.evaluate_frame(end, fps, width, height);
    for (const frame of JSON.parse(renderer.frame_audio_events_json())) {
      const count = frame.events.length + frame.scheduled.length + frame.loop_starts.length + frame.loop_stops.length;
      eventCount += count;
      if (eventCount > 200000) throw new Error('Watch audio event count exceeds the browser request limit.');
      if (count) audio.push(frame);
    }
    lastFrame = end;
    lastFps = fps;
    lastAspect = aspect;
    next = end + 1;
    if (next <= target) {
      scope.postMessage({ id: request.id, progress: { frameIndex: end, target } });
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
  }
  if (requestedEpoch !== epoch) throw new Error('Rendering cancelled.');
  return audio;
}

function requireSession(): RendererSession {
  if (!session) throw new Error('Renderer WebAssembly module is not initialized');
  return session;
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

function initialize(basePath: string): Promise<void> {
  if (!initializePromise) {
    initializePromise = (async () => {
      if (typeof WebAssembly === 'undefined') throw new Error('This browser does not support WebAssembly');
      const base = basePath ? `/${basePath.replace(/^\/+|\/+$/g, '')}/` : '/';
      const moduleUrl = new URL(`${base}renderer-wasm/sono_renderer_renderer.js`, scope.location.origin);
      const wasmUrl = new URL(`${base}renderer-wasm/sono_renderer_renderer_bg.wasm`, scope.location.origin);
      let bindings: RendererBindings;
      try {
        bindings = await import(/* @vite-ignore */ moduleUrl.href) as RendererBindings;
      } catch {
        throw new Error('Renderer WASM files are missing. From /web, run npm run renderer:wasm after installing the wasm32 target and wasm-bindgen CLI.');
      }
      const wasm = await bindings.default(wasmUrl) as { memory?: WebAssembly.Memory };
      wasmMemory = wasm.memory;
      session = new bindings.RendererSession();
    })();
  }
  return initializePromise;
}
