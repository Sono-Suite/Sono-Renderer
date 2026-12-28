import type { ExportPhase, ExportTelemetry } from './export-types';

/**
 * Browser export watchdog. A port of the native phase watchdog rules
 * (`src/stall_watchdog/estimate.rs`, `phase.rs`, `phase_clock.rs`, `monitor.rs`):
 *
 * - Thresholds are workload-adjusted from chart length, frame count, resolution,
 *   effects and backend. There is no single global timeout.
 * - Only a progress-reporting phase that has beaten can be stalled by silence. Quiet
 *   phases (preparation, muxing, finalization) are observed against their absolute
 *   limit and never stalled while the worker keeps reporting.
 * - A slow job that keeps beating is never stalled; overruns and silences are
 *   recorded as observations.
 * - A missing worker heartbeat (no telemetry message at all) is a stall. A long
 *   synchronous WASM call also stops messages, so the shorter no-progress limit
 *   (with a floor) applies only to a progress phase that has beaten. Everything
 *   else, including start-up and quiet phases, waits for the absolute limit.
 * - The clock excludes time the page could not observe: hidden tabs and checks that
 *   arrived far apart (browser throttling or suspension). A throttled tab therefore
 *   never produces a false stall.
 *
 * The watchdog never interrupts work. It returns verdicts; the export manager acts on them.
 */

export type WatchdogBackend = 'cpu' | 'gpu' | 'wasm' | 'hardware';

export type WatchdogWorkload = {
  chartSeconds?: number;
  frameCount?: number;
  width?: number;
  height?: number;
  fps?: number;
  /** Count of enabled per-frame effects (HUD, watermark, MV, replay touches, score animation). */
  effects: number;
};

export type WatchdogLimits = { expectedMs: number; noProgressMs: number; absoluteMs: number; observeSilenceMs: number };

export type WatchdogRecord = {
  kind: 'observed' | 'stall';
  reason: 'slow' | 'overrun' | 'silent' | 'no-progress' | 'absolute-overrun' | 'missing-heartbeat';
  phase: ExportPhase;
  backend: WatchdogBackend;
  /** Milliseconds since the phase was entered (the whole run for a missing heartbeat before the first message). */
  elapsedMs: number;
  /** Milliseconds from phase entry to the last progress beat (`-1` when the phase never beat). */
  lastProgressMs: number;
  /** Milliseconds since the last telemetry message. */
  silentMs: number;
  expectedMs: number;
  action: 'observed' | 'graceful-cancel';
  detail: string;
};

export const WATCHDOG_MIN_NO_PROGRESS_MS = 30_000;
export const WATCHDOG_MAX_NO_PROGRESS_MS = 600_000;
export const WATCHDOG_MIN_ABSOLUTE_MS = 300_000;
export const WATCHDOG_MAX_ABSOLUTE_MS = 6 * 3_600_000;
/** Shortest worker silence that can end a job: a synchronous call must not look like a dead worker. */
export const WATCHDOG_MIN_HEARTBEAT_MS = 120_000;
/** Used when the workload cannot be estimated. Generous so a healthy job of unknown size is not interrupted. */
export const WATCHDOG_DEFAULT_EXPECTED_MS = 600_000;
const MIN_EXPECTED_MS = 1_000;
const MAX_EXPECTED_MS = 24 * 3_600_000;
/** A gap between checks longer than this is treated as suspension, not as silence. */
export const WATCHDOG_CHECK_INTERVAL_MS = 1_000;
const SUSPENSION_GAP_MS = 3 * WATCHDOG_CHECK_INTERVAL_MS;

/** Phases that emit progress beats (frames, encoded chunks). Flush beats when encoded output appears. */
const PROGRESS_PHASES: ReadonlySet<ExportPhase> = new Set<ExportPhase>(['rendering', 'encoder-flush', 'video-encoding', 'audio-encoding']);

