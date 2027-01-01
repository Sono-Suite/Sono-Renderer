// Executes the Watch-to-WASM JIT parity module and checks every exported
// callback against independently written expected values.
//
// Expected values follow the Testing VM semantics in
// tests/reference_vm_oracle.rs (IEEE binary32 arithmetic, Sonolus v1.1.5 Frac,
// Sign, Round). They are NOT taken from the JIT output, and the JIT's own
// comments in watch_wasm_jit.rs are not used as expectations. Where the JIT
// disagrees with these values, the case is reported as a known discrepancy
// (listed in KNOWN_DIVERGENCES) and does not fail the run. Known discrepancies
// are reported, never fixed here: production fixes are a later phase.
// Not every expected value is independently established (see the evidence classes in
// docs/vm-conformance-matrix.json), so a discrepancy is not by itself a JIT defect.
//
// Usage:
//   node web/scripts/watch-jit-parity-run.mjs [path/to/parity-test.wasm] [--require]
// The module is produced by:
//   cargo test -p renderer-core --lib emits_live_execution_parity_test_module
// Without --require, a missing module is reported as SKIPPED and exits 0.

import { readFile, mkdir, appendFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, "..", "..");
const defaultWasm = path.join(
  repoRoot,
  "artifacts",
  "native-export-cycle",
  "browser-vm-profile",
  "parity-test.wasm",
);

const args = process.argv.slice(2);
const require = args.includes("--require");
const wasmPath = path.resolve(args.find((a) => !a.startsWith("--")) ?? defaultWasm);

// Expected results, keyed by the export name `cb_<root>` the JIT emits for each
// target. `root` is the node index in the parity graph (watch_wasm_jit.rs
// emits_live_execution_parity_test_module). Values use JS numbers; NaN and
// Infinity are written explicitly.
const EXPECTED = [
  { name: "add", root: 6, value: 5 },
  { name: "div_zero", root: 7, value: Infinity, note: "5 / 0 is +Inf under binary32 IEEE" },
  { name: "not_nan", root: 8, value: 0, note: "Not(+Inf) = 0" },
  { name: "if_nan", root: 9, value: 7, note: "If(+Inf, 7, 2): condition != 0 selects arg 1" },
  { name: "mod_neg", root: 10, value: 2, note: "Mod(-1, 3) = ((-1 % 3) + 3) % 3" },
  { name: "rem_neg", root: 11, value: -1, note: "Rem(-1, 3) truncated remainder" },
  { name: "switch_int", root: 12, value: 7, note: "discriminant 2 selects the third branch argument" },
  { name: "block_break1", root: 15, value: 7 },
  { name: "block_break2", root: 18, value: 3 },
  { name: "while_false", root: 20, value: 0 },
  { name: "dowhile_false", root: 21, value: 0 },
  // IncrementPre returns the value before the increment (official "Value before increment.");
  // node 23 is IncrementPost (mem 0 -> 1), node 24 is IncrementPre (mem 1 -> 2, returns 1).
  { name: "inc_pre_post", root: 25, value: 1 },
  { name: "dag_outlined", root: 31, value: 22 },
  // JumpLoop executes branch 0 (returns 1 -> branch 1), then branch 1 (the last branch), whose
  // result is returned (official JumpLoop: "Result of the branch_last"). Branch 1 returns 0.
  { name: "jumploop", root: 40, value: 0 },
  { name: "slab_rw", root: 45, value: 42.5 },
  { name: "slab_oob", root: 47, value: 0, note: "unwritten host memory reads as 0" },
  { name: "round_pos_half", root: 53, value: 0 },
  { name: "round_neg_half", root: 54, value: 0 },
  { name: "round_2_5", root: 55, value: 2 },
  { name: "round_neg_2_5", root: 56, value: -2 },
  { name: "round_below_half", root: 57, value: 0 },
  { name: "mod_zero", root: 58, value: NaN, note: "Mod(5, 0): remainder of 5 by 0 is NaN" },
  { name: "sign_neg", root: 60, value: -1 },
  { name: "sign_zero", root: 61, value: 0 },
  { name: "sign_nan", root: 62, value: 1, note: "argument is +Inf (node 7), Sign(+Inf) = 1" },
  { name: "frac_neg", root: 64, value: 0.25, note: "Frac(-3.75) = x - floor(x)" },
  { name: "lerp", root: 68, value: 25 },
  { name: "lerp_clamped", root: 69, value: 20 },
  { name: "unlerp", root: 71, value: 0.5 },
  { name: "unlerp_clamped", root: 73, value: 1 },
  { name: "remap", root: 76, value: 250 },
  { name: "remap_clamped", root: 77, value: 200 },
  // Divergence probes: each is an unlisted edge case of the Testing VM.
  { name: "unlerp_equal_bounds", root: 79, value: Infinity, note: "(15 - 10) / 0" },
  { name: "remap_equal_bounds", root: 80, value: Infinity, note: "from-bounds equal: t = +Inf" },
  { name: "min_nan", root: 81, value: 1, note: "Min(NaN, 1) = 1 (Rust f64::min ignores NaN)" },
  { name: "max_nan", root: 82, value: 1, note: "Max(NaN, 1) = 1 (Rust f64::max ignores NaN)" },
  { name: "clamp_reversed", root: 83, value: 20, note: "Clamp(15, 20, 10): x < lo selects lo" },
  { name: "rem_large_quotient", root: 85, value: 1, note: "1e8 rem 3" },
  { name: "mod_large_quotient", root: 86, value: 1, note: "1e8 mod 3" },
];

