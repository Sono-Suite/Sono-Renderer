// Executes the WASM JIT findings parity module against the Testing VM finding expectations.
//
// The module and its manifest are emitted by the renderer-core test
// `emits_findings_parity_test_module` (web/crates/renderer-core/src/watch_wasm_jit.rs).
// The graphs mirror the B2-D*, B4-DV* and B5-DV* cases of
// tests/reference_vm/findings_dispositions.rs. Expected values come only from that Testing
// VM registry (copied into the manifest and checked by the root-crate test
// `findings_jit_manifest_matches_testing_vm`). They are never taken from JIT output.
//
// Each case runs in a fresh module instance, so no state carries between cases (the Testing
// VM starts every case from empty memory).
//
// Known lists are explicit. A mismatch that is not listed fails the run. A listed entry
// that no longer reproduces (agreeing case, changed observed value, now-compiled callback or
// missing case) also fails the run, so the list cannot go stale silently.
//
// Usage:
//   node web/scripts/watch-jit-findings-run.mjs [path/to/parity-findings-manifest.json] [--require]
// Without --require, a missing manifest is reported as SKIPPED and exits 0.

import { readFile, mkdir, appendFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, "..", "..");
const defaultManifest = path.join(
  repoRoot,
  "artifacts",
  "native-export-cycle",
  "browser-vm-profile",
  "parity-findings-manifest.json",
);

const args = process.argv.slice(2);
const require = args.includes("--require");
const manifestPath = path.resolve(args.find((a) => !a.startsWith("--")) ?? defaultManifest);

// Confirmed JIT divergences from the Testing VM expectation, observed on the emitted module
// (VM-DISP-02). `actual` is the observation string built by the runner (`status=0 value=...`
// or `bridge=<host import>/<operand count>`); a changed observation fails the run.
const KNOWN_DIVERGENCES = [
  {
    finding: "B2-D1",
    name: "divide_by_zero_positive",
    actual: "status=0 value=NaN",
    reason: "JIT returns NaN for a zero divisor; the Testing VM expects +Infinity (binary32 IEEE). Same operation as the existing runner's div_zero entry",
  },
  {
    finding: "B2-D1",
    name: "divide_by_zero_negative",
    actual: "status=0 value=NaN",
    reason: "JIT returns NaN for a zero divisor; the Testing VM expects -Infinity",
  },
  {
    finding: "B2-D2",
    name: "unlerp_equal_bounds_gives_positive_infinity",
    actual: "status=0 value=NaN",
    reason: "JIT returns NaN for Unlerp with equal bounds; the Testing VM expects +Infinity",
  },
  {
    finding: "B2-D3a",
    name: "min_nan_left_returns_other_operand",
    actual: "status=0 value=NaN",
    reason: "JIT Min returns NaN when the left operand is NaN; the Testing VM ignores the NaN and returns 2",
  },
  {
    finding: "B2-D3a",
    name: "min_nan_right_returns_other_operand",
    actual: "status=0 value=NaN",
    reason: "JIT Min returns NaN when the right operand is NaN; the Testing VM returns 2",
  },
  {
    finding: "B2-D4",
    name: "clamp_reversed_bounds_follow_branch_order",
    actual: "status=0 value=0",
    reason: "JIT Clamp with reversed bounds returns 0; the Testing VM follows the branch order and returns the lower argument 10",
  },
  {
    finding: "B4-DV1",
    name: "copy_returns_zero_and_copies_range",
    actual: "status=0 value=10000",
    reason: "JIT lowers Copy to a pass-through of its first operand: no memory is copied and the source block id is returned; the Testing VM returns 0 and copies the range",
  },
  {
    finding: "B4-DV2",
    name: "increment_pre_returns_old_value",
    actual: "status=0 value=6",
    reason: "JIT IncrementPre returns the new value (6); the Testing VM expects the old value (5). Conflicts with the existing runner's inc_pre_post expectation (Pre returns new), which is not a Testing VM expectation",
  },
  {
    finding: "B4-DV2",
    name: "increment_post_returns_new_value",
    actual: "status=0 value=5",
    reason: "JIT IncrementPost returns the old value (5); the Testing VM expects the new value (6). Mirror of increment_pre_returns_old_value",
  },
  {
    finding: "B4-DV3",
    name: "get_shifted_uses_stride",
    actual: "bridge=host_mem_get_shifted/3",
    reason: "JIT lowers GetShifted to host_mem_get_shifted with 3 operands; the stride operand (4th) is not passed. Production (src/runtime.rs) and the Testing VM take 4 operands",
  },
  {
    finding: "B4-DV4",
    name: "set_shifted_writes_value_at_shifted_index",
    actual: "bridge=host_mem_set_shifted/4",
    reason: "JIT lowers SetShifted to host_mem_set_shifted with 4 operands; the value operand (5th) is not passed. Production and the Testing VM take 5 operands",
  },
  {
    finding: "B4-DV4",
    name: "set_add_shifted_reads_value_argument",
    actual: "bridge=host_mem_get_shifted/3+host_mem_set_shifted/4",
    reason: "JIT lowers SetAddShifted through the same 3- and 4-operand host bridges; the stride and value operands are not passed",
  },
  {
    finding: "B4-DV5",
    name: "set_add_reads_old_value_before_value_operand",
    actual: "status=0 value=20",
    reason: "JIT reads the old cell after the value operand has run (10 + 10 = 20); the Testing VM reads the old value first (3 + 10 = 13)",
  },
  {
    finding: "B5-DV1",
    name: "and_returns_last_operand_value",
    actual: "status=0 value=1",
    reason: "JIT And lowers to truthiness and returns 1; the Testing VM returns the last operand value 5",
  },
  {
    finding: "B5-DV2",
    name: "or_returns_first_nonzero_operand",
    actual: "status=0 value=1",
    reason: "JIT Or lowers to truthiness and returns 1; the Testing VM returns the first non-zero operand 3",
  },
  {
    finding: "B5-DV4",
    name: "jumploop_invalid_selector_returns_zero",
    actual: "status=0 value=7",
    reason: "JIT JumpLoop returns the selector value 7 when no branch matches; the Testing VM returns 0",
  },
];

