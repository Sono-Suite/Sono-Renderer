import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const webRoot = fileURLToPath(new URL('../', import.meta.url));
const artifactDir = path.join(webRoot, 'static/renderer-wasm');

function sha256Hex(bytes: Buffer): string {
  return createHash('sha256').update(bytes).digest('hex');
}

test('synced static/renderer-wasm manifest SHA-256 matches all artifacts on disk', () => {
  const manifestPath = path.join(artifactDir, 'sono_renderer_renderer.manifest.json');
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8')) as {
    formatVersion: number;
    crate: string;
    artifacts: Record<string, string>;
  };

  assert.equal(manifest.formatVersion, 2);
  assert.equal(manifest.crate, 'renderer-wasm');

  for (const [name, expectedDigest] of Object.entries(manifest.artifacts)) {
    const filePath = path.join(artifactDir, name);
    const bytes = readFileSync(filePath);
    assert.ok(bytes.byteLength > 0, `${name} must be non-empty`);
    assert.equal(sha256Hex(bytes), expectedDigest, `SHA-256 mismatch for ${name}`);
  }
});

test('rebuilt WASM exposes all 45 frontend RendererSession methods including MV black-background and chart presentation APIs', async () => {
  const workerSource = readFileSync(path.join(webRoot, 'src/lib/renderer/renderer.worker.ts'), 'utf8');
  const interfaceBlock = workerSource.match(/type RendererSession\s*=\s*\{([\s\S]*?)\n\};/)?.[1];
  assert.ok(interfaceBlock, 'RendererSession type block must exist in renderer.worker.ts');

  const frontendMethods = [
    ...interfaceBlock.matchAll(/^\s*([a-zA-Z_$][\w$]*)\s*\([^\n]*\):\s*[^;]+;/gm)
  ].map((match) => match[1]);
  // 41 = 38 + load_resources_with_selection, engine_resource_defaults_json (custom resource choices),
  // and load_next_sekai_defaults (the bundled Next SEKAI defaults that "Next SEKAI default" choices load from),
  // and set_pjsekai_background (the opt-in generated background from a jacket image),
  // and set_pjsekai_background_v3 (the v3 look of that generated background),
  // and disable_mv (turning the MV off again shows the resource background).
  // and save_resume_point (coming back to the paused frame steps nothing).
  assert.equal(frontendMethods.length, 45, `expected 45 frontend methods, got ${frontendMethods.length}`);

  const wasmPath = path.join(artifactDir, 'sono_renderer_renderer_bg.wasm');
  const wasmBytes = readFileSync(wasmPath);
  assert.ok(wasmBytes.byteLength > 100_000, 'rebuilt WASM binary must be non-trivial');

  const wasmExports = new Set(
    WebAssembly.Module.exports(new WebAssembly.Module(wasmBytes)).map(({ name }) => name)
  );
  for (const method of frontendMethods) {
    assert.ok(
      wasmExports.has(`renderersession_${method}`),
      `missing WASM export renderersession_${method}`
    );
  }

  // Verify the freshly compiled MV methods are callable at runtime in Node.
  const gluePath = path.join(artifactDir, 'sono_renderer_renderer.js');
  const bindings = await import(`${pathToFileURL(gluePath).href}?mv-check=${Date.now()}`);
  await bindings.default({ module_or_path: new Uint8Array(wasmBytes) });
  const session = new bindings.RendererSession();
  try {
    for (const method of frontendMethods) {
      assert.equal(typeof session[method], 'function', `session.${method} must be callable`);
    }
    assert.throws(
      () => session.set_mv_follow_runtime_background(true),
      /background/i,
      'follow runtime background must require a loaded Sonolus background'
    );
    session.set_mv_follow_runtime_background(false);
    session.clear_mv_frame();
  } finally {
    session.free();
  }
});
