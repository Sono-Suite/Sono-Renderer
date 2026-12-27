// Exercise dynamic MV textures through the real production renderer worker in Edge.
// Usage: node scripts/browser-edge-mv-parity.mjs
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { build } from 'esbuild';
import { createFrontendServer } from '../server.js';

const root = fileURLToPath(new URL('../', import.meta.url));
const output = path.join(root, 'artifacts'), target = path.join(root, 'target');
const fixtureRoot = process.env.SONO_FIXTURE_ROOT ? path.resolve(process.env.SONO_FIXTURE_ROOT) : path.resolve(root, '../TestingSuite/Horizon');
const testingSuiteRoot = path.resolve(root, '../TestingSuite');
const mvReportPath = path.join(output, 'firefox-mv-export-report.json');
const benchmarkWidth = Number(process.env.SONO_BENCH_WIDTH ?? 320), benchmarkHeight = Number(process.env.SONO_BENCH_HEIGHT ?? 180), benchmarkFps = Number(process.env.SONO_BENCH_FPS ?? 60);
if (![benchmarkWidth, benchmarkHeight, benchmarkFps].every((value) => Number.isInteger(value) && value > 0)) throw new Error('Benchmark width, height, and FPS must be positive integers.');
const configuredMv = process.env.SONO_BENCH_MV_PATH;
const mvVideo = configuredMv ? path.resolve(root, '..', configuredMv) : path.resolve(JSON.parse(readFileSync(mvReportPath, 'utf8')).mvFixture);
if (!mvVideo.startsWith(`${testingSuiteRoot}${path.sep}`) && !mvVideo.startsWith(`${output}${path.sep}`)) throw new Error('Benchmark MV must be inside TestingSuite or web/artifacts.');
const edge = process.env.SONO_BROWSER ?? 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
mkdirSync(output, { recursive: true }); mkdirSync(target, { recursive: true });
if ((!mvVideo.startsWith(`${output}${path.sep}`) && !mvVideo.startsWith(`${testingSuiteRoot}${path.sep}`)) || !existsSync(mvVideo)) throw new Error('MV browser fixture is missing or outside TestingSuite/web/artifacts.');
if (!existsSync(edge)) throw new Error(`Microsoft Edge not found at ${edge}. Set SONO_BROWSER to the installed Edge binary.`);

const bundle = path.join(output, 'browser-mv-verification.js');
await build({ entryPoints: [path.join(root, 'tests/browser-mv-parity.ts')], bundle: true, format: 'esm', platform: 'browser', target: 'es2022', outfile: bundle });
const worker = readdirSync(path.join(root, 'build/_app/immutable/workers')).find((name) => name.startsWith('renderer.worker-'));
if (!worker) throw new Error('Production renderer worker is missing; build the frontend first.');
const app = createFrontendServer(), handler = app.listeners('request')[0];
const server = createServer((request, response) => {
  const pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
  const send = (type, bytes) => { response.writeHead(200, { 'Content-Type': type, 'Cache-Control': 'no-store' }); response.end(bytes); };
  if (pathname === '/__test__/index.html') return send('text/html; charset=utf-8', '<!doctype html><meta charset="utf-8"><script type="module" src="/__test__/browser-mv-verification.js"></script>');
  if (pathname === '/__test__/browser-mv-verification.js') return send('text/javascript', readFileSync(bundle));
  if (pathname === '/__test__/mv-video') return send('video/mp4', readFileSync(mvVideo));
  if (pathname === '/__test__/config') return send('application/json', JSON.stringify({ worker: `/_app/immutable/workers/${worker}`, mvVideo: '/__test__/mv-video', mvName: path.basename(mvVideo), width: benchmarkWidth, height: benchmarkHeight, fps: benchmarkFps, expectBlue: !configuredMv }));
  if (pathname.startsWith('/__test__/fixture/')) {
    const file = path.resolve(fixtureRoot, pathname.slice('/__test__/fixture/'.length));
    if (!file.startsWith(`${fixtureRoot}${path.sep}`) || !existsSync(file)) { response.writeHead(404); response.end(); return; }
    return send('application/octet-stream', readFileSync(file));
  }
  handler(request, response);
});

