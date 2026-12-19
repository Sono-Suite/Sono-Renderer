import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { unzipSync } from 'fflate';
import {
  NSE_NPM_LATEST_URL,
  NSE_SKIN_API_URL,
  NSE_SKIN_NAME,
  NSE_SKIN_SERVER,
  checkForNseUpdates,
  checkNextSekaiSkinUpdate,
  checkNseEngineUpdate,
  clearBundledAssetMemoryCache,
  compareSemver,
  loadBundledNseAssets,
  loadBundledPresentationAsset,
  resetBundledSkinOverride,
  updateNextSekaiSkin
} from '../src/lib/renderer/bundled-assets.ts';

function sha1(bytes: Uint8Array): string {
  return createHash('sha1').update(bytes).digest('hex');
}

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
  const defaultsBytes = new Uint8Array([9, 10, 11, 12, 13]);
  const engineSha = sha256(engineBytes);
  const skinSha = sha256(skinBytes);
  const defaultsSha = sha256(defaultsBytes);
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
    if (url.endsWith('/nse/next-sekai-defaults-manifest.json')) {
      return Response.json({
        schema_version: 1,
        official_items: [
          { kind: 'effects', name: 'coconut-next-sekai-1', version: 5 },
          { kind: 'particles', name: 'coconut-next-sekai-1', version: 3 },
          { kind: 'backgrounds', name: 'coconut-next-sekai-1', version: 2 }
        ],
        archive_sha256: defaultsSha,
        archive_bytes: defaultsBytes.byteLength
      });
    }
    if (url.startsWith('/nse/next-sekai-engine.zip?sha256=')) return new Response(engineBytes);
    if (url.startsWith('/nse/next-sekai-skin.scp?sha256=')) return new Response(skinBytes);
    if (url.startsWith('/nse/next-sekai-defaults.scp?sha256=')) return new Response(defaultsBytes);
    return new Response('not found', { status: 404 });
  }) as typeof fetch;

  const first = await loadBundledNseAssets('', { fetchImpl, cachesImpl });
  assert.equal(first.engineVersion, '2.19.0');
  assert.equal(first.skinVersion, 4);
  assert.ok(first.defaultsFile);
  assert.equal(first.defaultsSha256, defaultsSha);
  assert.equal(first.defaultsBytes, defaultsBytes.byteLength);
  assert.deepEqual(first.defaultsVersions, { effects: 5, particles: 3, backgrounds: 2 });
  assert.equal(requests.length, 6);
  assert.equal(store.size, 6);

  // Second call hits module memory cache (0 extra requests).
  const second = await loadBundledNseAssets('', { fetchImpl, cachesImpl });
  assert.equal(second.engineFile, first.engineFile);
  assert.equal(second.skinFile, first.skinFile);
  assert.equal(second.defaultsFile, first.defaultsFile);
  assert.equal(requests.length, 6);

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
  assert.equal(third.defaultsSha256, defaultsSha);
  assert.equal(third.defaultsBytes, defaultsBytes.byteLength);
  assert.deepEqual(third.defaultsVersions, { effects: 5, particles: 3, backgrounds: 2 });
  assert.deepEqual(offlineRequests, [
    '/nse/manifest.json',
    '/nse/next-sekai-skin-manifest.json',
    '/nse/next-sekai-defaults-manifest.json'
  ]);
});

