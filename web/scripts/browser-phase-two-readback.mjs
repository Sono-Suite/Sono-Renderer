import { spawn } from 'node:child_process';
import { removeTempDirectory } from './browser-cleanup.mjs';
import { createServer } from 'node:http';
import { build } from 'esbuild';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import os from 'node:os';
import { setTimeout as delay } from 'node:timers/promises';

const root = fileURLToPath(new URL('../', import.meta.url));
const output = path.join(root, 'artifacts');
const target = path.join(root, 'target');
mkdirSync(output, { recursive: true }); mkdirSync(target, { recursive: true });
const bundle = path.join(output, 'phase-two-readback-check.js');
await build({
  entryPoints: [path.join(root, 'tests/browser-phase-two-readback.ts')], bundle: true, format: 'esm', platform: 'browser', target: 'es2022', outfile: bundle,
  plugins: [{ name: 'raw-wgsl', setup(api) { api.onResolve({ filter: /\.wgsl\?raw$/ }, (args) => ({ path: path.resolve(args.resolveDir, args.path.slice(0, -4)), namespace: 'raw-wgsl' })); api.onLoad({ filter: /.*/, namespace: 'raw-wgsl' }, (args) => ({ contents: `export default ${JSON.stringify(readFileSync(args.path, 'utf8'))};`, loader: 'js' })); } }]
});
const server = createServer((request, response) => {
  const pathname = new URL(request.url, 'http://localhost').pathname;
  if (pathname === '/') { response.writeHead(200, { 'Content-Type': 'text/html' }); return response.end('<!doctype html><script type="module" src="/test.js"></script>'); }
  if (pathname === '/test.js') { response.writeHead(200, { 'Content-Type': 'text/javascript' }); return response.end(readFileSync(bundle)); }
  response.writeHead(404); response.end();
});
const profile = mkdtempSync(path.join(target, 'edge-phase-two-readback-'));
const edge = process.env.SONO_BROWSER ?? 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
let browser, socket, serverPort;
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
serverPort = server.address().port;
try {
  browser = spawn(edge, ['--headless=new', '--enable-unsafe-webgpu', '--no-first-run', '--no-default-browser-check', '--remote-debugging-port=0', '--remote-allow-origins=*', `--user-data-dir=${profile}`, `http://127.0.0.1:${serverPort}/`], { stdio: 'ignore', windowsHide: true, env: { ...process.env, TEMP: profile, TMP: profile, LOCALAPPDATA: profile } });
  const activePort = path.join(profile, 'DevToolsActivePort');
  for (let attempt = 0; attempt < 120 && !existsSync(activePort); attempt++) { if (browser.exitCode !== null) throw new Error(`Edge exited with ${browser.exitCode}.`); await delay(250); }
  if (!existsSync(activePort)) throw new Error('Edge did not expose DevTools.');
  const debugPort = readFileSync(activePort, 'utf8').split('\n')[0];
  const targets = await fetch(`http://127.0.0.1:${debugPort}/json/list`).then((response) => response.json());
  const page = targets.find((entry) => entry.type === 'page');
  socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  let id = 0; const waiting = new Map();
  socket.onmessage = ({ data }) => { const message = JSON.parse(data), task = waiting.get(message.id); if (task) { waiting.delete(message.id); if (message.error) task.reject(new Error(message.error.message)); else task.resolve(message.result); } };
  const send = (method, params = {}) => new Promise((resolve, reject) => { const next = ++id; waiting.set(next, { resolve, reject }); socket.send(JSON.stringify({ id: next, method, params })); });
  await send('Runtime.enable');
  for (let attempt = 0; attempt < 120; attempt++) {
    const ready = await send('Runtime.evaluate', { expression: 'typeof globalThis.phaseTwoReadback !== "undefined"', returnByValue: true });
    if (ready.result.value) break;
    await delay(250);
  }
  const result = await send('Runtime.evaluate', { expression: 'globalThis.phaseTwoReadback', awaitPromise: true, returnByValue: true });
  if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
  const report = { browser: await send('Runtime.evaluate', { expression: 'navigator.userAgent', returnByValue: true }).then((value) => value.result.value), ...result.result.value };
  const reportPath = path.join(output, 'phase-two-readback-verification.json');
  await import('node:fs/promises').then(({ writeFile }) => writeFile(reportPath, `${JSON.stringify(report, null, 2)}\n`));
  console.log(JSON.stringify({ reportPath, ...report }, null, 2));
} finally {
  socket?.close();
  if (browser && browser.exitCode === null) { browser.kill(); await Promise.race([new Promise((resolve) => browser.once('exit', resolve)), delay(5000)]); }
  server.close();
  await removeTempDirectory(profile, 'browser profile');
}
