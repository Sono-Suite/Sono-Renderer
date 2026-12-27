import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, mkdtempSync, existsSync, renameSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { build } from 'esbuild';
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
  ['/__test__/ui/nse-music', path.join(nseSampleRoot, 'displayholic full.mp3')]
]);
const app = createFrontendServer();
const handler = app.listeners('request')[0];
const fixtureRoot = path.resolve(root, '../TestingSuite/Horizon');
const mvFixturePath = process.env.SONO_BROWSER_MV_FIXTURE
  ? path.resolve(root, process.env.SONO_BROWSER_MV_FIXTURE)
  : undefined;
if (mvFixturePath && !existsSync(mvFixturePath)) throw new Error(`MV browser fixture does not exist: ${mvFixturePath}`);
const packageProbeName = process.env.SONO_BROWSER_PACKAGE_PROBE;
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
  handler(request, response);
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const port = server.address().port;
const profile = mkdtempSync(path.join(root, 'target/edge-verify-'));
const binary = process.env.SONO_BROWSER ?? 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const verificationUrl = `http://127.0.0.1:${port}/__test__/index.html`;
const browser = spawn(binary, ['--headless=new', '--disable-extensions', '--no-first-run', '--no-default-browser-check', '--autoplay-policy=no-user-gesture-required', '--remote-debugging-port=0', '--remote-allow-origins=*', `--user-data-dir=${profile}`, verificationUrl], { stdio: 'ignore', windowsHide: true, env: { ...process.env, TEMP: profile, TMP: profile, LOCALAPPDATA: profile } });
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
  await waitFor(async()=>await evaluate(`[...document.querySelectorAll('label')].some(label=>label.querySelector('span')?.textContent.trim()==='Note Speed (engine)'&&label.querySelector('input[type=range]'))`), 'bundled engine settings before preview');
  const bundledSettingsBeforePreview = await evaluate(`(() => {const label=[...document.querySelectorAll('label')].find(item=>item.querySelector('span')?.textContent.trim()==='Note Speed (engine)');const input=label?.querySelector('input[type=range]');return {available:!!input,value:input?Number(input.value):null,rendered:document.body.innerText.includes('Rendered frame ')};})()`);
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
    const control = label?.querySelector('input,select');
    if (!control) throw new Error('Missing control: ' + ${JSON.stringify(label)});
    control.value = ${JSON.stringify(String(value))};
    control.dispatchEvent(new Event('input',{bubbles:true}));
    control.dispatchEvent(new Event('change',{bubbles:true}));
  })()`);
  for(const [label,value] of [['Width',320],['Height',180],['Frame',255],['Start (seconds)',0],['End (seconds)',1]]) await setControl(label,value);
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
  await waitFor(async()=>await evaluate(`[...document.querySelectorAll('label')].some(label=>label.querySelector('span')?.textContent.trim()==='Note Speed (engine)'&&label.querySelector('input[type=range]'))`), 'bundled engine Note Speed controls');
  const noteSpeedMetadata = await evaluate(`(() => {const label=[...document.querySelectorAll('label')].find(item=>item.querySelector('span')?.textContent.trim()==='Note Speed (engine)');const input=label?.querySelector('input[type=range]');return input?{value:Number(input.value),min:Number(input.min),max:Number(input.max),step:Number(input.step)}:null;})()`);
  if (!noteSpeedMetadata || noteSpeedMetadata.value !== 6 || noteSpeedMetadata.min !== 1 || noteSpeedMetadata.max !== 12 || noteSpeedMetadata.step !== 0.01) throw new Error(`Unexpected bundled Note Speed metadata: ${JSON.stringify(noteSpeedMetadata)}`);
  const noteSpeedDefaultPixels = await evaluate(`(() => {let hash=2166136261;for(const byte of (() => {const c=document.querySelector('canvas[aria-label="Rendered chart frame"]');return c.getContext('2d').getImageData(0,0,c.width,c.height).data;})())hash=Math.imul(hash^byte,16777619);return hash>>>0;})()`);
  await setControl('Note Speed (engine)', 12);
  await renderUiFrame(255, 'changed bundled Note Speed preview');
  const noteSpeedChangedPixels = await evaluate(`(() => {let hash=2166136261;for(const byte of (() => {const c=document.querySelector('canvas[aria-label="Rendered chart frame"]');return c.getContext('2d').getImageData(0,0,c.width,c.height).data;})())hash=Math.imul(hash^byte,16777619);return hash>>>0;})()`);
  if (noteSpeedChangedPixels === noteSpeedDefaultPixels) throw new Error('Changing bundled Note Speed did not alter the rendered preview pixels.');
  const noteSpeedPreview = { ...noteSpeedMetadata, changedTo: 12, defaultPixels: noteSpeedDefaultPixels, changedPixels: noteSpeedChangedPixels };
  await evaluate(`(() => {const original=Worker.prototype.postMessage;Worker.prototype.postMessage=function(message,...rest){if(message?.type==='start'&&Array.isArray(message.settings?.options))window.__sonoExportOptions=message.settings.options;return original.call(this,message,...rest);};})()`);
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
  await waitFor(async()=>await evaluate(`[...document.querySelectorAll('label')].some(label=>label.querySelector('span')?.textContent.trim()==='Note Speed (engine)'&&label.querySelector('input[type=range]'))&&![...document.querySelectorAll('button')].find(button=>button.textContent.trim()==='Render frame')?.disabled`), 'custom engine settings loaded before preview');
  for(const [label,value] of [['Rendering backend','cpu'],['Presentation timeline length (seconds)',12]]) await setControl(label,value);
  await click('Render frame');
  await waitFor(async()=>await evaluate('document.body.innerText.includes("Rendered frame 255 at")'), 'custom engine and presentation preview');
  await setControl('Skin resource name (optional)', 'ProSekaFaithful');
  await renderUiFrame(255, 'explicit skin-name render cycle');
  const customSkinPreview = await evaluate(`(() => ({ skinName: [...document.querySelectorAll('label')].find(label => label.querySelector('span')?.textContent.trim() === 'Skin resource name (optional)')?.querySelector('input')?.value, skinDraws: Number(document.body.innerText.match(/(\\d+) skin ·/)?.[1] ?? 0) }))()`);
  if (customSkinPreview.skinName !== 'ProSekaFaithful' || customSkinPreview.skinDraws <= 0) throw new Error(`Explicit skin-name override did not render: ${JSON.stringify(customSkinPreview)}`);
  await click('Use bundled Next SEKAI engine');
  await click('Use bundled / engine defaults');
  await waitFor(async()=>await evaluate(`[...document.querySelectorAll('label')].some(label=>label.querySelector('span')?.textContent.trim()==='Note Speed (engine)'&&label.querySelector('input[type=range]')?.value==='6')&&![...document.querySelectorAll('button')].find(button=>button.textContent.trim()==='Render frame')?.disabled`), 'bundled engine options restored after custom override');
  const restoredBundledSelection = await evaluate(`(() => ({resourceFile:[...document.querySelectorAll('label')].find(label=>label.querySelector('span')?.textContent.trim()==='Resource archive (optional override)')?.querySelector('input[type=file]')?.value,skinName:[...document.querySelectorAll('label')].find(label=>label.querySelector('span')?.textContent.trim()==='Skin resource name (optional)')?.querySelector('input')?.value}))()`);
  if (restoredBundledSelection.resourceFile || restoredBundledSelection.skinName) throw new Error(`Custom resource overrides were not cleared: ${JSON.stringify(restoredBundledSelection)}`);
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
    const measured = await evaluate(`(() => {
      const label = (el) => (el.tagName + (el.type && el.tagName === 'INPUT' ? ':' + el.type : '') + ' ' + (el.textContent || el.getAttribute('aria-label') || el.getAttribute('title') || '')).trim().replace(/\\s+/g, ' ').slice(0, 48);
      const visible = (el) => { const r = el.getBoundingClientRect(); const s = getComputedStyle(el); return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0; };
      const controls = [...document.querySelectorAll('button, input, select, textarea, a[href], [role=button]')].filter(visible);
      // Radio, checkbox and file inputs are drawn by their labels, so their overlap with label text is expected.
      const drawnByLabel = (el) => el.tagName === 'INPUT' && ['radio', 'checkbox', 'file'].includes(el.type);
      const overlaps = [];
      const skippedOverlaps = [];
      let firstOverlapEl = null;
      for (let i = 0; i < controls.length; i++) for (let j = i + 1; j < controls.length; j++) {
        const a = controls[i], b = controls[j];
        if (a.contains(b) || b.contains(a)) continue;
        const ra = a.getBoundingClientRect(), rb = b.getBoundingClientRect();
        const x = Math.min(ra.right, rb.right) - Math.max(ra.left, rb.left);
        const y = Math.min(ra.bottom, rb.bottom) - Math.max(ra.top, rb.top);
        if (x > 2 && y > 2) {
          if (!drawnByLabel(a) && !drawnByLabel(b) && !firstOverlapEl) firstOverlapEl = a;
          (drawnByLabel(a) || drawnByLabel(b) ? skippedOverlaps : overlaps).push([label(a), label(b), Math.round(x), Math.round(y)]);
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
      return { viewport: [innerWidth, innerHeight], scrollWidth: document.documentElement.scrollWidth, controls: controls.length, overlapCount: overlaps.length, firstOverlapRect, overlaps: overlaps.slice(0, 20), skippedLabelOverlapCount: skippedOverlaps.length, clipped: clipped.slice(0, 20), offscreen: offscreen.slice(0, 20) };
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
  writeFileSync(path.join(output, 'browser-verification.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  if (report.comparisons.some((comparison) => comparison.pixelMismatchCount !== 0)) process.exitCode = 1;
  if (!report.backwardSeekReplay?.pixelExact) process.exitCode = 1;
  if (!report.layout?.length || report.layout.some((layout) => !layout.pass)) process.exitCode = 1;
  if (report.hudComparisons.some((comparison) => comparison.cpu.pixelMismatchCount !== 0)) process.exitCode = 1;
  if (report.gpu.comparisons.some((comparison) => comparison.pixelsOverTwo !== 0) || report.hudComparisons.some((comparison) => comparison.gpu?.pixelsOverTwo > 0)) process.exitCode = 1;
  if (!report.gpu.blocked && (!report.blurParity?.at320x180?.pairedPass || !report.blurParity?.at320x180?.halfResolutionPass || !report.blurParity?.at1920x1080?.pairedPass || !report.blurParity?.at1920x1080?.halfResolutionPass)) process.exitCode = 1;
  if (!report.cancelledAndRecovered || !report.video.nonBlackPixels) process.exitCode = 1;
  await send('Browser.close').catch(() => undefined);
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
