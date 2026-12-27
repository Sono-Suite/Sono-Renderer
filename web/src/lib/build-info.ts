/**
 * Build identity shown in the renderer About/footer surfaces. Frontend values
 * are injected at build time by vite.config.ts (see scripts/build-provenance.mjs);
 * the loaded WASM is compared against the manifest the server currently serves.
 * Missing or malformed provenance is always rendered as UNAVAILABLE.
 */
export const UNAVAILABLE_BUILD_VALUE = 'unavailable';

export interface FrontendBuildInfo {
  rendererVersion: string;
  gitShortSha: string;
  /** Full SHA-256 of the WASM binary this bundle was built against. */
  wasmBinarySha256: string;
  /** Short build-time source digest recorded in the WASM manifest. */
  wasmSourceDigest: string;
}

export type WasmRuntimeState = 'checking' | 'matches' | 'stale' | 'unavailable';

export interface WasmRuntimeStatus {
  state: WasmRuntimeState;
  /** Full digest of the WASM binary the server currently publishes. */
  servedSha256: string;
}

declare const __SONO_BUILD_INFO__: Partial<Record<keyof FrontendBuildInfo, unknown>> | undefined;

const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const SHORT_COMMIT = /^[0-9a-f]{7}$/;
const SHA256 = /^[0-9a-f]{64}$/;
const SOURCE_DIGEST = /^[0-9a-f]{12}$/;
const WASM_ARTIFACT = 'sono_renderer_renderer_bg.wasm';

export function sanitizeBuildValue(value: unknown, pattern: RegExp): string {
  return typeof value === 'string' && pattern.test(value) ? value : UNAVAILABLE_BUILD_VALUE;
}

export function currentFrontendBuildInfo(
  source: unknown = typeof __SONO_BUILD_INFO__ === 'undefined' ? undefined : __SONO_BUILD_INFO__
): FrontendBuildInfo {
  const record = (source && typeof source === 'object' ? source : {}) as Record<string, unknown>;
  return {
    rendererVersion: sanitizeBuildValue(record.rendererVersion, SEMVER),
    gitShortSha: sanitizeBuildValue(record.gitShortSha, SHORT_COMMIT),
    wasmBinarySha256: sanitizeBuildValue(record.wasmBinarySha256, SHA256),
    wasmSourceDigest: sanitizeBuildValue(record.wasmSourceDigest, SOURCE_DIGEST)
  };
}

/** Short display form of a digest; unavailable values pass through unchanged. */
export function shortDigest(value: string, length = 12): string {
  return value === UNAVAILABLE_BUILD_VALUE ? value : value.slice(0, length);
}

export function rendererWasmManifestUrl(basePath: string, origin: string): URL {
  const base = basePath ? `/${basePath.replace(/^\/+|\/+$/g, '')}/` : '/';
  return new URL(`${base}renderer-wasm/sono_renderer_renderer.manifest.json`, origin);
}

/** Compares the bundle's WASM digest with the manifest the server publishes now. */
export function compareServedWasm(bundledSha256: string, servedManifest: unknown): WasmRuntimeStatus {
  const unavailable: WasmRuntimeStatus = { state: 'unavailable', servedSha256: UNAVAILABLE_BUILD_VALUE };
  if (!SHA256.test(bundledSha256)) return unavailable;
  const artifacts = servedManifest && typeof servedManifest === 'object'
    ? (servedManifest as { artifacts?: unknown }).artifacts
    : undefined;
  const served = artifacts && typeof artifacts === 'object'
    ? (artifacts as Record<string, unknown>)[WASM_ARTIFACT]
    : undefined;
  if (typeof served !== 'string' || !SHA256.test(served)) return unavailable;
  return { state: served === bundledSha256 ? 'matches' : 'stale', servedSha256: served };
}

export async function fetchServedWasmStatus(
  bundledSha256: string,
  manifestUrl: URL,
  fetchImpl: typeof fetch = fetch
): Promise<WasmRuntimeStatus> {
  try {
    const response = await fetchImpl(manifestUrl, { cache: 'no-store' });
    if (!response.ok) return { state: 'unavailable', servedSha256: UNAVAILABLE_BUILD_VALUE };
    return compareServedWasm(bundledSha256, await response.json());
  } catch {
    return { state: 'unavailable', servedSha256: UNAVAILABLE_BUILD_VALUE };
  }
}
