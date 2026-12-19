const CACHE_NAME = 'sono-bundled-assets-v1';

export type BundledNseAssets = {
  engineFile: File;
  skinFile: File;
  engineVersion: string;
  skinVersion: number;
  engineSha256: string;
  skinSha256: string;
};

export type BundledPresentationAsset = {
  presentationFile: File;
  archiveSha256: string;
  archiveBytes: number;
};

type NseManifest = {
  engine_npm_package?: unknown;
  engine_npm_version?: unknown;
  sonolus_engine_format_version?: unknown;
  archive_sha256?: unknown;
  next_sekai_skin?: { name?: unknown; item_version?: unknown; archive_sha256?: unknown };
};

type SkinManifest = {
  official_item?: { name?: unknown; version?: unknown };
  archive_sha256?: unknown;
};

type PresentationManifest = {
  id?: unknown;
  archive?: unknown;
  archive_bytes?: unknown;
  archive_sha256?: unknown;
};

type LoaderOptions = {
  fetchImpl?: typeof fetch;
  cachesImpl?: CacheStorage;
  subtleImpl?: SubtleCrypto;
};

const nseMemoryCache = new Map<string, BundledNseAssets>();
const nseInFlight = new Map<string, Promise<BundledNseAssets>>();
const presentationMemoryCache = new Map<string, BundledPresentationAsset>();
const presentationInFlight = new Map<string, Promise<BundledPresentationAsset>>();

export function clearBundledAssetMemoryCache(): void {
  nseMemoryCache.clear();
  nseInFlight.clear();
  presentationMemoryCache.clear();
  presentationInFlight.clear();
}

function normalizeBase(base: string): string {
  return base.replace(/\/+$/, '');
}

async function openCache(cachesImpl: CacheStorage | undefined): Promise<Cache | null> {
  if (!cachesImpl) return null;
  try {
    return await cachesImpl.open(CACHE_NAME);
  } catch {
    return null;
  }
}

async function sha256Hex(bytes: ArrayBuffer, subtle: SubtleCrypto): Promise<string> {
  const digest = await subtle.digest('SHA-256', bytes);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
}

async function fetchJsonWithOfflineFallback<T>(
  url: string,
  cache: Cache | null,
  fetchImpl: typeof fetch,
  label: string
): Promise<T> {
  try {
    const response = await fetchImpl(url, { cache: 'no-store' });
    if (!response.ok) throw new Error(`${label} request returned HTTP ${response.status}`);
    if (cache) {
      await cache.put(url, response.clone()).catch(() => undefined);
    }
    return await response.json() as T;
  } catch (networkError) {
    if (cache) {
      const cached = await cache.match(url).catch(() => undefined);
      if (cached?.ok) {
        return await cached.json() as T;
      }
    }
    throw networkError;
  }
}

async function pruneStaleEntries(cache: Cache | null, urlPrefix: string, keepUrl: string): Promise<void> {
  if (!cache) return;
  try {
    const keys = await cache.keys();
    await Promise.all(
      keys
        .filter((request) => {
          try {
            const path = new URL(request.url, 'http://localhost').pathname;
            const prefixPath = new URL(urlPrefix, 'http://localhost').pathname;
            const keepPath = new URL(keepUrl, 'http://localhost').pathname;
            const keepSearch = new URL(keepUrl, 'http://localhost').search;
            const search = new URL(request.url, 'http://localhost').search;
            return path.startsWith(prefixPath) && (path !== keepPath || search !== keepSearch);
          } catch {
            return false;
          }
        })
        .map((request) => cache.delete(request).catch(() => false))
    );
  } catch {
    // Cache cleanup is best-effort.
  }
}

