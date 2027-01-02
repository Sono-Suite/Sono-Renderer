import { spawn, spawnSync } from 'node:child_process';
import { createServer } from 'node:http';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, mkdtempSync, existsSync, renameSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { build } from 'esbuild';
import { unzipSync, zipSync } from 'fflate';
import os from 'node:os';
import { createHash } from 'node:crypto';
import { createFrontendServer } from '../server.js';
import { describeCleanupWarning, removeTemporaryDirectory, stopBrowserProcess } from './browser-session-cleanup.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const artifactRoot = path.join(root, 'artifacts');
const output = path.resolve(process.env.SONO_BROWSER_TEST_OUTPUT_DIR ?? artifactRoot);
mkdirSync(output, { recursive: true });
mkdirSync(path.join(root, 'target'), { recursive: true });
await build({ absWorkingDir: root, entryPoints: ['tests/browser-renderer.ts'], bundle: true, format: 'esm', platform: 'browser', target: 'es2022', outfile: path.join(output, 'browser-verification.js') });
const referenceRoot = path.join(artifactRoot, 'desktop-horizon');
const reference = JSON.parse(readFileSync(path.join(referenceRoot, 'reference.json'), 'utf8'));
const hudRoot = path.join(artifactRoot, 'desktop-horizon-hud');
const hudReference = JSON.parse(readFileSync(path.join(hudRoot, 'reference.json'), 'utf8'));
const endRoot = path.join(artifactRoot, 'desktop-horizon-end');
const endReferences = JSON.parse(readFileSync(path.join(endRoot, 'reference.json'), 'utf8')).modes[0].frames;
const worker = readdirSync(path.join(root, 'build/_app/immutable/workers')).find((name) => name.startsWith('renderer.worker-'));
if (!worker) throw new Error('Build the production frontend before browser verification.');
const nseSampleRoot = path.resolve(root, '../TestingSuite/Next Sekai Engine/levels/ABM - DISPLAYHOLIC');
const rendererUiFixtures = new Map([
  ['/__test__/ui/nse-engine', path.resolve(root, '../TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip')],
  ['/__test__/ui/nse-skin', path.resolve(root, '../TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp')],
  ['/__test__/ui/nse-level', path.join(nseSampleRoot, 'displayholic full.json.gz')],
  ['/__test__/ui/nse-music', path.join(nseSampleRoot, 'displayholic full.mp3')],
  ['/__test__/ui/custom-art', path.resolve(root, '../TestingSuite/custom_art.scp')]
]);
const app = createFrontendServer();
const handler = app.listeners('request')[0];
const fixtureRoot = path.resolve(root, '../TestingSuite/Horizon');
const mvFixturePath = process.env.SONO_BROWSER_MV_FIXTURE
  ? path.resolve(root, process.env.SONO_BROWSER_MV_FIXTURE)
  : undefined;
