import { RendererWorkerClient, type FrameAudioEvents, type RenderedPixels } from './client';
import { exportTimeline, waitForEncodeQueue } from './offline-export';
import { effectiveIntroFrames, effectiveResultsFrames, type ChartPresentationConfig } from './chart-presentation';
import { buildAudioPlan, mixAudioBlock, type PcmClip } from './offline-audio';
import { WebMMuxer, StreamingWebMMuxer } from './webm';
import { PcmSpool } from './pcm-spool';
import type { AudioSpeedMode, ExportFiles, ExportPhase, ExportResult, ExportSettings, ExportStageUpdate, ExportTelemetry } from './export-types';
import { resolveHardwareAccelerationPreference } from './export-types.ts';
import { PJSEKAI_BACKGROUND_DEFAULT_VERSION } from './pjsekai-background.ts';
import { defaultReplayTouchOverlayConfig } from './replay-touch';
import { frameRenderEtaSeconds, watchdogDiagnostic, workflowStepCount } from './export-progress';
import { DEFAULT_FFMPEG_INPUT_LIMIT_MIB, checkFfmpegInputBudget } from './ffmpeg-input-budget';
import { mapWithConcurrency } from './concurrency';
import { probeVideoEncoderConfig } from './video-codec-probe';
import { loadWatermarkFontFace } from './watermark-typography';
import { watermarkRuntimeConfigJson, watermarkRuntimeIsDefault, type WatermarkRuntimeSettings } from './components/watermark-runtime';
import { buildExportStageRecord, createExportStageAccumulator } from './export-stage-record';

type Decode = (bytes: ArrayBuffer) => Promise<PcmClip>;
/** Export settings plus the optional watermark text/size controls from the browser page. */
export type WorkerExportSettings = ExportSettings & { watermarkConfig?: WatermarkRuntimeSettings };

