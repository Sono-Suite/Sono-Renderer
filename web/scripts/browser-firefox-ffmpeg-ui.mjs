// Real-Firefox regression: exercise the Svelte route, native download, and MP4 decode.
// Usage: node scripts/browser-firefox-ffmpeg-ui.mjs [dev|preview|both]
// Optional env: SONO_BENCH_WIDTH/HEIGHT/FPS, SONO_BENCH_MV_PATH, SONO_FIXTURE_ROOT,
// SONO_E2E_SHORT_ONLY=1 (WebM + FFmpeg MP4 1-second cases), SONO_FFMPEG_BIN_DIR.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { spawn, spawnSync } from 'node:child_process';
import { createServer } from 'node:http';
import { createReadStream, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync, existsSync } from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';

const root = fileURLToPath(new URL('../', import.meta.url));
const artifacts = path.join(root, 'artifacts');
const target = path.join(root, 'target');
const fixture = path.resolve(process.env.SONO_FIXTURE_ROOT ?? path.resolve(root, '../TestingSuite/Horizon'));
const exportWidth = process.env.SONO_BENCH_WIDTH === undefined ? undefined : Number(process.env.SONO_BENCH_WIDTH);
const exportHeight = process.env.SONO_BENCH_HEIGHT === undefined ? undefined : Number(process.env.SONO_BENCH_HEIGHT);
const exportFps = process.env.SONO_BENCH_FPS === undefined ? undefined : Number(process.env.SONO_BENCH_FPS);
const outputWidth = exportWidth ?? 960, outputHeight = exportHeight ?? 540, outputFps = exportFps ?? 60;
const configuredMv = process.env.SONO_BENCH_MV_PATH;
const mvFixture = configuredMv ? path.resolve(root, '..', configuredMv) : undefined;
const testingSuite = path.resolve(root, '../TestingSuite');
if (![exportWidth, exportHeight, exportFps].filter((value) => value !== undefined).every((value) => Number.isInteger(value) && value > 0)) throw new Error('Configured export width, height, and FPS must be positive integers.');
if (outputWidth > 4096 || outputHeight > 4096 || outputWidth * outputHeight > 16_777_216 || outputFps > 240) throw new Error('Configured export dimensions or FPS exceed renderer limits.');
if (mvFixture && ((!mvFixture.startsWith(`${testingSuite}${path.sep}`) && !mvFixture.startsWith(`${artifacts}${path.sep}`)) || !existsSync(mvFixture))) throw new Error('Configured MV must exist under TestingSuite or web/artifacts.');
const viteCli = path.join(root, 'node_modules/vite/bin/vite.js');
const firefoxBinary = process.env.SONO_FIREFOX ?? 'C:\\Program Files\\Mozilla Firefox\\firefox.exe';
const ffmpegBin = process.env.SONO_FFMPEG_BIN_DIR ? path.resolve(process.env.SONO_FFMPEG_BIN_DIR) : path.resolve(root, '../dependencies/ffmpeg/8.1');
const requestedMode = process.argv[2] ?? 'both';
assert.ok(['dev', 'preview', 'both'].includes(requestedMode), 'Expected dev, preview, or both.');
mkdirSync(artifacts, { recursive: true }); mkdirSync(target, { recursive: true });

const sleep = (ms) => delay(ms);
const quoteForUserPref = (value) => JSON.stringify(value);
const runNative = (name, args, maxBuffer = 64 * 1024 * 1024) => {
  const result = spawnSync(path.join(ffmpegBin, `${name}.exe`), args, { cwd: root, windowsHide: true, maxBuffer, env: { ...process.env, TEMP: target, TMP: target } });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${name} failed (${result.status}): ${result.stderr.toString('utf8').slice(-3000)}`);
  return result.stdout;
};

async function startServer(mode) {
  const port = mode === 'dev' ? 5173 : Number(process.env.SONO_PREVIEW_PORT ?? 4180);
  const args = mode === 'dev'
    ? [viteCli, '--host', '127.0.0.1', '--clearScreen', 'false']
    : [viteCli, 'preview', '--host', '127.0.0.1', '--port', String(port), '--strictPort'];
  const server = spawn(process.execPath, args, { cwd: root, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, CARGO_TARGET_DIR: path.join(target, 'cargo'), HOST: '127.0.0.1' } });
  let output = '';
  server.stdout.on('data', (chunk) => { output += chunk.toString(); });
  server.stderr.on('data', (chunk) => { output += chunk.toString(); });
  const origin = `http://127.0.0.1:${port}`;
  for (let attempt = 0; attempt < 240; attempt++) {
    if (server.exitCode !== null) throw new Error(`${mode} server exited early: ${output}`);
    try { const response = await fetch(`${origin}/renderer`); if (response.ok) return { server, origin, readOutput: () => output }; } catch {}
    await sleep(250);
  }
  stopProcessTree(server);
  throw new Error(`${mode} server did not become ready: ${output}`);
}

