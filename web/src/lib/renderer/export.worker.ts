import { runWorkerExport } from './worker-export';
import type { ExportFiles, ExportSettings } from './export-types';
import { RendererWorkerClient } from './client';
import type { PcmClip } from './offline-audio';
const scope = self as unknown as { postMessage(value: unknown, transfer?: Transferable[]): void; onmessage: (event: MessageEvent) => void };
const abort = new AbortController();
let renderer: RendererWorkerClient | undefined;
let nextDecode = 0;
const decodes = new Map<number, { resolve: (value: PcmClip) => void; reject: (reason: Error) => void }>();
const decode = (bytes: ArrayBuffer) => new Promise<PcmClip>((resolve, reject) => {
  const id = ++nextDecode; decodes.set(id, { resolve, reject }); scope.postMessage({ type: 'decode', id, bytes }, [bytes]);
});
scope.onmessage = async ({ data }) => {
  if (data.type === 'cancel') { abort.abort(new DOMException('Export cancelled.', 'AbortError')); renderer?.cancelPending(); for (const pending of decodes.values()) pending.reject(new Error('Export cancelled.')); decodes.clear(); return; }
  if (data.type === 'lose_device') { await renderer?.loseDevice(); return; }
  if (data.type === 'decoded') { const pending = decodes.get(data.id); decodes.delete(data.id); if (data.error) pending?.reject(new Error(data.error)); else pending?.resolve(data.clip); return; }
  if (data.type !== 'start') return;
  try {
    const shared = data.port ? new RendererWorkerClient(data.base, data.port as MessagePort) : undefined;
    const result = await runWorkerExport(data.files as ExportFiles, data.settings as ExportSettings, data.base, abort.signal, decode, (telemetry) => scope.postMessage({ type: 'progress', telemetry }), (client) => { renderer = client; }, data.fileHandle, shared);
    scope.postMessage({ type: 'complete', result });
  } catch (error) { scope.postMessage({ type: 'error', error: error instanceof Error ? error.message : String(error), cancelled: abort.signal.aborted }); }
};