/** Browser exports run the renderer on WASM (CPU) or WebGPU, and encode with WebCodecs (hardware or software). */
export function watchdogBackendFor(phase: ExportPhase, renderBackend: 'auto' | 'cpu' | 'webgpu', hardwareAcceleration: string): WatchdogBackend {
  if (phase === 'rendering') return renderBackend === 'cpu' ? 'wasm' : 'gpu';
  if (phase === 'encoder-flush' || phase === 'video-encoding' || phase === 'audio-encoding') return hardwareAcceleration === 'prefer-hardware' ? 'hardware' : 'wasm';
  return 'wasm';
}

type Cost = { base: number; perUnit?: number; perMegapixel: boolean };

/** Costs mirror `Phase::base_cost` and `Phase::unit_cost` in the native watchdog. */
function costOf(phase: ExportPhase, backend: WatchdogBackend): Cost {
  switch (phase) {
    case 'preparation': return { base: 5, perMegapixel: false };
    case 'muxing':
    case 'finalization':
    case 'file-delivery': return { base: 5, perMegapixel: false };
    case 'rendering': return { base: 2, perUnit: backend === 'gpu' || backend === 'hardware' ? 0.002 : backend === 'cpu' ? 0.02 : 0.05, perMegapixel: true };
    case 'encoder-flush':
    case 'video-encoding':
    case 'audio-encoding': return { base: 2, perUnit: backend === 'hardware' || backend === 'gpu' ? 0.003 : 0.03, perMegapixel: true };
    default: return { base: 5, perMegapixel: false };
  }
}

/** Expected duration in ms, or `undefined` when the workload is too incomplete to estimate. */
export function estimateExpectedMs(phase: ExportPhase, backend: WatchdogBackend, workload: WatchdogWorkload): number | undefined {
  const chart = workload.chartSeconds !== undefined && Number.isFinite(workload.chartSeconds) && workload.chartSeconds >= 0 ? workload.chartSeconds : undefined;
  const cost = costOf(phase, backend);
  let seconds: number;
  if (cost.perUnit === undefined) {
    if (chart === undefined) return undefined;
    seconds = cost.base + chart * 0.01;
  } else {
    const frames = workload.frameCount ?? (chart !== undefined && workload.fps && workload.fps > 0 ? Math.ceil(chart * workload.fps) : undefined);
    if (frames === undefined) return undefined;
    if (!workload.width || !workload.height || workload.width <= 0 || workload.height <= 0) return undefined;
    const megapixels = cost.perMegapixel ? (workload.width * workload.height) / 1e6 : 1;
    const effects = 1 + 0.1 * Math.min(Math.max(0, workload.effects), 20);
    seconds = cost.base + (chart ?? 0) * 0.01 + frames * cost.perUnit * megapixels * effects;
  }
  if (!Number.isFinite(seconds)) return undefined;
  return clamp(Math.round(seconds * 1000), MIN_EXPECTED_MS, MAX_EXPECTED_MS);
}

