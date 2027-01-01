import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { createRendererArtifactManifest } from './renderer-artifact-integrity.mjs';
import { rendererSourceDigest } from './renderer-source-fingerprint.mjs';

const webRoot = fileURLToPath(new URL('../', import.meta.url));
const targetDir = process.env.RENDERER_WASM_TARGET_DIR
  ? path.resolve(webRoot, process.env.RENDERER_WASM_TARGET_DIR)
  : path.join(webRoot, 'target');
const scratchDir = path.join(targetDir, 'test-tmp');
mkdirSync(scratchDir, { recursive: true });
const wasmPath = path.join(targetDir, 'wasm32-unknown-unknown', 'release', 'renderer_wasm.wasm');
const outputDir = process.env.RENDERER_WASM_OUTPUT_DIR
  ? path.resolve(webRoot, process.env.RENDERER_WASM_OUTPUT_DIR)
  : path.join(webRoot, 'static', 'renderer-wasm');
mkdirSync(outputDir, { recursive: true });
const sourceDigestBeforeBuild = rendererSourceDigest(webRoot);

function run(command, args) {
  const result = spawnSync(command, args, {
    cwd: webRoot,
    stdio: 'inherit',
    env: {
      ...process.env,
      CARGO_TARGET_DIR: targetDir,
      TEMP: scratchDir,
      TMP: scratchDir,
      // Compiled chart logic installs its callbacks into the function table.
      CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS: '-C link-arg=--export-table -C link-arg=--growable-table'
    }
  });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

run('cargo', [
  'build',
  '--locked',
  '--release',
  '--target',
  'wasm32-unknown-unknown',
  '--package',
  'renderer-wasm'
]);
run('wasm-bindgen', [
  '--keep-lld-exports',
  '--target',
  'web',
  '--out-dir',
  outputDir,
  '--out-name',
  'sono_renderer_renderer',
  wasmPath
]);

// Optional local/CI experiment: set WASM_OPT_JS_PATH to a Binaryen wasm-opt
// launcher. Normal standalone Node builds do not require Binaryen or Rust.
if (process.env.WASM_OPT_JS_PATH) {
  const optimizedWasm = path.join(targetDir, 'sono_renderer_renderer_bg.optimized.wasm');
  run(process.execPath, [process.env.WASM_OPT_JS_PATH, path.join(outputDir, 'sono_renderer_renderer_bg.wasm'), '-O3', '-o', optimizedWasm]);
  copyFileSync(optimizedWasm, path.join(outputDir, 'sono_renderer_renderer_bg.wasm'));
}

const version = spawnSync('wasm-bindgen', ['--version'], { cwd: webRoot, encoding: 'utf8' });
if (version.error) throw version.error;
if (version.status !== 0) process.exit(version.status ?? 1);
const bindgenVersion = version.stdout.match(/wasm-bindgen\s+(\S+)/)?.[1];
if (!bindgenVersion) throw new Error(`Could not parse wasm-bindgen version from: ${version.stdout.trim()}`);

const sourceDigestAfterBuild = rendererSourceDigest(webRoot);
if (sourceDigestAfterBuild !== sourceDigestBeforeBuild) {
  throw new Error('Renderer Rust sources or build configuration changed while WASM artifacts were being generated. Rerun npm run build:full from a clean source state.');
}

const manifest = createRendererArtifactManifest(outputDir, webRoot, bindgenVersion, sourceDigestAfterBuild);
writeFileSync(
  path.join(outputDir, 'sono_renderer_renderer.manifest.json'),
  `${JSON.stringify(manifest, null, 2)}\n`
);
