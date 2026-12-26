import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve, sep } from 'node:path';
import { spawn } from 'node:child_process';
import { setTimeout as delay } from 'node:timers/promises';
import { unzipSync } from 'fflate';

const archivePath = resolve(process.argv[2] ?? '');
const manifestPath = process.argv[3]
  ? resolve(process.argv[3])
  : archivePath.replace(/-web-node\.zip$/, '-web-release-manifest.json');
const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
const archive = new Uint8Array(readFileSync(archivePath));
assert.equal(createHash('sha256').update(archive).digest('hex'), manifest.archive_sha256, 'web release archive SHA-256');
const entries = unzipSync(archive);
const root = resolve(tmpdir());
const tempDirectory = mkdtempSync(join(root, 'sono-renderer-web-release-'));
assert.ok(tempDirectory.startsWith(`${root}${sep}`), 'smoke test directory stays under system temporary directory');
let serverProcess;
let failed = true;
try {
  for (const expected of manifest.files) {
    const name = expected.path;
    const bytes = entries[name];
    assert.ok(bytes, `archive contains ${name}`);
    assert.equal(bytes.byteLength, expected.bytes, `${name} size`);
    assert.equal(createHash('sha256').update(bytes).digest('hex'), expected.sha256, `${name} SHA-256`);
  }
  for (const [name, bytes] of Object.entries(entries)) {
    const destination = resolve(tempDirectory, name);
    assert.ok(destination.startsWith(`${tempDirectory}${sep}`), `archive member path is contained: ${name}`);
    mkdirSync(resolve(destination, '..'), { recursive: true });
    writeFileSync(destination, bytes);
  }
  assert.equal(JSON.parse(readFileSync(join(tempDirectory, 'package.json'), 'utf8')).scripts.start, 'node server.js');
  assert.ok(readFileSync(join(tempDirectory, 'build/nse/next-sekai-engine.zip')).byteLength > 0);
  assert.ok(readFileSync(join(tempDirectory, 'build/nse/next-sekai-skin.scp')).byteLength > 0);
  assert.ok(readFileSync(join(tempDirectory, 'build/presentation/manifest.json')).byteLength > 0);
  const presentationManifest = JSON.parse(readFileSync(join(tempDirectory, 'build/presentation/manifest.json'), 'utf8'));
  const presentationArchive = readFileSync(join(tempDirectory, `build/presentation/${presentationManifest.archive}`));
  assert.equal(createHash('sha256').update(presentationArchive).digest('hex'), presentationManifest.archive_sha256);
  const presentationEntries = unzipSync(presentationArchive);
  const assetTerms = presentationEntries[presentationManifest.asset_terms_entry];
  assert.ok(assetTerms, 'presentation resource archive carries separate asset terms');
  assert.equal(createHash('sha256').update(assetTerms).digest('hex'), presentationManifest.asset_terms_sha256);
  assert.equal(
    createHash('sha256').update(readFileSync(join(tempDirectory, `build/presentation/${presentationManifest.asset_terms_file}`))).digest('hex'),
    presentationManifest.asset_terms_sha256,
    'sidecar asset terms match the copy embedded in the resource archive',
  );
  assert.ok(readFileSync(join(tempDirectory, 'ASSET_LICENSES.md')).byteLength > 0);
  assert.ok(readFileSync(join(tempDirectory, 'build/renderer-wasm/sono_renderer_renderer_bg.wasm')).byteLength > 0);

  const portServer = createServer();
  const port = await new Promise((resolvePort, reject) => {
    portServer.once('error', reject);
    portServer.listen(0, '127.0.0.1', () => resolvePort(portServer.address().port));
  });
  await new Promise((resolveClose, reject) => portServer.close((error) => error ? reject(error) : resolveClose()));
  serverProcess = spawn(process.execPath, ['server.js'], {
    cwd: tempDirectory,
    env: { ...process.env, HOST: '127.0.0.1', PORT: String(port) },
    stdio: 'ignore',
    windowsHide: true,
  });
  serverProcess.on('error', (error) => { throw error; });
  let response;
  for (let attempt = 0; attempt < 50; attempt += 1) {
    if (serverProcess.exitCode !== null) throw new Error(`packaged Node server exited with ${serverProcess.exitCode}`);
    try {
      response = await fetch(`http://127.0.0.1:${port}/health`);
      if (response.ok) break;
    } catch { /* Wait for the packaged process to bind. */ }
    await delay(100);
  }
  assert.equal(response?.status, 200, 'packaged server health endpoint');
  for (const pathname of [
    '/',
    '/nse/manifest.json',
    '/nse/next-sekai-engine.zip',
    '/nse/next-sekai-skin.scp',
    '/presentation/manifest.json',
    `/presentation/${presentationManifest.archive}`,
    '/ASSET_LICENSES.md',
    '/renderer-wasm/sono_renderer_renderer.manifest.json',
    '/renderer-wasm/sono_renderer_renderer.js',
    '/renderer-wasm/sono_renderer_renderer_bg.wasm',
  ]) {
    const result = await fetch(`http://127.0.0.1:${port}${pathname}`);
    assert.equal(result.status, 200, `packaged Node server serves ${pathname}`);
    const body = await result.arrayBuffer();
    assert.ok(body.byteLength > 0, `${pathname} is nonempty`);
    if (pathname === '/renderer-wasm/sono_renderer_renderer.js') {
      const jsText = new TextDecoder().decode(body);
      assert.ok(jsText.includes('set_mv_frame_metadata'), 'served JS bindings expose set_mv_frame_metadata');
    }
  }
  const health = await fetch(`http://127.0.0.1:${port}/health`);
  assert.equal((await health.json()).status, 'healthy');
  failed = false;
  console.log(`PASS: standalone web release integrity, offline NSE assets, precompiled WASM, and Node-only HTTP deployment (${manifest.archive_sha256}).`);
} finally {
  if (serverProcess && serverProcess.exitCode === null) {
    serverProcess.kill();
    await Promise.race([new Promise((resolveExit) => serverProcess.once('exit', resolveExit)), delay(3000)]);
  }
  if (!failed) {
    const absolute = resolve(tempDirectory);
    if (!absolute.startsWith(`${root}${sep}`)) throw new Error(`Refusing to remove smoke directory outside ${root}: ${absolute}`);
    rmSync(absolute, { recursive: true, force: true });
  } else {
    console.error(`Release smoke package retained at ${tempDirectory}`);
  }
}
