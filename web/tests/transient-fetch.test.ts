import test from 'node:test';
import assert from 'node:assert/strict';
import { isTransientNetworkError, retryTransientNetworkError } from '../src/lib/renderer/transient-fetch.ts';

const noWait = async () => {};

test('a transient network TypeError is retried and the later success is returned', async () => {
  let calls = 0;
  const retries: number[] = [];
  const value = await retryTransientNetworkError(async () => {
    calls += 1;
    if (calls < 3) throw new TypeError('Failed to fetch');
    return 'ok';
  }, { wait: noWait, onRetry: (attempt) => retries.push(attempt) });
  assert.equal(value, 'ok');
  assert.equal(calls, 3);
  assert.deepEqual(retries, [1, 2]);
});

test('persistent network failure is rethrown after the bounded attempts', async () => {
  let calls = 0;
  await assert.rejects(retryTransientNetworkError(async () => { calls += 1; throw new TypeError('Failed to fetch'); }, { wait: noWait }), TypeError);
  assert.equal(calls, 3);
});

test('HTTP-level and abort errors are never retried', async () => {
  let calls = 0;
  await assert.rejects(retryTransientNetworkError(async () => { calls += 1; throw new Error('HTTP 404'); }, { wait: noWait }), /HTTP 404/);
  assert.equal(calls, 1);
  const controller = new AbortController();
  controller.abort();
  calls = 0;
  await assert.rejects(retryTransientNetworkError(async () => { calls += 1; throw new DOMException('aborted', 'AbortError'); }, { wait: noWait, signal: controller.signal }));
  assert.equal(calls, 1);
});

test('an abort during the retry wait stops further attempts', async () => {
  const controller = new AbortController();
  let calls = 0;
  await assert.rejects(retryTransientNetworkError(async () => { calls += 1; controller.abort(); throw new TypeError('Failed to fetch'); }, { signal: controller.signal, wait: noWait }));
  assert.equal(calls, 1);
});

test('isTransientNetworkError only classifies TypeError as transient', () => {
  assert.equal(isTransientNetworkError(new TypeError('Failed to fetch')), true);
  assert.equal(isTransientNetworkError(new Error('x')), false);
  assert.equal(isTransientNetworkError('Failed to fetch'), false);
});
