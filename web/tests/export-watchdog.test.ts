import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import {
  ExportWatchdog,
  WATCHDOG_CHECK_INTERVAL_MS,
  describeWatchdogRecord,
  estimateExpectedMs,
  watchdogBackendFor,
  watchdogLimits,
  type WatchdogWorkload
} from '../src/lib/renderer/export-watchdog.ts';
import type { ExportPhase } from '../src/lib/renderer/export-types.ts';

// Long 1080p60 chart (60 s, 3600 frames) and a short 320x180 chart (2 s, 60 frames).
const longChart: WatchdogWorkload = { chartSeconds: 60, frameCount: 3600, width: 1920, height: 1080, fps: 60, effects: 0 };
const shortChart: WatchdogWorkload = { chartSeconds: 2, frameCount: 60, width: 320, height: 180, fps: 30, effects: 0 };

type Message = { phase: ExportPhase; frames: number; outputBytes: number; lastProgressElapsedMs: number };
const message = (phase: ExportPhase, frames = 0, outputBytes = 0, lastProgressElapsedMs = 0): Message => ({ phase, frames, outputBytes, lastProgressElapsedMs });

function newWatchdog(now: number, workload: WatchdogWorkload = longChart, backend: 'auto' | 'cpu' | 'webgpu' = 'webgpu') {
  return new ExportWatchdog(now, { workload, backendFor: (phase) => watchdogBackendFor(phase, backend, 'prefer-hardware') });
}

/** Runs one-second checks from `from` to `to` (inclusive), with optional telemetry each second. */
function run(watch: ExportWatchdog, from: number, to: number, hidden: (t: number) => boolean, telemetry?: (t: number) => Message | undefined) {
  let stall: ReturnType<ExportWatchdog['check']>['stall'];
  const observed: NonNullable<ReturnType<ExportWatchdog['check']>['observed']>[] = [];
  for (let t = from; t <= to; t += WATCHDOG_CHECK_INTERVAL_MS) {
    // No sample means the worker sent nothing this second: a dead or unresponsive worker.
    const sample = telemetry?.(t);
    if (sample) watch.observe(t, sample);
    const result = watch.check(t, hidden(t));
    if (result.observed) observed.push(result.observed);
    if (result.stall && !stall) stall = result.stall;
  }
  return { stall, observed };
}

test('expected durations follow the workload and clamp to the bounds', () => {
  // Long chart, WASM rendering: 2 s base + 0.6 s chart term + 3600 frames x 0.05 s x 2.0736 MP.
  assert.equal(estimateExpectedMs('rendering', 'wasm', longChart), 375848);
  // Short chart on GPU is below the one-second floor only after clamping: 2.0269 s stays above the floor.
  assert.equal(estimateExpectedMs('rendering', 'gpu', shortChart), 2027);
  // A missing frame count, resolution or chart length gives no estimate; the caller then uses the default.
  assert.equal(estimateExpectedMs('rendering', 'wasm', { effects: 0 }), undefined);
  assert.equal(estimateExpectedMs('rendering', 'wasm', { chartSeconds: 60, effects: 0 }), undefined);
  // Each effect adds 10 %, capped at twenty effects.
  const base = estimateExpectedMs('rendering', 'wasm', longChart)!;
  assert.ok(estimateExpectedMs('rendering', 'wasm', { ...longChart, effects: 5 })! > base * 1.45);
  assert.equal(estimateExpectedMs('rendering', 'wasm', { ...longChart, effects: 50 }), estimateExpectedMs('rendering', 'wasm', { ...longChart, effects: 20 }));
});

test('thresholds are workload-adjusted with minimum and maximum bounds', () => {
  const long = watchdogLimits('rendering', 'wasm', longChart);
  assert.equal(long.expectedMs, 375848);
  assert.equal(long.noProgressMs, 30000 + Math.round(375848 * 0.25));
  assert.equal(long.absoluteMs, 4 * 375848 + 120000);
  assert.equal(long.observeSilenceMs, long.noProgressMs / 2);

  const short = watchdogLimits('rendering', 'gpu', shortChart);
  assert.equal(short.noProgressMs, 30507, 'short jobs keep the 30 s silence floor plus a quarter of the expectation');
  assert.equal(short.absoluteMs, 300000, 'short jobs keep the 300 s absolute floor');

  // No estimate: the conservative default applies, and no bound is exceeded.
  const unknown = watchdogLimits('rendering', 'wasm', { effects: 0 });
  assert.equal(unknown.expectedMs, 600000);
  assert.equal(unknown.noProgressMs, 180000);
  assert.equal(unknown.absoluteMs, 2520000);
});

