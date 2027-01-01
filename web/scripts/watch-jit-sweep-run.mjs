// Runs the wide Watch-to-WASM JIT comparison emitted by the renderer-core test
// `emits_sweep_parity_test_module` and checks every callback's result bits.
//
// Usage:
//   node web/scripts/watch-jit-sweep-run.mjs [path/to/parity-sweep-manifest.json] [--require]
// Without --require, a missing manifest is reported as SKIPPED and exits 0.

import { readFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const manifestPath = path.resolve(
  args.find((a) => !a.startsWith("--")) ??
    path.join(here, "..", "..", "artifacts", "native-export-cycle", "browser-vm-profile", "parity-sweep-manifest.json"),
);

if (!existsSync(manifestPath)) {
  console.log(`SKIPPED watch-jit-sweep-run: ${manifestPath} not found`);
  process.exit(args.includes("--require") ? 1 : 0);
}

const manifest = JSON.parse(await readFile(manifestPath, "utf8"));
const module = await WebAssembly.compile(await readFile(path.join(path.dirname(manifestPath), manifest.wasm)));

// Temporary Memory only: the sweep addresses nothing else. Every memory case
// seeds its slot first, so one instance serves all cases.
function imports(memory) {
  const store = new Map();
  const unexpected = (name) => () => {
    throw new Error(`unexpected host import call: ${name}`);
  };
  const env = {
    memory,
    host_mem_get: (block, index) => store.get(`${block}:${index}`) ?? 0,
    host_mem_set: (block, index, value) => {
      store.set(`${block}:${index}`, Math.fround(value));
      return value;
    },
    host_rem: (a, b) => (Math.abs(a) < Math.abs(b) ? a : Math.fround(a - Math.trunc(a / b) * b)),
  };
  for (const name of ["pow", "mem_get_shifted", "mem_set_shifted", "sin", "cos", "tan", "log", "eval", "draw"]) {
    env[`host_${name}`] = unexpected(name);
  }
  return { env };
}

const view = new DataView(new ArrayBuffer(4));
const bits = (value) => {
  view.setFloat32(0, value);
  return view.getUint32(0).toString(16).padStart(8, "0");
};
const isNaNBits = (hex) => Number.isNaN((view.setUint32(0, parseInt(hex, 16)), view.getFloat32(0)));

const failures = [];
const memory = new WebAssembly.Memory({ initial: 1 });
const { exports } = await WebAssembly.instantiate(module, imports(memory));
const result = new Float32Array(memory.buffer, 0, 1);
for (const c of manifest.cases) {
  let actual;
  try {
    const status = exports[c.export]();
    actual = result[0];
    if (status !== 0) {
      failures.push(`${c.name}: status ${status}`);
      continue;
    }
  } catch (error) {
    failures.push(`${c.name}: ${error.message}`);
    continue;
  }
  const same = Number.isNaN(actual) ? isNaNBits(c.bits) : bits(actual) === c.bits;
  if (!same) failures.push(`${c.name}: expected bits ${c.bits}, got ${bits(actual)} (${actual})`);
}
console.log(`watch-jit-sweep-run: ${manifest.cases.length} cases, ${failures.length} failure(s)`);
for (const failure of failures.slice(0, 60)) console.log(`  ${failure}`);
process.exit(failures.length ? 1 : 0);
