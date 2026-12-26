import assert from 'node:assert/strict';
import test from 'node:test';
import {
  BoundedReadbackRing,
  CanvasContextConfigTracker,
  MvUploadTracker,
  RecoverableGpuErrorBudget,
  emptyWebGpuStageTimings,
  isRecoverableCanvasConfigError
} from '../src/lib/renderer/webgpu-lifecycle.ts';

function makeMockCanvas(width: number, height: number) {
  return { width, height };
}

function makeMockContext<T>(getTexture: () => T) {
  const calls: Array<{ format: string; alphaMode: string }> = [];
  return {
    calls,
    configure(config: { device: unknown; format: GPUTextureFormat; alphaMode: GPUCanvasAlphaMode }) {
      calls.push({ format: config.format, alphaMode: config.alphaMode });
    },
    getCurrentTexture: getTexture
  };
}

function makeMockBuffer(size: number) {
  return {
    size,
    mapState: 'unmapped',
    destroyed: false,
    unmapCount: 0,
    unmap() {
      this.mapState = 'unmapped';
      this.unmapCount++;
    },
    destroy() {
      this.destroyed = true;
    }
  };
}

test('CanvasContextConfigTracker configures once per size/format/alphaMode and reconfigures on resize', () => {
  const tracker = new CanvasContextConfigTracker();
  const canvas = makeMockCanvas(1280, 720);
  const ctx = makeMockContext(() => ({ id: 'tex' }));

  const first = tracker.acquireCurrentTexture(ctx, canvas, {}, 1280, 720);
  assert.equal(first.reconfigured, true);
  assert.equal(first.retried, false);
  assert.equal(ctx.calls.length, 1);

  const second = tracker.acquireCurrentTexture(ctx, canvas, {}, 1280, 720);
  assert.equal(second.reconfigured, false);
  assert.equal(second.retried, false);
  assert.equal(ctx.calls.length, 1);

  const resized = tracker.acquireCurrentTexture(ctx, canvas, {}, 1920, 1080);
  assert.equal(canvas.width, 1920);
  assert.equal(canvas.height, 1080);
  assert.equal(resized.reconfigured, true);
  assert.equal(resized.retried, false);
  assert.equal(ctx.calls.length, 2);
});

test('CanvasContextConfigTracker recovers once from Firefox Canvas not configured error', () => {
  const tracker = new CanvasContextConfigTracker();
  const canvas = makeMockCanvas(640, 360);
  let attempts = 0;
  const ctx = makeMockContext(() => {
    attempts++;
    if (attempts === 1) {
      const err = new Error('GPUCanvasContext.getCurrentTexture: Canvas not configured.');
      err.name = 'InvalidStateError';
      throw err;
    }
    return { id: 'recovered' };
  });

  const result = tracker.acquireCurrentTexture(ctx, canvas, {}, 640, 360);
  assert.deepEqual(result.texture, { id: 'recovered' });
  assert.equal(result.reconfigured, true);
  assert.equal(result.retried, true);
  assert.equal(ctx.calls.length, 2);
  assert.equal(attempts, 2);
});

test('CanvasContextConfigTracker propagates persistent unconfigured or fatal errors without infinite retry', () => {
  const tracker = new CanvasContextConfigTracker();
  const canvas = makeMockCanvas(640, 360);
  const alwaysUnconfigured = makeMockContext(() => {
    throw new Error('GPUCanvasContext.getCurrentTexture: Canvas not configured.');
  });
  assert.throws(
    () => tracker.acquireCurrentTexture(alwaysUnconfigured, canvas, {}, 640, 360),
    /Canvas not configured/
  );
  assert.equal(alwaysUnconfigured.calls.length, 2);

  const freshTracker = new CanvasContextConfigTracker();
  const deviceLostCtx = makeMockContext(() => {
    throw new Error('WebGPU device lost');
  });
  assert.throws(
    () => freshTracker.acquireCurrentTexture(deviceLostCtx, canvas, {}, 640, 360),
    /device lost/
  );
  assert.equal(deviceLostCtx.calls.length, 1);
});