function chartStageCounts(settings: ExportSettings): { introFrames: number; resultsFrames: number } {
  if (!settings.chartPresentationJson) return { introFrames: 0, resultsFrames: 0 };
  const config = JSON.parse(settings.chartPresentationJson) as ChartPresentationConfig;
  return {
    introFrames: effectiveIntroFrames(config, settings.fps, settings.entireChart),
    resultsFrames: effectiveResultsFrames(config, settings.fps, settings.entireChart),
  };
}
export async function runWorkerExport(files: ExportFiles, settings: WorkerExportSettings, base: string, signal: AbortSignal, decode: Decode, progress: (value: ExportTelemetry) => void, expose: (client: RendererWorkerClient) => void, fileHandle?: FileSystemFileHandle, shared?: RendererWorkerClient): Promise<ExportResult> {
  const started = performance.now();
  const stageTimes = createExportStageAccumulator();
  const environment = { userAgent: globalThis.navigator?.userAgent, hardwareConcurrency: globalThis.navigator?.hardwareConcurrency, deviceMemoryGiB: (globalThis.navigator as { deviceMemory?: number } | undefined)?.deviceMemory };
  const telemetry: ExportTelemetry = { phase: 'preparation', frames: 0, totalFrames: 0, chartTime: 0, frameProgress: 0, workflowStep: 1, workflowSteps: 7, phaseProgress: null, phaseElapsedMs: 0, lastProgressElapsedMs: 0, phaseTimingsMs: {}, elapsedMs: 0, throughput: 0, etaSeconds: null, workerStatus: 'running', outputBytes: 0, diagnostics: { watchdogWarnings: 0 }, evaluationMs: 0, rasterMs: 0, encodingMs: 0 };
  let lastProgress = 0;
  let phaseStarted = started, lastPhaseProgress = started, renderStarted = started, lastFrameCount = 0, lastTimingAt = started, lastPhaseRevision = 0, sentPhaseRevision = -1, phaseTransitions = 0;
  const emit = (phase: ExportPhase, message?: string, force = false, update?: ExportStageUpdate) => {
    const now = performance.now(), previousPhase = telemetry.phase;
    telemetry.phaseTimingsMs[previousPhase] = (telemetry.phaseTimingsMs[previousPhase] ?? 0) + now - lastTimingAt; lastTimingAt = now;
    if (phase !== previousPhase) { phaseStarted = now; lastPhaseProgress = now; phaseTransitions++; telemetry.workflowStep = Math.min(telemetry.workflowSteps, phaseTransitions + 1); telemetry.diagnostics.watchdogWarnings = 0; telemetry.phaseProgress = null; if(phase==='rendering')renderStarted=now; }
    telemetry.phase = phase; telemetry.message = message ?? update?.message ?? telemetry.message;
    if (update?.phaseProgress !== undefined) telemetry.phaseProgress = update.phaseProgress;
    if (update?.ffmpegStatus !== undefined) telemetry.diagnostics.ffmpegStatus = update.ffmpegStatus;
    if (update?.ffmpegProgressSeconds !== undefined) telemetry.diagnostics.ffmpegProgressSeconds = update.ffmpegProgressSeconds;
    if (update?.ffmpegInputBytes !== undefined) telemetry.diagnostics.ffmpegInputBytes = update.ffmpegInputBytes;
    if (update?.ffmpegOutputBytes !== undefined) telemetry.diagnostics.ffmpegOutputBytes = update.ffmpegOutputBytes;
    if (update?.ffmpegWasmBytes !== undefined) telemetry.diagnostics.ffmpegWasmBytes = update.ffmpegWasmBytes;
    if (update?.ffmpegEstimatedWorkingSetBytes !== undefined) telemetry.diagnostics.ffmpegEstimatedWorkingSetBytes = update.ffmpegEstimatedWorkingSetBytes;
    if (update?.ffmpegInitializationEvent) {
      const event = update.ffmpegInitializationEvent;
      telemetry.diagnostics.ffmpegInitializationStage = event.stage;
      telemetry.diagnostics.ffmpegInitializationElapsedMs = event.elapsedMs;
      if (event.workerUrl) telemetry.diagnostics.ffmpegWorkerUrl = event.workerUrl;
      if (event.url && event.stage.startsWith('core-js')) telemetry.diagnostics.ffmpegCoreUrl = event.url;
      if (event.url && event.stage.startsWith('wasm-')) telemetry.diagnostics.ffmpegWasmUrl = event.url;
      if (event.error) telemetry.diagnostics.ffmpegInitializationError = event.error;
      telemetry.diagnostics.ffmpegInitializationTrace = [...(telemetry.diagnostics.ffmpegInitializationTrace ?? []).slice(-23), event];
    }
    telemetry.elapsedMs = now - started; telemetry.phaseElapsedMs = now - phaseStarted; telemetry.lastProgressElapsedMs = lastPhaseProgress - started;
    telemetry.frameProgress = telemetry.totalFrames ? Math.min(1, telemetry.frames / telemetry.totalFrames) : 0;
    if(telemetry.frames!==lastFrameCount){lastPhaseProgress=now;lastFrameCount=telemetry.frames;telemetry.workerStatus='running';}
    const renderElapsed = Math.max(1, now - renderStarted);
    telemetry.throughput = telemetry.frames ? Math.round(telemetry.frames * 1000 / renderElapsed * 10) / 10 : 0;
    telemetry.etaSeconds = frameRenderEtaSeconds(phase,telemetry.frames,telemetry.totalFrames,telemetry.throughput);
    if (phase !== previousPhase || (update && (update.phaseProgress !== undefined || update.ffmpegWasmBytes !== undefined || update.ffmpegProgressSeconds !== undefined || update.ffmpegStatus !== undefined || update.ffmpegInitializationEvent !== undefined))) { lastPhaseProgress = now; telemetry.workerStatus='running'; lastPhaseRevision++; }
    if (force || now - lastProgress > 200 || sentPhaseRevision !== lastPhaseRevision) { progress({ ...telemetry, diagnostics: { ...telemetry.diagnostics } }); lastProgress = now; sentPhaseRevision = lastPhaseRevision; }
  };
  const watchdog = setInterval(() => {
    const now = performance.now(); telemetry.elapsedMs = now - started; telemetry.phaseElapsedMs = now - phaseStarted;
    telemetry.lastProgressElapsedMs=lastPhaseProgress-started;
    const diagnostic=watchdogDiagnostic(now-lastPhaseProgress,telemetry.diagnostics.watchdogWarnings);
    if(diagnostic){telemetry.diagnostics.watchdogWarnings=diagnostic.warningCount;telemetry.workerStatus=diagnostic.workerStatus;telemetry.message=diagnostic.message;}
    telemetry.phaseTimingsMs[telemetry.phase] = (telemetry.phaseTimingsMs[telemetry.phase] ?? 0) + now - lastTimingAt; lastTimingAt = now;
    if (now - lastProgress > 1000) { progress({ ...telemetry, phaseTimingsMs:{...telemetry.phaseTimingsMs}, diagnostics: { ...telemetry.diagnostics } }); lastProgress = now; }
  }, 1000);
  // `shared` is the preview's own session, which already holds `files`.
  const client = shared ?? new RendererWorkerClient(base);
  client.backend = settings.backend;
  client.diagnostics = settings.compiledFastPath === false;
  expose(client);
  // Timing wrappers: performance.now() deltas only; they never change ordering or values written.
  const timedMux = async (write: () => Promise<void>) => { const begun = performance.now(); try { await write(); } finally { stageTimes.muxMs += performance.now() - begun; } };
  const timedMuxSync = (write: () => void) => { const begun = performance.now(); try { write(); } finally { stageTimes.muxMs += performance.now() - begun; } };
  const cancel = () => client.cancelPending(); signal.addEventListener('abort', cancel);
  const warnings: string[] = [];
  let video: VideoEncoder | undefined, audio: AudioEncoder | undefined;
  let output: import('mediabunny').Output | undefined;
  let writable: FileSystemWritableFileStream | undefined;
  let spool: StreamingWebMMuxer | undefined;
  let pcmSpool: PcmSpool | undefined;
  let failure: unknown;
  const check = () => { signal.throwIfAborted(); if (failure) throw failure; };
  const decodeBounded = async (bytes: ArrayBuffer) => {
    check(); const clip = await decode(bytes); decodedBytes += clip.channels.reduce((sum, channel) => sum + channel.byteLength, 0);
    if (decodedBytes > 128 * 1024 * 1024) throw new Error('Decoded audio exceeds 128 MiB. Choose a shorter/local compressed source or disable audio.');
    return clip;
  };
  let decodedBytes = 0;
  try {
    await client.ready;
    if (shared) {
      // The files are already loaded. Start from the same clean playback state as a new session.
      await client.reset();
    } else {
      if (files.nextSekaiSkin) await client.loadNextSekaiSkin(files.nextSekaiSkin);
      const activeResources = files.resources ?? files.nextSekaiDefaults;
      if (!activeResources) throw new Error('No resource archive or bundled Next SEKAI defaults file was provided.');
      await client.loadEngine(files.engine); await client.loadLevel(files.level); const bundledNextSekai = files.nextSekaiDefaults && files.nextSekaiEngine ? { defaults: files.nextSekaiDefaults, engine: files.nextSekaiEngine } : undefined;
      await client.loadResources(activeResources, files.skinName ?? '', files.resourceSelection ?? undefined, bundledNextSekai);
      if (files.pjsekaiBackground) await client.setPjsekaiBackground(files.pjsekaiBackground, files.pjsekaiBackgroundVersion ?? PJSEKAI_BACKGROUND_DEFAULT_VERSION);
    }
    await client.setEngineOptionOverrides(settings.options);
    const watermarkEnabled = settings.watermark ?? true;
    if (watermarkEnabled) {
      await loadWatermarkFontFace();
    }
    await client.setWatermarkEnabled(watermarkEnabled);
    if (settings.watermarkConfig) {
      const watermarkConfig = { ...settings.watermarkConfig, enabled: watermarkEnabled };
      if (await client.watermarkConfigSupported()) {
        const moving = watermarkConfig.moving;
        // Moving text needs the Noto Sans JP font on wasm; an image layer needs its PNG in the renderer.
        if (watermarkEnabled && watermarkConfig.movingEnabled && moving?.contentKind !== 'image') await client.ensureChartFont();
        if (watermarkEnabled && watermarkConfig.movingEnabled && moving?.contentKind === 'image' && moving.imageLoaded && moving.imageAssetId && moving.imageBytes) {
          await client.insertWatermarkAsset(moving.imageAssetId, moving.imageBytes);
        }
        await client.setWatermarkConfigJson(watermarkRuntimeConfigJson(watermarkConfig));
      } else if (!watermarkRuntimeIsDefault(watermarkConfig)) {
        warnings.push('Watermark text and size settings were not applied: this renderer build predates them. Rebuild the renderer WASM, then export again.');
      }
    }
    if (files.presentation) { if (!shared) await client.loadPresentation(files.presentation); await client.setPresentationOptions(settings.hud, settings.animateScore, settings.presentationDuration, settings.hudRenderMode === 'fast'); }
    if (settings.chartPresentationJson) await client.setChartPresentationJson(settings.chartPresentationJson);
    if (settings.mvEnabled) {
      const source = files.mv ?? files.mvUrl;
      if (!source) throw new Error('MV is enabled, but no local MV file or remote MV URL is selected.');
      emit('preparation', 'Opening the MV source with the browser video decoder.', true);
      await client.loadMv(source);
    }
    const bgmOffset = await client.bgmOffsetSeconds();
    await client.setMvOptions(settings.mvEnabled, settings.mvBrightness, settings.mvEnabled && settings.mvFollowRuntimeBackground, bgmOffset);
    // Replay touches are composited only when explicitly enabled; otherwise no replay file is read and output is unchanged.
    if (settings.replayTouchOverlay) {
      if (!files.replayTouches) throw new Error('Replay touch overlay is enabled, but no replay file was selected.');
      const track = await client.loadReplayTouchFile(files.replayTouches);
      client.setReplayTouchConfig({ ...defaultReplayTouchOverlayConfig(), enabled: true });
      client.setReplayTouchTrack(track);
    } else {
      // Detach any track left by an earlier preview so the export output stays unchanged.
      client.setReplayTouchTrack(null);
    }
    emit('preparation', 'Decoding local audio without an audio playback context.', true);
    const clips = new Map<number, PcmClip>(), names = new Map<string, PcmClip>();
    const bgmPromise = (settings.audio || settings.entireChart) && files.bgm
      ? files.bgm.arrayBuffer().then((bytes) => decodeBounded(bytes))
      : Promise.resolve(undefined);
    const sfxPromise = (async () => {
      if (!(settings.audio && settings.sfxVolume > 0)) return;
      const availableBindings = (await client.effectClipBindings()).filter((binding) => binding.available);
      const uniqueNames: string[] = [];
      const seenNames = new Set<string>();
      for (const binding of availableBindings) {
        if (!seenNames.has(binding.name)) {
          seenNames.add(binding.name);
          uniqueNames.push(binding.name);
        }
      }
      const decoded = await mapWithConcurrency(
        uniqueNames,
        4,
        async (name): Promise<{ name: string; clip?: PcmClip; error?: unknown }> => {
          try {
            check();
            const clip = await decodeBounded(await client.effectClipBytes(name));
            return { name, clip };
          } catch (error) {
            check();
            return { name, error };
          }
        },
        signal,
      );
      for (const entry of decoded) {
        if (entry.clip) names.set(entry.name, entry.clip);
        else if (entry.error !== undefined) warnings.push(`Cannot decode Watch sound ${entry.name}: ${String(entry.error)}`);
      }
      for (const binding of availableBindings) {
        const clip = names.get(binding.name);
        if (clip) clips.set(binding.id, clip);
      }
    })();
    const [bgm] = await Promise.all([bgmPromise, sfxPromise]);
    const leadIn = settings.entireChart ? settings.leadIn : 0;
    if (!Number.isFinite(leadIn) || leadIn < 0 || leadIn > 30 || !Number.isFinite(settings.tail) || settings.tail < 0 || settings.tail > 30) throw new Error('Lead-in and ending tail must be between 0 and 30 seconds.');
    let end = settings.end, policy = 'Explicit manual end; engine completion is not inferred.';
    if (settings.entireChart) {
      emit('preparation', 'Checking actual Watch schedules and spawn clock.', true);
      const evidence = await client.chartEndEvidence(settings.width, settings.height);
      const voices = buildAudioPlan([evidence.audio], clips, settings.sfxVolume, bgm, bgmOffset, settings.bgmVolume);
      if (voices.some((voice) => !Number.isFinite(voice.end))) throw new Error('Chart end is indeterminate: an audible loop has no proven stop. Choose a manual end.');
      end = Math.max(evidence.scheduleEnd, ...voices.map((voice) => voice.end), 0) + settings.tail;
      if (end <= settings.tail || (!evidence.finiteEntities && !bgm)) throw new Error('Chart end is indeterminate. Choose a manual end.');
      policy = evidence.policy;
    }
    // Playback speed is the export rate: 1x keeps the frame-indexed path; any other speed renders each output frame at
    // its watch time (see the timed render below). Audio uses the same speed and audio speed mode as the native export.
    const playbackSpeed = settings.playbackSpeed ?? 1;
    const audioSpeedMode: AudioSpeedMode = settings.audioSpeedMode ?? 'preserve-pitch';
    const timedRender = playbackSpeed !== 1;
    const onAudioWarning = (message: string) => { if (!warnings.includes(message)) warnings.push(message); };
    const timeline = exportTimeline(settings.entireChart ? 0 : settings.start, end, settings.fps, leadIn, playbackSpeed);
    const leadFrames = timeline.leadFrames, total = timeline.outputCount;
    const duration = timeline.outputDuration, sampleFrames = Math.ceil(duration * 48000 - 1e-8);
    // Intro and results stages are optional and off by default. Native order: intro frames, chart frames, results frames.
    const { introFrames, resultsFrames } = chartStageCounts(settings);
    const outputCount = introFrames + total + resultsFrames;
    const outputDuration = outputCount / settings.fps, outputSamples = Math.ceil(outputDuration * 48000 - 1e-8);
    // Chart audio covers only the chart span; it starts after the intro and is followed by silence.
    const chartSamples = sampleFrames, introSamples = Math.ceil(introFrames * 48000 / settings.fps - 1e-8);
    if (outputCount > 120000) throw new Error('Lead-in plus export exceeds 120000 frames.');
    telemetry.totalFrames = outputCount;
    const withAudio = settings.audio && audioSpeedMode !== 'mute' && (!!bgm || clips.size > 0);
    const configuredFfmpegInputLimitMiB = settings.ffmpegInputLimitMiB ?? DEFAULT_FFMPEG_INPUT_LIMIT_MIB;
    const hasFfmpeg = settings.pipeline !== 'direct' && !(settings.pipeline === 'ffmpeg-audio' && !withAudio);
    telemetry.workflowSteps = workflowStepCount(hasFfmpeg,settings.pipeline,withAudio);
    if (!Number.isInteger(settings.width) || !Number.isInteger(settings.height) || settings.width < 2 || settings.height < 2 || settings.width > 4096 || settings.height > 4096 || settings.width * settings.height > 16777216) throw new Error('Output resolution must be 2–4096 per side and at most 16 MP.');
    if (!Number.isFinite(settings.bitrate) || settings.bitrate < 100000 || settings.bitrate > 100000000 || settings.audioBitrate < 32000 || settings.audioBitrate > 320000 || !Number.isInteger(settings.crf) || settings.crf < 0 || settings.crf > 51) throw new Error('Invalid encoding bitrate/CRF settings.');
    if (settings.container === 'mp4' && (settings.width % 2 || settings.height % 2)) throw new Error('H.264 compatibility export requires even dimensions.');
    const expectedBytes = outputDuration * (settings.bitrate + (withAudio ? settings.audioBitrate : 0)) / 8;
    const budget = settings.pipeline === 'direct' ? 512 * 1024 * 1024 : configuredFfmpegInputLimitMiB * 1024 * 1024;
    if (!fileHandle && expectedBytes > budget) throw new Error(`Estimated compressed output exceeds the ${settings.pipeline === 'direct' ? '512 MiB download' : `${configuredFfmpegInputLimitMiB} MiB configured FFmpeg input`} limit. Lower bitrate/resolution, shorten the interval, or use direct file streaming where available.`);
    if (typeof VideoEncoder === 'undefined') throw new Error('This worker has no WebCodecs VideoEncoder. The existing real-time recording fallback remains available.');
    const software = settings.pipeline === 'ffmpeg-software';
    const aacOnly = settings.pipeline === 'ffmpeg-audio';
    if (aacOnly && settings.container !== 'mp4') throw new Error('AAC compatibility is an MP4 path.');
    if (settings.pipeline !== 'direct') {
      checkFfmpegInputBudget(Math.ceil(expectedBytes), aacOnly && withAudio ? outputSamples * 8 : 0, Math.ceil(expectedBytes), configuredFfmpegInputLimitMiB);
    }
    const directMp4 = settings.container === 'mp4' && !software;
    if ((!software && directMp4 && settings.videoCodec !== 'avc') || (!directMp4 && settings.videoCodec === 'avc' && !software)) throw new Error('Choose H.264 for MP4 or VP8/VP9 for WebM.');
    const audioConfig: AudioEncoderConfig = { codec: directMp4 ? 'mp4a.40.2' : 'opus', numberOfChannels: 2, sampleRate: 48000, bitrate: settings.audioBitrate };
    if (hasFfmpeg) emit('preparation', 'Checking that FFmpeg WASM assets are reachable before rendering.', true);
    const ffmpegPreflightPromise = hasFfmpeg
      ? import('./ffmpeg-export').then(({ preflightFfmpeg }) => preflightFfmpeg(base, signal, (update) => emit(update.phase, update.message, false, update)))
      : Promise.resolve();
    const videoConfigPromise = probeVideoEncoderConfig({
      width: settings.width,
      height: settings.height,
      fps: settings.fps,
      bitrate: settings.bitrate,
      hardwareAcceleration: resolveHardwareAccelerationPreference(settings.hardwareAcceleration),
      directMp4,
      software,
      videoCodec: settings.videoCodec,
    });
    const audioSupportedPromise = withAudio && !aacOnly
      ? (typeof AudioEncoder === 'undefined' ? Promise.resolve(false) : AudioEncoder.isConfigSupported(audioConfig).then((result) => Boolean(result.supported)))
      : Promise.resolve(true);
    const bunnyPromise = directMp4 ? import('mediabunny') : Promise.resolve(undefined);
    const [, config, audioSupported, preloadedBunny] = await Promise.all([
      ffmpegPreflightPromise,
      videoConfigPromise,
      audioSupportedPromise,
      bunnyPromise,
    ]);
    if (!config) throw new Error('Selected WebCodecs encoder is unavailable. Choose WebM, or explicitly select the slower FFmpeg software MP4 path.');
    if (!audioSupported) throw new Error('Selected audio encoder is unavailable. Choose WebM/Opus or WebCodecs + FFmpeg AAC (video copy); AAC is not assumed.');
    if (withAudio && aacOnly) {
      pcmSpool = new PcmSpool(configuredFfmpegInputLimitMiB * 1024 * 1024); await pcmSpool.start(); telemetry.temporaryFile = pcmSpool.temporaryName;
      warnings.push('Audio compatibility encodes PCM to AAC in FFmpeg/WASM; H.264 video is copied without re-encoding.');
    }
    let videoWrite = Promise.resolve(), audioWrite = Promise.resolve(), pendingWrites = 0;
    let originalVideoConfig: VideoDecoderConfig | undefined;
    const encodedFrames = new Set<number>();
    let videoSource: import('mediabunny').EncodedVideoPacketSource | undefined, audioSource: import('mediabunny').EncodedAudioPacketSource | undefined;
    let target: import('mediabunny').BufferTarget | undefined;
    let bunny: typeof import('mediabunny') | undefined = preloadedBunny;
    const muxOptions = { width: settings.width, height: settings.height, fps: settings.fps, durationUs: Math.max(Math.round(outputDuration * 1e6), withAudio ? outputSamples * 1e6 / 48000 : 0), codec: config.codec === 'vp8' ? 'V_VP8' as const : 'V_VP9' as const, audio: withAudio, audioSampleFrames: outputSamples, maxBytes: fileHandle ? 2 * 1024 * 1024 * 1024 : budget };
    let muxer: WebMMuxer | StreamingWebMMuxer | undefined;
    if (!directMp4) {
      spool = new StreamingWebMMuxer(muxOptions);
      try { await spool.start(); muxer = spool; telemetry.temporaryFile = spool.temporaryName; }
      catch (error) { await spool.dispose(); spool = undefined; if (fileHandle) throw new Error('Incremental WebM file saving requires worker OPFS support.'); warnings.push(`Incremental temporary storage unavailable; using bounded in-memory WebM: ${String(error)}`); muxer = new WebMMuxer(muxOptions); }
    }
    if (directMp4) {
      bunny = bunny!;
      let sink: import('mediabunny').Target;
      if (fileHandle) {
        if (settings.pipeline !== 'direct') throw new Error('Direct-to-file saving is available for direct MP4 only.');
        writable = await fileHandle.createWritable(); const stream = writable;
        sink = new bunny.StreamTarget(new WritableStream({ write: async ({ data, position }) => { check(); await stream.write({ type: 'write', position, data }); }, close: () => stream.close(), abort: () => stream.abort() }));
      } else { target = new bunny.BufferTarget(); sink = target; }
      output = new bunny.Output({ format: new bunny.Mp4OutputFormat({ fastStart: 'fragmented', minimumFragmentDuration: 1 }), target: sink });
      videoSource = new bunny.EncodedVideoPacketSource('avc'); output.addVideoTrack(videoSource, { frameRate: settings.fps });
      if (withAudio && !aacOnly) { audioSource = new bunny.EncodedAudioPacketSource('aac'); output.addAudioTrack(audioSource); }
      await output.start();
    }
    emit('preparation', 'Configuring WebCodecs encoders and incremental muxing.', true);
    const account = (bytes: number) => { telemetry.outputBytes += bytes; if (!fileHandle && telemetry.outputBytes > budget) throw new Error('Compressed export exceeded its memory budget. Lower bitrate or stream MP4 to a selected file.'); };
    video = new VideoEncoder({ output: (chunk, meta) => { try {
      const index = Math.round(chunk.timestamp * settings.fps / 1e6);
      if (index < 0 || index >= outputCount || chunk.timestamp !== Math.round(index * 1e6 / settings.fps) || encodedFrames.has(index)) throw new Error('Video encoder returned a duplicate or off-timeline frame. Choose another codec or encoder preference.');
      encodedFrames.add(index);
      if (meta?.decoderConfig) { originalVideoConfig = meta.decoderConfig; muxer?.setVideoConfig(meta.decoderConfig); }
      account(chunk.byteLength); lastPhaseProgress = performance.now(); telemetry.diagnostics.videoQueueSize = video?.encodeQueueSize ?? 0;
      if (videoSource && bunny) { const packet = bunny.EncodedPacket.fromEncodedChunk(chunk); pendingWrites++; telemetry.diagnostics.pendingMuxWrites=pendingWrites; videoWrite = videoWrite.then(() => timedMux(() => videoSource!.add(packet, meta))).finally(() => { pendingWrites--; telemetry.diagnostics.pendingMuxWrites=pendingWrites; }); void videoWrite.catch((error) => { failure = error; }); }
      else timedMuxSync(() => muxer!.add(1, chunk));
      emit(telemetry.phase, 'Video encoder output is being muxed.');
    } catch (error) { failure = error; } }, error: (error) => { failure = error; } });
    video.configure(config);
    let audioSamplesWritten = 0;
    if (withAudio && !aacOnly) {
      audio = new AudioEncoder({ output: (chunk, meta) => { try {
        account(chunk.byteLength); lastPhaseProgress = performance.now(); telemetry.diagnostics.audioQueueSize = audio?.encodeQueueSize ?? 0;
        if (audioSource && bunny) {
          const packet = bunny.EncodedPacket.fromEncodedChunk(chunk);
          const remaining = Math.max(0, outputSamples / 48000 - packet.timestamp);
          if (remaining > 0) { pendingWrites++; telemetry.diagnostics.pendingMuxWrites=pendingWrites; audioWrite = audioWrite.then(() => timedMux(() => audioSource!.add(packet.clone({ duration: Math.min(packet.duration, remaining) }), meta))).finally(() => { pendingWrites--; telemetry.diagnostics.pendingMuxWrites=pendingWrites; }); }
          void audioWrite.catch((error) => { failure = error; });
        } else timedMuxSync(() => muxer!.add(2, chunk, meta?.decoderConfig?.description));
        emit(telemetry.phase, 'Audio encoder output is being muxed.');
      } catch (error) { failure = error; } }, error: (error) => { failure = error; } }); audio.configure(audioConfig);
    }
    const events: FrameAudioEvents[] = []; let eventCount = 0, changed = false;
    let voices = buildAudioPlan(events, clips, settings.sfxVolume, bgm, bgmOffset, settings.bgmVolume);
    const collect = (frames: FrameAudioEvents[]) => { for (const frame of frames) { const n = frame.events.length + frame.scheduled.length + frame.loop_starts.length + frame.loop_stops.length; if (n) { events.push(frame); eventCount += n; changed = true; } } if (eventCount > 200000) throw new Error('Audio event budget exceeded.'); };
    // Fresh RendererWorkerClient has no runtime yet, and BrowserRenderer::chart_end_evidence(&self)
    // uses a temporary runtime without mutating playback state, so client.reset() is unnecessary here.
    for (let index = 0; index < timeline.firstFrame;) { check(); const next = index === 0 ? 0 : Math.min(index + 31, timeline.firstFrame - 1); collect(await client.evaluateFrame(next, settings.fps, settings.width, settings.height)); index = next + 1; emit('rendering', 'Advancing Watch state to the selected start time.'); }
    const canvas = new OffscreenCanvas(settings.width, settings.height), context = canvas.getContext('2d')!;
    let leadBitmap: ImageBitmap | undefined;
    let prefetched: { chartFrame: number; promise: Promise<RenderedPixels> } | undefined;
    const discardPrefetched = () => {
      if (!prefetched) return;
      const pending = prefetched.promise;
      prefetched = undefined;
      void pending.then((value) => { value.bitmap?.close(); }, () => {});
    };
    try {
    // Writes audio through output sample `outputIndex`: silence during the intro, chart audio, then silence after the chart.
    const writeAudioThrough = (outputIndex: number) => {
      const until = Math.min(outputSamples, Math.ceil((outputIndex + 1) * 48000 / settings.fps - 1e-8));
      while (withAudio && audioSamplesWritten < until) {
        const chartStart = audioSamplesWritten - introSamples;
        let count = Math.min(960, until - audioSamplesWritten);
        if (chartStart < 0) count = Math.min(count, -chartStart);
        else if (chartStart < chartSamples) count = Math.min(count, chartSamples - chartStart);
        const pcm = chartStart >= 0 && chartStart < chartSamples
          ? mixAudioBlock(voices, timeline.watchStart - (leadFrames * playbackSpeed) / settings.fps, chartStart, count, playbackSpeed, audioSpeedMode, onAudioWarning)
          : new Float32Array(count * 2);
        if (pcmSpool) pcmSpool.write(pcm);
        else {
          const data = new AudioData({ format: 'f32', numberOfChannels: 2, sampleRate: 48000, numberOfFrames: count, timestamp: Math.round(audioSamplesWritten * 1e6 / 48000), data: pcm });
          try { audio!.encode(data); } finally { data.close(); }
        }
        audioSamplesWritten += count;
      }
    };
    // Encodes one RGB24 stage frame at output index `outputIndex`.
    const encodeStageFrame = async (rgb: Uint8Array, outputIndex: number) => {
      const rgba = new Uint8ClampedArray(settings.width * settings.height * 4);
      for (let i = 0, j = 0; i < rgb.length; i += 3, j += 4) { rgba[j] = rgb[i]; rgba[j + 1] = rgb[i + 1]; rgba[j + 2] = rgb[i + 2]; rgba[j + 3] = 255; }
      stageContext.putImageData(new ImageData(rgba, settings.width, settings.height), 0, 0);
      const timestamp = Math.round(outputIndex * 1e6 / settings.fps), nextTimestamp = Math.round((outputIndex + 1) * 1e6 / settings.fps);
      const frame = new VideoFrame(stageCanvas, { timestamp, duration: nextTimestamp - timestamp });
      try { video!.encode(frame, { keyFrame: outputIndex % (settings.fps * 2) === 0 }); } finally { frame.close(); }
      await waitForEncodeQueue(video!, 8, check);
      writeAudioThrough(outputIndex);
    };
    const stageCanvas = new OffscreenCanvas(settings.width, settings.height);
    const stageContext = stageCanvas.getContext('2d')!;
    for (let i = 0; i < introFrames; i++) {
      check();
      const rgb = await client.renderChartStage('intro', settings.width, settings.height, i / settings.fps, introFrames / settings.fps);
      await encodeStageFrame(rgb, i);
      telemetry.frames = i + 1; emit('rendering', 'Rendering intro stage frames.');
    }
    for (let index = 0; index < total; index++) {
      check();
      let directBitmap: ImageBitmap | undefined;
      const chartFrame = timeline.firstFrame + Math.max(0, index - leadFrames);
      if (index <= leadFrames || !leadBitmap) {
        if (index > 0 && index < leadFrames) { /* held chart-zero lead-in */ }
        else if (index === leadFrames && leadBitmap) { context.drawImage(leadBitmap, 0, 0); leadBitmap.close(); leadBitmap = undefined; }
        else {
          let rendered: RenderedPixels;
          const renderWaitStarted = performance.now();
          if (prefetched && prefetched.chartFrame === chartFrame) {
            const pending = prefetched.promise;
            prefetched = undefined;
            rendered = await pending;
          } else {
            discardPrefetched();
            rendered = await client.renderFrame(chartFrame, settings.fps, settings.width, settings.height, timedRender ? timeline.watchTime(Math.max(0, index - leadFrames)) : undefined);
          }
          stageTimes.renderWaitMs += performance.now() - renderWaitStarted; stageTimes.renderCount++;
          if ((settings.renderPrefetch ?? true) && leadFrames === 0 && !timedRender && index + 1 < total) {
            const nextChartFrame = timeline.firstFrame + index + 1;
            const promise = client.renderFrame(nextChartFrame, settings.fps, settings.width, settings.height);
            void promise.catch(() => {});
            prefetched = { chartFrame: nextChartFrame, promise };
          }
          if (settings.replayTouchOverlay && !rendered.rgb) throw new Error('Replay touch overlay needs RGB readback, but this frame used the bitmap path. Choose the CPU rendering backend to export with replay touches.');
          collect(rendered.audioEvents); telemetry.backend = rendered.backend;
          if (rendered.renderPath) telemetry.diagnostics.renderPath = rendered.renderPath;
          if (rendered.adapterInfo) telemetry.diagnostics.adapterInfo = rendered.adapterInfo;
          if (rendered.backendReason && !warnings.includes(rendered.backendReason)) warnings.push(rendered.backendReason);
          telemetry.evaluationMs += rendered.timings?.evaluationMs ?? 0; telemetry.rasterMs += rendered.timings?.rasterMs ?? 0;
          telemetry.diagnostics.textureUploadMs = (telemetry.diagnostics.textureUploadMs ?? 0) + (rendered.timings?.textureUploadMs ?? 0);
          telemetry.diagnostics.encodeSubmitMs = (telemetry.diagnostics.encodeSubmitMs ?? 0) + (rendered.timings?.encodeSubmitMs ?? 0);
          telemetry.diagnostics.mapAsyncWaitMs = (telemetry.diagnostics.mapAsyncWaitMs ?? 0) + (rendered.timings?.mapAsyncWaitMs ?? 0);
          telemetry.diagnostics.rgbaToRgbCopyMs = (telemetry.diagnostics.rgbaToRgbCopyMs ?? 0) + (rendered.timings?.rgbaToRgbCopyMs ?? 0);
          telemetry.diagnostics.transferToBitmapMs = (telemetry.diagnostics.transferToBitmapMs ?? 0) + (rendered.timings?.transferToBitmapMs ?? 0);
          telemetry.diagnostics.mvDecodeMs = (telemetry.diagnostics.mvDecodeMs ?? 0) + (rendered.timings?.mvDecodeMs ?? 0);
          telemetry.diagnostics.mvCompositeMs = (telemetry.diagnostics.mvCompositeMs ?? 0) + (rendered.timings?.mvCompositeMs ?? 0);
          const mvFrameBytes = rendered.timings?.mvFrameBytes ?? 0;
          telemetry.diagnostics.mvFrameBytes = mvFrameBytes || telemetry.diagnostics.mvFrameBytes || 0;
          if (mvFrameBytes > 0) {
            telemetry.diagnostics.mvFramesUpdated = (telemetry.diagnostics.mvFramesUpdated ?? 0) + 1;
            telemetry.diagnostics.mvFrameBytesTotal = (telemetry.diagnostics.mvFrameBytesTotal ?? 0) + mvFrameBytes;
          }
          if (rendered.bitmap) {
            directBitmap = rendered.bitmap;
            if (leadFrames > 0) context.drawImage(rendered.bitmap, 0, 0);
          }
          else throw new Error('Export requires transferable worker bitmap support.');
          if (index === 0 && leadFrames > 0) { leadBitmap = await createImageBitmap(canvas); directBitmap.close(); directBitmap = undefined; }
        }
      }
      if (index === 0) stageTimes.startupMs = performance.now() - started;
      const encodingStarted = performance.now();
      const timestamp = Math.round((index + introFrames) * 1e6 / settings.fps), nextTimestamp = Math.round((index + introFrames + 1) * 1e6 / settings.fps);
      const videoFrameStarted = performance.now();
      const frame = new VideoFrame(directBitmap ?? canvas, { timestamp, duration: nextTimestamp - timestamp });
      telemetry.diagnostics.videoFrameCreateMs = (telemetry.diagnostics.videoFrameCreateMs ?? 0) + (performance.now() - videoFrameStarted);
      try {
        const videoEncodeStarted = performance.now();
        video.encode(frame, { keyFrame: (index + introFrames) % (settings.fps * 2) === 0 });
        telemetry.diagnostics.videoEncodeCallMs = (telemetry.diagnostics.videoEncodeCallMs ?? 0) + (performance.now() - videoEncodeStarted);
      } finally { frame.close(); directBitmap?.close(); }
      const audioStarted = performance.now();
      if (changed) { voices = buildAudioPlan(events, clips, settings.sfxVolume, bgm, bgmOffset, settings.bgmVolume); changed = false; }
      writeAudioThrough(index + introFrames);
      stageTimes.audioMs += performance.now() - audioStarted;
      stageTimes.videoQueueDepthSum += video.encodeQueueSize; stageTimes.videoQueueDepthSamples++; stageTimes.maxVideoQueueDepth = Math.max(stageTimes.maxVideoQueueDepth, video.encodeQueueSize);
      const videoWaitStarted = performance.now(); const videoWaited = video.encodeQueueSize >= 8;
      await waitForEncodeQueue(video, 8, check);
      if (videoWaited) { stageTimes.videoQueueWaitMs += performance.now() - videoWaitStarted; stageTimes.videoQueueWaits++; }
      const audioWaitStarted = performance.now();
      if (audio) await waitForEncodeQueue(audio, 16, check);
      stageTimes.audioQueueWaitMs += performance.now() - audioWaitStarted;
      const muxWaitStarted = performance.now();
      while (pendingWrites > 32) { await new Promise((resolve) => setTimeout(resolve, 0)); check(); }
      stageTimes.muxWaitMs += performance.now() - muxWaitStarted;
      // Do not await a single track ahead of the other: fragmented muxers interleave tracks.
      telemetry.encodingMs += performance.now() - encodingStarted;
      telemetry.frames = introFrames + index + 1; telemetry.chartTime = chartFrame / settings.fps;
      if (index % settings.fps === 0) {
        telemetry.diagnostics.rendererWasmBytes = (await client.memoryInfo()).wasmBytes;
        telemetry.diagnostics.jsHeapBytes = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory?.usedJSHeapSize;
      }
      telemetry.diagnostics.videoQueueSize = video.encodeQueueSize; telemetry.diagnostics.audioQueueSize = audio?.encodeQueueSize ?? 0; telemetry.diagnostics.pendingMuxWrites = pendingWrites;
      telemetry.diagnostics.maxVideoQueueSize = Math.max(telemetry.diagnostics.maxVideoQueueSize ?? 0, video.encodeQueueSize);
      emit('rendering', 'Rendering Watch frames and feeding bounded WebCodecs queues.');
    }
    for (let r = 0; r < resultsFrames; r++) {
      check();
      // Results draw over black; native draws over the frozen last gameplay frame (known deviation).
      const rgb = await client.renderChartStage('results', settings.width, settings.height, r / settings.fps, resultsFrames / settings.fps);
      await encodeStageFrame(rgb, introFrames + total + r);
      telemetry.frames = introFrames + total + r + 1; emit('rendering', 'Rendering results stage frames.');
    }
    // Trailing silence so the audio track spans the full output.
    writeAudioThrough(outputCount - 1);
    } finally {
      discardPrefetched();
      leadBitmap?.close();
    }
    emit('encoder-flush', 'Flushing delayed video encoder frames.', true);
    const flushStarted = performance.now();
    await video.flush();
    stageTimes.flushMs += performance.now() - flushStarted;
    if (encodedFrames.size !== outputCount) throw new Error(`Video encoder returned ${encodedFrames.size}/${outputCount} frames. Choose another codec or encoder preference.`);
    videoSource?.close();
    if (audio) { emit('encoder-flush', 'Flushing delayed audio encoder frames.', true); const audioFlushStarted = performance.now(); await audio.flush(); stageTimes.flushMs += performance.now() - audioFlushStarted; } audioSource?.close();
    telemetry.diagnostics.videoQueueSize = video.encodeQueueSize; telemetry.diagnostics.audioQueueSize = audio?.encodeQueueSize ?? 0;
    await Promise.all([videoWrite, audioWrite]); check(); emit('muxing', undefined, true);
    let blob: Blob;
    const finalizeStarted = performance.now();
    if (output) { await output.finalize(); blob = target ? new Blob([target.buffer!], { type: 'video/mp4' }) : new Blob([], { type: 'video/mp4' }); }
    else blob = spool ? await spool.finish(fileHandle) : (muxer as WebMMuxer).finish();
    stageTimes.muxFinalizeMs += performance.now() - finalizeStarted;
    let ffmpeg: ExportResult['ffmpeg'];
    let outputExtension: 'mp4' | 'webm' = settings.container;
    if (settings.pipeline !== 'direct' && !(aacOnly && !withAudio)) {
      emit('preparation', 'Preparing the bounded FFmpeg input and PCM spool.', true);
      const ffmpegStarted = performance.now();
      try {
        const { ffmpegExport } = await import('./ffmpeg-export');
        const result = await ffmpegExport(blob, base, settings.pipeline, settings.container, outputDuration, settings.crf, settings.audioBitrate, signal, (update) => emit(update.phase, update.message, false, update), originalVideoConfig, pcmSpool ? await pcmSpool.file() : undefined, withAudio ? outputSamples : undefined, { frames: outputCount, fps: settings.fps }, configuredFfmpegInputLimitMiB, Math.ceil(expectedBytes));
        blob = result.blob; ffmpeg = result.evidence;
      } catch (ffmpegError) {
        if (signal.aborted) throw ffmpegError;
        outputExtension = directMp4 ? 'mp4' : 'webm';
        const fallbackNote = ffmpegError instanceof Error ? ffmpegError.message : String(ffmpegError);
        if (outputExtension !== settings.container) {
          warnings.push(`FFmpeg post-processing failed (${fallbackNote}). Returning the already-encoded ${outputExtension.toUpperCase()} file instead of discarding the finished render.`);
        } else if (aacOnly && withAudio) {
          warnings.push(`FFmpeg AAC post-processing failed (${fallbackNote}). Returning the already-encoded MP4 video without FFmpeg AAC audio instead of discarding the finished render.`);
        } else {
          warnings.push(`FFmpeg post-processing failed (${fallbackNote}). Returning the already-encoded ${outputExtension.toUpperCase()} file instead of discarding the finished render.`);
        }
        emit('finalization', `FFmpeg post-processing failed; preserving the encoded ${outputExtension.toUpperCase()} output.`, true);
      }
      stageTimes.ffmpegMs += performance.now() - ffmpegStarted;
    } else emit('finalization', 'The encoded container is finalized.', true);
    emit('file-delivery', fileHandle ? 'Selected file stream is closed and ready.' : 'Final output is ready; transferring it to the page for download.', true);
    telemetry.workerStatus = 'delivering'; telemetry.diagnostics.deliveryStatus = fileHandle ? 'selected file finalized' : 'result transferred to page'; telemetry.diagnostics.deliveredBytes = blob.size;
    const stageRecord = buildExportStageRecord({ stages: stageTimes, totalMs: performance.now() - started, frames: outputCount, fps: settings.fps, codec: ffmpeg ? (software ? 'libx264' : config.codec) : config.codec, extension: outputExtension, audio: ffmpeg ? withAudio : (withAudio && !aacOnly), settings, environment, diagnostics: telemetry.diagnostics, evaluationMs: telemetry.evaluationMs, rasterMs: telemetry.rasterMs, backend: telemetry.backend });
    return { blob, frames: outputCount, duration: outputDuration, codec: ffmpeg ? (software ? 'libx264' : config.codec) : config.codec, audio: ffmpeg ? withAudio : (withAudio && !aacOnly), extension: outputExtension, warnings, telemetry: { ...telemetry }, range: { start: timeline.watchStart, end: timeline.endFrame / settings.fps, leadIn: leadFrames / settings.fps, policy }, ffmpeg, stageRecord };
  } finally {
    clearInterval(watchdog);
    if (video && video.state !== 'closed') video.close(); if (audio && audio.state !== 'closed') audio.close();
    if (output && output.state !== 'finalized') await output.cancel().catch(() => {});
    // A selected-file stream that did not finish (cancel or any encoder/mux failure) is aborted so the
    // user's file handle is released instead of waiting for garbage collection.
    if (writable && (signal.aborted || (output && output.state !== 'finalized'))) await writable.abort().catch(() => {});
    await spool?.dispose();
    await pcmSpool?.dispose();
    signal.removeEventListener('abort', cancel); client.dispose();
  }
}
