import assert from 'node:assert/strict';
import { afterEach, beforeEach, mock, test } from 'node:test';
import { exportManager } from '../src/lib/renderer/export-manager.ts';

// Simulated browser environment for the export manager: a fake dedicated worker, a fake
// OPFS root that records removals, and a fake clock that drives both timers and performance.now().

type FakeTelemetry = Record<string, unknown> & { phase: string; frames: number; outputBytes: number; lastProgressElapsedMs: number; temporaryFile?: string };

class FakeWorker {
  static instances: FakeWorker[] = [];
  messages: Array<{ type: string; [key: string]: unknown }> = [];
  terminated = false;
  onmessage: ((event: { data: unknown }) => unknown) | null = null;
  onerror: ((event: { message: string }) => unknown) | null = null;
  constructor(_url: URL, _options: unknown) { FakeWorker.instances.push(this); }
  postMessage(message: { type: string; [key: string]: unknown }) { this.messages.push(message); }
  terminate() { this.terminated = true; }
  emit(data: unknown) { return this.onmessage?.({ data }); }
}

let now = 0;
let directoryEntries = new Set<string>();
let removeAttempts: string[] = [];
let stuckRemovals = 0;

function notFound(): DOMException { return new DOMException('missing', 'NotFoundError'); }

const fakeRoot = {
  async removeEntry(name: string) {
    removeAttempts.push(name);
    if (stuckRemovals > 0) { stuckRemovals--; throw new DOMException('locked', 'NoModificationAllowedError'); }
    if (!directoryEntries.has(name)) throw notFound();
    directoryEntries.delete(name);
  },
};

const realWindow = globalThis.window;
const realNavigator = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
const realWorker = (globalThis as { Worker?: unknown }).Worker;
const realNow = performance.now;

async function settleAsync() { for (let i = 0; i < 50; i++) await Promise.resolve(); }

/** Advances the fake clock one second at a time so the watchdog interval runs with a coherent performance.now(). */
async function advance(ms: number) {
  for (let elapsed = 0; elapsed < ms; elapsed += 1000) {
    now += 1000;
    mock.timers.tick(1000);
    await settleAsync();
  }
}

const settings = { fps: 30, width: 320, height: 180, hud: false, watermark: false, animateScore: false, mvEnabled: false, replayTouchOverlay: false, backend: 'cpu', hardwareAcceleration: 'off' };
const files = {} as never;

function telemetry(overrides: Partial<FakeTelemetry> = {}): FakeTelemetry {
  return { phase: 'rendering', frames: 1, outputBytes: 0, lastProgressElapsedMs: 0, workerStatus: 'running', message: 'rendering', diagnostics: { watchdogWarnings: 0 }, ...overrides } as FakeTelemetry;
}

/** Simulates the worker creating its OPFS temporary file and announcing it to the page. */
function workerCreatesTemporary(worker: FakeWorker, name: string) {
  directoryEntries.add(name);
  worker.emit({ type: 'progress', telemetry: telemetry({ phase: 'preparation', temporaryFile: name }) });
}

function startJob() {
  const promise = exportManager.start(files, settings as never, 'base');
  // Swallow rejections here; each test asserts its own outcome.
  promise.catch(() => {});
  const worker = FakeWorker.instances[FakeWorker.instances.length - 1]!;
  return { promise, worker };
}

beforeEach(() => {
  now = 0;
  directoryEntries = new Set();
  removeAttempts = [];
  stuckRemovals = 0;
  FakeWorker.instances = [];
  performance.now = () => now;
  (globalThis as { Worker?: unknown }).Worker = FakeWorker;
  (globalThis as { window?: unknown }).window = { addEventListener() {}, removeEventListener() {} };
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { storage: { getDirectory: async () => fakeRoot }, userAgent: 'test' } });
  mock.timers.enable({ apis: ['setTimeout', 'setInterval'] });
});

afterEach(() => {
  mock.timers.reset();
  performance.now = realNow;
  if (realWorker === undefined) delete (globalThis as { Worker?: unknown }).Worker; else (globalThis as { Worker?: unknown }).Worker = realWorker;
  if (realWindow === undefined) delete (globalThis as { window?: unknown }).window; else (globalThis as { window?: unknown }).window = realWindow;
  if (realNavigator) Object.defineProperty(globalThis, 'navigator', realNavigator); else delete (globalThis as { navigator?: unknown }).navigator;
});

const NAME = 'sono-export-0a1b2c3d-0000-4000-8000-000000000001.webm';