// Known discrepancies between the parity module and the Testing VM. Empty: the nine former
// entries (division by zero, Unlerp/Remap equal bounds, Min/Max NaN, reversed Clamp, large-quotient
// Rem/Mod) agree with the Testing VM after the VM-DISP fixes. Listing a new one requires a recorded reason.
const KNOWN_DIVERGENCES = {};

function sameNumber(actual, expected) {
  if (Number.isNaN(expected)) return Number.isNaN(actual);
  if (!Number.isFinite(expected)) return actual === expected;
  return Math.fround(actual) === Math.fround(expected);
}

function hostImports(memory) {
  // Sparse host memory: block:index -> value, unwritten slots read as 0.
  const store = new Map();
  const key = (block, index) => `${block}:${index}`;
  const f = Math.fround;
  const unsupported = (name) => () => {
    throw new Error(`unexpected host import call: ${name}`);
  };
  return {
    env: {
      memory,
      host_pow: (a, b) => f(Math.pow(a, b)),
      host_mem_get: (block, index) => store.get(key(block, index)) ?? 0,
      host_mem_set: (block, index, value) => {
        store.set(key(block, index), value);
        return value;
      },
      host_mem_get_shifted: unsupported("host_mem_get_shifted"),
      host_mem_set_shifted: unsupported("host_mem_set_shifted"),
      host_sin: (x) => f(Math.sin(x)),
      host_cos: (x) => f(Math.cos(x)),
      host_tan: (x) => f(Math.tan(x)),
      host_log: (x) => f(Math.log(x)),
      host_rem: (a, b) => (Math.abs(a) < Math.abs(b) ? a : Math.fround(a - Math.trunc(a / b) * b)),
      host_eval: unsupported("host_eval"),
      host_draw: unsupported("host_draw"),
    },
  };
}

async function appendSkip(message) {
  const target = process.env.CARGO_TARGET_DIR ?? path.join(repoRoot, "target");
  await mkdir(target, { recursive: true });
  await appendFile(path.join(target, "test-skips.log"), `SKIPPED ${message}\n`);
}

async function main() {
  if (!existsSync(wasmPath)) {
    const message = `watch-jit-parity-run: ${wasmPath} not found (run the renderer-core emitter test first)`;
    if (require) {
      console.error(message);
      process.exitCode = 1;
      return;
    }
    console.log(`SKIPPED ${message}`);
    await appendSkip(`watch-jit-parity-run: parity module not found`);
    return;
  }

  const bytes = await readFile(wasmPath);
  const memory = new WebAssembly.Memory({ initial: 1 });
  const module = await WebAssembly.compile(bytes);
  const instance = await WebAssembly.instantiate(module, hostImports(memory));
  const exp = instance.exports;

  let pass = 0;
  let known = 0;
  let failed = 0;
  const lines = [];
  for (const c of EXPECTED) {
    const exportName = `cb_${c.root}`;
    const fn = exp[exportName];
    let actual;
    let status;
    let error;
    if (typeof fn !== "function") {
      error = `missing export ${exportName}`;
    } else {
      try {
        // Every callback gets the whole budget: one run leaves nothing behind.
        exp.eval_limit.value = 1_000;
        for (let repeat = 0; repeat < 200; repeat += 1) fn();
        status = fn();
        actual = new Float32Array(memory.buffer, 0, 1)[0];
      } catch (e) {
        error = String(e && e.message ? e.message : e);
      }
    }

    const matches = error === undefined && status === 0 && sameNumber(actual, c.value);
    const detail = error
      ? `error: ${error}`
      : `status=${status} actual=${actual} expected=${c.value}`;
    if (matches) {
      pass += 1;
      lines.push(`PASS           ${c.name}`);
    } else if (KNOWN_DIVERGENCES[c.name]) {
      known += 1;
      lines.push(`KNOWN-DIVERGE  ${c.name}: ${detail} [${KNOWN_DIVERGENCES[c.name]}]`);
    } else {
      failed += 1;
      lines.push(`FAIL           ${c.name}: ${detail}${c.note ? ` (${c.note})` : ""}`);
    }
  }

  console.log(lines.join("\n"));
  console.log(
    `\nwatch-jit-parity-run: ${EXPECTED.length} cases, ${pass} pass, ${known} known divergence(s), ${failed} fail`,
  );
  if (failed > 0) process.exitCode = 1;
}

await main();
