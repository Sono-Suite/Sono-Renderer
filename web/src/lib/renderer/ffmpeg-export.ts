import { FFmpeg } from '@ffmpeg/ffmpeg';
import ffmpegWorkerUrl from './ffmpeg-loader.worker.ts?worker&url';
import type { ExportPhase, ExportStageUpdate, FFmpegInitializationEvent } from './export-types';
import { retryTransientNetworkError } from './transient-fetch';
import { DEFAULT_FFMPEG_INPUT_LIMIT_MIB, checkFfmpegInputBudget } from './ffmpeg-input-budget';

const FFMPEG_INITIALIZATION_TIMEOUT_MS = 90_000;
const FFMPEG_PREFLIGHT_TIMEOUT_MS = 10_000;

/** Fast preflight check so a missing or blocked 32 MB FFmpeg WASM asset fails before rendering. */
export async function preflightFfmpeg(base: string, signal: AbortSignal, progress: (update: ExportStageUpdate) => void): Promise<void> {
  signal.throwIfAborted();
  const started = performance.now();
  const coreURL = new URL(`${base}/ffmpeg/ffmpeg-core.js`, self.location.origin).href;
  const wasmURL = new URL(`${base}/ffmpeg/ffmpeg-core.wasm`, self.location.origin).href;
  const classWorkerURL = new URL(ffmpegWorkerUrl, self.location.origin).href;
  const report = (stage: string, values: Omit<FFmpegInitializationEvent, 'stage' | 'elapsedMs'> = {}) => {
    const event: FFmpegInitializationEvent = { stage, elapsedMs: performance.now() - started, workerUrl: classWorkerURL, ...values };
    progress({ phase: 'preparation', message: `FFmpeg preflight: ${stage}.`, ffmpegStatus: stage, ffmpegInitializationEvent: event });
  };
  const timeoutController = new AbortController();
  const onAbort = () => timeoutController.abort(signal.reason);
  signal.addEventListener('abort', onAbort, { once: true });
  const timer = setTimeout(() => timeoutController.abort(new Error(`FFmpeg preflight timed out after ${FFMPEG_PREFLIGHT_TIMEOUT_MS / 1000} seconds. Check that the 32 MB ffmpeg-core.wasm asset is reachable before rendering.`)), FFMPEG_PREFLIGHT_TIMEOUT_MS);
  try {
    await probeFfmpegAsset(coreURL, 'core JavaScript', timeoutController.signal, report);
    await probeFfmpegAsset(wasmURL, 'WASM module', timeoutController.signal, report);
  } catch (error) {
    if (signal.aborted) throw signal.reason ?? error;
    throw error;
  } finally {
    clearTimeout(timer);
    signal.removeEventListener('abort', onAbort);
  }
}

