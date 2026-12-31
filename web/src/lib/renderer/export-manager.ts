import type { RendererWorkerClient } from './client';
import type { ExportFiles, ExportResult, ExportSettings, ExportTelemetry } from './export-types';
import { ExportWatchdog, WATCHDOG_CHECK_INTERVAL_MS, describeWatchdogRecord, watchdogBackendFor, type WatchdogRecord, type WatchdogWorkload } from './export-watchdog.ts';
type State = { running: boolean; telemetry?: ExportTelemetry; result?: ExportResult; error?: string };
/** Bounded cleanup after a cancel or watchdog stall: the worker gets this long to settle before it is terminated. */
const CANCEL_GRACE_MS = 5000;
/** Module lifetime survives Svelte route navigation. Reload/closing still destroys a browser job. */
class ExportManager {
  state: State = { running: false };
  private worker?: Worker;
  private listeners = new Set<(state: State) => void>();
  private graceTimer?: ReturnType<typeof setTimeout>;
  private reject?: (error: Error) => void;
  private cleanup?: () => void;
  private watch?: ExportWatchdog;
  /** The watchdog stall that ended this job. Once set, the job can only settle as a failure. */
  private stalled?: { record: WatchdogRecord; error: string };
  private startedAt = 0;
  subscribe(listener: (state: State) => void) { this.listeners.add(listener); listener(this.state); return () => this.listeners.delete(listener); }
  private notify() { for (const listener of this.listeners) listener(this.state); }
  cancel() {
    if (!this.state.running || this.stalled) return;
    this.requestStop({ error: 'Export cancelled; stalled worker terminated.', phase: 'cancelled', workerStatus: 'cancelled; worker terminated', message: 'Cancellation exceeded the five-second cleanup window.' });
  }
  loseDevice() { this.worker?.postMessage({ type: 'lose_device' }); }
  /**
   * Asks the worker to stop, then terminates it once the grace window has passed. Used for user
   * cancellation and for watchdog stalls alike; the end state names which one it was.
   */
  private requestStop(end: { error: string; phase: 'cancelled' | 'failed'; workerStatus: string; message: string }) {
    this.worker?.postMessage({ type: 'cancel' });
    clearTimeout(this.graceTimer);
    this.graceTimer = setTimeout(() => {
      if (!this.state.running) return;
      const reject = this.reject;
      this.state = { ...this.state, running: false, error: end.error, telemetry: this.state.telemetry ? { ...this.state.telemetry, phase: end.phase, workerStatus: end.workerStatus, message: end.message } : undefined };
      this.cleanup?.();
      reject?.(new Error(end.error));
    }, CANCEL_GRACE_MS);
  }
  /** Stops a job that the watchdog found stalled: graceful cancel, then termination. Never reported as success or as a user cancel. */
  private stall(record: WatchdogRecord) {
    if (!this.state.running || this.stalled) return;
    const error = `Watchdog stall: ${describeWatchdogRecord(record)}`;
    this.stalled = { record, error };
    this.state = { ...this.state, telemetry: this.state.telemetry ? this.withWatchdog({ ...this.state.telemetry, phase: 'failed', workerStatus: 'watchdog stall; graceful cancel requested', message: error }, record) : undefined };
    this.notify();
    this.requestStop({ error, phase: 'failed', workerStatus: 'watchdog stall; worker terminated', message: `${error} Cleanup window exceeded; the worker was terminated.` });
  }
  private withWatchdog(telemetry: ExportTelemetry, record: WatchdogRecord | undefined): ExportTelemetry {
    return record ? { ...telemetry, diagnostics: { ...telemetry.diagnostics, watchdog: record } } : telemetry;
  }
  start(files: ExportFiles, settings: ExportSettings, base: string, fileHandle?: FileSystemFileHandle, preview?: RendererWorkerClient): Promise<ExportResult> {
    if (this.state.running) throw new Error('An export is already running. Return to its progress or cancel it first.');
    const jobStarted = performance.now();
    this.startedAt = performance.now();
    this.stalled = undefined;
    this.state = { running: true, telemetry: { phase:'preparation',frames:0,totalFrames:0,chartTime:0,frameProgress:0,workflowStep:1,workflowSteps:7,phaseProgress:null,phaseElapsedMs:0,lastProgressElapsedMs:0,phaseTimingsMs:{},elapsedMs:0,throughput:0,etaSeconds:null,workerStatus:'starting export worker',outputBytes:0,diagnostics:{watchdogWarnings:0},evaluationMs:0,rasterMs:0,encodingMs:0 } }; this.notify();
    let worker: Worker;
    try { worker = new Worker(new URL('./export.worker.ts', import.meta.url), { type: 'module' }); }
    catch (error) {
      // A worker that cannot be created must not leave the manager marked as running.
      this.state = { running: false, error: String(error) }; this.notify();
      throw error;
    }
    this.worker = worker;
    const workloadOf = (frames: number): WatchdogWorkload => ({
      frameCount: frames > 0 ? frames : undefined,
      chartSeconds: frames > 0 && settings.fps > 0 ? frames / settings.fps : undefined,
      width: settings.width, height: settings.height, fps: settings.fps,
      effects: [settings.hud, settings.watermark, settings.animateScore, settings.mvEnabled, settings.replayTouchOverlay].filter(Boolean).length
    });
    const watch = new ExportWatchdog(performance.now(), {
      workload: workloadOf(0),
      backendFor: (phase) => watchdogBackendFor(phase, settings.backend, settings.hardwareAcceleration)
    });
    this.watch = watch;
    // Progress-based watchdog: any worker message is a heartbeat, but only changed counters count as
    // progress. The page evaluates about once a second. A hidden page is not evaluated, and browser
    // throttling gaps are not counted as silence (see ExportWatchdog.check).
    const monitor = setInterval(() => {
      if (!this.state.running || this.watch !== watch || this.stalled) return;
      const result = watch.check(performance.now(), typeof document !== 'undefined' && document.visibilityState === 'hidden');
      if (result.observed && this.state.telemetry) {
        const observed = result.observed;
        this.state = { ...this.state, telemetry: { ...this.state.telemetry, workerStatus: `watchdog observation: ${observed.reason}`, message: `${observed.detail}. The job continues; no automatic cancellation.`, diagnostics: { ...this.state.telemetry.diagnostics, watchdogWarnings: this.state.telemetry.diagnostics.watchdogWarnings + 1, watchdog: observed } } };
        this.notify();
      }
      if (result.stall) this.stall(result.stall);
    }, WATCHDOG_CHECK_INTERVAL_MS);
    // decodeAudioData is not available in dedicated workers. This offline-only
    // decoder runs on the owning document without creating a playback clock.
    let decoder: OfflineAudioContext | undefined;
    // The preview's renderer already holds these files; the export borrows it until it ends.
    let loan: ReturnType<RendererWorkerClient['lend']> | undefined;
    const beforeUnload = (event: BeforeUnloadEvent) => { event.preventDefault(); event.returnValue = ''; };
    window.addEventListener('beforeunload', beforeUnload);
    return new Promise<ExportResult>((resolve, reject) => {
      this.reject = reject;
      const finish = () => {
        clearTimeout(this.graceTimer); clearInterval(monitor); window.removeEventListener('beforeunload', beforeUnload); worker.terminate(); loan?.release(); loan = undefined; this.worker = undefined; this.reject = undefined; this.cleanup = undefined; this.watch = undefined; decoder = undefined;
        const name = this.state.telemetry?.temporaryFile;
        if (name && /^sono-export-[0-9a-f-]+\.(webm|f32)$/.test(name)) void (async () => {
          const root = await navigator.storage.getDirectory();
          // A terminated worker releases its OPFS sync handle asynchronously, so removal can stay locked for a
          // few seconds after the worker is gone. Retry for about 10 s before giving up.
          for (let attempt = 0; attempt < 50; attempt++) { try { await root.removeEntry(name); return; } catch (error) { if ((error as DOMException).name === 'NotFoundError') return; await new Promise((resolve) => setTimeout(resolve, 200)); } }
        })().catch(() => {});
        this.notify();
      };
      this.cleanup = finish;
      // A watchdog stall always ends as a failure, even if the worker managed to send a result first.
      const settleStalled = () => {
        const stalled = this.stalled;
        if (!stalled) return false;
        this.state = { running: false, telemetry: this.state.telemetry ? this.withWatchdog({ ...this.state.telemetry, phase: 'failed', workerStatus: 'watchdog stall; worker terminated', message: stalled.error }, stalled.record) : undefined, error: stalled.error };
        finish(); reject(new Error(stalled.error));
        return true;
      };
      worker.onmessage = async ({ data }) => {
        watch.heartbeat(performance.now());
        if (data.type === 'decode') {
          try {
            decoder ??= new OfflineAudioContext(2, 1, 48000);
            const decoded = await decoder.decodeAudioData(data.bytes);
            if (decoded.numberOfChannels > 2 || decoded.length * decoded.numberOfChannels * 4 > 128 * 1024 * 1024) throw new Error('Audio decoder output exceeds mono/stereo or 128 MiB limits.');
            const channels = Array.from({ length: decoded.numberOfChannels }, (_, index) => decoded.getChannelData(index).slice());
            worker.postMessage({ type: 'decoded', id: data.id, clip: { sampleRate: decoded.sampleRate, channels } }, channels.map((channel) => channel.buffer));
          } catch (error) { worker.postMessage({ type: 'decoded', id: data.id, error: String(error) }); }
        } else if (data.type === 'progress') {
          if (this.stalled) return;
          const telemetry = data.telemetry as ExportTelemetry;
          watch.observe(performance.now(), telemetry);
          if (telemetry.totalFrames > 0) watch.updateWorkload(workloadOf(telemetry.totalFrames));
          this.state = { running: true, telemetry: this.withWatchdog(telemetry, watch.current?.kind === 'observed' ? watch.current : undefined) }; this.notify();
        }
        else if (data.type === 'complete') {
          if (settleStalled()) return;
          data.result.deliveryMs=performance.now()-jobStarted; data.result.telemetry={...data.result.telemetry,phase:'file-delivery',workerStatus:'delivering',diagnostics:{...data.result.telemetry.diagnostics,deliveryStatus:'result received by page',deliveredBytes:data.result.blob.size}}; this.state = { running: false, telemetry: data.result.telemetry, result: data.result }; finish(); resolve(data.result);
        }
        else if (data.type === 'error') {
          if (settleStalled()) return;
          this.state = { ...this.state, running: false, error: data.error, telemetry: this.state.telemetry ? { ...this.state.telemetry, workerStatus: data.cancelled ? 'cancelled' : 'failed', phase: data.cancelled ? 'cancelled' : 'failed',message:data.error } : undefined }; finish(); reject(new Error(data.error));
        }
      };
      worker.onerror = (event) => {
        if (settleStalled()) return;
        this.state = { ...this.state, running: false, error: event.message,telemetry:this.state.telemetry?{...this.state.telemetry,phase:'failed',workerStatus:'failed',message:event.message}:undefined }; finish(); reject(new Error(event.message));
      };
      // A job that cannot be posted (an uncloneable value) must end, not stay running forever.
      try {
        loan = preview?.lend((error) => worker.onerror?.({ message: error.message } as ErrorEvent));
        worker.postMessage({ type: 'start', files, settings, base, fileHandle, port: loan?.port }, loan ? [loan.port] : []);
      }
      catch (error) {
        const message = `Export could not start: ${error instanceof Error ? error.message : String(error)}`;
        this.state = { running: false, error: message }; finish(); reject(new Error(message));
      }
    });
  }
  markDelivered(status: string, bytes: number) {
    if(!this.state.result||!this.state.telemetry)return;
    const now=performance.now(),previous=this.state.telemetry.phase;
    const deliveryMs=Math.max(0,now-this.startedAt-this.state.telemetry.elapsedMs);
    const telemetry:ExportTelemetry={...this.state.telemetry,phase:'completed',workflowStep:this.state.telemetry.workflowSteps,workerStatus:'complete',message:status,elapsedMs:now-this.startedAt,phaseElapsedMs:deliveryMs,phaseTimingsMs:{...this.state.telemetry.phaseTimingsMs,[previous]:(this.state.telemetry.phaseTimingsMs[previous]??0)+deliveryMs},diagnostics:{...this.state.telemetry.diagnostics,deliveryStatus:status,deliveredBytes:bytes}};
    this.state={...this.state,telemetry,result:{...this.state.result,telemetry}};this.notify();
  }
}
export const exportManager = new ExportManager();