test('rejects tampered next-sekai-defaults.scp SHA-256 and falls back when defaults manifest is absent', async () => {
  clearBundledAssetMemoryCache();
  const engineBytes = new Uint8Array([1, 2, 3, 4]);
  const skinBytes = new Uint8Array([5, 6, 7, 8]);
  const defaultsBytes = new Uint8Array([9, 10, 11, 12]);
  const engineSha = sha256(engineBytes);
  const skinSha = sha256(skinBytes);
  const defaultsSha = sha256(defaultsBytes);
  const { store, keyOf, cachesImpl } = createFakeCacheStorage();

  const tamperedFetch = (async (input: string | URL | Request) => {
    const url = String(input);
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
    if (url.endsWith('/nse/next-sekai-defaults-manifest.json')) {
      return Response.json({
        schema_version: 1,
        official_items: [
          { kind: 'effects', name: 'coconut-next-sekai-1', version: 5 },
          { kind: 'particles', name: 'coconut-next-sekai-1', version: 3 },
          { kind: 'backgrounds', name: 'coconut-next-sekai-1', version: 2 }
        ],
        archive_sha256: defaultsSha,
        archive_bytes: defaultsBytes.byteLength
      });
    }
    if (url.startsWith('/nse/next-sekai-engine.zip?sha256=')) return new Response(engineBytes);
    if (url.startsWith('/nse/next-sekai-skin.scp?sha256=')) return new Response(skinBytes);
    if (url.startsWith('/nse/next-sekai-defaults.scp?sha256=')) return new Response(new Uint8Array([9, 10, 11, 99]));
    return new Response('not found', { status: 404 });
  }) as typeof fetch;

  await assert.rejects(
    loadBundledNseAssets('', { fetchImpl: tamperedFetch, cachesImpl }),
    /SHA-256/
  );
  assert.equal(store.has(keyOf(`/nse/next-sekai-defaults.scp?sha256=${defaultsSha}`)), false);

  // Missing defaults manifest gracefully returns defaultsFile: null.
  clearBundledAssetMemoryCache();
  const missingDefaultsStore = createFakeCacheStorage();
  const missingDefaultsFetch = (async (input: string | URL | Request) => {
    const url = String(input);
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

  const fallback = await loadBundledNseAssets('', { fetchImpl: missingDefaultsFetch, cachesImpl: missingDefaultsStore.cachesImpl });
  assert.equal(fallback.defaultsFile, null);
  assert.equal(fallback.defaultsSha256, null);
  assert.equal(fallback.defaultsBytes, null);
  assert.equal(fallback.defaultsVersions, null);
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

test('compareSemver and checkNseEngineUpdate handle updates, equality, and CORS/offline gracefully', async () => {
  clearBundledAssetMemoryCache();
  assert.ok(compareSemver('2.20.0', '2.19.0') > 0);
  assert.ok(compareSemver('2.19.0', '2.19.0') === 0);
  assert.ok(compareSemver('2.19.0-beta.1', '2.19.0') < 0);
  assert.ok(compareSemver('3.0.0', '2.99.99') > 0);

  const { cachesImpl } = createFakeCacheStorage();
  const makeFetch = (remoteVersion: string, fail = false) =>
    (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.endsWith('/nse/manifest.json')) {
        return Response.json({ engine_npm_version: '2.19.0' });
      }
      if (url === NSE_NPM_LATEST_URL) {
        if (fail) throw new TypeError('Failed to fetch (CORS/offline)');
        return Response.json({
          version: remoteVersion,
          dist: {
            tarball: `https://registry.npmjs.org/@next-sekai/sonolus-next-sekai-engine/-/sonolus-next-sekai-engine-${remoteVersion}.tgz`,
            shasum: 'a'.repeat(40),
            integrity: 'sha512-test'
          }
        });
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

  const newer = await checkNseEngineUpdate('', { fetchImpl: makeFetch('2.20.1'), cachesImpl });
  assert.equal(newer.ok, true);
  assert.equal(newer.localVersion, '2.19.0');
  assert.equal(newer.latestVersion, '2.20.1');
  assert.equal(newer.updateAvailable, true);
  assert.match(newer.tarballUrl ?? '', /2\.20\.1\.tgz$/);

  const same = await checkNseEngineUpdate('', { fetchImpl: makeFetch('2.19.0'), cachesImpl });
  assert.equal(same.ok, true);
  assert.equal(same.updateAvailable, false);

  const offline = await checkNseEngineUpdate('', { fetchImpl: makeFetch('2.20.1', true), cachesImpl });
  assert.equal(offline.ok, false);
  assert.equal(offline.updateAvailable, false);
  assert.equal(offline.corsOrNetworkError, true);
  assert.equal(offline.localVersion, '2.19.0');
});

test('checkNextSekaiSkinUpdate detects version bump, hash drift, and offline fallback', async () => {
  clearBundledAssetMemoryCache();
  const localHashes = {
    data: '1'.repeat(40),
    texture: '2'.repeat(40),
    thumbnail: '3'.repeat(40)
  };
  const { cachesImpl } = createFakeCacheStorage();
  const makeFetch = (remoteVersion: number, hashes = localHashes, fail = false) =>
    (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.endsWith('/nse/next-sekai-skin-manifest.json')) {
        return Response.json({
          official_item: { name: NSE_SKIN_NAME, version: 4 },
          upstream_content_sha1: localHashes
        });
      }
      if (url === NSE_SKIN_API_URL) {
        if (fail) throw new TypeError('offline');
        return Response.json({
          item: {
            name: NSE_SKIN_NAME,
            version: remoteVersion,
            data: { url: `/sonolus/repository/${hashes.data}`, hash: hashes.data },
            texture: { url: `/sonolus/repository/${hashes.texture}`, hash: hashes.texture },
            thumbnail: { url: `/sonolus/repository/${hashes.thumbnail}`, hash: hashes.thumbnail }
          }
        });
      }
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

  const upToDate = await checkNextSekaiSkinUpdate('', { fetchImpl: makeFetch(4), cachesImpl });
  assert.equal(upToDate.ok, true);
  assert.equal(upToDate.hashesMatch, true);
  assert.equal(upToDate.updateAvailable, false);

  const hashDrift = await checkNextSekaiSkinUpdate('', {
    fetchImpl: makeFetch(4, { ...localHashes, texture: '9'.repeat(40) }),
    cachesImpl
  });
  assert.equal(hashDrift.ok, true);
  assert.equal(hashDrift.hashesMatch, false);
  assert.equal(hashDrift.updateAvailable, true);

  const versionBump = await checkNextSekaiSkinUpdate('', { fetchImpl: makeFetch(5), cachesImpl });
  assert.equal(versionBump.ok, true);
  assert.equal(versionBump.remoteVersion, 5);
  assert.equal(versionBump.updateAvailable, true);

  const offline = await checkNextSekaiSkinUpdate('', { fetchImpl: makeFetch(5, localHashes, true), cachesImpl });
  assert.equal(offline.ok, false);
  assert.equal(offline.updateAvailable, false);
  assert.equal(offline.corsOrNetworkError, true);

  const combined = await checkForNseUpdates('', {
    fetchImpl: async (input) => {
      const url = String(input);
      if (url.endsWith('/nse/manifest.json')) return Response.json({ engine_npm_version: '2.19.0' });
      if (url.endsWith('/nse/next-sekai-skin-manifest.json')) {
        return Response.json({ official_item: { name: NSE_SKIN_NAME, version: 4 }, upstream_content_sha1: localHashes });
      }
      throw new TypeError('offline');
    },
    cachesImpl
  });
  assert.equal(combined.engine.ok, false);
  assert.equal(combined.skin.ok, false);
});

test('updateNextSekaiSkin verifies SHA-1, packages SCP ZIP, prefers override offline, rejects mismatch, and resets to bundled', async () => {
  clearBundledAssetMemoryCache();
  const bundledEngineBytes = new Uint8Array([1, 2, 3, 4]);
  const bundledSkinBytes = new Uint8Array([5, 6, 7, 8]);
  const engineSha = sha256(bundledEngineBytes);
  const bundledSkinSha = sha256(bundledSkinBytes);

  const newData = new TextEncoder().encode('skin-data-v5');
  const newTexture = new TextEncoder().encode('skin-texture-v5');
  const newThumb = new TextEncoder().encode('skin-thumb-v5');
  const dataHash = sha1(newData);
  const textureHash = sha1(newTexture);
  const thumbHash = sha1(newThumb);

  const { store, keyOf, cachesImpl } = createFakeCacheStorage();
  const makeFetch = (corruptTexture = false) =>
    (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.endsWith('/nse/manifest.json')) {
        return Response.json({
          engine_npm_package: '@next-sekai/sonolus-next-sekai-engine',
          engine_npm_version: '2.19.0',
          sonolus_engine_format_version: 13,
          archive_sha256: engineSha,
          next_sekai_skin: { name: NSE_SKIN_NAME, item_version: 4, archive_sha256: bundledSkinSha }
        });
      }
      if (url.endsWith('/nse/next-sekai-skin-manifest.json')) {
        return Response.json({
          official_item: { name: NSE_SKIN_NAME, version: 4 },
          archive_sha256: bundledSkinSha
        });
      }
      if (url.startsWith('/nse/next-sekai-engine.zip?sha256=')) return new Response(bundledEngineBytes);
      if (url.startsWith('/nse/next-sekai-skin.scp?sha256=')) return new Response(bundledSkinBytes);
      if (url === NSE_SKIN_API_URL) {
        return Response.json({
          item: {
            name: NSE_SKIN_NAME,
            title: 'Next SEKAI 01',
            subtitle: 'Next SEKAI',
            author: '##:Burrito#1000',
            version: 5,
            data: { url: `/sonolus/repository/${dataHash}`, hash: dataHash },
            texture: { url: `/sonolus/repository/${textureHash}`, hash: textureHash },
            thumbnail: { url: `/sonolus/repository/${thumbHash}`, hash: thumbHash }
          }
        });
      }
      if (url === new URL(`/sonolus/repository/${dataHash}`, NSE_SKIN_SERVER).href) return new Response(newData);
      if (url === new URL(`/sonolus/repository/${textureHash}`, NSE_SKIN_SERVER).href) {
        return new Response(corruptTexture ? new TextEncoder().encode('TAMPERED') : newTexture);
      }
      if (url === new URL(`/sonolus/repository/${thumbHash}`, NSE_SKIN_SERVER).href) return new Response(newThumb);
      return new Response('not found', { status: 404 });
    }) as typeof fetch;

  // Initial load uses bundled skin.
  const initial = await loadBundledNseAssets('', { fetchImpl: makeFetch(), cachesImpl });
  assert.equal(initial.skinVersion, 4);
  assert.equal(initial.skinSource, 'bundled');

  // Tampered blob must reject SHA-1 verification and must NOT write override to cache.
  await assert.rejects(
    updateNextSekaiSkin('', { fetchImpl: makeFetch(true), cachesImpl }),
    /SHA-1 mismatch/
  );
  assert.equal(store.has(keyOf('/nse/__override__/next-sekai-skin.scp')), false);
  assert.equal(store.has(keyOf('/nse/__override__/next-sekai-skin-manifest.json')), false);

  // Valid update downloads, verifies SHA-1, packages SCP ZIP with fflate, and caches override.
  const updated = await updateNextSekaiSkin('', { fetchImpl: makeFetch(false), cachesImpl });
  assert.equal(updated.version, 5);
  assert.equal(updated.hashes.data, dataHash);
  assert.equal(updated.hashes.texture, textureHash);
  assert.equal(updated.hashes.thumbnail, thumbHash);

  const zipEntries = unzipSync(new Uint8Array(await updated.skinFile.arrayBuffer()));
  assert.ok(zipEntries[`sonolus/skins/${NSE_SKIN_NAME}`]);
  assert.equal(sha1(zipEntries[`sonolus/repository/${dataHash}`]), dataHash);
  assert.equal(sha1(zipEntries[`sonolus/repository/${textureHash}`]), textureHash);
  assert.equal(sha1(zipEntries[`sonolus/repository/${thumbHash}`]), thumbHash);

  // After clearing memory cache, loadBundledNseAssets prefers verified cached override offline.
  clearBundledAssetMemoryCache();
  const fromOverride = await loadBundledNseAssets('', {
    fetchImpl: async () => { throw new TypeError('offline'); },
    cachesImpl
  });
  assert.equal(fromOverride.skinVersion, 5);
  assert.equal(fromOverride.skinSource, 'updated-cache');
  assert.equal(fromOverride.skinSha256, updated.archiveSha256);

  // Resetting removes only the override cache entries; pre-bundled skin loads cleanly again.
  const removed = await resetBundledSkinOverride('', { cachesImpl });
  assert.equal(removed, true);
  assert.equal(store.has(keyOf('/nse/__override__/next-sekai-skin.scp')), false);
  assert.equal(store.has(keyOf(`/nse/next-sekai-skin.scp?sha256=${bundledSkinSha}`)), true);

  const restored = await loadBundledNseAssets('', {
    fetchImpl: async () => { throw new TypeError('offline'); },
    cachesImpl
  });
  assert.equal(restored.skinVersion, 4);
  assert.equal(restored.skinSource, 'bundled');
  assert.equal(restored.skinSha256, bundledSkinSha);
});
