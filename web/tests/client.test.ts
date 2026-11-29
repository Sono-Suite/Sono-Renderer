import assert from 'node:assert/strict';
import test from 'node:test';
import { createSonoClient, SonoApiError } from '../src/lib/api/client.ts';

const info = { title: 'Test server', buttons: [], configuration: { options: [] } };
const mockFetch = (handler: (input: string | URL | Request, init?: RequestInit) => Promise<Response>) =>
  handler as typeof fetch;

test('preserves configured prefixes for browser and server requests', async () => {
  for (const baseUrl of ['/server/', '/server', 'http://localhost:39039/', 'http://localhost:39039/server/']) {
    const client = createSonoClient({ baseUrl, fetch: mockFetch(async (url) => {
      assert.equal(url, `${baseUrl.replace(/\/+$/, '')}/sonolus/info`);
      return Response.json({ ...info, extension: true });
    }) });
    assert.equal((await client.getServerInfo()).extension, true);
  }
});

test('reports HTTP, schema, JSON, and network failures', async () => {
  const cases = [
    ['http', async () => new Response('', { status: 503 })],
    ['response', async () => Response.json({ title: 123 })],
    ['response', async () => new Response('<html>')],
    ['network', async () => { throw new TypeError('offline'); }]
  ] as const;
  for (const [kind, handler] of cases) {
    const client = createSonoClient({ baseUrl: '/', fetch: mockFetch(handler) });
    await assert.rejects(client.getServerInfo(), (error: unknown) =>
      error instanceof SonoApiError && error.kind === kind);
  }
});

test('aborts requests and body reads on timeout', async () => {
  for (const delayBody of [false, true]) {
    const client = createSonoClient({ baseUrl: '/', timeoutMs: 10, fetch: mockFetch(async (_, init) => {
      const pending = new Promise<never>((_, reject) => {
        init?.signal?.addEventListener('abort', () => reject(new Error('aborted')), { once: true });
      });
      if (!delayBody) return pending;
      const response = Response.json(info);
      response.json = () => pending;
      return response;
    }) });
    await assert.rejects(client.getServerInfo(), (error: unknown) =>
      error instanceof SonoApiError && error.kind === 'timeout');
  }
});

test('rejects invalid service configuration', () => {
  for (const baseUrl of ['//other-host/', 'file:///tmp/', '/server/?key=secret', 'https://user:password@localhost/', '/server/#fragment']) {
    assert.throws(() => createSonoClient({ baseUrl }), SonoApiError);
  }
  assert.throws(() => createSonoClient({ baseUrl: '/', timeoutMs: 0 }), SonoApiError);
});
