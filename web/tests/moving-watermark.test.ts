import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_MOVING_SETTINGS, hexToRgba, movingFieldsFor, movingSettingsFromJson, movingWatermarkError, movingWatermarkJson, movingWatermarkReady, type MovingWatermarkSettings
} from '../src/lib/renderer/components/moving-watermark.ts';
import { watermarkRuntimeConfigJson, DEFAULT_WATERMARK_RUNTIME_SETTINGS } from '../src/lib/renderer/components/watermark-runtime.ts';

const base = (over: Partial<MovingWatermarkSettings> = {}): MovingWatermarkSettings => ({ ...DEFAULT_MOVING_SETTINGS, ...over });

test('movement shows only its own controls', () => {
  assert.deepEqual(movingFieldsFor('static'), { velocity: false, boundary: false, points: false, interval: false, interpolation: false });
  assert.equal(movingFieldsFor('linear').velocity, true);
  assert.equal(movingFieldsFor('linear').points, false);
  assert.equal(movingFieldsFor('waypoints').points, true);
  assert.equal(movingFieldsFor('random-waypoints').interval, true);
  assert.equal(movingFieldsFor('random-waypoints').points, false);
});

test('moving settings map to the renderer serde shape', () => {
  const json = movingWatermarkJson(base({ movement: 'linear', velocityX: 0.5, boundary: 'wrap', color: '#ff8000', anchor: 'bottom-right', animated: true, untilEnd: false, durationSeconds: 5, layer: 'topmost' }), true);
  assert.deepEqual(json.movement, { kind: 'linear', velocity: [0.5, 0.06], boundary: 'wrap' });
  assert.deepEqual(json.color, [255, 128, 0, 255]);
  assert.equal(json.anchor, 'bottom-right');
  assert.deepEqual(json.timing, { start_time: 0, duration: 5, repeat: false });
  assert.equal((json.animation as { period_seconds: number }).period_seconds, 4);
  assert.equal(json.layer, 'topmost');
  assert.equal(json.enabled, true);
});

test('random waypoints and until-end timing serialise as the renderer expects', () => {
  const json = movingWatermarkJson(base({ movement: 'random-waypoints', segmentSeconds: 3, interpolation: 'smooth-step' }), true);
  assert.deepEqual(json.movement, { kind: 'random-waypoints', segment_seconds: 3, interpolation: 'smooth-step' });
  assert.deepEqual((json.timing as { duration: unknown }).duration, null);
  assert.equal(json.animation, null);
});

test('a profile moving object round-trips through the UI settings', () => {
  const settings = base({ movement: 'waypoints', points: [[0.1, 0.2], [0.9, 0.3]], segmentSeconds: 4, interpolation: 'smooth-step', color: '#123456', fontSize: 64, layer: 'before-gameplay-ui' });
  const parsed = movingSettingsFromJson(movingWatermarkJson(settings, true));
  assert.ok(!('error' in parsed));
  assert.equal(parsed.enabled, true);
  assert.deepEqual(parsed.settings.points, settings.points);
  assert.equal(parsed.settings.color, '#123456');
  assert.equal(parsed.settings.fontSize, 64);
  assert.equal(parsed.settings.layer, 'before-gameplay-ui');
  assert.equal(parsed.settings.interpolation, 'smooth-step');
});

test('unknown enum values in a profile are reported, not silently changed', () => {
  assert.ok('error' in movingSettingsFromJson({ layer: 'behind-everything' }));
  assert.ok('error' in movingSettingsFromJson({ movement: { kind: 'orbit' } }));
  assert.ok('error' in movingSettingsFromJson({ anchor: 'middle' }));
  assert.ok('error' in movingSettingsFromJson(undefined));
});

test('image content is sent only once its PNG is loaded, otherwise the layer is left off', () => {
  const pending = base({ contentKind: 'image', imageAssetId: 'logo.png', imageLoaded: false });
  assert.equal(movingWatermarkReady(pending), false);
  const config = JSON.parse(watermarkRuntimeConfigJson({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, movingEnabled: true, moving: pending }));
  assert.equal(config.moving.enabled, false);
  assert.equal(config.moving.content.kind, 'text');
  assert.deepEqual(config.assets, {});
  const loaded = base({ contentKind: 'image', imageAssetId: 'logo.png', imageLoaded: true });
  const ready = JSON.parse(watermarkRuntimeConfigJson({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, movingEnabled: true, moving: loaded }));
  assert.equal(ready.moving.enabled, true);
  assert.deepEqual(ready.moving.content, { kind: 'image', asset: 'logo.png', source: [0, 0, 1, 1] });
  assert.deepEqual(ready.assets, { 'logo.png': 'logo.png' });
  const profile = JSON.parse(watermarkRuntimeConfigJson({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, movingEnabled: true, moving: pending }, { profile: true }));
  assert.deepEqual(profile.moving.content, { kind: 'image', asset: 'logo.png', source: [0, 0, 1, 1] });
  assert.deepEqual(profile.assets, { 'logo.png': 'logo.png' });
});

test('validation names the first problem', () => {
  assert.match(movingWatermarkError(base({ text: '   ' })) ?? '', /needs text/);
  assert.match(movingWatermarkError(base({ fontSize: 2 })) ?? '', /size/);
  assert.match(movingWatermarkError(base({ color: 'red' })) ?? '', /#rrggbb/);
  assert.equal(movingWatermarkError(base()), null);
});

test('hex colours convert to renderer RGBA and invalid input falls back to white', () => {
  assert.deepEqual(hexToRgba('#0a0b0c'), [10, 11, 12, 255]);
  assert.deepEqual(hexToRgba('nope'), [255, 255, 255, 255]);
});

test('blank moving text does not reach the renderer while the layer is off', () => {
  const json = watermarkRuntimeConfigJson({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, movingEnabled: false, movingText: '', moving: base({ text: '  ' }) });
  assert.equal(JSON.parse(json).moving.enabled, false);
  assert.equal(JSON.parse(json).moving.content.text, DEFAULT_MOVING_SETTINGS.text);
});

test('an imported profile keeps position, bounds, image height and every waypoint', () => {
  const source = {
    ...movingWatermarkJson(base({ startX: 0.9, startY: 0.1, bounds: [0, 0, 1, 1], imageHeight: 64 }), true),
    movement: { kind: 'waypoints', points: [[0, 0], [0.5, 0.5], [1, 1]], segment_seconds: 2, interpolation: 'linear', repeat: true }
  };
  const parsed = movingSettingsFromJson(source);
  assert.ok(!('error' in parsed));
  const out = movingWatermarkJson(parsed.settings, true) as any;
  assert.deepEqual(out.start, [0.9, 0.1]);
  assert.deepEqual(out.bounds, [0, 0, 1, 1]);
  assert.equal(out.image_height, 64);
  assert.equal(out.movement.points.length, 3);
});
