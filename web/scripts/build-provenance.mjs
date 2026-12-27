// Build provenance for the frontend bundle. Every value is optional: when a
// source is missing (standalone Node-only build, no Git, no parent checkout)
// the field is the explicit UNAVAILABLE marker, never an invented value.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

export const UNAVAILABLE = 'unavailable';

const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const HEX_COMMIT = /^[0-9a-f]{7,40}$/;
const SHA256 = /^[0-9a-f]{64}$/;
const WASM_ARTIFACT = 'sono_renderer_renderer_bg.wasm';

/** Reads `version` from the `[package]` table of a Cargo manifest. */
export function parseCargoPackageVersion(text) {
  if (typeof text !== 'string') return UNAVAILABLE;
  let inPackage = false;
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (line.startsWith('[')) {
      inPackage = line === '[package]';
      continue;
    }
    if (!inPackage) continue;
    const match = /^version\s*=\s*"([^"]+)"\s*$/.exec(line);
    if (match) return SEMVER.test(match[1]) ? match[1] : UNAVAILABLE;
  }
  return UNAVAILABLE;
}

/** Returns the first seven lowercase hex digits of a commit id, or UNAVAILABLE. */
export function shortGitCommit(value) {
  const text = typeof value === 'string' ? value.trim().toLowerCase() : '';
  return HEX_COMMIT.test(text) ? text.slice(0, 7) : UNAVAILABLE;
}

/**
 * Extracts the WASM identity from the generated renderer manifest.
 * `wasmBinarySha256` is the served artifact digest; `wasmSourceDigest` is the
 * build-time source digest recorded when the module was compiled.
 */
export function readRendererWasmProvenance(manifest) {
  const artifact = manifest && typeof manifest === 'object' ? manifest.artifacts?.[WASM_ARTIFACT] : undefined;
  const source = manifest && typeof manifest === 'object' ? manifest.buildSourceDigest : undefined;
  return {
    wasmBinarySha256: typeof artifact === 'string' && SHA256.test(artifact) ? artifact : UNAVAILABLE,
    wasmSourceDigest: typeof source === 'string' && SHA256.test(source) ? source.slice(0, 12) : UNAVAILABLE
  };
}

function readOptionalText(path) {
  try {
    return readFileSync(path, 'utf8');
  } catch {
    return null;
  }
}

function readGitCommit(cwd) {
  try {
    return execFileSync('git', ['rev-parse', 'HEAD'], {
      cwd,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
      timeout: 5000
    });
  } catch {
    return null;
  }
}

/**
 * Resolves renderer version and git commit without requiring Git, Rust or the
 * parent repository. Order: explicit environment, then the parent Cargo
 * manifest and Git checkout when they are present, then UNAVAILABLE.
 */
export function resolveFrontendProvenance({
  env = process.env,
  webRoot,
  readText = readOptionalText,
  readCommit = readGitCommit
} = {}) {
  const parentRoot = resolve(webRoot, '..');
  const cargoText = readText(resolve(parentRoot, 'Cargo.toml'));
  const cargoVersion = parseCargoPackageVersion(cargoText);

  const envVersion = typeof env.SONO_RENDERER_VERSION === 'string' ? env.SONO_RENDERER_VERSION.trim() : '';
  const rendererVersion = SEMVER.test(envVersion) ? envVersion : cargoVersion;

  let gitShortSha = shortGitCommit(env.SONO_RENDERER_GIT_COMMIT);
  if (gitShortSha === UNAVAILABLE) gitShortSha = shortGitCommit(env.GITHUB_SHA);
  if (gitShortSha === UNAVAILABLE && cargoText !== null && existsSync(resolve(parentRoot, '.git'))) {
    gitShortSha = shortGitCommit(readCommit(parentRoot));
  }

  return { rendererVersion, gitShortSha };
}
