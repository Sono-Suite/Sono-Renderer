import shader from './sprites.wgsl?raw';
import uiQuadShader from './ui-quad.wgsl?raw';
import uiEffectShader from './ui-effect.wgsl?raw';
import {
  BoundedReadbackRing,
  CanvasContextConfigTracker,
  MvUploadTracker,
  emptyWebGpuStageTimings,
  type RenderPath,
  type RingTicket,
  type WebGpuStageTimings
} from './webgpu-lifecycle';

// WebGPU IDL bit flags, kept local because the installed TypeScript DOM
// declarations expose the GPU interfaces but omit these namespace globals.
const GPUShaderStage = { FRAGMENT: 2 };
const GPUTextureUsage = { COPY_SRC: 1, COPY_DST: 2, TEXTURE_BINDING: 4, RENDER_ATTACHMENT: 16 };
const GPUBufferUsage = { MAP_READ: 1, COPY_DST: 8, VERTEX: 32, UNIFORM: 64 };
const GPUMapMode = { READ: 1 };
const INSTANCE_FLOATS = 36;
const INSTANCE_STRIDE = INSTANCE_FLOATS * 4;
const INSTANCE_ATTRIBUTES: GPUVertexAttribute[] = Array.from({ length: 9 }, (_, i) => ({
  shaderLocation: i,
  offset: i * 16,
  format: 'float32x4'
}));
const UI_INSTANCE_FLOATS = 28; // 7 * vec4<f32>
const UI_INSTANCE_STRIDE = UI_INSTANCE_FLOATS * 4;
const UI_INSTANCE_ATTRIBUTES: GPUVertexAttribute[] = Array.from({ length: 7 }, (_, i) => ({
  shaderLocation: i,
  offset: i * 16,
  format: 'float32x4'
}));
const UI_EFFECT_UNIFORM_BYTES = (4 + 4 + 65 * 4) * 4; // 1072 bytes
const U32_MAX = 0xffffffff;

export type UiGpuBlend = 'normal' | 'add' | 'premul-normal' | 'premul-add';
export type UiGpuQuad = {
  bounds: [number, number, number, number];
  matrix: [number, number, number, number, number, number];
  rect: [number, number, number, number];
  source: [number, number, number, number];
  color: [number, number, number, number];
  opacity: number;
  radius: number;
  border: number;
  texture_index: number;
  mask_index: number;
  blend: UiGpuBlend;
};
export type UiGpuEffect =
  | { kind: 'glow'; sigma: number; radius: number; amount: number }
  | { kind: 'backlight'; sigma: number; radius: number; amount: number }
  | { kind: 'light-gain'; factor: number };
export type UiGpuCommand =
  | ({ kind: 'quad' } & UiGpuQuad)
  | { kind: 'begin-layer'; bounds: [number, number, number, number]; width: number; height: number }
  | { kind: 'end-layer'; bounds: [number, number, number, number]; width: number; height: number; effects: UiGpuEffect[]; opacity: number; blend: 'normal' | 'add' };
export type PreparedGpuUi = {
  texture_ids: number[];
  plan: { width: number; height: number; commands: UiGpuCommand[]; max_layer_depth: number };
};
export type GpuFrameBatch = [number, number, number] | [number, number, number, number];
export type GpuFrame = { width: number; height: number; base: number[]; draws?: { texture: number; params: number[]; blend_mode?: number }[]; instance_data?: Float32Array<ArrayBufferLike>; batches?: GpuFrameBatch[]; after_background_ui?: PreparedGpuUi; after_background_end_draw?: number; ui?: PreparedGpuUi };
export type ReadbackTicket = RingTicket;
export type MvGpuUpload = {
  source?: VideoFrame | OffscreenCanvas;
  width: number;
  height: number;
  brightnessPercent: number;
  changed?: boolean;
  frameToken?: number;
  fallbackToCanvas?: () => OffscreenCanvas;
};
export type { RenderPath, WebGpuStageTimings };
type TextureInfo = { id: number; width: number; height: number; revision?: number };
type TextureSource = { texture_info_json(): string; texture_bytes(id: number): Uint8Array };
type CachedTexture = { texture: GPUTexture; view: GPUTextureView; bindGroup: GPUBindGroup; uiBindGroup: GPUBindGroup; width: number; height: number; revision: number };
type UiLayerTex = { texture: GPUTexture; view: GPUTextureView; bindGroup: GPUBindGroup; width: number; height: number };
type UiDrawItem = { instanceIndex: number; blendIdx: number; bindGroup: GPUBindGroup; bindKey: string };
type UiStep =
  | { kind: 'layer'; targetIdx: number; width: number; height: number; clear: boolean; items: UiDrawItem[] }
  | { kind: 'effect'; srcIdx: number; auxIdx: number; dstIdx: number; width: number; height: number; uniformIdx: number };

function uiBlendIndex(blend: UiGpuBlend): number {
  if (blend === 'add') return 1;
  if (blend === 'premul-normal') return 2;
  if (blend === 'premul-add') return 3;
  return 0;
}