function stopProcessTree(child) {
  if (process.platform === 'win32' && child.pid) {
    spawnSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' });
  } else child.kill('SIGTERM');
}

async function createFirefox(origin, mode) {
  const profile = mkdtempSync(path.join(target, `firefox-ui-${mode}-`));
  const downloadDir = mkdtempSync(path.join(artifacts, `firefox-ui-${mode}-downloads-`));
  const prefs = [
    'user_pref("browser.download.folderList", 2);',
    `user_pref("browser.download.dir", ${quoteForUserPref(downloadDir)});`,
    'user_pref("browser.download.useDownloadDir", true);',
    'user_pref("browser.download.alwaysOpenPanel", false);',
    'user_pref("browser.download.manager.showWhenStarting", false);',
    'user_pref("browser.helperApps.neverAsk.saveToDisk", "video/mp4,application/mp4,application/octet-stream,video/webm");',
    'user_pref("media.autoplay.default", 0);',
    'user_pref("browser.shell.checkDefaultBrowser", false);',
    'user_pref("datareporting.healthreport.uploadEnabled", false);'
  ].join('\n');
  writeFileSync(path.join(profile, 'user.js'), prefs);
  const browser = spawn(firefoxBinary, ['-headless', '-no-remote', '-profile', profile, '--marionette', origin + '/renderer'], { stdio: 'ignore', windowsHide: true, env: { ...process.env, MOZ_CRASHREPORTER_DISABLE: '1', MOZ_CRASHREPORTER_NO_REPORT: '1', TEMP: profile, TMP: profile, LOCALAPPDATA: profile } });
  let socket;
  const portFile = path.join(profile, 'MarionetteActivePort');
  for (let attempt = 0; attempt < 240; attempt++) {
    if (browser.exitCode !== null) throw new Error(`Firefox exited before Marionette started (${browser.exitCode}).`);
    try {
      const port = Number(readFileSync(portFile, 'utf8').trim());
      socket = net.connect(port, '127.0.0.1');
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
      const colon = buffer.indexOf(0x3a);
      if (colon < 0) return;
      const length = Number(buffer.subarray(0, colon).toString('ascii'));
      if (!Number.isSafeInteger(length) || length < 0) { socket.destroy(new Error('Invalid Marionette length prefix.')); return; }
      if (buffer.length < colon + 1 + length) return;
      const frame = buffer.subarray(colon + 1, colon + 1 + length).toString('utf8');
      buffer = buffer.subarray(colon + 1 + length);
      try {
        const packet = JSON.parse(frame);
        if (Array.isArray(packet)) {
          const pending = requests.get(packet[1]);
          if (pending) { requests.delete(packet[1]); clearTimeout(pending.timer); packet[2] ? pending.reject(new Error(JSON.stringify(packet[2]))) : pending.resolve(packet[3]); }
        } else greeting = packet;
      } catch (error) { socket.destroy(error); }
    }
  });
  socket.on('error', (error) => { for (const pending of requests.values()) pending.reject(error); requests.clear(); });
  const command = (name, parameters = {}, timeoutMs = 30000) => new Promise((resolve, reject) => {
    const id = nextId++;
    const packet = Buffer.from(JSON.stringify([0, id, name, parameters]));
    const timer = setTimeout(() => { requests.delete(id); reject(new Error(`Firefox command timed out: ${name}`)); }, timeoutMs);
    requests.set(id, { resolve, reject, timer });
    socket.write(Buffer.concat([Buffer.from(`${packet.length}:`), packet]));
  });
  for (let attempt = 0; attempt < 50 && !greeting; attempt++) await sleep(20);
  if (greeting?.applicationType !== 'gecko') throw new Error(`Unexpected Firefox Marionette greeting: ${JSON.stringify(greeting)}`);
  const session = await command('WebDriver:NewSession', { capabilities: { alwaysMatch: { acceptInsecureCerts: true } } });
  await command('WebDriver:Navigate', { url: origin + '/renderer' }, 180000);
  const evaluate = async (script, timeoutMs = 30000) => {
    const body = /^\s*return(?:\s|;)/.test(script) ? script : `return (${script});`;
    const result = await command('WebDriver:ExecuteScript', { script: body, args: [] }, timeoutMs);
    return result?.value;
  };
  return {
    profile, downloadDir, browser, socket, command, evaluate,
    browserVersion: session.capabilities?.browserVersion,
    close: async () => {
      await command('WebDriver:DeleteSession', {}, 5000).catch(() => {});
      socket.destroy(); stopProcessTree(browser);
      await Promise.race([new Promise((resolve) => browser.once('close', resolve)), sleep(5000)]);
      const absoluteTarget = path.resolve(target) + path.sep;
      const absoluteProfile = path.resolve(profile);
      if (!absoluteProfile.startsWith(absoluteTarget)) throw new Error(`Refusing to remove Firefox profile outside web/target: ${absoluteProfile}`);
      try { rmSync(absoluteProfile, { recursive: true, force: true, maxRetries: 40, retryDelay: 250 }); } catch (error) { console.warn(`[cleanup] warning: could not remove ${absoluteProfile} (${error.code ?? error.message}); the check result is unchanged.`); }
    }
  };
}