export function watchdogLimits(phase: ExportPhase, backend: WatchdogBackend, workload: WatchdogWorkload): WatchdogLimits {
  const expectedMs = estimateExpectedMs(phase, backend, workload) ?? WATCHDOG_DEFAULT_EXPECTED_MS;
  const noProgressMs = clamp(WATCHDOG_MIN_NO_PROGRESS_MS + expectedMs * 0.25, WATCHDOG_MIN_NO_PROGRESS_MS, WATCHDOG_MAX_NO_PROGRESS_MS);
  const absoluteMs = clamp(expectedMs * 4 + 120_000, WATCHDOG_MIN_ABSOLUTE_MS, WATCHDOG_MAX_ABSOLUTE_MS);
  return { expectedMs, noProgressMs: Math.round(noProgressMs), absoluteMs: Math.round(absoluteMs), observeSilenceMs: Math.round(noProgressMs / 2) };
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export type WatchdogCheck = { stall?: WatchdogRecord; observed?: WatchdogRecord };

export type ExportWatchdogOptions = {
  workload: WatchdogWorkload;
  backendFor: (phase: ExportPhase) => WatchdogBackend;
};

type ProgressSample = Pick<ExportTelemetry, "phase" | "frames" | "outputBytes" | "lastProgressElapsedMs">;

/**
 * Tracks one export. Callers pass raw page times (`performance.now()`). Internally every
 * measurement uses the active clock, which excludes paused time: a hidden page, or a gap
 * between checks much longer than one interval (browser throttling or suspension), is paused.
 */
export class ExportWatchdog {
  private workload: WatchdogWorkload;
  private readonly backendFor: (phase: ExportPhase) => WatchdogBackend;
  private paused = 0;
  private lastCheckAt?: number;
  private readonly startedAt: number;
  private lastMessageAt?: number;
  private phase: ExportPhase = "preparation";
  private phaseEnteredAt: number;
  private lastBeatAt: number;
  private firstBeatAt?: number;
  private beaten = false;
  private progressToken = "";
  private limits: WatchdogLimits;
  private reported = new Set<WatchdogRecord["reason"]>();
  private stalled?: WatchdogRecord;
  private latest?: WatchdogRecord;

  constructor(now: number, options: ExportWatchdogOptions) {
    this.workload = options.workload;
    this.backendFor = options.backendFor;
    this.startedAt = now;
    this.phaseEnteredAt = now;
    this.lastBeatAt = now;
    this.limits = watchdogLimits(this.phase, this.backendFor(this.phase), this.workload);
  }

  /** The stall, once one has been found. Later checks return nothing. */
  get stall(): WatchdogRecord | undefined { return this.stalled; }
  /** The most recent observation or stall. */
  get current(): WatchdogRecord | undefined { return this.stalled ?? this.latest; }

  /** Records a telemetry message from the export worker. Any message is a heartbeat; only changed counters are progress. */
  observe(now: number, telemetry: ProgressSample): void {
    const t = this.active(now);
    this.lastMessageAt = t;
    if (telemetry.phase !== this.phase) this.enterPhase(telemetry.phase, t);
    const token = `${telemetry.frames}|${telemetry.outputBytes}|${telemetry.lastProgressElapsedMs}`;
    if (token !== this.progressToken) {
      this.progressToken = token;
      this.lastBeatAt = t;
      this.beaten = true;
      this.firstBeatAt ??= t;
    }
  }

  /** Any message from the worker proves it is alive, even when no counter moved. */
  heartbeat(now: number): void {
    this.lastMessageAt = this.active(now);
  }

  /** Replaces the workload once it is known (frame totals arrive with the first telemetry). Limits are recomputed for the current phase. */
  updateWorkload(workload: WatchdogWorkload): void {
    this.workload = workload;
    this.limits = watchdogLimits(this.phase, this.backendFor(this.phase), workload);
  }

  /** Evaluates the job; call about once per second. A hidden page is not evaluated and its time does not count. */
  check(now: number, hidden: boolean): WatchdogCheck {
    if (this.lastCheckAt !== undefined) {
      const gap = now - this.lastCheckAt;
      if (hidden) this.paused += Math.max(0, gap);
      else if (gap > SUSPENSION_GAP_MS) this.paused += gap - WATCHDOG_CHECK_INTERVAL_MS;
    }
    this.lastCheckAt = now;
    if (this.stalled || hidden) return {};
    const t = this.active(now);
    const elapsed = t - this.phaseEnteredAt;
    const silent = t - this.lastBeatAt;
    const { limits } = this;

    if (this.lastMessageAt === undefined) {
      const sinceStart = t - this.startedAt;
      if (sinceStart >= limits.absoluteMs) return { stall: this.stallAt("missing-heartbeat", t, sinceStart, "no telemetry from the export worker since start") };
      return {};
    }
    const heartbeatSilence = t - this.lastMessageAt;
    const heartbeatLimit = this.beaten && PROGRESS_PHASES.has(this.phase)
      ? Math.max(limits.noProgressMs, WATCHDOG_MIN_HEARTBEAT_MS)
      : limits.absoluteMs;
    if (heartbeatSilence >= heartbeatLimit) {
      return { stall: this.stallAt("missing-heartbeat", t, elapsed, `no telemetry from the export worker for ${seconds(heartbeatSilence)}`) };
    }

    if (this.beaten && PROGRESS_PHASES.has(this.phase)) {
      if (elapsed >= limits.absoluteMs && silent >= limits.observeSilenceMs) return { stall: this.stallAt("absolute-overrun", t, elapsed, "past the absolute limit without progress") };
      if (silent >= limits.noProgressMs) return { stall: this.stallAt("no-progress", t, elapsed, `no progress for ${seconds(silent)}`) };
      if (silent >= limits.observeSilenceMs) return this.observeOnce("silent", t, elapsed, `no progress for ${seconds(silent)}; within the stall threshold`);
      if (this.firstBeatAt !== undefined && t - this.firstBeatAt >= limits.expectedMs * 2) return this.observeOnce("slow", t, elapsed, `${seconds(elapsed)} elapsed, expected ${seconds(limits.expectedMs)}; still progressing`);
    }
    if (elapsed >= limits.absoluteMs) return this.observeOnce("overrun", t, elapsed, `${seconds(elapsed)} past the ${seconds(limits.absoluteMs)} limit; the worker is still reporting`);
    return {};
  }

  private active(now: number): number {
    return now - this.paused;
  }

  private enterPhase(phase: ExportPhase, t: number): void {
    this.phase = phase;
    this.phaseEnteredAt = t;
    this.lastBeatAt = t;
    this.firstBeatAt = undefined;
    this.beaten = false;
    this.limits = watchdogLimits(phase, this.backendFor(phase), this.workload);
    this.reported.clear();
  }

  private observeOnce(reason: "silent" | "slow" | "overrun", t: number, elapsed: number, detail: string): WatchdogCheck {
    if (this.reported.has(reason)) return {};
    this.reported.add(reason);
    const observed = this.build("observed", reason, t, elapsed, detail);
    this.latest = observed;
    return { observed };
  }

  private stallAt(reason: "no-progress" | "absolute-overrun" | "missing-heartbeat", t: number, elapsed: number, detail: string): WatchdogRecord {
    const record = this.build("stall", reason, t, elapsed, detail);
    this.stalled = record;
    this.latest = record;
    return record;
  }

  private build(kind: WatchdogRecord["kind"], reason: WatchdogRecord["reason"], t: number, elapsed: number, detail: string): WatchdogRecord {
    return {
      kind,
      reason,
      phase: this.phase,
      backend: this.backendFor(this.phase),
      elapsedMs: Math.round(elapsed),
      lastProgressMs: this.beaten ? Math.round(this.lastBeatAt - this.phaseEnteredAt) : -1,
      silentMs: Math.round(this.lastMessageAt === undefined ? t - this.startedAt : t - this.lastMessageAt),
      expectedMs: this.limits.expectedMs,
      action: kind === "stall" ? "graceful-cancel" : "observed",
      detail
    };
  }
}

function seconds(ms: number): string {
  return `${Math.round(ms / 1000)} s`;
}

/** One-line wording for the UI and the export error. Watchdog failures are never phrased as user cancellation. */
export function describeWatchdogRecord(record: WatchdogRecord): string {
  const tenths = (ms: number) => (ms < 0 ? "none" : `${(ms / 1000).toFixed(1)} s`);
  return `Watchdog ${record.kind === "stall" ? "stall" : "observation"}: ${record.reason} in ${record.phase} (${record.backend}) · elapsed ${tenths(record.elapsedMs)} · last progress ${tenths(record.lastProgressMs)} after phase entry · expected ${tenths(record.expectedMs)} · action ${record.action} · ${record.detail}`;
}
