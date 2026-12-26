import assert from 'node:assert/strict';
import test from 'node:test';
import { exportTimeline, simulationSubstepTimes } from '../src/lib/renderer/offline-export.ts';
import { buildAtempoChain, estimatePcmBytes, LARGE_PCM_WARNING_BYTES, mixAudioBlock, type AudioVoice, type PcmClip } from '../src/lib/renderer/offline-audio.ts';
import { detectPreviewAudioRateRange, trySetPlaybackRate } from '../src/lib/renderer/audio-effects.ts';
import { DEFAULT_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED, PLAYBACK_SPEED_PRESETS } from '../src/lib/renderer/export-types.ts';

const SPEED_MATRIX = [
  1 / 128,
  0.01,
  0.125,
  0.25,
  0.5,
  0.75,
  1,
  1.5,
  2,
  16,
  128,
  0.333333,
  1.37
];

test('variable-speed constants match specification', () => {
  assert.equal(MIN_PLAYBACK_SPEED, 1 / 128);
  assert.equal(MAX_PLAYBACK_SPEED, 128);
  assert.equal(DEFAULT_PLAYBACK_SPEED, 1);
  assert.deepEqual(PLAYBACK_SPEED_PRESETS, [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2]);
});

test('exportTimeline supports full speed matrix with monotonic clamped watchTime', () => {
  const fps = 60;
  for (const speed of SPEED_MATRIX) {
    // Use short ranges for extreme slow motion to stay within browser 120,000 frame cap.
    const duration = speed < 0.05 ? 1 : 2;
    const timeline = exportTimeline(0, duration, fps, 0, speed);
    const expectedCount = speed === 1
      ? Math.ceil(duration * fps - 1e-8)
      : Math.max(1, Math.ceil((duration * fps) / speed - 1e-10));
    assert.equal(timeline.count, expectedCount, `frame count mismatch at speed=${speed}`);
    assert.equal(timeline.playbackSpeed, speed);
    assert.ok(timeline.outputDuration > 0);
    assert.equal(timeline.watchTime(0), timeline.watchStart);
    let prev = -1;
    const samples = Math.min(timeline.count, 100);
    for (let k = 0; k < samples; k++) {
      const t = timeline.watchTime(k);
      assert.ok(t >= prev, `watchTime went backwards at speed=${speed}, k=${k}`);
      assert.ok(t <= timeline.watchEnd, `watchTime exceeded watchEnd at speed=${speed}, k=${k}`);
      prev = t;
    }
    const lastT = timeline.watchTime(timeline.count - 1);
    assert.ok(lastT <= timeline.watchEnd);
    if (speed > 1 && speed / fps > 1 / 60) {
      assert.ok(timeline.substepsPerFrame > 1, `expected substeps at speed=${speed}`);
    } else {
      assert.equal(timeline.substepsPerFrame, 1, `unexpected substeps at speed=${speed}`);
    }
  }
});

test('exportTimeline rejects out-of-range playback speeds', () => {
  assert.throws(() => exportTimeline(0, 1, 60, 0, 0));
  assert.throws(() => exportTimeline(0, 1, 60, 0, -1));
  assert.throws(() => exportTimeline(0, 1, 60, 0, MIN_PLAYBACK_SPEED / 2));
  assert.throws(() => exportTimeline(0, 1, 60, 0, MAX_PLAYBACK_SPEED * 2));
  assert.throws(() => exportTimeline(0, 1, 60, 0, Number.NaN));
  assert.throws(() => exportTimeline(0, 1, 60, 0, Number.POSITIVE_INFINITY));
});

test('simulationSubstepTimes subdivides deltas larger than 1/60 s', () => {
  assert.deepEqual(simulationSubstepTimes(0, 0), []);
  assert.deepEqual(simulationSubstepTimes(1, 0.5), []);
  assert.deepEqual(simulationSubstepTimes(0, 1 / 120), [1 / 120]);
  const steps = simulationSubstepTimes(0, 1 / 15); // 4x 1/60
  assert.equal(steps.length, 4);
  assert.equal(steps[steps.length - 1], 1 / 15);
  for (let i = 1; i < steps.length; i++) {
    assert.ok(steps[i] - steps[i - 1] <= 1 / 60 + 1e-12);
  }
});

