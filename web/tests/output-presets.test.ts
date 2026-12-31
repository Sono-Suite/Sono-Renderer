import assert from 'node:assert/strict';
import test from 'node:test';
import { outputFrameRates, outputPresets, outputSizes } from '../src/lib/renderer/output-presets.ts';

test('every output size fits the browser limit and can be encoded as 4:2:0', () => {
  for (const size of outputSizes) {
    assert.ok(size.width <= 4096 && size.height <= 4096, size.name);
    assert.ok(size.width % 2 === 0 && size.height % 2 === 0, size.name);
  }
});

test('every preset uses a size and frame rate that also have their own button', () => {
  for (const preset of outputPresets) {
    assert.ok(outputSizes.some((size) => size.width === preset.width && size.height === preset.height), preset.name);
    assert.ok((outputFrameRates as readonly number[]).includes(preset.fps), preset.name);
    assert.ok([2000000, 6000000, 12000000, 24000000].includes(preset.bitrate), `${preset.name}: the bitrate list offers it`);
  }
});