async function waitFor(evaluate, script, description, timeoutMs = 30000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const value = await evaluate(script);
    if (value) return value;
    await sleep(250);
  }
  throw new Error(`Timed out waiting for ${description}.`);
}

function setSelect(label, value) {
  return `(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()===${JSON.stringify(label)});const c=l?.querySelector('select');if(!c)throw Error('Missing select '+${JSON.stringify(label)});Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(c,${JSON.stringify(String(value))});c.dispatchEvent(new Event('input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}));return c.value})()`;
}
function setInput(label, value) {
  return `(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()===${JSON.stringify(label)});const c=l?.querySelector('input[type=number]');if(!c)throw Error('Missing number input '+${JSON.stringify(label)});Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(c,${JSON.stringify(String(value))});c.dispatchEvent(new Event('input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}));return c.value})()`;
}
function setCheckbox(labelPrefix, checked) {
  return `(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.textContent.trim().startsWith(${JSON.stringify(labelPrefix)}));const c=l?.querySelector('input[type=checkbox]');if(!c)throw Error('Missing checkbox '+${JSON.stringify(labelPrefix)});if(c.checked!==${checked}){c.checked=${checked};c.dispatchEvent(new Event('input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}))}return c.checked})()`;
}

async function loadHorizonFiles(browser) {
  const inputs = await browser.command('WebDriver:FindElements', { using: 'css selector', value: 'input[type=file]' });
  assert.ok(inputs.length >= 4, `Expected chart, engine, resources, and audio inputs; found ${inputs.length}.`);
  const files = ['Horizon.zip', 'dreamer.json.gz', 'project(1).scp', 'dreamer.mp3'];
  for (let index = 0; index < files.length; index++) {
    const element = inputs[index].ELEMENT ?? inputs[index]['element-6066-11e4-a52e-4f735466cecf'];
    await browser.command('WebDriver:ElementSendKeys', { id: element, text: path.join(fixture, files[index]) });
  }
  if (mvFixture) {
    assert.ok(inputs.length >= 5, `Expected a fifth local MV input; found ${inputs.length}.`);
    const element = inputs[4].ELEMENT ?? inputs[4]['element-6066-11e4-a52e-4f735466cecf'];
    await browser.command('WebDriver:ElementSendKeys', { id: element, text: mvFixture });
  }
  await waitFor(browser.evaluate, `(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Export offline'));return !!b&&!b.disabled})()`, 'local Horizon files to parse in the actual renderer UI', 120000);
  await browser.evaluate(`(()=>{window.__firefoxUiErrors=[];addEventListener('error',e=>window.__firefoxUiErrors.push({type:'error',message:e.message,filename:e.filename,lineno:e.lineno}));addEventListener('unhandledrejection',e=>window.__firefoxUiErrors.push({type:'unhandledrejection',message:String(e.reason)}));})()`);
}