function uiBlendState(idx: number): GPUBlendState {
  const alpha: GPUBlendComponent = { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' };
  if (idx === 1) return { color: { srcFactor: 'src-alpha', dstFactor: 'one', operation: 'add' }, alpha };
  if (idx === 2) return { color: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' }, alpha };
  if (idx === 3) return { color: { srcFactor: 'one', dstFactor: 'one', operation: 'add' }, alpha };
  return { color: { srcFactor: 'src-alpha', dstFactor: 'one-minus-src-alpha', operation: 'add' }, alpha };
}

function fillGaussianWeights(out: Float32Array, floatOffset: number, sigma: number, radius: number): void {
  const r = Math.min(256, Math.max(1, radius | 0));
  const s = Math.max(0.25, sigma);
  const twoS2 = 2 * s * s;
  let total = 1;
  for (let k = 1; k <= r; k++) total += 2 * Math.exp(-(k * k) / twoS2);
  out.fill(0, floatOffset, floatOffset + 65 * 4);
  out[floatOffset] = 1 / total;
  for (let k = 1; k <= r; k++) out[floatOffset + k] = Math.exp(-(k * k) / twoS2) / total;
}

function nextPow2Min64(v: number): number {
  let n = Math.max(64, v | 0);
  n--;
  n |= n >> 1; n |= n >> 2; n |= n >> 4; n |= n >> 8; n |= n >> 16;
  return n + 1;
}

/** Rasterizes real prepared Watch sprite/particle draws and Runtime UI using instanced batching. No CPU frame upload. */
export class WebGpuRenderer {
  private textures = new Map<number, CachedTexture>();
  private uiLayers: UiLayerTex[] = [];
  private uiEffectUniforms: GPUBuffer[] = [];
  private uiEffectBindGroups = new Map<string, GPUBindGroup>();
  private uiEffectUniformScratch = new ArrayBuffer(UI_EFFECT_UNIFORM_BYTES);
  private uiEffectUniformU32 = new Uint32Array(this.uiEffectUniformScratch);
  private uiEffectUniformF32 = new Float32Array(this.uiEffectUniformScratch);
  private uiInstanceBuffer?: GPUBuffer;
  private uiInstanceCapacity = 0;
  private uiInstanceData?: Float32Array<ArrayBuffer>;
  private mvPatchScratch = new Float32Array(INSTANCE_FLOATS);
  private target?: GPUTexture;
  private targetView?: GPUTextureView;
  private directCanvas?: OffscreenCanvas;
  private directContext?: GPUCanvasContext;
  private directConfigTracker = new CanvasContextConfigTracker();
  private externalDirectCanvas?: OffscreenCanvas;
  private externalDirectContext?: GPUCanvasContext;
  private externalDirectConfigTracker = new CanvasContextConfigTracker();
  private readbackRing = new BoundedReadbackRing<GPUBuffer>(2);
  private mvUploadTracker = new MvUploadTracker();
  private lastStageTimings: WebGpuStageTimings = emptyWebGpuStageTimings();
  private instanceBuffer?: GPUBuffer;
  private instanceCapacity = 0;
  private instanceData?: Float32Array<ArrayBuffer>;
  private size = '';
  private lost?: string;
  private debugValidation = false;
  private experimentalPairedBlur = false;
  private experimentalHalfResolutionBlur = false;
  private fastHud = false;
  private uiEffectSampler?: GPUSampler;
  readonly adapterInfo: string;
  private constructor(
    private device: GPUDevice,
    private pipeline: GPURenderPipeline,
    private pipelineAdditive: GPURenderPipeline,
    private layout: GPUBindGroupLayout,
    private uiQuadLayout: GPUBindGroupLayout,
    private uiQuadRgba8: GPURenderPipeline[],
    private uiQuadF16: GPURenderPipeline[],
    private uiEffectLayout: GPUBindGroupLayout,
    private uiEffectPipeline: GPURenderPipeline,
    private uiDummyTex: GPUTexture,
    private uiDummyView: GPUTextureView,
    private uiDummyBindGroup: GPUBindGroup,
    adapter: GPUAdapter
  ) {
    this.adapterInfo = [adapter.info.vendor, adapter.info.architecture, adapter.info.device, adapter.info.description].filter(Boolean).join(' / ');
    this.uiEffectSampler = device.createSampler({ addressModeU: 'clamp-to-edge', addressModeV: 'clamp-to-edge', magFilter: 'linear', minFilter: 'linear' });
    device.onuncapturederror = (event) => { this.lost = `Uncaptured WebGPU error: ${event.error.message}`; };
    void device.lost.then((info) => { this.lost = info.message || info.reason; this.clearTextures(); });
  }

  static async create(): Promise<WebGpuRenderer> {
    if (!navigator.gpu) throw new Error('WebGPU is unavailable in this browser/context.');
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) throw new Error('No WebGPU adapter was returned.');
    const device = await adapter.requestDevice();
    try {
      device.pushErrorScope('validation');
      const module = device.createShaderModule({ code: shader, label: 'Sono Watch rasterizer' });
      const compilation = await module.getCompilationInfo();
      const errors = compilation.messages.filter((message) => message.type === 'error');
      if (errors.length) throw new Error(errors.map((message) => `${message.lineNum}: ${message.message}`).join('\n'));
      const layout = device.createBindGroupLayout({ entries: [
        { binding: 0, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'unfilterable-float', viewDimension: '2d' } }
      ] });
      const pipeline = await device.createRenderPipelineAsync({
        layout: device.createPipelineLayout({ bindGroupLayouts: [layout] }),
        vertex: {
          module,
          entryPoint: 'vs',
          buffers: [{ arrayStride: INSTANCE_STRIDE, stepMode: 'instance', attributes: INSTANCE_ATTRIBUTES }]
        },
        fragment: { module, entryPoint: 'fs', targets: [{ format: 'rgba8unorm', blend: { color: { srcFactor: 'src-alpha', dstFactor: 'one-minus-src-alpha', operation: 'add' }, alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' } } }] },
        primitive: { topology: 'triangle-list' }
      });
      const pipelineAdditive = await device.createRenderPipelineAsync({
        layout: device.createPipelineLayout({ bindGroupLayouts: [layout] }),
        vertex: {
          module,
          entryPoint: 'vs',
          buffers: [{ arrayStride: INSTANCE_STRIDE, stepMode: 'instance', attributes: INSTANCE_ATTRIBUTES }]
        },
        fragment: { module, entryPoint: 'fs', targets: [{ format: 'rgba8unorm', blend: uiBlendState(1) }] },
        primitive: { topology: 'triangle-list' }
      });

      const uiQuadModule = device.createShaderModule({ code: uiQuadShader, label: 'Sono Runtime UI quad shader' });
      const uiQuadLayout = device.createBindGroupLayout({ entries: [
        { binding: 0, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'unfilterable-float', viewDimension: '2d' } },
        { binding: 1, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'unfilterable-float', viewDimension: '2d' } }
      ] });
      const uiQuadPipeLayout = device.createPipelineLayout({ bindGroupLayouts: [uiQuadLayout] });
      const makeUiQuadPipe = (format: GPUTextureFormat, idx: number) => device.createRenderPipelineAsync({
        layout: uiQuadPipeLayout,
        vertex: { module: uiQuadModule, entryPoint: 'vs', buffers: [{ arrayStride: UI_INSTANCE_STRIDE, stepMode: 'instance', attributes: UI_INSTANCE_ATTRIBUTES }] },
        fragment: { module: uiQuadModule, entryPoint: 'fs', targets: [{ format, blend: uiBlendState(idx) }] },
        primitive: { topology: 'triangle-list' }
      });
      const uiQuadRgba8 = await Promise.all([0, 1, 2, 3].map((i) => makeUiQuadPipe('rgba8unorm', i)));
      const uiQuadF16 = await Promise.all([0, 1, 2, 3].map((i) => makeUiQuadPipe('rgba16float', i)));

      const uiEffectModule = device.createShaderModule({ code: uiEffectShader, label: 'Sono Runtime UI effect shader' });
      const uiEffectLayout = device.createBindGroupLayout({ entries: [
        { binding: 0, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float', viewDimension: '2d' } },
        { binding: 1, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float', viewDimension: '2d' } },
        { binding: 2, visibility: GPUShaderStage.FRAGMENT, buffer: { type: 'uniform' } },
        { binding: 3, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'filtering' } }
      ] });
      const uiEffectPipeline = await device.createRenderPipelineAsync({
        layout: device.createPipelineLayout({ bindGroupLayouts: [uiEffectLayout] }),
        vertex: { module: uiEffectModule, entryPoint: 'vs' },
        fragment: { module: uiEffectModule, entryPoint: 'fs', targets: [{ format: 'rgba16float' }] },
        primitive: { topology: 'triangle-list' }
      });

      const uiDummyTex = device.createTexture({ label: 'sono-ui-dummy', size: [1, 1], format: 'rgba8unorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
      device.queue.writeTexture({ texture: uiDummyTex }, new Uint8Array([0, 0, 0, 0]), { bytesPerRow: 4 }, [1, 1]);
      const uiDummyView = uiDummyTex.createView();
      const uiDummyBindGroup = device.createBindGroup({ layout: uiQuadLayout, entries: [
        { binding: 0, resource: uiDummyView },
        { binding: 1, resource: uiDummyView }
      ] });

      const error = await device.popErrorScope();
      if (error) throw new Error(error.message);
      return new WebGpuRenderer(device, pipeline, pipelineAdditive, layout, uiQuadLayout, uiQuadRgba8, uiQuadF16, uiEffectLayout, uiEffectPipeline, uiDummyTex, uiDummyView, uiDummyBindGroup, adapter);
    } catch (error) { device.destroy(); throw error; }
  }

  private ensureUiLayer(idx: number, minW: number, minH: number): UiLayerTex {
    const needW = Math.max(1, minW | 0);
    const needH = Math.max(1, minH | 0);
    const existing = this.uiLayers[idx];
    if (existing && existing.width >= needW && existing.height >= needH) return existing;
    while (this.uiLayers.length <= idx) {
      const w = this.uiLayers.length === idx ? nextPow2Min64(needW) : 1;
      const h = this.uiLayers.length === idx ? nextPow2Min64(needH) : 1;
      const texture = this.device.createTexture({ label: `sono-ui-layer-${this.uiLayers.length}`, size: [w, h], format: 'rgba16float', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING });
      const view = texture.createView();
      const bindGroup = this.device.createBindGroup({ layout: this.uiQuadLayout, entries: [
        { binding: 0, resource: view },
        { binding: 1, resource: this.uiDummyView }
      ] });
      this.uiLayers.push({ texture, view, bindGroup, width: w, height: h });
      this.uiEffectBindGroups.clear();
    }
    if (existing) {
      existing.texture.destroy();
      const w = nextPow2Min64(needW);
      const h = nextPow2Min64(needH);
      const texture = this.device.createTexture({ label: `sono-ui-layer-${idx}`, size: [w, h], format: 'rgba16float', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING });
      const view = texture.createView();
      const bindGroup = this.device.createBindGroup({ layout: this.uiQuadLayout, entries: [
        { binding: 0, resource: view },
        { binding: 1, resource: this.uiDummyView }
      ] });
      this.uiLayers[idx] = { texture, view, bindGroup, width: w, height: h };
      this.uiEffectBindGroups.clear();
    }
    return this.uiLayers[idx];
  }

  private writeEffectUniform(idx: number, dims: [number, number, number, number], scalar: number, sigma?: number, radius?: number, sampleScale = 1): void {
    while (this.uiEffectUniforms.length <= idx) {
      this.uiEffectUniforms.push(this.device.createBuffer({ size: UI_EFFECT_UNIFORM_BYTES, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST }));
    }
    const u32 = this.uiEffectUniformU32;
    const f32 = this.uiEffectUniformF32;
    u32[0] = dims[0]; u32[1] = dims[1]; u32[2] = dims[2]; u32[3] = dims[3];
    f32[4] = scalar; f32[5] = this.experimentalPairedBlur ? 1 : 0; f32[6] = sampleScale; f32[7] = 0;
    if (sigma !== undefined && radius !== undefined) fillGaussianWeights(f32, 8, sigma, radius);
    this.device.queue.writeBuffer(this.uiEffectUniforms[idx], 0, this.uiEffectUniformScratch);
  }

  private drawUiItems(pass: GPURenderPassEncoder, pipelines: GPURenderPipeline[], items: UiDrawItem[]): void {
    let curBlend = -1;
    let curKey = '';
    for (let i = 0; i < items.length; i++) {
      const item = items[i];
      if (curBlend !== item.blendIdx) {
        pass.setPipeline(pipelines[item.blendIdx]);
        curBlend = item.blendIdx;
      }
      if (!item.bindKey || curKey !== item.bindKey) {
        pass.setBindGroup(0, item.bindGroup);
        curKey = item.bindKey;
      }
      const start = item.instanceIndex;
      let end = start + 1;
      if (item.bindKey) {
        while (i + 1 < items.length) {
          const next = items[i + 1];
          if (next.blendIdx !== item.blendIdx || next.instanceIndex !== end || next.bindKey !== item.bindKey) break;
          end++; i++;
        }
      }
      pass.draw(6, end - start, 0, start);
    }
  }

  clearTextures(): void {
    for (const entry of this.textures.values()) entry.texture.destroy();
    this.textures.clear();
    for (const layer of this.uiLayers) layer.texture.destroy();
    this.uiLayers = [];
    for (const u of this.uiEffectUniforms) u.destroy();
    this.uiEffectUniforms = [];
    this.uiEffectBindGroups.clear();
    this.uiInstanceBuffer?.destroy(); this.uiInstanceBuffer = undefined;
    this.uiInstanceCapacity = 0; this.uiInstanceData = undefined;
    this.target?.destroy(); this.target = undefined; this.targetView = undefined;
    this.directCanvas = undefined; this.directContext = undefined;
    this.directConfigTracker.invalidate();
    this.externalDirectConfigTracker.invalidate();
    this.readbackRing.clear();
    this.mvUploadTracker.reset();
    this.instanceBuffer?.destroy(); this.instanceBuffer = undefined;
    this.instanceCapacity = 0;
    this.instanceData = undefined;
    this.size = '';
  }

  setDebugValidation(enabled: boolean): void {
    this.debugValidation = enabled;
  }

  setExperimentalBlurMode(mode: 'baseline' | 'paired' | 'half-resolution'): void {
    if (!this.debugValidation && mode !== 'baseline') throw new Error('Experimental blur modes require debug validation.');
    this.experimentalPairedBlur = mode !== 'baseline';
    this.experimentalHalfResolutionBlur = mode === 'half-resolution';
  }

  setFastHud(enabled: boolean): void {
    this.fastHud = enabled;
  }

  get observedReadbackSlotHighWater(): number { return this.readbackRing.observedMaxConcurrentSlots; }

  get stageTimings(): WebGpuStageTimings { return { ...this.lastStageTimings }; }

  get isDeviceLost(): boolean { return Boolean(this.lost); }

  invalidateCanvasConfig(): void {
    this.directConfigTracker.invalidate();
    this.externalDirectConfigTracker.invalidate();
  }

  async cancelPendingReadbacks(): Promise<void> {
    await this.readbackRing.cancelAll();
  }

  setDirectCanvas(canvas?: OffscreenCanvas): void {
    if (this.externalDirectCanvas === canvas) return;
    this.externalDirectCanvas = canvas;
    this.externalDirectContext = undefined;
    this.externalDirectConfigTracker.invalidate();
    if (canvas) {
      const context = canvas.getContext('webgpu') as GPUCanvasContext | null;
      if (!context) throw new Error('OffscreenCanvas WebGPU context is unavailable.');
      this.externalDirectContext = context;
      if (canvas.width > 0 && canvas.height > 0) {
        this.externalDirectConfigTracker.ensureConfigured(context, canvas, this.device, canvas.width, canvas.height, 'rgba8unorm', 'opaque', false);
      }
    }
  }

  destroy(): void {
    this.lost = 'WebGPU device was explicitly destroyed.';
    this.clearTextures();
    this.externalDirectCanvas = undefined;
    this.externalDirectContext = undefined;
    this.externalDirectConfigTracker.invalidate();
    this.uiDummyTex.destroy();
    this.device.destroy();
  }

  async render(frame: GpuFrame, source: TextureSource, direct = false, deferReadback = false, mvGpu?: MvGpuUpload, presentOnly = false): Promise<Uint8Array<ArrayBuffer> | ImageBitmap | ReadbackTicket | undefined> {
    if (this.lost) throw new Error(`WebGPU device lost: ${this.lost}`);
    const { width, height } = frame;
    const max = this.device.limits.maxTextureDimension2D;
    if (width > max || height > max) throw new Error(`Resolution exceeds GPU texture limit ${max}.`);
    const useDirect = direct || presentOnly;
    this.lastStageTimings = emptyWebGpuStageTimings(useDirect ? 'direct-bitmap' : 'readback-composite');
    const uploadStarted = performance.now();
    const textureInfo = JSON.parse(source.texture_info_json()) as TextureInfo[];
    const activeTextures = new Set(textureInfo.map((info) => info.id));
    for (const [id, entry] of this.textures) if (!activeTextures.has(id)) {
      entry.texture.destroy(); this.textures.delete(id);
      if (id === 1) this.mvUploadTracker.reset();
    }
    let bytes = 0;
    for (const info of textureInfo) {
      if (info.width > max || info.height > max) throw new Error('An atlas exceeds the GPU texture size limit.');
      bytes += info.width * info.height * 4;
      if (bytes > 256 * 1024 * 1024) throw new Error('GPU texture cache exceeds 256 MiB.');
      const revision = info.revision ?? 0;
      const cached = this.textures.get(info.id);
      if (mvGpu && info.id === 1) {
        let mvWidth = mvGpu.width, mvHeight = mvGpu.height;
        const reusableMv = Boolean(cached && cached.width === mvWidth && cached.height === mvHeight);
        if (!this.mvUploadTracker.shouldUpload(mvGpu.frameToken, mvGpu.changed, mvWidth, mvHeight, mvGpu.brightnessPercent, reusableMv)) {
          continue;
        }
        let uploadSource = mvGpu.source;
        if (!uploadSource && mvGpu.fallbackToCanvas) {
          uploadSource = mvGpu.fallbackToCanvas();
          mvWidth = uploadSource.width;
          mvHeight = uploadSource.height;
          mvGpu.width = mvWidth;
          mvGpu.height = mvHeight;
        }
        if (!uploadSource) throw new Error('MV GPU upload source is unavailable.');
        let uploadWidth = mvWidth, uploadHeight = mvHeight;
        const ensureMvTexture = (w: number, h: number) => {
          const canReuse = Boolean(cached && cached.width === w && cached.height === h);
          const tex = canReuse ? cached!.texture : this.device.createTexture({ label: 'sono-mv-texture', size: [w, h], format: 'rgba8unorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST | GPUTextureUsage.RENDER_ATTACHMENT });
          const view = canReuse ? cached!.view : tex.createView();
          const bindGroup = canReuse ? cached!.bindGroup : this.device.createBindGroup({ layout: this.layout, entries: [{ binding: 0, resource: view }] });
          const uiBindGroup = canReuse ? cached!.uiBindGroup : this.device.createBindGroup({ layout: this.uiQuadLayout, entries: [{ binding: 0, resource: view }, { binding: 1, resource: this.uiDummyView }] });
          return { texture: tex, view, bindGroup, uiBindGroup };
        };
        let mvEntry = ensureMvTexture(uploadWidth, uploadHeight);
        try {
          try {
            this.device.queue.copyExternalImageToTexture({ source: uploadSource }, { texture: mvEntry.texture }, [uploadWidth, uploadHeight]);
          } catch (uploadError) {
            if (typeof VideoFrame !== 'undefined' && uploadSource instanceof VideoFrame && mvGpu.fallbackToCanvas) {
              const fallbackCanvas = mvGpu.fallbackToCanvas();
              uploadWidth = fallbackCanvas.width;
              uploadHeight = fallbackCanvas.height;
              mvGpu.width = uploadWidth;
              mvGpu.height = uploadHeight;
              if (uploadWidth !== mvWidth || uploadHeight !== mvHeight) {
                if (!cached || mvEntry.texture !== cached.texture) mvEntry.texture.destroy();
                mvEntry = ensureMvTexture(uploadWidth, uploadHeight);
              }
              this.device.queue.copyExternalImageToTexture({ source: fallbackCanvas }, { texture: mvEntry.texture }, [uploadWidth, uploadHeight]);
            } else {
              throw uploadError;
            }
          }
        } catch (finalError) {
          if (!cached || mvEntry.texture !== cached.texture) mvEntry.texture.destroy();
          throw finalError;
        }
        this.mvUploadTracker.recordUpload(mvGpu.frameToken, uploadWidth, uploadHeight, mvGpu.brightnessPercent);
        this.textures.set(info.id, { ...mvEntry, width: uploadWidth, height: uploadHeight, revision });
        if (cached && mvEntry.texture !== cached.texture) cached.texture.destroy();
        continue;
      }
      if (cached && cached.width === info.width && cached.height === info.height && cached.revision === revision) continue;
      const pixels = source.texture_bytes(info.id);
      if (pixels.byteLength !== info.width * info.height * 4) throw new Error('GPU texture length does not match its dimensions.');
      const reusable = cached && cached.width === info.width && cached.height === info.height;
      const texture = reusable
        ? cached.texture
        : this.device.createTexture({ label: `sono-texture-${info.id}`, size: [info.width, info.height], format: 'rgba8unorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
      const view = reusable ? cached.view : texture.createView();
      const bindGroup = reusable ? cached.bindGroup : this.device.createBindGroup({ layout: this.layout, entries: [{ binding: 0, resource: view }] });
      const uiBindGroup = reusable ? cached.uiBindGroup : this.device.createBindGroup({ layout: this.uiQuadLayout, entries: [{ binding: 0, resource: view }, { binding: 1, resource: this.uiDummyView }] });
      try {
        this.device.queue.writeTexture({ texture }, pixels as Uint8Array<ArrayBuffer>, { bytesPerRow: info.width * 4 }, [info.width, info.height]);
      } catch (writeError) {
        if (!reusable) texture.destroy();
        throw writeError;
      }
      this.textures.set(info.id, { texture, view, bindGroup, uiBindGroup, width: info.width, height: info.height, revision });
      if (cached && !reusable) cached.texture.destroy();
    }
    this.lastStageTimings.textureUploadMs = performance.now() - uploadStarted;
    const padded = Math.ceil(width * 4 / 256) * 256;
    const resized = this.size !== `${width}x${height}`;
    if (resized && this.readbackRing.hasBusySlots) throw new Error('Cannot resize WebGPU targets while readback tickets are outstanding.');
    const validateFrame = resized || this.debugValidation;
    let errorScopePushed = false;
    if (validateFrame) {
      this.device.pushErrorScope('validation');
      errorScopePushed = true;
    }
    let slotIndex = -1;
    let slotGeneration = 0;
    let submittedSlot: ReturnType<BoundedReadbackRing<GPUBuffer>['acquire']>['slot'] | undefined;
    let submittedGeneration = 0;
    try {
      if (resized) {
        this.target?.destroy(); this.target = undefined; this.targetView = undefined;
        this.readbackRing.clear();
        this.size = `${width}x${height}`;
      }
      if (presentOnly) {
        if (!this.externalDirectCanvas || !this.externalDirectContext) throw new Error('No preview OffscreenCanvas is attached.');
        this.externalDirectConfigTracker.ensureConfigured(this.externalDirectContext, this.externalDirectCanvas, this.device, width, height, 'rgba8unorm', 'opaque', true);
      } else if (direct) {
        if (typeof OffscreenCanvas === 'undefined') throw new Error('OffscreenCanvas is unavailable.');
        if (!this.directCanvas || !this.directContext || this.directCanvas.width !== width || this.directCanvas.height !== height) {
          this.directCanvas = new OffscreenCanvas(width, height);
          const context = this.directCanvas.getContext('webgpu') as GPUCanvasContext | null;
          if (!context) throw new Error('OffscreenCanvas WebGPU context is unavailable.');
          this.directContext = context;
          this.directConfigTracker.invalidate();
        }
        this.directConfigTracker.ensureConfigured(this.directContext, this.directCanvas, this.device, width, height, 'rgba8unorm', 'opaque', false);
      } else {
        if (!this.target) {
          this.target = this.device.createTexture({ label: 'sono-readback-target', size: [width, height], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC });
          this.targetView = this.target.createView();
        }
        const acquired = this.readbackRing.acquire(
          padded * height,
          deferReadback,
          (byteLength) => this.device.createBuffer({ size: byteLength, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ })
        );
        slotIndex = acquired.slotIndex;
        slotGeneration = acquired.generation;
      }
      const drawCount = frame.instance_data ? frame.instance_data.length / INSTANCE_FLOATS : (frame.draws?.length ?? 0);
      if (!Number.isInteger(drawCount)) throw new Error('Invalid binary GPU draw buffer length.');
      const byteLength = INSTANCE_STRIDE * drawCount;
      if (byteLength > this.device.limits.maxBufferSize) throw new Error('Draw parameters exceed GPU buffer limits.');
      const batches: { texture: number; first: number; count: number; blendMode: number }[] = [];
      if (byteLength > 0) {
        if (!this.instanceBuffer || this.instanceCapacity < byteLength) {
          this.instanceBuffer?.destroy();
          let nextCap = Math.max(this.instanceCapacity || INSTANCE_STRIDE * 64, INSTANCE_STRIDE * 64);
          while (nextCap < byteLength) nextCap *= 2;
          nextCap = Math.min(nextCap, this.device.limits.maxBufferSize);
          this.instanceBuffer = this.device.createBuffer({ size: nextCap, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
          this.instanceCapacity = nextCap;
          this.instanceData = new Float32Array(new ArrayBuffer(nextCap));
        }
        const parameters = this.instanceData!;
        if (frame.instance_data) {
          if (!frame.batches) throw new Error('Binary GPU draws are missing their batch table.');
          for (const [texture, first, count, blendMode = 0] of frame.batches) batches.push({ texture, first, count, blendMode });
        } else {
          for (let index = 0; index < (frame.draws?.length ?? 0); index++) {
            const draw = frame.draws![index];
            if (draw.params.length !== INSTANCE_FLOATS) throw new Error('Invalid prepared GPU draw.');
            parameters.set(draw.params, index * INSTANCE_FLOATS);
            const blendMode = draw.blend_mode ?? 0;
            const last = batches[batches.length - 1];
            if (last && last.texture === draw.texture && last.blendMode === blendMode) last.count++;
            else batches.push({ texture: draw.texture, first: index, count: 1, blendMode });
          }
        }
      }

      // Build Runtime UI instance buffer + pre-pass layer/effect steps.
      const uiSteps: UiStep[] = [];
      let afterBgMainItems: UiDrawItem[] = [];
      let uiMainItems: UiDrawItem[] = [];
      let uiInstanceCount = 0;
      const afterBgCmds = frame.after_background_ui?.plan.commands ?? [];
      const uiCmds = frame.ui?.plan.commands ?? [];
      if (afterBgCmds.length > 0 || uiCmds.length > 0) {
        let maxInstances = 0;
        for (const c of afterBgCmds) if (c.kind === 'quad' || c.kind === 'end-layer') maxInstances++;
        for (const c of uiCmds) if (c.kind === 'quad' || c.kind === 'end-layer') maxInstances++;
        const neededBytes = maxInstances * UI_INSTANCE_STRIDE;
        if (!this.uiInstanceBuffer || this.uiInstanceCapacity < neededBytes) {
          this.uiInstanceBuffer?.destroy();
          let nextCap = Math.max(this.uiInstanceCapacity || UI_INSTANCE_STRIDE * 64, UI_INSTANCE_STRIDE * 64);
          while (nextCap < neededBytes) nextCap *= 2;
          this.uiInstanceBuffer = this.device.createBuffer({ size: nextCap, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
          this.uiInstanceCapacity = nextCap;
          this.uiInstanceData = new Float32Array(new ArrayBuffer(nextCap));
        }
        const data = this.uiInstanceData!;
        const pushInst = (bounds: number[], m: number[], tw: number, th: number, rect: number[], src: number[], color: number[], flags: number[]): number => {
          const idx = uiInstanceCount++;
          const o = idx * UI_INSTANCE_FLOATS;
          data[o] = bounds[0]; data[o + 1] = bounds[1]; data[o + 2] = bounds[2]; data[o + 3] = bounds[3];
          data[o + 4] = m[0]; data[o + 5] = m[1]; data[o + 6] = m[2]; data[o + 7] = m[3];
          data[o + 8] = m[4]; data[o + 9] = m[5]; data[o + 10] = tw; data[o + 11] = th;
          data[o + 12] = rect[0]; data[o + 13] = rect[1]; data[o + 14] = rect[2]; data[o + 15] = rect[3];
          data[o + 16] = src[0]; data[o + 17] = src[1]; data[o + 18] = src[2]; data[o + 19] = src[3];
          data[o + 20] = color[0]; data[o + 21] = color[1]; data[o + 22] = color[2]; data[o + 23] = color[3];
          data[o + 24] = flags[0]; data[o + 25] = flags[1]; data[o + 26] = flags[2]; data[o + 27] = flags[3];
          return idx;
        };
        if (frame.after_background_ui && afterBgCmds.length > 0) {
          const abUi = frame.after_background_ui;
          for (const cmd of afterBgCmds) {
            if (cmd.kind === 'quad') {
              const mode = cmd.texture_index === U32_MAX ? 0 : cmd.mask_index !== U32_MAX ? 2 : 1;
              const instIdx = pushInst(cmd.bounds, cmd.matrix, width, height, cmd.rect, cmd.source, cmd.color, [cmd.opacity, cmd.radius, cmd.border, mode]);
              let bindGroup = this.uiDummyBindGroup;
              let bindKey = 'd';
              if (cmd.texture_index !== U32_MAX) {
                const tEntry = this.textures.get(abUi.texture_ids[cmd.texture_index]);
                if (!tEntry) throw new Error('AfterBackground watermark quad references a missing texture.');
                bindGroup = tEntry.uiBindGroup;
                bindKey = `t${abUi.texture_ids[cmd.texture_index]}`;
              }
              afterBgMainItems.push({ instanceIndex: instIdx, blendIdx: uiBlendIndex(cmd.blend), bindGroup, bindKey });
            }
          }
        }
      }
      if (frame.ui && frame.ui.plan.commands.length > 0) {
        const ui = frame.ui;
        const cmds = ui.plan.commands;
        const data = this.uiInstanceData!;
        const pushInst = (bounds: number[], m: number[], tw: number, th: number, rect: number[], src: number[], color: number[], flags: number[]): number => {
          const idx = uiInstanceCount++;
          const o = idx * UI_INSTANCE_FLOATS;
          data[o] = bounds[0]; data[o + 1] = bounds[1]; data[o + 2] = bounds[2]; data[o + 3] = bounds[3];
          data[o + 4] = m[0]; data[o + 5] = m[1]; data[o + 6] = m[2]; data[o + 7] = m[3];
          data[o + 8] = m[4]; data[o + 9] = m[5]; data[o + 10] = tw; data[o + 11] = th;
          data[o + 12] = rect[0]; data[o + 13] = rect[1]; data[o + 14] = rect[2]; data[o + 15] = rect[3];
          data[o + 16] = src[0]; data[o + 17] = src[1]; data[o + 18] = src[2]; data[o + 19] = src[3];
          data[o + 20] = color[0]; data[o + 21] = color[1]; data[o + 22] = color[2]; data[o + 23] = color[3];
          data[o + 24] = flags[0]; data[o + 25] = flags[1]; data[o + 26] = flags[2]; data[o + 27] = flags[3];
          return idx;
        };
        let cursor = 0;
        let nextLayer = 2; // 0 = blur_h, 1 = temp
        let nextUniform = 0;
        const walk = (targetLayerIdx: number | undefined, tw: number, th: number): UiDrawItem[] => {
          let items: UiDrawItem[] = [];
          let firstPass = true;
          while (cursor < cmds.length) {
            const cmd = cmds[cursor++];
            if (cmd.kind === 'quad') {
              const mode = cmd.texture_index === U32_MAX ? 0 : cmd.mask_index !== U32_MAX ? 2 : 1;
              const instIdx = pushInst(cmd.bounds, cmd.matrix, tw, th, cmd.rect, cmd.source, cmd.color, [cmd.opacity, cmd.radius, cmd.border, mode]);
              let bindGroup = this.uiDummyBindGroup;
              let bindKey = 'd';
              if (cmd.texture_index !== U32_MAX) {
                const tEntry = this.textures.get(ui.texture_ids[cmd.texture_index]);
                if (!tEntry) throw new Error('UI GPU quad references a missing texture.');
                if (cmd.mask_index !== U32_MAX) {
                  const mEntry = this.textures.get(ui.texture_ids[cmd.mask_index]);
                  if (!mEntry) throw new Error('UI GPU quad references a missing mask texture.');
                  bindGroup = this.device.createBindGroup({ layout: this.uiQuadLayout, entries: [{ binding: 0, resource: tEntry.view }, { binding: 1, resource: mEntry.view }] });
                  bindKey = '';
                } else {
                  bindGroup = tEntry.uiBindGroup;
                  bindKey = `t${ui.texture_ids[cmd.texture_index]}`;
                }
              }
              items.push({ instanceIndex: instIdx, blendIdx: uiBlendIndex(cmd.blend), bindGroup, bindKey });
            } else if (cmd.kind === 'begin-layer') {
              const childIdx = nextLayer++;
              this.ensureUiLayer(childIdx, cmd.width, cmd.height);
              if (targetLayerIdx !== undefined && (items.length > 0 || firstPass)) {
                uiSteps.push({ kind: 'layer', targetIdx: targetLayerIdx, width: tw, height: th, clear: firstPass, items });
                items = [];
                firstPass = false;
              }
              const returned = walk(childIdx, cmd.width, cmd.height);
              for (const r of returned) {
                const o = r.instanceIndex * UI_INSTANCE_FLOATS;
                data[o + 10] = tw;
                data[o + 11] = th;
              }
              items.push(...returned);
            } else {
              const myIdx = targetLayerIdx!;
              uiSteps.push({ kind: 'layer', targetIdx: myIdx, width: cmd.width, height: cmd.height, clear: firstPass, items });
              let curTexIdx = myIdx;
              const activeEffects = this.fastHud
                ? cmd.effects.filter((eff) => eff.kind !== 'glow' && eff.kind !== 'backlight')
                : cmd.effects;
              for (const eff of activeEffects) {
                if (eff.kind === 'glow' || eff.kind === 'backlight') {
                  const halfRes = this.experimentalHalfResolutionBlur && (eff.radius | 0) >= 32 && cmd.width >= 2 && cmd.height >= 2 && cmd.width % 2 === 0 && cmd.height % 2 === 0;
                  const stageWidth = halfRes ? cmd.width / 2 : cmd.width;
                  const stageHeight = halfRes ? cmd.height / 2 : cmd.height;
                  const r = Math.min(256, Math.max(1, halfRes ? Math.ceil((eff.radius | 0) / 2) : (eff.radius | 0)));
                  const sigma = halfRes ? eff.sigma / 2 : eff.sigma;
                  this.ensureUiLayer(0, stageWidth, stageHeight);
                  this.ensureUiLayer(1, stageWidth, stageHeight);
                  const dstIdx = curTexIdx === 1 ? myIdx : 1;
                  const uH = nextUniform++;
                  this.writeEffectUniform(uH, [stageWidth, stageHeight, r, 0], 0, sigma, r, halfRes ? 2 : 1);
                  uiSteps.push({ kind: 'effect', srcIdx: curTexIdx, auxIdx: curTexIdx, dstIdx: 0, width: stageWidth, height: stageHeight, uniformIdx: uH });
                  const uV = nextUniform++;
                  this.writeEffectUniform(uV, [cmd.width, cmd.height, r, eff.kind === 'glow' ? 1 : 2], eff.amount, sigma, r, halfRes ? 2 : 1);
                  uiSteps.push({ kind: 'effect', srcIdx: curTexIdx, auxIdx: 0, dstIdx, width: cmd.width, height: cmd.height, uniformIdx: uV });
                  curTexIdx = dstIdx;
                } else {
                  this.ensureUiLayer(1, cmd.width, cmd.height);
                  const dstIdx = curTexIdx === 1 ? myIdx : 1;
                  const u = nextUniform++;
                  this.writeEffectUniform(u, [cmd.width, cmd.height, 0, 3], eff.factor);
                  uiSteps.push({ kind: 'effect', srcIdx: curTexIdx, auxIdx: curTexIdx, dstIdx, width: cmd.width, height: cmd.height, uniformIdx: u });
                  curTexIdx = dstIdx;
                }
              }
              let resultIdx = curTexIdx;
              if (resultIdx === 1) {
                const finalSlot = nextLayer++;
                this.ensureUiLayer(finalSlot, cmd.width, cmd.height);
                const u = nextUniform++;
                this.writeEffectUniform(u, [cmd.width, cmd.height, 0, 3], 1.0);
                uiSteps.push({ kind: 'effect', srcIdx: 1, auxIdx: 1, dstIdx: finalSlot, width: cmd.width, height: cmd.height, uniformIdx: u });
                resultIdx = finalSlot;
              }
              const instIdx = pushInst(cmd.bounds, [1, 0, 0, 1, 0, 0], 1, 1, [0, 0, 0, 0], [0, 0, 0, 0], [1, 1, 1, 1], [cmd.opacity, 0, 0, 3]);
              const blendIdx = cmd.blend === 'add' ? 3 : 2;
              return [{ instanceIndex: instIdx, blendIdx, bindGroup: this.uiLayers[resultIdx].bindGroup, bindKey: `l${resultIdx}` }];
            }
          }
          return items;
        };
        uiMainItems = walk(undefined, width, height);
      }

      if (byteLength > 0) {
        if (frame.instance_data && mvGpu) {
          this.device.queue.writeBuffer(this.instanceBuffer!, 0, frame.instance_data);
          const brightness = mvGpu.brightnessPercent / 100;
          for (const batch of batches) {
            if (batch.texture !== 1) continue;
            for (let index = batch.first; index < batch.first + batch.count; index++) {
              const srcOffset = index * INSTANCE_FLOATS;
              this.mvPatchScratch.set(frame.instance_data.subarray(srcOffset, srcOffset + INSTANCE_FLOATS));
              this.mvPatchScratch[16] = 0;
              this.mvPatchScratch[17] = 0;
              this.mvPatchScratch[18] = mvGpu.width;
              this.mvPatchScratch[19] = mvGpu.height;
              this.mvPatchScratch[27] = brightness;
              this.device.queue.writeBuffer(this.instanceBuffer!, srcOffset * 4, this.mvPatchScratch, 0, INSTANCE_FLOATS);
            }
          }
        }
        else if (frame.instance_data) this.device.queue.writeBuffer(this.instanceBuffer!, 0, frame.instance_data);
        else this.device.queue.writeBuffer(this.instanceBuffer!, 0, this.instanceData!, 0, drawCount * INSTANCE_FLOATS);
      }
      if (uiInstanceCount > 0) {
        this.device.queue.writeBuffer(this.uiInstanceBuffer!, 0, this.uiInstanceData!, 0, uiInstanceCount * UI_INSTANCE_FLOATS);
      }
      const encodeStarted = performance.now();
      const encoder = this.device.createCommandEncoder();
      for (const step of uiSteps) {
        if (step.kind === 'layer') {
          const target = this.uiLayers[step.targetIdx];
          const lpass = encoder.beginRenderPass({ colorAttachments: [{ view: target.view, clearValue: { r: 0, g: 0, b: 0, a: 0 }, loadOp: step.clear ? 'clear' : 'load', storeOp: 'store' }] });
          if (step.items.length > 0) {
            lpass.setViewport(0, 0, step.width, step.height, 0, 1);
            lpass.setScissorRect(0, 0, step.width, step.height);
            lpass.setVertexBuffer(0, this.uiInstanceBuffer!, 0, uiInstanceCount * UI_INSTANCE_STRIDE);
            this.drawUiItems(lpass, this.uiQuadF16, step.items);
          }
          lpass.end();
        } else {
          const src = this.uiLayers[step.srcIdx];
          const aux = this.uiLayers[step.auxIdx];
          const dst = this.uiLayers[step.dstIdx];
          const ebgKey = `${step.srcIdx}:${step.auxIdx}:${step.uniformIdx}`;
          let ebg = this.uiEffectBindGroups.get(ebgKey);
          if (!ebg) {
            ebg = this.device.createBindGroup({ layout: this.uiEffectLayout, entries: [
              { binding: 0, resource: src.view },
              { binding: 1, resource: aux.view },
              { binding: 2, resource: { buffer: this.uiEffectUniforms[step.uniformIdx] } },
              { binding: 3, resource: this.uiEffectSampler! }
            ] });
            this.uiEffectBindGroups.set(ebgKey, ebg);
          }
          const epass = encoder.beginRenderPass({ colorAttachments: [{ view: dst.view, clearValue: { r: 0, g: 0, b: 0, a: 0 }, loadOp: 'clear', storeOp: 'store' }] });
          epass.setViewport(0, 0, step.width, step.height, 0, 1);
          epass.setScissorRect(0, 0, step.width, step.height);
          epass.setPipeline(this.uiEffectPipeline);
          epass.setBindGroup(0, ebg);
          epass.draw(3);
          epass.end();
        }
      }
      const targetContext = presentOnly ? this.externalDirectContext! : this.directContext!;
      const targetCanvas = presentOnly ? this.externalDirectCanvas! : this.directCanvas!;
      const targetTracker = presentOnly ? this.externalDirectConfigTracker : this.directConfigTracker;
      const outputView = useDirect
        ? targetTracker.acquireCurrentTexture(targetContext, targetCanvas, this.device, width, height, 'rgba8unorm', 'opaque', presentOnly).texture.createView()
        : this.targetView!;
      const pass = encoder.beginRenderPass({ colorAttachments: [{ view: outputView, clearValue: { r: frame.base[0] / 255, g: frame.base[1] / 255, b: frame.base[2] / 255, a: 1 }, loadOp: 'clear', storeOp: 'store' }] });
      if (afterBgMainItems.length > 0) {
        const afterBgEnd = frame.after_background_end_draw ?? 0;
        if (batches.length > 0 && afterBgEnd > 0) {
          pass.setPipeline(this.pipeline);
          pass.setVertexBuffer(0, this.instanceBuffer!, 0, byteLength);
          let boundTexture: number | undefined;
          let boundBlend: number | undefined;
          for (const batch of batches) {
            if (batch.first >= afterBgEnd) break;
            const count = Math.min(batch.first + batch.count, afterBgEnd) - batch.first;
            if (boundBlend !== batch.blendMode) {
              pass.setPipeline(batch.blendMode === 1 ? this.pipelineAdditive : this.pipeline);
              boundBlend = batch.blendMode;
            }
            if (boundTexture !== batch.texture) {
              const entry = this.textures.get(batch.texture);
              if (!entry) throw new Error('GPU draw references a missing texture.');
              pass.setBindGroup(0, entry.bindGroup);
              boundTexture = batch.texture;
            }
            pass.draw(6, count, 0, batch.first);
          }
        }
        pass.setVertexBuffer(0, this.uiInstanceBuffer!, 0, uiInstanceCount * UI_INSTANCE_STRIDE);
        this.drawUiItems(pass, this.uiQuadRgba8, afterBgMainItems);
        if (batches.length > 0) {
          pass.setPipeline(this.pipeline);
          pass.setVertexBuffer(0, this.instanceBuffer!, 0, byteLength);
          let boundTexture: number | undefined;
          let boundBlend: number | undefined;
          for (const batch of batches) {
            const batchEnd = batch.first + batch.count;
            if (batchEnd <= afterBgEnd) continue;
            const first = Math.max(batch.first, afterBgEnd);
            const count = batchEnd - first;
            if (boundBlend !== batch.blendMode) {
              pass.setPipeline(batch.blendMode === 1 ? this.pipelineAdditive : this.pipeline);
              boundBlend = batch.blendMode;
            }
            if (boundTexture !== batch.texture) {
              const entry = this.textures.get(batch.texture);
              if (!entry) throw new Error('GPU draw references a missing texture.');
              pass.setBindGroup(0, entry.bindGroup);
              boundTexture = batch.texture;
            }
            pass.draw(6, count, 0, first);
          }
        }
      } else if (batches.length > 0) {
        pass.setPipeline(this.pipeline);
        pass.setVertexBuffer(0, this.instanceBuffer!, 0, byteLength);
        let boundTexture: number | undefined;
        let boundBlend: number | undefined;
        for (const batch of batches) {
          if (boundBlend !== batch.blendMode) {
            pass.setPipeline(batch.blendMode === 1 ? this.pipelineAdditive : this.pipeline);
            boundBlend = batch.blendMode;
          }
          if (boundTexture !== batch.texture) {
            const entry = this.textures.get(batch.texture);
            if (!entry) throw new Error('GPU draw references a missing texture.');
            pass.setBindGroup(0, entry.bindGroup);
            boundTexture = batch.texture;
          }
          pass.draw(6, batch.count, 0, batch.first);
        }
      }
      if (uiMainItems.length > 0) {
        pass.setVertexBuffer(0, this.uiInstanceBuffer!, 0, uiInstanceCount * UI_INSTANCE_STRIDE);
        this.drawUiItems(pass, this.uiQuadRgba8, uiMainItems);
      }
      pass.end();
      if (!useDirect) encoder.copyTextureToBuffer({ texture: this.target! }, { buffer: this.readbackRing.slots[slotIndex].buffer, bytesPerRow: padded }, [width, height]);
      this.device.queue.submit([encoder.finish()]);
      this.lastStageTimings.encodeSubmitMs = performance.now() - encodeStarted;
      submittedSlot = useDirect ? undefined : this.readbackRing.slots[slotIndex];
      submittedGeneration = useDirect ? 0 : slotGeneration;
      if (submittedSlot) {
        submittedSlot.mapped = submittedSlot.buffer.mapAsync(GPUMapMode.READ);
        void submittedSlot.mapped.catch(() => undefined);
      }
    } finally {
      if (errorScopePushed && !submittedSlot) {
        errorScopePushed = false;
        void this.device.popErrorScope().catch(() => undefined);
      }
    }
    if (errorScopePushed) {
      errorScopePushed = false;
      const validation = await this.device.popErrorScope();
      if (validation) {
        if (submittedSlot && submittedSlot.generation === submittedGeneration) {
          try { await submittedSlot.mapped; } catch { /* validation error takes precedence */ }
          this.readbackRing.release({ slot: slotIndex, generation: submittedGeneration });
        }
        throw new Error(validation.message);
      }
    }
    if (presentOnly) return undefined;
    if (direct) {
      const transferStarted = performance.now();
      const bitmap = this.directCanvas!.transferToImageBitmap();
      this.lastStageTimings.transferToBitmapMs = performance.now() - transferStarted;
      return bitmap;
    }
    const ticket: ReadbackTicket = { slot: slotIndex, width, height, padded, generation: submittedGeneration };
    if (deferReadback) return ticket;
    return this.resolveReadback(ticket);
  }

  async resolveReadback(ticket: ReadbackTicket): Promise<Uint8Array<ArrayBuffer>> {
    const slot = this.readbackRing.validateForResolve(ticket);
    const waitStarted = performance.now();
    await slot.mapped;
    this.lastStageTimings.mapAsyncWaitMs = performance.now() - waitStarted;
    try {
      const copyStarted = performance.now();
      const mapped = new Uint8Array(slot.buffer.getMappedRange());
      const rgb = new Uint8Array(new ArrayBuffer(ticket.width * ticket.height * 3));
      for (let y = 0; y < ticket.height; y++) {
        let offset = y * ticket.padded;
        let target = y * ticket.width * 3;
        for (let x = 0; x < ticket.width; x++) {
          rgb[target++] = mapped[offset];
          rgb[target++] = mapped[offset + 1];
          rgb[target++] = mapped[offset + 2];
          offset += 4;
        }
      }
      this.lastStageTimings.rgbaToRgbCopyMs = performance.now() - copyStarted;
      return rgb;
    } finally { this.readbackRing.release(ticket); }
  }

  async renderReadbackBatch(frames: Array<{ frame: GpuFrame; source: TextureSource }>): Promise<Uint8Array<ArrayBuffer>[]> {
    if (frames.length > 2) throw new Error('Readback batches are limited to the two-slot ring capacity.');
    if (frames.some(({ frame }) => frame.width !== frames[0]?.frame.width || frame.height !== frames[0]?.frame.height)) throw new Error('Readback batches must use one output resolution.');
    const batchTextureCache = new Map<number, { signature: string; pixels: Uint8Array<ArrayBuffer> }>();
    const stableFrames = frames.map(({ frame, source }) => {
      const infoJson = source.texture_info_json();
      const infos = JSON.parse(infoJson) as TextureInfo[];
      const textureBytes = new Map<number, Uint8Array<ArrayBuffer>>();
      for (const info of infos) {
        const signature = info.revision === undefined ? undefined : `${info.width}x${info.height}@${info.revision}`;
        const cached = batchTextureCache.get(info.id);
        if (signature !== undefined && cached?.signature === signature) textureBytes.set(info.id, cached.pixels);
        else {
          const pixels = new Uint8Array(source.texture_bytes(info.id)).slice();
          textureBytes.set(info.id, pixels);
          if (signature !== undefined) batchTextureCache.set(info.id, { signature, pixels });
        }
      }
      return { frame: structuredClone(frame), source: { texture_info_json: () => infoJson, texture_bytes: (id: number) => { const pixels = textureBytes.get(id); if (!pixels) throw new Error(`Missing snapshotted texture ${id}.`); return pixels; } } };
    });
    const tickets: ReadbackTicket[] = [];
    try {
      for (const item of stableFrames) {
        const ticket = await this.render(item.frame, item.source, false, true);
        if (!ticket || !('slot' in ticket)) throw new Error('Unexpected non-readback result in batch.');
        tickets.push(ticket);
      }
      const result: Uint8Array<ArrayBuffer>[] = [];
      for (const ticket of tickets) result.push(await this.resolveReadback(ticket));
      return result;
    } catch (error) {
      await this.readbackRing.cancelAll();
      throw error;
    }
  }
}