function traceWorkerInitialization(started: number, progress: (update: ExportStageUpdate) => void, workerUrl?: string) {
  let latestStage = 'worker-creation-requested';
  let workerFailureReject: (error: Error) => void = () => {};
  const workerFailure = new Promise<never>((_resolve, reject) => { workerFailureReject = reject; });
  const report = (stage: string, values: Omit<FFmpegInitializationEvent, 'stage' | 'elapsedMs'> = {}) => {
    latestStage = stage;
    const event: FFmpegInitializationEvent = { stage, elapsedMs: performance.now() - started, ...(workerUrl ? { workerUrl } : {}), ...values };
    progress({ phase: 'preparation', message: `FFmpeg initialization: ${stage}.`, ffmpegStatus: stage, ffmpegInitializationEvent: event });
  };
  const NativeWorker = globalThis.Worker;
  class InstrumentedWorker extends NativeWorker {
    constructor(scriptURL: string | URL, options?: WorkerOptions) {
      super(scriptURL, options);
      const resolvedUrl = String(scriptURL);
      report('worker-created', { workerUrl: resolvedUrl, detail: `type=${options?.type ?? 'classic'}` });
      this.addEventListener('error', (event) => {
        const error = event as ErrorEvent;
        const message = `FFmpeg worker failed to load or execute at ${resolvedUrl}${error.message ? `: ${error.message}` : ''}. Check the worker URL, JavaScript MIME type, Content Security Policy, and Vite dependency optimizer.`;
        report('worker-error', { workerUrl: resolvedUrl, error: message });
        workerFailureReject(new Error(message));
      });
      this.addEventListener('messageerror', () => {
        const message = `Firefox could not deserialize a message from the FFmpeg worker at ${resolvedUrl}.`;
        report('worker-message-error', { workerUrl: resolvedUrl, error: message });
        workerFailureReject(new Error(message));
      });
      this.addEventListener('message', (event) => {
        const message = (event as MessageEvent<{ id?: number; type?: string; data?: string | { message?: string } }>).data;
        if (message?.type === 'LOAD') report('ffmpeg-load-response', { workerUrl: resolvedUrl, detail: 'The FFmpeg worker replied after core initialization.' });
        else if (message?.type === 'ERROR') {
          const error = typeof message.data === 'string' ? message.data : message.data?.message ?? 'FFmpeg worker reported an initialization error.';
          report('ffmpeg-worker-error-message', { workerUrl: resolvedUrl, error });
          workerFailureReject(new Error(error));
        }
        else if (message?.type === 'LOG' && typeof message.data !== 'string' && message.data?.message?.startsWith('SONO_FFMPEG_INIT:')) {
          try {
            const diagnostic = JSON.parse(message.data.message.slice('SONO_FFMPEG_INIT:'.length)) as { stage: string; url?: string; status?: number; contentType?: string; error?: string; detail?: string };
            report(diagnostic.stage, { workerUrl: resolvedUrl, ...diagnostic });
          } catch (error) { report('worker-diagnostic-parse-error', { workerUrl: resolvedUrl, error: String(error) }); }
        }
      });
    }
  }
  globalThis.Worker = InstrumentedWorker;
  return { report, workerFailure, restore: () => { globalThis.Worker = NativeWorker; }, get latestStage() { return latestStage; } };
}

async function probeFfmpegAsset(url: string, assetName: string, signal: AbortSignal, report: (stage: string, values?: Omit<FFmpegInitializationEvent, 'stage' | 'elapsedMs'>) => void) {
  const stage = assetName === 'core JavaScript' ? 'core-js-head-request' : 'wasm-head-request';
  report(stage, { url });
  const started = performance.now();
  let response: Response;
  try {
    // A transient transport failure (a reused keep-alive socket closed by the server) is retried before the export is failed.
    response = await retryTransientNetworkError(() => fetch(url, { method: 'HEAD', cache: 'no-store', signal }), {
      signal,
      onRetry: (attempt, error) => report(`${stage}-retry`, { url, error: `attempt ${attempt} failed: ${String(error)}` })
    });
  }
  catch (error) {
    const message = `Cannot reach the local FFmpeg ${assetName} asset at ${url}: ${String(error)}`;
    report(`${stage}-failed`, { url, error: message });
    throw new Error(message);
  }
  report(assetName === 'core JavaScript' ? 'core-js-head-response' : 'wasm-head-response', {
    url, status: response.status, contentType: response.headers.get('content-type') ?? undefined,
    detail: `${(performance.now() - started).toFixed(1)} ms; content length ${response.headers.get('content-length') ?? 'unknown'}`
  });
  if (!response.ok) throw new Error(`FFmpeg ${assetName} returned HTTP ${response.status} at ${url}. Check the static asset path and deployment base.`);
}

