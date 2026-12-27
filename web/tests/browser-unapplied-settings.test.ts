import test from 'node:test';
import assert from 'node:assert/strict';
import { API_PROTOCOL_VERSION, type RenderConfigPayload } from '../src/lib/renderer/api-contract.ts';
import { findUnappliedBrowserSettings } from '../src/lib/renderer/browser-adapter.ts';
import { browserDefaultSettingValue } from '../src/lib/renderer/settings-schema.ts';

function config(overrides: Partial<RenderConfigPayload> = {}): RenderConfigPayload {
  return {
    protocolVersion: API_PROTOCOL_VERSION,
    backend: 'cpu',
    executionMode: 'interpreter',
    width: browserDefaultSettingValue<number>('width'),
    height: browserDefaultSettingValue<number>('height'),
    fps: 60,
    startTime: 0,
    duration: 1,
    wholeChart: false,
    videoCrf: browserDefaultSettingValue<number>('videoCrf'),
    playbackSpeed: 1,
    audioSpeedMode: 'preserve-pitch',
    hudMode: 'faithful',
    bgmVolume: browserDefaultSettingValue<number>('bgmVolume'),
    sfxVolume: browserDefaultSettingValue<number>('sfxVolume'),
    mvEnabled: false,
    mvBackground: 100,
    hwMvDecode: browserDefaultSettingValue<boolean>('hwMvDecode'),
    hwVideoEncode: browserDefaultSettingValue<boolean>('hwVideoEncode'),
    experimentalVmEnabled: false,
    ...overrides
  } as RenderConfigPayload;
}

test('browser-default configuration reports no unapplied fields', () => {
  assert.deepEqual(findUnappliedBrowserSettings(config()), []);
});

test('non-default values the browser setSettings does not apply are reported by name', () => {
  const unapplied = findUnappliedBrowserSettings(
    config({ width: 1920, height: 1080, videoCrf: 30, bgmVolume: 0.5, sfxVolume: 0, playbackSpeed: 2, audioSpeedMode: 'pitch-shift' })
  );
  assert.deepEqual(unapplied, ['width', 'height', 'videoCrf', 'bgmVolume', 'sfxVolume', 'playbackSpeed', 'audioSpeedMode']);
});

test('hardware flags are reported only when they differ from the browser default', () => {
  const flipped = !browserDefaultSettingValue<boolean>('hwVideoEncode');
  assert.deepEqual(findUnappliedBrowserSettings(config({ hwVideoEncode: flipped })), ['hwVideoEncode']);
});