async function fetchVerifiedArchive(
  url: string,
  expectedSha256: string,
  expectedBytes: number | undefined,
  label: string,
  cache: Cache | null,
  fetchImpl: typeof fetch,
  subtle: SubtleCrypto,
  stalePrefix: string
): Promise<ArrayBuffer> {
  if (cache) {
    try {
      const cached = await cache.match(url);
      if (cached?.ok) {
        const cachedBytes = await cached.arrayBuffer();
        const sizeOk = expectedBytes === undefined ? cachedBytes.byteLength > 0 : cachedBytes.byteLength === expectedBytes;
        if (sizeOk && (await sha256Hex(cachedBytes, subtle)) === expectedSha256) {
          return cachedBytes;
        }
        await cache.delete(url).catch(() => false);
      }
    } catch {
      // Fall through to network fetch if reading Cache API fails.
    }
  }

  const response = await fetchImpl(url, { cache: 'force-cache' });
  if (!response.ok) throw new Error(`${label} request returned HTTP ${response.status}`);
  const bytes = await response.arrayBuffer();
  const sizeOk = expectedBytes === undefined ? bytes.byteLength > 0 : bytes.byteLength === expectedBytes;
  if (!sizeOk) {
    throw new Error(expectedBytes === undefined ? `${label} archive is empty` : `${label} archive size is invalid`);
  }
  const actualSha256 = await sha256Hex(bytes, subtle);
  if (actualSha256 !== expectedSha256) {
    throw new Error(`${label} archive SHA-256 does not match its pinned manifest`);
  }

  if (cache) {
    await cache
      .put(
        url,
        new Response(bytes.slice(0), {
          headers: {
            'Content-Type': 'application/octet-stream',
            'Cache-Control': 'public, max-age=31536000, immutable'
          }
        })
      )
      .catch(() => undefined);
    await pruneStaleEntries(cache, stalePrefix, url);
  }

  return bytes;
}

export async function loadBundledNseAssets(base: string, options: LoaderOptions = {}): Promise<BundledNseAssets> {
  const normalizedBase = normalizeBase(base);
  const cached = nseMemoryCache.get(normalizedBase);
  if (cached) return cached;
  const existing = nseInFlight.get(normalizedBase);
  if (existing) return existing;

  const fetchImpl = options.fetchImpl ?? globalThis.fetch;
  const cachesImpl = options.cachesImpl ?? globalThis.caches;
  const subtle = options.subtleImpl ?? globalThis.crypto?.subtle;
  if (!subtle) throw new Error('browser SHA-256 is unavailable');

  const task = (async () => {
    const cache = await openCache(cachesImpl);
    const [manifest, skinManifest] = await Promise.all([
      fetchJsonWithOfflineFallback<NseManifest>(`${normalizedBase}/nse/manifest.json`, cache, fetchImpl, 'manifest'),
      fetchJsonWithOfflineFallback<SkinManifest>(`${normalizedBase}/nse/next-sekai-skin-manifest.json`, cache, fetchImpl, 'NxSk manifest')
    ]);

    if (
      manifest.engine_npm_package !== '@next-sekai/sonolus-next-sekai-engine' ||
      typeof manifest.engine_npm_version !== 'string' || !/^\d+\.\d+\.\d+$/.test(manifest.engine_npm_version) ||
      manifest.sonolus_engine_format_version !== 13 ||
      typeof manifest.archive_sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(manifest.archive_sha256) ||
      manifest.next_sekai_skin?.name !== 'coconut-next-sekai-1' ||
      manifest.next_sekai_skin.item_version !== 4 ||
      typeof manifest.next_sekai_skin.archive_sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(manifest.next_sekai_skin.archive_sha256)
    ) throw new Error('bundle manifest has an unsupported engine identity, version, format, or checksum');

    if (
      skinManifest.official_item?.name !== manifest.next_sekai_skin.name ||
      skinManifest.official_item.version !== manifest.next_sekai_skin.item_version ||
      skinManifest.archive_sha256 !== manifest.next_sekai_skin.archive_sha256
    ) throw new Error('NxSk manifest does not match the engine bundle version manifest');

    const engineUrl = `${normalizedBase}/nse/next-sekai-engine.zip?sha256=${manifest.archive_sha256}`;
    const skinUrl = `${normalizedBase}/nse/next-sekai-skin.scp?sha256=${skinManifest.archive_sha256}`;
    const [engineBytes, skinBytes] = await Promise.all([
      fetchVerifiedArchive(
        engineUrl,
        manifest.archive_sha256,
        undefined,
        'engine archive',
        cache,
        fetchImpl,
        subtle,
        `${normalizedBase}/nse/next-sekai-engine.zip`
      ),
      fetchVerifiedArchive(
        skinUrl,
        manifest.next_sekai_skin.archive_sha256,
        undefined,
        'NxSk archive',
        cache,
        fetchImpl,
        subtle,
        `${normalizedBase}/nse/next-sekai-skin.scp`
      )
    ]);

    const assets: BundledNseAssets = {
      engineFile: new File([engineBytes], `Next SEKAI Engine ${manifest.engine_npm_version}.zip`, { type: 'application/zip' }),
      skinFile: new File([skinBytes], `Next SEKAI Skin v${skinManifest.official_item.version}.scp`, { type: 'application/zip' }),
      engineVersion: manifest.engine_npm_version,
      skinVersion: skinManifest.official_item.version,
      engineSha256: manifest.archive_sha256,
      skinSha256: manifest.next_sekai_skin.archive_sha256
    };
    nseMemoryCache.set(normalizedBase, assets);
    return assets;
  })();

  nseInFlight.set(normalizedBase, task);
  try {
    return await task;
  } finally {
    nseInFlight.delete(normalizedBase);
  }
}

