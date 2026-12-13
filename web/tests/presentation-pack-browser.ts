export {};

async function run() {
  const workerPath = await fetch('/__test__/config').then(async (response) => {
    if (!response.ok) throw new Error(`browser test config returned HTTP ${response.status}`);
    return (await response.json() as { worker: string }).worker;
  });
  const manifestResponse = await fetch('/presentation/manifest.json', { cache: 'no-store' });
  if (!manifestResponse.ok) throw new Error(`pinned presentation manifest returned HTTP ${manifestResponse.status}`);
  const manifest = await manifestResponse.json() as { archive: string; archive_bytes: number; archive_sha256: string };
  const archiveResponse = await fetch(`/presentation/${manifest.archive}?sha256=${manifest.archive_sha256}`, { cache: 'force-cache' });
  if (!archiveResponse.ok) throw new Error(`pinned presentation archive returned HTTP ${archiveResponse.status}`);
  const archive = await archiveResponse.arrayBuffer();
  const digest = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', archive)), (byte) => byte.toString(16).padStart(2, '0')).join('');
  if (archive.byteLength !== manifest.archive_bytes || digest !== manifest.archive_sha256) throw new Error('browser presentation archive integrity check failed');

  const worker = new Worker(workerPath, { type: 'module' });
  let id = 1;
  const pending = new Map<number, { resolve(value: unknown): void; reject(error: Error): void }>();
  worker.onmessage = ({ data }) => {
    const request = pending.get(data.id);
    if (!request) return;
    pending.delete(data.id);
    if (data.ok) request.resolve(data.result);
    else request.reject(new Error(data.error ?? 'renderer worker failed'));
  };
  const rpc = (type: string, payload: object = {}, transfer: Transferable[] = []) => new Promise<unknown>((resolve, reject) => {
    const requestId = id++;
    pending.set(requestId, { resolve, reject });
    worker.postMessage({ id: requestId, type, ...payload }, transfer);
  });
  try {
    await rpc('initialize');
    const level = new TextEncoder().encode('{"entities":[]}');
    await rpc('load_level', { bytes: level.buffer }, [level.buffer]);
    await rpc('load_presentation', { bytes: archive }, [archive]);
    await rpc('set_presentation_options', { enabled: true, animate: true, duration: 180 });
    return { status: 'PASS', browser: navigator.userAgent, archive: manifest.archive, archiveBytes: manifest.archive_bytes, sha256: digest, enabled: true };
  } finally {
    worker.terminate();
  }
}

document.body.dataset.state = 'running';
void run().then((result) => {
  document.body.dataset.result = JSON.stringify(result);
  document.body.dataset.state = 'complete';
}).catch((error: unknown) => {
  document.body.dataset.error = error instanceof Error ? error.stack ?? error.message : String(error);
  document.body.dataset.state = 'failed';
});