async function configure(browser, spec) {
  if (exportWidth !== undefined) await browser.evaluate(setInput('Width', outputWidth));
  if (exportHeight !== undefined) await browser.evaluate(setInput('Height', outputHeight));
  if (exportFps !== undefined) await browser.evaluate(setInput('Frame rate', outputFps));
  await browser.evaluate(setSelect('Container', spec.container));
  await browser.evaluate(setSelect('Encoding path', spec.pipeline));
  await browser.evaluate(setSelect('Encoder preference', 'no-preference'));
  await browser.evaluate(setInput('Start (seconds)', 0));
  await browser.evaluate(setInput('End (seconds)', spec.seconds));
  if (spec.pipeline === 'ffmpeg-audio') {
    await browser.evaluate(setSelect('Video bitrate', 24000000));
    await browser.evaluate(setSelect('Audio bitrate', 192000));
  }
  await browser.evaluate(setCheckbox('Include audio', true));
  if (mvFixture) {
    await browser.evaluate(setCheckbox('Use MV as the background layer', true));
    await waitFor(browser.evaluate, `(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Export offline'));return !!b&&!b.disabled})()`, 'MV preview to finish loading', 120000);
  }
  await browser.evaluate(setSelect('Rendering backend', 'cpu'));
}

async function snapshot(browser) {
  return browser.evaluate(`(()=>{const e=document.querySelector('[data-export-telemetry]');const text=e?.innerText??'';const p=text.match(/Rendered frames:\\s*(\\d+)\\/(\\d+)/);return{phase:e?.dataset.exportPhase??null,text,frames:p?Number(p[1]):0,totalFrames:p?Number(p[2]):0,status:document.querySelector('[role=status]')?.innerText??'',pageStatus:document.body.innerText.match(/Saved offline[^\\n]*/)?.[0]??'',error:document.querySelector('[role=alert]')?.innerText??'',errors:window.__firefoxUiErrors??[],workerUrl:e?.querySelector('p.break-all')?.textContent??'',initTrace:Array.from(e?.querySelectorAll('details ol li')??[]).map(x=>x.textContent),resources:performance.getEntriesByType('resource').filter(x=>/ffmpeg|worker|\\.wasm(?:$|[?#])/i.test(x.name)).map(x=>({url:x.name,initiatorType:x.initiatorType,startTime:x.startTime,duration:x.duration,transferSize:x.transferSize,responseStatus:x.responseStatus}))}})()`);
}

async function validateVideo(file, expectedFrames, expectedDuration, label) {
  assert.ok(existsSync(file), `${label}: Firefox did not download an MP4.`);
  const bytes = statSync(file).size;
  assert.ok(bytes > 10000, `${label}: downloaded MP4 is unexpectedly small (${bytes} bytes).`);
  const probe = JSON.parse(runNative('ffprobe', ['-v','error','-count_frames','-show_streams','-show_packets','-show_format','-of','json',file]).toString('utf8'));
  const video = probe.streams.find((stream) => stream.codec_type === 'video');
  const audio = probe.streams.find((stream) => stream.codec_type === 'audio');
  assert.equal(video?.codec_name, 'h264', `${label}: expected H.264 video.`);
  assert.equal(audio?.codec_name, 'aac', `${label}: expected AAC audio.`);
  assert.equal(Number(video.width), outputWidth, `${label}: expected ${outputWidth} pixel video width.`);
  assert.equal(Number(video.height), outputHeight, `${label}: expected ${outputHeight} pixel video height.`);
  assert.equal(Number(video.nb_read_frames), expectedFrames, `${label}: expected ${expectedFrames} decoded video frames.`);
  assert.ok(Math.abs(Number(probe.format.duration) - expectedDuration) <= 1 / 600, `${label}: container duration differs from selected range.`);
  assert.ok(Math.abs(Number(video.start_time ?? 0) - Number(audio.start_time ?? 0)) <= 1 / 48000, `${label}: video and audio presentation starts are misaligned.`);
  assert.ok(Math.abs(Number(video.duration) - Number(audio.duration)) <= 1 / 48000, `${label}: video and audio presentation durations are misaligned.`);
  for (const stream of [video, audio]) {
    const packets = probe.packets.filter((packet) => packet.stream_index === stream.index);
    for (let index = 1; index < packets.length; index++) assert.ok(Number(packets[index].pts_time) > Number(packets[index - 1].pts_time), `${label}: non-monotonic ${stream.codec_type} packet timestamps.`);
  }
  runNative('ffmpeg', ['-v','error','-i',file,'-map','0:v:0','-map','0:a:0','-f','null','-']);
  return { file, bytes, duration: Number(probe.format.duration), frames: Number(video.nb_read_frames), width: Number(video.width), height: Number(video.height), videoCodec: video.codec_name, audioCodec: audio.codec_name, videoStart: Number(video.start_time ?? 0), audioStart: Number(audio.start_time ?? 0), videoDuration: Number(video.duration), audioDuration: Number(audio.duration), decodedByFfmpeg: true };
}

