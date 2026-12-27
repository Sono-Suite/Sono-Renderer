import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { defineConfig, loadEnv } from 'vite';
import { readRendererWasmProvenance, resolveFrontendProvenance } from './scripts/build-provenance.mjs';

function readRendererWasmDigests() {
  const manifestPath = resolve(process.cwd(), 'static/renderer-wasm/sono_renderer_renderer.manifest.json');
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8')) as {
    rendererSessionInterfaceDigest?: string;
    artifacts?: Record<string, string>;
  };
  const jsDigest = manifest.artifacts?.['sono_renderer_renderer.js'] ?? '';
  const wasmDigest = manifest.artifacts?.['sono_renderer_renderer_bg.wasm'] ?? '';
  const generationDigest = createHash('sha256')
    .update(`${jsDigest}:${wasmDigest}`)
    .digest('hex')
    .slice(0, 16);
  return {
    jsDigest: generationDigest,
    wasmDigest: generationDigest,
    interfaceDigest: manifest.rendererSessionInterfaceDigest ?? ''
  };
}

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '');
  const target = env.DEV_BACKEND_URL || 'http://127.0.0.1:39039';
  const wasmDigests = readRendererWasmDigests();
  const provenance = resolveFrontendProvenance({ env: process.env, webRoot: process.cwd() });
  const wasmProvenance = readRendererWasmProvenance(JSON.parse(readFileSync(
    resolve(process.cwd(), 'static/renderer-wasm/sono_renderer_renderer.manifest.json'),
    'utf8'
  )));
  return {
    define: {
      __SONO_RENDERER_WASM_JS_DIGEST__: JSON.stringify(wasmDigests.jsDigest),
      __SONO_RENDERER_WASM_BINARY_DIGEST__: JSON.stringify(wasmDigests.wasmDigest),
      __SONO_RENDERER_SESSION_INTERFACE_DIGEST__: JSON.stringify(wasmDigests.interfaceDigest),
      __SONO_BUILD_INFO__: JSON.stringify({ ...provenance, ...wasmProvenance })
    },
    optimizeDeps: { include: ['mediabunny'], exclude: ['@ffmpeg/ffmpeg'] },
    worker: { format: 'es' },
    plugins: [tailwindcss(), sveltekit()],
    server: {
      watch: { ignored: ['**/target/**', '**/artifacts/**'] },
      proxy: {
        '/sonolus': { target, changeOrigin: true },
        '/api': { target, changeOrigin: true }
      },
      port: 5173,
      strictPort: true
    },
    preview: { port: 4173, strictPort: true }
  };
});
