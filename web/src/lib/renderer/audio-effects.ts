import type {
  EffectClipBinding,
  FrameAudioEvents,
  RendererWorkerClient,
  ScheduledEffect,
  ScheduledLoopStart,
  ScheduledLoopStop,
  WatchAudioEvent
} from './client';

type LoopSource = { source: AudioBufferSourceNode };

export type PreviewAudioRateRange = { min: number; max: number };

/** Detect the browser's audible HTMLMediaElement / AudioBufferSourceNode playbackRate bounds. */
export function detectPreviewAudioRateRange(userAgent?: string): PreviewAudioRateRange {
  const ua = userAgent ?? (typeof navigator !== 'undefined' ? navigator.userAgent : '');
  if (/Firefox\//i.test(ua)) return { min: 0.25, max: 4 };
  if (/Safari\//i.test(ua) && !/(Chrome|Chromium|Edg)\//i.test(ua)) return { min: 0.5, max: 2 };
  // Chromium / Edge and modern Web Audio defaults
  return { min: 0.0625, max: 16 };
}

/** Safely apply playbackRate to a media element or AudioBufferSourceNode without throwing. */
export function trySetPlaybackRate(target: { playbackRate: number | { value: number } }, rate: number): boolean {
  if (!Number.isFinite(rate) || rate <= 0) return false;
  try {
    if (typeof target.playbackRate === 'number') {
      target.playbackRate = rate;
    } else if (target.playbackRate && typeof target.playbackRate.value === 'number') {
      target.playbackRate.value = rate;
    } else {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}

/** Browser audio output for the audio commands emitted by the real Watch VM. */
export class WatchEffectPlayer {
  private readonly bindings = new Map<number, EffectClipBinding>();
  private readonly clips: EffectClipCache;
  private readonly lastPlay = new Map<string, number[]>();
  private readonly loopSources = new Map<number, LoopSource>();
  private readonly loopStops = new Map<number, number>();
  private readonly client: RendererWorkerClient;
  private readonly context: AudioContext;
  private readonly destination: AudioNode;
  private readonly onError: (message: string) => void;
  private output?: GainNode;

  private constructor(
    client: RendererWorkerClient,
    context: AudioContext,
    destination: AudioNode,
    onError: (message: string) => void,
    volume: number,
    clips: EffectClipCache
  ) {
    this.clips = clips;
    this.client = client;
    this.context = context;
    this.destination = destination;
    this.onError = onError;
    if (typeof context.createGain === 'function') {
      this.output = context.createGain();
      this.output.gain.value = clampVolume(volume);
      this.output.connect(destination);
    }
  }

  static async create(
    client: RendererWorkerClient,
    context: AudioContext,
    destination: AudioNode = context.destination,
    onError: (message: string) => void = () => undefined,
    volume = 1,
    clips = new EffectClipCache()
  ): Promise<WatchEffectPlayer | undefined> {
    const bindings = await client.effectClipBindings();
    const available = bindings.filter((binding) => binding.available);
    if (available.length === 0) return undefined;
    const player = new WatchEffectPlayer(client, context, destination, onError, volume, clips);
    for (const binding of bindings) player.bindings.set(binding.id, binding);
    return player;
  }

  async dispatch(frames: FrameAudioEvents[], chartTime: number, playbackRate = 1): Promise<void> {
    if (!Number.isFinite(chartTime)) return;
    const rate = Number.isFinite(playbackRate) && playbackRate > 0 ? playbackRate : 1;
    const origin = this.context.currentTime;
    const currentChartTime = () => chartTime + (this.context.currentTime - origin) * rate;
    const actions: { time: number; sequence: number; run: () => Promise<void> }[] = [];
    let sequence = 0;
    for (const frame of frames) {
      for (const event of frame.events) {
        if (event.type === 'play') {
          actions.push({
            time: event.requested_at,
            sequence: sequence++,
            run: () => this.play(event.clip_id, event.requested_at, currentChartTime(), event.minimum_distance, rate)
          });
        } else if (event.type === 'startLoop') {
          actions.push({
            time: event.requested_at,
            sequence: sequence++,
            run: () => this.startLoop(event.instance_id, event.clip_id, event.requested_at, currentChartTime(), rate)
          });
        } else {
          actions.push({
            time: event.requested_at,
            sequence: sequence++,
            run: async () => this.stopLoop(event.instance_id, event.requested_at, currentChartTime(), rate)
          });
        }
      }
      for (const event of frame.scheduled) {
        actions.push({ time: event.time, sequence: sequence++, run: () => this.playScheduled(event, currentChartTime(), rate) });
      }
      for (const event of frame.loop_starts) {
        actions.push({ time: event.start_time, sequence: sequence++, run: () => this.startScheduledLoop(event, currentChartTime(), rate) });
      }
      for (const event of frame.loop_stops) {
        actions.push({ time: event.end_time, sequence: sequence++, run: async () => this.stopScheduledLoop(event, currentChartTime(), rate) });
      }
    }
    actions.sort((left, right) => left.time - right.time || left.sequence - right.sequence);
    for (const action of actions) await action.run();
  }

  stop(): void {
    for (const { source } of this.loopSources.values()) {
      try {
        source.stop();
      } catch {
        // A loop can have ended between a stop request and cleanup.
      }
    }
    this.loopSources.clear();
    this.loopStops.clear();
    this.lastPlay.clear();
  }

  setVolume(volume: number): void {
    if (this.output) this.output.gain.value = clampVolume(volume);
  }

  /** True when every available clip is already decoded. */
  get warmed(): boolean {
    return [...this.bindings.values()].every((binding) => !binding.available || this.clips.has(binding.name));
  }

  /** Pre-decode all available Watch SFX clips before playback starts to avoid first-hit stutter. */
  async preload(): Promise<void> {
    const names = [...new Set([...this.bindings.values()].filter((binding) => binding.available).map((binding) => binding.name))];
    await Promise.allSettled(names.map((name) => this.decode(name)));
  }

  private async play(
    clipId: number,
    startTime: number,
    chartTime: number,
    minimumDistance: number,
    playbackRate: number
  ): Promise<void> {
    await this.startClip(clipId, startTime, chartTime, minimumDistance, false, undefined, playbackRate);
  }

  private async playScheduled(event: ScheduledEffect, chartTime: number, playbackRate: number): Promise<void> {
    await this.startClip(event.clip_id, event.time, chartTime, event.minimum_distance, false, undefined, playbackRate);
  }

  private async startLoop(
    instanceId: number,
    clipId: number,
    startTime: number,
    chartTime: number,
    playbackRate: number
  ): Promise<void> {
    await this.startClip(clipId, startTime, chartTime, 0, true, instanceId, playbackRate);
  }

  private async startScheduledLoop(event: ScheduledLoopStart, chartTime: number, playbackRate: number): Promise<void> {
    await this.startClip(event.clip_id, event.start_time, chartTime, 0, true, event.instance_id, playbackRate);
  }

  private stopLoop(instanceId: number, endTime: number, chartTime: number, playbackRate: number): void {
    const loop = this.loopSources.get(instanceId);
    if (!loop) {
      this.loopStops.set(instanceId, endTime);
      return;
    }
    this.scheduleStop(loop.source, endTime, chartTime, playbackRate);
    this.loopSources.delete(instanceId);
  }

  private stopScheduledLoop(event: ScheduledLoopStop, chartTime: number, playbackRate: number): void {
    this.stopLoop(event.instance_id, event.end_time, chartTime, playbackRate);
  }

  private async startClip(
    clipId: number,
    startTime: number,
    chartTime: number,
    minimumDistance: number,
    loop: boolean,
    instanceId?: number,
    playbackRate = 1
  ): Promise<void> {
    const binding = this.bindings.get(clipId);
    if (!binding?.available) return;
    if (!Number.isFinite(startTime) || !Number.isFinite(minimumDistance)) return;
    const times = this.lastPlay.get(binding.name) ?? [];
    const previous = times.filter((time) => time <= startTime).at(-1);
    if (!loop && previous !== undefined && startTime - previous < Math.max(0, minimumDistance)) return;

    let buffer: AudioBuffer;
    const decodeStarted = this.context.currentTime;
    try {
      buffer = await this.decode(binding.name);
    } catch (error) {
      this.onError(`Watch sound ${binding.name}: ${messageOf(error)}`);
      return;
    }
    if (!(buffer.duration > 0)) return;
    chartTime += (this.context.currentTime - decodeStarted) * playbackRate;
    const lateBy = Math.max(0, chartTime - startTime);
    // Chart time already advances at playbackRate. Buffer offsets remain in
    // source seconds; scaling them again skips too much audio after a seek.
    const audioOffset = lateBy;
    if (!loop && audioOffset >= buffer.duration) return;
    if (times.length >= 100000) { this.onError('Watch sound event history exceeds the preview limit.'); return; }
    times.push(startTime);
    times.sort((a, b) => a - b);
    this.lastPlay.set(binding.name, times);

    const source = this.context.createBufferSource();
    source.buffer = buffer;
    source.loop = loop;
    if (!trySetPlaybackRate(source, playbackRate)) {
      return;
    }
    source.connect(this.output ?? this.destination);
    const when = this.context.currentTime + Math.max(0, startTime - chartTime) / playbackRate;
    const offset = loop ? audioOffset % buffer.duration : audioOffset;
    if (instanceId !== undefined) {
      const old = this.loopSources.get(instanceId);
      if (old) {
        try { old.source.stop(); } catch { /* already ended */ }
      }
      this.loopSources.set(instanceId, { source });
      source.onended = () => {
        if (this.loopSources.get(instanceId)?.source === source) this.loopSources.delete(instanceId);
      };
    }
    source.start(when, offset);
    if (instanceId !== undefined) {
      const endTime = this.loopStops.get(instanceId);
      if (endTime !== undefined) {
        this.loopStops.delete(instanceId);
        this.stopLoop(instanceId, endTime, chartTime, playbackRate);
      }
    }
  }

  private scheduleStop(source: AudioBufferSourceNode, endTime: number, chartTime: number, playbackRate: number): void {
    if (!Number.isFinite(endTime)) return;
    const when = this.context.currentTime + Math.max(0, endTime - chartTime) / playbackRate;
    try {
      source.stop(when);
    } catch {
      // A source may already have stopped naturally.
    }
  }

  private decode(name: string): Promise<AudioBuffer> {
    return this.clips.decode(this.client, this.context, name);
  }
}

/**
 * Decoded Watch SFX clips. The clips belong to the loaded resources, so one cache serves every
 * playback until they change; replace the cache (do not clear it) so that a decode still running
 * for the old resources cannot leak into the new ones.
 */
export class EffectClipCache {
  private readonly buffers = new Map<string, AudioBuffer>();
  private readonly pending = new Map<string, Promise<AudioBuffer>>();

  has(name: string): boolean {
    return this.buffers.has(name);
  }

  decode(client: RendererWorkerClient, context: BaseAudioContext, name: string): Promise<AudioBuffer> {
    const cached = this.buffers.get(name);
    if (cached) return Promise.resolve(cached);
    const running = this.pending.get(name);
    if (running) return running;
    const decode = client.effectClipBytes(name)
      .then((bytes) => context.decodeAudioData(bytes.slice(0)))
      .then((buffer) => {
        this.buffers.set(name, buffer);
        this.pending.delete(name);
        return buffer;
      }, (error: unknown) => {
        this.pending.delete(name);
        throw error;
      });
    this.pending.set(name, decode);
    return decode;
  }

  /** Decode every available clip ahead of playback. A clip that fails is reported when it is played. */
  async warm(client: RendererWorkerClient, context: BaseAudioContext): Promise<void> {
    const bindings = await client.effectClipBindings();
    const names = new Set(bindings.filter((binding) => binding.available).map((binding) => binding.name));
    await Promise.allSettled([...names].map((name) => this.decode(client, context, name)));
  }
}

function messageOf(value: unknown): string {
  return value instanceof Error ? value.message : String(value);
}

function clampVolume(volume: number): number {
  return Number.isFinite(volume) ? Math.min(1, Math.max(0, volume)) : 1;
}

// Keep the event union in this module visible to IDE users who inspect the
// audio backend without needing to know the generated Watch wire format.
export type { WatchAudioEvent };