// Callbacks the JIT does not compile (recorded by the emitter as compiled: false). Listed with
// the unsupported op reported by the emitter. Not a semantic verdict on the JIT.
const KNOWN_NOT_COMPILED = [];

const SCOPE_FINDINGS = new Set([
  "B2-D1",
  "B2-D2",
  "B2-D3a",
  "B2-D4",
  "B2-D5",
  "B4-DV1",
  "B4-DV2",
  "B4-DV3",
  "B4-DV4",
  "B4-DV5",
  "B5-DV1",
  "B5-DV2",
  "B5-DV3",
  "B5-DV4",
]);

function formatValue(value) {
  if (Number.isNaN(value)) return "NaN";
  if (value === Infinity) return "Infinity";
  if (value === -Infinity) return "-Infinity";
  return String(value);
}

function parseExpected(value) {
  if (typeof value === "number") return value;
  if (value === "Infinity") return Infinity;
  if (value === "-Infinity") return -Infinity;
  if (value === "NaN") return NaN;
  throw new Error(`unknown expected token ${JSON.stringify(value)}`);
}

function sameNumber(actual, expected) {
  if (Number.isNaN(expected)) return Number.isNaN(actual);
  if (!Number.isFinite(expected)) return actual === expected;
  return Math.fround(actual) === Math.fround(expected);
}

function hostImports(memory, bridgeCalls) {
  // Sparse host memory: block:index -> value, unwritten slots read as 0.
  // Shifted host-bridge imports do not model a value. They record the operand count the JIT
  // emitted and return 0, so a case that reaches them is reported by that observation.
  const store = new Map();
  const key = (block, index) => `${block}:${index}`;
  const f = Math.fround;
  const unsupported = (name) => () => {
    throw new Error(`unexpected host import call: ${name}`);
  };
  const bridge = (name) => (...operands) => {
    bridgeCalls.push(`${name}/${operands.length}`);
    return 0;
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
      host_mem_get_shifted: bridge("host_mem_get_shifted"),
      host_mem_set_shifted: bridge("host_mem_set_shifted"),
      host_sin: (x) => f(Math.sin(x)),
      host_cos: (x) => f(Math.cos(x)),
      host_tan: (x) => f(Math.tan(x)),
      host_log: (x) => f(Math.log(x)),
      host_call: unsupported("host_call"),
    },
  };
}

async function appendSkip(message) {
  const target = process.env.CARGO_TARGET_DIR ?? path.join(repoRoot, "target");
  await mkdir(target, { recursive: true });
  await appendFile(path.join(target, "test-skips.log"), `SKIPPED ${message}\n`);
}

function findKnown(list, finding, name) {
  return list.find((k) => k.finding === finding && k.name === name);
}