test('backends map onto the browser pipeline', () => {
  assert.equal(watchdogBackendFor('rendering', 'webgpu', 'prefer-hardware'), 'gpu');
  assert.equal(watchdogBackendFor('rendering', 'auto', 'prefer-hardware'), 'gpu');
  assert.equal(watchdogBackendFor('rendering', 'cpu', 'prefer-hardware'), 'wasm');
  assert.equal(watchdogBackendFor('video-encoding', 'webgpu', 'prefer-hardware'), 'hardware');
  assert.equal(watchdogBackendFor('video-encoding', 'webgpu', 'prefer-software'), 'wasm');
  assert.equal(watchdogBackendFor('muxing', 'webgpu', 'prefer-hardware'), 'wasm');
});

test('a worker that dies after beating is stalled by missing heartbeats, with diagnostics', () => {
  const limits = watchdogLimits('rendering', 'wasm', longChart);
  assert.ok(limits.noProgressMs >= 120000);
  const watch = newWatchdog(0, longChart, 'cpu');
  watch.observe(0, message('rendering', 0));
  // The last message and the last progress beat coincide at 1 s; afterwards the worker goes silent.
  const { stall } = run(watch, 1000, 10 * limits.noProgressMs, () => false, (t) => (t === 1000 ? message('rendering', 1) : undefined));
  assert.ok(stall, 'a dead worker must be reported');
  assert.equal(stall.kind, 'stall');
  assert.equal(stall.reason, 'missing-heartbeat');
  assert.equal(stall.action, 'graceful-cancel');
  assert.equal(stall.phase, 'rendering');
  assert.equal(stall.backend, 'wasm');
  assert.equal(stall.expectedMs, limits.expectedMs);
  assert.ok(stall.silentMs >= limits.noProgressMs);
  assert.match(describeWatchdogRecord(stall), /Watchdog stall: missing-heartbeat in rendering \(wasm\)/);
});

test('a worker that never reports is judged against the absolute limit, not a short silence', () => {
  const watch = newWatchdog(0);
  const { stall } = run(watch, 1000, 299000, () => false);
  assert.equal(stall, undefined, 'worker start-up is not a stall before the absolute limit');
  const late = newWatchdog(0);
  const result = run(late, 1000, 300000, () => false);
  assert.equal(result.stall?.reason, 'missing-heartbeat');
  assert.equal(result.stall?.lastProgressMs, -1, 'a phase that never beat reports no progress');
});

test('a stalled encoder with live heartbeats is stalled by silence, not by the heartbeat', () => {
  const encodeLimits = watchdogLimits('video-encoding', 'hardware', longChart);
  const watch = newWatchdog(0);
  // Rendering runs and beats, then the encoder stops producing output while the worker keeps reporting.
  let outputBytes = 0;
  const telemetry = (t: number): Message | undefined => {
    if (t < 5000) return message('rendering', 3600, 0, t);
    if (t === 5000) outputBytes = 1;
    return message('video-encoding', 3600, outputBytes, 5000);
  };
  const { stall } = run(watch, 1000, 5000 + 2 * encodeLimits.noProgressMs, () => false, telemetry);
  assert.ok(stall, 'an encoder with no output beats must be stalled');
  assert.equal(stall.reason, 'no-progress');
  assert.equal(stall.phase, 'video-encoding');
  assert.equal(stall.backend, 'hardware');
  assert.ok(stall.silentMs < 2000, 'the worker was still reporting, so the heartbeat did not fire');
  assert.equal(stall.lastProgressMs, 0, 'the last beat is the phase entry plus the first output');
});

test('a slow job that keeps beating is never stalled; it is observed as slow', () => {
  const limits = watchdogLimits('rendering', 'wasm', longChart);
  const watch = newWatchdog(0, longChart, 'cpu');
  let frames = 0;
  // One frame every 20 s: well inside the no-progress threshold, past twice the expectation.
  const telemetry = (t: number): Message | undefined => {
    if (t % 20000 === 0) frames += 1;
    return message('rendering', frames, 0, frames * 20000);
  };
  const horizon = Math.min(limits.absoluteMs - 1000, 3 * limits.expectedMs);
  const { stall, observed } = run(watch, 1000, horizon, () => false, telemetry);
  assert.equal(stall, undefined, 'slow but progressing work must never be killed');
  assert.ok(observed.some((record) => record.reason === 'slow'), 'a slow observation is recorded for diagnostics');
  assert.ok(observed.every((record) => record.action === 'observed'));
});

