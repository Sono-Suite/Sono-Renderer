// Compiles one engine away from the renderer worker, then is discarded.
type Bindings = {
  default: (input: { module_or_path: URL }) => Promise<unknown>;
  RendererSession: new () => { load_engine(bytes: Uint8Array): void; jit_compile(): Uint8Array };
};

const scope = self as unknown as {
  addEventListener(type: 'message', listener: (event: MessageEvent<{ moduleUrl: string; wasmUrl: string; engine: Uint8Array }>) => void): void;
  postMessage(message: unknown, transfer?: Transferable[]): void;
};

scope.addEventListener('message', async (event) => {
  try {
    const bindings = (await import(/* @vite-ignore */ event.data.moduleUrl)) as Bindings;
    await bindings.default({ module_or_path: new URL(event.data.wasmUrl) });
    const session = new bindings.RendererSession();
    session.load_engine(event.data.engine);
    const module = session.jit_compile();
    scope.postMessage({ module }, [module.buffer]);
  } catch (error) {
    scope.postMessage({ error: error instanceof Error ? error.message : String(error) });
  }
});
