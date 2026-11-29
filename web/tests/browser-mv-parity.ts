type RpcReply = { id: number; ok: boolean; result?: any; error?: string; progress?: unknown };

async function run() {
  const config = await fetch('/__test__/config').then((response) => response.json());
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
  const canvas = new OffscreenCanvas(320, 180), context = canvas.getContext('2d')!;
  const render = async (frameIndex: number, backend: 'cpu' | 'webgpu' = 'cpu', expected: number) => {
    const result = await rpc('render_frame', { frameIndex, fps: 60, width: 320, height: 180, backend });
    if (result.bitmap) { context.drawImage(result.bitmap, 0, 0); result.bitmap.close(); }
    else {
      const rgb = new Uint8Array(result.rgb), rgba = new Uint8ClampedArray(320 * 180 * 4);
      for (let index = 0; index < 320 * 180; index++) { rgba[index * 4] = rgb[index * 3]; rgba[index * 4 + 1] = rgb[index * 3 + 1]; rgba[index * 4 + 2] = rgb[index * 3 + 2]; rgba[index * 4 + 3] = 255; }
      context.putImageData(new ImageData(rgba, 320, 180), 0, 0);
    }
    if (result.summary.frame_index !== expected) throw new Error(`Renderer returned frame ${result.summary.frame_index}, expected ${expected}.`);
    return { ...result, pixels: context.getImageData(0, 0, 320, 180).data.slice() as Uint8ClampedArray };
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
    let pixelMismatchCount = 0, maximumChannelError = 0, pixelsOverTwo = 0, absoluteError = 0;
    for (let pixel = 0; pixel < a.length / 4; pixel++) {
      let errorForPixel = 0;
      for (let channel = 0; channel < 3; channel++) {
        const error = Math.abs(a[pixel * 4 + channel] - b[pixel * 4 + channel]);
        maximumChannelError = Math.max(maximumChannelError, error);
        absoluteError += error;
        errorForPixel = Math.max(errorForPixel, error);
      }
      if (errorForPixel > 0) pixelMismatchCount++;
      if (errorForPixel > 2) pixelsOverTwo++;
    }
    return { pixelMismatchCount, maximumChannelError, pixelsOverTwo, meanAbsoluteError: absoluteError / (a.length / 4 * 3) };
  };

  try {
    await rpc('initialize');
    for (const [type, name] of [['load_engine', 'Horizon.zip'], ['load_level', 'dreamer.json.gz'], ['load_resources', 'project(1).scp']]) {
      const bytes = await fetch(`/__test__/fixture/${encodeURIComponent(name)}`).then((response) => response.arrayBuffer());
      await rpc(type, { bytes }, [bytes]);
    }
    const mvBytes = await fetch(config.mvVideo).then((response) => {
      if (!response.ok) throw new Error(`MV fixture returned HTTP ${response.status}.`);
      return response.arrayBuffer();
    });
    await rpc('load_mv', { source: new File([mvBytes], 'mv-color-clock.mp4', { type: 'video/mp4' }) });
    const bgmOffsetSeconds = await rpc('bgm_offset') as number;
    const setBrightness = (brightnessPercent: number) => rpc('set_mv_options', { enabled: true, brightnessPercent, followRuntimeBackground: false, mediaOffsetSeconds: bgmOffsetSeconds });
    await setBrightness(100);
    const cpu = await render(255, 'cpu', 255);
    const cpuColor = signature(cpu.pixels);
    if (cpuColor.blueRatio < 0.65 || cpuColor.redRatio > 0.2) throw new Error(`CPU renderer did not show the blue MV frame at chart time 4.25s: ${JSON.stringify(cpuColor)}`);
    await setBrightness(0);
    const dark = await render(256, 'cpu', 256);
    const darkColor = signature(dark.pixels);
    if (darkColor.blueRatio > 0.05) throw new Error(`0% MV brightness still contains a bright blue background: ${JSON.stringify(darkColor)}`);
    await setBrightness(200);
    const bright = await render(257, 'cpu', 257);
    const brightColor = signature(bright.pixels);
    if (brightColor.meanBrightness < cpuColor.meanBrightness + 100) throw new Error(`200% MV brightness did not increase brightness: ${JSON.stringify({ cpuColor, brightColor })}`);
    await setBrightness(100);
    const gpu = await render(255, 'webgpu', 255);
    const gpuParity = gpu.backend === 'webgpu' ? parity(cpu.pixels, gpu.pixels) : undefined;
    if (gpuParity && gpuParity.pixelsOverTwo > 0) throw new Error(`CPU/WebGPU MV pixel error exceeds two values: ${JSON.stringify(gpuParity)}`);
    await rpc('clear_mv');
    return {
      userAgent: navigator.userAgent,
      watchFrame: 255,
      fps: 60,
      chartTimeSeconds: 255 / 60,
      mediaOffsetSeconds: bgmOffsetSeconds,
      expectedVideoSample: 'blue',
      cpuColor,
      brightness0: darkColor,
      brightness200: brightColor,
      webgpuRequestedBackend: gpu.backend,
      webgpuFallback: gpu.backendReason,
      webgpuAdapter: gpu.adapterInfo,
      webgpuParity: gpuParity
    };
  } finally { worker.terminate(); }
}

(globalThis as unknown as { mvVerification: Promise<unknown> }).mvVerification = run();
