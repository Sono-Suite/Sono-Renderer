import type { FrameAudioEvents, RendererWorkerClient, RenderedPixels } from './client';
import { buildAudioPlan, estimatePcmBytes, EXPORT_AUDIO_RATE, LARGE_PCM_WARNING_BYTES, mixAudioBlock, pcmClip, type PcmClip } from './offline-audio.ts';
import { DEFAULT_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED, type AudioSpeedMode } from './export-types.ts';
import { WebMMuxer } from './webm.ts';

const MAX_SIM_DT = 1 / 60;

/** Build a non-drifting variable-speed export timeline. Preserves exact 1× math when playbackSpeed === 1. */
export function exportTimeline(start: number, end: number, fps: number, leadIn = 0, playbackSpeed = DEFAULT_PLAYBACK_SPEED) {
  if (!Number.isFinite(start) || !Number.isFinite(end) || start < 0 || end <= start || end - start > 600) throw new Error('Choose a finite export interval of up to 600 seconds.');
  if (!Number.isInteger(fps) || fps < 1 || fps > 240) throw new Error('Export FPS must be an integer from 1 to 240.');
  if (!Number.isFinite(playbackSpeed) || playbackSpeed < MIN_PLAYBACK_SPEED || playbackSpeed > MAX_PLAYBACK_SPEED) {
    throw new Error(`Playback speed must be between ${MIN_PLAYBACK_SPEED}× and ${MAX_PLAYBACK_SPEED}×.`);
  }
  if (!Number.isFinite(leadIn) || leadIn < 0 || leadIn > 30) throw new Error('Lead-in must be between 0 and 30 seconds.');
  const firstFrame = Math.ceil(start * fps - 1e-8) || 0;
  const endFrame = Math.ceil(end * fps - 1e-8) || 0;
  const leadFrames = Math.ceil(leadIn * fps - 1e-8) || 0;
  const watchStart = firstFrame / fps;
  const chartDuration = end - start;
  const isOneX = Object.is(playbackSpeed, 1) || playbackSpeed === 1;
  const watchEnd = isOneX ? endFrame / fps : start + chartDuration;
  const count = isOneX
    ? endFrame - firstFrame
    : Math.max(1, Math.ceil((chartDuration * fps) / playbackSpeed - 1e-10));
  if (count < 1 || count > 120000 || endFrame > 1000000) throw new Error('The selected export frame range exceeds the browser limit.');
  if (count + leadFrames > 120000) throw new Error('Lead-in plus output exceeds the browser frame limit.');
  const deltaWatch = playbackSpeed / fps;
  const substepsPerFrame = playbackSpeed > 1 && deltaWatch > MAX_SIM_DT
    ? Math.ceil(deltaWatch / MAX_SIM_DT)
    : 1;
  const watchTime = (k: number) => {
    if (isOneX) return Math.min(watchEnd, (firstFrame + k) / fps);
    return Math.min(watchEnd, watchStart + (k * playbackSpeed) / fps);
  };
  return {
    firstFrame,
    endFrame,
    count,
    leadFrames,
    outputCount: count + leadFrames,
    outputDuration: (count + leadFrames) / fps,
    watchStart,
    watchEnd,
    duration: count / fps,
    chartDuration: isOneX ? (endFrame - firstFrame) / fps : chartDuration,
    playbackSpeed,
    deltaWatch,
    substepsPerFrame,
    watchTime,
    timestamp: (index: number) => Math.round(index * 1e6 / fps)
  };
}

/** Subdivide [prevTime, targetTime] into simulation steps of at most 1/60 s. */
export function simulationSubstepTimes(prevTime: number, targetTime: number, maxDt = MAX_SIM_DT): number[] {
  if (!Number.isFinite(prevTime) || !Number.isFinite(targetTime) || targetTime <= prevTime) return [];
  const delta = targetTime - prevTime;
  if (delta <= maxDt) return [targetTime];
  const steps = Math.ceil(delta / maxDt);
  const times: number[] = [];
  for (let step = 1; step <= steps; step++) {
    times.push(step === steps ? targetTime : prevTime + delta * (step / steps));
  }
  return times;
}

type ExportOptions = {
  client: RendererWorkerClient; canvas: HTMLCanvasElement; width: number; height: number; fps: number;
  start: number; end: number; bitrate: number; bgm?: File | null; bgmOffset: number; bgmVolume: number; sfxVolume: number;
  playbackSpeed?: number; audioSpeedMode?: AudioSpeedMode;
  signal: AbortSignal; render: (frame: number) => Promise<RenderedPixels>;
  renderAtTime?: (frameIndex: number, timeSeconds: number) => Promise<RenderedPixels>;
  progress: (message: string) => void;
};