/** Optional compatibility operation on compressed input, never the default render path. */
export async function ffmpegExport(input: Blob, base: string, mode: 'ffmpeg-remux' | 'ffmpeg-software' | 'ffmpeg-audio', container: 'mp4' | 'webm', duration: number, crf: number, audioBitrate: number, signal: AbortSignal, progress: (update: ExportStageUpdate) => void, originalVideoConfig?: VideoDecoderConfig, audioPcm?: Blob, audioSampleFrames?: number, verification?: { frames: number; fps: number }, ffmpegInputLimitMiB = DEFAULT_FFMPEG_INPUT_LIMIT_MIB, estimatedOutputBytes = input.size) {
  const budget = checkFfmpegInputBudget(input.size, audioPcm?.size ?? 0, estimatedOutputBytes, ffmpegInputLimitMiB);
  const ffmpeg = new FFmpeg();
  const logs: string[] = [];
  let ffmpegWasmBytes = 0;
  ffmpeg.on('log', ({ message }) => {
    const memory = /^SONO_FFMPEG_WASM_BYTES=(\d+)$/.exec(message);
    if (memory) { ffmpegWasmBytes = Number(memory[1]); progress({ phase: mode === 'ffmpeg-remux' ? 'muxing' : mode === 'ffmpeg-software' ? 'video-encoding' : 'audio-encoding', message: 'FFmpeg is processing the output.', ffmpegWasmBytes, ffmpegStatus: 'running' }); }
    else if (logs.length < 20000) logs.push(message);
  });
  ffmpeg.on('progress', ({ time, progress: fraction }) => progress({
    phase: mode === 'ffmpeg-remux' ? 'muxing' : mode === 'ffmpeg-software' ? 'video-encoding' : 'audio-encoding',
    message: mode === 'ffmpeg-audio' ? 'Encoding AAC and muxing H.264 by stream copy.' : mode === 'ffmpeg-software' ? 'Encoding H.264/AAC in FFmpeg/WASM.' : 'Copying compressed streams into MP4.',
    phaseProgress: Number.isFinite(fraction) ? Math.max(0, Math.min(1, fraction)) : null,
    ffmpegProgressSeconds: time / 1e6, ffmpegStatus: 'running', ffmpegWasmBytes
  }));
  const cancel = () => ffmpeg.terminate();
  signal.addEventListener('abort', cancel, { once: true });
  const started = performance.now();
  try {
    signal.throwIfAborted();
    const coreURL = new URL(`${base}/ffmpeg/ffmpeg-core.js`, self.location.origin).href;
    const wasmURL = new URL(`${base}/ffmpeg/ffmpeg-core.wasm`, self.location.origin).href;
    const classWorkerURL = new URL(ffmpegWorkerUrl, self.location.origin).href;
    const workerTrace = traceWorkerInitialization(started, progress);
    workerTrace.report('ffmpeg-assets-resolved', { url: coreURL, detail: `WASM asset: ${wasmURL}; worker module: ${classWorkerURL}` });
    try {
      await probeFfmpegAsset(coreURL, 'core JavaScript', signal, workerTrace.report);
      await probeFfmpegAsset(wasmURL, 'WASM module', signal, workerTrace.report);
      workerTrace.report('worker-creation-requested', { workerUrl: classWorkerURL, detail: 'Creating the dedicated FFmpeg module worker.' });
      workerTrace.report('ffmpeg-core-load-requested', { url: coreURL, workerUrl: classWorkerURL });
      let loadTimeout: ReturnType<typeof setTimeout> | undefined;
      const timeout = new Promise<never>((_resolve, reject) => {
        loadTimeout = setTimeout(() => reject(new Error(`FFmpeg initialization exceeded ${FFMPEG_INITIALIZATION_TIMEOUT_MS / 1000} seconds during “${workerTrace.latestStage}”. The job is stopped. Worker: ${classWorkerURL}; core: ${coreURL}; WASM: ${wasmURL}. Check local asset requests and worker/CSP configuration.`)), FFMPEG_INITIALIZATION_TIMEOUT_MS);
      });
      try {
        await Promise.race([
          ffmpeg.load({ classWorkerURL, coreURL, wasmURL }, { signal }),
          workerTrace.workerFailure,
          timeout
        ]);
      } finally { if (loadTimeout) clearTimeout(loadTimeout); }
    } catch (error) {
      const message = String(error);
      if (!signal.aborted) workerTrace.report('ffmpeg-initialization-failed', { url: coreURL, workerUrl: classWorkerURL, error: message });
      throw error;
    } finally { workerTrace.restore(); }
    progress({ phase: 'preparation', message: 'FFmpeg core ready; checking available codecs.', ffmpegStatus: 'probing codecs', ffmpegWasmBytes });
    await ffmpeg.exec(['-version']);
    const version = logs.join('\n'); logs.length = 0;
    await ffmpeg.exec(['-encoders']);
    const encoders = logs.join('\n'); logs.length = 0;
    if (mode === 'ffmpeg-software' && (!/\blibx264\b/.test(encoders) || !/\baac\b/.test(encoders))) throw new Error('Bundled FFmpeg does not expose the required libx264/AAC encoders.');
    if (mode === 'ffmpeg-audio' && (!audioPcm || !/\baac\b/.test(encoders))) throw new Error('AAC compatibility requires PCM input and the bundled AAC encoder.');
    if (mode === 'ffmpeg-software' && container !== 'mp4') throw new Error('The tested FFmpeg software compatibility path targets H.264/AAC MP4. Use direct WebM export.');
    progress({ phase: 'preparation', message: `Copying ${((input.size + (audioPcm?.size ?? 0)) / 1048576).toFixed(1)} MiB into FFmpeg MEMFS; projected compatibility working set ${(budget.estimatedWorkingSetBytes / 1048576).toFixed(0)} MiB.`, ffmpegStatus: 'copying inputs', ffmpegInputBytes: input.size + (audioPcm?.size ?? 0), ffmpegWasmBytes, ffmpegEstimatedWorkingSetBytes: budget.estimatedWorkingSetBytes });
    await ffmpeg.writeFile('input', new Uint8Array(await input.arrayBuffer()));
    if (audioPcm) await ffmpeg.writeFile('audio.f32', new Uint8Array(await audioPcm.arrayBuffer()));
    signal.throwIfAborted();
    const inputs = ['-i', 'input', ...(audioPcm ? ['-f', 'f32le', '-ar', '48000', '-ac', '2', '-i', 'audio.f32'] : [])];
    const args = mode === 'ffmpeg-remux' ? ['-c', 'copy'] : mode === 'ffmpeg-audio' ? ['-map','0:v:0','-map','1:a:0','-c:v','copy','-af','asetpts=PTS-STARTPTS','-c:a','aac','-b:a',String(audioBitrate)] : ['-c:v', 'libx264', '-preset', 'ultrafast', '-crf', String(crf), '-pix_fmt', 'yuv420p', '-vsync', '0', '-af', 'asetpts=PTS-STARTPTS', '-c:a', 'aac', '-b:a', String(audioBitrate)];
    const processingPhase: ExportPhase = mode === 'ffmpeg-remux' ? 'muxing' : mode === 'ffmpeg-software' ? 'video-encoding' : 'audio-encoding';
    progress({ phase: processingPhase, message: mode === 'ffmpeg-audio' ? 'FFmpeg AAC encode with H.264 stream-copy mux; waiting for encoder progress.' : mode === 'ffmpeg-software' ? 'FFmpeg software video/audio encode and mux.' : 'Copying streams through FFmpeg.', phaseProgress: 0, ffmpegStatus: 'executing', ffmpegWasmBytes });
    const exit = await ffmpeg.exec([...inputs, ...args, '-t', String(audioSampleFrames ? audioSampleFrames / 48000 : duration), ...(container === 'mp4' ? ['-movflags', '+faststart'] : []), '-y', `output.${container}`]);
    if (exit !== 0) throw new Error(`FFmpeg failed (${exit}): ${logs.slice(-12).join('\n')}`);
    progress({ phase: 'muxing', message: 'FFmpeg output is complete; reading the muxed container.', phaseProgress: 1, ffmpegStatus: 'reading output', ffmpegWasmBytes });
    const bytes = await ffmpeg.readFile(`output.${container}`);
    if (!(bytes instanceof Uint8Array)) throw new Error('FFmpeg returned no binary output.');
    progress({ phase: 'finalization', message: 'Validating FFmpeg output and rebuilding MP4 timing metadata without re-encoding.', phaseProgress: 0, ffmpegStatus: 'normalizing timestamps', ffmpegOutputBytes: bytes.byteLength, ffmpegWasmBytes });
    let blob = new Blob([bytes as BlobPart], { type: `video/${container}` });
    if (container === 'mp4') blob = await normalizeMp4Presentation(blob, duration, signal, originalVideoConfig?.colorSpace, audioSampleFrames, verification, (copiedFrames) => progress({ phase: 'finalization', message: `Copying H.264 packets into the presentation-timed MP4 (${copiedFrames}/${verification?.frames ?? '?' } frames).`, phaseProgress: verification ? copiedFrames / verification.frames : null, ffmpegStatus: 'finalizing MP4', ffmpegOutputBytes: bytes.byteLength, ffmpegWasmBytes }));
    progress({ phase: 'finalization', message: 'Final MP4 container is ready.', phaseProgress: 1, ffmpegStatus: 'output ready', ffmpegOutputBytes: blob.size, ffmpegWasmBytes });
    return { blob, evidence: { version, encoders, arguments: [...inputs, ...args], processingLog: logs.slice(-100).join('\n'), videoCopied: mode !== 'ffmpeg-software', videoColorSpace: originalVideoConfig?.colorSpace, elapsedMs: performance.now() - started } };
  } finally {
    signal.removeEventListener('abort', cancel);
    ffmpeg.terminate(); // releases WASM heap and MEMFS, including interrupted jobs
  }
}