export async function loadBundledPresentationAsset(base: string, options: LoaderOptions = {}): Promise<BundledPresentationAsset> {
  const normalizedBase = normalizeBase(base);
  const cached = presentationMemoryCache.get(normalizedBase);
  if (cached) return cached;
  const existing = presentationInFlight.get(normalizedBase);
  if (existing) return existing;

  const fetchImpl = options.fetchImpl ?? globalThis.fetch;
  const cachesImpl = options.cachesImpl ?? globalThis.caches;
  const subtle = options.subtleImpl ?? globalThis.crypto?.subtle;
  if (!subtle) throw new Error('browser SHA-256 is unavailable');

  const task = (async () => {
    const cache = await openCache(cachesImpl);
    const manifest = await fetchJsonWithOfflineFallback<PresentationManifest>(
      `${normalizedBase}/presentation/manifest.json`,
      cache,
      fetchImpl,
      'presentation manifest'
    );

    if (
      manifest.id !== 'sono-reference' ||
      typeof manifest.archive !== 'string' || !/^next-sekai-ui-pack-[a-f0-9]{12}\.zip$/.test(manifest.archive) ||
      typeof manifest.archive_bytes !== 'number' || !Number.isSafeInteger(manifest.archive_bytes) ||
      typeof manifest.archive_sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(manifest.archive_sha256) ||
      manifest.archive !== `next-sekai-ui-pack-${manifest.archive_sha256.slice(0, 12)}.zip`
    ) throw new Error('presentation manifest has an unsupported identity, filename, size, or checksum');

    const archiveUrl = `${normalizedBase}/presentation/${manifest.archive}?sha256=${manifest.archive_sha256}`;
    const bytes = await fetchVerifiedArchive(
      archiveUrl,
      manifest.archive_sha256,
      manifest.archive_bytes,
      'presentation archive',
      cache,
      fetchImpl,
      subtle,
      `${normalizedBase}/presentation/next-sekai-ui-pack-`
    );

    const asset: BundledPresentationAsset = {
      presentationFile: new File([bytes], 'Next SEKAI UI Presentation Pack.zip', { type: 'application/zip' }),
      archiveSha256: manifest.archive_sha256,
      archiveBytes: manifest.archive_bytes
    };
    presentationMemoryCache.set(normalizedBase, asset);
    return asset;
  })();

  presentationInFlight.set(normalizedBase, task);
  try {
    return await task;
  } finally {
    presentationInFlight.delete(normalizedBase);
  }
}
