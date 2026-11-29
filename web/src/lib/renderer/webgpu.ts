import shader from './sprites.wgsl?raw';

// WebGPU IDL bit flags, kept local because the installed TypeScript DOM
// declarations expose the GPU interfaces but omit these namespace globals.
const GPUShaderStage = { VERTEX: 1, FRAGMENT: 2 };
const GPUTextureUsage = { COPY_SRC: 1, COPY_DST: 2, TEXTURE_BINDING: 4, RENDER_ATTACHMENT: 16 };
const GPUBufferUsage = { MAP_READ: 1, COPY_DST: 8, UNIFORM: 64 };
const GPUMapMode = { READ: 1 };

export type GpuFrame = { width: number; height: number; base: number[]; draws: { texture: number; params: number[] }[] };
type TextureInfo = { id: number; width: number; height: number; revision?: number };
type TextureSource = { texture_info_json(): string; texture_bytes(id: number): Uint8Array };
type CachedTexture = { texture: GPUTexture; width: number; height: number; revision: number };

/** Rasterizes real prepared Watch sprite/particle draws. No CPU frame upload. */
export class WebGpuRenderer {
  private textures = new Map<number, CachedTexture>();
  private target?: GPUTexture;
  private readback?: GPUBuffer;
  private size = '';
  private lost?: string;
  readonly adapterInfo: string;
  private constructor(private device: GPUDevice, private pipeline: GPURenderPipeline, private layout: GPUBindGroupLayout, adapter: GPUAdapter) {
    this.adapterInfo = [adapter.info.vendor, adapter.info.architecture, adapter.info.device, adapter.info.description].filter(Boolean).join(' / ');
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
        { binding: 0, visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT, buffer: { type: 'uniform', hasDynamicOffset: true, minBindingSize: 144 } },
        { binding: 1, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float', viewDimension: '2d' } }
      ] });
      const pipeline = await device.createRenderPipelineAsync({ layout: device.createPipelineLayout({ bindGroupLayouts: [layout] }), vertex: { module, entryPoint: 'vs' }, fragment: { module, entryPoint: 'fs', targets: [{ format: 'rgba8unorm', blend: { color: { srcFactor: 'src-alpha', dstFactor: 'one-minus-src-alpha', operation: 'add' }, alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' } } }] }, primitive: { topology: 'triangle-list' } });
      const error = await device.popErrorScope();
      if (error) throw new Error(error.message);
      return new WebGpuRenderer(device, pipeline, layout, adapter);
    } catch (error) { device.destroy(); throw error; }
  }

  clearTextures(): void {
    for (const entry of this.textures.values()) entry.texture.destroy();
    this.textures.clear();
    this.target?.destroy(); this.target = undefined;
    this.readback?.destroy(); this.readback = undefined;
    this.size = '';
  }

  destroy(): void { this.lost = 'WebGPU device was explicitly destroyed.'; this.clearTextures(); this.device.destroy(); }

  async render(frame: GpuFrame, source: TextureSource): Promise<Uint8Array<ArrayBuffer>> {
    if (this.lost) throw new Error(`WebGPU device lost: ${this.lost}`);
    const { width, height } = frame;
    const max = this.device.limits.maxTextureDimension2D;
    if (width > max || height > max) throw new Error(`Resolution exceeds GPU texture limit ${max}.`);
    const textureInfo = JSON.parse(source.texture_info_json()) as TextureInfo[];
    const activeTextures = new Set(textureInfo.map((info) => info.id));
    for (const [id, entry] of this.textures) if (!activeTextures.has(id)) {
      entry.texture.destroy(); this.textures.delete(id);
    }
    let bytes = 0;
    for (const info of textureInfo) {
      if (info.width > max || info.height > max) throw new Error('An atlas exceeds the GPU texture size limit.');
      bytes += info.width * info.height * 4;
      if (bytes > 256 * 1024 * 1024) throw new Error('GPU texture cache exceeds 256 MiB.');
      const revision = info.revision ?? 0;
      const cached = this.textures.get(info.id);
      if (cached && cached.width === info.width && cached.height === info.height && cached.revision === revision) continue;
      const pixels = source.texture_bytes(info.id);
      if (pixels.byteLength !== info.width * info.height * 4) throw new Error('GPU texture length does not match its dimensions.');
      const texture = cached && cached.width === info.width && cached.height === info.height
        ? cached.texture
        : this.device.createTexture({ size: [info.width, info.height], format: 'rgba8unorm', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
      if (cached && cached.texture !== texture) cached.texture.destroy();
      this.device.queue.writeTexture({ texture }, pixels as Uint8Array<ArrayBuffer>, { bytesPerRow: info.width * 4 }, [info.width, info.height]);
      this.textures.set(info.id, { texture, width: info.width, height: info.height, revision });
    }
    const padded = Math.ceil(width * 4 / 256) * 256;
    if (this.size !== `${width}x${height}`) {
      this.target?.destroy(); this.readback?.destroy();
      this.target = this.device.createTexture({ size: [width, height], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC });
      this.readback = this.device.createBuffer({ size: padded * height, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ });
      this.size = `${width}x${height}`;
    }
    const stride = Math.ceil(144 / this.device.limits.minUniformBufferOffsetAlignment) * this.device.limits.minUniformBufferOffsetAlignment;
    const byteLength = Math.max(144, stride * frame.draws.length);
    if (byteLength > this.device.limits.maxBufferSize) throw new Error('Draw parameters exceed GPU buffer limits.');
    const parameters = new Float32Array(new ArrayBuffer(byteLength));
    frame.draws.forEach((draw, index) => { if (draw.params.length !== 36) throw new Error('Invalid prepared GPU draw.'); parameters.set(draw.params, index * stride / 4); });
    const uniforms = this.device.createBuffer({ size: byteLength, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    try {
      this.device.pushErrorScope('validation');
      this.device.queue.writeBuffer(uniforms, 0, parameters);
      const bindings = new Map<number, GPUBindGroup>();
      for (const [id, entry] of this.textures) bindings.set(id, this.device.createBindGroup({ layout: this.layout, entries: [{ binding: 0, resource: { buffer: uniforms, size: 144 } }, { binding: 1, resource: entry.texture.createView() }] }));
      const encoder = this.device.createCommandEncoder();
      const pass = encoder.beginRenderPass({ colorAttachments: [{ view: this.target!.createView(), clearValue: { r: frame.base[0] / 255, g: frame.base[1] / 255, b: frame.base[2] / 255, a: 1 }, loadOp: 'clear', storeOp: 'store' }] });
      pass.setPipeline(this.pipeline);
      frame.draws.forEach((draw, index) => { const binding = bindings.get(draw.texture); if (!binding) throw new Error('GPU draw references a missing texture.'); pass.setBindGroup(0, binding, [index * stride]); pass.draw(6); });
      pass.end();
      encoder.copyTextureToBuffer({ texture: this.target! }, { buffer: this.readback!, bytesPerRow: padded }, [width, height]);
      this.device.queue.submit([encoder.finish()]);
      const validation = await this.device.popErrorScope();
      if (validation) throw new Error(validation.message);
      await this.readback!.mapAsync(GPUMapMode.READ);
      try {
        const mapped = new Uint8Array(this.readback!.getMappedRange());
        const rgb = new Uint8Array(width * height * 3);
        for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
          const offset = y * padded + x * 4;
          const target = (y * width + x) * 3;
          rgb[target] = mapped[offset]; rgb[target + 1] = mapped[offset + 1]; rgb[target + 2] = mapped[offset + 2];
        }
        return rgb;
      } finally { this.readback!.unmap(); }
    } finally { uniforms.destroy(); }
  }
}