const profile = mkdtempSync(path.join(target, 'edge-mv-parity-'));
const reportPath = benchmarkWidth === 320 && benchmarkHeight === 180 && benchmarkFps === 60 ? path.join(output, 'edge-mv-backend-verification.json') : path.join(output, `edge-mv-${benchmarkWidth}x${benchmarkHeight}-${benchmarkFps}.json`);
const report = { browser: edge, fixture: mvVideo, width: benchmarkWidth, height: benchmarkHeight, fps: benchmarkFps, started: new Date().toISOString() };
let browser, websocket;
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
try {
  const port = server.address().port;
  browser = spawn(edge, ['--headless=new', '--enable-precise-memory-info', '--no-first-run', '--no-default-browser-check', '--autoplay-policy=no-user-gesture-required', '--remote-debugging-port=0', '--remote-allow-origins=*', `--user-data-dir=${profile}`, `http://127.0.0.1:${port}/__test__/index.html`], { stdio: 'ignore', windowsHide: true, env: { ...process.env, TEMP: profile, TMP: profile, LOCALAPPDATA: profile } });
  const activePort = path.join(profile, 'DevToolsActivePort');
  for (let attempt = 0; attempt < 120 && !existsSync(activePort); attempt++) { if (browser.exitCode !== null) throw new Error(`Edge exited before DevTools started (${browser.exitCode}).`); await delay(250); }
  if (!existsSync(activePort)) throw new Error('Edge did not expose DevTools.');
  const debugPort = readFileSync(activePort, 'utf8').split('\n')[0];
  const targets = await fetch(`http://127.0.0.1:${debugPort}/json/list`).then((response) => response.json());
  const page = targets.find((entry) => entry.type === 'page');
  websocket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { websocket.onopen = resolve; websocket.onerror = reject; });
  let id = 1; const waiting = new Map();
  const runtimeErrors = [];
  websocket.onmessage = ({ data }) => {
    const message = JSON.parse(data), pending = waiting.get(message.id);
    if (message.method === 'Runtime.exceptionThrown') runtimeErrors.push(message.params.exceptionDetails.exception?.description ?? message.params.exceptionDetails.text);
    if (!pending) return;
    waiting.delete(message.id);
    if (message.error) pending.reject(new Error(message.error.message)); else pending.resolve(message.result);
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => { const current = id++; waiting.set(current, { resolve, reject }); websocket.send(JSON.stringify({ id: current, method, params })); });
  await send('Runtime.enable');
  let initialized = false;
  for (let attempt = 0; attempt < 120; attempt++) {
    const result = await send('Runtime.evaluate', { expression: 'typeof globalThis.mvVerification !== "undefined"', returnByValue: true });
    if (result.result.value) { initialized = true; break; }
    await delay(250);
  }
  if (!initialized) throw new Error(`Browser MV verification module did not initialize. ${runtimeErrors.join('\n')}`);
  const result = await send('Runtime.evaluate', { expression: 'globalThis.mvVerification', awaitPromise: true, returnByValue: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
  report.result = result.result.value;
  report.passed = true;
} catch (error) {
  report.error = String(error?.stack ?? error);
} finally {
  writeFileSync(reportPath, JSON.stringify(report, null, 2));
  websocket?.close();
  browser?.kill();
  server.closeAllConnections(); server.close();
  const absoluteTarget = path.resolve(target) + path.sep, absoluteProfile = path.resolve(profile);
  if (!absoluteProfile.startsWith(absoluteTarget)) throw new Error(`Refusing to remove Edge profile outside /web/target: ${absoluteProfile}`);
  try { rmSync(absoluteProfile, { recursive: true, force: true, maxRetries: 40, retryDelay: 250 }); } catch (error) { console.warn(`[cleanup] warning: could not remove ${absoluteProfile} (${error.code ?? error.message}); the check result is unchanged.`); }
}

console.log(JSON.stringify(report, null, 2));
if (!report.passed) process.exitCode = 1;