test('mixAudioBlock handles exact 1x, mute, pitch-shift, and preserve-pitch fallback across speed matrix', () => {
  // Ramp signal so different sample times produce distinct amplitudes.
  const rate = 48000;
  const data = new Float32Array(rate * 4);
  for (let i = 0; i < data.length; i++) data[i] = Math.min(0.9, (i / data.length) * 0.9);
  const clip: PcmClip = { sampleRate: rate, channels: [data] };
  const voices: AudioVoice[] = [{ clip, start: 0, end: 4, loop: false, gain: 1 }];

  // Mute returns pure silence
  const muted = mixAudioBlock(voices, 0, 0, 128, 2, 'mute');
  assert.equal(muted.length, 256);
  assert.ok(muted.every((s) => s === 0));

  // 1x preserves exact expression and emits no fallback warning
  let warned = false;
  const oneX = mixAudioBlock(voices, 0.5, 100, 64, 1, 'preserve-pitch', () => { warned = true; });
  assert.equal(warned, false);
  const oneXDefault = mixAudioBlock(voices, 0.5, 100, 64);
  assert.deepEqual(oneX, oneXDefault);

  // Non-1x preserve-pitch falls back with warning and matches pitch-shift output
  for (const speed of SPEED_MATRIX) {
    if (speed === 1) continue;
    const warnings: string[] = [];
    const pp = mixAudioBlock(voices, 0, 0, 64, speed, 'preserve-pitch', (msg) => warnings.push(msg));
    const ps = mixAudioBlock(voices, 0, 0, 64, speed, 'pitch-shift');
    assert.equal(warnings.length, 1, `expected warning at speed=${speed}`);
    assert.deepEqual(pp, ps, `preserve-pitch fallback should match pitch-shift at speed=${speed}`);
    // At sample index 40, time = (40 / 48000) * speed; verify monotonicity with speed for in-range samples.
    const sampleVal = ps[40 * 2];
    const expectedTime = (40 / rate) * speed;
    if (expectedTime < 3.9) {
      const expectedVal = Math.min(0.9, (expectedTime / 4) * 0.9);
      assert.ok(Math.abs(sampleVal - expectedVal) < 1e-4, `sample mismatch at speed=${speed}: got ${sampleVal}, expected ${expectedVal}`);
    }
  }
});

test('buildAtempoChain decomposes extreme speeds into [0.5, 2.0] stages', () => {
  for (const speed of SPEED_MATRIX) {
    const chain = buildAtempoChain(speed);
    assert.ok(chain.length >= 1 && chain.length <= 7);
    let product = 1;
    for (const stage of chain) {
      const match = /^atempo=([0-9.]+)$/.exec(stage);
      assert.ok(match, `invalid atempo stage: ${stage}`);
      const factor = Number(match[1]);
      assert.ok(factor >= 0.5 - 1e-9 && factor <= 2.0 + 1e-9, `stage out of [0.5, 2.0]: ${factor}`);
      product *= factor;
    }
    assert.ok(Math.abs(product - speed) / speed < 1e-4, `chain product ${product} != ${speed}`);
  }
});

test('estimatePcmBytes triggers large-PCM warning above 512 MiB', () => {
  assert.ok(estimatePcmBytes(120) < LARGE_PCM_WARNING_BYTES);
  assert.ok(estimatePcmBytes(120 * 128) > LARGE_PCM_WARNING_BYTES);
});

test('detectPreviewAudioRateRange and trySetPlaybackRate handle browser bounds safely', () => {
  assert.deepEqual(detectPreviewAudioRateRange('Mozilla/5.0 Chrome/120.0'), { min: 0.0625, max: 16 });
  assert.deepEqual(detectPreviewAudioRateRange('Mozilla/5.0 Firefox/120.0'), { min: 0.25, max: 4 });
  assert.deepEqual(detectPreviewAudioRateRange('Mozilla/5.0 Version/17.0 Safari/605.1.15'), { min: 0.5, max: 2 });

  const mediaEl = { playbackRate: 1 };
  assert.equal(trySetPlaybackRate(mediaEl, 2), true);
  assert.equal(mediaEl.playbackRate, 2);

  const paramNode = { playbackRate: { value: 1 } };
  assert.equal(trySetPlaybackRate(paramNode, 0.5), true);
  assert.equal(paramNode.playbackRate.value, 0.5);

  const throwing = {
    get playbackRate() { return 1; },
    set playbackRate(_v: number) { throw new Error('NotSupportedError'); }
  };
  assert.equal(trySetPlaybackRate(throwing, 128), false);
  assert.equal(trySetPlaybackRate(mediaEl, Number.NaN), false);
});
