import { spawn, spawnSync } from 'node:child_process';
import { removeTempDirectory } from './browser-cleanup.mjs';
import { createServer } from 'node:http';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, mkdtempSync, rmSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { build } from 'esbuild';
import { createFrontendServer } from '../server.js';
// Probe an exported file with the test-only FFmpeg tools: stream-copy MD5s (identical encoder input gives identical hashes) and durations.
function probeStageOutput(file) {
  const ffmpeg = path.resolve(root, '../dependencies/ffmpeg/8.1/ffmpeg.exe');
  const ffprobe = path.resolve(root, '../dependencies/ffmpeg/8.1/ffprobe.exe');
  const md5 = (map) => spawnSync(ffmpeg, ['-v', 'error', '-i', file, '-map', map, '-c', 'copy', '-f', 'md5', '-'], { encoding: 'utf8' }).stdout.trim();
  const meta = JSON.parse(spawnSync(ffprobe, ['-v', 'error', '-count_packets', '-show_streams', '-show_format', '-of', 'json', file], { encoding: 'utf8' }).stdout);
  const video = meta.streams.find((stream) => stream.codec_type === 'video');
  const audio = meta.streams.find((stream) => stream.codec_type === 'audio');
  return {
    videoPackets: Number(video?.nb_read_packets ?? 0), videoDuration: Number(video?.duration ?? meta.format?.duration ?? 0),
    audioDuration: Number(audio?.duration ?? meta.format?.duration ?? 0), audioStartTime: Number(audio?.start_time ?? 0),
    videoMd5: md5('0:v:0'), audioMd5: audio ? md5('0:a:0') : null
  };
}

