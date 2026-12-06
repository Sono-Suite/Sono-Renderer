import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, mkdtempSync, rmSync, existsSync, renameSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { build } from 'esbuild';
import os from 'node:os';
import { createFrontendServer } from '../server.js';

const root = fileURLToPath(new URL('../', import.meta.url));
const artifactRoot = path.join(root, 'artifacts');
const output = path.resolve(process.env.SONO_BROWSER_TEST_OUTPUT_DIR ?? artifactRoot);
mkdirSync(output, { recursive: true });
mkdirSync(path.join(root, 'target'), { recursive: true });
await build({ entryPoints: [path.join(root, 'tests/browser-renderer.ts')], bundle: true, format: 'esm', platform: 'browser', target: 'es2022', outfile: path.join(output, 'browser-verification.js') });
const referenceRoot = path.join(artifactRoot, 'desktop-horizon');
const reference = JSON.parse(readFileSync(path.join(referenceRoot, 'reference.json'), 'utf8'));
const hudRoot = path.join(artifactRoot, 'desktop-horizon-hud');
const hudReference = JSON.parse(readFileSync(path.join(hudRoot, 'reference.json'), 'utf8'));
const endRoot = path.join(artifactRoot, 'desktop-horizon-end');
const endReferences = JSON.parse(readFileSync(path.join(endRoot, 'reference.json'), 'utf8')).modes[0].frames;
const worker = readdirSync(path.join(root, 'build/_app/immutable/workers')).find((name) => name.startsWith('renderer.worker-'));
if (!worker) throw new Error('Build the production frontend before browser verification.');
const app = createFrontendServer();
const handler = app.listeners('request')[0];
const fixtureRoot = path.resolve(root, '../TestingSuite/Horizon');
const server = createServer((request, response) => {
  const pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
  const send = (type, bytes) => { response.writeHead(200, { 'Content-Type': type, 'Cache-Control': 'no-store' }); response.end(bytes); };
  if (pathname === '/__test__/index.html') return send('text/html', '<!doctype html><html><head><meta name="viewport" content="width=device-width, initial-scale=1"></head><body><script type="module" src="/__test__/browser-verification.js"></script></body></html>');
  if (pathname === '/__test__/browser-verification.js') return send('text/javascript', readFileSync(path.join(output, 'browser-verification.js')));
  if (pathname === '/__test__/presentation.zip') return send('application/zip', readFileSync(path.join(artifactRoot, 'horizon-presentation.zip')));
  if (pathname === '/__test__/config') return send('application/json', JSON.stringify({ worker: `/_app/immutable/workers/${worker}`, references: reference.modes[0].frames.map(({ frame_index, png_file }) => ({ frame_index, png_file })), hudReferences: hudReference.modes[0].frames.map(({ frame_index, png_file }) => ({ frame_index, png_file })), endReferences }));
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
  websocket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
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
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
  const report = result.result.value;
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
    throw new Error(`Timed out waiting for ${label}: ${await evaluate('document.body.innerText')}`);
  };
  await send('Page.enable');
  await send('Browser.setDownloadBehavior', { behavior: 'allowAndName', downloadPath: output });
  await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await send('Page.navigate', { url: `http://127.0.0.1:${port}/renderer` });
  await waitFor(async()=>await evaluate('document.querySelectorAll("input[type=file]").length >= 6'), 'renderer route hydration');
  await evaluate(`(async () => {
    const fixtures = [
      ['Engine package', '/__test__/fixture/Horizon.zip', 'Horizon.zip'],
      ['Level data', '/__test__/fixture/dreamer.json.gz', 'dreamer.json.gz'],
      ['Resource archive', '/__test__/fixture/project(1).scp', 'project(1).scp'],
      ['Background music (optional)', '/__test__/fixture/dreamer.mp3', 'dreamer.mp3'],
      ['Local presentation ZIP', '/__test__/presentation.zip', 'horizon-presentation.zip']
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
  for(const [label,value] of [['Width',320],['Height',180],['Rendering backend','cpu'],['Presentation timeline length (seconds)',12],['Start (seconds)',0],['End (seconds)',1]]) await setControl(label,value);
  await waitFor(async()=>await evaluate('[...document.querySelectorAll("button")].some(button=>button.textContent.trim()==="Render frame"&&!button.disabled)'), 'renderer file selection');
  const click = async (label) => evaluate(`(() => {
    const button = [...document.querySelectorAll('button')].find((button)=>button.textContent.trim()===${JSON.stringify(label)});
    if(!button || button.disabled) throw new Error('Unavailable button: '+${JSON.stringify(label)});
    button.click();
  })()`);
  await click('Render frame');
  await waitFor(async()=>await evaluate('document.body.innerText.includes("Rendered frame 0 at")'), 'UI Watch + HUD rendering');
  const defaultSkinPreview = await evaluate(`(() => ({ skinDraws: Number(document.body.innerText.match(/(\\d+) skin draws/)?.[1] ?? 0) }))()`);
  if (defaultSkinPreview.skinDraws <= 0) throw new Error(`Default engine skin did not draw during UI preview: ${JSON.stringify(defaultSkinPreview)}`);
  await setControl('Skin resource name (optional)', 'coconut-horizon-1');
  await evaluate(`(() => {
    const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === 'Render frame');
    if (!button) throw new Error('Missing Render frame button.');
    let started = false;
    let observer;
    window.__renderCycle = new Promise((resolve) => {
      const timeout = setTimeout(() => {
        observer.disconnect();
        resolve('Timed out waiting for the explicit skin-name render cycle.');
      }, 120000);
      const inspect = () => {
        if (button.disabled) started = true;
        if (started && !button.disabled) {
          clearTimeout(timeout);
          observer.disconnect();
          resolve(document.body.innerText);
        }
      };
      observer = new MutationObserver(inspect);
      observer.observe(document.body, { attributes: true, childList: true, subtree: true });
      inspect();
    });
  })()`);
  await click('Render frame');
  const customSkinRenderText = await evaluate('window.__renderCycle');
  if (!customSkinRenderText.includes('Rendered frame 0 at') || customSkinRenderText.includes('Rendering stopped.')) throw new Error(`Explicit skin-name override failed: ${customSkinRenderText}`);
  const customSkinPreview = await evaluate(`(() => ({ skinName: [...document.querySelectorAll('label')].find(label => label.querySelector('span')?.textContent.trim() === 'Skin resource name (optional)')?.querySelector('input')?.value, skinDraws: Number(document.body.innerText.match(/(\\d+) skin draws/)?.[1] ?? 0) }))()`);
  if (customSkinPreview.skinName !== 'coconut-horizon-1' || customSkinPreview.skinDraws <= 0) throw new Error(`Explicit skin-name override did not render: ${JSON.stringify(customSkinPreview)}`);
  await evaluate(`(() => { window.__rates=[]; const original=AudioBufferSourceNode.prototype.start; AudioBufferSourceNode.prototype.start=function(...args){window.__rates.push(this.playbackRate.value);return original.apply(this,args);}; })()`);
  await setControl('Playback speed',2);
  await click('Play');
  await waitFor(async()=>await evaluate('window.__rates.includes(2)'), '2x UI SFX playback');
  await setControl('Playback speed',0.5);
  await waitFor(async()=>await evaluate('window.__rates.includes(0.5)'), 'live playback speed change');
  await click('Pause');
  await waitFor(async()=>await evaluate('[...document.querySelectorAll("button")].some(b=>b.textContent.trim()==="Render frame"&&!b.disabled)'), 'playback pause cleanup');
  const beforeDownloads = new Set(readdirSync(output));
  await click('Export offline WebM');
  await waitFor(async()=>await evaluate('document.body.innerText.includes("Saved offline WebM:")'), 'UI offline export');
  const isNewDownload=(file)=>!beforeDownloads.has(file)&&/^[0-9a-f]{8}-[0-9a-f-]{27}$/i.test(file);
  await waitFor(async()=>readdirSync(output).some(isNewDownload), 'browser video download');
  report.ui = await evaluate(`({viewport:{width:innerWidth,height:innerHeight,scrollWidth:document.documentElement.scrollWidth}, rates:[...new Set(window.__rates)], defaultSkinPreview:${JSON.stringify(defaultSkinPreview)}, customSkinPreview:${JSON.stringify(customSkinPreview)}, status:document.body.innerText.match(/Saved offline[^\\n]+/)?.[0]})`);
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
  writeFileSync(path.join(output, 'browser-verification.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify(report, null, 2));
  if (report.comparisons.some((comparison) => comparison.pixelMismatchCount !== 0)) process.exitCode = 1;
  if (report.hudComparisons.some((comparison) => comparison.cpu.pixelMismatchCount !== 0)) process.exitCode = 1;
  if (report.gpu.comparisons.some((comparison) => comparison.pixelsOverTwo !== 0) || report.hudComparisons.some((comparison) => comparison.gpu?.pixelsOverTwo > 0)) process.exitCode = 1;
  if (!report.cancelledAndRecovered || !report.video.nonBlackPixels) process.exitCode = 1;
  await send('Browser.close').catch(() => undefined);
} finally {
  websocket?.close();
  browser.kill();
  server.closeAllConnections();
  server.close();
  if (!profile.startsWith(path.join(root, 'target') + path.sep)) throw new Error('Profile escaped /web/target.');
  for (let attempt = 0; attempt < 20; attempt++) {
    try { rmSync(profile, { recursive: true, force: true }); break; } catch (error) { if (attempt === 19) throw error; await delay(250); }
  }
}
