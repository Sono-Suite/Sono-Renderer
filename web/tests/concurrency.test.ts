import assert from 'node:assert/strict';
import test from 'node:test';
import { mapWithConcurrency } from '../src/lib/renderer/concurrency.ts';

test('mapWithConcurrency returns empty array for empty input', async () => {
  const result = await mapWithConcurrency([], 4, async (item: number) => item * 2);
  assert.deepEqual(result, []);
});

test('mapWithConcurrency preserves output order and enforces concurrency cap', async () => {
  const items = [0, 1, 2, 3, 4, 5, 6, 7];
  let inFlight = 0;
  let maxInFlight = 0;

  const result = await mapWithConcurrency(items, 3, async (value) => {
    inFlight++;
    maxInFlight = Math.max(maxInFlight, inFlight);
    const delayMs = (items.length - value) * 5;
    await new Promise((resolve) => setTimeout(resolve, delayMs));
    inFlight--;
    return value * 10;
  });

  assert.deepEqual(result, [0, 10, 20, 30, 40, 50, 60, 70]);
  assert.ok(maxInFlight > 1, `expected concurrency > 1, got ${maxInFlight}`);
  assert.ok(maxInFlight <= 3, `expected concurrency <= 3, got ${maxInFlight}`);
});

test('mapWithConcurrency propagates errors and stops scheduling new items', async () => {
  const started: number[] = [];
  const boom = new Error('decode failed');

  await assert.rejects(
    mapWithConcurrency(
      [0, 1, 2, 3, 4, 5],
      2,
      async (value) => {
        started.push(value);
        await new Promise((resolve) => setTimeout(resolve, 10));
        if (value === 1) throw boom;
        return value;
      },
    ),
    (error) => error === boom,
  );

  assert.ok(started.length < 6, `expected early stop before all items ran, started=${started.join(',')}`);
});

test('mapWithConcurrency respects AbortSignal', async () => {
  const controller = new AbortController();
  const started: number[] = [];

  await assert.rejects(
    mapWithConcurrency(
      [0, 1, 2, 3, 4],
      2,
      async (value) => {
        started.push(value);
        if (value === 0) controller.abort(new Error('cancelled by test'));
        await new Promise((resolve) => setTimeout(resolve, 10));
        return value;
      },
      controller.signal,
    ),
    /cancelled by test/,
  );

  assert.ok(started.length < 5, `expected abort to stop scheduling, started=${started.join(',')}`);
});
