import assert from 'node:assert/strict';
import test from 'node:test';
import {
  REQUIRED_RENDERER_SESSION_METHODS,
  assertCompatibleRendererSession,
  buildRendererWasmUrls
} from '../src/lib/renderer/wasm-compat.ts';

test('buildRendererWasmUrls appends content digests that bust cache when either artifact changes', () => {
  const first = buildRendererWasmUrls('', 'https://sono.nexint.ca', 'js-hash-1', 'wasm-hash-1');
  const second = buildRendererWasmUrls('', 'https://sono.nexint.ca', 'js-hash-2', 'wasm-hash-1');
  const third = buildRendererWasmUrls('/renderer', 'https://sono.nexint.ca', 'js-hash-2', 'wasm-hash-2');

  assert.equal(first.moduleUrl.href, 'https://sono.nexint.ca/renderer-wasm/sono_renderer_renderer.js?v=js-hash-1');
  assert.equal(first.wasmUrl.href, 'https://sono.nexint.ca/renderer-wasm/sono_renderer_renderer_bg.wasm?v=wasm-hash-1');
  assert.notEqual(first.moduleUrl.href, second.moduleUrl.href);
  assert.equal(first.wasmUrl.href, second.wasmUrl.href);
  assert.equal(third.moduleUrl.href, 'https://sono.nexint.ca/renderer/renderer-wasm/sono_renderer_renderer.js?v=js-hash-2');
  assert.equal(third.wasmUrl.href, 'https://sono.nexint.ca/renderer/renderer-wasm/sono_renderer_renderer_bg.wasm?v=wasm-hash-2');
});

test('assertCompatibleRendererSession accepts a complete current RendererSession', () => {
  const session = Object.fromEntries(REQUIRED_RENDERER_SESSION_METHODS.map((name) => [name, () => undefined]));
  assert.doesNotThrow(() => assertCompatibleRendererSession(session, '02144ea4'));
});

test('assertCompatibleRendererSession rejects stale JS wrapper paired with current WASM exports', () => {
  // Simulates the live v1.1.1 incident: _bg.wasm exports renderersession_set_mv_frame_metadata,
  // while a 4-hour cached pre-v1.1.1 sono_renderer_renderer.js wrapper omits set_mv_frame_metadata.
  const currentWasmExports = { renderersession_set_mv_frame_metadata: () => undefined };
  assert.equal(typeof currentWasmExports.renderersession_set_mv_frame_metadata, 'function');
  const staleJsSessionWrapper = Object.fromEntries(
    REQUIRED_RENDERER_SESSION_METHODS.filter((name) => name !== 'set_mv_frame_metadata').map((name) => [name, () => undefined])
  );
  assert.throws(
    () => assertCompatibleRendererSession(staleJsSessionWrapper, '02144ea4expected'),
    /set_mv_frame_metadata.*02144ea4expected|02144ea4expected.*set_mv_frame_metadata/
  );
});