test('RecoverableGpuErrorBudget preserves WebGPU after transient canvas config race and latches fatal/repeated errors', () => {
  assert.equal(isRecoverableCanvasConfigError(new Error('GPUCanvasContext.getCurrentTexture: Canvas not configured.')), true);
  assert.equal(isRecoverableCanvasConfigError(new Error('WebGPU device lost: destroyed')), false);
  assert.equal(isRecoverableCanvasConfigError(new Error('Unsupported texture format')), false);

  const budget = new RecoverableGpuErrorBudget(3);
  const recoverable = new Error('Canvas not configured');
  assert.equal(budget.shouldFallbackOnly(recoverable, false), true);
  assert.equal(budget.shouldFallbackOnly(recoverable, false), true);
  budget.recordSuccess();
  assert.equal(budget.consecutiveErrors, 0);
  assert.equal(budget.shouldFallbackOnly(recoverable, false), true);
  assert.equal(budget.shouldFallbackOnly(recoverable, false), true);
  assert.equal(budget.shouldFallbackOnly(recoverable, false), false);
  assert.equal(budget.shouldFallbackOnly(recoverable, true), false);
  assert.equal(budget.shouldFallbackOnly(new Error('Unsupported configuration'), false), false);
});

test('MvUploadTracker skips redundant uploads for repeated slow-motion frames and uploads on change', () => {
  const tracker = new MvUploadTracker();
  assert.equal(tracker.shouldUpload(1, true, 1280, 720, 100, false), true);
  tracker.recordUpload(1, 1280, 720, 100);

  // Repeated timestamp (slow motion) with reusable texture skips copyExternalImageToTexture.
  assert.equal(tracker.shouldUpload(1, false, 1280, 720, 100, true), false);
  // New token / changed frame uploads.
  assert.equal(tracker.shouldUpload(2, true, 1280, 720, 100, true), true);
  // Brightness change uploads even with same token.
  assert.equal(tracker.shouldUpload(1, false, 1280, 720, 50, true), true);
  // Dimension change uploads even with same token.
  assert.equal(tracker.shouldUpload(1, false, 640, 360, 100, true), true);
  // Non-reusable texture always uploads.
  assert.equal(tracker.shouldUpload(1, false, 1280, 720, 100, false), true);

  tracker.reset();
  assert.equal(tracker.shouldUpload(1, false, 1280, 720, 100, true), true);
});

test('emptyWebGpuStageTimings records renderPath and zeroed stage metrics', () => {
  const timings = emptyWebGpuStageTimings('cpu-fallback');
  assert.equal(timings.renderPath, 'cpu-fallback');
  assert.equal(timings.textureUploadMs, 0);
  assert.equal(timings.encodeSubmitMs, 0);
  assert.equal(timings.mapAsyncWaitMs, 0);
  assert.equal(timings.rgbaToRgbCopyMs, 0);
  assert.equal(timings.transferToBitmapMs, 0);
});

test('BoundedReadbackRing enforces 2-slot cap, FIFO ordering, and clean cancellation/clear', async () => {
  const ring = new BoundedReadbackRing<ReturnType<typeof makeMockBuffer>>(2);
  const first = ring.acquire(1024, true, makeMockBuffer);
  const second = ring.acquire(1024, true, makeMockBuffer);
  assert.equal(ring.observedMaxConcurrentSlots, 2);
  assert.equal(ring.pendingCount, 2);
  assert.throws(() => ring.acquire(1024, true, makeMockBuffer), /Both WebGPU readback slots are busy/);

  const t1 = { slot: first.slotIndex, width: 16, height: 16, padded: 256, generation: first.generation };
  const t2 = { slot: second.slotIndex, width: 16, height: 16, padded: 256, generation: second.generation };

  // Out-of-order resolution is rejected.
  assert.throws(() => ring.validateForResolve(t2), /FIFO order/);

  // FIFO resolution succeeds and frees the slot.
  first.slot.buffer.mapState = 'mapped';
  assert.equal(ring.validateForResolve(t1), first.slot);
  ring.release(t1);
  assert.equal(first.slot.buffer.mapState, 'unmapped');
  assert.equal(first.slot.busy, false);

  // Stale generation is rejected.
  assert.throws(() => ring.validateForResolve(t1), /Invalid or stale/);

  // Second ticket is now head of FIFO.
  assert.equal(ring.validateForResolve(t2), second.slot);
  second.slot.mapped = Promise.resolve().then(() => {
    second.slot.buffer.mapState = 'mapped';
  });

  // Cancellation awaits mapped promise, unmaps, and frees slot.
  await ring.cancelAll();
  assert.equal(ring.pendingCount, 0);
  assert.equal(ring.hasBusySlots, false);
  assert.equal(second.slot.buffer.mapState, 'unmapped');

  // Clear destroys all allocated buffers and resets metrics.
  const buffers = ring.slots.map((slot) => slot.buffer);
  ring.clear();
  assert.equal(ring.slots.length, 0);
  assert.equal(ring.observedMaxConcurrentSlots, 0);
  assert.equal(buffers.every((buffer) => buffer.destroyed), true);
});
