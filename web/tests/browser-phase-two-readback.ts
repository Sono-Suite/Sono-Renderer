import { WebGpuRenderer, type GpuFrame } from '../src/lib/renderer/webgpu';

async function run() {
  const renderer = await WebGpuRenderer.create();
  const source = { texture_info_json: () => '[]', texture_bytes: () => new Uint8Array() };
  const colors: Array<[number, number, number]> = [[37, 89, 143], [203, 41, 97]];
  const frames: GpuFrame[] = colors.map((base) => ({ width: 64, height: 32, base: [...base], draws: [] }));
  try {
    const batch = await renderer.renderReadbackBatch(frames.map((frame) => ({ frame, source })));
    const readbackErrors = batch.map((pixels, frameIndex) => {
      let maxErr = 0, gt1 = 0;
      for (let i = 0; i < pixels.length; i += 3) for (let channel = 0; channel < 3; channel++) {
        const error = Math.abs(pixels[i + channel] - colors[frameIndex][channel]);
        maxErr = Math.max(maxErr, error); if (error > 1) gt1++;
      }
      return { maxErr, gt1 };
    });
    const observedMaxReadbackSlots = (renderer as unknown as { observedMaxReadbackSlots: number }).observedMaxReadbackSlots;
    const bitmap = await renderer.render(frames[0], source, true) as ImageBitmap;
    let directError = { maxErr: 0, gt1: 0 };
    try {
      const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
      const context = canvas.getContext('2d', { alpha: false });
      if (!context) throw new Error('Canvas2D is unavailable for direct output validation.');
      context.drawImage(bitmap, 0, 0);
      const pixels = context.getImageData(0, 0, bitmap.width, bitmap.height).data;
      for (let i = 0; i < pixels.length; i += 4) for (let channel = 0; channel < 3; channel++) {
        const error = Math.abs(pixels[i + channel] - colors[0][channel]);
        directError.maxErr = Math.max(directError.maxErr, error); if (error > 1) directError.gt1++;
      }
    } finally { bitmap.close(); }
    if (observedMaxReadbackSlots !== 2) throw new Error(`Readback ring did not use two slots concurrently: ${observedMaxReadbackSlots}.`);
    if (readbackErrors.some((metric) => metric.maxErr > 1 || metric.gt1 > 0)) throw new Error(`Readback color parity failed: ${JSON.stringify(readbackErrors)}.`);
    if (directError.maxErr > 1 || directError.gt1 > 0) throw new Error(`Direct canvas color parity failed: ${JSON.stringify(directError)}.`);
    return { observedMaxReadbackSlots, readbackErrors, directError, adapter: renderer.adapterInfo };
  } finally { renderer.destroy(); }
}

(globalThis as unknown as { phaseTwoReadback: Promise<unknown> }).phaseTwoReadback = run();
