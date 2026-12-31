export const REQUIRED_RENDERER_SESSION_METHODS = [
  'load_engine',
  'load_level',
  'load_resources',
  'evaluate_frame',
  'render_frame',
  'set_mv_frame_metadata',
  'set_mv_frame_rgba',
  'clear_mv_frame',
  'disable_mv',
  'save_resume_point',
  'free'
] as const;

export function buildRendererWasmUrls(
  basePath: string,
  origin: string,
  jsDigest?: string,
  wasmDigest?: string
): { moduleUrl: URL; wasmUrl: URL } {
  const base = basePath ? `/${basePath.replace(/^\/+|\/+$/g, '')}/` : '/';
  const moduleUrl = new URL(`${base}renderer-wasm/sono_renderer_renderer.js`, origin);
  const wasmUrl = new URL(`${base}renderer-wasm/sono_renderer_renderer_bg.wasm`, origin);
  if (jsDigest) moduleUrl.searchParams.set('v', jsDigest);
  if (wasmDigest) wasmUrl.searchParams.set('v', wasmDigest);
  return { moduleUrl, wasmUrl };
}

export function assertCompatibleRendererSession(
  session: unknown,
  expectedInterfaceDigest?: string
): void {
  const record = (session ?? {}) as Record<string, unknown>;
  const missing = REQUIRED_RENDERER_SESSION_METHODS.filter(
    (method) => typeof record[method] !== 'function'
  );
  if (missing.length > 0) {
    const expected = expectedInterfaceDigest ? ` (expected interface digest ${expectedInterfaceDigest})` : '';
    throw new Error(
      `Incompatible or stale RendererSession WASM bindings detected${expected}: missing method(s) ${missing.join(', ')}. ` +
      'Hard-refresh the browser, clear CDN/proxy cache for /renderer-wasm/sono_renderer_renderer.js, and ensure web/build matches web/static/renderer-wasm.'
    );
  }
}
