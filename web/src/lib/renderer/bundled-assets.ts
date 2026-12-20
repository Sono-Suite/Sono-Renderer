import { zipSync } from 'fflate';

const CACHE_NAME = 'sono-bundled-assets-v1';

export const NSE_NPM_PACKAGE = '@next-sekai/sonolus-next-sekai-engine';
export const NSE_NPM_LATEST_URL = 'https://registry.npmjs.org/@next-sekai/sonolus-next-sekai-engine/latest';
export const NSE_SKIN_NAME = 'coconut-next-sekai-1';
export const NSE_SKIN_SERVER = 'https://coconut.sonolus.com/next-sekai';
export const NSE_SKIN_API_URL = 'https://coconut.sonolus.com/next-sekai/sonolus/skins/coconut-next-sekai-1';

const REPRODUCIBLE_ZIP_MTIME = new Date('2020-01-01T00:00:00.000Z');
const SHA1_HEX_RE = /^[0-9a-f]{40}$/;
const SHA256_HEX_RE = /^[0-9a-f]{64}$/;
const SEMVER_RE = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/;

export type NseDefaultsVersions = {
  effects: number;
  particles: number;
  backgrounds: number;
};

export type BundledNseAssets = {
  engineFile: File;
  skinFile: File;
  defaultsFile: File | null;
  engineVersion: string;
  skinVersion: number;
  engineSha256: string;
  skinSha256: string;
  defaultsSha256: string | null;
  defaultsBytes: number | null;
  defaultsVersions: NseDefaultsVersions | null;
  skinSource: 'bundled' | 'updated-cache';
};

export type BundledPresentationAsset = {
  presentationFile: File;
  archiveSha256: string;
  archiveBytes: number;
};

export type NseSkinHashes = {
  data: string;
  texture: string;
  thumbnail: string;
};

export type NseEngineUpdateCheckResult = {
  ok: boolean;
  localVersion: string | null;
  latestVersion: string | null;
  updateAvailable: boolean;
  tarballUrl: string | null;
  shasumSha1: string | null;
  integrity: string | null;
  error?: string;
  corsOrNetworkError?: boolean;
};

export type NseSkinUpdateCheckResult = {
  ok: boolean;
  localVersion: number | null;
  remoteVersion: number | null;
  hashesMatch: boolean;
  updateAvailable: boolean;
  remoteHashes: NseSkinHashes | null;
  error?: string;
  corsOrNetworkError?: boolean;
};

export type NseUpdateCheckResult = {
  engine: NseEngineUpdateCheckResult;
  skin: NseSkinUpdateCheckResult;
};

export type NseSkinUpdateResult = {
  name: string;
  version: number;
  archiveSha256: string;
  archiveBytes: number;
  hashes: NseSkinHashes;
  skinFile: File;
};

type NseManifest = {
  engine_npm_package?: unknown;
  engine_npm_version?: unknown;
  sonolus_engine_format_version?: unknown;
  archive_sha256?: unknown;
  next_sekai_skin?: { name?: unknown; item_version?: unknown; archive_sha256?: unknown };
};

type SkinManifest = {
  schema_version?: unknown;
  official_item?: {
    name?: unknown;
    title?: unknown;
    subtitle?: unknown;
    author?: unknown;
    version?: unknown;
  };
  upstream_content_sha1?: {
    data?: unknown;
    texture?: unknown;
    thumbnail?: unknown;
  };
  archive_sha256?: unknown;
  archive_bytes?: unknown;
};

type DefaultsManifest = {
  schema_version?: unknown;
  official_items?: Array<{
    kind?: unknown;
    name?: unknown;
    version?: unknown;
  }>;
  archive_sha256?: unknown;
  archive_bytes?: unknown;
};

type SkinApiAsset = {
  url?: unknown;
  hash?: unknown;
};