async function validateWebm(file, expectedFrames, expectedDuration, label) {
  assert.ok(existsSync(file), `${label}: Firefox did not download a WebM.`);
  const bytes = statSync(file).size;
  const probe = JSON.parse(runNative('ffprobe', ['-v','error','-count_frames','-show_streams','-show_format','-of','json',file]).toString('utf8'));
  const video = probe.streams.find((stream) => stream.codec_type === 'video');
  const audio = probe.streams.find((stream) => stream.codec_type === 'audio');
  assert.equal(Number(video.width), outputWidth, `${label}: expected ${outputWidth} pixel video width.`);
  assert.equal(Number(video.height), outputHeight, `${label}: expected ${outputHeight} pixel video height.`);
  assert.ok(['vp8','vp9'].includes(video?.codec_name), `${label}: default path did not produce VP8/VP9.`);
  assert.equal(audio?.codec_name, 'opus', `${label}: default path did not produce Opus audio.`);
  assert.equal(Number(video.nb_read_frames), expectedFrames, `${label}: incorrect default-path frame count.`);
  assert.ok(Math.abs(Number(probe.format.duration) - expectedDuration) <= 1 / 600, `${label}: default WebM duration mismatch.`);
  runNative('ffmpeg', ['-v','error','-i',file,'-map','0:v:0','-map','0:a:0','-f','null','-']);
  return { file, bytes, duration: Number(probe.format.duration), frames: Number(video.nb_read_frames), width: Number(video.width), height: Number(video.height), videoCodec: video.codec_name, audioCodec: audio.codec_name, decodedByFfmpeg: true };
}

async function browserPlayback(browser, file) {
  const playbackServer = createServer((request, response) => {
    if (new URL(request.url, 'http://localhost').pathname === '/video.mp4') {
      const size = statSync(file).size;
      response.writeHead(200, { 'Content-Type': 'video/mp4', 'Content-Length': size, 'Accept-Ranges': 'bytes', 'Cache-Control': 'no-store' });
      createReadStream(file).pipe(response);
      return;
    }
    const html = '<!doctype html><meta charset="utf-8"><video id="v" muted playsinline preload="auto" src="/video.mp4"></video>';
    response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Content-Length': Buffer.byteLength(html), 'Cache-Control': 'no-store' });
    response.end(html);
  });
  await new Promise((resolve) => playbackServer.listen(0, '127.0.0.1', resolve));
  try {
    await browser.command('WebDriver:Navigate', { url: `http://127.0.0.1:${playbackServer.address().port}/` }, 30000);
    const result = await browser.command('WebDriver:ExecuteAsyncScript', {
    script: `const done=arguments[arguments.length-1];const v=document.querySelector('video');let finished=false;const fail=e=>{if(finished)return;finished=true;clearTimeout(timer);done({error:String(e?.message??e),code:v.error?.code})};const timer=setTimeout(()=>fail(new Error('Firefox video playback timed out')),20000);v.addEventListener('error',()=>fail(new Error('Firefox rejected MP4: '+(v.error?.code??'unknown'))),{once:true});const inspect=async()=>{try{await v.play();const frame=await new Promise(resolve=>{if(!v.requestVideoFrameCallback)return resolve({mediaTime:v.currentTime,decoded:v.readyState>=2});v.requestVideoFrameCallback((_now,info)=>resolve({mediaTime:info.mediaTime,presentedFrames:info.presentedFrames}))});if(finished)return;finished=true;clearTimeout(timer);done({width:v.videoWidth,height:v.videoHeight,duration:v.duration,readyState:v.readyState,frame})}catch(e){fail(e)}};if(v.readyState>=1)inspect();else v.addEventListener('loadedmetadata',inspect,{once:true});`,
    args: []
    }, 30000);
    return result?.value;
  } finally { playbackServer.closeAllConnections(); playbackServer.close(); }
}

