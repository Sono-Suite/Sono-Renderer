// Experimental: runs chart logic compiled to WebAssembly in place of the interpreter.
// The compiled module shares the renderer's memory and calls back into it.

export type CompiledLogicSession = {
  jit_compile(): Uint8Array;
  jit_generation(): number;
  jit_context(): Uint32Array;
  jit_install(generation: number, entry: number, tableIndex: number): boolean;
  jit_reset(): void;
};

const HOST_IMPORTS = ['pow', 'mem_get', 'mem_set', 'mem_get_shifted', 'mem_set_shifted', 'sin', 'cos', 'tan', 'log', 'eval', 'rem', 'draw'];

/** The reply a renderer that faulted while running compiled chart logic gives from then on. */
export const COMPILED_LOGIC_FAULT = 'Compiled chart logic stopped the renderer.';

/** A WebAssembly trap leaves the session unusable; only a fresh renderer recovers. */
export function isCompiledLogicFault(error: unknown, compiledCallbacks: number): boolean {
  return compiledCallbacks > 0 && error instanceof WebAssembly.RuntimeError;
}

/** Table slots are reused, so that replaced modules can be collected. */
const slots: number[] = [];

export function removeCompiledLogic(session: CompiledLogicSession, wasm: Record<string, unknown>): void {
  session.jit_reset();
  const table = wasm.__indirect_function_table as WebAssembly.Table | undefined;
  for (const slot of slots) table?.set(slot, null);
}

/** Returns the number of callbacks now compiled; 0 if the engine changed meanwhile. */
export async function installCompiledLogic(
  session: CompiledLogicSession,
  wasm: Record<string, unknown>,
  module: Uint8Array,
  generation: number
): Promise<number> {
  const table = wasm.__indirect_function_table as WebAssembly.Table | undefined;
  const memory = wasm.memory as WebAssembly.Memory | undefined;
  if (!table || !memory) throw new Error('This renderer build does not support compiled chart logic.');
  const env: Record<string, unknown> = { memory };
  for (const name of HOST_IMPORTS) env[`host_${name}`] = wasm[`sono_jit_${name}`];
  const { instance } = await WebAssembly.instantiate(module as BufferSource, { env: env as WebAssembly.ModuleImports });
  if (session.jit_generation() !== generation) return 0;
  const [context, drawOffset, evaluationLimit] = session.jit_context();
  const exports = instance.exports as Record<string, unknown>;
  (exports.slab_temp_base as WebAssembly.Global).value = context;
  (exports.draw_args_base as WebAssembly.Global).value = context + drawOffset;
  (exports.eval_limit as WebAssembly.Global).value = evaluationLimit;
  let installed = 0;
  for (const [name, value] of Object.entries(exports)) {
    if (!name.startsWith('cb_')) continue;
    slots[installed] ??= table.grow(1);
    table.set(slots[installed], value as (...args: never[]) => unknown);
    if (session.jit_install(generation, Number(name.slice(3)), slots[installed])) installed += 1;
  }
  return installed;
}