type SkinApiItem = {
  name?: unknown;
  title?: unknown;
  subtitle?: unknown;
  author?: unknown;
  version?: unknown;
  data?: SkinApiAsset;
  texture?: SkinApiAsset;
  thumbnail?: SkinApiAsset;
  [key: string]: unknown;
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

async function sha1Hex(bytes: ArrayBuffer | Uint8Array, subtle: SubtleCrypto): Promise<string> {
  const input = bytes instanceof Uint8Array
    ? bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength)
    : bytes;
  const digest = await subtle.digest('SHA-1', input as ArrayBuffer);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
}

async function sha256Hex(bytes: ArrayBuffer | Uint8Array, subtle: SubtleCrypto): Promise<string> {
  const input = bytes instanceof Uint8Array
    ? bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength)
    : bytes;
  const digest = await subtle.digest('SHA-256', input as ArrayBuffer);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
}

function skinOverrideUrls(normalizedBase: string): { archiveUrl: string; manifestUrl: string } {
  return {
    archiveUrl: `${normalizedBase}/nse/__override__/next-sekai-skin.scp`,
    manifestUrl: `${normalizedBase}/nse/__override__/next-sekai-skin-manifest.json`
  };
}

function parseSemver(value: string): { major: number; minor: number; patch: number; prerelease: string | null } | null {
  const match = SEMVER_RE.exec(value.trim());
  if (!match) return null;
  return {
    major: Number(match[1]),
    minor: Number(match[2]),
    patch: Number(match[3]),
    prerelease: match[4] ?? null
  };
}

/**
 * Compare two SemVer strings (`a` vs `b`). Returns `< 0`, `0`, or `> 0`.
 * Prerelease versions sort lower than the corresponding stable release.
 */
export function compareSemver(a: string, b: string): number {
  const pa = parseSemver(a);
  const pb = parseSemver(b);
  if (!pa || !pb) return a.localeCompare(b);
  if (pa.major !== pb.major) return pa.major - pb.major;
  if (pa.minor !== pb.minor) return pa.minor - pb.minor;
  if (pa.patch !== pb.patch) return pa.patch - pb.patch;
  if (pa.prerelease === pb.prerelease) return 0;
  if (pa.prerelease === null) return 1;
  if (pb.prerelease === null) return -1;
  return pa.prerelease.localeCompare(pb.prerelease);
}

function extractSkinHashes(manifest: SkinManifest | null | undefined): NseSkinHashes | null {
  const h = manifest?.upstream_content_sha1;
  if (
    typeof h?.data === 'string' && SHA1_HEX_RE.test(h.data) &&
    typeof h.texture === 'string' && SHA1_HEX_RE.test(h.texture) &&
    typeof h.thumbnail === 'string' && SHA1_HEX_RE.test(h.thumbnail)
  ) {
    return { data: h.data, texture: h.texture, thumbnail: h.thumbnail };
  }
  return null;
}

function parseDefaultsManifest(
  manifest: DefaultsManifest | null | undefined
): { sha256: string; bytes: number; versions: NseDefaultsVersions } | null {
  if (!manifest || manifest.schema_version !== 1) return null;
  const sha256 = manifest.archive_sha256;
  const bytes = manifest.archive_bytes;
  if (
    typeof sha256 !== 'string' || !SHA256_HEX_RE.test(sha256) ||
    typeof bytes !== 'number' || !Number.isSafeInteger(bytes) || bytes <= 0 ||
    !Array.isArray(manifest.official_items)
  ) {
    return null;
  }
  const byKind = new Map<string, number>();
  for (const item of manifest.official_items) {
    if (
      typeof item?.kind === 'string' &&
      item.name === NSE_SKIN_NAME &&
      typeof item.version === 'number' &&
      Number.isSafeInteger(item.version) &&
      item.version >= 1
    ) {
      byKind.set(item.kind, item.version);
    }
  }
  const effects = byKind.get('effects');
  const particles = byKind.get('particles');
  const backgrounds = byKind.get('backgrounds');
  if (effects === undefined || particles === undefined || backgrounds === undefined) {
    return null;
  }
  return { sha256, bytes, versions: { effects, particles, backgrounds } };
}