async function exportCase(browser, spec, report) {
  console.log(`Starting Firefox Svelte UI case: ${spec.name}`);
  await configure(browser, spec);
  const before = new Set(readdirSync(browser.downloadDir));
  await browser.evaluate(`(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Export offline'));if(!b||b.disabled)throw Error('Export button unavailable');b.click()})()`);
  const started = Date.now(), snapshots = [], timeoutMs = spec.timeoutMs ?? 180000;
  let lastKey = '';
  while (Date.now() - started < timeoutMs) {
    await sleep(500);
    const state = await snapshot(browser);
    if (state) {
      const key = `${state.phase}|${state.frames}|${state.totalFrames}|${state.text.match(/FFmpeg:[^\\n]*/)?.[0] ?? ''}|${state.error}`;
      if (key !== lastKey) { snapshots.push({ elapsedMs: Date.now() - started, ...state }); lastKey = key; }
      if (state.phase === 'completed' || state.phase === 'failed' || state.phase === 'cancelled') {
        report.cases.push({ name: spec.name, config: spec, elapsedMs: Date.now() - started, final: state, snapshots });
        if (state.phase !== 'completed') return report.cases.at(-1);
        break;
      }
    }
  }
  const result = report.cases.at(-1);
  if (!result || result.name !== spec.name) {
    const state = await snapshot(browser).catch((error) => ({ error: String(error) }));
    const timedOut = { name: spec.name, config: spec, elapsedMs: Date.now() - started, timedOut: true, final: state, snapshots };
    report.cases.push(timedOut);
    await browser.evaluate(`(()=>document.querySelector('button')&&[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Cancel export'))?.click())()`).catch(() => {});
    return timedOut;
  }
  const downloadStarted = Date.now(); let candidates = [];
  while (Date.now() - downloadStarted < 30000) {
    candidates = readdirSync(browser.downloadDir).filter((name) => !before.has(name) && /\.(?:mp4|webm)$/i.test(name) && !/\.part$/i.test(name));
    if (candidates.length) { await sleep(300); if (!candidates.some((name) => existsSync(path.join(browser.downloadDir, `${name}.part`)))) break; }
    await sleep(250);
  }
  const file = candidates.length ? path.join(browser.downloadDir, candidates.sort((a,b)=>statSync(path.join(browser.downloadDir,b)).mtimeMs-statSync(path.join(browser.downloadDir,a)).mtimeMs)[0]) : undefined;
  if (file) result.artifact = spec.container === 'mp4' ? await validateVideo(file, Math.round(spec.seconds * outputFps), spec.seconds, spec.name) : await validateWebm(file, Math.round(spec.seconds * outputFps), spec.seconds, spec.name);
  else result.downloadMissing = true;
  if (spec.pipeline === 'ffmpeg-audio' && result.artifact) {
    const trace = result.final.initTrace ?? [];
    for (const stage of ['core-js-head-response', 'wasm-head-response', 'worker-created', 'ffmpeg-worker-script-started', 'ffmpeg-core-js-import-started', 'core-js-import-complete', 'wasm-fetch-start', 'wasm-fetch-response', 'wasm-compilation-started', 'ffmpeg-core-ready']) {
      assert.ok(trace.some((entry) => entry.includes(stage)), `${spec.name}: missing Firefox FFmpeg initialization stage ${stage}. Trace: ${trace.join(' | ')}`);
    }
    assert.ok(result.final.workerUrl.includes('ffmpeg-loader.worker'), `${spec.name}: the configured FFmpeg worker URL was not recorded.`);
  }
  return result;
}

