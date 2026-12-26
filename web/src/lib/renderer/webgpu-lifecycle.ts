export type RenderPath = 'direct-bitmap' | 'readback-composite' | 'cpu-fallback';

export type WebGpuStageTimings = {
  renderPath: RenderPath;
  textureUploadMs: number;
  encodeSubmitMs: number;
  mapAsyncWaitMs: number;
  rgbaToRgbCopyMs: number;
  transferToBitmapMs: number;
};

export function emptyWebGpuStageTimings(renderPath: RenderPath = 'cpu-fallback'): WebGpuStageTimings {
  return {
    renderPath,
    textureUploadMs: 0,
    encodeSubmitMs: 0,
    mapAsyncWaitMs: 0,
    rgbaToRgbCopyMs: 0,
    transferToBitmapMs: 0
  };
}

export type CanvasContextLike<TTexture = unknown, TDevice = GPUDevice> = {
  configure(configuration: { device: TDevice; format: GPUTextureFormat; alphaMode: GPUCanvasAlphaMode }): void;
  getCurrentTexture(): TTexture;
};

export type CanvasLike = {
  width: number;
  height: number;
};

const RECOVERABLE_CANVAS_CONFIG_PATTERN =
  /canvas\s+not\s+configured|context\s+(?:is\s+)?not\s+configured|no\s+current\s+texture|invalidstateerror/i;
const FATAL_GPU_PATTERN = /device\s+(?:is\s+|was\s+)?lost|device\s+(?:was\s+)?destroyed|out\s+of\s+memory/i;

export function isRecoverableCanvasConfigError(error: unknown): boolean {
  if (!error) return false;
  const message = error instanceof Error ? error.message : String(error);
  if (FATAL_GPU_PATTERN.test(message)) return false;
  const name = (error as { name?: unknown }).name;
  if (name === 'InvalidStateError') return true;
  return RECOVERABLE_CANVAS_CONFIG_PATTERN.test(message);
}

/**
 * Tracks whether a GPUCanvasContext is currently configured for a specific
 * `(width, height, format, alphaMode)` tuple and performs one recoverable
 * reconfigure + retry if `getCurrentTexture()` throws `Canvas not configured`
 * or `InvalidStateError`.
 */
export class CanvasContextConfigTracker {
  private configuredKey?: string;
  private reconfigurations = 0;

  private static makeKey(width: number, height: number, format: GPUTextureFormat, alphaMode: GPUCanvasAlphaMode): string {
    return `${width}x${height}:${format}:${alphaMode}`;
  }

  get configurationCount(): number {
    return this.reconfigurations;
  }

  get isConfigured(): boolean {
    return this.configuredKey !== undefined;
  }

  isConfiguredFor(
    width: number,
    height: number,
    format: GPUTextureFormat = 'rgba8unorm',
    alphaMode: GPUCanvasAlphaMode = 'opaque'
  ): boolean {
    return this.configuredKey === CanvasContextConfigTracker.makeKey(width, height, format, alphaMode);
  }

  invalidate(): void {
    this.configuredKey = undefined;
  }

  ensureConfigured<TTexture, TDevice>(
    context: CanvasContextLike<TTexture, TDevice>,
    canvas: CanvasLike,
    device: TDevice,
    width: number,
    height: number,
    format: GPUTextureFormat = 'rgba8unorm',
    alphaMode: GPUCanvasAlphaMode = 'opaque',
    resizeCanvas = true
  ): boolean {
    if (resizeCanvas && (canvas.width !== width || canvas.height !== height)) {
      canvas.width = width;
      canvas.height = height;
      // Setting width/height unconfigures the WebGPU context in Firefox.
      this.configuredKey = undefined;
    }
    const key = CanvasContextConfigTracker.makeKey(width, height, format, alphaMode);
    if (this.configuredKey === key) return false;
    context.configure({ device, format, alphaMode });
    this.configuredKey = key;
    this.reconfigurations++;
    return true;
  }

  acquireCurrentTexture<TTexture, TDevice>(
    context: CanvasContextLike<TTexture, TDevice>,
    canvas: CanvasLike,
    device: TDevice,
    width: number,
    height: number,
    format: GPUTextureFormat = 'rgba8unorm',
    alphaMode: GPUCanvasAlphaMode = 'opaque',
    resizeCanvas = true
  ): { texture: TTexture; reconfigured: boolean; retried: boolean } {
    const reconfigured = this.ensureConfigured(context, canvas, device, width, height, format, alphaMode, resizeCanvas);
    try {
      return { texture: context.getCurrentTexture(), reconfigured, retried: false };
    } catch (error) {
      if (!isRecoverableCanvasConfigError(error)) throw error;
      this.invalidate();
      this.ensureConfigured(context, canvas, device, width, height, format, alphaMode, resizeCanvas);
      return { texture: context.getCurrentTexture(), reconfigured: true, retried: true };
    }
  }
}

/**
 * Prevents a single recoverable canvas-configuration race from permanently
 * latching `gpuFailure`, while still latching on device loss, unsupported
 * errors, or repeated consecutive recoverable failures.
 */
export class RecoverableGpuErrorBudget {
  private consecutiveRecoverable = 0;
  private readonly maxConsecutive: number;

  constructor(maxConsecutive = 3) {
    this.maxConsecutive = maxConsecutive;
  }

  get consecutiveErrors(): number {
    return this.consecutiveRecoverable;
  }

  recordSuccess(): void {
    this.consecutiveRecoverable = 0;
  }

  /**
   * Returns `true` if the error should trigger a single-frame CPU fallback
   * without permanently latching `gpuFailure`. Returns `false` if the caller
   * should permanently latch `gpuFailure`.
   */
  shouldFallbackOnly(error: unknown, isDeviceLost = false): boolean {
    if (isDeviceLost || !isRecoverableCanvasConfigError(error)) {
      return false;
    }
    this.consecutiveRecoverable++;
    return this.consecutiveRecoverable < this.maxConsecutive;
  }
}