function isNetworkOrCorsError(reason: unknown): boolean {
  return reason instanceof TypeError;
}

function errorMessage(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

async function readVerifiedSkinOverride(
  normalizedBase: string,
  cache: Cache | null,
  subtle: SubtleCrypto
): Promise<{ bytes: ArrayBuffer; manifest: SkinManifest; version: number; sha256: string } | null> {
  if (!cache) return null;
  const { archiveUrl, manifestUrl } = skinOverrideUrls(normalizedBase);
  try {
    const manifestResponse = await cache.match(manifestUrl);
    const archiveResponse = await cache.match(archiveUrl);
    if (!manifestResponse?.ok || !archiveResponse?.ok) return null;

    const manifest = await manifestResponse.json() as SkinManifest;
    const expectedSha256 = manifest.archive_sha256;
    const expectedBytes = manifest.archive_bytes;
    const version = manifest.official_item?.version;
    if (
      manifest.official_item?.name !== NSE_SKIN_NAME ||
      typeof version !== 'number' || !Number.isSafeInteger(version) || version < 1 ||
      typeof expectedSha256 !== 'string' || !SHA256_HEX_RE.test(expectedSha256) ||
      typeof expectedBytes !== 'number' || !Number.isSafeInteger(expectedBytes) || expectedBytes <= 0
    ) {
      await Promise.all([cache.delete(manifestUrl).catch(() => false), cache.delete(archiveUrl).catch(() => false)]);
      return null;
    }

    const bytes = await archiveResponse.arrayBuffer();
    if (bytes.byteLength !== expectedBytes || (await sha256Hex(bytes, subtle)) !== expectedSha256) {
      await Promise.all([cache.delete(manifestUrl).catch(() => false), cache.delete(archiveUrl).catch(() => false)]);
      return null;
    }

    return { bytes, manifest, version, sha256: expectedSha256 };
  } catch {
    await Promise.all([cache.delete(manifestUrl).catch(() => false), cache.delete(archiveUrl).catch(() => false)]);
    return null;
  }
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
    const [manifest, skinManifest, defaultsManifest] = await Promise.all([
      fetchJsonWithOfflineFallback<NseManifest>(`${normalizedBase}/nse/manifest.json`, cache, fetchImpl, 'manifest'),
      fetchJsonWithOfflineFallback<SkinManifest>(`${normalizedBase}/nse/next-sekai-skin-manifest.json`, cache, fetchImpl, 'NxSk manifest'),
      fetchJsonWithOfflineFallback<DefaultsManifest>(`${normalizedBase}/nse/next-sekai-defaults-manifest.json`, cache, fetchImpl, 'NxSk defaults manifest').catch(() => null)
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
    const parsedDefaults = parseDefaultsManifest(defaultsManifest);
    const defaultsUrl = parsedDefaults
      ? `${normalizedBase}/nse/next-sekai-defaults.scp?sha256=${parsedDefaults.sha256}`
      : null;

    const overrideSkin = await readVerifiedSkinOverride(normalizedBase, cache, subtle);
    const engineBytes = await fetchVerifiedArchive(
      engineUrl,
      manifest.archive_sha256,
      undefined,
      'engine archive',
      cache,
      fetchImpl,
      subtle,
      `${normalizedBase}/nse/next-sekai-engine.zip`
    );

    let skinBytes: ArrayBuffer;
    let activeSkinVersion: number;
    let activeSkinSha256: string;
    let skinSource: 'bundled' | 'updated-cache';
    if (overrideSkin) {
      skinBytes = overrideSkin.bytes;
      activeSkinVersion = overrideSkin.version;
      activeSkinSha256 = overrideSkin.sha256;
      skinSource = 'updated-cache';
    } else {
      skinBytes = await fetchVerifiedArchive(
        skinUrl,
        manifest.next_sekai_skin.archive_sha256,
        undefined,
        'NxSk archive',
        cache,
        fetchImpl,
        subtle,
        `${normalizedBase}/nse/next-sekai-skin.scp`
      );
      activeSkinVersion = skinManifest.official_item.version;
      activeSkinSha256 = manifest.next_sekai_skin.archive_sha256;
      skinSource = 'bundled';
    }

    let defaultsFile: File | null = null;
    let defaultsSha256: string | null = null;
    let defaultsBytesLen: number | null = null;
    let defaultsVersions: NseDefaultsVersions | null = null;
    if (parsedDefaults && defaultsUrl) {
      const defaultsBytes = await fetchVerifiedArchive(
        defaultsUrl,
        parsedDefaults.sha256,
        parsedDefaults.bytes,
        'NxSk defaults archive',
        cache,
        fetchImpl,
        subtle,
        `${normalizedBase}/nse/next-sekai-defaults.scp`
      );
      defaultsFile = new File([defaultsBytes], 'Next SEKAI Defaults.scp', { type: 'application/zip' });
      defaultsSha256 = parsedDefaults.sha256;
      defaultsBytesLen = parsedDefaults.bytes;
      defaultsVersions = parsedDefaults.versions;
    }

    const assets: BundledNseAssets = {
      engineFile: new File([engineBytes], `Next SEKAI Engine ${manifest.engine_npm_version}.zip`, { type: 'application/zip' }),
      skinFile: new File([skinBytes], `Next SEKAI Skin v${activeSkinVersion}.scp`, { type: 'application/zip' }),
      defaultsFile,
      engineVersion: manifest.engine_npm_version,
      skinVersion: activeSkinVersion,
      engineSha256: manifest.archive_sha256,
      skinSha256: activeSkinSha256,
      defaultsSha256,
      defaultsBytes: defaultsBytesLen,
      defaultsVersions,
      skinSource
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

async function readActiveEngineVersion(
  normalizedBase: string,
  cache: Cache | null,
  fetchImpl: typeof fetch
): Promise<string | null> {
  const mem = nseMemoryCache.get(normalizedBase);
  if (mem?.engineVersion) return mem.engineVersion;
  try {
    const manifest = await fetchJsonWithOfflineFallback<NseManifest>(
      `${normalizedBase}/nse/manifest.json`,
      cache,
      fetchImpl,
      'manifest'
    );
    return typeof manifest.engine_npm_version === 'string' ? manifest.engine_npm_version : null;
  } catch {
    return null;
  }
}

async function readActiveSkinManifest(
  normalizedBase: string,
  cache: Cache | null,
  fetchImpl: typeof fetch,
  subtle: SubtleCrypto | undefined
): Promise<SkinManifest | null> {
  if (subtle) {
    const override = await readVerifiedSkinOverride(normalizedBase, cache, subtle);
    if (override) return override.manifest;
  }
  try {
    return await fetchJsonWithOfflineFallback<SkinManifest>(
      `${normalizedBase}/nse/next-sekai-skin-manifest.json`,
      cache,
      fetchImpl,
      'NxSk manifest'
    );
  } catch {
    return null;
  }
}

/**
 * Opt-in check against npmjs for a newer Next SEKAI Engine release.
 * Never throws on CORS, offline, HTTP, or malformed payload errors.
 */
export async function checkNseEngineUpdate(
  base: string,
  options: LoaderOptions = {}
): Promise<NseEngineUpdateCheckResult> {
  const normalizedBase = normalizeBase(base);
  const fetchImpl = options.fetchImpl ?? globalThis.fetch;
  const cachesImpl = options.cachesImpl ?? globalThis.caches;
  const cache = await openCache(cachesImpl);
  const localVersion = await readActiveEngineVersion(normalizedBase, cache, fetchImpl);

  try {
    const response = await fetchImpl(NSE_NPM_LATEST_URL, {
      cache: 'no-store',
      headers: { accept: 'application/json' }
    });
    if (!response.ok) {
      return {
        ok: false,
        localVersion,
        latestVersion: null,
        updateAvailable: false,
        tarballUrl: null,
        shasumSha1: null,
        integrity: null,
        error: `npm registry returned HTTP ${response.status}`,
        corsOrNetworkError: false
      };
    }
    const payload = await response.json() as {
      version?: unknown;
      dist?: { tarball?: unknown; shasum?: unknown; integrity?: unknown };
    };
    const latestVersion = typeof payload.version === 'string' && payload.version.trim()
      ? payload.version.trim()
      : null;
    if (!latestVersion) {
      return {
        ok: false,
        localVersion,
        latestVersion: null,
        updateAvailable: false,
        tarballUrl: null,
        shasumSha1: null,
        integrity: null,
        error: 'npm registry response is missing a valid version',
        corsOrNetworkError: false
      };
    }
    const updateAvailable = localVersion === null || compareSemver(latestVersion, localVersion) > 0;
    return {
      ok: true,
      localVersion,
      latestVersion,
      updateAvailable,
      tarballUrl: typeof payload.dist?.tarball === 'string' ? payload.dist.tarball : null,
      shasumSha1: typeof payload.dist?.shasum === 'string' ? payload.dist.shasum : null,
      integrity: typeof payload.dist?.integrity === 'string' ? payload.dist.integrity : null
    };
  } catch (reason) {
    return {
      ok: false,
      localVersion,
      latestVersion: null,
      updateAvailable: false,
      tarballUrl: null,
      shasumSha1: null,
      integrity: null,
      error: errorMessage(reason),
      corsOrNetworkError: isNetworkOrCorsError(reason)
    };
  }
}

/**
 * Opt-in check against the official Sonolus Next SEKAI server for a newer skin item
 * or changed content SHA-1 hashes. Never throws on CORS, offline, or HTTP errors.
 */
export async function checkNextSekaiSkinUpdate(
  base: string,
  options: LoaderOptions = {}
): Promise<NseSkinUpdateCheckResult> {
  const normalizedBase = normalizeBase(base);
  const fetchImpl = options.fetchImpl ?? globalThis.fetch;
  const cachesImpl = options.cachesImpl ?? globalThis.caches;
  const subtle = options.subtleImpl ?? globalThis.crypto?.subtle;
  const cache = await openCache(cachesImpl);
  const localManifest = await readActiveSkinManifest(normalizedBase, cache, fetchImpl, subtle);
  const localVersion = typeof localManifest?.official_item?.version === 'number'
    ? localManifest.official_item.version
    : null;
  const localHashes = extractSkinHashes(localManifest);

  try {
    const response = await fetchImpl(NSE_SKIN_API_URL, {
      cache: 'no-store',
      headers: { accept: 'application/json' }
    });
    if (!response.ok) {
      return {
        ok: false,
        localVersion,
        remoteVersion: null,
        hashesMatch: false,
        updateAvailable: false,
        remoteHashes: null,
        error: `Sonolus skin API returned HTTP ${response.status}`,
        corsOrNetworkError: false
      };
    }
    const body = await response.json() as { item?: SkinApiItem } & SkinApiItem;
    const item = body.item ?? body;
    const remoteVersion = typeof item.version === 'number' && Number.isSafeInteger(item.version)
      ? item.version
      : null;
    const remoteData = typeof item.data?.hash === 'string' ? item.data.hash : null;
    const remoteTexture = typeof item.texture?.hash === 'string' ? item.texture.hash : null;
    const remoteThumbnail = typeof item.thumbnail?.hash === 'string' ? item.thumbnail.hash : null;
    if (
      item.name !== NSE_SKIN_NAME ||
      remoteVersion === null ||
      !remoteData || !SHA1_HEX_RE.test(remoteData) ||
      !remoteTexture || !SHA1_HEX_RE.test(remoteTexture) ||
      !remoteThumbnail || !SHA1_HEX_RE.test(remoteThumbnail)
    ) {
      return {
        ok: false,
        localVersion,
        remoteVersion,
        hashesMatch: false,
        updateAvailable: false,
        remoteHashes: null,
        error: 'Sonolus skin API returned an unsupported item or invalid SHA-1 hashes',
        corsOrNetworkError: false
      };
    }
    const remoteHashes: NseSkinHashes = {
      data: remoteData,
      texture: remoteTexture,
      thumbnail: remoteThumbnail
    };
    const hashesMatch = localHashes !== null
      && localHashes.data === remoteHashes.data
      && localHashes.texture === remoteHashes.texture
      && localHashes.thumbnail === remoteHashes.thumbnail;
    const updateAvailable = localVersion === null
      || remoteVersion > localVersion
      || (remoteVersion === localVersion && !hashesMatch);
    return {
      ok: true,
      localVersion,
      remoteVersion,
      hashesMatch,
      updateAvailable,
      remoteHashes
    };
  } catch (reason) {
    return {
      ok: false,
      localVersion,
      remoteVersion: null,
      hashesMatch: false,
      updateAvailable: false,
      remoteHashes: null,
      error: errorMessage(reason),
      corsOrNetworkError: isNetworkOrCorsError(reason)
    };
  }
}

/**
 * Opt-in combined check for both NSE engine and Next SEKAI Skin updates.
 */
export async function checkForNseUpdates(
  base: string,
  options: LoaderOptions = {}
): Promise<NseUpdateCheckResult> {
  const [engine, skin] = await Promise.all([
    checkNseEngineUpdate(base, options),
    checkNextSekaiSkinUpdate(base, options)
  ]);
  return { engine, skin };
}

/**
 * Download the official Next SEKAI Skin metadata + 3 blobs, verify every blob's SHA-1
 * via Web Crypto (`SHA-1`), package into a valid `.scp` ZIP using `fflate`, and store
 * it as an override in Cache API (`sono-bundled-assets-v1`) so subsequent reloads
 * use the updated verified skin offline.
 *
 * Pre-bundled files under `static/nse/` are never modified.
 */
export async function updateNextSekaiSkin(
  base: string,
  options: LoaderOptions = {}
): Promise<NseSkinUpdateResult> {
  const normalizedBase = normalizeBase(base);
  const fetchImpl = options.fetchImpl ?? globalThis.fetch;
  const cachesImpl = options.cachesImpl ?? globalThis.caches;
  const subtle = options.subtleImpl ?? globalThis.crypto?.subtle;
  if (!subtle) throw new Error('browser Web Crypto (SHA-1/SHA-256) is unavailable');

  const metaResponse = await fetchImpl(NSE_SKIN_API_URL, {
    cache: 'no-store',
    headers: { accept: 'application/json' }
  });
  if (!metaResponse.ok) {
    throw new Error(`Official Next SEKAI skin API returned HTTP ${metaResponse.status}.`);
  }
  const body = await metaResponse.json() as { item?: SkinApiItem } & SkinApiItem;
  const item = body.item ?? body;
  const version = typeof item.version === 'number' && Number.isSafeInteger(item.version) ? item.version : null;
  if (item.name !== NSE_SKIN_NAME || version === null || version < 1) {
    throw new Error('Official Next SEKAI skin API returned an unsupported skin identity or version.');
  }

  const blobRoles = [
    ['thumbnail', item.thumbnail],
    ['data', item.data],
    ['texture', item.texture]
  ] as const;

  const archiveEntries: Record<string, Uint8Array> = {};
  const normalizedItem: SkinApiItem = structuredClone(item);
  const verifiedHashes: Record<'data' | 'texture' | 'thumbnail', string> = {
    data: '',
    texture: '',
    thumbnail: ''
  };

  for (const [role, asset] of blobRoles) {
    if (typeof asset?.url !== 'string' || !asset.url || typeof asset.hash !== 'string' || !SHA1_HEX_RE.test(asset.hash)) {
      throw new Error(`Official skin item is missing a valid ${role} URL or SHA-1 hash.`);
    }
    const resolvedUrl = new URL(asset.url, NSE_SKIN_SERVER).href;
    const blobResponse = await fetchImpl(resolvedUrl, { cache: 'no-store' });
    if (!blobResponse.ok) {
      throw new Error(`Official skin ${role} request returned HTTP ${blobResponse.status}.`);
    }
    const bytes = new Uint8Array(await blobResponse.arrayBuffer());
    const actualSha1 = await sha1Hex(bytes, subtle);
    if (actualSha1 !== asset.hash) {
      throw new Error(`Official skin ${role} SHA-1 mismatch: expected ${asset.hash}, received ${actualSha1}.`);
    }
    verifiedHashes[role] = actualSha1;
    archiveEntries[`sonolus/repository/${asset.hash}`] = bytes;
    const nextAsset = normalizedItem[role];
    if (nextAsset && typeof nextAsset === 'object') {
      nextAsset.url = `/sonolus/repository/${asset.hash}`;
    }
  }

  archiveEntries[`sonolus/skins/${NSE_SKIN_NAME}`] = new TextEncoder().encode(
    `${JSON.stringify({ item: normalizedItem })}\n`
  );

  const archiveBytes = zipSync(archiveEntries, { level: 6, mtime: REPRODUCIBLE_ZIP_MTIME });
  const archiveSha256 = await sha256Hex(archiveBytes, subtle);
  const overrideManifest = {
    schema_version: 1,
    skin: 'Next SEKAI Skin (NxSk)',
    official_item: {
      name: NSE_SKIN_NAME,
      title: typeof item.title === 'string' ? item.title : 'Next SEKAI',
      subtitle: typeof item.subtitle === 'string' ? item.subtitle : 'Next SEKAI',
      author: typeof item.author === 'string' ? item.author : '',
      version
    },
    source: NSE_SKIN_API_URL,
    server: NSE_SKIN_SERVER,
    upstream_content_sha1: verifiedHashes,
    archive_sha256: archiveSha256,
    archive_bytes: archiveBytes.byteLength
  };

  const cache = await openCache(cachesImpl);
  if (!cache) {
    throw new Error('Browser Cache API is unavailable; cannot persist verified skin update.');
  }
  const { archiveUrl, manifestUrl } = skinOverrideUrls(normalizedBase);
  await cache.put(
    archiveUrl,
    new Response(archiveBytes.slice(0), {
      headers: {
        'Content-Type': 'application/octet-stream',
        'Cache-Control': 'public, max-age=31536000, immutable'
      }
    })
  );
  await cache.put(
    manifestUrl,
    new Response(JSON.stringify(overrideManifest), {
      headers: { 'Content-Type': 'application/json' }
    })
  );

  nseMemoryCache.delete(normalizedBase);
  const skinFile = new File([archiveBytes], `Next SEKAI Skin v${version}.scp`, { type: 'application/zip' });
  return {
    name: NSE_SKIN_NAME,
    version,
    archiveSha256,
    archiveBytes: archiveBytes.byteLength,
    hashes: verifiedHashes,
    skinFile
  };
}

/**
 * Remove only the cached skin override entries so the next load falls back
 * to the immutable pre-bundled Next SEKAI Skin.
 */
export async function resetBundledSkinOverride(
  base: string,
  options: LoaderOptions = {}
): Promise<boolean> {
  const normalizedBase = normalizeBase(base);
  const cachesImpl = options.cachesImpl ?? globalThis.caches;
  const cache = await openCache(cachesImpl);
  nseMemoryCache.delete(normalizedBase);
  if (!cache) return false;
  const { archiveUrl, manifestUrl } = skinOverrideUrls(normalizedBase);
  const [deletedArchive, deletedManifest] = await Promise.all([
    cache.delete(archiveUrl).catch(() => false),
    cache.delete(manifestUrl).catch(() => false)
  ]);
  return Boolean(deletedArchive || deletedManifest);
}
