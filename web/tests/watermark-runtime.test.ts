import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_WATERMARK_RUNTIME_SETTINGS,
  watermarkRuntimeConfigJson,
  watermarkRuntimeError,
  watermarkRuntimeIsDefault
} from '../src/lib/renderer/components/watermark-runtime.ts';
import { browserDefaultSettingValue, browserSettingStatus, defaultSettingValue } from '../src/lib/renderer/settings-schema.ts';

test('watermark controls serialize to the renderer WatermarkConfig shape', () => {
  const json = JSON.parse(watermarkRuntimeConfigJson({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, movingEnabled: true, movingText: '  Hello  ' }));
  assert.equal(json.enabled, true);
  assert.equal(json.attribution.font_size, 27);
  assert.equal(json.attribution.opacity, 0.72);
  assert.equal(json.attribution.font, null);
  assert.equal(json.moving.enabled, true);
  assert.deepEqual(json.moving.content, { kind: 'text', text: 'Hello' });
});

test('watermark validation rejects out-of-range controls before anything is sent', () => {
  assert.match(watermarkRuntimeError({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, attributionFontSize: 5 }) ?? '', /6 and 96/);
  assert.match(watermarkRuntimeError({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, attributionOpacity: 1.5 }) ?? '', /between 0 and 1/);
  assert.match(watermarkRuntimeError({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, movingEnabled: true, movingText: '   ' }) ?? '', /needs text/);
  assert.match(watermarkRuntimeError({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, movingEnabled: true, movingText: 'a\nb' }) ?? '', /single line/);
  assert.equal(watermarkRuntimeError(DEFAULT_WATERMARK_RUNTIME_SETTINGS), null);
});

test('default watermark controls are recognised so stale bundles only warn when values differ', () => {
  assert.equal(watermarkRuntimeIsDefault(DEFAULT_WATERMARK_RUNTIME_SETTINGS), true);
  assert.equal(watermarkRuntimeIsDefault({ ...DEFAULT_WATERMARK_RUNTIME_SETTINGS, attributionFontSize: 30 }), false);
});

test('moving watermark text stays opt-in and experimental', () => {
  assert.equal(defaultSettingValue('watermarkMovingEnabled'), false);
  assert.equal(browserSettingStatus('watermarkMovingEnabled'), 'wired');
  assert.equal(browserSettingStatus('watermarkFontWeight'), 'unsupported');
});

test('hardware capability defaults come from the schema browser default, not a literal', () => {
  assert.equal(defaultSettingValue('hwMvDecode'), true);
  assert.equal(browserDefaultSettingValue('hwMvDecode'), false);
  assert.equal(browserDefaultSettingValue('hwVideoEncode'), false);
  assert.equal(browserSettingStatus('aspectMode'), 'unsupported');
  assert.equal(browserSettingStatus('experimentalVmEnabled'), 'native-only');
});
