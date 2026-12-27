// Real Firefox Svelte UI regression for timestamped local/remote MV export.
// Usage: node scripts/browser-firefox-mv-export.mjs
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createReadStream, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';

const root = fileURLToPath(new URL('../', import.meta.url));
const target = path.join(root, 'target');
const temp = path.join(target, 'mv-browser-test-tmp');
const artifacts = path.join(root, 'artifacts');
const fixture = path.resolve(root, '../TestingSuite/Horizon');
const firefoxBinary = process.env.SONO_FIREFOX ?? 'C:\\Program Files\\Mozilla Firefox\\firefox.exe';
const ffmpegRoot = path.resolve(root, '../dependencies/ffmpeg/8.1');
const ffmpeg = path.join(ffmpegRoot, 'ffmpeg.exe');
const ffprobe = path.join(ffmpegRoot, 'ffprobe.exe');
const viteCli = path.join(root, 'node_modules/vite/bin/vite.js');
mkdirSync(target, { recursive: true }); mkdirSync(temp, { recursive: true }); mkdirSync(artifacts, { recursive: true });

const sleep = (ms) => delay(ms);
const native = (name, args, maxBuffer = 32 * 1024 * 1024) => {
  const result = spawnSync(path.join(ffmpegRoot, `${name}.exe`), args, { cwd: root, windowsHide: true, maxBuffer, env: { ...process.env, TEMP: temp, TMP: temp } });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${name} failed (${result.status}): ${result.stderr.toString('utf8').slice(-2500)}`);
  return result.stdout;
};
const port = async () => {
  const server = net.createServer();
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const value = server.address().port;
  await new Promise((resolve) => server.close(resolve));
  return value;
};

function createMvFixture(file) {
  // The first four seconds are red; all later samples are blue. Selecting a
  // nonzero chart range therefore proves that export samples absolute chart time.
  native('ffmpeg', ['-y', '-f', 'lavfi', '-i', 'color=c=0xa04030:s=320x180:r=30:d=4', '-f', 'lavfi', '-i', 'color=c=0x305080:s=320x180:r=30:d=10', '-filter_complex', '[0:v][1:v]concat=n=2:v=1:a=0,format=yuv420p[v]', '-map', '[v]', '-an', '-c:v', 'libx264', '-preset', 'ultrafast', '-crf', '10', '-g', '30', '-movflags', '+faststart', file]);
}

function createLongMvFixture(file) {
  // 128 seconds covers the Horizon full-chart export. The color change at 4s
  // gives the long export both a known opening sample and a timestamp check.
  native('ffmpeg', ['-y', '-f', 'lavfi', '-i', 'color=c=0xa04030:s=320x180:r=30:d=4', '-f', 'lavfi', '-i', 'color=c=0x305080:s=320x180:r=30:d=124', '-filter_complex', '[0:v][1:v]concat=n=2:v=1:a=0,format=yuv420p[v]', '-map', '[v]', '-an', '-c:v', 'libx264', '-preset', 'ultrafast', '-crf', '10', '-g', '30', '-movflags', '+faststart', file]);
}

function startVite(portNumber) {
  const child = spawn(process.execPath, [viteCli, '--host', '127.0.0.1', '--port', String(portNumber), '--strictPort', '--clearScreen', 'false'], {
    cwd: root, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'],
    env: { ...process.env, CARGO_TARGET_DIR: path.join(target, 'cargo'), TEMP: temp, TMP: temp }
  });
  let output = '';
  child.stdout.on('data', (chunk) => { output += chunk.toString(); });
  child.stderr.on('data', (chunk) => { output += chunk.toString(); });
  return { child, output: () => output };
}

function stop(child) {
  if (process.platform === 'win32' && child.pid) spawnSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' });
  else child.kill('SIGTERM');
}

async function createFirefox(origin, downloadDir) {
  const profile = mkdtempSync(path.join(target, 'firefox-mv-'));
  const prefs = [
    'user_pref("browser.download.folderList", 2);',
    `user_pref("browser.download.dir", ${JSON.stringify(downloadDir)});`,
    'user_pref("browser.download.useDownloadDir", true);',
    'user_pref("browser.download.alwaysOpenPanel", false);',
    'user_pref("browser.helperApps.neverAsk.saveToDisk", "video/mp4,application/mp4,application/octet-stream,video/webm");',
    'user_pref("media.autoplay.default", 0);',
    'user_pref("browser.shell.checkDefaultBrowser", false);'
  ].join('\n');
  writeFileSync(path.join(profile, 'user.js'), prefs);
  let startupOutput = '';
  const browser = spawn(firefoxBinary, ['-headless', '-no-remote', '-profile', profile, '--marionette', `${origin}/renderer`], {
    stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true, env: { ...process.env, MOZ_CRASHREPORTER_DISABLE: '1', MOZ_CRASHREPORTER_NO_REPORT: '1', TEMP: profile, TMP: profile, LOCALAPPDATA: profile }
  });
  const captureStartup = (chunk) => { startupOutput = `${startupOutput}${chunk.toString()}`.slice(-8000); };
  browser.stdout.on('data', captureStartup); browser.stderr.on('data', captureStartup);
  const activePort = path.join(profile, 'MarionetteActivePort');
  let socket;
  const cleanup = async () => {
    socket?.destroy(); stop(browser); await sleep(250);
    const absoluteTarget = path.resolve(target) + path.sep, absoluteProfile = path.resolve(profile);
    if (!absoluteProfile.startsWith(absoluteTarget)) throw new Error(`Refusing to remove Firefox profile outside /web/target: ${absoluteProfile}`);
    try { rmSync(absoluteProfile, { recursive: true, force: true, maxRetries: 40, retryDelay: 250 }); } catch (error) { console.warn(`[cleanup] warning: could not remove ${absoluteProfile} (${error.code ?? error.message}); the check result is unchanged.`); }
  };
  try {
    for (let attempt = 0; attempt < 240; attempt++) {
      if (browser.exitCode !== null) throw new Error(`Firefox exited before Marionette started (${browser.exitCode}).`);
      try {
        const marionettePort = Number(readFileSync(activePort, 'utf8').trim());
        socket = net.connect(marionettePort, '127.0.0.1');
        await new Promise((resolve, reject) => { socket.once('connect', resolve); socket.once('error', reject); });
        break;
      } catch { socket?.destroy(); socket = undefined; await sleep(100); }
    }
    if (!socket) throw new Error('Firefox Marionette did not start.');
    socket.setNoDelay(true);
    let buffer = Buffer.alloc(0), greeting;
    const requests = new Map(); let nextId = 0;
    socket.on('data', (chunk) => {
      buffer = Buffer.concat([buffer, chunk]);
      for (;;) {
        const colon = buffer.indexOf(0x3a); if (colon < 0) return;
        const length = Number(buffer.subarray(0, colon).toString('ascii'));
        if (!Number.isSafeInteger(length) || length < 0) { socket.destroy(new Error('Invalid Marionette length prefix.')); return; }
        if (buffer.length < colon + 1 + length) return;
        const frame = buffer.subarray(colon + 1, colon + 1 + length).toString('utf8'); buffer = buffer.subarray(colon + 1 + length);
        try {
          const packet = JSON.parse(frame);
          if (Array.isArray(packet)) { const pending = requests.get(packet[1]); if (pending) { requests.delete(packet[1]); clearTimeout(pending.timer); packet[2] ? pending.reject(new Error(JSON.stringify(packet[2]))) : pending.resolve(packet[3]); } }
          else greeting = packet;
        } catch (error) { socket.destroy(error); }
      }
    });
    socket.on('error', (error) => { for (const pending of requests.values()) pending.reject(error); requests.clear(); });
    const command = (name, parameters = {}, timeoutMs = 30000) => new Promise((resolve, reject) => {
      const id = nextId++, packet = Buffer.from(JSON.stringify([0, id, name, parameters]));
      const timer = setTimeout(() => { requests.delete(id); reject(new Error(`Firefox command timed out: ${name}`)); }, timeoutMs);
      requests.set(id, { resolve, reject, timer }); socket.write(Buffer.concat([Buffer.from(`${packet.length}:`), packet]));
    });
    for (let attempt = 0; attempt < 50 && !greeting; attempt++) await sleep(20);
    assert.equal(greeting?.applicationType, 'gecko', `Expected actual Firefox Marionette; got ${JSON.stringify(greeting)}.`);
    const session = await command('WebDriver:NewSession', { capabilities: { alwaysMatch: { acceptInsecureCerts: true } } }, 90000);
    await command('WebDriver:Navigate', { url: `${origin}/renderer` }, 180000);
    const evaluate = async (script, timeoutMs = 30000) => {
      const body = /^\s*return(?:\s|;)/.test(script) ? script : `return (${script});`;
      const result = await command('WebDriver:ExecuteScript', { script: body, args: [] }, timeoutMs);
      return result?.value;
    };
    return {
      profile, browser, socket, command, evaluate, browserVersion: session.capabilities?.browserVersion,
      close: async () => {
        await command('WebDriver:DeleteSession', {}, 5000).catch(() => {}); await cleanup();
      }
    };
  } catch (error) {
    await cleanup();
    const detail = startupOutput.trim();
    throw new Error(`${error instanceof Error ? error.message : String(error)}${detail ? `\nFirefox startup output:\n${detail}` : ''}`);
  }
}

async function waitFor(evaluate, script, description, timeoutMs = 60000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) { const value = await evaluate(script); if (value) return value; await sleep(200); }
  throw new Error(`Timed out waiting for ${description}.`);
}

const setNumber = (label, value) => `(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()===${JSON.stringify(label)});const c=l?.querySelector('input[type=number]');if(!c)throw Error('Missing number '+${JSON.stringify(label)});Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(c,${JSON.stringify(String(value))});c.dispatchEvent(new Event('input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}));return c.value})()`;
const setSelect = (label, value) => `(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()===${JSON.stringify(label)});const c=l?.querySelector('select');if(!c)throw Error('Missing select '+${JSON.stringify(label)});Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(c,${JSON.stringify(String(value))});c.dispatchEvent(new Event('input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}));return c.value})()`;
const setCheckbox = (prefix, checked) => `(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.textContent.trim().startsWith(${JSON.stringify(prefix)}));const c=l?.querySelector('input[type=checkbox]');if(!c)throw Error('Missing checkbox '+${JSON.stringify(prefix)});if(c.checked!==${checked}){c.checked=${checked};c.dispatchEvent(new Event('input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}))}return c.checked})()`;
const setRange = (value) => `(()=>{const c=document.querySelector('input[aria-label="MV brightness"]');if(!c)throw Error('Missing MV brightness range');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(c,${JSON.stringify(String(value))});c.dispatchEvent(new Event('input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}));return c.value})()`;
const setRemote = (url) => `(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()==='Remote MV URL (optional)');const c=l?.querySelector('input[type=url]');if(!c)throw Error('Missing remote MV URL field');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(c,${JSON.stringify(url)});c.dispatchEvent(new Event('input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}));return c.value})()`;

async function renderAt(browser, frame) {
  await waitFor(browser.evaluate, `(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Render frame'));return !!b&&!b.disabled})()`, `frame ${frame} render button`);
  await browser.evaluate(setNumber('Frame', frame));
  const result = await browser.command('WebDriver:ExecuteAsyncScript', { script: `const done=arguments[arguments.length-1],button=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Render frame'));if(!button||button.disabled){done({error:'Render frame is unavailable'});return}let sawBusy=false,finished=false;const timer=setTimeout(()=>finish({error:'Timed out waiting for renderer busy/idle transition'}),60000);const observer=new MutationObserver(()=>{const buttons=[...document.querySelectorAll('button')],busy=buttons.some(x=>x.textContent.includes('Rendering...')),idle=buttons.find(x=>x.textContent.includes('Render frame')&&!x.disabled);if(busy)sawBusy=true;if(sawBusy&&idle)finish({status:document.querySelector('p[aria-live="polite"]')?.innerText??''})});const finish=value=>{if(finished)return;finished=true;clearTimeout(timer);observer.disconnect();done(value)};observer.observe(document.querySelector('main')??document.body,{subtree:true,childList:true,characterData:true,attributes:true});button.click();queueMicrotask(()=>{const current=[...document.querySelectorAll('button')];if(current.some(x=>x.textContent.includes('Rendering...')))sawBusy=true});`, args: [] }, 65000);
  const state = result?.value;
  assert.ok(state?.status?.includes(`Rendered frame ${frame} at`), `Frame ${frame} render did not complete successfully: ${JSON.stringify(state)}`);
}

async function imageSignature(browser) {
  return browser.evaluate(`(()=>{const c=document.querySelector('canvas'),g=c?.getContext('2d');if(!g)throw Error('Rendered preview canvas is unavailable');const d=g.getImageData(0,0,c.width,c.height).data;let red=0,blue=0,bright=0,sum=[0,0,0];for(let i=0;i<d.length;i+=4){const r=d[i],gg=d[i+1],b=d[i+2];sum[0]+=r;sum[1]+=gg;sum[2]+=b;if(r>70&&r>gg*1.6&&r>b*1.6)red++;if(b>70&&b>gg*1.4&&b>r*1.4)blue++;if(r+gg+b>180)bright++}const n=d.length/4;return{width:c.width,height:c.height,red,blue,bright,mean:sum.map(x=>x/n),meanBrightness:sum.reduce((a,b)=>a+b,0)/n}})()`);
}

function rawFrameColor(file, time = 0) {
  const bytes = native('ffmpeg', ['-v', 'error', '-ss', String(time), '-i', file, '-frames:v', '1', '-vf', 'scale=160:90', '-f', 'rawvideo', '-pix_fmt', 'rgb24', 'pipe:1'], 2 * 1024 * 1024);
  const pixels = new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength); let blue = 0, red = 0;
  for (let i = 0; i + 2 < pixels.length; i += 3) { const r = pixels[i], g = pixels[i + 1], b = pixels[i + 2]; if (b > 65 && b > g * 1.35 && b > r * 1.35) blue++; if (r > 65 && r > g * 1.35 && r > b * 1.35) red++; }
  return { width: 160, height: 90, bluePixels: blue, redPixels: red, blueRatio: blue / (160 * 90), redRatio: red / (160 * 90) };
}

function validateArtifact(file, container, frames, seconds, name, expectedFirstColor = 'blue') {
  assert.ok(statSync(file).size > 10000, `${name}: delivered file is unexpectedly small.`);
  const probe = JSON.parse(native('ffprobe', ['-v', 'error', '-count_frames', '-show_streams', '-show_packets', '-show_format', '-of', 'json', file]).toString('utf8'));
  const video = probe.streams.find((stream) => stream.codec_type === 'video');
  const audio = probe.streams.find((stream) => stream.codec_type === 'audio');
  assert.ok(video, `${name}: delivered file has no video track.`);
  assert.equal(Number(video.nb_read_frames), frames, `${name}: frame count mismatch.`);
  assert.ok(Math.abs(Number(probe.format.duration) - seconds) <= 1 / 600, `${name}: range duration mismatch.`);
  assert.ok(audio, `${name}: expected mixed chart audio to be present.`);
  assert.ok(Math.abs(Number(video.start_time ?? 0) - Number(audio.start_time ?? 0)) <= 1 / 48000, `${name}: audio and video start times differ.`);
  for (const stream of [video, audio]) {
    const packets = probe.packets.filter((packet) => packet.stream_index === stream.index);
    for (let index = 1; index < packets.length; index++) assert.ok(Number(packets[index].pts_time) > Number(packets[index - 1].pts_time), `${name}: nonmonotonic ${stream.codec_type} timestamps.`);
  }
  native('ffmpeg', ['-v', 'error', '-i', file, '-map', '0:v:0', '-map', '0:a:0', '-f', 'null', '-']);
  const color = rawFrameColor(file);
  const firstColorMatches = expectedFirstColor === 'blue' ? color.blueRatio > 0.65 && color.redRatio < 0.2 : color.redRatio > 0.65 && color.blueRatio < 0.2;
  assert.ok(firstColorMatches, `${name}: initial video sample does not match expected ${expectedFirstColor} MV color (${JSON.stringify(color)}).`);
  const transitionColor = seconds > 5 ? rawFrameColor(file, 4.25) : undefined;
  if (transitionColor) assert.ok(transitionColor.blueRatio > 0.65 && transitionColor.redRatio < 0.2, `${name}: the MV source did not switch to its known blue sample at chart time 4.25s (${JSON.stringify(transitionColor)}).`);
  if (container === 'mp4') { assert.equal(video.codec_name, 'h264', `${name}: expected H.264.`); assert.equal(audio.codec_name, 'aac', `${name}: expected AAC.`); }
  else { assert.ok(['vp8', 'vp9'].includes(video.codec_name), `${name}: expected VP8/VP9.`); assert.equal(audio.codec_name, 'opus', `${name}: expected Opus.`); }
  return { bytes: statSync(file).size, duration: Number(probe.format.duration), frames: Number(video.nb_read_frames), videoCodec: video.codec_name, audioCodec: audio.codec_name, videoStart: Number(video.start_time ?? 0), audioStart: Number(audio.start_time ?? 0), color, transitionColor, decodedByFfmpeg: true };
}

async function waitForExport(browser, downloadDir, name, timeoutMs = 180000) {
  const started = Date.now(); let final;
  while (Date.now() - started < timeoutMs) {
    await sleep(350);
    final = await browser.evaluate(`(()=>{const e=document.querySelector('[data-export-telemetry]');return{phase:e?.dataset.exportPhase??null,text:e?.innerText??'',error:document.querySelector('[role=alert]')?.innerText??'',status:document.querySelector('p[aria-live="polite"]')?.innerText??''}})()`);
    if (final.phase === 'completed' || final.phase === 'failed' || final.phase === 'cancelled') break;
  }
  assert.equal(final?.phase, 'completed', `${name}: export did not complete: ${JSON.stringify(final)}`);
  await waitFor(browser.evaluate, `document.body.innerText.includes('Saved offline')`, `${name} delivery handoff`);
  const deadline = Date.now() + 20000; let candidate;
  while (Date.now() < deadline) {
    candidate = readdirSync(downloadDir).map((entry) => path.join(downloadDir, entry)).filter((entry) => /\.(?:mp4|webm)$/i.test(entry) && !entry.endsWith('.part') && statSync(entry).isFile()).sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
    if (candidate) break;
    await sleep(200);
  }
  assert.ok(candidate, `${name}: UI completed but Firefox did not deliver a file.`);
  const destination = path.join(artifacts, `${name}-${Date.now()}${path.extname(candidate)}`);
  renameSync(candidate, destination);
  return { final, file: destination, elapsedMs: Date.now() - started };
}

async function playInFirefox(browser, file, contentType, expectedDuration = 2) {
  const playback = createServer((request, response) => {
    if (new URL(request.url, 'http://localhost').pathname === '/video') {
      const size = statSync(file).size, range = request.headers.range;
      response.setHeader('Content-Type', contentType); response.setHeader('Accept-Ranges', 'bytes');
      if (range) { const [, startText, endText] = /bytes=(\d+)-(\d*)/.exec(range) ?? []; const start = Number(startText), end = endText ? Number(endText) : size - 1; response.writeHead(206, { 'Content-Range': `bytes ${start}-${end}/${size}`, 'Content-Length': end - start + 1 }); createReadStream(file, { start, end }).pipe(response); }
      else { response.writeHead(200, { 'Content-Length': size }); createReadStream(file).pipe(response); }
      return;
    }
    const html = '<!doctype html><meta charset="utf-8"><video id="v" muted playsinline preload="auto" src="/video"></video>';
    response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Content-Length': Buffer.byteLength(html) }); response.end(html);
  });
  await new Promise((resolve) => playback.listen(0, '127.0.0.1', resolve));
  try {
    await browser.command('WebDriver:Navigate', { url: `http://127.0.0.1:${playback.address().port}/` });
    const result = await browser.command('WebDriver:ExecuteAsyncScript', { script: `const done=arguments[arguments.length-1],v=document.querySelector('video');const timer=setTimeout(()=>done({error:'Firefox playback timeout'}),20000);const check=async()=>{try{await v.play();const frame=await new Promise(resolve=>v.requestVideoFrameCallback? v.requestVideoFrameCallback((_n,x)=>resolve({mediaTime:x.mediaTime,presentedFrames:x.presentedFrames})):resolve({mediaTime:v.currentTime,presentedFrames:0}));clearTimeout(timer);done({width:v.videoWidth,height:v.videoHeight,duration:v.duration,readyState:v.readyState,frame})}catch(e){clearTimeout(timer);done({error:String(e)})}};if(v.readyState>=1)check();else v.addEventListener('loadedmetadata',check,{once:true});`, args: [] }, 30000);
    const value = result?.value;
    assert.ok(value?.frame && value.width > 0 && value.readyState >= 2 && Math.abs(value.duration - expectedDuration) <= 1 / 600, `Firefox did not decode the delivered ${contentType}: ${JSON.stringify(value)}`);
    return value;
  } finally { playback.closeAllConnections(); playback.close(); }
}

async function main() {
  assert.ok(existsSync(firefoxBinary), `Firefox executable not found at ${firefoxBinary}. Set SONO_FIREFOX to the installed Firefox binary.`);
  assert.ok(existsSync(ffmpeg) && existsSync(ffprobe), `Bundled FFmpeg/FFprobe tools are unavailable under ${ffmpegRoot}.`);
  assert.ok(readFileSync(path.join(fixture, 'Horizon.zip')).byteLength > 0, 'Horizon local test fixture is missing.');
  const mvFile = path.join(artifacts, `mv-color-clock-${Date.now()}.mp4`); createMvFixture(mvFile);
  const vitePort = await port(), downloadDir = mkdtempSync(path.join(artifacts, 'firefox-mv-downloads-'));
  const vite = startVite(vitePort); let browser, mvServer;
  const report = { started: new Date().toISOString(), browser: firefoxBinary, vitePort, mvFixture: mvFile, cases: [] };
  try {
    const origin = `http://127.0.0.1:${vitePort}`;
    await waitFor(async (url) => { try { return (await fetch(url)).ok; } catch { return false; } }, `${origin}/renderer`, 'Vite renderer route', 60000);
    browser = await createFirefox(origin, downloadDir); report.firefoxVersion = browser.browserVersion;
    await waitFor(browser.evaluate, `document.querySelectorAll('input[type=file]').length >= 6`, 'renderer file inputs');
    await browser.evaluate(`(()=>{window.__firefoxUiErrors=[];addEventListener('error',e=>window.__firefoxUiErrors.push({type:'error',message:e.message,filename:e.filename,lineno:e.lineno}));addEventListener('unhandledrejection',e=>window.__firefoxUiErrors.push({type:'unhandledrejection',message:String(e.reason)}));})()`);
    const fileInputs = await browser.command('WebDriver:FindElements', { using: 'css selector', value: 'input[type=file]' });
    const chartFiles = ['Horizon.zip', 'dreamer.json.gz', 'project(1).scp', 'dreamer.mp3'];
    for (let index = 0; index < chartFiles.length; index++) {
      const element = fileInputs[index].ELEMENT ?? fileInputs[index]['element-6066-11e4-a52e-4f735466cecf'];
      await browser.command('WebDriver:ElementSendKeys', { id: element, text: path.join(fixture, chartFiles[index]) });
    }
    await waitFor(browser.evaluate, `(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Export offline'));return !!b&&!b.disabled})()`, 'Horizon chart load', 120000);
    const offset = await browser.evaluate(`(()=>{const m=document.body.innerText.match(/Level music offset:\\s*(-?\\d+(?:\\.\\d+)?) s/);return m?Number(m[1]):0})()`);
    report.chartBgmOffsetSeconds = offset;
    const start = Math.max(4.25 - offset, 0.25), end = start + 2;
    report.selectedRange = { start, end, expectedMvMediaTime: start + offset };
    await browser.evaluate(setNumber('Width', 320)); await browser.evaluate(setNumber('Height', 180));
    const videoElement = fileInputs[4].ELEMENT ?? fileInputs[4]['element-6066-11e4-a52e-4f735466cecf'];
    await browser.command('WebDriver:ElementSendKeys', { id: videoElement, text: mvFile });
    await browser.evaluate(setCheckbox('Use MV as the background layer', true));
    const frame = Math.round(start * 60);
    await renderAt(browser, frame);
    const local100 = await imageSignature(browser);
    await browser.evaluate(setRange(0)); await renderAt(browser, frame); const local0 = await imageSignature(browser);
    await browser.evaluate(setRange(200)); await renderAt(browser, frame); const local200 = await imageSignature(browser);
    assert.ok(local100.blue > local0.blue + 1000, `Brightness 100% did not reveal the selected blue MV; ${JSON.stringify({ local0, local100 })}`);
    assert.ok(local200.meanBrightness > local100.meanBrightness + 10, `Brightness 200% did not increase displayed MV brightness; ${JSON.stringify({ local100, local200 })}`);
    report.cases.push({ name: 'local-preview-brightness', result: { local0, local100, local200 } });

    let mvRequests = 0, mvRangeRequests = 0;
    mvServer = createServer((request, response) => {
      mvRequests++;
      const common = { 'Access-Control-Allow-Origin': '*', 'Access-Control-Allow-Methods': 'GET, HEAD, OPTIONS', 'Access-Control-Allow-Headers': 'Range', 'Access-Control-Expose-Headers': 'Accept-Ranges, Content-Length, Content-Range', 'Accept-Ranges': 'bytes', 'Content-Type': 'video/mp4', 'Cache-Control': 'no-store' };
      if (request.method === 'OPTIONS') { response.writeHead(204, common); response.end(); return; }
      const size = statSync(mvFile).size;
      if (request.method === 'HEAD') { response.writeHead(200, { ...common, 'Content-Length': size }); response.end(); return; }
      const range = request.headers.range;
      if (range) { mvRangeRequests++; const match = /bytes=(\d+)-(\d*)/.exec(range); if (!match) { response.writeHead(416, common); response.end(); return; } const from = Number(match[1]), to = Math.min(match[2] ? Number(match[2]) : size - 1, size - 1); response.writeHead(206, { ...common, 'Content-Range': `bytes ${from}-${to}/${size}`, 'Content-Length': to - from + 1 }); createReadStream(mvFile, { start: from, end: to }).pipe(response); }
      else { response.writeHead(200, { ...common, 'Content-Length': size }); createReadStream(mvFile).pipe(response); }
    });
    await new Promise((resolve) => mvServer.listen(0, '127.0.0.1', resolve));
    const remoteUrl = `http://127.0.0.1:${mvServer.address().port}/mv.mp4`;
    await browser.evaluate(setRemote(remoteUrl)); await browser.evaluate(setRange(100)); await renderAt(browser, frame);
    const remote100 = await imageSignature(browser);
    assert.deepEqual(remote100, local100, 'CORS-enabled remote MV preview differs from the same local video.');
    report.cases.push({ name: 'cors-remote-preview', remoteUrl, requests: mvRequests, rangeRequests: mvRangeRequests, result: remote100 });

    // Verify playback advances the actual renderer frame clock while enabled.
    await browser.evaluate(`(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==='Play');if(!b)throw Error('Play button missing');b.click()})()`);
    const beforeFrame = await browser.evaluate(`Number([...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()==='Frame')?.querySelector('input')?.value)`);
    await waitFor(browser.evaluate, `Number([...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()==='Frame')?.querySelector('input')?.value) > ${frame}`, 'playback to advance the chart frame clock', 10000);
    await browser.evaluate(`(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.trim()==='Pause');b?.click()})()`);
    const afterFrame = await browser.evaluate(`Number([...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()==='Frame')?.querySelector('input')?.value)`);
    assert.ok(afterFrame > frame, `MV preview playback did not advance chart time (${frame} -> ${afterFrame}).`);
    report.cases.push({ name: 'preview-playback-clock', beforeFrame, afterFrame });

    // Restore the actual local File for the direct WebM export; the subsequent
    // MP4 case deliberately keeps the independent CORS URL instead.
    const currentInputs = await browser.command('WebDriver:FindElements', { using: 'css selector', value: 'input[type=file]' });
    const currentMvInput = currentInputs[4].ELEMENT ?? currentInputs[4]['element-6066-11e4-a52e-4f735466cecf'];
    await browser.evaluate(`(()=>{const e=document.querySelectorAll('input[type=file]')[4];e.value='';e.dispatchEvent(new Event('change',{bubbles:true}));})()`);
    await browser.command('WebDriver:ElementSendKeys', { id: currentMvInput, text: mvFile });
    await waitFor(browser.evaluate, `document.body.innerText.includes(${JSON.stringify(path.basename(mvFile))})`, 'local MV selected again');
    await renderAt(browser, frame);

    await browser.evaluate(setNumber('Frame rate', 60));
    await browser.evaluate(setSelect('Video bitrate', 2000000));
    await browser.evaluate(setSelect('Audio bitrate', 128000));
    await browser.evaluate(setSelect('Encoder preference', 'no-preference'));
    await browser.evaluate(setCheckbox('Include audio', true));
    await browser.evaluate(setNumber('Start (seconds)', start)); await browser.evaluate(setNumber('End (seconds)', end));
    await browser.evaluate(setSelect('Container', 'webm'));
    await browser.evaluate(setSelect('Encoding path', 'direct'));
    await browser.evaluate(setSelect('Rendering backend', 'cpu'));
    await browser.evaluate(`(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Export offline'));if(!b||b.disabled)throw Error('WebM export unavailable');b.click()})()`);
    const webmResult = await waitForExport(browser, downloadDir, 'firefox-mv-direct-webm');
    const webmArtifact = validateArtifact(webmResult.file, 'webm', 120, 2, 'Firefox direct WebM MV export');
    report.cases.push({ name: 'local-mv-direct-webm-download', elapsedMs: webmResult.elapsedMs, final: webmResult.final, artifact: webmArtifact });

    // Export through a second, independent worker, sourcing the MV by a remote
    // URL to prove the network asset stays CORS-readable in the export path.
    await browser.evaluate(setRemote(remoteUrl));
    await renderAt(browser, frame + 1);
    const remoteExportRequestStart = mvRequests, remoteExportRangeStart = mvRangeRequests;
    await browser.evaluate(setSelect('Container', 'mp4'));
    await browser.evaluate(setSelect('Encoding path', 'ffmpeg-audio'));
    await browser.evaluate(setSelect('FFmpeg input ceiling', 128));
    await browser.evaluate(`(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Export offline'));if(!b||b.disabled)throw Error('MP4 export unavailable');b.click()})()`);
    const mp4Result = await waitForExport(browser, downloadDir, 'firefox-mv-remote-aac-mp4');
    const mp4Artifact = validateArtifact(mp4Result.file, 'mp4', 120, 2, 'Firefox remote MV H.264/AAC export');
    report.workerErrors = await browser.evaluate('window.__firefoxUiErrors ?? []').catch(() => []);
    assert.deepEqual(report.workerErrors, [], `Firefox reported page errors: ${JSON.stringify(report.workerErrors)}`);
    report.cases.push({ name: 'cors-remote-mv-ffmpeg-aac-mp4-download', elapsedMs: mp4Result.elapsedMs, final: mp4Result.final, artifact: mp4Artifact, remoteRequests: mvRequests - remoteExportRequestStart, remoteRangeRequests: mvRangeRequests - remoteExportRangeStart });

    // Long source and full-chart export exercise hundreds of seconds of MV
    // timestamp lookup without retaining decoded frame sequences.
    const longMvFile = path.join(artifacts, `mv-full-chart-${Date.now()}.mp4`);
    createLongMvFixture(longMvFile);
    const longMvInputs = await browser.command('WebDriver:FindElements', { using: 'css selector', value: 'input[type=file]' });
    const longMvInput = longMvInputs[4].ELEMENT ?? longMvInputs[4]['element-6066-11e4-a52e-4f735466cecf'];
    await browser.evaluate(setRemote(''));
    await waitFor(browser.evaluate, `(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Render frame'));return !!b&&!b.disabled})()`, 'preview renderer idle before selecting long MV');
    await browser.command('WebDriver:ElementSendKeys', { id: longMvInput, text: longMvFile });
    await waitFor(browser.evaluate, `document.body.innerText.includes(${JSON.stringify(path.basename(longMvFile))})`, 'long MV selected in the Svelte renderer');
    await renderAt(browser, frame + 2);
    await browser.evaluate(setSelect('Container', 'webm'));
    await browser.evaluate(setSelect('Encoding path', 'direct'));
    await browser.evaluate(setCheckbox('Export Entire Chart', true));
    await browser.evaluate(setSelect('Video bitrate', 2000000));
    await browser.evaluate(setSelect('Audio bitrate', 128000));
    await browser.evaluate(setSelect('Rendering backend', 'cpu'));
    await browser.evaluate(`(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Export offline'));if(!b||b.disabled)throw Error('Full-chart MV export unavailable');b.click()})()`);
    const fullResult = await waitForExport(browser, downloadDir, 'firefox-mv-full-chart-webm', 600000);
    const fullRange = /Saved offline WebM:\s*(\d+) frames,\s*([\d.]+) seconds/.exec(fullResult.final.status);
    assert.ok(fullRange, `Could not read full-chart frame count and duration from UI: ${fullResult.final.status}`);
    const fullFrames = Number(fullRange[1]), fullDuration = Number(fullRange[2]);
    assert.ok(fullFrames > 7000 && fullDuration > 120, `The full-chart case did not cover Horizon's complete schedule: ${fullFrames} frames, ${fullDuration}s.`);
    const fullArtifact = validateArtifact(fullResult.file, 'webm', fullFrames, fullDuration, 'Firefox full-chart long-MV WebM export', 'red');
    report.cases.push({ name: 'local-long-mv-full-chart-webm-download', elapsedMs: fullResult.elapsedMs, fullFrames, fullDuration, final: fullResult.final, artifact: fullArtifact, mvSourceBytes: statSync(longMvFile).size });

    report.cases.find((entry) => entry.name === 'local-mv-direct-webm-download').playback = await playInFirefox(browser, webmResult.file, 'video/webm');
    report.cases.find((entry) => entry.name === 'cors-remote-mv-ffmpeg-aac-mp4-download').playback = await playInFirefox(browser, mp4Result.file, 'video/mp4');
    report.cases.find((entry) => entry.name === 'local-long-mv-full-chart-webm-download').playback = await playInFirefox(browser, fullResult.file, 'video/webm', fullDuration);
  } catch (error) {
    report.error = String(error?.stack ?? error);
    throw error;
  } finally {
    if (browser) await browser.close();
    if (mvServer) { mvServer.closeAllConnections(); mvServer.close(); }
    stop(vite.child);
    report.viteLog = vite.output();
    const reportPath = path.join(artifacts, 'firefox-mv-export-report.json');
    writeFileSync(reportPath, JSON.stringify(report, null, 2));
  }
  const reportPath = path.join(artifacts, 'firefox-mv-export-report.json');
  writeFileSync(reportPath, JSON.stringify(report, null, 2));
  console.log(JSON.stringify({ report: reportPath, firefoxVersion: report.firefoxVersion, selectedRange: report.selectedRange, cases: report.cases.map((entry) => ({ name: entry.name, elapsedMs: entry.elapsedMs, frames: entry.artifact?.frames, codecs: entry.artifact ? `${entry.artifact.videoCodec}/${entry.artifact.audioCodec}` : undefined })) }, null, 2));
}

await main();