async function runMode(mode) {
  const started = new Date().toISOString();
  const logPath = path.join(artifacts, `firefox-ui-vite-${mode}.log`);
  const { server, origin, readOutput } = await startServer(mode);
  let browser, report = { mode, started, origin, firefox: firefoxBinary, firefoxVersion: null, environment: { userAgent: null, platform: process.platform, width: outputWidth, height: outputHeight, fps: outputFps, mvFixture: mvFixture ?? null, mvSha256: mvFixture ? createHash('sha256').update(readFileSync(mvFixture)).digest('hex') : null }, cases: [], serverLog: logPath };
  try {
    browser = await createFirefox(origin, mode); report.firefoxVersion = browser.browserVersion;
    await waitFor(browser.evaluate, `document.querySelectorAll('input[type=file]').length>=4`, 'Svelte renderer route and file inputs', 120000);
    report.environment.userAgent = await browser.evaluate('return navigator.userAgent');
    await loadHorizonFiles(browser);
    const fullCases = [
      { name: `${mode}-default-webm-1s`, container: 'webm', pipeline: 'direct', seconds: 1, timeoutMs: 60000 },
      { name: `${mode}-ffmpeg-aac-1s`, container: 'mp4', pipeline: 'ffmpeg-audio', seconds: 1, timeoutMs: 90000 },
      { name: `${mode}-ffmpeg-aac-10s-24mbps`, container: 'mp4', pipeline: 'ffmpeg-audio', seconds: 10, timeoutMs: mode === 'dev' ? 180000 : ((exportWidth !== undefined || exportHeight !== undefined) ? 300000 : 90000) }
    ];
    const cases = process.env.SONO_E2E_SHORT_ONLY === '1' ? fullCases.slice(0, 2) : fullCases;
    for (const spec of cases) {
      const result = await exportCase(browser, spec, report);
      writeFileSync(path.join(artifacts, `firefox-ui-${mode}-report.json`), JSON.stringify(report, null, 2));
      if (spec.pipeline === 'ffmpeg-audio' && (result.final?.phase !== 'completed' || !result.artifact)) continue;
    }
    const mp4 = [...report.cases].reverse().find((item) => item.artifact && item.artifact.audioCodec === 'aac');
    if (mp4) report.firefoxPlayback = await browserPlayback(browser, mp4.artifact.file);
    report.viteResourceTrace = (await browser.evaluate(`performance.getEntriesByType('resource').filter(x=>/ffmpeg|worker|\\.wasm(?:$|[?#])/i.test(x.name)).map(x=>({url:x.name,initiatorType:x.initiatorType,startTime:x.startTime,duration:x.duration,transferSize:x.transferSize,responseStatus:x.responseStatus}))`)) ?? [];
  } catch (error) {
    report.error = String(error?.stack ?? error);
  } finally {
    if (browser) await browser.close();
    stopProcessTree(server);
    await Promise.race([new Promise((resolve) => server.once('close', resolve)), sleep(3000)]);
    writeFileSync(logPath, readOutput());
    writeFileSync(path.join(artifacts, `firefox-ui-${mode}-report.json`), JSON.stringify(report, null, 2));
  }
  console.log(JSON.stringify({ mode, firefoxVersion: report.firefoxVersion, error: report.error, cases: report.cases.map((item) => ({ name: item.name, phase: item.final?.phase, frames: item.final?.frames, totalFrames: item.final?.totalFrames, elapsedMs: item.elapsedMs, artifact: item.artifact?.file, downloadMissing: item.downloadMissing, timedOut: item.timedOut, ffmpeg: item.final?.text?.match(/FFmpeg:[^\\n]*/)?.[0] })), playback: report.firefoxPlayback, viteLog: logPath }, null, 2));
  return report;
}

const modes = requestedMode === 'both' ? ['dev', 'preview'] : [requestedMode];
const reports = [];
for (const mode of modes) reports.push(await runMode(mode));
const failed = reports.some((report) => report.error || report.cases.some((item) => item.final?.phase !== 'completed' || (item.config.pipeline === 'ffmpeg-audio' && !item.artifact)) || (report.cases.some((item) => item.config.container === 'mp4' && item.final?.phase === 'completed') && !report.firefoxPlayback?.frame));
if (failed) process.exitCode = 1;
