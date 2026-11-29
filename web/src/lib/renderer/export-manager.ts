import type { ExportFiles, ExportResult, ExportSettings, ExportTelemetry } from './export-types';
type State = { running: boolean; telemetry?: ExportTelemetry; result?: ExportResult; error?: string };
/** Module lifetime survives Svelte route navigation. Reload/closing still destroys a browser job. */
class ExportManager {
  state: State = { running: false };
  private worker?: Worker;
  private listeners = new Set<(state: State) => void>();
  private cancelTimer?: ReturnType<typeof setTimeout>;
  private reject?: (error: Error) => void;
  private cleanup?: () => void;
  private startedAt = 0;
  subscribe(listener: (state: State) => void) { this.listeners.add(listener); listener(this.state); return () => this.listeners.delete(listener); }
  private notify() { for (const listener of this.listeners) listener(this.state); }
  cancel() {
    if (!this.state.running) return;
    clearTimeout(this.cancelTimer);
    this.worker?.postMessage({ type: 'cancel' });
    this.cancelTimer = setTimeout(() => { if (this.state.running) { const reject = this.reject; this.state = { ...this.state, running: false, error: 'Export cancelled; stalled worker terminated.', telemetry: this.state.telemetry ? { ...this.state.telemetry, phase: 'cancelled', workerStatus: 'cancelled; worker terminated', message: 'Cancellation exceeded the five-second cleanup window.' } : undefined }; this.cleanup?.(); reject?.(new Error(this.state.error)); } }, 5000);
  }
  loseDevice() { this.worker?.postMessage({ type: 'lose_device' }); }
  start(files: ExportFiles, settings: ExportSettings, base: string, fileHandle?: FileSystemFileHandle): Promise<ExportResult> {
    if (this.state.running) throw new Error('An export is already running. Return to its progress or cancel it first.');
    const jobStarted = performance.now();
    this.startedAt = performance.now();
    this.state = { running: true, telemetry: { phase:'preparation',frames:0,totalFrames:0,chartTime:0,frameProgress:0,workflowStep:1,workflowSteps:7,phaseProgress:null,phaseElapsedMs:0,lastProgressElapsedMs:0,phaseTimingsMs:{},elapsedMs:0,throughput:0,etaSeconds:null,workerStatus:'starting export worker',outputBytes:0,diagnostics:{watchdogWarnings:0},evaluationMs:0,rasterMs:0,encodingMs:0 } }; this.notify();
    const worker = new Worker(new URL('./export.worker.ts', import.meta.url), { type: 'module' }); this.worker = worker;
    let lastMessage = performance.now();
    const heartbeat = setInterval(() => {
      if (this.state.running && this.state.telemetry && performance.now() - lastMessage > 15000) {
        const silence=performance.now()-lastMessage,warnings=this.state.telemetry.diagnostics.watchdogWarnings;
        if(warnings<3&&Math.floor(silence/15000)>warnings){this.state = { ...this.state, telemetry: { ...this.state.telemetry, workerStatus: `worker unresponsive; no heartbeat for ${Math.floor(silence/1000)} s`,message:'The export worker has not responded. The watchdog is diagnostic and will not cancel this job.',diagnostics:{...this.state.telemetry.diagnostics,watchdogWarnings:warnings+1} } }; this.notify();}
      }
    }, 5000);
    // decodeAudioData is not available in dedicated workers. This offline-only
    // decoder runs on the owning document without creating a playback clock.
    let decoder: OfflineAudioContext | undefined;
    const beforeUnload = (event: BeforeUnloadEvent) => { event.preventDefault(); event.returnValue = ''; };
    window.addEventListener('beforeunload', beforeUnload);
    return new Promise<ExportResult>((resolve, reject) => {
      this.reject = reject;
      const finish = () => {
        clearTimeout(this.cancelTimer); clearInterval(heartbeat); window.removeEventListener('beforeunload', beforeUnload); worker.terminate(); this.worker = undefined; this.reject = undefined; this.cleanup = undefined; decoder = undefined;
        const name = this.state.telemetry?.temporaryFile;
        if (name && /^sono-export-[0-9a-f-]+\.(webm|f32)$/.test(name)) void (async () => {
          const root = await navigator.storage.getDirectory();
          for (let attempt = 0; attempt < 5; attempt++) { try { await root.removeEntry(name); return; } catch (error) { if ((error as DOMException).name === 'NotFoundError') return; await new Promise((resolve) => setTimeout(resolve, 200)); } }
        })().catch(() => {});
        this.notify();
      };
      this.cleanup = finish;
      worker.onmessage = async ({ data }) => {
        lastMessage = performance.now();
        if (data.type === 'decode') {
          try {
            decoder ??= new OfflineAudioContext(2, 1, 48000);
            const decoded = await decoder.decodeAudioData(data.bytes);
            if (decoded.numberOfChannels > 2 || decoded.length * decoded.numberOfChannels * 4 > 128 * 1024 * 1024) throw new Error('Audio decoder output exceeds mono/stereo or 128 MiB limits.');
            const channels = Array.from({ length: decoded.numberOfChannels }, (_, index) => decoded.getChannelData(index).slice());
            worker.postMessage({ type: 'decoded', id: data.id, clip: { sampleRate: decoded.sampleRate, channels } }, channels.map((channel) => channel.buffer));
          } catch (error) { worker.postMessage({ type: 'decoded', id: data.id, error: String(error) }); }
        } else if (data.type === 'progress') { this.state = { running: true, telemetry: data.telemetry }; this.notify(); }
        else if (data.type === 'complete') { data.result.deliveryMs=performance.now()-jobStarted; data.result.telemetry={...data.result.telemetry,phase:'file-delivery',workerStatus:'delivering',diagnostics:{...data.result.telemetry.diagnostics,deliveryStatus:'result received by page',deliveredBytes:data.result.blob.size}}; this.state = { running: false, telemetry: data.result.telemetry, result: data.result }; finish(); resolve(data.result); }
        else if (data.type === 'error') { this.state = { ...this.state, running: false, error: data.error, telemetry: this.state.telemetry ? { ...this.state.telemetry, workerStatus: data.cancelled ? 'cancelled' : 'failed', phase: data.cancelled ? 'cancelled' : 'failed',message:data.error } : undefined }; finish(); reject(new Error(data.error)); }
      };
      worker.onerror = (event) => { this.state = { ...this.state, running: false, error: event.message,telemetry:this.state.telemetry?{...this.state.telemetry,phase:'failed',workerStatus:'failed',message:event.message}:undefined }; finish(); reject(new Error(event.message)); };
      worker.postMessage({ type: 'start', files, settings, base, fileHandle });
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
