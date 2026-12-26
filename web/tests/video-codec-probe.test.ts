import assert from 'node:assert/strict';
import test from 'node:test';
import {
  h264CodecCandidates,
  probeVideoEncoderConfig,
  selectH264LevelHex,
  videoCodecCandidates,
} from '../src/lib/renderer/video-codec-probe.ts';

test('selectH264LevelHex selects the lowest valid H.264 level for common resolutions', () => {
  assert.equal(selectH264LevelHex(1280, 720, 30), '1F');   // Level 3.1
  assert.equal(selectH264LevelHex(1920, 1080, 60), '2A');  // Level 4.2
  assert.equal(selectH264LevelHex(2560, 1440, 60), '33');  // Level 5.1
  assert.equal(selectH264LevelHex(3840, 2160, 60), '34');  // Level 5.2
});

test('h264CodecCandidates orders High -> Main -> Baseline with avc1.420034 fallback', () => {
  assert.deepEqual(h264CodecCandidates(1280, 720, 30), [
    'avc1.64001F',
    'avc1.4D001F',
    'avc1.42001F',
    'avc1.420034',
  ]);
  assert.deepEqual(h264CodecCandidates(1920, 1080, 60), [
    'avc1.64002A',
    'avc1.4D002A',
    'avc1.42002A',
    'avc1.420034',
  ]);
  assert.deepEqual(h264CodecCandidates(2560, 1440, 60), [
    'avc1.640033',
    'avc1.4D0033',
    'avc1.420033',
    'avc1.420034',
  ]);
  assert.deepEqual(h264CodecCandidates(3840, 2160, 60), [
    'avc1.640034',
    'avc1.4D0034',
    'avc1.420034',
  ]);
});

test('videoCodecCandidates preserves WebM VP9/VP8 selection', () => {
  assert.deepEqual(
    videoCodecCandidates({ width: 1920, height: 1080, fps: 60, directMp4: false, software: false, videoCodec: 'vp8' }),
    ['vp8'],
  );
  assert.deepEqual(
    videoCodecCandidates({ width: 1920, height: 1080, fps: 60, directMp4: false, software: false, videoCodec: 'vp9' }),
    ['vp09.00.10.08', 'vp8'],
  );
});

test('probeVideoEncoderConfig prefers quality over realtime and falls back hardwareAcceleration to no-preference', async () => {
  const seen: Array<{ codec: string; latencyMode?: LatencyMode; hardwareAcceleration?: HardwarePreference }> = [];
  const chosen = await probeVideoEncoderConfig(
    {
      width: 1920,
      height: 1080,
      fps: 60,
      bitrate: 8_000_000,
      hardwareAcceleration: 'prefer-hardware',
      directMp4: true,
      software: false,
      videoCodec: 'avc',
    },
    async (config) => {
      seen.push({
        codec: config.codec,
        latencyMode: config.latencyMode,
        hardwareAcceleration: config.hardwareAcceleration,
      });
      return {
        supported:
          config.hardwareAcceleration === 'no-preference' &&
          config.latencyMode === 'realtime' &&
          config.codec === 'avc1.4D002A',
      };
    },
  );

  assert.equal(chosen?.codec, 'avc1.4D002A');
  assert.equal(chosen?.latencyMode, 'realtime');
  assert.equal(chosen?.hardwareAcceleration, 'no-preference');
  assert.deepEqual(seen.slice(0, 4), [
    { codec: 'avc1.64002A', latencyMode: 'quality', hardwareAcceleration: 'prefer-hardware' },
    { codec: 'avc1.4D002A', latencyMode: 'quality', hardwareAcceleration: 'prefer-hardware' },
    { codec: 'avc1.42002A', latencyMode: 'quality', hardwareAcceleration: 'prefer-hardware' },
    { codec: 'avc1.420034', latencyMode: 'quality', hardwareAcceleration: 'prefer-hardware' },
  ]);
  const firstNoPrefIndex = seen.findIndex((entry) => entry.hardwareAcceleration === 'no-preference');
  assert.equal(firstNoPrefIndex, 8);
  assert.equal(seen[firstNoPrefIndex].latencyMode, 'quality');
});