async function main() {
  if (!existsSync(manifestPath)) {
    const message = `watch-jit-findings-run: ${manifestPath} not found (run emits_findings_parity_test_module first)`;
    if (require) {
      console.error(message);
      process.exitCode = 1;
      return;
    }
    console.log(`SKIPPED ${message}`);
    await appendSkip("watch-jit-findings-run: findings parity manifest not found");
    return;
  }

  const manifest = JSON.parse(await readFile(manifestPath, "utf8"));
  if (manifest.schema !== "watch-jit-findings-manifest-v1") {
    throw new Error(`unsupported manifest schema ${manifest.schema}`);
  }
  const wasmPath = path.join(path.dirname(manifestPath), manifest.wasm);
  const module = await WebAssembly.compile(await readFile(wasmPath));

  const failures = [];
  const lines = [];
  let pass = 0;
  let known = 0;
  let notCompiled = 0;
  const seen = new Set();

  for (const c of manifest.cases) {
    const id = `${c.finding} ${c.name}`;
    seen.add(`${c.finding}\u0000${c.name}`);
    if (!SCOPE_FINDINGS.has(c.finding)) {
      failures.push(`${id}: finding outside the JIT parity scope`);
      continue;
    }
    const expected = parseExpected(c.expected);
    const knownNc = findKnown(KNOWN_NOT_COMPILED, c.finding, c.name);
    const knownDiv = findKnown(KNOWN_DIVERGENCES, c.finding, c.name);

    if (!c.compiled) {
      if (knownNc && knownNc.unsupported_op === c.unsupported_op) {
        notCompiled += 1;
        lines.push(`NOT-COMPILED    ${id} [${c.unsupported_op}]`);
      } else {
        failures.push(`${id}: not compiled (unsupported op ${c.unsupported_op}) and not listed`);
        lines.push(`FAIL            ${id}: not compiled, unsupported op ${c.unsupported_op}`);
      }
      if (knownDiv) failures.push(`${id}: divergence listed for a case that is not compiled`);
      continue;
    }
    if (knownNc) {
      failures.push(`${id}: listed as not compiled but now compiles (stale entry)`);
    }

    const bridgeCalls = [];
    const instance = await WebAssembly.instantiate(module, hostImports(new WebAssembly.Memory({ initial: 1 }), bridgeCalls));
    const exp = instance.exports;
    let actual;
    let status;
    let error;
    const fn = exp[c.export];
    if (typeof fn !== "function") {
      error = `missing export ${c.export}`;
    } else {
      try {
        status = fn();
        actual = exp.result.value;
      } catch (e) {
        error = String(e && e.message ? e.message : e);
      }
    }

    const bridged = bridgeCalls.length > 0;
    const matches = error === undefined && status === 0 && !bridged && sameNumber(actual, expected);
    // The observed value is what a known-divergence entry must reproduce.
    const observed = error !== undefined
      ? `error=${error}`
      : bridged
        ? `bridge=${bridgeCalls.join("+")}`
        : `status=${status} value=${formatValue(actual)}`;
    const detail = error
      ? `error: ${error}`
      : bridged
        ? `reached ${bridgeCalls.join(", ")} (expected ${formatValue(expected)})`
        : `status=${status} actual=${formatValue(actual)} expected=${formatValue(expected)}`;

    if (matches) {
      if (knownDiv) {
        failures.push(`${id}: agrees with the Testing VM but is listed as a divergence (stale entry)`);
        lines.push(`STALE           ${id}: ${detail}`);
      } else {
        pass += 1;
        lines.push(`PASS            ${id}`);
      }
    } else if (knownDiv) {
      if (knownDiv.actual === observed) {
        known += 1;
        lines.push(`KNOWN-DIVERGE   ${id}: ${detail} [${knownDiv.reason}]`);
      } else {
        failures.push(`${id}: observed ${observed} differs from the listed ${knownDiv.actual}`);
        lines.push(`FAIL            ${id}: ${detail} (listed observation ${knownDiv.actual})`);
      }
    } else {
      failures.push(`${id}: new divergence ${detail}`);
      lines.push(`FAIL            ${id}: ${detail}`);
    }
  }

  for (const k of KNOWN_DIVERGENCES) {
    if (!manifest.cases.some((c) => c.finding === k.finding && c.name === k.name)) {
      failures.push(`known divergence ${k.finding} ${k.name} has no case (stale entry)`);
    }
  }
  for (const k of KNOWN_NOT_COMPILED) {
    if (!manifest.cases.some((c) => c.finding === k.finding && c.name === k.name)) {
      failures.push(`known not-compiled ${k.finding} ${k.name} has no case (stale entry)`);
    }
  }

  console.log(lines.join("\n"));
  console.log(
    `\nwatch-jit-findings-run: ${manifest.cases.length} cases, ${pass} pass, ${known} known divergence(s), ${notCompiled} not compiled (listed), ${failures.length} failure(s)`,
  );
  for (const f of failures) console.log(`  failure: ${f}`);
  if (failures.length > 0) process.exitCode = 1;
}

await main();
