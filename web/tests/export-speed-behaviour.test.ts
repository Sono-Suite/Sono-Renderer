import assert from 'node:assert/strict';
import test from 'node:test';
import { exportTimeline } from '../src/lib/renderer/offline-export.ts';
import { EXPORT_AUDIO_RATE, mixAudioBlock, type AudioVoice, type PcmClip } from '../src/lib/renderer/offline-audio.ts';

// Behavioural checks for variable-speed browser export: the frame timeline and the audio mix that the
// export runtime (worker-export.ts) uses for playbackSpeed and audioSpeedMode.

/** A clip whose left channel ramps 0, 1e-6, 2e-6, ... so an output sample's source position is readable. */
function rampClip(seconds: number): PcmClip {
  const length = Math.round(seconds * EXPORT_AUDIO_RATE);
  const left = new Float32Array(length);
  for (let index = 0; index < length; index++) left[index] = index * 1e-6;
  return { sampleRate: EXPORT_AUDIO_RATE, channels: [left, left] };
}

const voice = (clip: PcmClip, start = 0, end = 1000): AudioVoice => ({ clip, start, end, loop: false, gain: 1 });

test('1x timeline keeps the frame count of the selected range', () => {
  const timeline = exportTimeline(0, 2, 60, 0, 1);
  assert.equal(timeline.count, 120);
  assert.equal(timeline.outputCount, 120);
  assert.equal(timeline.outputDuration, 2);
});

test('0.5x doubles and 2x halves the output frame count for the same chart range', () => {
  assert.equal(exportTimeline(0, 2, 60, 0, 0.5).count, 240, '0.5x plays slower, so twice the frames');
  assert.equal(exportTimeline(0, 2, 60, 0, 2).count, 60, '2x plays faster, so half the frames');
  assert.equal(exportTimeline(0, 2, 60, 0, 0.5).outputDuration, 4);
  assert.equal(exportTimeline(0, 2, 60, 0, 2).outputDuration, 1);
});

test('each output frame maps to the watch time the playback speed dictates', () => {
  const timeline = exportTimeline(1, 3, 60, 0, 2);
  assert.equal(timeline.watchTime(0), 1);
  assert.ok(Math.abs(timeline.watchTime(30) - (1 + 30 * 2 / 60)) < 1e-12, 'frame 30 is 1 s of watch time after the start at 2x');
  assert.equal(timeline.watchTime(timeline.count * 10), timeline.watchEnd, 'watch time never passes the chart end');
});

test('audio sample count matches the output duration at 0.5x and 2x', () => {
  for (const [speed, expectedSeconds] of [[0.5, 4], [2, 1]] as const) {
    const timeline = exportTimeline(0, 2, 60, 0, speed);
    const outputSamples = Math.ceil(timeline.outputDuration * EXPORT_AUDIO_RATE - 1e-8);
    assert.equal(outputSamples, expectedSeconds * EXPORT_AUDIO_RATE, `speed ${speed}`);
    const block = mixAudioBlock([voice(rampClip(2))], timeline.watchStart, 0, 960, speed, 'preserve-pitch');
    assert.equal(block.length, 960 * 2, 'one stereo block carries 960 frames');
  }
});

test('mute produces silence at every speed', () => {
  for (const speed of [0.5, 1, 2]) {
    const block = mixAudioBlock([voice(rampClip(2))], 0, 0, 960, speed, 'mute');
    assert.ok(block.every((value) => value === 0), `mute at ${speed}x must be silent`);
  }
});

test('2x audio reads the source twice as fast as 1x; the sample index maps to watch time', () => {
  const clip = rampClip(2);
  const fast = mixAudioBlock([voice(clip)], 0, 0, 10, 2, 'pitch-shift');
  // Output sample i sits at watch time 2*i/48000, i.e. source sample 2*i.
  for (let index = 0; index < 10; index++) {
    assert.ok(Math.abs(fast[index * 2] - 2 * index * 1e-6) < 1e-7, `sample ${index} at 2x`);
  }
});

test('preserve-pitch at a non-1x speed reports that it falls back to linear resampling', () => {
  const warnings: string[] = [];
  mixAudioBlock([voice(rampClip(2))], 0, 0, 16, 2, 'preserve-pitch', (message) => warnings.push(message));
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /falling back to pitch-shift/);
});

test('1x output is unchanged by the speed and mode arguments', () => {
  const voices = [voice(rampClip(2), 0.25, 1)];
  const defaults = mixAudioBlock(voices, 0, 0, 480);
  const explicit = mixAudioBlock(voices, 0, 0, 480, 1, 'preserve-pitch');
  assert.deepEqual(explicit, defaults);
  const warnings: string[] = [];
  mixAudioBlock(voices, 0, 0, 480, 1, 'preserve-pitch', (message) => warnings.push(message));
  assert.deepEqual(warnings, [], 'no warning at 1x');
});

test('the timeline rejects speeds outside the supported range', () => {
  assert.throws(() => exportTimeline(0, 2, 60, 0, 0), /Playback speed/);
  assert.throws(() => exportTimeline(0, 2, 60, 0, 129), /Playback speed/);
});