/**
 * Tracks the last MV frame uploaded to the GPU texture so repeated slow-motion
 * timestamps can skip redundant `copyExternalImageToTexture` uploads.
 */
export class MvUploadTracker {
  private lastToken?: number;
  private lastKey = '';

  private static makeKey(width: number, height: number, brightnessPercent: number): string {
    return `${width}x${height}:${brightnessPercent}`;
  }

  shouldUpload(
    token: number | undefined,
    changed: boolean | undefined,
    width: number,
    height: number,
    brightnessPercent: number,
    reusableTexture: boolean
  ): boolean {
    if (!reusableTexture) return true;
    if (changed === false && token !== undefined && token === this.lastToken && this.lastKey === MvUploadTracker.makeKey(width, height, brightnessPercent)) {
      return false;
    }
    return true;
  }

  recordUpload(token: number | undefined, width: number, height: number, brightnessPercent: number): void {
    this.lastToken = token;
    this.lastKey = MvUploadTracker.makeKey(width, height, brightnessPercent);
  }

  reset(): void {
    this.lastToken = undefined;
    this.lastKey = '';
  }
}

export type RingTicket = {
  slot: number;
  width: number;
  height: number;
  padded: number;
  generation: number;
};

export type RingSlot<TBuffer> = {
  buffer: TBuffer;
  busy: boolean;
  generation: number;
  mapped?: Promise<void>;
};

export type ManagedBufferLike = {
  size: number;
  mapState?: string;
  unmap?: () => void;
  destroy(): void;
};

/**
 * Bounded 2-slot async readback ring enforcing FIFO resolution ordering and
 * clean cancellation/resize teardown.
 */
export class BoundedReadbackRing<TBuffer extends ManagedBufferLike> {
  readonly slots: RingSlot<TBuffer>[] = [];
  private fifo: Array<{ slot: number; generation: number }> = [];
  private maxConcurrent = 0;
  private readonly maxCapacity: number;

  constructor(maxCapacity = 2) {
    this.maxCapacity = maxCapacity;
  }

  get observedMaxConcurrentSlots(): number {
    return this.maxConcurrent;
  }

  get hasBusySlots(): boolean {
    return this.slots.some((slot) => slot.busy);
  }

  get pendingCount(): number {
    return this.fifo.length;
  }

  acquire(
    requiredBytes: number,
    deferReadback: boolean,
    createBuffer: (byteLength: number) => TBuffer
  ): { slotIndex: number; slot: RingSlot<TBuffer>; generation: number } {
    const allowedSlots = deferReadback ? this.maxCapacity : 1;
    let slotIndex = this.slots.findIndex((slot) => !slot.busy);
    if (slotIndex < 0 && this.slots.length < allowedSlots) {
      slotIndex = this.slots.length;
      this.slots.push({ buffer: createBuffer(requiredBytes), busy: false, generation: 0 });
    }
    if (slotIndex < 0) {
      throw new Error('Both WebGPU readback slots are busy; resolve one before submitting another.');
    }
    const slot = this.slots[slotIndex];
    if (slot.buffer.size < requiredBytes) {
      slot.buffer.destroy();
      slot.buffer = createBuffer(requiredBytes);
    }
    slot.busy = true;
    slot.generation++;
    this.fifo.push({ slot: slotIndex, generation: slot.generation });
    this.maxConcurrent = Math.max(this.maxConcurrent, this.slots.filter((candidate) => candidate.busy).length);
    return { slotIndex, slot, generation: slot.generation };
  }

  validateForResolve(ticket: RingTicket): RingSlot<TBuffer> {
    const slot = this.slots[ticket.slot];
    if (!slot || !slot.busy || slot.generation !== ticket.generation) {
      throw new Error('Invalid or stale WebGPU readback ticket.');
    }
    const head = this.fifo[0];
    if (!head || head.slot !== ticket.slot || head.generation !== ticket.generation) {
      throw new Error('WebGPU readback tickets must be resolved in FIFO order.');
    }
    return slot;
  }

  release(ticket: { slot: number; generation: number }): void {
    const slot = this.slots[ticket.slot];
    if (slot && slot.generation === ticket.generation) {
      if (slot.buffer.mapState === 'mapped' && slot.buffer.unmap) {
        slot.buffer.unmap();
      }
      slot.busy = false;
      slot.mapped = undefined;
    }
    const fifoIndex = this.fifo.findIndex((item) => item.slot === ticket.slot && item.generation === ticket.generation);
    if (fifoIndex >= 0) this.fifo.splice(fifoIndex, 1);
  }

  async cancelAll(): Promise<void> {
    const active = this.fifo.slice();
    this.fifo = [];
    for (const item of active) {
      const slot = this.slots[item.slot];
      if (!slot || slot.generation !== item.generation) continue;
      try {
        await slot.mapped;
      } catch {
        // Canceled or device lost.
      }
      if (slot.generation === item.generation) {
        if (slot.buffer.mapState === 'mapped' && slot.buffer.unmap) {
          slot.buffer.unmap();
        }
        slot.busy = false;
        slot.mapped = undefined;
      }
    }
  }

  clear(): void {
    for (const slot of this.slots) {
      if (slot.buffer.mapState === 'mapped' && slot.buffer.unmap) {
        try {
          slot.buffer.unmap();
        } catch {
          // Ignore unmap errors during teardown.
        }
      }
      slot.buffer.destroy();
    }
    this.slots.length = 0;
    this.fifo = [];
    this.maxConcurrent = 0;
  }
}