/**
 * Bounds the video encode queue by waiting for `dequeue` events. flush() is
 * reserved for end-of-stream: it drains the whole queue and stalls frame
 * rendering each time it is used as backpressure. The bounded timer rechecks
 * cancellation and encoder errors when the browser does not emit a dequeue.
 */
export async function waitForEncodeQueue(
  encoder: { readonly encodeQueueSize: number } & EventTarget,
  limit: number,
  check: () => void,
): Promise<void> {
  while (encoder.encodeQueueSize >= limit) {
    await new Promise<void>((resolve) => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const done = () => {
        if (timer !== undefined) clearTimeout(timer);
        encoder.removeEventListener('dequeue', done);
        resolve();
      };
      encoder.addEventListener('dequeue', done, { once: true });
      timer = setTimeout(done, 10);
    });
    check();
  }
}

export async function exportOffline(o: ExportOptions): Promise<{ blob: Blob; warnings: string[]; frames: number; duration: number; codec: string; audio: boolean }> {
  if (typeof VideoEncoder === 'undefined' || typeof VideoFrame === 'undefined') throw new Error('Offline export requires WebCodecs. Choose the explicitly labeled real-time recording fallback in this browser.');
  const speed = o.playbackSpeed ?? DEFAULT_PLAYBACK_SPEED;
  const audioSpeedMode: AudioSpeedMode = o.audioSpeedMode ?? 'preserve-pitch';
  const timeline = exportTimeline(o.start, o.end, o.fps, 0, speed);
  if (!Number.isInteger(o.width) || !Number.isInteger(o.height) || o.width < 1 || o.height < 1 || o.width > 4096 || o.height > 4096 || o.width * o.height > 16777216) throw new Error('Export resolution exceeds the browser limit.');
  if (!Number.isFinite(o.bitrate) || o.bitrate < 100000 || o.bitrate > 100000000) throw new Error('Choose a video bitrate between 100 kbps and 100 Mbps.');
  let config: VideoEncoderConfig | undefined;
  for (const codec of ['vp09.00.10.08', 'vp8']) {
    const candidate: VideoEncoderConfig = { codec, width: o.width, height: o.height, framerate: o.fps, bitrate: o.bitrate, latencyMode: 'quality' };
    if ((await VideoEncoder.isConfigSupported(candidate)).supported) { config = candidate; break; }
  }
  if (!config) throw new Error('This browser has no supported VP8/VP9 encoder at the selected resolution.');
  const bindings = await o.client.effectClipBindings();
  const withAudio = audioSpeedMode !== 'mute' && (!!o.bgm || (o.sfxVolume > 0 && bindings.some((binding) => binding.available)));
  const audioConfig: AudioEncoderConfig = { codec: 'opus', sampleRate: EXPORT_AUDIO_RATE, numberOfChannels: 2, bitrate: 128000 };
  if (withAudio && (typeof AudioEncoder === 'undefined' || typeof AudioData === 'undefined' || !(await AudioEncoder.isConfigSupported(audioConfig)).supported)) throw new Error('Offline audio export requires a browser Opus AudioEncoder. Real-time recording remains available.');
  const audioSampleFrames = Math.ceil(timeline.duration * EXPORT_AUDIO_RATE - 1e-8);
  const muxer = new WebMMuxer({ width: o.width, height: o.height, fps: o.fps, durationUs: timeline.timestamp(timeline.count), codec: config.codec.startsWith('vp09') ? 'V_VP9' : 'V_VP8', audio: withAudio, audioSampleFrames });
  let failure: Error | undefined;
  const check = () => { o.signal.throwIfAborted(); if (failure) throw failure; };
  const video = new VideoEncoder({
    output: (chunk) => { try { muxer.add(1, chunk); } catch (error) { failure = error as Error; } },
    error: (error) => { failure = error; }
  });
  let audio: AudioEncoder | undefined;
  const events: FrameAudioEvents[] = [];
  let eventCount = 0;
  const collect = (frames: FrameAudioEvents[]) => {
    if (!withAudio) return;
    for (const frame of frames) {
      const count = frame.events.length + frame.scheduled.length + frame.loop_starts.length + frame.loop_stops.length;
      if (count) { events.push(frame); eventCount += count; }
    }
    if (eventCount > 200000) throw new Error('Watch audio event count exceeds the export memory limit.');
  };
  const warnings: string[] = [];
  try {
    video.configure(config);
    await o.client.reset();
    // Evaluate pre-roll without rasterizing. Frame zero contains future schedules
    // in real engines, so dropping pre-roll audio would break a trimmed export.
    for (let frame = 0; frame < timeline.firstFrame;) {
      check();
      const target = frame === 0 ? 0 : Math.min(frame + 31, timeline.firstFrame - 1);
      collect(await o.client.evaluateFrame(target, o.fps, o.width, o.height));
      frame = target + 1;
      o.progress(`Preparing Watch timeline: frame ${frame} of ${timeline.firstFrame}…`);
    }
    for (let index = 0; index < timeline.count; index++) {
      check();
      const rendered = speed !== 1 && o.renderAtTime
        ? await o.renderAtTime(index, timeline.watchTime(index))
        : await o.render(timeline.firstFrame + index);
      check();
      collect(rendered.audioEvents);
      const frame = new VideoFrame(o.canvas, { timestamp: timeline.timestamp(index), duration: timeline.timestamp(index + 1) - timeline.timestamp(index) });
      try { video.encode(frame, { keyFrame: index % Math.max(1, o.fps * 2) === 0 }); } finally { frame.close(); }
      await waitForEncodeQueue(video, 4, check);
      o.progress(`Encoding offline video: frame ${index + 1} of ${timeline.count}…`);
    }
    await video.flush();
    check();
    if (withAudio) {
      const decoder = new OfflineAudioContext(2, 1, EXPORT_AUDIO_RATE);
      let retainedBytes = 0;
      const decode = async (bytes: ArrayBuffer) => {
        check();
        const buffer = await decoder.decodeAudioData(bytes);
        if (buffer.numberOfChannels > 2) throw new Error('Offline audio mixing currently supports mono and stereo sources.');
        const bytesUsed = buffer.length * buffer.numberOfChannels * 4;
        if (retainedBytes + bytesUsed > 128 * 1024 * 1024) throw new Error('Decoded audio exceeds the 128 MiB limit. Use a shorter local music file.');
        retainedBytes += bytesUsed;
        return pcmClip(buffer);
      };
      const byName = new Map<string, PcmClip>();
      const clips = new Map<number, PcmClip>();
      const requestedIds = new Set(events.flatMap((frame) => [...frame.events.filter((event) => event.type !== 'stopLoop').map((event) => event.clip_id), ...frame.scheduled.map((event) => event.clip_id), ...frame.loop_starts.map((event) => event.clip_id)]));
      for (const binding of bindings.filter((binding) => binding.available && requestedIds.has(binding.id))) {
        check();
        try {
          let clip = byName.get(binding.name);
          if (!clip) { clip = await decode(await o.client.effectClipBytes(binding.name)); byName.set(binding.name, clip); }
          clips.set(binding.id, clip);
        } catch (error) {
          check();
          warnings.push(`Cannot decode Watch sound ${binding.name}: ${String(error)}`);
        }
      }
      const bgm = o.bgm ? await decode(await o.bgm.arrayBuffer()) : undefined;
      const voices = buildAudioPlan(events, clips, o.sfxVolume, bgm, o.bgmOffset, o.bgmVolume);
      audio = new AudioEncoder({ output: (chunk, metadata) => { try { muxer.add(2, chunk, metadata?.decoderConfig?.description); } catch (error) { failure = error as Error; } }, error: (error) => { failure = error; } });
      audio.configure(audioConfig);
      const samples = audioSampleFrames;
      if (estimatePcmBytes(timeline.duration) > LARGE_PCM_WARNING_BYTES) {
        warnings.push('Estimated uncompressed PCM exceeds 512 MiB. Consider Mute or a partial range export.');
      }
      let warnedPreservePitch = false;
      for (let sample = 0; sample < samples; sample += 960) {
        check();
        const count = Math.min(960, samples - sample);
        const data = new AudioData({
          format: 'f32',
          sampleRate: EXPORT_AUDIO_RATE,
          numberOfChannels: 2,
          numberOfFrames: count,
          timestamp: Math.round(sample * 1e6 / EXPORT_AUDIO_RATE),
          data: mixAudioBlock(voices, timeline.watchStart, sample, count, speed, audioSpeedMode, (message) => {
            if (!warnedPreservePitch) { warnedPreservePitch = true; warnings.push(message); }
          })
        });
        try { audio.encode(data); } finally { data.close(); }
        // Flushing Opus midway can add encoder padding at every batch boundary.
        // Backpressure waits for dequeue; only the final flush ends the stream.
        while (audio.encodeQueueSize >= 16) { await new Promise((resolve) => setTimeout(resolve, 0)); check(); }
        o.progress(`Mixing offline audio: ${Math.min(samples, sample + count)} of ${samples} samples…`);
      }
      await audio.flush();
      check();
    }
    return { blob: muxer.finish(), warnings, frames: timeline.count, duration: timeline.duration, codec: config.codec, audio: withAudio };
  } finally {
    if (video.state !== 'closed') video.close();
    if (audio && audio.state !== 'closed') audio.close();
  }
}
