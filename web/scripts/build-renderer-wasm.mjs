import { spawnSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const webRoot = fileURLToPath(new URL('../', import.meta.url));
const targetDir = path.join(webRoot, 'target');
const scratchDir = path.join(targetDir, 'test-tmp');
mkdirSync(scratchDir, { recursive: true });
const wasmPath = path.join(targetDir, 'wasm32-unknown-unknown', 'release', 'renderer_wasm.wasm');
const outputDir = path.join(webRoot, 'static', 'renderer-wasm');

function run(command, args) {
  const result = spawnSync(command, args, {
    cwd: webRoot,
    stdio: 'inherit',
    env: { ...process.env, CARGO_TARGET_DIR: targetDir, TEMP: scratchDir, TMP: scratchDir }
  });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

run('cargo', [
  'build',
  '--release',
  '--target',
  'wasm32-unknown-unknown',
  '--package',
  'renderer-wasm'
]);
run('wasm-bindgen', [
  '--target',
  'web',
  '--out-dir',
  outputDir,
  '--out-name',
  'sono_renderer_renderer',
  wasmPath
]);
