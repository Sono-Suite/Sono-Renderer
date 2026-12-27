import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import test from 'node:test';
import {
  DEFAULT_HARDWARE_ACCELERATION,
  resolveHardwareAccelerationPreference,
} from '../src/lib/renderer/export-types.ts';
import { probeVideoEncoderConfig } from '../src/lib/renderer/video-codec-probe.ts';

const webRoot = resolve(import.meta.dirname, '..');
const pagePath = resolve(webRoot, 'src/routes/(site)/_site/renderer/+page.svelte');
const workerExportPath = resolve(webRoot, 'src/lib/renderer/worker-export.ts');

test('browser export defaults to prefer-hardware and resolves only unknown values to that default', () => {
  assert.equal(DEFAULT_HARDWARE_ACCELERATION, 'prefer-hardware');
  assert.equal(resolveHardwareAccelerationPreference(undefined), 'prefer-hardware');
  assert.equal(resolveHardwareAccelerationPreference(null), 'prefer-hardware');
  assert.equal(resolveHardwareAccelerationPreference('hard-required'), 'prefer-hardware');
  assert.equal(resolveHardwareAccelerationPreference(42), 'prefer-hardware');
});

test('explicit user selections are preserved, including no-preference and prefer-software', () => {
  assert.equal(resolveHardwareAccelerationPreference('no-preference'), 'no-preference');
  assert.equal(resolveHardwareAccelerationPreference('prefer-software'), 'prefer-software');
  assert.equal(resolveHardwareAccelerationPreference('prefer-hardware'), 'prefer-hardware');
});

test('page initial export preference and worker export both use the shared default', () => {
  const page = readFileSync(pagePath, 'utf8');
  assert.match(page, /let exportHardware = \$state<ExportSettings\['hardwareAcceleration'\]>\(defaultSettingValue<ExportSettings\['hardwareAcceleration'\]>\('exportHardware'\)\);/);
  assert.doesNotMatch(page, /let exportHardware = \$state<[^>]*>\('no-preference'\)/);
  const worker = readFileSync(workerExportPath, 'utf8');
  assert.match(worker, /hardwareAcceleration: resolveHardwareAccelerationPreference\(settings\.hardwareAcceleration\)/);
});

test('saved-settings restore keeps persisted no-preference and prefer-software and ignores invalid values', () => {
  const page = readFileSync(pagePath, 'utf8');
  assert.match(page, /if \(validateSettingValue\('exportHardware', p\.exportHardware\) === null\) exportHardware = p\.exportHardware as typeof exportHardware;/);
});

test('probe with default hardware preference tries prefer-hardware first and falls back to no-preference', async () => {
  const seen: Array<{ codec: string; hardwareAcceleration: string; latencyMode: string }> = [];
  const chosen = await probeVideoEncoderConfig(
    { width: 1920, height: 1080, fps: 60, bitrate: 8_000_000, directMp4: true, software: false, videoCodec: 'avc' },
    async (config) => {
      seen.push({ codec: config.codec, hardwareAcceleration: config.hardwareAcceleration ?? '', latencyMode: config.latencyMode ?? '' });
      // Hardware is unsupported: the software fallback must be used, not a failure.
      return { supported: config.hardwareAcceleration === 'no-preference' };
    },
  );
  assert.equal(chosen?.hardwareAcceleration, 'no-preference');
  assert.equal(seen[0].hardwareAcceleration, 'prefer-hardware');
  assert.ok(seen.some((entry) => entry.hardwareAcceleration === 'no-preference'));
});

test('probe with hardware available selects prefer-hardware and never requires it', async () => {
  const chosen = await probeVideoEncoderConfig(
    { width: 1280, height: 720, fps: 30, bitrate: 4_000_000, directMp4: true, software: false, videoCodec: 'avc' },
    async () => ({ supported: true }),
  );
  assert.equal(chosen?.hardwareAcceleration, 'prefer-hardware');
  assert.equal(chosen?.latencyMode, 'quality');
});

test('explicit no-preference and prefer-software never probe prefer-hardware', async () => {
  for (const preference of ['no-preference', 'prefer-software'] as const) {
    const seen: string[] = [];
    await probeVideoEncoderConfig(
      { width: 640, height: 360, fps: 30, bitrate: 2_000_000, directMp4: false, software: false, videoCodec: 'vp9', hardwareAcceleration: preference },
      async (config) => {
        seen.push(config.hardwareAcceleration ?? '');
        return { supported: false };
      },
    );
    assert.ok(!seen.includes('prefer-hardware'), `${preference} must not probe prefer-hardware`);
    if (preference === 'no-preference') assert.ok(seen.every((value) => value === 'no-preference'));
  }
});