test('successful export removes its temporary OPFS file after delivery', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  worker.emit({ type: 'complete', result: { blob: new Blob(['x']), telemetry: telemetry({ phase: 'muxing', temporaryFile: NAME }) } });
  await promise;
  await settleAsync();
  assert.deepEqual(removeAttempts, [NAME]);
  assert.equal(directoryEntries.has(NAME), false);
  assert.equal(worker.terminated, true);
});

test('failed export removes its temporary OPFS file', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  worker.emit({ type: 'error', error: 'Encoder failed', cancelled: false });
  await assert.rejects(promise, /Encoder failed/);
  await settleAsync();
  assert.deepEqual(removeAttempts, [NAME]);
  assert.equal(directoryEntries.has(NAME), false);
});

test('a worker error event removes the temporary OPFS file', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  worker.onerror?.({ message: 'worker crashed' });
  await assert.rejects(promise, /worker crashed/);
  await settleAsync();
  assert.equal(directoryEntries.has(NAME), false);
});

test('cancel that the worker honours removes the temporary OPFS file', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  exportManager.cancel();
  assert.deepEqual(worker.messages.at(-1), { type: 'cancel' });
  worker.emit({ type: 'error', error: 'Export cancelled.', cancelled: true });
  await assert.rejects(promise, /cancelled/);
  await settleAsync();
  assert.equal(directoryEntries.has(NAME), false);
});

test('cancel that the worker ignores terminates it and still removes the temporary OPFS file', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  exportManager.cancel();
  await advance(5000);
  await assert.rejects(promise, /stalled worker terminated/);
  await settleAsync();
  assert.equal(worker.terminated, true);
  assert.equal(directoryEntries.has(NAME), false, 'terminated worker must not leave its temporary file behind');
});

test('watchdog stall terminates the worker and removes the temporary OPFS file', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  // The worker then goes silent; the watchdog must stall the job within its heartbeat limit.
  await advance(60 * 60 * 1000);
  await assert.rejects(promise, /Watchdog stall/);
  await settleAsync();
  assert.equal(worker.terminated, true);
  assert.equal(directoryEntries.has(NAME), false);
  assert.ok(removeAttempts.length >= 1);
});

test('a late success message after a watchdog stall still ends as a failure and removes the file', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  await advance(60 * 60 * 1000);
  await assert.rejects(promise, /Watchdog stall/);
  worker.emit({ type: 'complete', result: { blob: new Blob(['late']), telemetry: telemetry({ phase: 'muxing', temporaryFile: NAME }) } });
  await settleAsync();
  assert.equal(exportManager.state.running, false);
  assert.equal(directoryEntries.has(NAME), false);
});

test('removal retries through transient OPFS lock errors', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  stuckRemovals = 2;
  worker.emit({ type: 'error', error: 'Encoder failed', cancelled: false });
  await assert.rejects(promise, /Encoder failed/);
  await advance(2000);
  await settleAsync();
  assert.equal(directoryEntries.has(NAME), false, 'a locked temporary file must be retried until it is removed');
  assert.equal(removeAttempts.length, 3);
});

test('a job whose worker cannot be created is not left marked as running', () => {
  const Throwing = class { constructor() { throw new Error('Worker blocked by policy'); } };
  (globalThis as { Worker?: unknown }).Worker = Throwing;
  assert.throws(() => exportManager.start(files, settings as never, 'base'), /Worker blocked by policy/);
  assert.equal(exportManager.state.running, false, 'a failed start must not block later exports');
});

test('removal keeps retrying while a terminated worker still holds the temporary file open', async () => {
  const { promise, worker } = startJob();
  workerCreatesTemporary(worker, NAME);
  stuckRemovals = 6;
  worker.emit({ type: 'error', error: 'Encoder failed', cancelled: false });
  await assert.rejects(promise, /Encoder failed/);
  // Each retry is scheduled only after the previous attempt settles, so step the fake clock in small slices.
  for (let step = 0; step < 60; step++) { now += 100; mock.timers.tick(100); await settleAsync(); }
  assert.equal(directoryEntries.has(NAME), false, 'a lock that outlasts a single short retry window must not leak the file');
});

test('a job that cannot be posted to the worker fails instead of staying running', async () => {
  const Uncloneable = class extends FakeWorker { override postMessage(message: { type: string }) { structuredClone(message); } };
  (globalThis as { Worker?: unknown }).Worker = Uncloneable;
  // A proxy, like a Svelte $state object, cannot be structured-cloned.
  const proxied = { resourceSelection: new Proxy({ skins: 'a' }, {}) } as never;
  await assert.rejects(exportManager.start(proxied, settings as never, 'base'), /could not start/);
  assert.equal(exportManager.state.running, false);
  assert.equal(FakeWorker.instances.at(-1)!.terminated, true);
});
