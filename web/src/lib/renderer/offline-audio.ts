import type { FrameAudioEvents } from './client';

export type PcmClip = { sampleRate: number; channels: Float32Array[] };
export type AudioVoice = { clip: PcmClip; start: number; end: number; loop: boolean; gain: number };
export const EXPORT_AUDIO_RATE = 48000;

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

/** Sample-domain mixing: chart time is independent of rendering wall time. */
export function mixAudioBlock(voices: AudioVoice[], watchStart: number, sampleStart: number, count: number): Float32Array<ArrayBuffer> {
  const output = new Float32Array(count * 2);
  const blockStart = watchStart + sampleStart / EXPORT_AUDIO_RATE;
  const blockEnd = blockStart + count / EXPORT_AUDIO_RATE;
  for (const voice of voices) {
    if (voice.end <= blockStart || voice.start >= blockEnd || voice.gain === 0) continue;
    const length = voice.clip.channels[0].length;
    if (length === 0) continue;
    for (let index = 0; index < count; index++) {
      const time = watchStart + (sampleStart + index) / EXPORT_AUDIO_RATE;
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