const root = fileURLToPath(new URL('../', import.meta.url));
// Honour SONO_BROWSER_TEST_OUTPUT_DIR like browser-check.mjs; default stays web/artifacts.
// Read-only fixtures (reference frame, presentation pack) always come from web/artifacts.
const artifactRoot = path.join(root, 'artifacts');
const output = process.env.SONO_BROWSER_TEST_OUTPUT_DIR ? path.resolve(process.env.SONO_BROWSER_TEST_OUTPUT_DIR) : path.join(root, 'artifacts');
mkdirSync(output, { recursive: true });
await build({ entryPoints: [path.join(root, 'tests/browser-export.ts')], bundle: true, platform: 'browser', format: 'esm', target: 'es2022', outfile: path.join(output, 'export-verification.js') });
const worker = readdirSync(path.join(root, 'build/_app/immutable/workers')).find((name) => name.startsWith('export.worker-'));
if (!worker) throw new Error('Build the production export worker first.');
const app = createFrontendServer(), handler = app.listeners('request')[0], fixtures = path.resolve(root, '../TestingSuite/Horizon'), testingSuite = path.resolve(root, '../TestingSuite');
const benchmarkWidth = Number(process.env.SONO_BENCH_WIDTH ?? 320), benchmarkHeight = Number(process.env.SONO_BENCH_HEIGHT ?? 180), benchmarkFps = Number(process.env.SONO_BENCH_FPS ?? 60), configuredMv = process.env.SONO_BENCH_MV_PATH;
if (![benchmarkWidth, benchmarkHeight, benchmarkFps].every((value) => Number.isInteger(value) && value > 0)) throw new Error('Benchmark width, height, and FPS must be positive integers.');
const mvPath = configuredMv ? path.resolve(root, '..', configuredMv) : undefined;
if (mvPath && (!mvPath.startsWith(`${testingSuite}${path.sep}`) || !existsSync(mvPath))) throw new Error('Benchmark MV must exist under TestingSuite.');
let pendingDecodeArtifact;
const serverStarted = Date.now(), artifactRequestLog = [], allRequestLog = [], socketLog = [];
const server = createServer((request, response) => {
  // Diagnostics only: every request's status and whether the client went away first, dumped when a case fails.
  const seen = { socket: request.socket.__diagId, method: request.method, url: request.url.slice(0, 160), startedMs: Date.now() - serverStarted, status: undefined, finishedMs: undefined, closedEarly: false };
  allRequestLog.push(seen);
  request.socket.__lastActiveMs = Date.now();
  response.on('finish', () => { seen.status = response.statusCode; seen.finishedMs = Date.now() - serverStarted; });
  response.on('close', () => { seen.closedEarly = !response.writableFinished; });
  const pathname = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
  const send = (type, bytes) => { response.writeHead(200, { 'Content-Type': type }); response.end(bytes); };
  if (pathname === '/__export__/index.html') return send('text/html', `<!doctype html><script>globalThis.__exportBenchmarkConfig=${JSON.stringify({ width: benchmarkWidth, height: benchmarkHeight, fps: benchmarkFps, mv: Boolean(mvPath), mvName: mvPath ? path.basename(mvPath) : undefined, decodeOnly: new URL(request.url, 'http://localhost').searchParams.get('decode') === '1' })};const NativeWorker=Worker;window.Worker=new Proxy(NativeWorker,{construct(target,args){if(String(args[0]).endsWith('/export.worker.ts'))args[0]='/_app/immutable/workers/${worker}';return new target(...args);}});</script><script type="module" src="/__export__/test.js"></script>`);
  if (pathname === '/__export__/artifact') {
    if (!pendingDecodeArtifact) { response.writeHead(404); return response.end(); }
    const { bytes, contentType } = pendingDecodeArtifact;
    const range = request.headers.range;
    // Diagnostics only: record every media request so a decode failure shows whether the browser asked and what was sent.
    const entry = { case: new URL(request.url, 'http://localhost').searchParams.get('case'), range: range ?? null, startedMs: Date.now() - serverStarted, closedBeforeEnd: false };
    artifactRequestLog.push(entry);
    response.on('close', () => { entry.closedMs = Date.now() - serverStarted; entry.closedBeforeEnd = !response.writableEnded; });
    if (range) {
      const match = /bytes=(\d*)-(\d*)/.exec(range);
      const start = match && match[1] ? Number(match[1]) : 0;
      const end = match && match[2] ? Math.min(bytes.length - 1, Number(match[2])) : bytes.length - 1;
      // A start past EOF is unsatisfiable; never send an inverted 206 Content-Range.
      if (start >= bytes.length) { response.writeHead(416, { 'Content-Range': `bytes */${bytes.length}` }); return response.end(); }
      const slice = bytes.subarray(start, end + 1);
      response.writeHead(206, { 'Content-Type': contentType, 'Accept-Ranges': 'bytes', 'Cache-Control': 'no-store', 'Content-Range': `bytes ${start}-${end}/${bytes.length}`, 'Content-Length': slice.length });
      return response.end(slice);
    }
    response.writeHead(200, { 'Content-Type': contentType, 'Accept-Ranges': 'bytes', 'Cache-Control': 'no-store', 'Content-Length': bytes.length });
    return response.end(bytes);
  }
  if (pathname === '/__export__/test.js') return send('text/javascript', readFileSync(path.join(output, 'export-verification.js')));
  if (pathname === '/__export__/mv') { if (!mvPath) { response.writeHead(404); return response.end(); } return send('video/mp4', readFileSync(mvPath)); }
  if (pathname === '/__export__/presentation.zip') return send('application/zip',readFileSync(path.join(artifactRoot,'horizon-presentation.zip')));
  if (pathname === '/__export__/reference.png') return send('image/png',readFileSync(path.join(artifactRoot,'desktop-horizon/interpreter-320x180/checkpoint-02-frame-00000030.png')));
  if (pathname.startsWith('/__export__/fixture/')) { const file = path.resolve(fixtures, pathname.slice('/__export__/fixture/'.length)); if (file.startsWith(fixtures + path.sep) && existsSync(file)) return send('application/octet-stream', readFileSync(file)); response.writeHead(404); return response.end(); }
  handler(request, response);
});
// Diagnostics only: record socket lifecycle so a request that failed in the browser can be matched to idle keep-alive closes.
let socketSeq = 0;
server.on('connection', (socket) => {
  socket.__diagId = ++socketSeq;
  socket.__lastActiveMs = Date.now();
  socketLog.push({ socket: socket.__diagId, event: 'open', atMs: Date.now() - serverStarted });
  socket.on('close', () => socketLog.push({ socket: socket.__diagId, event: 'close', atMs: Date.now() - serverStarted, idleMs: Date.now() - socket.__lastActiveMs }));
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;
const profile = mkdtempSync(path.join(root, 'target/edge-export-'));
const browser = spawn('C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe', ['--headless=new', '--no-first-run', '--no-default-browser-check', '--remote-debugging-port=0', '--remote-allow-origins=*', `--user-data-dir=${profile}`, `${origin}/__export__/index.html`], { stdio: 'ignore', windowsHide: true, env: { ...process.env, TEMP: profile, TMP: profile, LOCALAPPDATA: profile } });
let socket;
let browserSocket;
const reports = [];
try {
  for (let i = 0; i < 120 && !existsSync(path.join(profile, 'DevToolsActivePort')); i++) await delay(250);
  const port = readFileSync(path.join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0];
  // Edge may expose a start-up page before the harness page; wait for the harness URL instead of taking the first page target.
  let page;
  for (let i = 0; i < 120 && !page?.webSocketDebuggerUrl; i++) {
    const targets = await fetch(`http://127.0.0.1:${port}/json/list`).then((response) => response.json());
    page = targets.find((target) => target.type === 'page' && target.url.startsWith(`${origin}/__export__/index.html`));
    if (!page?.webSocketDebuggerUrl) await delay(250);
  }
  if (!page?.webSocketDebuggerUrl) throw new Error('Harness page target did not appear.');
  socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  let next = 0; const pending = new Map();
  socket.onmessage = ({ data }) => { const message = JSON.parse(data); const request = pending.get(message.id); if (request) { pending.delete(message.id); if (message.error) request.reject(new Error(message.error.message)); else request.resolve(message.result); } };
  const send = (method, params = {}) => new Promise((resolve, reject) => { const id = ++next; pending.set(id, { resolve, reject }); socket.send(JSON.stringify({ id, method, params })); });
  const evaluate = async (expression) => { const value = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (value.exceptionDetails) throw new Error(value.exceptionDetails.exception?.description ?? value.exceptionDetails.text); return value.result.value; };
  const version = await fetch(`http://127.0.0.1:${port}/json/version`).then((response) => response.json());
  browserSocket = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { browserSocket.onopen = resolve; browserSocket.onerror = reject; });
  let browserId = 0; const browserPending = new Map();
  browserSocket.onmessage = ({ data }) => { const message = JSON.parse(data), pending = browserPending.get(message.id); if (pending) { browserPending.delete(message.id); if (message.error) pending.reject(new Error(message.error.message)); else pending.resolve(message.result); } };
  const browserSend = (method, params = {}) => new Promise((resolve, reject) => { const id=++browserId;browserPending.set(id,{resolve,reject});browserSocket.send(JSON.stringify({id,method,params})); });
  await send('Runtime.enable');
  for (let i = 0; i < 120; i++) { if (await evaluate('typeof exportTest !== "undefined"')) break; await delay(250); }
  await evaluate('exportTest.then(value=>globalThis.exportTest=value)');
  const selected = process.env.SONO_EXPORT_CASE ?? 'short';
  // Intro and results stages: 0.5 s each at 60 fps (30 frames). 'stages-off' carries an explicitly disabled config and must match the default export.
  const stageConfig = { enabled: true, introEnabled: true, resultsEnabled: true, onlyOnFullChart: false, metadataOverrides: {}, style: { backgroundColor: [12, 14, 22, 255], accentColor: [82, 196, 255, 255], textColor: [245, 247, 250, 255], fontSize: 48, animationPreset: 'fade' }, intro: { durationSeconds: 0.5, transitionSeconds: 0 }, results: { durationSeconds: 0.5, transitionSeconds: 0 }, resultsSource: 'auto', aspectMode: '16:9' };
  const stageCases = [
    { name: 'worker-mp4-stages-default', settings: {} },
    { name: 'worker-mp4-stages-off', settings: { chartPresentationJson: JSON.stringify({ ...stageConfig, enabled: false }) } },
    { name: 'worker-mp4-stages-on', settings: { chartPresentationJson: JSON.stringify(stageConfig) } },
    // The WebM muxer and the FFmpeg remux path receive their own frame and sample counts.
    { name: 'worker-webm-stages-on', settings: { chartPresentationJson: JSON.stringify(stageConfig), container: 'webm', videoCodec: 'vp9' } },
    { name: 'worker-remux-stages-on', settings: { chartPresentationJson: JSON.stringify(stageConfig), pipeline: 'ffmpeg-remux' } }
  ];
  const cases = selected === 'stages' ? stageCases : selected === 'rates' ? [{name:'worker-rate59',settings:{fps:59,end:2.01}}] : selected === 'focused-1080' ? [
    {name:'focused-cpu',settings:{}},{name:'focused-gpu',settings:{backend:'webgpu'}},
    {name:'focused-webm',settings:{container:'webm',videoCodec:'vp9'}},
    {name:'focused-remux',settings:{pipeline:'ffmpeg-remux'}},
    {name:'focused-software',settings:{pipeline:'ffmpeg-software'}},
    {name:'focused-ffmpeg-audio',settings:{pipeline:'ffmpeg-audio'}},
    {name:'focused-gpu-ffmpeg-audio',settings:{backend:'webgpu',pipeline:'ffmpeg-audio'}}
  ] : selected === 'benchmark' ? [0,1].flatMap(round=>[
    {name:`bench-cpu-${round}`,settings:{}},{name:`bench-gpu-${round}`,settings:{backend:'webgpu'}},
    {name:`bench-webm-${round}`,settings:{container:'webm',videoCodec:'vp9'}},
    {name:`bench-remux-${round}`,settings:{pipeline:'ffmpeg-remux'}},
    {name:`bench-software-${round}`,settings:{pipeline:'ffmpeg-software'}},{name:`bench-audio-${round}`,settings:{pipeline:'ffmpeg-audio'}}
  ]) : selected === 'lifecycle' ? [
    {name:'worker-cancel',settings:{container:'webm',videoCodec:'vp9',end:30},cancel:true},
    {name:'worker-restart',settings:{container:'webm',videoCodec:'vp9',end:1}},
    {name:'worker-gpu-loss',settings:{backend:'webgpu',end:5,hud:true},loseDevice:true},
    {name:'worker-file-mp4',settings:{fileSave:true,end:1}},
    {name:'worker-file-webm',settings:{fileSave:true,container:'webm',videoCodec:'vp9',end:1}},
    {name:'worker-tab-switch',settings:{end:10,width:640,height:360},background:true,toggle:true}
  ] : selected === 'pulse' ? [{ name: 'worker-mp4-pulse', settings: { pulse: true, end: 1, sfxVolume: 0, bgmVolume: 1 } }, { name: 'worker-software-pulse', settings: { pulse: true, end: 1, sfxVolume: 0, bgmVolume: 1, pipeline: 'ffmpeg-software' } }] : selected === 'full-webm' ? [{name:'worker-full-webm',settings:{container:'webm',videoCodec:'vp9',entireChart:true,leadIn:0.5,tail:2,bitrate:1000000},background:true,returnAfterMs:180000}] : selected === 'full' ? [{ name: 'worker-full', settings: { entireChart: true, leadIn: 0.5, tail: 2, bitrate: 1000000 }, background: true }] : [
    { name: 'worker-mp4', settings: {} },
    { name: 'worker-webm', settings: { container: 'webm', videoCodec: 'vp9' } },
    { name: 'worker-remux', settings: { pipeline: 'ffmpeg-remux' } },
    { name: 'worker-software', settings: { pipeline: 'ffmpeg-software' } }
  ];
  for (const test of cases) {
    console.log(`Starting ${test.name}`);
    const initialProcesses = (await browserSend('SystemInfo.getProcessInfo')).processInfo;
    const baseline = new Map(initialProcesses.map((item)=>[item.id,item.cpuTime])), observedCpu = new Map();
    let workingSetPeak = 0, privateBytesPeak = 0;
    const benchmarkSettings = { width: benchmarkWidth, height: benchmarkHeight, fps: benchmarkFps, bitrate: Math.max(2000000, benchmarkWidth * benchmarkHeight * benchmarkFps / 60), mvEnabled: Boolean(mvPath), mvBrightness: 100, ...test.settings };
    await evaluate(`exportTest.start(${JSON.stringify({...benchmarkSettings,skipBrowserDecode:true,testCancel:!!test.cancel,testLoseDevice:!!test.loseDevice})})`);
    let other;
    if (test.background) { other = await send('Target.createTarget', { url: 'about:blank' }); await send('Target.activateTarget', { targetId: other.targetId }); }
    const started = Date.now();
    let state;
    const lifecycle = {};
    for (let attempt = 0; attempt < 1200; attempt++) {
      await delay(1000); state = await evaluate('exportTest.snapshot()');
      const processes = (await browserSend('SystemInfo.getProcessInfo')).processInfo;
      for(const item of processes)observedCpu.set(item.id,Math.max(observedCpu.get(item.id)??0,item.cpuTime-(baseline.get(item.id)??0)));
      if(attempt%5===0&&!state.done){
        const ids=processes.map(item=>item.id).filter(id=>Number.isSafeInteger(id));
        const memory=spawnSync('powershell',['-NoProfile','-NonInteractive','-Command',`$items = Get-Process -Id ${ids.join(',')} -ErrorAction SilentlyContinue; [pscustomobject]@{WorkingSet=($items | Measure-Object -Property WorkingSet64 -Sum).Sum;PrivateBytes=($items | Measure-Object -Property PrivateMemorySize64 -Sum).Sum} | ConvertTo-Json -Compress`],{encoding:'utf8',windowsHide:true,env:{...process.env,TEMP:profile,TMP:profile}});
        try{const sample=JSON.parse(memory.stdout);workingSetPeak=Math.max(workingSetPeak,sample.WorkingSet);privateBytesPeak=Math.max(privateBytesPeak,sample.PrivateBytes);}catch{}
      }
      if(test.toggle&&attempt===3){await send('Target.activateTarget',{targetId:page.id});}
      if(test.toggle&&attempt===6&&other){await send('Target.activateTarget',{targetId:other.targetId});const {windowId}=await send('Browser.getWindowForTarget',{targetId:page.id});await send('Browser.setWindowBounds',{windowId,bounds:{windowState:'minimized'}}).catch(()=>{});lifecycle.headlessWindowState=await send('Browser.getWindowBounds',{windowId}).catch(error=>({error:String(error)}));}
      if(test.toggle&&attempt===8){lifecycle.beforeFreeze=state.telemetry;await send('Page.setWebLifecycleState',{state:'frozen'});await delay(5000);await send('Page.setWebLifecycleState',{state:'active'});await delay(1000);lifecycle.afterResume=await evaluate('exportTest.snapshot().telemetry');}
      if (attempt % 10 === 0) console.log(JSON.stringify({ name: test.name, done: state.done, error: state.error, progress: state.telemetry }));
      if (state.done) break;
    }
    if (!state?.done) { await evaluate('exportTest.cancel()'); throw new Error('Export timed out.'); }
    const result = await evaluate('exportTest.result()');
    if (!test.background && !state.error && result?.encoded) {
      // Headless Edge 159 can stall <video> inside a renderer process whose
      // tab has been alive past ~14 s even on blank pages. Decode in a fresh
      // tab (separate renderer process) inside the same Edge instance so all
      // strict codec/seek/pixel checks run reliably without loosening timeouts.
      const artifactBytes = Buffer.from(result.encoded, 'base64');
      pendingDecodeArtifact = { bytes: artifactBytes, contentType: result.extension === 'webm' ? 'video/webm' : 'video/mp4' };
      const decodeTarget = await browserSend('Target.createTarget', { url: `${origin}/__export__/index.html?decode=1` });
      let decodeSocket;
      try {
        let decodePage;
        for (let i = 0; i < 40; i++) {
          const list = await fetch(`http://127.0.0.1:${port}/json/list`).then((response) => response.json());
          decodePage = list.find((item) => item.id === decodeTarget.targetId);
          if (decodePage?.webSocketDebuggerUrl) break;
          await delay(100);
        }
        if (!decodePage?.webSocketDebuggerUrl) throw new Error('Decode verification tab did not expose a DevTools socket.');
        decodeSocket = new WebSocket(decodePage.webSocketDebuggerUrl);
        await new Promise((resolve, reject) => { decodeSocket.onopen = resolve; decodeSocket.onerror = reject; });
        let decodeId = 0; const decodePending = new Map();
        decodeSocket.onmessage = ({ data }) => { const message = JSON.parse(data), entry = decodePending.get(message.id); if (entry) { decodePending.delete(message.id); if (message.error) entry.reject(new Error(message.error.message)); else entry.resolve(message.result); } };
        const decodeEval = async (expression) => {
          const id = ++decodeId;
          const value = await new Promise((resolve, reject) => { decodePending.set(id, { resolve, reject }); decodeSocket.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression, awaitPromise: true, returnByValue: true } })); });
          if (value.exceptionDetails) throw new Error(value.exceptionDetails.exception?.description ?? value.exceptionDetails.text);
          return value.result.value;
        };
        for (let i = 0; i < 80; i++) { if (await decodeEval('typeof exportTest !== "undefined"')) break; await delay(150); }
        await decodeEval('exportTest.then(value=>globalThis.exportTest=value)');
        // A freshly created target opens in the background; Chromium may hold a background <video> before its first
        // request. Activate the decode tab (headless CDP target activation only) before the strict probe starts.
        await browserSend('Target.activateTarget', { targetId: decodeTarget.targetId });
        try {
          result.browserDecode = await decodeEval(`exportTest.verifyDecode(${JSON.stringify(`${origin}/__export__/artifact?case=${encodeURIComponent(test.name)}`)}, ${JSON.stringify(Boolean(benchmarkSettings.hud))})`);
        } catch (decodeError) {
          // Keep the exact bytes that failed to decode, plus what the browser and server saw, so the failure can be probed offline.
          const decodeResources = await decodeEval('JSON.stringify(performance.getEntriesByType("resource").map((entry) => ({ name: entry.name, start: entry.startTime, duration: entry.duration, status: entry.responseStatus, encodedBytes: entry.encodedBodySize, initiator: entry.initiatorType })))').then(JSON.parse).catch((error) => String(error));
          writeFileSync(path.join(output, `${test.name}.decode-failed.${result.extension}`), artifactBytes);
          writeFileSync(path.join(output, `${test.name}.decode-failed.json`), JSON.stringify({ error: String(decodeError), requests: artifactRequestLog, allRequests: allRequestLog, sockets: socketLog, decodeResources, nowMs: Date.now() - serverStarted }, null, 2));
          throw decodeError;
        }
      } finally {
        decodeSocket?.close();
        pendingDecodeArtifact = undefined;
        await browserSend('Target.closeTarget', { targetId: decodeTarget.targetId }).catch(() => {});
      }
    }
    if (result?.browserDecode && (result.browserDecode.width !== benchmarkWidth || result.browserDecode.height !== benchmarkHeight)) throw new Error(`Encoded output was ${result.browserDecode.width}x${result.browserDecode.height}, expected ${benchmarkWidth}x${benchmarkHeight}.`);
    const mvWasRendered = (result?.telemetry?.diagnostics?.mvFramesUpdated ?? 0) > 0 || (result?.telemetry?.diagnostics?.mvFrameBytesTotal ?? 0) > 0 || (result?.telemetry?.diagnostics?.mvFrameBytes ?? 0) > 0 || (state.history ?? []).some((item) => (item.diagnostics?.mvFrameBytes ?? 0) > 0);
    if (mvPath && !mvWasRendered) throw new Error(`${test.name} did not report a rendered MV frame.`);
    const wallMs = Date.now() - started, requestToBlobMs = result?.requestToBlobMs;
    const report = { name: test.name, settings:benchmarkSettings,mvPath,width:benchmarkWidth,height:benchmarkHeight,fps:benchmarkFps,lifecycle,browser:version.Browser,state,result,wallMs,requestToBlobMs,requestToBlobFps:requestToBlobMs > 0 ? result.frames * 1000 / requestToBlobMs : undefined,wallBeyondRequestToBlobMs:requestToBlobMs > 0 ? Math.max(0,wallMs-requestToBlobMs) : undefined,sampledBrowserCpuSeconds:[...observedCpu.values()].reduce((a,b)=>a+b,0),sampledWorkingSetPeak:workingSetPeak,sampledPrivateBytesPeak:privateBytesPeak };
    report.remainingSpools=await evaluate('exportTest.spools()');
    if(report.remainingSpools.length)throw new Error('Export temporary storage was not cleaned up.');
    if (result) { writeFileSync(path.join(output, `${test.name}.${result.extension}`), Buffer.from(result.encoded, 'base64')); delete result.encoded; }
    if (other) { while(Date.now()-started<(test.returnAfterMs??0)){await delay(1000);} await send('Target.activateTarget', { targetId: page.id }); report.returnAfterMs=Date.now()-started;report.returnedState=await evaluate('exportTest.snapshot()'); await send('Target.closeTarget', { targetId: other.targetId }); }
    if (selected === 'stages') report.probe = probeStageOutput(path.join(output, `${test.name}.${result.extension}`));
    reports.push(report); writeFileSync(path.join(output, `${selected}-export-verification.json`), JSON.stringify(reports, null, 2));
    if (state.error && !(test.cancel&&state.telemetry?.workerStatus==='cancelled'&&/abort|cancel/i.test(state.error))) {
      writeFileSync(path.join(output, `${test.name}.export-failed.json`), JSON.stringify({ error: state.error, requests: allRequestLog, sockets: socketLog, nowMs: Date.now() - serverStarted }, null, 2));
      throw new Error(`${test.name}: ${state.error}`);
    }
    if(test.cancel&&!state.error)throw new Error('Cancellation did not stop the export.');
    if(test.loseDevice&&(!state.history.some(item=>item.backend==='webgpu')||result?.telemetry.backend!=='cpu'))throw new Error('GPU-loss export did not demonstrate GPU work followed by CPU recovery.');
  }
  if (selected === 'stages') {
    // Disabled stages must reproduce the default export exactly; enabled stages add 30 + 30 frames and shift chart audio by the intro.
    const probe = Object.fromEntries(reports.map((report) => [report.name, report.probe]));
    const d = probe['worker-mp4-stages-default'], o = probe['worker-mp4-stages-off'], n = probe['worker-mp4-stages-on'];
    if (!d || !o || !n) throw new Error('Stage export cases did not all complete.');
    if (d.videoMd5 !== o.videoMd5 || d.audioMd5 !== o.audioMd5) throw new Error('Disabled chart stages changed the export output.');
    if (n.videoPackets !== 180) throw new Error(`Enabled stages: expected 180 video packets (30 intro + 120 chart + 30 results), got ${n.videoPackets}`);
    if (Math.abs(n.videoDuration - 3) > 0.05) throw new Error(`Enabled stages: video duration ${n.videoDuration}s, expected 3s`);
    if (Math.abs(n.audioDuration - 3) > 0.05) throw new Error(`Enabled stages: audio duration ${n.audioDuration}s, expected 3s`);
    if (Math.abs(n.audioStartTime) > 0.01) throw new Error(`Enabled stages: audio starts at ${n.audioStartTime}s`);
    if (n.audioMd5 === d.audioMd5) throw new Error('Enabled intro did not shift chart audio.');
    for (const name of ['worker-webm-stages-on', 'worker-remux-stages-on']) {
      const p = probe[name];
      if (!p) throw new Error(`${name} did not complete.`);
      if (p.videoPackets !== 180 || Math.abs(p.videoDuration - 3) > 0.05 || Math.abs(p.audioDuration - 3) > 0.05) throw new Error(`${name}: expected 180 packets and 3s of video and audio, got ${JSON.stringify(p)}`);
    }
    console.log(JSON.stringify({ stagesVerified: probe }, null, 2));
  }
  await send('Browser.close').catch(() => {});
} finally {
  socket?.close(); browserSocket?.close(); browser.kill(); server.closeAllConnections(); server.close();
  if (!profile.startsWith(path.join(root, 'target') + path.sep)) throw new Error('Profile outside web/target.');
  await removeTempDirectory(profile, 'browser profile');
}