test('a hung finalization is observed past its absolute limit while the worker keeps reporting', () => {
  const watch = newWatchdog(0);
  const telemetry = (t: number): Message | undefined => (t < 2000 ? message('rendering', 3600, 1, 2000) : message('finalization', 3600, 1, 2000));
  const limits = watchdogLimits('finalization', 'wasm', longChart);
  const { stall, observed } = run(watch, 1000, limits.absoluteMs + 10000, () => false, telemetry);
  assert.equal(stall, undefined, 'a quiet phase with a live worker is observed, not stalled');
  assert.ok(observed.some((record) => record.reason === 'overrun' && record.phase === 'finalization'));
});

test('a finalization whose worker also stops reporting is stalled by missing heartbeats', () => {
  const watch = newWatchdog(0);
  const telemetry = (t: number): Message | undefined => (t < 2000 ? message('finalization', 3600, 1, 2000) : undefined);
  const limits = watchdogLimits('finalization', 'wasm', longChart);
  // Silence past the short limit may be one synchronous call, so it is not enough on its own.
  assert.equal(run(watch, 1000, 2000 + 2 * limits.noProgressMs, () => false, telemetry).stall, undefined);
  const { stall } = run(watch, 3000 + 2 * limits.noProgressMs, 3000 + limits.absoluteMs, () => false, telemetry);
  assert.equal(stall?.reason, 'missing-heartbeat');
  assert.equal(stall?.phase, 'finalization');
});

test('a hidden tab is not evaluated and its time does not count after it becomes visible', () => {
  const limits = watchdogLimits('rendering', 'gpu', longChart);
  const watch = newWatchdog(0);
  watch.observe(0, message('rendering', 10, 0, 0));
  // Ten minutes hidden, with the worker silent: the watchdog must not stall while hidden.
  const hiddenPhase = run(watch, 1000, 600000, () => true);
  assert.equal(hiddenPhase.stall, undefined);
  // Visible again: silence is measured from visibility, so the stall waits for the full threshold.
  const visibleAt = 600000;
  const beforeThreshold = run(watch, visibleAt + 1000, visibleAt + limits.noProgressMs - 1000, () => false);
  assert.equal(beforeThreshold.stall, undefined, 'the first visible seconds do not stall');
  const afterThreshold = run(watch, visibleAt + limits.noProgressMs, visibleAt + limits.noProgressMs + 2000, () => false);
  assert.equal(afterThreshold.stall?.reason, 'no-progress');
});

test('a throttled or suspended page with a large check gap does not count the gap as silence', () => {
  const limits = watchdogLimits('rendering', 'gpu', longChart);
  const watch = newWatchdog(0);
  watch.observe(0, message('rendering', 10, 0, 0));
  watch.check(1000, false);
  // The page froze for ten minutes: the gap is paused, so the next normal check must not stall.
  assert.equal(watch.check(601000, false).stall, undefined);
  assert.equal(watch.check(602000, false).stall, undefined);
  // The worker then resumes and keeps beating: still healthy.
  watch.observe(602500, message('rendering', 11, 0, 602000));
  assert.equal(watch.check(603000, false).stall, undefined);
  assert.ok(limits.noProgressMs > 0);
});

test('a stall is sticky: later checks report nothing new and the record is kept', () => {
  const watch = newWatchdog(0);
  const first = run(watch, 1000, 300000, () => false).stall;
  assert.ok(first);
  assert.equal(watch.stall, first);
  assert.equal(watch.check(400000, false).stall, undefined);
  assert.equal(watch.current, first);
});

test('the export manager ends a watchdog stall as a failure and never as success or a user cancel', () => {
  const manager = readFileSync(new URL('../src/lib/renderer/export-manager.ts', import.meta.url), 'utf8');
  assert.match(manager, /Watchdog stall: \$\{describeWatchdogRecord\(record\)\}/);
  assert.match(manager, /if \(!this\.state\.running \|\| this\.stalled\) return;/, 'a user cancel must not overwrite a stall');
  assert.match(manager, /const settleStalled = \(\) => \{/);
  assert.match(manager, /if \(settleStalled\(\)\) return;\s*data\.result/, 'a result that arrives after a stall must not succeed');
  assert.doesNotMatch(manager, /no heartbeat for/, 'the fixed fifteen-second warning heartbeat is replaced by the progress watchdog');
  assert.doesNotMatch(manager, /watchdogWarnings<3/);
});

test('the browser progress panel names the watchdog phase, elapsed, progress, expectation and action', () => {
  const page = readFileSync(new URL('../src/routes/(site)/_site/renderer/+page.svelte', import.meta.url), 'utf8');
  assert.match(page, /Watchdog stopped this export/);
  assert.match(page, /expected \{\(watchdogRecord\.expectedMs/);
  assert.match(page, /Offline export stopped by the watchdog; no file was delivered\./);
});
