import '@ffmpeg/ffmpeg/worker';

type LoadMessage = { id: number; type: string; data?: { coreURL?: string; wasmURL?: string } };
type Diagnostic = { stage: string; url?: string; status?: number; contentType?: string; error?: string; detail?: string };
type InstrumentedScope = DedicatedWorkerGlobalScope & { onmessage: ((event: MessageEvent<LoadMessage>) => void | Promise<void>) | null };

const scope = self as unknown as InstrumentedScope;
const post = scope.postMessage.bind(scope);
let loadId: number | undefined;
let activeCoreUrl = '';
let activeWasmUrl = '';
let loadFailed = false;

function report(diagnostic: Diagnostic) {
  post({ type: 'LOG', data: { type: 'info', message: `SONO_FFMPEG_INIT:${JSON.stringify({ ...diagnostic, at: performance.now() })}` } });
}

const nativeFetch = scope.fetch.bind(scope);
scope.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
  const url = input instanceof Request ? input.url : String(input);
  if (activeWasmUrl && new URL(url, scope.location.href).href === new URL(activeWasmUrl, scope.location.href).href) {
    report({ stage: 'core-js-import-complete', url: activeCoreUrl, detail: 'The core module import completed and its factory requested the WASM binary.' });
    report({ stage: 'wasm-fetch-start', url });
    const started = performance.now();
    try {
      const response = await nativeFetch(input, init);
      report({ stage: 'wasm-fetch-response', url, status: response.status, contentType: response.headers.get('content-type') ?? undefined, detail: `headers in ${(performance.now() - started).toFixed(1)} ms; ${response.headers.get('content-length') ?? 'unknown'} bytes` });
      return response;
    } catch (error) {
      const message = String(error);
      report({ stage: 'wasm-fetch-failed', url, error: message });
      throw error;
    }
  }
  return nativeFetch(input, init);
}) as typeof scope.fetch;

const wasm = WebAssembly;
const nativeInstantiateStreaming = wasm.instantiateStreaming.bind(wasm);
wasm.instantiateStreaming = (async (source: Response | Promise<Response>, imports?: WebAssembly.Imports) => {
  report({ stage: 'wasm-compilation-started', url: activeWasmUrl, detail: 'WebAssembly.instantiateStreaming is compiling and instantiating the FFmpeg module.' });
  try {
    const result = await nativeInstantiateStreaming(source, imports);
    report({ stage: 'wasm-compiled-and-instantiated', url: activeWasmUrl });
    return result;
  } catch (error) {
    report({ stage: 'wasm-streaming-instantiation-failed', url: activeWasmUrl, error: String(error), detail: 'The Emscripten loader may retry with buffered WASM bytes.' });
    throw error;
  }
}) as typeof wasm.instantiateStreaming;

const nativeInstantiate = wasm.instantiate.bind(wasm);
wasm.instantiate = (async (source: BufferSource | WebAssembly.Module, imports?: WebAssembly.Imports) => {
  report({ stage: 'wasm-buffered-instantiation-started', url: activeWasmUrl, detail: 'WebAssembly.instantiate is compiling or instantiating buffered FFmpeg bytes.' });
  try {
    const result = await nativeInstantiate(source, imports);
    report({ stage: 'wasm-buffered-instantiation-ready', url: activeWasmUrl });
    return result;
  } catch (error) {
    report({ stage: 'wasm-buffered-instantiation-failed', url: activeWasmUrl, error: String(error) });
    throw error;
  }
}) as typeof wasm.instantiate;

const nativePost = scope.postMessage.bind(scope);
scope.postMessage = ((message: unknown, transfer?: Transferable[]) => {
  const value = message as { id?: number; type?: string; data?: string };
  if (value.id === loadId && value.type === 'ERROR') {
    loadFailed = true;
    report({ stage: 'ffmpeg-core-initialization-failed', url: activeCoreUrl, error: value.data ?? 'FFmpeg core initialization failed.' });
  }
  nativePost(message, transfer ?? []);
}) as typeof scope.postMessage;

report({ stage: 'ffmpeg-worker-script-started', detail: 'The FFmpeg worker module and its message handler are ready.' });
const upstreamHandler = scope.onmessage;
if (!upstreamHandler) throw new Error('FFmpeg upstream worker did not register its message handler.');
scope.onmessage = async (event) => {
  const message = event.data;
  if (message.type !== 'LOAD') return upstreamHandler(event);
  loadId = message.id;
  activeCoreUrl = message.data?.coreURL ?? '';
  activeWasmUrl = message.data?.wasmURL ?? '';
  loadFailed = false;
  report({ stage: 'ffmpeg-core-js-import-started', url: activeCoreUrl });
  try {
    await upstreamHandler(event);
    if (!loadFailed) report({ stage: 'ffmpeg-core-ready', url: activeCoreUrl, detail: 'Core JS import, WASM instantiation, and FFmpeg initialization completed.' });
  } catch (error) {
    report({ stage: 'ffmpeg-core-initialization-failed', url: activeCoreUrl, error: String(error) });
    throw error;
  }
};

export {};
