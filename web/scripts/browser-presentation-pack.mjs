import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync } from 'node:fs';
import { removeTempDirectory, stopBrowser } from './browser-cleanup.mjs';
import { join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { build } from 'esbuild';
import { createFrontendServer } from '../server.js';

const root = resolve(fileURLToPath(new URL('../', import.meta.url)));
const browserPath = process.env.SONO_BROWSER ?? 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
if (!existsSync(browserPath)) throw new Error(`Install Edge or set SONO_BROWSER to a browser executable: ${browserPath}`);
mkdirSync(join(root, 'target'), { recursive: true });
const output = mkdtempSync(join(root, 'target/presentation-browser-'));
const bundle = join(output, 'presentation-pack-browser.js');
await build({ entryPoints: [join(root, 'tests/presentation-pack-browser.ts')], bundle: true, platform: 'browser', format: 'esm', target: 'es2022', outfile: bundle });
const worker = readdirSync(join(root, 'build/_app/immutable/workers')).find((name) => name.startsWith('renderer.worker-'));
assert.ok(worker, 'production renderer worker exists');
const app = createFrontendServer();
const handler = app.listeners('request')[0];
const server = createServer((request, response) => {
  const pathname = new URL(request.url, 'http://localhost').pathname;
  if (pathname === '/__test__/index.html') {
    response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
    return response.end('<!doctype html><html><body><script type="module" src="/__test__/presentation-pack-browser.js"></script></body></html>');
  }
  if (pathname === '/__test__/presentation-pack-browser.js') {
    response.writeHead(200, { 'Content-Type': 'text/javascript; charset=utf-8' });
    return response.end(readFileSync(bundle));
  }
  if (pathname === '/__test__/config') {
    response.writeHead(200, { 'Content-Type': 'application/json' });
    return response.end(JSON.stringify({ worker: `/_app/immutable/workers/${worker}` }));
  }
  handler(request, response);
});
await new Promise((resolveListen) => server.listen(0, '127.0.0.1', resolveListen));
const origin = `http://127.0.0.1:${server.address().port}`;
const profile = mkdtempSync(join(root, 'target/presentation-edge-'));
const browser = spawn(browserPath, ['--headless=new', '--disable-extensions', '--no-first-run', '--no-default-browser-check', '--remote-debugging-port=0', '--remote-allow-origins=*', `--user-data-dir=${profile}`, `${origin}/__test__/index.html`], {
  stdio: 'ignore',
  windowsHide: true,
  env: { ...process.env, TEMP: profile, TMP: profile, LOCALAPPDATA: profile },
});
const browserExited = new Promise((resolveExit) => browser.once('exit', resolveExit));
let socket;
try {
  const activePort = join(profile, 'DevToolsActivePort');
  for (let attempt = 0; attempt < 120 && !existsSync(activePort); attempt++) await delay(250);
  assert.ok(existsSync(activePort), 'Edge started with a DevTools endpoint');
  const debugPort = readFileSync(activePort, 'utf8').split('\n')[0];
  let page;
  for (let attempt = 0; attempt < 120 && !page; attempt++) {
    const targets = await fetch(`http://127.0.0.1:${debugPort}/json/list`).then((response) => response.json());
    page = targets.find((target) => target.type === 'page' && target.url === `${origin}/__test__/index.html`);
    if (!page) await delay(250);
  }
  assert.ok(page, 'Edge opened the production worker test page');
  socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolveOpen, reject) => { socket.onopen = resolveOpen; socket.onerror = reject; });
  let id = 1;
  const pending = new Map();
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    const request = pending.get(message.id);
    if (!request) return;
    pending.delete(message.id);
    if (message.error) request.reject(new Error(message.error.message));
    else request.resolve(message.result);
  };
  const send = (method, params = {}) => new Promise((resolveSend, reject) => {
    const requestId = id++;
    pending.set(requestId, { resolve: resolveSend, reject });
    socket.send(JSON.stringify({ id: requestId, method, params }));
  });
  await send('Runtime.enable');
  let result;
  for (let attempt = 0; attempt < 240; attempt++) {
    const evaluated = await send('Runtime.evaluate', { expression: '({state:document.body?.dataset?.state,result:document.body?.dataset?.result,error:document.body?.dataset?.error})', returnByValue: true });
    const state = evaluated?.result?.value;
    if (!state) { await delay(250); continue; }
    if (state.state === 'complete') { result = JSON.parse(state.result); break; }
    if (state.state === 'failed') throw new Error(state.error ?? 'browser presentation test failed');
    await delay(250);
  }
  assert.ok(result, 'browser presentation package loaded before timeout');
  assert.equal(result.status, 'PASS');
  console.log(JSON.stringify(result, null, 2));
  await send('Browser.close').catch(() => undefined);
} finally {
  socket?.close();
  await stopBrowser(browser, browserExited);
  server.closeAllConnections();
  server.close();
  for (const path of [profile, output]) {
    const absolute = resolve(path);
    assert.ok(absolute.startsWith(`${root}${sep}`), `test temp path remains under web/: ${absolute}`);
    await removeTempDirectory(absolute, path === profile ? 'browser profile' : 'presentation output');
  }
}