if (mvFixturePath && !existsSync(mvFixturePath)) throw new Error(`MV browser fixture does not exist: ${mvFixturePath}`);
const packageProbeName = process.env.SONO_BROWSER_PACKAGE_PROBE;
// Speed and resource-fallback scenario (SONO_BROWSER_SCENARIO=speed-fallback). Its custom archives are built in memory
// from the bundled ProSeka Faithful fixture, so nothing is written to the repository.
const scenarioName = process.env.SONO_BROWSER_SCENARIO;
if (scenarioName && scenarioName !== 'speed-fallback') throw new Error(`Unknown browser scenario: ${scenarioName}`);
const scenarioFiles = new Map();
if (scenarioName) {
  const sourceEntries = unzipSync(new Uint8Array(readFileSync(rendererUiFixtures.get('/__test__/ui/nse-skin'))));
  const isItem = (name, category) => name.startsWith(`sonolus/${category}/`) && !name.endsWith('/') && !/\/(info|list)$/.test(name);
  const withoutItems = (...categories) => Object.fromEntries(Object.entries(sourceEntries).filter(([name]) => !name.endsWith('/') && !categories.some((category) => isItem(name, category))));
  // Skin only: one skin item (so it is selected automatically) and no background, effects or particle items.
  const skinOnly = Object.fromEntries(Object.entries(withoutItems('backgrounds', 'effects', 'particles')).filter(([name]) => !name.startsWith('sonolus/skins/') || name === 'sonolus/skins/ProSekaFaithful'));
  // No skin: every other category, so the skin falls back to the built-in Next SEKAI skin.
  const noSkin = withoutItems('skins');
  scenarioFiles.set('skin-only.scp', Buffer.from(zipSync(skinOnly, { level: 0 })));
  scenarioFiles.set('no-skin.scp', Buffer.from(zipSync(noSkin, { level: 0 })));
}
const packageProbeFiles = new Map();
let packageProbeConfig;
if (packageProbeName) {
  if (packageProbeName !== 'arrow-next-sekai') throw new Error(`Unknown browser package probe: ${packageProbeName}`);
  const repositoryRoot = path.resolve(root, '..');
  const packageRoot = path.join(repositoryRoot, 'TestingSuite/Next Sekai Engine');
  const resourceDirectory = path.join(repositoryRoot, 'target/arrow-investigation');
  const referenceDirectory = path.join(repositoryRoot, 'target/arrow-browser-parity-20261213-timeline-advance');
  const files = {
    'engine.zip': path.join(packageRoot, 'engine/Next Sekai Engine.zip'),
    'level.json.gz': path.join(packageRoot, 'levels/larp 64x/larp 64x.json.gz'),
    'resources.scp': path.join(resourceDirectory, 'next-sekai-arrow-resources.scp')
  };
  for (const [name, file] of Object.entries(files)) packageProbeFiles.set(name, file);
  const frames = [0, 600, 3600].map((frameIndex) => {
    const seconds = frameIndex / 60;
    const references = {};
    for (const skin of ['default', 'arrow']) {
      const file = `reference-${skin}-${seconds}.ppm`;
      const fullPath = path.join(referenceDirectory, file);
      const bytes = readFileSync(fullPath);
      const header = Buffer.from(`P6\n1280 720\n255\n`);
      if (bytes.length !== header.length + 1280 * 720 * 3 || !bytes.subarray(0, header.length).equals(header)) {
        throw new Error(`Native reference is not a 1280x720 PPM: ${fullPath}`);
      }
      references[skin] = file;
      packageProbeFiles.set(file, fullPath);
    }
    return { frameIndex, references };
  });
  packageProbeConfig = {
    package: 'Arrow skin with the local Next Sekai Engine / Larp 64x candidate',
    files: { engine: 'engine.zip', level: 'level.json.gz', resources: 'resources.scp' },
    width: 1280,
    height: 720,
    skins: [{ key: 'default', name: null }, { key: 'arrow', name: 'coconut-next-sekai-1' }],
    samples: frames
  };
}
const server = createServer((request, response) => {
  const pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
  const send = (type, bytes) => { response.writeHead(200, { 'Content-Type': type, 'Cache-Control': 'no-store' }); response.end(bytes); };
  if (pathname === '/__test__/index.html') return send('text/html', '<!doctype html><html><head><meta name="viewport" content="width=device-width, initial-scale=1"></head><body><script type="module" src="/__test__/browser-verification.js"></script></body></html>');
  if (pathname === '/__test__/browser-verification.js') return send('text/javascript', readFileSync(path.join(output, 'browser-verification.js')));
  if (pathname === '/__test__/presentation.zip') return send('application/zip', readFileSync(path.join(artifactRoot, 'horizon-presentation.zip')));
  if (rendererUiFixtures.has(pathname)) {
    const file = rendererUiFixtures.get(pathname);
    if (!file || !existsSync(file)) { response.writeHead(404); return response.end(); }
    return send('application/octet-stream', readFileSync(file));
  }
  if (pathname === '/__test__/config') return send('application/json', JSON.stringify({ worker: `/_app/immutable/workers/${worker}`, references: reference.modes[0].frames.map(({ frame_index, png_file }) => ({ frame_index, png_file })), hudReferences: hudReference.modes[0].frames.map(({ frame_index, png_file }) => ({ frame_index, png_file })), endReferences, packageProbe: packageProbeConfig, ...(mvFixturePath ? { mvVideo: '/__test__/mv' } : {}) }));
  if (pathname === '/__test__/mv' && mvFixturePath) return send('video/mp4', readFileSync(mvFixturePath));
  if (pathname.startsWith('/__test__/package/')) {
    const name = pathname.slice('/__test__/package/'.length);
    const file = packageProbeFiles.get(name);
    if (!file || !existsSync(file)) { response.writeHead(404); return response.end(); }
    return send(name.endsWith('.ppm') ? 'image/x-portable-pixmap' : 'application/octet-stream', readFileSync(file));
  }
  for (const [prefix, directory] of [['/__test__/fixture/', fixtureRoot], ['/__test__/reference/', referenceRoot], ['/__test__/hud-reference/', hudRoot], ['/__test__/end-reference/', endRoot]]) {
    if (pathname.startsWith(prefix)) {
      const file = path.resolve(directory, pathname.slice(prefix.length));
      if (!file.startsWith(`${directory}${path.sep}`) || !existsSync(file)) { response.writeHead(404); return response.end(); }
      return send(file.endsWith('.png') ? 'image/png' : 'application/octet-stream', readFileSync(file));
    }
  }
  if (pathname.startsWith('/__test__/scenario/') && scenarioFiles.has(pathname.slice('/__test__/scenario/'.length))) return send('application/octet-stream', scenarioFiles.get(pathname.slice('/__test__/scenario/'.length)));
  handler(request, response);
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const port = server.address().port;
const profile = mkdtempSync(path.join(root, 'target/edge-verify-'));
const binary = process.env.SONO_BROWSER ?? 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const verificationUrl = `http://127.0.0.1:${port}${scenarioName ? '/renderer' : '/__test__/index.html'}`;
const browser = spawn(binary, ['--headless=new', '--disable-extensions', '--no-first-run', '--no-default-browser-check', '--autoplay-policy=no-user-gesture-required', '--remote-debugging-port=0', '--remote-allow-origins=*', `--user-data-dir=${profile}`, verificationUrl], { stdio: 'ignore', windowsHide: true, env: { ...process.env, TEMP: profile, TMP: profile, LOCALAPPDATA: profile } });
// Drives the real /renderer page through the speed and fallback checks. Each export is decoded with the repository
// ffmpeg (test-only) so frame count, duration, audio and pixel content are measured, not inferred from the page.
async function runSpeedFallbackScenario(websocket, { port, output, debugPort }) {
  const failures = [];
  const expect = (condition, message) => { if (!condition) failures.push(message); };
  let id = 1;
  const waiting = new Map();
  const events = [];
  websocket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.method === 'Runtime.exceptionThrown') events.push(String(message.params.exceptionDetails?.exception?.description ?? 'exception').split('\n')[0]);
    const pending = waiting.get(message.id);
    if (!pending) return;
    waiting.delete(message.id);
    if (message.error) pending.reject(new Error(message.error.message)); else pending.resolve(message.result);
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => { const current = id++; waiting.set(current, { resolve, reject }); websocket.send(JSON.stringify({ id: current, method, params })); });
  const evaluate = async (expression) => {
    const evaluated = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (evaluated.exceptionDetails) throw new Error(evaluated.exceptionDetails.exception?.description ?? evaluated.exceptionDetails.text);
    return evaluated.result.value;
  };
  const waitFor = async (predicate, label) => {
    for (let attempt = 0; attempt < 480; attempt++) { if (await predicate()) return; await delay(250); }
    const text = await evaluate('document.body.innerText').catch(() => '');
    throw new Error(`Timed out waiting for ${label}: ${String(text).slice(-500)} | page events: ${JSON.stringify(events.slice(-8))}`);
  };
  await send('Runtime.enable');
  await send('Page.enable');
  await send('Browser.setDownloadBehavior', { behavior: 'allowAndName', downloadPath: output });
  await send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await waitFor(() => evaluate('document.querySelectorAll("input[type=file]").length >= 6'), 'renderer route hydration');

  const loadFixture = (labelText, url, name) => evaluate(`(async () => {
    const label = [...document.querySelectorAll('label')].find((item) => item.querySelector('span')?.textContent.trim() === ${JSON.stringify(labelText)});
    const input = label?.querySelector('input[type=file]');
    if (!input) throw new Error('Missing file input: ' + ${JSON.stringify(labelText)});
    const response = await fetch(${JSON.stringify(url)});
    if (!response.ok) throw new Error('Fixture request failed (' + response.status + '): ' + ${JSON.stringify(url)});
    const transfer = new DataTransfer();
    transfer.items.add(new File([await response.arrayBuffer()], ${JSON.stringify(name)}));
    input.files = transfer.files;
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  const loadArchive = (name, url = '/__test__/scenario/' + name) => evaluate(`(async () => {
    const label = [...document.querySelectorAll('label')].find((item) => item.querySelector('span')?.textContent.trim() === 'Resource archive (optional override)');
    const input = label?.querySelector('input[type=file]');
    if (!input) throw new Error('Missing resource archive input.');
    const response = await fetch(${JSON.stringify(url)});
    if (!response.ok) throw new Error('Archive request failed (' + response.status + ')');
    const transfer = new DataTransfer();
    transfer.items.add(new File([await response.arrayBuffer()], ${JSON.stringify(name)}));
    input.files = transfer.files;
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  const setControl = async (labelText, value) => {
    const actual = await evaluate(`(() => {
      const label = [...document.querySelectorAll('label')].find((item) => item.querySelector('span')?.textContent.trim() === ${JSON.stringify(labelText)});
      const control = label?.querySelector('select,input');
      if (!control) throw new Error('Missing control: ' + ${JSON.stringify(labelText)});
      control.value = ${JSON.stringify(String(value))};
      control.dispatchEvent(new Event('input', { bubbles: true }));
      control.dispatchEvent(new Event('change', { bubbles: true }));
      return control.value;
    })()`);
    if (actual !== String(value)) throw new Error(`Control ${labelText} did not accept ${value} (now "${actual}").`);
  };
  const clickButton = (text) => evaluate(`(() => {
    const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === ${JSON.stringify(text)});
    if (!button || button.disabled) throw new Error('Unavailable button: ' + ${JSON.stringify(text)});
    button.click();
    return true;
  })()`);
  const renderReady = () => evaluate(`[...document.querySelectorAll('button')].some((button) => button.textContent.trim() === 'Render frame' && !button.disabled)`);
  const idle = () => evaluate(`!document.body.innerText.includes('Rendering\\u2026') && !document.body.innerText.includes('Exporting\\u2026')`);
  const canvasStats = () => evaluate(`(() => {
    const canvas = document.querySelector('canvas[aria-label="Rendered chart frame"]');
    if (!canvas) throw new Error('Missing rendered chart canvas.');
    const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
    let sum = 0, sumSquares = 0, count = 0;
    for (let i = 0; i < data.length; i += 4) { const luma = 0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2]; sum += luma; sumSquares += luma * luma; count++; }
    const mean = sum / count;
    return { width: canvas.width, height: canvas.height, meanLuma: mean, stdLuma: Math.sqrt(Math.max(0, sumSquares / count - mean * mean)) };
  })()`);
  // Diagnostic for a stalled export: sample the CPU profile of every dedicated worker target and name its hottest frames.
  // Every step is bounded: a target that does not answer is reported, never awaited forever.
  const bounded = (promise, ms, fallback) => Promise.race([promise.catch(() => fallback), delay(ms).then(() => fallback)]);
  const sampleTarget = async (target) => {
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    try {
      const opened = await bounded(new Promise((resolve, reject) => { socket.onopen = () => resolve(true); socket.onerror = reject; }), 5000, false);
      if (!opened) return `${target.type}: not attachable`;
      const pending = new Map();
      let nextId = 1;
      socket.onmessage = ({ data }) => { const message = JSON.parse(data); const waiter = pending.get(message.id); if (waiter) { pending.delete(message.id); waiter(message); } };
      const call = (method, params = {}) => bounded(new Promise((resolve) => { const current = nextId++; pending.set(current, resolve); socket.send(JSON.stringify({ id: current, method, params })); }), 8000, { error: { message: 'no response' } });
      await call('Profiler.enable');
      await call('Profiler.start');
      await delay(3000);
      const stopped = await call('Profiler.stop');
      if (!stopped.result?.profile) return `${target.type} ${(target.url || '').split('/').pop()}: no profile (${stopped.error?.message ?? 'unknown'})`;
      const hottest = [...stopped.result.profile.nodes].sort((a, b) => b.hitCount - a.hitCount).slice(0, 3).map((node) => `${node.callFrame.functionName || '(anonymous)'}@${(node.callFrame.url || '').split('/').pop()}:${node.callFrame.lineNumber} x${node.hitCount}`);
      return `${target.type} ${(target.url || '').split('/').pop()}: ${hottest.join(', ')}`;
    } finally {
      socket.close();
    }
  };
  const hotFrames = async () => {
    const targets = await bounded(fetch(`http://127.0.0.1:${debugPort}/json/list`).then((response) => response.json()), 5000, []);
    const sampled = [];
    for (const target of targets.filter((item) => item.type !== 'page' && item.webSocketDebuggerUrl)) sampled.push(await bounded(sampleTarget(target), 25000, `${target.type}: sampling timed out`));
    return sampled.join(' || ') || `no worker targets among ${targets.map((item) => item.type).join(',')}`;
  };
  const isDownload = (file) => /^[0-9a-f]{8}-[0-9a-f-]{27}$/i.test(file);
  const exportClip = async (name, { speed, audioMode = 'preserve-pitch', backend }) => {
    if (backend) await setControl('Rendering backend', backend);
    await setControl('Speed', speed);
    await setControl('Audio speed mode', audioMode);
    const before = new Set(readdirSync(output));
    await clickButton('Export offline WebM');
    const pageLines = () => evaluate(`document.body.innerText.split('\\n').filter((line) => /export|error|fail|unable|cannot|could not|saved|frame|archive|resource|\\bstopped\\b/i.test(line)).slice(-12).join(' | ')`);
    await waitFor(() => readdirSync(output).some((file) => isDownload(file) && !before.has(file)), `download for ${name}`)
      .catch(async (error) => { throw new Error(`${error.message.split(' | ')[0]} | export lines: ${await pageLines()} | hot frames: ${await hotFrames()}`); });
    await delay(500);
    await waitFor(idle, `export to finish for ${name}`);
    const status = await evaluate(`(document.body.innerText.match(/Saved offline WebM:[^\\n]*/) ?? [null])[0]`);
    const file = readdirSync(output).find((entry) => isDownload(entry) && !before.has(entry));
    renameSync(path.join(output, file), path.join(output, name));
    return { name, speed, audioMode, status };
  };
  const renderPreview = async () => {
    await clickButton('Render frame');
    await delay(400);
    await waitFor(idle, 'preview render to finish');
  };

  if (process.env.SONO_BROWSER_CUSTOM_ART === '1') {
    // Owner check: TestingSuite/custom_art.scp (read-only) on the bundled Next SEKAI engine. Its skin is named like the
    // built-in one, so the preview must use the archive's own skin (pixels differ from the bundled render).
    const custom = { status: 'FAIL', failures: [] };
    const canvasHash = () => evaluate(`(() => { const c = document.querySelector('canvas[aria-label="Rendered chart frame"]'); const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let h = 2166136261; for (const b of d) { h ^= b; h = Math.imul(h, 16777619); } return h >>> 0; })()`);
    const selects = () => evaluate(`[...document.querySelectorAll('label')].filter((item) => item.querySelector('span') && item.querySelector('select') && /^(Skin|Background|Effects|Particles)/.test(item.querySelector('span').textContent.trim())).map((item) => ({ category: item.querySelector('span').textContent.trim(), value: item.querySelector('select').value, options: [...item.querySelectorAll('option')].map((option) => option.value).slice(0, 12) }))`);
    await loadFixture('Level', '/__test__/ui/nse-level', 'displayholic full.json.gz');
    await loadFixture('Music / BGM', '/__test__/ui/nse-music', 'displayholic full.mp3');
    await waitFor(renderReady, 'bundled render ready');
    await setControl('Custom width', 320); await setControl('Custom height', 180); await setControl('Frame', 180);
    await renderPreview();
    custom.bundledHash = await canvasHash();
    await loadArchive('custom_art.scp', '/__test__/ui/custom-art');
    await delay(3000);
    custom.selectsAfterLoad = await selects();
    custom.notices = await evaluate(`[...document.querySelectorAll('[data-resource-fallbacks] li')].map((item) => item.textContent.trim())`);
    custom.problemsAfterLoad = await evaluate(`[...document.querySelectorAll('[role=alert], .text-red-700, .text-red-800')].map((item) => item.textContent.trim()).filter(Boolean).slice(0, 5)`);
    custom.renderReadyAfterLoad = await renderReady();
    if (!custom.renderReadyAfterLoad) {
      // Pick the first real item for each category that is still unset, as a user would.
      for (const entry of custom.selectsAfterLoad) {
        if (entry.value) continue;
        const item = entry.options.find((value) => value && value !== 'none');
        if (item) await setControl(entry.category, item);
      }
      await waitFor(renderReady, 'custom archive render ready');
    }
    await renderPreview();
    custom.customHash = await canvasHash();
    custom.customPreview = await canvasStats();
    custom.pixelsDifferFromBundled = custom.customHash !== custom.bundledHash;
    custom.warningLines = await evaluate(`document.body.innerText.split('\\n').filter((line) => /warn|particle|skipped|could not|failed|not loaded|unsupported/i.test(line)).slice(0, 12)`);
    try {
      await exportClip('custom-art-1x.webm', { speed: 1 });
      custom.exported = true;
    } catch (error) {
      custom.exported = false;
      custom.exportError = error.message.slice(0, 1500);
    }
    custom.status = custom.pixelsDifferFromBundled && custom.exported ? 'PASS' : 'FAIL';
    writeFileSync(path.join(output, 'custom-art-verification.json'), JSON.stringify(custom, null, 2));
    console.log(JSON.stringify(custom, null, 2));
    if (custom.status !== 'PASS') process.exitCode = 1;
    await send('Browser.close').catch(() => undefined);
    return;
  }
  // Bundled Next SEKAI defaults: the short 1x, 0.5x, 2x and muted 0.5x clips from the same chart window (8 s to 9 s, 20 fps).
  await loadFixture('Level', '/__test__/ui/nse-level', 'displayholic full.json.gz');
  await loadFixture('Music / BGM', '/__test__/ui/nse-music', 'displayholic full.mp3');
  await waitFor(renderReady, 'bundled render ready');
  await setControl('Container', 'webm');
  await setControl('Frame rate', 20);
  await setControl('Custom width', 320);
  await setControl('Custom height', 180);
  await setControl('Start (seconds)', 8);
  await setControl('End (seconds)', 9);
  const clips = [];
  clips.push(await exportClip('speed-1x.webm', { speed: 1 }));
  clips.push(await exportClip('speed-0.5x.webm', { speed: 0.5 }));
  clips.push(await exportClip('speed-2x.webm', { speed: 2 }));
  clips.push(await exportClip('speed-0.5x-mute.webm', { speed: 0.5, audioMode: 'mute' }));
  await setControl('Speed', 1);
  await setControl('Frame', 180);
  await renderPreview();
  const bundledPreview = await canvasStats();

  let skinOnlyNotices = [], noSkinNotices = [], skinOnlyPreview = null, noSkinPreview = null, noSkinBlockedBeforePicks = null;
  // A failing fallback export is recorded and the speed analysis still runs on the clips that were produced.
  try {
    // Skin-only custom archive: every missing category must fall back to the Next SEKAI default, and the skin is the archive's one.
    await loadArchive('skin-only.scp');
    await waitFor(() => evaluate('!!document.querySelector("[data-resource-fallbacks]")'), 'fallback notices for the skin-only archive');
    skinOnlyNotices = await evaluate(`[...document.querySelectorAll('[data-resource-fallbacks] li')].map((item) => item.textContent.trim())`);
    await waitFor(renderReady, 'skin-only archive render ready');
    await renderPreview();
    skinOnlyPreview = await canvasStats();
    await exportClip('fallback-skin-only.webm', { speed: 1, backend: 'cpu' });

    // No-skin custom archive: the skin falls back to the built-in Next SEKAI skin. Several items remain in the other
    // categories, so the user picks them from the archive's list.
    await loadArchive('no-skin.scp');
    await waitFor(() => evaluate('!!document.querySelector("[data-resource-fallbacks]")'), 'fallback notices for the no-skin archive');
    noSkinNotices = await evaluate(`[...document.querySelectorAll('[data-resource-fallbacks] li')].map((item) => item.textContent.trim())`);
    noSkinBlockedBeforePicks = !(await renderReady()); // Recorded only: the picker is required when several items remain.
    await setControl('Background (optional)', 'Nexint-V4-black');
    await setControl('Effects (optional)', 'kyle-sfx');
    await setControl('Particles (optional)', 'ProSekaFaithful');
    await waitFor(renderReady, 'no-skin archive render ready');
    await renderPreview();
    noSkinPreview = await canvasStats();
    await exportClip('fallback-no-skin.webm', { speed: 1 });
  } catch (error) {
    failures.push(`fallback section: ${error.message.split(' | ')[0]} | ${error.message.split(' | ').slice(1).join(' | ').slice(0, 1500)}`);
  }

  // Decode and measure every clip with the repository ffmpeg (test-only).
  const tools = path.resolve(root, '../dependencies/ffmpeg/8.1');
  const runTool = (binary, args, maxBuffer = 512 * 1024 * 1024) => {
    const result = spawnSync(path.join(tools, `${binary}.exe`), args, { maxBuffer, windowsHide: true });
    if (result.error) throw result.error;
    if (result.status !== 0) throw new Error(`${binary} failed: ${result.stderr.toString().slice(0, 400)}`);
    return result.stdout;
  };
  const probe = (name) => {
    const info = JSON.parse(runTool('ffprobe', ['-v', 'error', '-print_format', 'json', '-show_format', '-show_streams', path.join(output, name)], 64 * 1024 * 1024).toString());
    const video = info.streams.find((stream) => stream.codec_type === 'video');
    return { width: video.width, height: video.height, durationSeconds: Number(info.format.duration), audioStreams: info.streams.filter((stream) => stream.codec_type === 'audio').length };
  };
  const decode = (name, width, height) => {
    const raw = runTool('ffmpeg', ['-v', 'error', '-i', path.join(output, name), '-map', '0:v:0', '-fps_mode', 'passthrough', '-f', 'rawvideo', '-pix_fmt', 'rgb24', 'pipe:1']);
    const size = width * height * 3;
    if (raw.length % size !== 0) throw new Error(`Decoded bytes are not whole frames: ${name}`);
    const frames = [];
    for (let offset = 0; offset < raw.length; offset += size) frames.push(raw.subarray(offset, offset + size));
    return frames;
  };
  const lumaStd = (frame) => {
    let sum = 0, sumSquares = 0;
    const pixels = frame.length / 3;
    for (let i = 0; i < frame.length; i += 3) { const luma = 0.299 * frame[i] + 0.587 * frame[i + 1] + 0.114 * frame[i + 2]; sum += luma; sumSquares += luma * luma; }
    const mean = sum / pixels;
    return Math.sqrt(Math.max(0, sumSquares / pixels - mean * mean));
  };
  const meanAbsDiff = (a, b) => { let total = 0; for (let i = 0; i < a.length; i++) total += Math.abs(a[i] - b[i]); return total / a.length; };
  const clipReports = {};
  const decoded = {};
  for (const name of ['speed-1x.webm', 'speed-0.5x.webm', 'speed-2x.webm', 'speed-0.5x-mute.webm', 'fallback-skin-only.webm', 'fallback-no-skin.webm'].filter((file) => existsSync(path.join(output, file)))) {
    const info = probe(name);
    const frames = decode(name, info.width, info.height);
    decoded[name] = frames;
    const stds = frames.map(lumaStd);
    clipReports[name] = { ...info, frames: frames.length, minLumaStd: Math.min(...stds), blankFrames: stds.filter((value) => value < 2).length, firstToLastMeanAbsDiff: Number(meanAbsDiff(frames[0], frames.at(-1)).toFixed(2)) };
  }
  // Expected counts and durations follow the export timeline: count = chart seconds * fps / speed, duration = chart seconds / speed.
  const expectations = { 'speed-1x.webm': [20, 1], 'speed-0.5x.webm': [40, 2], 'speed-2x.webm': [10, 0.5], 'speed-0.5x-mute.webm': [40, 2], 'fallback-skin-only.webm': [20, 1], 'fallback-no-skin.webm': [20, 1] };
  for (const [name, [frameCount, seconds]] of Object.entries(expectations)) {
    const report = clipReports[name];
    if (!report) { expect(false, `${name} was not exported`); continue; }
    expect(report.frames === frameCount, `${name}: expected ${frameCount} frames, decoded ${report.frames}`);
    expect(Math.abs(report.durationSeconds - seconds) <= 0.1, `${name}: expected ${seconds}s, probed ${report.durationSeconds}s`);
    expect(report.width === 320 && report.height === 180, `${name}: expected 320x180, got ${report.width}x${report.height}`);
    expect(report.audioStreams === (name === 'speed-0.5x-mute.webm' ? 0 : 1), `${name}: unexpected audio stream count ${report.audioStreams}`);
    expect(report.blankFrames === 0, `${name}: ${report.blankFrames} blank frames`);
    expect(report.firstToLastMeanAbsDiff > 1, `${name}: first and last frames are effectively identical`);
  }
  // A 0.5x frame at output index 2j is the chart time of 1x frame j; 2x frame k is 1x frame 2k. Compare each pair with
  // a control pair five frames later on the 1x timeline (the frames must change over time for the control to mean anything).
  const pairReports = [];
  const comparePairs = (fastName, pairs, slowName) => {
    for (const [fastIndex, slowIndex] of pairs) {
      const fast = decoded[fastName][fastIndex];
      const slow = decoded[slowName][slowIndex];
      const control = decoded[slowName][slowIndex + 5];
      const matched = meanAbsDiff(fast, slow);
      const unmatched = meanAbsDiff(fast, control);
      pairReports.push({ fastName, slowName, fastFrame: fastIndex, slowFrame: slowIndex, matched: Number(matched.toFixed(2)), control: Number(unmatched.toFixed(2)) });
      expect(matched <= 6, `${fastName} frame ${fastIndex} differs from ${slowName} frame ${slowIndex} by ${matched.toFixed(2)} (limit 6)`);
      expect(unmatched > matched * 2, `${fastName} frame ${fastIndex} is not closer to its matching chart time than to a later one`);
    }
  };
  if (decoded['speed-1x.webm'] && decoded['speed-0.5x.webm'] && decoded['speed-2x.webm']) {
    // 0.5x frame 2j and 1x frame j share a chart time; 2x frame k and 1x frame 2k do too. Controls are five 1x frames later.
    comparePairs('speed-0.5x.webm', [[8, 4], [16, 8], [24, 12]], 'speed-1x.webm');
    comparePairs('speed-2x.webm', [[2, 4], [4, 8], [6, 12]], 'speed-1x.webm');
  }
  // Preview and fallback checks.
  for (const [label, stats] of [['bundled', bundledPreview], ['skin-only', skinOnlyPreview], ['no-skin', noSkinPreview]].filter(([, value]) => value)) {
    expect(stats.stdLuma > 5, `${label} preview looks blank (luma std ${stats.stdLuma.toFixed(2)})`);
  }
  const expectedSkinOnly = [
    'Background: the archive has no background items, so the Next SEKAI default is used.',
    'Effects: the archive has no effects items, so the Next SEKAI default is used.',
    'Particles: the archive has no particles items, so the Next SEKAI default is used.'
  ];
  if (skinOnlyNotices.length) for (const notice of expectedSkinOnly) expect(skinOnlyNotices.includes(notice), `skin-only archive is missing the notice: ${notice}`);
  if (noSkinNotices.length) expect(noSkinNotices.includes('Skin: the archive has no skins, so the Next SEKAI default skin is used.'), `no-skin archive is missing the skin notice: ${JSON.stringify(noSkinNotices)}`);

  const report = {
    status: failures.length ? 'FAIL' : 'PASS',
    failures,
    clips: clipReports,
    pairs: pairReports,
    notices: { skinOnly: skinOnlyNotices, noSkin: noSkinNotices, noSkinBlockedBeforePicks },
    previews: { bundled: bundledPreview, skinOnly: skinOnlyPreview, noSkin: noSkinPreview },
    exports: clips
  };
  writeFileSync(path.join(output, 'speed-fallback-verification.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  if (failures.length) process.exitCode = 1;
  await send('Browser.close').catch(() => undefined);
}

let websocket;
let verificationCompleted = false;
try {
  const activePort = path.join(profile, 'DevToolsActivePort');
  for (let attempt = 0; attempt < 120 && !existsSync(activePort); attempt++) await delay(250);
  if (!existsSync(activePort)) throw new Error('Browser did not expose DevTools.');
  const debugPort = readFileSync(activePort, 'utf8').split('\n')[0];
  let page;
  for (let attempt = 0; attempt < 120 && !page; attempt++) {
    const targets = await fetch(`http://127.0.0.1:${debugPort}/json/list`).then((response) => response.json());
    page = targets.find((target) => target.type === 'page' && target.url === verificationUrl);
    if (!page) await delay(250);
  }
  if (!page) throw new Error(`Browser did not open its renderer verification page: ${verificationUrl}`);
  websocket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { websocket.onopen = resolve; websocket.onerror = reject; });
  if (scenarioName) await runSpeedFallbackScenario(websocket, { port, output, debugPort }); else {
  let id = 1;
  const waiting = new Map();
  const pageEvents = [];
  websocket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    // Diagnostic only: keep page exceptions and console errors so a stalled page can be explained.
    if (message.method === 'Runtime.exceptionThrown') pageEvents.push(String(message.params.exceptionDetails?.exception?.description ?? message.params.exceptionDetails?.text ?? 'exception').split('\n')[0]);
    if (message.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(message.params.type)) pageEvents.push(`console.${message.params.type}: ${message.params.args.map((arg) => arg.value ?? arg.description ?? '').join(' ')}`.slice(0, 300));
    const pending = waiting.get(message.id);
    if (!pending) return;
    waiting.delete(message.id);
    if (message.error) pending.reject(new Error(message.error.message)); else pending.resolve(message.result);
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => { const current = id++; waiting.set(current, { resolve, reject }); websocket.send(JSON.stringify({ id: current, method, params })); });
  await send('Runtime.enable');
  // The module may not have initialized when DevTools attaches.
  let initialized = false;
  for (let attempt = 0; attempt < 120; attempt++) {
    const result = await send('Runtime.evaluate', { expression: 'typeof globalThis.rendererVerification !== "undefined"', returnByValue: true });
    if (result.result.value) { initialized = true; break; }
    await delay(250);
  }
  if (!initialized) throw new Error('Browser verification module did not start.');
  const result = await send('Runtime.evaluate', { expression: 'globalThis.rendererVerification', awaitPromise: true, returnByValue: true });
  if (result.exceptionDetails) {
    const partial = await send('Runtime.evaluate', { expression: 'globalThis.rendererPartialFailure ?? null', returnByValue: true });
    if (partial.result.value) {
      const report = {
        status: 'FAIL',
        error: result.exceptionDetails.exception?.description ?? result.exceptionDetails.text,
        environment: { browser: await send('Runtime.evaluate', { expression: 'navigator.userAgent', returnByValue: true }).then(value => value.result.value), platform: os.platform(), architecture: os.arch() },
        ...partial.result.value
      };
      writeFileSync(path.join(output, 'browser-partial-verification.json'), JSON.stringify(report, null, 2));
      console.error(JSON.stringify(report, null, 2));
    }
    throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
  }
  const report = result.result.value;
  for (const diagnostic of report.comparisonDiagnosticPngs ?? []) {
    writeFileSync(path.join(output, `browser-${diagnostic.name}.png`), Buffer.from(diagnostic.data, 'base64'));
  }
  delete report.comparisonDiagnosticPngs;
  if (report.packageProbe) {
    const particleComponentFields = [
      'particleDrawCornersSha1',
      'particleDrawAlphaSha1',
      'particleDrawSpriteColorSha1',
      'particleDrawOrderSha1'
    ];
    const validParticleComponentSamples = report.packageProbe.samples.filter((sample) =>
      particleComponentFields.every((field) => /^[0-9a-f]{40}$/i.test(sample[field] ?? ''))
    ).length;
    report.packageProbe.particleComponentFingerprints = {
      status: validParticleComponentSamples === report.packageProbe.samples.length ? 'PASS' : 'FAIL',
      checkedSamples: validParticleComponentSamples,
      totalSamples: report.packageProbe.samples.length,
      fields: particleComponentFields
    };
    const wasmDirectory = path.join(root, 'build/renderer-wasm');
    const manifestPath = path.join(wasmDirectory, 'sono_renderer_renderer.manifest.json');
    const wasmPath = path.join(wasmDirectory, 'sono_renderer_renderer_bg.wasm');
    const workerPath = path.join(root, 'build/_app/immutable/workers', worker);
    report.environment = { browser: report.browser, platform: os.platform(), architecture: os.arch() };
    report.productionAssets = {
      worker: path.relative(root, workerPath).replaceAll(path.sep, '/'),
      workerSha256: createHash('sha256').update(readFileSync(workerPath)).digest('hex'),
      manifestSha256: createHash('sha256').update(readFileSync(manifestPath)).digest('hex'),
      wasmSha256: createHash('sha256').update(readFileSync(wasmPath)).digest('hex')
    };
    for (const diagnostic of report.packageProbe.diagnosticPngs) {
      writeFileSync(path.join(output, `browser-${diagnostic.name}.png`), Buffer.from(diagnostic.data, 'base64'));
    }
    delete report.packageProbe.diagnosticPngs;
    writeFileSync(path.join(output, 'browser-verification.json'), JSON.stringify(report, null, 2));
    console.log(JSON.stringify(report, null, 2));
    if (report.packageProbe.status !== 'PASS'
      || report.packageProbe.particleComponentFingerprints.status !== 'PASS'
      || report.packageProbe.samples.some((sample) => !sample.pixelExactNativeParity)) process.exitCode = 1;
    await send('Browser.close').catch(() => undefined);
  } else {
  report.environment = { platform:os.platform(), architecture:os.arch(), cpu:os.cpus()[0]?.model, logicalCpuCount:os.cpus().length, totalMemoryBytes:os.totalmem() };
  writeFileSync(path.join(output, 'horizon-offline.webm'), Buffer.from(report.encoded, 'base64'));
  delete report.encoded;
  writeFileSync(path.join(output, 'horizon-trimmed.webm'), Buffer.from(report.encodedTrim, 'base64'));
  delete report.encodedTrim;
  writeFileSync(path.join(output, 'horizon-sync.webm'), Buffer.from(report.encodedSync, 'base64'));
  delete report.encodedSync;
  if(report.encodedGpu){writeFileSync(path.join(output,'horizon-webgpu.webm'),Buffer.from(report.encodedGpu,'base64'));delete report.encodedGpu;}
  writeFileSync(path.join(output, 'browser-hud.png'), Buffer.from(report.hudImage, 'base64'));
  delete report.hudImage;
  writeFileSync(path.join(output, 'browser-verification.json'), JSON.stringify({ ...report, ui: { status: 'UI check pending' } }, null, 2));
  const evaluate = async (expression) => {
    const evaluated = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (evaluated.exceptionDetails) throw new Error(evaluated.exceptionDetails.exception?.description ?? evaluated.exceptionDetails.text);
    return evaluated.result.value;
  };
  const waitFor = async (predicate, label) => {
    for (let attempt=0;attempt<480;attempt++) { if(await predicate()) return; await delay(250); }
    throw new Error(`Timed out waiting for ${label}: ${await evaluate('document.body.innerText')} | page events: ${JSON.stringify(pageEvents.slice(-8))} | location: ${await evaluate('location.href')}`);
  };
  await send('Page.enable');
  await send('Browser.setDownloadBehavior', { behavior: 'allowAndName', downloadPath: output });
  await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await send('Page.navigate', { url: `http://127.0.0.1:${port}/renderer` });
  await waitFor(async()=>await evaluate('document.querySelectorAll("input[type=file]").length >= 6'), 'renderer route hydration');
  await waitFor(async()=>await evaluate(`!![...document.querySelectorAll('span')].find(item=>item.textContent.trim()==='Note Speed (engine)')?.closest('.grid')?.querySelector('input[type=range]')`), 'bundled engine settings before preview');
  const bundledSettingsBeforePreview = await evaluate(`(() => {const input=[...document.querySelectorAll('span')].find(item=>item.textContent.trim()==='Note Speed (engine)')?.closest('.grid')?.querySelector('input[type=range]');return {available:!!input,value:input?Number(input.value):null,rendered:document.body.innerText.includes('Rendered frame ')};})()`);
  if (!bundledSettingsBeforePreview.available || bundledSettingsBeforePreview.value !== 6 || bundledSettingsBeforePreview.rendered) throw new Error(`Bundled engine settings were not available before preview: ${JSON.stringify(bundledSettingsBeforePreview)}`);
  const initialRendererShot = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
  writeFileSync(path.join(output, 'renderer-mobile-default.png'), Buffer.from(initialRendererShot.data, 'base64'));
  await evaluate(`(async () => {
    const fixtures = [
      ['Level', '/__test__/ui/nse-level', 'displayholic full.json.gz'],
      ['Music / BGM', '/__test__/ui/nse-music', 'displayholic full.mp3']
    ];
    for (const [labelText, url, name] of fixtures) {
      const label = [...document.querySelectorAll('label')].find(item => item.querySelector('span')?.textContent.trim() === labelText);
      const input = label?.querySelector('input[type=file]');
      if (!input) throw new Error('Missing file input: ' + labelText);
      const response = await fetch(url);
      if (!response.ok) throw new Error('Fixture request failed (' + response.status + '): ' + url);
      const file = new File([await response.arrayBuffer()], name);
      const transfer = new DataTransfer();
      transfer.items.add(file);
      input.files = transfer.files;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      input.dispatchEvent(new Event('change', { bubbles: true }));
    }
  })()`);
  const setControl = async (label,value) => evaluate(`(() => {
    const label = [...document.querySelectorAll('label')].find((label) => label.querySelector('span')?.textContent.trim() === ${JSON.stringify(label)});
    // Shared sliders have no <label> wrapper: go from the name to its field block.
    const control = label?.querySelector('input,select') ?? [...document.querySelectorAll('span')].find((item) => item.textContent.trim() === ${JSON.stringify(label)})?.closest('.grid')?.querySelector('input[type=range]');
    if (!control) throw new Error('Missing control: ' + ${JSON.stringify(label)});
    control.value = ${JSON.stringify(String(value))};
    control.dispatchEvent(new Event('input',{bubbles:true}));
    control.dispatchEvent(new Event('change',{bubbles:true}));
  })()`);
  // The size inputs exist only for a custom resolution.
  await setControl('Resolution','custom');
  for(const [label,value] of [['Custom width',320],['Custom height',180],['Frame',255],['Start (seconds)',0],['End (seconds)',1]]) await setControl(label,value);
  await waitFor(async()=>await evaluate('[...document.querySelectorAll("button")].some(button=>button.textContent.trim()==="Render frame"&&!button.disabled)'), 'renderer file selection');
  const click = async (label) => evaluate(`(() => {
    const button = [...document.querySelectorAll('button')].find((button)=>button.textContent.trim()===${JSON.stringify(label)});
    if(!button || button.disabled) throw new Error('Unavailable button: '+${JSON.stringify(label)});
    button.click();
  })()`);
  const renderUiFrame = async (frame, action) => {
    await evaluate(`(() => {
      const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === 'Render frame');
      if (!button) throw new Error('Missing Render frame button.');
      let started = false;
      let observer;
      window.__renderCycle = new Promise((resolve) => {
        const timeout = setTimeout(() => { observer.disconnect(); resolve('Timed out waiting for ${action}.'); }, 120000);
        const inspect = () => {
          if (button.disabled) started = true;
          if (started && !button.disabled) { clearTimeout(timeout); observer.disconnect(); resolve(document.body.innerText); }
        };
        observer = new MutationObserver(inspect);
        observer.observe(document.body, { attributes: true, childList: true, subtree: true });
        inspect();
      });
    })()`);
    await click('Render frame');
    const text = await evaluate('window.__renderCycle');
    if (!text.includes(`Rendered frame ${frame} at`) || text.includes('Rendering stopped.')) throw new Error(`${action} failed: ${text}`);
    return text;
  };
  await click('Render frame');
  await waitFor(async()=>await evaluate('document.body.innerText.includes("Rendered frame 255 at")'), 'UI Watch + HUD rendering');
  const defaultSkinPreview = await evaluate(`(() => ({ skinDraws: Number(document.body.innerText.match(/(\\d+) skin ·/)?.[1] ?? 0) }))()`);
  if (defaultSkinPreview.skinDraws <= 0) throw new Error(`Default engine skin did not draw during UI preview: ${JSON.stringify(defaultSkinPreview)}`);
  await waitFor(async()=>await evaluate(`!![...document.querySelectorAll('span')].find(item=>item.textContent.trim()==='Note Speed (engine)')?.closest('.grid')?.querySelector('input[type=range]')`), 'bundled engine Note Speed controls');
  const noteSpeedMetadata = await evaluate(`(() => {const input=[...document.querySelectorAll('span')].find(item=>item.textContent.trim()==='Note Speed (engine)')?.closest('.grid')?.querySelector('input[type=range]');return input?{value:Number(input.value),min:Number(input.min),max:Number(input.max),step:Number(input.step)}:null;})()`);
  if (!noteSpeedMetadata || noteSpeedMetadata.value !== 6 || noteSpeedMetadata.min !== 1 || noteSpeedMetadata.max !== 12 || noteSpeedMetadata.step !== 0.01) throw new Error(`Unexpected bundled Note Speed metadata: ${JSON.stringify(noteSpeedMetadata)}`);
  const noteSpeedDefaultPixels = await evaluate(`(() => {let hash=2166136261;for(const byte of (() => {const c=document.querySelector('canvas[aria-label="Rendered chart frame"]');return c.getContext('2d').getImageData(0,0,c.width,c.height).data;})())hash=Math.imul(hash^byte,16777619);return hash>>>0;})()`);
  await setControl('Note Speed (engine)', 12);
  await renderUiFrame(255, 'changed bundled Note Speed preview');
  const noteSpeedChangedPixels = await evaluate(`(() => {let hash=2166136261;for(const byte of (() => {const c=document.querySelector('canvas[aria-label="Rendered chart frame"]');return c.getContext('2d').getImageData(0,0,c.width,c.height).data;})())hash=Math.imul(hash^byte,16777619);return hash>>>0;})()`);
  if (noteSpeedChangedPixels === noteSpeedDefaultPixels) throw new Error('Changing bundled Note Speed did not alter the rendered preview pixels.');
  const noteSpeedPreview = { ...noteSpeedMetadata, changedTo: 12, defaultPixels: noteSpeedDefaultPixels, changedPixels: noteSpeedChangedPixels };
  await evaluate(`(() => {const original=Worker.prototype.postMessage;Worker.prototype.postMessage=function(message,...rest){if(message?.type==='start'&&Array.isArray(message.settings?.options))window.__sonoExportOptions=message.settings.options;return original.call(this,message,...rest);};})()`);
  // Chromium defaults to MP4; these checks cover the WebM path.
  await evaluate(`(() => {const select=[...document.querySelectorAll('label')].find(item=>item.querySelector('span')?.textContent.trim()==='Container')?.querySelector('select');if(!select)throw new Error('Missing Container control.');select.value='webm';select.dispatchEvent(new Event('change',{bubbles:true}));})()`);
  await click('Export offline WebM');
  await waitFor(async()=>await evaluate('document.body.innerText.includes("Saved offline WebM:")'), 'bundled Note Speed export');
  const exportedNoteSpeed = await evaluate('window.__sonoExportOptions?.find(([index])=>index===1)?.[1] ?? null');
  if (exportedNoteSpeed !== 12) throw new Error(`Bundled Note Speed was not passed into export settings: ${exportedNoteSpeed}`);
  await evaluate(`(() => {
    for (const name of ['Engine and skin', 'Engine settings', 'Engine settings', 'Custom resources', 'Music video (optional)', 'Look & sound', 'Advanced output options']) {
      const details = [...document.querySelectorAll('details')].find((item) => item.querySelector('summary')?.textContent.includes(name));
      if (!details) throw new Error('Missing advanced group: ' + name);
      details.open = true;
      if (!details.querySelector('input, select, audio')) throw new Error('Advanced group has no controls: ' + name);
    }
  })()`);
  await evaluate(`(async () => {
    const fixtures = [
      ['Engine package', '/__test__/ui/nse-engine', 'Next Sekai Engine.zip'],
      ['Resource archive (optional override)', '/__test__/ui/nse-skin', 'ProSeka Faithful 0.8.3.scp'],
      ['Presentation ZIP override', '/__test__/presentation.zip', 'horizon-presentation.zip']
    ];
    for (const [labelText, url, name] of fixtures) {
      const label = [...document.querySelectorAll('label')].find(item => item.querySelector('span')?.textContent.trim() === labelText);
      const input = label?.querySelector('input[type=file]');
      if (!input) throw new Error('Missing advanced file input: ' + labelText);
      const response = await fetch(url);
      if (!response.ok) throw new Error('Fixture request failed (' + response.status + '): ' + url);
      const transfer = new DataTransfer();
      transfer.items.add(new File([await response.arrayBuffer()], name));
      input.files = transfer.files;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      input.dispatchEvent(new Event('change', { bubbles: true }));
    }
  })()`);
  await waitFor(async()=>await evaluate(`!![...document.querySelectorAll('span')].find(item=>item.textContent.trim()==='Note Speed (engine)')?.closest('.grid')?.querySelector('input[type=range]')&&![...document.querySelectorAll('button')].find(button=>button.textContent.trim()==='Render frame')?.disabled`), 'custom engine settings loaded before preview');
  for(const [label,value] of [['Rendering backend','cpu'],['Presentation timeline length (seconds)',12]]) await setControl(label,value);
  await click('Render frame');
  await waitFor(async()=>await evaluate('document.body.innerText.includes("Rendered frame 255 at")'), 'custom engine and presentation preview');
  await waitFor(async()=>await evaluate(`[...document.querySelectorAll('[data-resource-select="skins"] option')].some(option=>option.value==='ProSekaFaithful')`), 'skin list read from the custom archive');
  await setControl('Skin', 'ProSekaFaithful');
  await renderUiFrame(255, 'explicit skin-name render cycle');
  const customSkinPreview = await evaluate(`(() => ({ skinName: document.querySelector('[data-resource-select="skins"]')?.value, skinDraws: Number(document.body.innerText.match(/(\\d+) skin ·/)?.[1] ?? 0) }))()`);
  if (customSkinPreview.skinName !== 'ProSekaFaithful' || customSkinPreview.skinDraws <= 0) throw new Error(`Explicit skin-name override did not render: ${JSON.stringify(customSkinPreview)}`);
  await click('Use bundled Next SEKAI engine');
  await click('Use bundled / engine defaults');
  await waitFor(async()=>await evaluate(`[...document.querySelectorAll('span')].find(item=>item.textContent.trim()==='Note Speed (engine)')?.closest('.grid')?.querySelector('input[type=range]')?.value==='6'&&![...document.querySelectorAll('button')].find(button=>button.textContent.trim()==='Render frame')?.disabled`), 'bundled engine options restored after custom override');
  const restoredBundledSelection = await evaluate(`(() => ({resourceFile:[...document.querySelectorAll('label')].find(label=>label.querySelector('span')?.textContent.trim()==='Resource archive (optional override)')?.querySelector('input[type=file]')?.value,clearOffered:[...document.querySelectorAll('button')].some(button=>button.textContent.trim()==='Use bundled / engine defaults')}))()`);
  if (restoredBundledSelection.resourceFile || restoredBundledSelection.clearOffered) throw new Error(`Custom resource overrides were not cleared: ${JSON.stringify(restoredBundledSelection)}`);
  await renderUiFrame(255, 'bundled renderer after clearing custom overrides');
  await evaluate(`(() => { window.__rates=[]; const original=AudioBufferSourceNode.prototype.start; AudioBufferSourceNode.prototype.start=function(...args){window.__rates.push(this.playbackRate.value);(window.__sources??=[]).push(this);return original.apply(this,args);}; })()`);
  await setControl('Speed',2);
  await click('Play');
  await waitFor(async()=>await evaluate('window.__rates.includes(2)'), '2x UI SFX playback');
  await setControl('Speed',0.5);
  // A live change adjusts the already-running BGM source (trySetPlaybackRate), so no new start records 0.5.
  await waitFor(async()=>await evaluate('(window.__sources??[]).some(source=>source.playbackRate.value===0.5)'), 'live playback speed change');
  await click('Pause');
  await waitFor(async()=>await evaluate('[...document.querySelectorAll("button")].some(b=>b.textContent.trim()==="Render frame"&&!b.disabled)'), 'playback pause cleanup');
  const beforeDownloads = new Set(readdirSync(output));
  await click('Export offline WebM');
  await waitFor(async()=>await evaluate('document.body.innerText.includes("Saved offline WebM:")'), 'UI offline export');
  const isNewDownload=(file)=>!beforeDownloads.has(file)&&/^[0-9a-f]{8}-[0-9a-f-]{27}$/i.test(file);
  await waitFor(async()=>readdirSync(output).some(isNewDownload), 'browser video download');
  report.ui = await evaluate(`({viewport:{width:innerWidth,height:innerHeight,scrollWidth:document.documentElement.scrollWidth}, rates:[...new Set(window.__rates)], bundledSettingsBeforePreview:${JSON.stringify(bundledSettingsBeforePreview)}, defaultSkinPreview:${JSON.stringify(defaultSkinPreview)}, noteSpeedPreview:${JSON.stringify(noteSpeedPreview)}, customSkinPreview:${JSON.stringify(customSkinPreview)}, restoredBundledSelection:${JSON.stringify(restoredBundledSelection)}, status:document.body.innerText.match(/Saved offline[^\\n]+/)?.[0]})`);
  const downloaded = readdirSync(output).find(isNewDownload);
  const sourceFile=path.resolve(output,downloaded), targetFile=path.resolve(output,`ui-offline-${downloaded}.webm`);
  if(!sourceFile.startsWith(output+path.sep)||!targetFile.startsWith(output+path.sep)||existsSync(targetFile))throw new Error('Download artifact path is unsafe or already exists.');
  renameSync(sourceFile,targetFile);
  report.ui.exportedFile = path.basename(targetFile);
  // Same-document navigation must not terminate the dedicated export job.
  await setControl('End (seconds)',5);
  const beforeNavigationDownloads=new Set(readdirSync(output));
  await click('Export offline WebM');
  await evaluate(`(() => {const link=document.createElement('a');link.href='/';document.body.append(link);link.click();})()`);
  await waitFor(async()=>await evaluate('location.pathname === "/" && !document.querySelector("[data-export-telemetry]")'), 'SPA navigation away during export');
  await waitFor(async()=>readdirSync(output).some(file=>!beforeNavigationDownloads.has(file)&&/^[0-9a-f]{8}-[0-9a-f-]{27}$/i.test(file)), 'export completion after route unmount');
  await evaluate(`(() => {const link=document.createElement('a');link.href='/renderer';document.body.append(link);link.click();})()`);
  await waitFor(async()=>await evaluate('document.body.innerText.includes("Saved offline WebM:") && [...document.querySelectorAll("button")].some(button=>button.textContent.trim()==="Download last export")'), 'returning to persistent completed export');
  report.ui.spaExportSurvived=true;
  const screenshot = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
  writeFileSync(path.join(output,'renderer-mobile-ui.png'),Buffer.from(screenshot.data,'base64'));
  if(report.ui.viewport.scrollWidth>report.ui.viewport.width) throw new Error('Renderer controls overflow the emulated mobile viewport.');
  // Layout at desktop-tablet sizes: controls must not overlap each other, overflow horizontally, or leave the viewport.
  report.layout = [];
  for (const [width, height] of [[1024, 768], [768, 1024]]) {
    await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
    await send('Page.navigate', { url: `http://127.0.0.1:${port}/renderer` });
    await waitFor(async()=>await evaluate('document.querySelectorAll("input[type=file]").length >= 6'), `renderer route hydration at ${width}x${height}`);
    // Closed <details> keep their children laid out but neither paint nor hit-test them, so open every group
    // before measuring: the expanded controls are what a user can see.
    await evaluate(`document.querySelectorAll('details').forEach((details) => { details.open = true; });`);
    await delay(300);
    const measured = await evaluate(`(() => {
      const label = (el) => (el.tagName + (el.type && el.tagName === 'INPUT' ? ':' + el.type : '') + ' ' + (el.textContent || el.getAttribute('aria-label') || el.getAttribute('title') || '')).trim().replace(/\\s+/g, ' ').slice(0, 48);
      const visible = (el) => { const r = el.getBoundingClientRect(); const s = getComputedStyle(el); return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0; };
      const controls = [...document.querySelectorAll('button, input, select, textarea, a[href], [role=button]')].filter(visible);
      // Radio, checkbox and file inputs are drawn by their labels, so their overlap with label text is expected.
      const drawnByLabel = (el) => el.tagName === 'INPUT' && ['radio', 'checkbox', 'file'].includes(el.type);
      const overlaps = [];
      const skippedOverlaps = [];
      let firstOverlapEl = null;
      let hiddenOverlapCount = 0;
      let unverifiedOverlapCount = 0;
      const overlapChains = [];
      const occludedSamples = [];
      for (let i = 0; i < controls.length; i++) for (let j = i + 1; j < controls.length; j++) {
        const a = controls[i], b = controls[j];
        if (a.contains(b) || b.contains(a)) continue;
        const ra = a.getBoundingClientRect(), rb = b.getBoundingClientRect();
        const x = Math.min(ra.right, rb.right) - Math.max(ra.left, rb.left);
        const y = Math.min(ra.bottom, rb.bottom) - Math.max(ra.top, rb.top);
        if (x > 2 && y > 2) {
          // Bring the pair into view so the hit test is valid, then re-measure it.
          a.scrollIntoView({ block: 'center', inline: 'nearest' });
          const ra2 = a.getBoundingClientRect(), rb2 = b.getBoundingClientRect();
          const x2 = Math.min(ra2.right, rb2.right) - Math.max(ra2.left, rb2.left);
          const y2 = Math.min(ra2.bottom, rb2.bottom) - Math.max(ra2.top, rb2.top);
          if (!(x2 > 2 && y2 > 2)) { unverifiedOverlapCount++; continue; }
          // Visible only when the top element at the intersection centre is one of the pair (or inside it).
          const top = document.elementFromPoint(Math.round((Math.max(ra2.left, rb2.left) + Math.min(ra2.right, rb2.right)) / 2), Math.round((Math.max(ra2.top, rb2.top) + Math.min(ra2.bottom, rb2.bottom)) / 2));
          const topIsPair = !!top && (top === a || top === b || a.contains(top) || b.contains(top));
          if (!topIsPair) { hiddenOverlapCount++; if (occludedSamples.length < 8) occludedSamples.push([label(a), label(b), top ? label(top) : null]); continue; }
          if (!drawnByLabel(a) && !drawnByLabel(b) && !firstOverlapEl) firstOverlapEl = a;
          const chain = (el) => { const out = []; for (let n = el, depth = 0; n && n !== document.body && depth < 6; n = n.parentElement, depth++) { const r = n.getBoundingClientRect(); out.push(n.tagName.toLowerCase() + (n.dataset && n.dataset.settingsSection ? '[' + n.dataset.settingsSection + ']' : '') + '(' + Math.round(r.left) + ',' + Math.round(r.top) + ',' + Math.round(r.width) + 'x' + Math.round(r.height) + ')'); } return out.join(' < '); };
          overlapChains.push([chain(a), chain(b)]);
          (drawnByLabel(a) || drawnByLabel(b) ? skippedOverlaps : overlaps).push([label(a), label(b), Math.round(x2), Math.round(y2)]);
        }
      }
      // Diagnostic: document-space rectangle of the first real overlap, used to capture that region.
      const firstOverlapRect = firstOverlapEl ? (() => { const r = firstOverlapEl.getBoundingClientRect(); return { x: Math.max(0, r.left + scrollX - 24), y: Math.max(0, r.top + scrollY - 24), width: r.width + 48, height: r.height + 48 }; })() : null;
      // A control is clipped when a non-scrolling ancestor cuts off part of its box.
      const clipped = [];
      for (const el of controls) {
        const r = el.getBoundingClientRect();
        let node = el.parentElement;
        while (node && node !== document.body) {
          const s = getComputedStyle(node);
          if ([s.overflowX, s.overflowY].some((value) => value === 'hidden' || value === 'clip')) {
            const p = node.getBoundingClientRect();
            const visibleWidth = Math.min(r.right, p.right) - Math.max(r.left, p.left);
            const visibleHeight = Math.min(r.bottom, p.bottom) - Math.max(r.top, p.top);
            if (visibleWidth < r.width - 1 || visibleHeight < r.height - 1) clipped.push(label(el));
            break;
          }
          node = node.parentElement;
        }
      }
      const offscreen = controls.filter((el) => { const r = el.getBoundingClientRect(); return r.left < -1 || r.right > innerWidth + 1; }).map(label);
      return { viewport: [innerWidth, innerHeight], scrollWidth: document.documentElement.scrollWidth, controls: controls.length, overlapCount: overlaps.length, firstOverlapRect, overlaps: overlaps.slice(0, 20), skippedLabelOverlapCount: skippedOverlaps.length, hiddenOverlapCount, unverifiedOverlapCount, occludedSamples, overlapChains, clipped: clipped.slice(0, 20), offscreen: offscreen.slice(0, 20) };
    })()`);
    const shot = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
    writeFileSync(path.join(output, `renderer-layout-${width}x${height}.png`), Buffer.from(shot.data, 'base64'));
    if (measured.overlapCount && measured.firstOverlapRect) {
      const overlapShot = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...measured.firstOverlapRect, scale: 2 } });
      writeFileSync(path.join(output, `renderer-layout-${width}x${height}-overlap.png`), Buffer.from(overlapShot.data, 'base64'));
    }
    // Gate: no horizontal overflow and no control outside the viewport. Overlap and clip counts are advisory:
    // they include hidden or collapsed elements, so each hit needs a visual check against the saved screenshots.
    report.layout.push({ requested: [width, height], ...measured, pass: measured.scrollWidth <= width && measured.offscreen.length === 0 });
  }
  // Chart stage composition in the preview: enabling the intro lengthens the timeline by its frame count, changes the
  // frame at 0, disabling it restores the original pixels exactly, and chart frame 0 appears at the intro offset.
  await send('Emulation.setDeviceMetricsOverride', { width: 1024, height: 768, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url: `http://127.0.0.1:${port}/renderer` });
  await waitFor(async()=>await evaluate('document.querySelectorAll("input[type=file]").length >= 6'), 'renderer route hydration for stage preview');
  await evaluate(`(async () => {
    const fixtures = [
      ['Level', '/__test__/ui/nse-level', 'displayholic full.json.gz'],
      ['Music / BGM', '/__test__/ui/nse-music', 'displayholic full.mp3']
    ];
    for (const [labelText, url, name] of fixtures) {
      const label = [...document.querySelectorAll('label')].find(item => item.querySelector('span')?.textContent.trim() === labelText);
      const input = label?.querySelector('input[type=file]');
      const file = new File([await (await fetch(url)).arrayBuffer()], name);
      const transfer = new DataTransfer();
      transfer.items.add(file);
      input.files = transfer.files;
      input.dispatchEvent(new Event('change', { bubbles: true }));
    }
  })()`);
  const stageHash = `(() => { const c = document.querySelector('canvas[aria-label="Rendered chart frame"]'); const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; let h = 2166136261; for (const b of d) { h ^= b; h = Math.imul(h, 16777619); } return { hash: h >>> 0, width: c.width, height: c.height, max: Number(document.querySelector('input[aria-label="Seek to frame"]').max) }; })()`;
  const stageClick = (text) => evaluate(`(() => { const label = [...document.querySelectorAll('label')].find((item) => item.textContent.includes(${JSON.stringify(text)})); const input = label && label.querySelector('input'); if (!input) return false; input.click(); return true; })()`);
  const setFrame = (value) => evaluate(`(() => { const slider = document.querySelector('input[aria-label="Seek to frame"]'); slider.value = String(${value}); slider.dispatchEvent(new Event('input', { bubbles: true })); slider.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
  const renderNow = async () => {
    await evaluate(`[...document.querySelectorAll('button')].find((button) => button.textContent.trim() === 'Render frame')?.click()`);
    await delay(400);
    await waitFor(async()=>await evaluate(`!document.body.innerText.includes('Rendering\u2026')`), 'preview render idle');
  };
  await waitFor(async()=>await evaluate(`[...document.querySelectorAll('button')].some((button) => button.textContent.trim() === 'Render frame' && !button.disabled)`), 'preview render button enabled for stage check');
  await renderNow();
  const stageBaseline = await evaluate(stageHash);
  const stageSteps = {};
  stageSteps.clickedIntro = await stageClick('Intro stage before the chart');
  await delay(300);
  await renderNow();
  const stageIntroOn = await evaluate(stageHash);
  stageSteps.introStatus = await evaluate(`document.body.innerText.includes('Previewing the intro stage')`);
  stageSteps.buttonState = await evaluate('JSON.stringify([...document.querySelectorAll(\'button\')].filter((b) => b.textContent.trim() === \'Render frame\').map((b) => ({ disabled: b.disabled })))');
  stageSteps.errorLines = await evaluate('(() => { const t = document.body.innerText; const i = t.indexOf(\'Rendering stopped\'); return i < 0 ? \'\' : t.slice(Math.max(0, i - 300), i + 300); })()');
  stageSteps.statusLines = await evaluate('document.body.innerText.split(\'\\n\').filter((line) => /stage|rendering|rendered|error|frame/i.test(line)).slice(0, 8)');
  stageSteps.introLengthFrames = stageIntroOn.max - stageBaseline.max;
  await stageClick('Intro stage before the chart');
  await delay(300);
  await renderNow();
  const stageIntroOff = await evaluate(stageHash);
  const introFrames = 120;
  await setFrame(0);
  await delay(300);
  await renderNow();
  await stageClick('Intro stage before the chart');
  await delay(300);
  await setFrame(introFrames);
  await delay(400);
  await renderNow();
  const stageChartAtOffset = await evaluate(stageHash);
  report.stageComposition = {
    introFrameCount: introFrames,
    timelineLengthIncrease: stageSteps.introLengthFrames,
    stageDrawnInPreview: stageSteps.introStatus,
    introStatusLines: stageSteps.statusLines,
    introButtonState: stageSteps.buttonState,
    introErrorLines: stageSteps.errorLines,
    introChangesFrameZero: stageIntroOn.hash !== stageBaseline.hash,
    disabledRestoresBaseline: stageIntroOff.hash === stageBaseline.hash,
    chartFrameZeroAtIntroOffsetMatchesBaseline: stageChartAtOffset.hash === stageBaseline.hash,
    baselineHash: stageBaseline.hash,
    introHash: stageIntroOn.hash
  };
  report.stageComposition.pass = report.stageComposition.timelineLengthIncrease === introFrames
    && report.stageComposition.stageDrawnInPreview
    && report.stageComposition.introChangesFrameZero
    && report.stageComposition.disabledRestoresBaseline
    && report.stageComposition.chartFrameZeroAtIntroOffsetMatchesBaseline;
  writeFileSync(path.join(output, 'browser-verification.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  // Browser and native CPU frames may differ by one colour level in a few pixels (owner, 2026-12-28).
  const matches = (comparison) => comparison.pixelMismatchCount <= 16 && comparison.maximumChannelError <= 1;
  if (!report.comparisons.every(matches)) process.exitCode = 1;
  if (!report.backwardSeekReplay?.pixelExact) process.exitCode = 1;
  if (!report.layout?.length || report.layout.some((layout) => !layout.pass)) process.exitCode = 1;
  if (!report.stageComposition?.pass) process.exitCode = 1;
  if (!report.hudComparisons.every((comparison) => matches(comparison.cpu))) process.exitCode = 1;
  if (report.gpu.comparisons.some((comparison) => !comparison.faultFree) || report.hudComparisons.some((comparison) => comparison.gpu && !comparison.gpu.faultFree)) process.exitCode = 1;
  if (!report.gpu.blocked && (!report.blurParity?.at320x180?.pairedPass || !report.blurParity?.at320x180?.halfResolutionPass || !report.blurParity?.at1920x1080?.pairedPass || !report.blurParity?.at1920x1080?.halfResolutionPass)) process.exitCode = 1;
  if (!report.cancelledAndRecovered || !report.video.nonBlackPixels) process.exitCode = 1;
  await send('Browser.close').catch(() => undefined);
  }
  }
  verificationCompleted = true;
} finally {
  websocket?.close();
  // Wait for the browser to release the profile before removing it.
  const browserExited = await stopBrowserProcess(browser);
  server.closeAllConnections();
  server.close();
  if (!profile.startsWith(path.join(root, 'target') + path.sep)) throw new Error('Profile escaped /web/target.');
  if (!browserExited) console.warn('WARNING: Edge did not exit before profile cleanup; removal may fail.');
  // Cleanup never changes process.exitCode: only verification assertions decide the exit status.
  const cleanup = await removeTemporaryDirectory(profile);
  if (!cleanup.removed) console.warn(describeCleanupWarning({ directory: profile, cleanup, verificationPassed: verificationCompleted && !process.exitCode, githubActions: process.env.GITHUB_ACTIONS === 'true' }));
}
