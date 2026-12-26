import test from 'node:test';
import assert from 'node:assert/strict';
import {
  AUTO_SCALING_WARNING,
  DEFAULT_ASPECT_MODE,
  computeAspectLayout
} from '../src/lib/renderer/aspect-mode.ts';

test('default aspect mode is 16:9 and matches exact 1920x1080 reference', () => {
  assert.equal(DEFAULT_ASPECT_MODE, '16:9');
  const layout = computeAspectLayout(1920, 1080, '16:9');
  assert.equal(layout.referenceWidth, 1920);
  assert.equal(layout.referenceHeight, 1080);
  assert.equal(layout.originX, 960);
  assert.equal(layout.originY, 540);
  assert.equal(layout.offsetX, 0);
  assert.equal(layout.offsetY, 0);
  assert.equal(layout.scale, 1.0);
  assert.equal(layout.scaleX, layout.scaleY);
  assert.equal(layout.isFourThree, false);
  assert.equal(layout.autoScaling, false);
  assert.equal(layout.warning, undefined);
});

test('4:3 mode matches exact Sono-Overlay 1440x1080 reference', () => {
  const layout = computeAspectLayout(1440, 1080, '4:3');
  assert.equal(layout.referenceWidth, 1440);
  assert.equal(layout.referenceHeight, 1080);
  assert.equal(layout.offsetX, 0);
  assert.equal(layout.offsetY, 135);
  assert.equal(layout.scale, 0.75);
  assert.equal(layout.scaleX, layout.scaleY);
  assert.equal(layout.isFourThree, true);
  assert.equal(layout.autoScaling, false);
  assert.equal(layout.warning, undefined);
});

test('auto mode scales uniformly and emits warning across all 6 canonical resolutions', () => {
  const cases: Array<[number, number, boolean]> = [
    [1920, 1080, false], // 16:9
    [1440, 1080, true],  // 4:3
    [1920, 1200, false], // 16:10
    [1080, 1080, true],  // 1:1 square
    [2560, 1080, false], // ultrawide
    [1080, 1920, true]   // portrait
  ];

  for (const [w, h, expectFourThree] of cases) {
    const layout = computeAspectLayout(w, h, 'auto');
    assert.equal(layout.mode, 'auto');
    assert.equal(layout.autoScaling, true);
    assert.equal(layout.warning, AUTO_SCALING_WARNING);
    assert.equal(layout.scaleX, layout.scaleY, `non-uniform scaling at ${w}x${h}`);
    assert.ok(Number.isFinite(layout.scale) && layout.scale > 0, `invalid scale at ${w}x${h}`);
    assert.equal(layout.originX, w * 0.5);
    assert.equal(layout.originY, h * 0.5);
    assert.ok(layout.offsetY >= 0 && layout.offsetY <= 135);
    assert.equal(layout.isFourThree, expectFourThree, `isFourThree mismatch at ${w}x${h}`);
  }
});

test('computeAspectLayout handles low-res cleanly and rejects invalid dimensions', () => {
  const low = computeAspectLayout(320, 180, 'auto');
  assert.ok(low.scale > 0 && low.scale < 1);
  assert.equal(low.scaleX, low.scaleY);

  for (const [w, h] of [
    [0, 1080],
    [1920, 0],
    [-640, 360],
    [Number.NaN, 720],
    [1280, Number.POSITIVE_INFINITY]
  ]) {
    assert.throws(() => computeAspectLayout(w, h, '16:9'), /Invalid dimensions/);
  }
});
