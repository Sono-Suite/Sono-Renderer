import type { FrameAudioEvents } from './client';
import { DEFAULT_PLAYBACK_SPEED, type AudioSpeedMode } from './export-types.ts';

export type PcmClip = { sampleRate: number; channels: Float32Array[] };
export type AudioVoice = { clip: PcmClip; start: number; end: number; loop: boolean; gain: number };
export const EXPORT_AUDIO_RATE = 48000;
export const LARGE_PCM_WARNING_BYTES = 512 * 1024 * 1024;

/** Build an FFmpeg `atempo` filter chain decomposing any positive speed into [0.5, 2.0] stages. */
export function buildAtempoChain(speed: number): string[] {
  if (!Number.isFinite(speed) || speed <= 0) throw new Error('Playback speed must be finite and positive.');
  const stages: string[] = [];
  let remaining = speed;
  while (remaining < 0.5) {
    stages.push('atempo=0.5');
    remaining /= 0.5;
  }
  while (remaining > 2.0) {
    stages.push('atempo=2.0');
    remaining /= 2.0;
  }
  if (Math.abs(remaining - 1) > 1e-12 || stages.length === 0) {
    stages.push(`atempo=${remaining.toFixed(6).replace(/\.?0+$/, '')}`);
  }
  return stages;
}

/** Estimate uncompressed stereo f32le PCM bytes for the rendered output duration. */
export function estimatePcmBytes(outputDurationSeconds: number, sampleRate = EXPORT_AUDIO_RATE, channels = 2): number {
  if (!Number.isFinite(outputDurationSeconds) || outputDurationSeconds <= 0) return 0;
  return Math.ceil(outputDurationSeconds * sampleRate - 1e-8) * channels * 4;
}

export function pcmClip(buffer: AudioBuffer): PcmClip {
  return { sampleRate: buffer.sampleRate, channels: Array.from({ length: buffer.numberOfChannels }, (_, index) => buffer.getChannelData(index)) };
}

/** Build the immutable Watch-time mix plan before producing bounded PCM blocks. */
export function buildAudioPlan(frames: FrameAudioEvents[], clips: Map<number, PcmClip>, volume: number, bgm?: PcmClip, bgmOffset = 0, bgmVolume = 1): AudioVoice[] {
  const candidates: { clipId: number; start: number; distance: number; loop: boolean; instance?: number }[] = [];
  const stops = new Map<number, number[]>();
  const addStop = (id: number, time: number) => stops.set(id, [...(stops.get(id) ?? []), time]);
  for (const frame of frames) {
    for (const event of frame.events) {
      if (event.type === 'play') candidates.push({ clipId: event.clip_id, start: event.requested_at, distance: event.minimum_distance, loop: false });
      else if (event.type === 'startLoop') candidates.push({ clipId: event.clip_id, start: event.requested_at, distance: 0, loop: true, instance: event.instance_id });
      else addStop(event.instance_id, event.requested_at);
    }
    for (const event of frame.scheduled) candidates.push({ clipId: event.clip_id, start: event.time, distance: event.minimum_distance, loop: false });
    for (const event of frame.loop_starts) candidates.push({ clipId: event.clip_id, start: event.start_time, distance: 0, loop: true, instance: event.instance_id });
    for (const event of frame.loop_stops) addStop(event.instance_id, event.end_time);
  }
  const voices: AudioVoice[] = [];
  const last = new Map<PcmClip, number>();
  candidates.sort((a, b) => a.start - b.start);
  for (const event of candidates) {
    const clip = clips.get(event.clipId);
    if (!clip || !Number.isFinite(event.start) || !Number.isFinite(event.distance) || clip.channels.length === 0) continue;
    if (!event.loop && event.start - (last.get(clip) ?? -Infinity) < Math.max(0, event.distance)) continue;
    last.set(clip, event.start);
    const duration = clip.channels[0].length / clip.sampleRate;
    const end = event.loop
      ? Math.min(...(stops.get(event.instance!) ?? []).filter((time) => time >= event.start), Infinity)
      : event.start + duration;
    voices.push({ clip, start: event.start, end, loop: event.loop, gain: volume });
  }
  if (bgm) voices.push({ clip: bgm, start: -bgmOffset, end: bgm.channels[0].length / bgm.sampleRate - bgmOffset, loop: false, gain: bgmVolume });
  return voices;
}

/**
 * Sample-domain mixing: chart time is independent of rendering wall time.
 *
 * Variable-speed modes:
 * - `playbackSpeed === 1`: preserves the exact 1× expression `watchStart + (sampleStart + index) / EXPORT_AUDIO_RATE`.
 * - `'mute'`: returns silence.
 * - `'pitch-shift'`: resamples directly via linear interpolation at `watchStart + ((sampleStart + index) / EXPORT_AUDIO_RATE) * speed`.
 *   Note: linear interpolation aliases without band-limiting when `speed > 1×`.
 * - `'preserve-pitch'`: when FFmpeg `atempo` post-processing is not invoked externally,
 *   falls back to `'pitch-shift'` resampling and callers can invoke `onWarning` / `buildAtempoChain(speed)`.
 */
export function mixAudioBlock(
  voices: AudioVoice[],
  watchStart: number,
  sampleStart: number,
  count: number,
  playbackSpeed = DEFAULT_PLAYBACK_SPEED,
  audioSpeedMode: AudioSpeedMode = 'preserve-pitch',
  onWarning?: (message: string) => void
): Float32Array<ArrayBuffer> {
  const output = new Float32Array(count * 2);
  if (audioSpeedMode === 'mute') return output;
  const speed = Number.isFinite(playbackSpeed) && playbackSpeed > 0 ? playbackSpeed : 1;
  const isOneX = speed === 1;
  if (!isOneX && audioSpeedMode === 'preserve-pitch' && onWarning) {
    onWarning(`Pitch-preserving audio stretching (${buildAtempoChain(speed).join(',')}) requires FFmpeg/WASM; falling back to pitch-shift linear resampling.`);
  }
  const blockStart = isOneX
    ? watchStart + sampleStart / EXPORT_AUDIO_RATE
    : watchStart + (sampleStart / EXPORT_AUDIO_RATE) * speed;
  const blockEnd = isOneX
    ? blockStart + count / EXPORT_AUDIO_RATE
    : watchStart + ((sampleStart + count) / EXPORT_AUDIO_RATE) * speed;
  for (const voice of voices) {
    if (voice.end <= blockStart || voice.start >= blockEnd || voice.gain === 0) continue;
    const length = voice.clip.channels[0].length;
    if (length === 0) continue;
    for (let index = 0; index < count; index++) {
      const time = isOneX
        ? watchStart + (sampleStart + index) / EXPORT_AUDIO_RATE
        : watchStart + ((sampleStart + index) / EXPORT_AUDIO_RATE) * speed;
      if (time < voice.start || time >= voice.end) continue;
      let position = (time - voice.start) * voice.clip.sampleRate;
      if (voice.loop) position %= length;
      const left = Math.floor(position);
      if (left < 0 || left >= length) continue;
      const right = voice.loop ? (left + 1) % length : Math.min(left + 1, length - 1);
      const fraction = position - left;
      for (let channel = 0; channel < 2; channel++) {
        const samples = voice.clip.channels[Math.min(channel, voice.clip.channels.length - 1)];
        output[index * 2 + channel] += (samples[left] * (1 - fraction) + samples[right] * fraction) * voice.gain;
      }
    }
  }
  for (let index = 0; index < output.length; index++) output[index] = Math.max(-1, Math.min(1, output[index]));
  return output;
}
