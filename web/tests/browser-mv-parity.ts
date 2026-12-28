type RpcReply = { id: number; ok: boolean; result?: any; error?: string; progress?: unknown };

async function run() {
  const config = await fetch('/__test__/config').then((response) => response.json());
  const width = config.width ?? 320, height = config.height ?? 180, fps = config.fps ?? 60;
  const worker = new Worker(config.worker, { type: 'module' });
  let nextId = 1;
  const pending = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();
  worker.onmessage = ({ data }: MessageEvent<RpcReply>) => {
    if (data.progress) return;
    const request = pending.get(data.id);
    if (!request) return;
    pending.delete(data.id);
    if (data.ok) request.resolve(data.result); else request.reject(new Error(data.error ?? 'Renderer worker failed.'));
  };
  const rpc = (type: string, payload: object = {}, transfer: Transferable[] = []) => new Promise<any>((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, type, ...payload }, transfer);
  });
  const canvas = new OffscreenCanvas(width, height), context = canvas.getContext('2d')!;
  const render = async (frameIndex: number, backend: 'cpu' | 'webgpu' = 'cpu', expected: number, diagnostics = false, inspectPixels = true) => {
    const result = await rpc('render_frame', { frameIndex, fps, width, height, backend, debugValidation: diagnostics });
    const bitmapSize = result.bitmap ? { width: result.bitmap.width, height: result.bitmap.height } : undefined;
    if (result.bitmap) {
      if (inspectPixels) context.drawImage(result.bitmap, 0, 0);
      result.bitmap.close();
    } else if (inspectPixels) {
      const rgb = new Uint8Array(result.rgb), rgba = new Uint8ClampedArray(width * height * 4);
      for (let index = 0; index < width * height; index++) { rgba[index * 4] = rgb[index * 3]; rgba[index * 4 + 1] = rgb[index * 3 + 1]; rgba[index * 4 + 2] = rgb[index * 3 + 2]; rgba[index * 4 + 3] = 255; }
      context.putImageData(new ImageData(rgba, width, height), 0, 0);
    }
    if (result.summary.frame_index !== expected) throw new Error(`Renderer returned frame ${result.summary.frame_index}, expected ${expected}.`);
    if (result.width !== width || result.height !== height || (bitmapSize && (bitmapSize.width !== width || bitmapSize.height !== height))) throw new Error(`Renderer output was ${result.width}x${result.height} with bitmap ${bitmapSize?.width}x${bitmapSize?.height}, expected ${width}x${height}.`);
    return { ...result, measuredOutput: result.bitmap ? 'transferred-imagebitmap' : 'transferred-rgb-buffer', pixels: inspectPixels ? context.getImageData(0, 0, width, height).data.slice() as Uint8ClampedArray : undefined };
  };
  const signature = (pixels: Uint8ClampedArray) => {
    let blue = 0, red = 0, total = 0;
    for (let index = 0; index < pixels.length; index += 4) {
      const r = pixels[index], g = pixels[index + 1], b = pixels[index + 2];
      if (b > 70 && b > g * 1.4 && b > r * 1.4) blue++;
      if (r > 70 && r > g * 1.6 && r > b * 1.6) red++;
      total += r + g + b;
    }
    return { blueRatio: blue / (pixels.length / 4), redRatio: red / (pixels.length / 4), meanBrightness: total / (pixels.length / 4) };
  };
  const parity = (a: Uint8ClampedArray, b: Uint8ClampedArray) => {
    let pixelMismatchCount = 0, maximumChannelError = 0, pixelsOverTwo = 0, absoluteError = 0, channelsOver48 = 0;
    for (let pixel = 0; pixel < a.length / 4; pixel++) {
      let errorForPixel = 0;
      for (let channel = 0; channel < 3; channel++) {
        const error = Math.abs(a[pixel * 4 + channel] - b[pixel * 4 + channel]);
        maximumChannelError = Math.max(maximumChannelError, error);
        absoluteError += error;
        if (error > 48) channelsOver48++;
        errorForPixel = Math.max(errorForPixel, error);
      }
      if (errorForPixel > 0) pixelMismatchCount++;
      if (errorForPixel > 2) pixelsOverTwo++;
    }
    const channelCount = a.length / 4 * 3;
    const meanAbsoluteError = absoluteError / channelCount;
    // Catastrophic-fault policy: GPU output need not match CPU exactly. Mean <= 6 and <1% of channel values over 48.
    return { pixelMismatchCount, maximumChannelError, pixelsOverTwo, channelsOver48, meanAbsoluteError, faultFree: meanAbsoluteError <= 6 && channelsOver48 / channelCount < 0.01 };
  };

  try {
    const coldStarted = performance.now();
    await rpc('initialize');
    for (const [type, name] of [['load_engine', 'Horizon.zip'], ['load_level', 'dreamer.json.gz'], ['load_resources', 'project(1).scp']]) {
      const bytes = await fetch(`/__test__/fixture/${encodeURIComponent(name)}`).then((response) => response.arrayBuffer());
      await rpc(type, { bytes }, [bytes]);
    }
    const mvBytes = await fetch(config.mvVideo).then((response) => {
      if (!response.ok) throw new Error(`MV fixture returned HTTP ${response.status}.`);
      return response.arrayBuffer();
    });
    const mvFile = new File([mvBytes], config.mvName ?? 'mv-color-clock.mp4', { type: 'video/mp4' });
    await rpc('load_mv', { source: mvFile });
    const bgmOffsetSeconds = await rpc('bgm_offset') as number;
    const setBrightness = (brightnessPercent: number) => rpc('set_mv_options', { enabled: true, brightnessPercent, followRuntimeBackground: false, mediaOffsetSeconds: bgmOffsetSeconds });
    await setBrightness(100);
    const cpu = await render(255, 'cpu', 255, true);
    const coldStartMs = performance.now() - coldStarted;
    const cpuColor = signature(cpu.pixels);
    if (config.expectBlue && (cpuColor.blueRatio < 0.65 || cpuColor.redRatio > 0.2)) throw new Error(`CPU renderer did not show the blue MV frame at chart time 4.25s: ${JSON.stringify(cpuColor)}`);
    await setBrightness(0);
    const dark = await render(255, 'cpu', 255);
    const darkColor = signature(dark.pixels);
    if (config.expectBlue && darkColor.blueRatio > 0.05) throw new Error(`0% MV brightness still contains a bright blue background: ${JSON.stringify(darkColor)}`);
    const gpuDark = await render(255, 'webgpu', 255);
    const gpuDarkParity = gpuDark.backend === 'webgpu' ? parity(dark.pixels, gpuDark.pixels) : undefined;
    if (gpuDarkParity && !gpuDarkParity.faultFree) throw new Error(`CPU/WebGPU catastrophic-fault check failed at 0% MV brightness: ${JSON.stringify(gpuDarkParity)}`);
    await setBrightness(200);
    const bright = await render(255, 'cpu', 255);
    const brightColor = signature(bright.pixels);
    let brightnessChangedPixels = 0, darkenedPixels = 0;
    for (let pixel = 0; pixel < width * height; pixel++) {
      const offset = pixel * 4;
      if (cpu.pixels[offset] !== bright.pixels[offset] || cpu.pixels[offset + 1] !== bright.pixels[offset + 1] || cpu.pixels[offset + 2] !== bright.pixels[offset + 2]) brightnessChangedPixels++;
      if (cpu.pixels[offset] !== dark.pixels[offset] || cpu.pixels[offset + 1] !== dark.pixels[offset + 1] || cpu.pixels[offset + 2] !== dark.pixels[offset + 2]) darkenedPixels++;
    }
    if (brightnessChangedPixels === 0 || darkenedPixels === 0) throw new Error(`Changing MV brightness did not change rendered output: ${JSON.stringify({ brightnessChangedPixels, darkenedPixels })}`);
    if (config.expectBlue) {
      if (brightColor.meanBrightness < cpuColor.meanBrightness + 100) throw new Error(`200% MV brightness did not increase brightness: ${JSON.stringify({ cpuColor, brightColor })}`);
    }
    const gpuBright = await render(255, 'webgpu', 255);
    const gpuBrightParity = gpuBright.backend === 'webgpu' ? parity(bright.pixels, gpuBright.pixels) : undefined;
    if (gpuBrightParity && !gpuBrightParity.faultFree) throw new Error(`CPU/WebGPU catastrophic-fault check failed at 200% MV brightness: ${JSON.stringify(gpuBrightParity)}`);
    await setBrightness(100);
    const gpu = await render(255, 'webgpu', 255, true);
    const gpuParity = gpu.backend === 'webgpu' ? parity(cpu.pixels, gpu.pixels) : undefined;
    if (gpuParity && !gpuParity.faultFree) throw new Error(`CPU/WebGPU MV catastrophic-fault check failed: ${JSON.stringify(gpuParity)}`);
    const sustainedStarted = performance.now();
    const sustainedTimings: number[] = [];
    let sustainedAdapter: string | undefined;
    let bitmapFrames = 0;
    let mvUpdatedFrames = 0, mvUpdatedBytes = 0;
    const mvFrameHashes = new Set<number>();
    for (let index = 0; index < 600; index++) {
      const frame = await render(index, 'webgpu', index);
      if (frame.backend !== 'webgpu') throw new Error(`Timed preview frame ${index} fell back to ${frame.backend}: ${frame.backendReason ?? 'no reason supplied'}`);
      if (frame.timings) sustainedTimings.push(frame.timings.evaluationMs + frame.timings.rasterMs);
      if ((frame.timings?.mvFrameBytes ?? 0) > 0) { mvUpdatedFrames++; mvUpdatedBytes += frame.timings.mvFrameBytes; }
      sustainedAdapter ??= frame.adapterInfo;
      if (frame.measuredOutput === 'transferred-imagebitmap') bitmapFrames++;
      let hash = 2166136261;
      const pixels = frame.pixels as Uint8ClampedArray;
      for (let y = 0; y < height; y += Math.max(1, Math.floor(height / 24))) for (let x = 0; x < width; x += Math.max(1, Math.floor(width / 32))) {
        const offset = (y * width + x) * 4;
        hash = Math.imul(hash ^ pixels[offset], 16777619); hash = Math.imul(hash ^ pixels[offset + 1], 16777619); hash = Math.imul(hash ^ pixels[offset + 2], 16777619);
      }
      mvFrameHashes.add(hash >>> 0);
    }
    const sustainedElapsedMs = performance.now() - sustainedStarted;
    if (mvUpdatedFrames === 0 || mvFrameHashes.size < 2) throw new Error(`600-frame run did not show changing MV-backed output: ${JSON.stringify({ mvUpdatedFrames, uniqueRenderedFrameHashes: mvFrameHashes.size })}`);
    sustainedTimings.sort((a, b) => a - b);
    const percentile = (p: number) => sustainedTimings[Math.min(sustainedTimings.length - 1, Math.ceil(sustainedTimings.length * p) - 1)];
    const sustainedPreview = { frames: 600, completedTransferredBitmapFrames: bitmapFrames, mvUpdatedFrames, mvUpdatedBytes, uniqueRenderedFrameHashes: mvFrameHashes.size, measurement: 'End-to-end RPC completion plus bitmap draw/readback for CPU parity comparison.', elapsedMs: sustainedElapsedMs, fps: 600000 / sustainedElapsedMs, evaluationRasterP50Ms: percentile(0.5), evaluationRasterP95Ms: percentile(0.95), adapter: sustainedAdapter };
    await rpc('load_mv', { source: mvFile });
    await setBrightness(100);
    const productionStarted = performance.now();
    const productionTimings: number[] = [];
    let productionBitmapFrames = 0, productionMvUpdatedFrames = 0, productionMvUpdatedBytes = 0;
    for (let index = 0; index < 600; index++) {
      const frame = await render(index, 'webgpu', index, false, false);
      if (frame.backend !== 'webgpu') throw new Error(`Production-like preview frame ${index} fell back to ${frame.backend}: ${frame.backendReason ?? 'no reason supplied'}`);
      if (frame.timings) productionTimings.push(frame.timings.evaluationMs + frame.timings.rasterMs);
      if (frame.measuredOutput === 'transferred-imagebitmap') productionBitmapFrames++;
      if ((frame.timings?.mvFrameBytes ?? 0) > 0) { productionMvUpdatedFrames++; productionMvUpdatedBytes += frame.timings.mvFrameBytes; }
    }
    const productionElapsedMs = performance.now() - productionStarted;
    productionTimings.sort((a, b) => a - b);
    const productionPercentile = (p: number) => productionTimings[Math.min(productionTimings.length - 1, Math.ceil(productionTimings.length * p) - 1)];
    const productionLikePreview = { frames: 600, completedTransferredBitmapFrames: productionBitmapFrames, mvUpdatedFrames: productionMvUpdatedFrames, mvUpdatedBytes: productionMvUpdatedBytes, measurement: 'End-to-end RPC completion and ImageBitmap transfer/close; no canvas draw, pixel readback, hash, or debug validation.', elapsedMs: productionElapsedMs, fps: 600000 / productionElapsedMs, evaluationRasterP50Ms: productionPercentile(0.5), evaluationRasterP95Ms: productionPercentile(0.95), adapter: sustainedAdapter };
    await rpc('load_mv', { source: mvFile });
    await setBrightness(100);
    const exportWarmup = await render(255, 'cpu', 255);
    if ((exportWarmup.timings?.mvFrameBytes ?? 0) === 0) throw new Error(`Default fixture has no MV frame at the export chart time after reloading its decoder: ${JSON.stringify({ frame: 255, mediaOffsetSeconds: bgmOffsetSeconds, timing: exportWarmup.timings })}`);
    const client = {
      reset: async () => undefined,
      effectClipBindings: () => rpc('effect_clip_bindings'),
      effectClipBytes: (name: string) => rpc('effect_clip', { name }),
      evaluateFrame: (frameIndex: number, fps: number, width: number, height: number) => rpc('evaluate_frame', { frameIndex, fps, width, height })
    };
    const exportStarted = performance.now();
    let exportMvUpdatedFrames = 0, exportMvUpdatedBytes = 0;
    const exportMvProbe: Array<{ frame: number; bytes: number; decodeMs: number; compositeMs: number }> = [];
    const exported = await exportOffline({ client: client as any, canvas: canvas as any, width, height, fps, start: 4.25, end: 4.75, bitrate: Math.max(2000000, width * height * fps / 60), bgmOffset: 0, bgmVolume: 0, sfxVolume: 0, signal: new AbortController().signal, render: async (index) => { const frame = await render(index, 'webgpu', index); if (frame.backend !== 'webgpu') throw new Error(`WebCodecs export frame ${index} fell back to ${frame.backend}: ${frame.backendReason ?? 'no reason supplied'}`); const bytes = frame.timings?.mvFrameBytes ?? 0; if (bytes > 0) { exportMvUpdatedFrames++; exportMvUpdatedBytes += bytes; } if (exportMvProbe.length < 5) exportMvProbe.push({ frame: index, bytes, decodeMs: frame.timings?.mvDecodeMs ?? 0, compositeMs: frame.timings?.mvCompositeMs ?? 0 }); return frame as any; }, progress: () => undefined });
    if (exportMvUpdatedFrames === 0) throw new Error(`WebCodecs export did not decode or update any MV frames: ${JSON.stringify({ start: 4.25, end: 4.75, mediaOffsetSeconds: bgmOffsetSeconds, exportMvProbe })}`);
    const webCodecsExport = { frames: exported.frames, bytes: exported.blob.size, elapsedMs: performance.now() - exportStarted, fps: exported.frames * 1000 / (performance.now() - exportStarted), codec: exported.codec, mvUpdatedFrames: exportMvUpdatedFrames, mvUpdatedBytes: exportMvUpdatedBytes };
    const seeks = [] as number[];
    for (const index of [510, 120, 480, 240, 540, 60, 420, 180, 300, 0]) {
      const seekStarted = performance.now();
      await render(index, 'cpu', index);
      seeks.push(performance.now() - seekStarted);
    }
    seeks.sort((a, b) => a - b);
    const seekLatency = { samples: seeks.length, p50Ms: seeks[4], p95Ms: seeks[9] };
    const heap = await rpc('memory_info');
    return {
      sustainedPreview,
      productionLikePreview,
      seekLatency,
      coldStartMs,
      webCodecsExport,
      ffmpegExport: { available: false, reason: 'This focused worker parity harness exercises WebCodecs only; FFmpeg export requires the production export worker.' },
      heap,
      userAgent: navigator.userAgent,
      watchFrame: 255,
      fps,
      width,
      height,
      chartTimeSeconds: 255 / fps,
      mediaOffsetSeconds: bgmOffsetSeconds,
      expectedVideoSample: config.expectBlue ? 'blue' : 'not specified',
      cpuColor,
      brightness0: darkColor,
      brightness200: brightColor,
      brightnessChangedPixels,
      darkenedPixels,
      gpuBrightness200Backend: gpuBright.backend,
      gpuBrightness0Backend: gpuDark.backend,
      gpuBrightness0Parity: gpuDarkParity,
      gpuBrightness200Parity: gpuBrightParity,
      webgpuRequestedBackend: gpu.backend,
      webgpuFallback: gpu.backendReason,
      webgpuAdapter: gpu.adapterInfo,
      webgpuParity: gpuParity
      ,diagnosticHashes: { draw: cpu.summary.draw_sha1, skin: cpu.summary.skin_rgba_sha1, background: cpu.summary.background_rgba_sha1, particle: cpu.summary.particle_rgba_sha1, particleDraw: cpu.summary.particle_draw_sha1 }
    };
  } finally { worker.terminate(); }
}

(globalThis as unknown as { mvVerification: Promise<unknown> }).mvVerification = run();
import { exportOffline } from '../src/lib/renderer/offline-export';
