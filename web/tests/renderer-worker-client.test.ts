import assert from 'node:assert/strict';
import { register } from 'node:module';
import test from 'node:test';

// AUD-011: after the renderer worker reports a fatal error, RendererWorkerClient rejected only
// the requests that were pending at that moment. Later requests were posted to a worker that may
// never answer and waited forever. The fake worker below never replies after onerror, which is
// the dead-worker case that the audit row describes.

// client.ts uses extensionless relative imports that Node's ESM resolver cannot load, so a
// small in-memory hook resolves them to their .ts sources for this test only.
register(
  `data:text/javascript,${encodeURIComponent(`
    export async function resolve(specifier, context, next) {
      try {
        return await next(specifier, context);
      } catch (error) {
        if (error?.code === 'ERR_MODULE_NOT_FOUND' && /^\\.{1,2}\\//.test(specifier) && !/\\.[cm]?[jt]s$/.test(specifier)) {
          return next(specifier + '.ts', context);
        }
        throw error;
      }
    }
  `)}`
);

class FakeWorker {
  static instances: FakeWorker[] = [];
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onerror: ((event: { message: string }) => void) | null = null;
  posted: Array<{ id: number; type: string }> = [];
  terminated = false;

  constructor() {
    FakeWorker.instances.push(this);
  }

  postMessage(message: { id: number; type: string }): void {
    this.posted.push(message);
  }

  terminate(): void {
    this.terminated = true;
  }

  reply(id: number, ok: boolean, result?: unknown, error?: string): void {
    this.onmessage?.({ data: { id, ok, result, error } });
  }
}

(globalThis as { Worker?: unknown }).Worker = FakeWorker;
const { RendererWorkerClient } = await import('../src/lib/renderer/client.ts');

async function outcome(promise: Promise<unknown>): Promise<'resolved' | 'rejected' | 'pending'> {
  return Promise.race([
    promise.then(() => 'resolved' as const, () => 'rejected' as const),
    new Promise<'pending'>((resolve) => setTimeout(() => resolve('pending'), 50))
  ]);
}

test('requests made after a fatal worker error reject instead of waiting forever', async () => {
  FakeWorker.instances.length = 0;
  const client = new RendererWorkerClient('/base/');
  const worker = FakeWorker.instances[0];
  worker.reply(worker.posted[0].id, true, null);
  await client.ready;

  worker.onerror?.({ message: 'renderer worker crashed' });

  assert.notEqual(await outcome(client.reset()), 'pending', 'reset() hung after the worker failed');
  assert.notEqual(await outcome(client.memoryInfo()), 'pending', 'memoryInfo() hung after the worker failed');
  assert.notEqual(await outcome(client.renderFrame(0, 30, 16, 16)), 'pending');
  assert.equal(worker.terminated, true, 'a failed worker must be terminated');
  client.dispose();
});

test('requests made after a worker fails during initialization reject', async () => {
  FakeWorker.instances.length = 0;
  const client = new RendererWorkerClient('/base/');
  const worker = FakeWorker.instances[0];
  client.ready.catch(() => undefined);
  worker.onerror?.({ message: 'module failed to load' });

  assert.equal(await outcome(client.ready), 'rejected');
  assert.notEqual(await outcome(client.memoryInfo()), 'pending', 'memoryInfo() hung after initialization failed');
  client.dispose();
});
