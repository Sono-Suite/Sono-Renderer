import { exportManager } from '../src/lib/renderer/export-manager';
import type { ExportSettings } from '../src/lib/renderer/export-types';

const globals = globalThis as unknown as { exportTest: unknown };
type BrowserDecodeResult = { width: number; height: number; duration: number; checkpointMae?: number; checkpointSeconds: number; earlyRoundedSeek: boolean };
async function verifyBrowserDecode(source: Blob | string, hud: boolean): Promise<BrowserDecodeResult> {
  const video = document.createElement('video'); video.muted = true; video.playsInline = true; video.preload = 'auto'; document.body.append(video);
  const url = typeof source === 'string' ? source : URL.createObjectURL(source);
  const mediaEvents: string[] = [];
  for (const name of ['loadstart', 'progress', 'stalled', 'suspend', 'abort', 'emptied', 'waiting', 'loadedmetadata', 'loadeddata', 'canplay', 'error']) {
    video.addEventListener(name, () => mediaEvents.push(name));
  }
  try {
    await new Promise<void>((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error(`Browser artifact decode timed out (events=${JSON.stringify(mediaEvents)}, readyState=${video.readyState}, networkState=${video.networkState}, duration=${Number.isFinite(video.duration) ? video.duration : null}, videoWidth=${video.videoWidth}, videoHeight=${video.videoHeight}).`)), 10000);
      video.addEventListener('loadeddata', () => { clearTimeout(timeout); resolve(); }, { once: true });
      video.addEventListener('error', () => { clearTimeout(timeout); reject(new Error(`Browser cannot decode exported artifact (${video.error?.message ?? video.error?.code ?? 'unknown'}; events=${JSON.stringify(mediaEvents)}).`)); }, { once: true });
      video.src = url;
      video.load();
    });
    video.currentTime = 0.5;
    await new Promise<void>((resolve, reject) => { const timeout = setTimeout(() => reject(new Error('Browser artifact seek timed out.')), 10000); video.onseeked = () => { clearTimeout(timeout); resolve(); }; });
    const canvas = new OffscreenCanvas(video.videoWidth, video.videoHeight), context = canvas.getContext('2d')!;
    context.drawImage(video, 0, 0); const pixels = context.getImageData(0, 0, video.videoWidth, video.videoHeight).data;
    const browserDecode: BrowserDecodeResult = { width: video.videoWidth, height: video.videoHeight, duration: video.duration, checkpointSeconds: 0.5, earlyRoundedSeek: false };
    if (video.videoWidth === 320 && video.videoHeight === 180 && !hud) {
      const reference = await createImageBitmap(await fetch('/__export__/reference.png?frame=30').then((response) => response.blob()));
      context.drawImage(reference, 0, 0); reference.close(); const expected = context.getImageData(0, 0, 320, 180).data;
      let error = 0; for (let i = 0; i < pixels.length; i++) if (i % 4 !== 3) error += Math.abs(pixels[i] - expected[i]);
      browserDecode.checkpointMae = error / (320 * 180 * 3);
      // Record lossy/browser color conversion error independently. Exact
      // raw CPU/GPU parity is asserted by browser-renderer.ts, not a codec.
    }
    video.currentTime = 0.016668;
    browserDecode.earlyRoundedSeek = await new Promise<boolean>((resolve) => { const timeout = setTimeout(() => resolve(false), 2000); video.onseeked = () => { clearTimeout(timeout); resolve(true); }; });
    return browserDecode;
  } finally {
    video.removeAttribute('src'); video.load(); video.remove();
    if (typeof source !== 'string') URL.revokeObjectURL(url);
  }
}
async function setup() {
  const decodeConfig = (globalThis as unknown as { __exportBenchmarkConfig?: { decodeOnly?: boolean } }).__exportBenchmarkConfig;
  // Decode-verification tabs only probe the exported artifact. Loading the export fixtures (and the optional MV) there
  // adds unrelated page work right before the strict <video> probe, so they stay out of that tab.
  if (decodeConfig?.decodeOnly) return { verifyDecode(source: Blob | string, hud = false) { return verifyBrowserDecode(source, hud); } };
  const files: Record<string, File> = {};
  for (const [key, name] of Object.entries({ engine: 'Horizon.zip', level: 'dreamer.json.gz', resources: 'project(1).scp', bgm: 'dreamer.mp3' })) files[key] = new File([await fetch(`/__export__/fixture/${encodeURIComponent(name)}`).then((response) => response.arrayBuffer())], name);
  const config = (globalThis as unknown as { __exportBenchmarkConfig?: { width?: number; height?: number; fps?: number; mv?: boolean; mvName?: string } }).__exportBenchmarkConfig ?? {};
  if (config.mv) files.mv = new File([await fetch('/__export__/mv').then((response) => { if (!response.ok) throw new Error('Benchmark MV could not be loaded.'); return response.arrayBuffer(); })], config.mvName ?? 'benchmark-mv.mp4', { type: 'video/mp4' });
  const width = config.width ?? 320, height = config.height ?? 180, fps = config.fps ?? 60;
  const settings: ExportSettings = { container: 'mp4', videoCodec: 'avc', pipeline: 'direct', width, height, fps, bitrate: Math.max(2000000, width * height * fps / 60), audioBitrate: 128000, hardwareAcceleration: 'no-preference', audio: true, hud: false, animateScore: true, presentationDuration: 180, start: 0, end: 2, entireChart: false, leadIn: 0, tail: 2, mvEnabled: config.mv === true, mvBrightness: 100, mvFollowRuntimeBackground: false, bgmVolume: 0.5, sfxVolume: 0.5, crf: 18, backend: 'cpu', options: [] };
  const history: unknown[] = [], visibility: unknown[] = [];
  let result: unknown, error: string | undefined, done = false;
  let action: 'cancel' | 'lose' | undefined;
  exportManager.subscribe((state) => { if (state.telemetry) history.push({ ...state.telemetry, hidden: document.hidden }); if (history.length > 10000) history.shift(); if(state.running&&(state.telemetry?.frames??0)>=30&&action){const current=action;action=undefined;if(current==='cancel')exportManager.cancel();else exportManager.loseDevice();} });
  document.addEventListener('visibilitychange', () => visibility.push({ hidden: document.hidden, time: performance.now(), frames: exportManager.state.telemetry?.frames }));
  return {
    start(overrides: Partial<ExportSettings> & { pulse?: boolean; fileSave?: boolean; skipBrowserDecode?: boolean; testCancel?: boolean; testLoseDevice?: boolean }) {
      result = undefined; error = undefined; done = false; history.length = 0; visibility.length = 0;
      action = overrides.testCancel ? 'cancel' : overrides.testLoseDevice ? 'lose' : undefined;
      const selected = { ...files };
      if (overrides.pulse) {
        const wav = new ArrayBuffer(44 + 48000 * 2), view = new DataView(wav);
        const text = (at: number, value: string) => [...value].forEach((c, index) => view.setUint8(at + index, c.charCodeAt(0)));
        text(0, 'RIFF'); view.setUint32(4, wav.byteLength - 8, true); text(8, 'WAVEfmt '); view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true); view.setUint32(24, 48000, true); view.setUint32(28, 96000, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true); text(36, 'data'); view.setUint32(40, 96000, true);
        for (let sample = 12000; sample < 16800; sample++) view.setInt16(44 + sample * 2, Math.round(Math.sin(2 * Math.PI * 1000 * sample / 48000) * 16000), true);
        selected.bgm = new File([wav], 'pulse.wav');
      }
      const start = async () => {
        if (overrides.hud) selected.presentation = new File([await fetch('/__export__/presentation.zip').then((response) => response.arrayBuffer())], 'presentation.zip');
        const directory = overrides.fileSave ? await navigator.storage.getDirectory() : undefined;
        const handle = directory ? await directory.getFileHandle(`export-test.${overrides.container ?? settings.container}`, { create: true }) : undefined;
        const requestStarted = performance.now();
        const value = await exportManager.start(selected as unknown as Parameters<typeof exportManager.start>[0], { ...settings, ...overrides }, '', handle);
        const requestToBlobMs = performance.now() - requestStarted;
        const content = handle ? await handle.getFile() : value.blob;
        const encoded = await new Promise<string>((resolve, reject) => { const reader = new FileReader(); reader.onload = () => resolve((reader.result as string).split(',')[1]); reader.onerror = reject; reader.readAsDataURL(content); });
        const { blob, ...metadata } = value; result = { ...metadata, bytes: content.size, requestToBlobMs, encoded };
        let browserDecode: BrowserDecodeResult | undefined;
        if (!overrides.skipBrowserDecode) {
          browserDecode = await verifyBrowserDecode(content, Boolean(overrides.hud));
        }
        if (handle) await directory!.removeEntry(handle.name);
        result = { ...metadata, bytes: content.size, requestToBlobMs, browserDecode, encoded }; done = true;
      };
      void start().catch((reason) => { error = String(reason); done = true; });
    },
    snapshot() { return { done, error, telemetry: exportManager.state.telemetry, visibility, history }; },
    result() { return result; },
    verifyDecode(source: Blob | string, hud = false) { return verifyBrowserDecode(source, hud); },
    cancel() { exportManager.cancel(); },
    loseDevice() { exportManager.loseDevice(); },
    async spools() { const root=await navigator.storage.getDirectory(), names=[]; for await(const [name] of root as unknown as AsyncIterable<[string,FileSystemHandle]>) if(name.startsWith('sono-export-'))names.push(name);return names; }
  };
}
globals.exportTest = setup();