/** FFmpeg 5.1 rounds a copied last AAC sample to its full coded block. Preserve
 * the selected presentation boundary by copying packets into explicit durations.
 * No codec is run in this pass; AAC's physical padded block remains decodable. */
async function normalizeMp4Presentation(blob: Blob, duration: number, signal: AbortSignal, colorSpace?: VideoColorSpaceInit, audioSampleFrames?: number, verification?: { frames: number; fps: number }, onCopied?: (frames: number) => void): Promise<Blob> {
  const { Input, BlobSource, ALL_FORMATS, Output, Mp4OutputFormat, BufferTarget, EncodedVideoPacketSource, EncodedAudioPacketSource, EncodedPacketSink } = await import('mediabunny');
  const input = new Input({ source: new BlobSource(blob), formats: ALL_FORMATS });
  // Final edit-list duration must be known when preserving FFmpeg AAC priming.
  // The selected input ceiling is configurable; the preflight working-set
  // budget accounts for MEMFS, output readback, and this second MP4 container.
  const target = new BufferTarget(), output = new Output({ format: new Mp4OutputFormat({ fastStart: 'in-memory' }), target });
  try {
    const video = await input.getPrimaryVideoTrack(), audio = await input.getPrimaryAudioTrack();
    if (!video || video.codec !== 'avc' || (audio && audio.codec !== 'aac')) throw new Error('FFmpeg produced incompatible MP4 tracks.');
    const videoSource = new EncodedVideoPacketSource('avc'); output.addVideoTrack(videoSource, verification ? { frameRate: verification.fps } : {});
    const audioSource = audio ? new EncodedAudioPacketSource('aac') : undefined; if (audioSource) output.addAudioTrack(audioSource);
    await output.start();
    const copyVideo = async () => { let count=0;const decoderConfig = { ...(await video.getDecoderConfig())!, ...(colorSpace ? { colorSpace } : {}) }; for await (const packet of new EncodedPacketSink(video).packets()) { signal.throwIfAborted(); if (packet.timestamp >= duration) break; await videoSource.add(packet.clone({ duration: Math.min(packet.duration, duration - packet.timestamp) }), { decoderConfig });count++; if(count%30===0)onCopied?.(count); } videoSource.close();onCopied?.(count);if(verification&&count!==verification.frames)throw new Error(`FFmpeg returned ${count}/${verification.frames} frames; output rejected.`); };
    const copyAudio = async () => { if (!audio || !audioSource) return; const audioEnd=audioSampleFrames ? audioSampleFrames/48000 : duration;const decoderConfig = (await audio.getDecoderConfig())!; for await (const packet of new EncodedPacketSink(audio).packets()) { signal.throwIfAborted(); if (packet.timestamp >= audioEnd) break; await audioSource.add(packet.clone({ duration: Math.min(packet.duration, audioEnd - packet.timestamp) }), { decoderConfig }); } audioSource.close(); };
    await Promise.all([copyVideo(), copyAudio()]); await output.finalize();
    return new Blob([target.buffer!], { type: 'video/mp4' });
  } finally { if (output.state !== 'finalized') await output.cancel().catch(() => {}); input.dispose(); }
}
