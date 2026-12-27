import assert from 'node:assert/strict';
import test from 'node:test';
import {
  UNAVAILABLE_BUILD_VALUE,
  compareServedWasm,
  currentFrontendBuildInfo,
  fetchServedWasmStatus,
  rendererWasmManifestUrl,
  sanitizeBuildValue,
  shortDigest
} from '../src/lib/build-info.ts';
import {
  UNAVAILABLE,
  parseCargoPackageVersion,
  readRendererWasmProvenance,
  resolveFrontendProvenance,
  shortGitCommit
} from '../scripts/build-provenance.mjs';

const WASM_SHA = 'a'.repeat(64);
const OTHER_SHA = 'b'.repeat(64);
const SOURCE = 'c'.repeat(64);

test('Cargo package version is read from [package] only', () => {
  const cargo = '[workspace]\nversion = "9.9.9"\n\n[package]\nname = "renderer"\nversion = "1.2.0"\n';
  assert.equal(parseCargoPackageVersion(cargo), '1.2.0');
  assert.equal(parseCargoPackageVersion('[dependencies]\nversion = "1.0.0"\n'), UNAVAILABLE);
  assert.equal(parseCargoPackageVersion('[package]\nversion = "not a version"\n'), UNAVAILABLE);
  assert.equal(parseCargoPackageVersion(null), UNAVAILABLE);
});

test('git commit is shortened to seven lowercase hex digits or unavailable', () => {
  assert.equal(shortGitCommit('0C70BE4DEADBEEF0000000000000000000000000'), '0c70be4');
  assert.equal(shortGitCommit('abc'), UNAVAILABLE);
  assert.equal(shortGitCommit('unknown'), UNAVAILABLE);
  assert.equal(shortGitCommit(undefined), UNAVAILABLE);
});

test('node-only provenance resolves without Git, Cargo or the parent repository', () => {
  const none = resolveFrontendProvenance({
    env: {},
    webRoot: 'C:/standalone/web',
    readText: () => null,
    readCommit: () => {
      throw new Error('git must not be consulted without a parent checkout');
    }
  });
  assert.deepEqual(none, { rendererVersion: UNAVAILABLE, gitShortSha: UNAVAILABLE });
});

test('explicit environment wins and invalid values fall back to unavailable', () => {
  const fromEnv = resolveFrontendProvenance({
    env: { SONO_RENDERER_VERSION: '2.0.1', SONO_RENDERER_GIT_COMMIT: '1234567890abcdef' },
    webRoot: 'C:/standalone/web',
    readText: () => null
  });
  assert.deepEqual(fromEnv, { rendererVersion: '2.0.1', gitShortSha: '1234567' });

  const invalid = resolveFrontendProvenance({
    env: { SONO_RENDERER_VERSION: '<script>', GITHUB_SHA: 'zzz' },
    webRoot: 'C:/standalone/web',
    readText: () => null
  });
  assert.deepEqual(invalid, { rendererVersion: UNAVAILABLE, gitShortSha: UNAVAILABLE });
});

test('parent checkout supplies the Cargo version and Git commit when present', () => {
  const webRoot = 'C:/repo/web';
  const provenance = resolveFrontendProvenance({
    env: {},
    webRoot,
    readText: (path) => (path.replace(/\\/g, '/').endsWith('/repo/Cargo.toml') ? '[package]\nversion = "1.2.0"\n' : null),
    readCommit: () => 'f00dfeed00000000000000000000000000000000\n'
  });
  // Without a .git entry on disk the commit is not read; the version still is.
  assert.equal(provenance.rendererVersion, '1.2.0');
  assert.equal(provenance.gitShortSha, UNAVAILABLE);
});

test('WASM provenance is read from the manifest with strict validation', () => {
  const manifest = { buildSourceDigest: SOURCE, artifacts: { 'sono_renderer_renderer_bg.wasm': WASM_SHA } };
  assert.deepEqual(readRendererWasmProvenance(manifest), {
    wasmBinarySha256: WASM_SHA,
    wasmSourceDigest: 'cccccccccccc'
  });
  assert.deepEqual(readRendererWasmProvenance({ artifacts: { 'sono_renderer_renderer_bg.wasm': 'x' } }), {
    wasmBinarySha256: UNAVAILABLE,
    wasmSourceDigest: UNAVAILABLE
  });
  assert.deepEqual(readRendererWasmProvenance(null), { wasmBinarySha256: UNAVAILABLE, wasmSourceDigest: UNAVAILABLE });
});

test('frontend build info sanitises injected values and never invents them', () => {
  assert.deepEqual(currentFrontendBuildInfo(undefined), {
    rendererVersion: UNAVAILABLE_BUILD_VALUE,
    gitShortSha: UNAVAILABLE_BUILD_VALUE,
    wasmBinarySha256: UNAVAILABLE_BUILD_VALUE,
    wasmSourceDigest: UNAVAILABLE_BUILD_VALUE
  });
  const info = currentFrontendBuildInfo({
    rendererVersion: '1.2.0',
    gitShortSha: 'abc1234',
    wasmBinarySha256: WASM_SHA,
    wasmSourceDigest: 'cccccccccccc'
  });
  assert.equal(info.rendererVersion, '1.2.0');
  assert.equal(info.gitShortSha, 'abc1234');
  assert.equal(sanitizeBuildValue('C:\\Users\\me', /^x$/), UNAVAILABLE_BUILD_VALUE);
  assert.equal(shortDigest(WASM_SHA), 'aaaaaaaaaaaa');
  assert.equal(shortDigest(UNAVAILABLE_BUILD_VALUE), UNAVAILABLE_BUILD_VALUE);
});

test('served WASM comparison detects a stale bundle', () => {
  const served = (sha: string) => ({ artifacts: { 'sono_renderer_renderer_bg.wasm': sha } });
  assert.equal(compareServedWasm(WASM_SHA, served(WASM_SHA)).state, 'matches');
  const stale = compareServedWasm(WASM_SHA, served(OTHER_SHA));
  assert.equal(stale.state, 'stale');
  assert.equal(stale.servedSha256, OTHER_SHA);
  assert.equal(compareServedWasm(WASM_SHA, { artifacts: {} }).state, 'unavailable');
  assert.equal(compareServedWasm(UNAVAILABLE_BUILD_VALUE, served(WASM_SHA)).state, 'unavailable');
});

test('a failed or non-OK manifest fetch reports unavailable', async () => {
  const url = rendererWasmManifestUrl('/sono', 'https://example.test');
  assert.equal(url.pathname, '/sono/renderer-wasm/sono_renderer_renderer.manifest.json');
  const failed = await fetchServedWasmStatus(WASM_SHA, url, async () => new Response('', { status: 404 }));
  assert.equal(failed.state, 'unavailable');
  const thrown = await fetchServedWasmStatus(WASM_SHA, url, async () => {
    throw new Error('offline');
  });
  assert.equal(thrown.state, 'unavailable');
  const ok = await fetchServedWasmStatus(
    WASM_SHA,
    url,
    async () => new Response(JSON.stringify({ artifacts: { 'sono_renderer_renderer_bg.wasm': WASM_SHA } }))
  );
  assert.equal(ok.state, 'matches');
});
