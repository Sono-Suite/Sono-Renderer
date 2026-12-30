import assert from 'node:assert/strict';
import { test } from 'node:test';
import { displayText, parseDisplayText } from '../src/lib/components/range-scale.ts';

const opacity = { min: 0, max: 1, step: 0.01 };
const plain = { min: 6, max: 96, step: 1 };

test('opacity is shown as a whole percentage and stored as a fraction', () => {
  assert.equal(displayText(0.72, opacity, 100), '72');
  assert.equal(displayText(1, opacity, 100), '100');
  assert.equal(displayText(0, opacity, 100), '0');
  assert.equal(parseDisplayText('72', opacity, 100), 0.72);
  assert.equal(parseDisplayText(' 72 ', opacity, 100), 0.72);
});

test('typed percentages clamp to the range and snap to the stored step', () => {
  assert.equal(parseDisplayText('250', opacity, 100), 1);
  assert.equal(parseDisplayText('-5', opacity, 100), 0);
  assert.equal(parseDisplayText('42.4', opacity, 100), 0.42);
});

test('empty or non-numeric text is rejected so the caller restores the old value', () => {
  assert.equal(parseDisplayText('', opacity, 100), null);
  assert.equal(parseDisplayText('abc', opacity, 100), null);
});

test('unscaled controls behave as before', () => {
  assert.equal(displayText(42, plain, 1), '42');
  assert.equal(parseDisplayText('500', plain, 1), 96);
  assert.equal(parseDisplayText('10.4', plain, 1), 10);
  assert.equal(parseDisplayText('1', plain, 1), 6);
});
