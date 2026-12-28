import { exportOffline } from '../src/lib/renderer/offline-export';
import type { FrameAudioEvents, RenderedPixels, RendererWorkerClient } from '../src/lib/renderer/client';

async function run() {
  const config = await fetch('/__test__/config').then((response) => response.json());
  const worker = new Worker(config.worker, { type: 'module' });
  let nextId = 1;
  const pending = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();
  worker.onmessage = ({ data }) => {
    if (data.progress) return;
    const request = pending.get(data.id);
    if (!request) return;
    pending.delete(data.id);
    if (data.ok) request.resolve(data.result); else request.reject(new Error(data.error));
  };
  const rpc = (type: string, payload: object = {}, transfer: Transferable[] = []) => new Promise<unknown>((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, type, ...payload }, transfer);
  });
  const expectWorkerError = async (label: string, operation: Promise<unknown>, expected: string) => {
    try { await operation; throw new Error(`${label} unexpectedly succeeded.`); }
    catch (error) {
      if (error instanceof Error && error.message === `${label} unexpectedly succeeded.`) throw error;
      const message = error instanceof Error ? error.message : String(error);
      if (!message.includes(expected)) throw new Error(`${label}: expected ${JSON.stringify(expected)}, got ${JSON.stringify(message)}`);
      return message;
    }
  };
  const canvas = document.createElement('canvas');
  const base64 = (blob: Blob) => new Promise<string>((resolve, reject) => { const reader = new FileReader(); reader.onload = () => resolve((reader.result as string).split(',')[1]); reader.onerror = reject; reader.readAsDataURL(blob); });
  document.body.append(canvas);
  const render = async (frameIndex: number, backend: 'cpu' | 'webgpu' | 'auto' = 'cpu', width = 320, height = 180, diagnostics = false, experimentalBlurMode?: 'baseline' | 'paired' | 'half-resolution', inspectGpuUiEffects = false, inspectPixels = true) => {
    const frame = await rpc('render_frame', { frameIndex, fps: 60, width, height, backend, diagnostics, debugValidation: diagnostics || experimentalBlurMode !== undefined, experimentalBlurMode, inspectGpuUiEffects }) as RenderedPixels & { debugGpuEffects?: Array<{ kind: string; radius: number; sigma: number }>; readbackBatchParity?: unknown; legacyGpuParity?: unknown };
    const presentationStarted = performance.now();
    if (canvas.width !== frame.width) canvas.width = frame.width;
    if (canvas.height !== frame.height) canvas.height = frame.height;
    const context = canvas.getContext('2d')!;
    if (frame.bitmap) { if (inspectPixels) context.drawImage(frame.bitmap, 0, 0); frame.bitmap.close(); }
    else if (inspectPixels) {
      const rgb = new Uint8Array(frame.rgb!);
      const rgba = new Uint8ClampedArray(width * height * 4);
      for (let index = 0; index < width * height; index++) { rgba.set(rgb.subarray(index * 3, index * 3 + 3), index * 4); rgba[index * 4 + 3] = 255; }
      context.putImageData(new ImageData(rgba, width, height), 0, 0);
    }
    if(frame.timings)frame.timings.presentationMs=performance.now()-presentationStarted;
    if (!inspectPixels) return frame;
    return frame;
  };
  const metrics = (a: Uint8ClampedArray, b: Uint8ClampedArray, width = 320) => {
    let pixelMismatchCount = 0, maximumChannelError = 0, absoluteError = 0, pixelsOverTwo = 0, channelsOver48 = 0;
    // Diagnostic only: bounding box of differing pixels, so a failure can be located. Not a tolerance.
    let minX = Infinity, minY = Infinity, maxX = -1, maxY = -1;
    for (let pixel = 0; pixel < a.length / 4; pixel++) {
      let maximum = 0;
      for (let channel = 0; channel < 3; channel++) { const error = Math.abs(a[pixel * 4 + channel] - b[pixel * 4 + channel]); maximum = Math.max(maximum, error); absoluteError += error; if (error > 48) channelsOver48++; }
      if (maximum) {
        pixelMismatchCount++;
        const x = pixel % width, y = Math.floor(pixel / width);
        minX = Math.min(minX, x); minY = Math.min(minY, y); maxX = Math.max(maxX, x); maxY = Math.max(maxY, y);
      }
      if (maximum > 2) pixelsOverTwo++;
      maximumChannelError = Math.max(maximumChannelError, maximum);
    }
    const mismatchBounds = maxX < 0 ? null : { minX, minY, maxX, maxY };
    const channelCount = a.length / 4 * 3;
    const meanAbsoluteError = absoluteError / channelCount;
    // Catastrophic-fault policy: GPU output need not match CPU exactly. Mean <= 6 and <1% of channel values over 48.
    return { pixelMismatchCount, maximumChannelError, meanAbsoluteError, pixelsOverTwo, channelsOver48, faultFree: meanAbsoluteError <= 6 && channelsOver48 / channelCount < 0.01, mismatchBounds };
  };
  const referencePixels = async (file: string, hud = false) => {
    const image = await createImageBitmap(await fetch(`/__test__/${hud ? 'hud-reference' : 'reference'}/${file}`).then((response) => response.blob()));
    const referenceCanvas = new OffscreenCanvas(320, 180);
    referenceCanvas.getContext('2d')!.drawImage(image, 0, 0); image.close();
    return referenceCanvas.getContext('2d')!.getImageData(0, 0, 320, 180).data;
  };
  const coldStartStarted = performance.now();
  try {
    await rpc('initialize');
    // Every desktop reference (parity, HUD and end) is generated with watermark.enabled = false, so the
    // verification session disables the attribution watermark to compare like with like. This is a
    // configuration match, not a tolerance change; the product default stays enabled.
    await rpc('set_watermark_enabled', { enabled: false });
    const invalidMessageError = await expectWorkerError('invalid worker message', rpc('invalid_renderer_operation'), 'Unknown renderer worker operation');
    const malformedLoadError = await expectWorkerError('malformed engine load', rpc('load_engine', { bytes: new ArrayBuffer(0) }), 'ZIP');
    const packageProbe = config.packageProbe;
    const fixtureFiles = packageProbe
      ? [['load_engine', packageProbe.files.engine], ['load_level', packageProbe.files.level], ['load_resources', packageProbe.files.resources]]
      : [['load_engine', 'Horizon.zip'], ['load_level', 'dreamer.json.gz'], ['load_resources', 'project(1).scp']];
    for (const [type, name] of fixtureFiles) {
      const url = packageProbe
        ? `/__test__/package/${encodeURIComponent(name)}`
        : `/__test__/fixture/${encodeURIComponent(name)}`;
      const bytes = await fetch(url).then((response) => {
        if (!response.ok) throw new Error(`Renderer fixture returned HTTP ${response.status}: ${url}`);
        return response.arrayBuffer();
      });
      await rpc(type, { bytes, ...(packageProbe && type === 'load_resources' ? { skinName: '' } : {}) }, [bytes]);
    }
    const coldStartMs = performance.now() - coldStartStarted;
    if (packageProbe) {
      const sha256 = async (bytes: Uint8Array) => {
        const copied = new Uint8Array(bytes.length);
        copied.set(bytes);
        return Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', copied.buffer)))
          .map((byte) => byte.toString(16).padStart(2, '0')).join('');
      };
      const samples = [];
      const diagnosticPngs = [];
      let packageError: string | undefined;
      try {
      for (const skin of packageProbe.skins) {
        if (skin.name !== null) {
          const bytes = await fetch(`/__test__/package/${encodeURIComponent(packageProbe.files.resources)}`).then((response) => response.arrayBuffer());
          await rpc('load_resources', { bytes, skinName: skin.name }, [bytes]);
        }
        for (const sample of packageProbe.samples) {
          const frame = await render(sample.frameIndex, 'cpu', packageProbe.width, packageProbe.height, true);
          const rgba = canvas.getContext('2d')!.getImageData(0, 0, packageProbe.width, packageProbe.height).data;
          const rgb = new Uint8Array(packageProbe.width * packageProbe.height * 3);
          for (let pixel = 0; pixel < packageProbe.width * packageProbe.height; pixel++) {
            rgb.set(rgba.subarray(pixel * 4, pixel * 4 + 3), pixel * 3);
          }
          const actualSha256 = await sha256(rgb);
          const response = await fetch(`/__test__/package/${encodeURIComponent(sample.references[skin.key])}`);
          if (!response.ok) throw new Error(`Native package reference returned HTTP ${response.status}.`);
          const ppm = new Uint8Array(await response.arrayBuffer());
          const header = new TextEncoder().encode(`P6\n${packageProbe.width} ${packageProbe.height}\n255\n`);
          if (ppm.length !== header.length + rgb.length || header.some((byte, index) => ppm[index] !== byte)) {
            throw new Error(`Native PPM reference has an unexpected header or size for ${skin.key} at frame ${sample.frameIndex}.`);
          }
          const expectedSha256 = await sha256(ppm.subarray(header.length));
          const expectedRgb = ppm.subarray(header.length);
          let pixelMismatchCount = 0;
          let maximumChannelError = 0;
          let absoluteChannelError = 0;
          let firstMismatch: { pixel: number; actual: number[]; expected: number[] } | undefined;
          for (let pixel = 0; pixel < packageProbe.width * packageProbe.height; pixel++) {
            let different = false;
            for (let channel = 0; channel < 3; channel++) {
              const actual = rgb[pixel * 3 + channel];
              const expected = expectedRgb[pixel * 3 + channel];
              const error = Math.abs(actual - expected);
              maximumChannelError = Math.max(maximumChannelError, error);
              absoluteChannelError += error;
              different ||= error !== 0;
            }
            if (different) {
              pixelMismatchCount++;
              firstMismatch ??= {
                pixel,
                actual: Array.from(rgb.subarray(pixel * 3, pixel * 3 + 3)),
                expected: Array.from(expectedRgb.subarray(pixel * 3, pixel * 3 + 3))
              };
            }
          }
          if (frame.summary.skin_draws <= 0) throw new Error(`No skin sprites rendered for ${skin.key} at frame ${sample.frameIndex}.`);
          if (pixelMismatchCount) diagnosticPngs.push({ name: `${skin.key}-${sample.frameIndex}`, data: canvas.toDataURL('image/png').split(',')[1] });
          samples.push({
            skin: skin.key,
            skinName: skin.name,
            frameIndex: sample.frameIndex,
            timeSeconds: frame.summary.time_seconds,
            entities: frame.summary.entities,
            activeEntities: frame.summary.active_entities,
            skinDraws: frame.summary.skin_draws,
            drawSha1: frame.summary.draw_sha1,
            skinRgbaSha1: frame.summary.skin_rgba_sha1,
            backgroundRgbaSha1: frame.summary.background_rgba_sha1,
            runtimeSkinTransform: frame.summary.runtime_skin_transform,
            runtimeBackgroundQuad: frame.summary.runtime_background_quad,
            particleInstances: frame.summary.particle_instances,
            particleInstanceSha1: frame.summary.particle_instance_sha1,
            particleDraws: frame.summary.particle_draws,
            particleDrawSha1: frame.summary.particle_draw_sha1,
            particleDrawCornersSha1: frame.summary.particle_draw_corners_sha1,
            particleDrawAlphaSha1: frame.summary.particle_draw_alpha_sha1,
            particleDrawSpriteColorSha1: frame.summary.particle_draw_sprite_color_sha1,
            particleDrawOrderSha1: frame.summary.particle_draw_order_sha1,
            particleRgbaSha1: frame.summary.particle_rgba_sha1,
            runtimeParticleTransform: frame.summary.runtime_particle_transform,
            backend: frame.backend,
            actualRgbSha256: actualSha256,
            expectedRgbSha256: expectedSha256,
            pixelExactNativeParity: pixelMismatchCount === 0,
            pixelMismatchCount,
            maximumChannelError,
            meanAbsoluteChannelError: absoluteChannelError / rgb.length,
            firstMismatch
          });
        }
      }
      } catch (error) {
        packageError = error instanceof Error ? error.message : String(error);
      }
      const status = packageError || samples.some((sample) => !sample.pixelExactNativeParity) ? 'FAIL' : 'PASS';
      return {
        browser: navigator.userAgent,
        packageProbe: {
          status,
          error: packageError,
          package: packageProbe.package,
          engine: packageProbe.files.engine,
          level: packageProbe.files.level,
          resources: packageProbe.files.resources,
          dimensions: { width: packageProbe.width, height: packageProbe.height },
          samples,
          diagnosticPngs
        }
      };
    }
    const comparisons = [];
    const comparisonDiagnosticPngs: Array<{ name: string; data: string }> = [];
    for (const reference of [...config.references, ...config.endReferences.map((entry: object) => ({ ...entry, tail: true })), config.references[0], config.references[1]]) {
      const started = performance.now();
      const frame = await render(reference.frame_index);
      const elapsedMs = performance.now() - started;
      const actual = canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data;
      const image = await createImageBitmap(await fetch(`/__test__/${reference.tail ? 'end-reference' : 'reference'}/${reference.png_file}`).then((response) => response.blob()));
      const referenceCanvas = new OffscreenCanvas(320, 180);
      referenceCanvas.getContext('2d')!.drawImage(image, 0, 0);
      image.close();
      const expected = referenceCanvas.getContext('2d')!.getImageData(0, 0, 320, 180).data;
      let pixelMismatchCount = 0, maximumChannelError = 0, absoluteError = 0;
      for (let pixel = 0; pixel < 320 * 180; pixel++) {
        let different = false;
        for (let channel = 0; channel < 3; channel++) {
          const error = Math.abs(actual[pixel * 4 + channel] - expected[pixel * 4 + channel]);
          if (error) different = true;
          maximumChannelError = Math.max(maximumChannelError, error); absoluteError += error;
        }
        if (different) pixelMismatchCount++;
      }
      // Diagnostic only: keep the actual frame for a mismatching comparison so the difference can be inspected.
      if (pixelMismatchCount) comparisonDiagnosticPngs.push({ name: `cpu-comparison-frame-${reference.frame_index}`, data: canvas.toDataURL('image/png').split(',')[1] });
      comparisons.push({ frame: reference.frame_index, pixelMismatchCount, maximumChannelError, meanAbsoluteError: absoluteError / (320 * 180 * 3), elapsedMs, entities: frame.summary.entities, activeEntities: frame.summary.active_entities, skinDraws: frame.summary.skin_draws, particleDraws: frame.summary.particle_draws });
    }
    const gpuComparisons = [];
    let gpuAdapter: string | undefined;
    let gpuBlocked: string | undefined;
    for (const reference of config.references) {
      const frame = await render(reference.frame_index, 'webgpu');
      if (frame.backend !== 'webgpu') { gpuBlocked = frame.backendReason ?? 'GPU backend did not render'; break; }
      gpuAdapter = frame.adapterInfo;
      gpuComparisons.push({ frame: reference.frame_index, ...metrics(canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data, await referencePixels(reference.png_file)), timings: frame.timings });
    }
    let mvBackend;
    if (config.mvVideo) {
      const mvBytes = await fetch(config.mvVideo).then((response) => {
        if (!response.ok) throw new Error(`MV browser fixture returned HTTP ${response.status}.`);
        return response.arrayBuffer();
      });
      await rpc('load_mv', { source: new File([mvBytes], 'mv-color-clock.mp4', { type: 'video/mp4' }) });
      const bgmOffsetSeconds = await rpc('bgm_offset') as number;
      const setMvBrightness = (brightnessPercent: number) => rpc('set_mv_options', { enabled: true, brightnessPercent, followRuntimeBackground: false, mediaOffsetSeconds: bgmOffsetSeconds });
      const colorCounts = (pixels: Uint8ClampedArray) => {
        let blue = 0, red = 0, sum = 0;
        for (let index = 0; index < pixels.length; index += 4) {
          const r = pixels[index], g = pixels[index + 1], b = pixels[index + 2];
          if (b > 70 && b > g * 1.4 && b > r * 1.4) blue++;
          if (r > 70 && r > g * 1.6 && r > b * 1.6) red++;
          sum += r + g + b;
        }
        return { blueRatio: blue / (pixels.length / 4), redRatio: red / (pixels.length / 4), meanBrightness: sum / (pixels.length / 4) };
      };
      await setMvBrightness(100);
      const mvDecodeTimings: Array<{ frameIndex: number; wallMs: number; decodeMs?: number; conversionMs?: number }> = [];
      const firstMvStarted = performance.now();
      const mvCpuFrame = await render(255, 'cpu');
      mvDecodeTimings.push({ frameIndex: 255, wallMs: performance.now() - firstMvStarted, decodeMs: mvCpuFrame.timings?.mvDecodeMs, conversionMs: mvCpuFrame.timings?.mvCompositeMs });
      const mvCpuPixels = canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data.slice();
      const mvCpu = colorCounts(mvCpuPixels);
      if (mvCpuFrame.summary.frame_index !== 255 || mvCpu.blueRatio < 0.65 || mvCpu.redRatio > 0.2) throw new Error(`Timestamped MV CPU frame did not select the expected blue 4.25-second sample: ${JSON.stringify(mvCpu)}`);
      for (const frameIndex of [256, 257, 258, 259]) {
        const started = performance.now();
        const frame = await render(frameIndex, 'cpu');
        mvDecodeTimings.push({ frameIndex, wallMs: performance.now() - started, decodeMs: frame.timings?.mvDecodeMs, conversionMs: frame.timings?.mvCompositeMs });
      }
      await setMvBrightness(0);
      const mvDarkFrame = await render(256, 'cpu');
      const mvDark = colorCounts(canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data);
      if (mvDark.blueRatio > 0.05) throw new Error(`MV brightness 0% did not darken the video background: ${JSON.stringify(mvDark)}`);
      await setMvBrightness(200);
      const mvBrightFrame = await render(257, 'cpu');
      const mvBright = colorCounts(canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data);
      if (mvBright.meanBrightness < mvCpu.meanBrightness + 100) throw new Error(`MV brightness 200% did not brighten the video background: ${JSON.stringify({ mvCpu, mvBright })}`);
      await setMvBrightness(100);
      const mvGpuFrame = await render(255, 'webgpu');
      const mvGpu = mvGpuFrame.backend === 'webgpu'
        ? metrics(canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data, mvCpuPixels)
        : undefined;
      mvBackend = { mediaTimeSeconds: 255 / 60 + bgmOffsetSeconds, expectedVideoColor: 'blue', cpu: mvCpu, sequentialPreviewDecodeTimings: mvDecodeTimings, brightness0: mvDark, brightness200: mvBright, gpuRequestedBackend: mvGpuFrame.backend, gpuFallback: mvGpuFrame.backendReason, gpuParity: mvGpu, adapter: mvGpuFrame.adapterInfo };
      (globalThis as unknown as { rendererPartialFailure?: unknown }).rendererPartialFailure = {
        failedCheck: 'CPU/WebGPU MV frame fails the catastrophic-fault check (mean <= 6, <1% of channel values over 48)',
        mvBackend
      };
      if (mvGpu && !mvGpu.faultFree) throw new Error(`CPU/WebGPU MV frame fails the catastrophic-fault check: ${JSON.stringify(mvGpu)}`);
      await rpc('clear_mv');
    }
    const packageBytes = await fetch('/__test__/presentation.zip').then((response) => response.arrayBuffer());
    await rpc('load_presentation', { bytes: packageBytes }, [packageBytes]);
    await rpc('set_presentation_options', { enabled: true, animate: true, duration: 12 });
    const hudComparisons = [];
    for (const reference of config.hudReferences) {
      const frame = await render(reference.frame_index);
      const expected = await referencePixels(reference.png_file, true);
      const cpu = metrics(canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data, expected);
      let gpu;
      if (!gpuBlocked) {
        await render(reference.frame_index, 'webgpu');
        gpu = metrics(canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data, expected);
        if (gpu.pixelsOverTwo > 0) comparisonDiagnosticPngs.push({ name: `gpu-hud-frame-${reference.frame_index}`, data: canvas.toDataURL('image/png').split(',')[1] });
      }
      hudComparisons.push({ frame: reference.frame_index, cpu, gpu, state: frame.presentationState });
    }
    let blurParity;
    if (!gpuBlocked) {
      let highRadiusFrame: number | undefined;
      let highRadiusEffects: Array<{ kind: string; radius: number; sigma: number }> = [];
      const scanFrames: number[] = [];
      const scannedEffectKinds = { glow: 0, backlight: 0, maxGlowRadius: 0, maxBacklightRadius: 0 };
      for (let frameIndex = 0; frameIndex <= 720; frameIndex += 6) {
        scanFrames.push(frameIndex);
        const frame = await render(frameIndex, 'webgpu', 1920, 1080, false, undefined, true, false);
        if (frame.backend !== 'webgpu') throw new Error(`GPU UI effect scan fell back at frame ${frameIndex}: ${frame.backendReason ?? 'unknown reason'}`);
        const effects = frame.debugGpuEffects ?? [];
        for (const effect of effects) {
          if (effect.kind === 'glow') { scannedEffectKinds.glow++; scannedEffectKinds.maxGlowRadius = Math.max(scannedEffectKinds.maxGlowRadius, effect.radius); }
          if (effect.kind === 'backlight') { scannedEffectKinds.backlight++; scannedEffectKinds.maxBacklightRadius = Math.max(scannedEffectKinds.maxBacklightRadius, effect.radius); }
        }
        const high = effects.filter((effect) => effect.radius >= 32);
        const hasGlow = effects.some((effect) => effect.kind === 'glow');
        const hasHighRadiusEffect = high.length > 0;
        if (hasGlow && hasHighRadiusEffect) {
          highRadiusFrame = frameIndex;
          highRadiusEffects = effects;
          break;
        }
      }
      if (highRadiusFrame === undefined) {
        (globalThis as unknown as { rendererPartialFailure?: unknown }).rendererPartialFailure = { failedCheck: 'No frame with Glow and a large-radius presentation blur found', scanFrames, scannedEffectKinds };
        throw new Error(`No scanned presentation frame contained a Glow and any blur radius >= 32 (${scanFrames.length} samples): ${JSON.stringify(scannedEffectKinds)}.`);
      }
      const measureBlurModes = async (width: number, height: number) => {
        const cpuFrame = await render(highRadiusFrame!, 'cpu', width, height);
        if (cpuFrame.backend !== 'cpu') throw new Error(`CPU blur reference unexpectedly used ${cpuFrame.backend}.`);
        const cpuPixels = canvas.getContext('2d')!.getImageData(0, 0, width, height).data.slice();
        const baselineStarted = performance.now();
        const baselineFrame = await render(highRadiusFrame!, 'webgpu', width, height, true);
        const baselineRenderMs = performance.now() - baselineStarted;
        if (baselineFrame.backend !== 'webgpu') throw new Error(`Baseline blur GPU frame fell back: ${baselineFrame.backendReason ?? 'unknown reason'}`);
        const baselinePixels = canvas.getContext('2d')!.getImageData(0, 0, width, height).data.slice();
        if (width === 320) { comparisonDiagnosticPngs.push({ name: 'gpu-blur-320-baseline', data: canvas.toDataURL('image/png').split(',')[1] }); comparisonDiagnosticPngs.push({ name: 'cpu-blur-320', data: await base64(await (async () => { const c = new OffscreenCanvas(320, 180); c.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(cpuPixels), 320, 180), 0, 0); return c.convertToBlob({ type: 'image/png' }); })()) }); }
        const pairedStarted = performance.now();
        const pairedFrame = await render(highRadiusFrame!, 'webgpu', width, height, false, 'paired');
        const pairedRenderMs = performance.now() - pairedStarted;
        if (pairedFrame.backend !== 'webgpu') throw new Error(`Paired blur GPU frame fell back: ${pairedFrame.backendReason ?? 'unknown reason'}`);
        const pairedPixels = canvas.getContext('2d')!.getImageData(0, 0, width, height).data.slice();
        const halfStarted = performance.now();
        const halfFrame = await render(highRadiusFrame!, 'webgpu', width, height, false, 'half-resolution');
        const halfResolutionRenderMs = performance.now() - halfStarted;
        if (halfFrame.backend !== 'webgpu') throw new Error(`Half-resolution blur GPU frame fell back: ${halfFrame.backendReason ?? 'unknown reason'}`);
        const halfPixels = canvas.getContext('2d')!.getImageData(0, 0, width, height).data.slice();
        const parity = {
          baseline: metrics(baselinePixels, cpuPixels),
          paired: metrics(pairedPixels, cpuPixels),
          halfResolution: metrics(halfPixels, cpuPixels),
          pairedVsBaseline: metrics(pairedPixels, baselinePixels),
          halfVsBaseline: metrics(halfPixels, baselinePixels)
        };
        return { cpuBackend: cpuFrame.backend, effects: baselineFrame.debugGpuEffects, pairedEffects: pairedFrame.debugGpuEffects, halfEffects: halfFrame.debugGpuEffects, baselineRenderMs, pairedRenderMs, halfResolutionRenderMs, readbackBatchParity: baselineFrame.readbackBatchParity, legacyGpuParity: baselineFrame.legacyGpuParity, pairedPass: parity.paired.faultFree, halfResolutionPass: parity.halfResolution.faultFree, ...parity };
      };
      blurParity = { frameIndex: highRadiusFrame, scanFrames, detectedEffects: highRadiusEffects, at320x180: await measureBlurModes(320, 180), at1920x1080: await measureBlurModes(1920, 1080) };
    }
    const hudImage = canvas.toDataURL('image/png').split(',')[1];
    const client = {
      reset: () => rpc('reset'),
      effectClipBindings: () => rpc('effect_clip_bindings'),
      effectClipBytes: (name: string) => rpc('effect_clip', { name }),
      evaluateFrame: (frameIndex: number, fps: number, width: number, height: number) => rpc('evaluate_frame', { frameIndex, fps, width, height }) as Promise<FrameAudioEvents[]>
    } as unknown as RendererWorkerClient;
    let gpuExport;
    let encodedGpu;
    if (!gpuBlocked) {
      const started = performance.now();
      const result = await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0, end: 0.5, bitrate: 2000000, bgmOffset: 0, bgmVolume: 0, sfxVolume: 0, signal: new AbortController().signal, render: async (index) => { const frame=await render(index,'webgpu'); if(frame.backend!=='webgpu')throw new Error('GPU export fell back unexpectedly'); return frame; }, progress: () => undefined });
      gpuExport = { frames: result.frames, duration: result.duration, bytes: result.blob.size, exportMs: performance.now()-started, hud: true };
      encodedGpu = await base64(result.blob);
    }
    await rpc('set_presentation_options', { enabled: false, animate: true, duration: 12 });
    const benchmarks = [];
    for (const [width, height] of [[1920,1080], [3840,2160]]) {
      for (const backend of gpuBlocked ? ['cpu'] as const : ['cpu','webgpu'] as const) {
        await render(59, backend, width, height);
        for(const index of [60,61,62]) {
          const frame = await render(index, backend, width, height);
          benchmarks.push({ width, height, frame:index, requestedBackend: backend, backend: frame.backend, timings: frame.timings });
        }
      }
    }
    const sustainedStart = performance.now();
    const sustainedFrameTimes: number[] = [];
    let sustainedAdapter: string | undefined;
    for (let index = 0; index < 600; index++) {
      const frame = await render(index, gpuBlocked ? 'cpu' : 'webgpu');
      if (frame.timings) sustainedFrameTimes.push(frame.timings.evaluationMs + frame.timings.rasterMs);
      sustainedAdapter ??= frame.adapterInfo;
    }
    const sustainedElapsedMs = performance.now() - sustainedStart;
    sustainedFrameTimes.sort((a, b) => a - b);
    const percentile = (values: number[], p: number) => values[Math.min(values.length - 1, Math.ceil(values.length * p) - 1)];
    const sustainedPreview = { frames: 600, elapsedMs: sustainedElapsedMs, fps: 600000 / sustainedElapsedMs, evaluationRasterP50Ms: percentile(sustainedFrameTimes, 0.5), evaluationRasterP95Ms: percentile(sustainedFrameTimes, 0.95), adapter: sustainedAdapter };
    const seekTimes: number[] = [];
    for (const frameIndex of [510, 120, 480, 240, 540, 60, 420, 180, 300, 0]) {
      const started = performance.now();
      await render(frameIndex, gpuBlocked ? 'cpu' : 'webgpu');
      seekTimes.push(performance.now() - started);
    }
    seekTimes.sort((a, b) => a - b);
    const seekLatency = { samples: seekTimes.length, p50Ms: percentile(seekTimes, 0.5), p95Ms: percentile(seekTimes, 0.95) };
    let deviceLossFallback;
    if (!gpuBlocked) {
      await rpc('lose_device');
      const recovered = await render(0, 'auto');
      deviceLossFallback = { backend: recovered.backend, diagnostic: recovered.backendReason };
      if (recovered.backend !== 'cpu') throw new Error('Device loss did not fall back to CPU.');
    }
    let longSeekCancelled = false;
    const longSeek = rpc('evaluate_frame', { frameIndex: 500000, fps: 60, width: 320, height: 180 });
    setTimeout(() => worker.postMessage({ id: 0, type: 'cancel' }), 20);
    try { await longSeek; } catch (error) { longSeekCancelled = String(error).includes('cancel'); }
    if (!longSeekCancelled) throw new Error('Long seek was not cancelled.');
    await render(0);
    // Backward-seek determinism: after out-of-order seeks, a CPU frame must be byte-identical to the same frame
    // rendered by a fresh worker session. This is an exact comparison (no tolerance).
    const replaySeekFrames = [540, 60, 300, 120];
    const replayFresh = async (frameIndex: number) => {
      const replay = new Worker(config.worker, { type: 'module' });
      let replayId = 1;
      const replayWaiting = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();
      replay.onmessage = ({ data }) => {
        if (data.progress) return;
        const request = replayWaiting.get(data.id);
        if (!request) return;
        replayWaiting.delete(data.id);
        if (data.ok) request.resolve(data.result); else request.reject(new Error(data.error));
      };
      const call = (type: string, payload: object = {}, transfer: Transferable[] = []) => new Promise<unknown>((resolve, reject) => {
        const requestId = replayId++;
        replayWaiting.set(requestId, { resolve, reject });
        replay.postMessage({ id: requestId, type, ...payload }, transfer);
      });
      try {
        await call('initialize');
        for (const [type, name] of fixtureFiles) {
          const url = packageProbe ? `/__test__/package/${encodeURIComponent(name)}` : `/__test__/fixture/${encodeURIComponent(name)}`;
          const bytes = await fetch(url).then((response) => response.arrayBuffer());
          await call(type, { bytes, ...(packageProbe && type === 'load_resources' ? { skinName: '' } : {}) }, [bytes]);
        }
        await call('set_watermark_enabled', { enabled: false });
        await call('set_presentation_options', { enabled: false, animate: true, duration: 12 });
        const fresh = await call('render_frame', { frameIndex, fps: 60, width: 320, height: 180, backend: 'cpu', diagnostics: false, debugValidation: false, inspectGpuUiEffects: false }) as RenderedPixels;
        if (fresh.bitmap) {
          const offscreen = new OffscreenCanvas(320, 180);
          offscreen.getContext('2d')!.drawImage(fresh.bitmap, 0, 0);
          fresh.bitmap.close();
          return offscreen.getContext('2d')!.getImageData(0, 0, 320, 180).data;
        }
        const rgb = new Uint8Array(fresh.rgb!);
        const rgba = new Uint8ClampedArray(320 * 180 * 4);
        for (let index = 0; index < 320 * 180; index++) { rgba.set(rgb.subarray(index * 3, index * 3 + 3), index * 4); rgba[index * 4 + 3] = 255; }
        return rgba;
      } finally { replay.terminate(); }
    };
    const replayChecks = [];
    for (const frameIndex of replaySeekFrames) {
      await render(540, 'cpu');
      await render(frameIndex, 'cpu');
      const seeked = canvas.getContext('2d')!.getImageData(0, 0, 320, 180).data.slice();
      const fresh = await replayFresh(frameIndex);
      const comparison = metrics(seeked, fresh);
      replayChecks.push({ frame: frameIndex, pixelMismatchCount: comparison.pixelMismatchCount, maximumChannelError: comparison.maximumChannelError });
    }
    const backwardSeekReplay = { frames: replayChecks, pixelExact: replayChecks.every((check) => check.pixelMismatchCount === 0) };
    await render(0);
    const bgm = new File([await fetch('/__test__/fixture/dreamer.mp3').then((response) => response.arrayBuffer())], 'dreamer.mp3');
    const bgmOffset = await rpc('bgm_offset') as number;
    const started = performance.now();
    const video = await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0, end: 2, bitrate: 2000000, bgm, bgmOffset, bgmVolume: 0.5, sfxVolume: 0.5, signal: new AbortController().signal, render, progress: (message) => { document.title = message; } });
    const exportMs = performance.now() - started;
    const source = document.createElement('video');
    source.muted = true;
    source.src = URL.createObjectURL(video.blob);
    document.body.append(source);
    let mediaTimeout: ReturnType<typeof setTimeout> | undefined;
    try {
      const firstFrame = new Promise<void>((resolve, reject) => {
        source.onloadeddata = () => resolve();
        source.onerror = () => reject(new Error(`Browser could not decode exported WebM (readyState=${source.readyState}, networkState=${source.networkState}, mediaError=${source.error?.code ?? 'none'}).`));
      });
      await Promise.race([
        Promise.all([source.play(), firstFrame]),
        new Promise<never>((_, reject) => {
          mediaTimeout = setTimeout(() => reject(new Error(`Timed out decoding exported WebM (readyState=${source.readyState}, networkState=${source.networkState}, mediaError=${source.error?.code ?? 'none'}).`)), 15000);
        })
      ]);
    } finally {
      if (mediaTimeout) clearTimeout(mediaTimeout);
    }
    source.currentTime = 1;
    await new Promise<void>((resolve) => { source.onseeked = () => resolve(); });
    const decodedCanvas = new OffscreenCanvas(320, 180);
    const context = decodedCanvas.getContext('2d')!;
    context.drawImage(source, 0, 0);
    const pixels = context.getImageData(0, 0, 320, 180).data;
    const nonBlackPixels = Array.from({ length: 320 * 180 }, (_, index) => pixels[index * 4] + pixels[index * 4 + 1] + pixels[index * 4 + 2] > 0).filter(Boolean).length;
    const encoded = await base64(video.blob);
    const trimmed = await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0.5, end: 1.5, bitrate: 2000000, bgm, bgmOffset, bgmVolume: 0.5, sfxVolume: 0.5, signal: new AbortController().signal, render, progress: () => undefined });
    // A known local PCM pulse checks the export clock without relying on MP3
    // decoder padding or assuming the musical content's onset.
    const wav = new ArrayBuffer(44 + 48000 * 2);
    const view = new DataView(wav);
    const text = (offset: number, value: string) => { [...value].forEach((character, index) => view.setUint8(offset + index, character.charCodeAt(0))); };
    text(0,'RIFF'); view.setUint32(4,wav.byteLength-8,true); text(8,'WAVEfmt '); view.setUint32(16,16,true); view.setUint16(20,1,true); view.setUint16(22,1,true); view.setUint32(24,48000,true); view.setUint32(28,96000,true); view.setUint16(32,2,true); view.setUint16(34,16,true); text(36,'data'); view.setUint32(40,96000,true);
    for (let sample = 12000; sample < 16800; sample++) view.setInt16(44 + sample * 2, Math.round(Math.sin(2 * Math.PI * 1000 * sample / 48000) * 16000), true);
    const sync = await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0, end: 1, bitrate: 2000000, bgm: new File([wav], 'clock-pulse.wav'), bgmOffset: 0.1, bgmVolume: 1, sfxVolume: 0, signal: new AbortController().signal, render, progress: () => undefined });
    const abort = new AbortController();
    let cancelled = false;
    try {
      await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0, end: 10, bitrate: 2000000, bgmOffset, bgmVolume: 1, sfxVolume: 0, signal: abort.signal, render, progress: () => abort.abort() });
    } catch { cancelled = abort.signal.aborted; }
    await render(0);
    const heap = await rpc('memory_info') as { wasmBytes?: number };
    return { browser: navigator.userAgent, coldStartMs, heap: { wasmBytes: heap.wasmBytes, jsHeapBytes: (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory?.usedJSHeapSize }, workerLifecycle: { invalidMessageError, malformedLoadError, longSeekCancelled, recoveredAfterCancellation: true, terminatedInFinally: true }, sustainedPreview, seekLatency, comparisons, comparisonDiagnosticPngs, backwardSeekReplay, gpu: { webgpuApiAvailable: Boolean(navigator.gpu), adapter: gpuAdapter, blocked: gpuBlocked, comparisons: gpuComparisons, deviceLossFallback, export:gpuExport }, mvBackend, hudComparisons, blurParity, benchmarks, longSeekCancelled, video: { bytes: video.blob.size, frames: video.frames, duration: video.duration, codec: video.codec, audio: video.audio, warnings: video.warnings, bgmOffset, exportMs, exportFps: video.frames * 1000 / exportMs, decodedWidth: source.videoWidth, decodedHeight: source.videoHeight, decodedDuration: source.duration, nonBlackPixels }, trimmedVideo: { frames: trimmed.frames, duration: trimmed.duration, audio: trimmed.audio }, syncVideo: { frames: sync.frames, duration: sync.duration, expectedPulseStart: 0.15, expectedPulseEnd: 0.25 }, cancelledAndRecovered: cancelled, encoded, encodedTrim: await base64(trimmed.blob), encodedSync: await base64(sync.blob), encodedGpu, hudImage };
  } finally { worker.terminate(); }
}

(globalThis as unknown as { rendererVerification: Promise<unknown> }).rendererVerification = run();
