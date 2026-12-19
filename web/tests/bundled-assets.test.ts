import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import {
  clearBundledAssetMemoryCache,
  loadBundledNseAssets,
  loadBundledPresentationAsset
} from '../src/lib/renderer/bundled-assets.ts';

function sha256(bytes: Uint8Array): string {
  return createHash('sha256').update(bytes).digest('hex');
}

function createFakeCacheStorage() {
  const store = new Map<string, Response>();
  const keyOf = (request: RequestInfo | URL) => {
    const raw = typeof request === 'string' ? request : request instanceof URL ? request.href : request.url;
    return new URL(raw, 'http://localhost').href;
  };
  const cache: Cache = {
    async match(request: RequestInfo | URL) {
      const hit = store.get(keyOf(request));
      return hit ? hit.clone() : undefined;
    },
    async put(request: RequestInfo | URL, response: Response) {
      store.set(keyOf(request), response.clone());
    },
    async delete(request: RequestInfo | URL) {
      return store.delete(keyOf(request));
    },
    async keys() {
      return [...store.keys()].map((url) => new Request(url));
    },
    async add() { throw new Error('unused'); },
    async addAll() { throw new Error('unused'); },
    async matchAll() { return []; }
  };
  const cachesImpl = {
    async open() { return cache; },
    async has() { return true; },
    async delete() { return true; },
    async keys() { return ['sono-bundled-assets-v1']; },
    async match() { return undefined; }
  } as unknown as CacheStorage;
  return { store, keyOf, cachesImpl };
}

test('loads NSE manifests in parallel, persists in Cache API, and reuses in-memory cache', async () => {
  clearBundledAssetMemoryCache();
  const engineBytes = new Uint8Array([1, 2, 3, 4]);
  const skinBytes = new Uint8Array([5, 6, 7, 8]);
  const engineSha = sha256(engineBytes);
  const skinSha = sha256(skinBytes);
  const requests: string[] = [];
  const { store, cachesImpl } = createFakeCacheStorage();

  const fetchImpl = (async (input: string | URL | Request) => {
    const url = String(input);
    requests.push(url);
    if (url.endsWith('/nse/manifest.json')) {
      return Response.json({
        engine_npm_package: '@next-sekai/sonolus-next-sekai-engine',
        engine_npm_version: '2.19.0',
        sonolus_engine_format_version: 13,
        archive_sha256: engineSha,
        next_sekai_skin: { name: 'coconut-next-sekai-1', item_version: 4, archive_sha256: skinSha }
      });
    }
    if (url.endsWith('/nse/next-sekai-skin-manifest.json')) {
      return Response.json({
        official_item: { name: 'coconut-next-sekai-1', version: 4 },
        archive_sha256: skinSha
      });
    }
    if (url.startsWith('/nse/next-sekai-engine.zip?sha256=')) return new Response(engineBytes);
    if (url.startsWith('/nse/next-sekai-skin.scp?sha256=')) return new Response(skinBytes);
    return new Response('not found', { status: 404 });
  }) as typeof fetch;

  const first = await loadBundledNseAssets('', { fetchImpl, cachesImpl });
  assert.equal(first.engineVersion, '2.19.0');
  assert.equal(first.skinVersion, 4);
  assert.equal(requests.length, 4);
  assert.equal(store.size, 4);

  // Second call hits module memory cache (0 extra requests).
  const second = await loadBundledNseAssets('', { fetchImpl, cachesImpl });
  assert.equal(second.engineFile, first.engineFile);
  assert.equal(second.skinFile, first.skinFile);
  assert.equal(requests.length, 4);

  // After clearing memory cache, Cache API serves archives offline with zero archive fetches.
  clearBundledAssetMemoryCache();
  const offlineRequests: string[] = [];
  const offlineFetch = (async (input: string | URL | Request) => {
    const url = String(input);
    offlineRequests.push(url);
    throw new TypeError('offline');
  }) as typeof fetch;
  const third = await loadBundledNseAssets('', { fetchImpl: offlineFetch, cachesImpl });
  assert.equal(third.engineSha256, engineSha);
  assert.equal(third.skinSha256, skinSha);
  assert.deepEqual(offlineRequests, ['/nse/manifest.json', '/nse/next-sekai-skin-manifest.json']);
});

test('evicts stale presentation archive entries when hash rotates and rejects checksum mismatches', async () => {
  clearBundledAssetMemoryCache();
  const { store, keyOf, cachesImpl } = createFakeCacheStorage();
  const oldKey = keyOf('/presentation/next-sekai-ui-pack-000000000000.zip?sha256=' + '0'.repeat(64));
  store.set(oldKey, new Response(new Uint8Array([9])));

  const packBytes = new Uint8Array([10, 20, 30]);
  const packSha = sha256(packBytes);
  const archiveName = `next-sekai-ui-pack-${packSha.slice(0, 12)}.zip`;
  const fetchImpl = (async (input: string | URL | Request) => {
    const url = String(input);
    if (url.endsWith('/presentation/manifest.json')) {
      return Response.json({
        id: 'sono-reference',
        archive: archiveName,
        archive_bytes: packBytes.byteLength,
        archive_sha256: packSha
      });
    }
    if (url.startsWith(`/presentation/${archiveName}?sha256=`)) return new Response(packBytes);
    return new Response('not found', { status: 404 });
  }) as typeof fetch;

  const loaded = await loadBundledPresentationAsset('', { fetchImpl, cachesImpl });
  assert.equal(loaded.archiveSha256, packSha);
  assert.equal(store.has(oldKey), false);
  assert.equal(store.has(keyOf(`/presentation/${archiveName}?sha256=${packSha}`)), true);

  // Tampered payload must reject and not poison cache.
  clearBundledAssetMemoryCache();
  const badStore = createFakeCacheStorage();
  const badFetch = (async (input: string | URL | Request) => {
    const url = String(input);
    if (url.endsWith('/presentation/manifest.json')) {
      return Response.json({
        id: 'sono-reference',
        archive: archiveName,
        archive_bytes: packBytes.byteLength,
        archive_sha256: packSha
      });
    }
    return new Response(new Uint8Array([10, 20, 99]));
  }) as typeof fetch;
  await assert.rejects(
    loadBundledPresentationAsset('', { fetchImpl: badFetch, cachesImpl: badStore.cachesImpl }),
    /SHA-256/
  );
  assert.equal(badStore.store.has(keyOf(`/presentation/${archiveName}?sha256=${packSha}`)), false);
});
