# Sono-Renderer Runtime Hierarchical Organization Map

> **Status:** Authoritative maintenance convention & staged structural migration plan (read-only audit complete).
> **Core `#[path]` rule:** Keep top-level entry files (`src/experimental_vm.rs`, `src/runtime.rs`, `src/watch_runtime.rs`) in place so `web/crates/renderer-core/src/lib.rs` requires **zero** edits, and declare every child module with an explicit `#[path = "<dir>/<child>.rs"]` so both desktop and `wasm32` compile the exact same source files.

## 1. Current File-Size Snapshot

| Lines | File | Role | Action |
| ---: | --- | --- | --- |
| 6,193 | `src/runtime/tests.rs` | 181 `#[test]` cases across ~50 inline `mod *_tests` | Split into `src/runtime/tests/` (Stage 2) |
| 5,545 | `src/sono_gcc.rs` | Native C/DLL compiler, codegen, ABI, CFG emitter, cache, tests | Split into `src/sono_gcc/` (Stage 4) |
| 2,536 | `src/watch_runtime.rs` | Host loop & checkpoints (`bindings`, `parallel`, `profile`, `replay`, `tests` in `src/watch_runtime/`) | Stage 3 **complete** |
| 4,406 | `src/runtime.rs` | Primary production interpreter `WatchVm` (`eval`, `eval_function`, `eval_compiled*`) | Keep `eval`; optionally extract `eval_function`/`eval_compiled` (Stage 5) |
| 44 | `src/experimental_vm.rs` | Thin hub + re-exports (`bezier`, `bulk`, `dispatch`, `integer`, `linalg`, `memory`, `mode`, `registry`, `scalar_math`, `tests` in `src/experimental_vm/`) | Stage 1 **complete** |
| 2,332 | `web/crates/renderer-core/src/watch_wasm_jit.rs` | Cohesive Watch-to-WASM bytecode JIT | Keep cohesive |
| 2,228 | `src/runtime/display_list.rs` | Non-VM display list, skin draws, PPM, `QuadInverse` | Keep as-is (optional test split later) |
| 729 | `src/runtime/memory.rs` | Memory partition & dense/sparse COW | Keep as-is |
| 591 | `src/legacy_memory_oracle.rs` | `#[cfg(test)]` memory oracle | Keep as-is |
| 102–405 | `runtime/{helpers,events,op_policy,timing,compiled_graph,easing}.rs`, `watch*.rs` | Cohesive leaf modules | Keep as-is |

## 2. Target Hierarchical Directory Layout

```text
src/
├── experimental_vm.rs              # Thin hub + pub use re-exports (#[path] stable)
├── experimental_vm/
│   ├── mode.rs                     # RuntimeMode, ENV_EXTENDED_OVERRIDES, resolve_runtime_mode
│   ├── registry.rs                 # InstructionCategory, ExperimentalInstructionMeta, lookup
│   ├── dispatch.rs                 # eval_experimental_{scalar,memory}_op, validation
│   ├── memory.rs                   # ExperimentalMemory, ExperimentalSnapshot, fuel/limits
│   ├── scalar_math.rs              # FP64 scalar, trig/hyperbolic, combinatorics, angles
│   ├── bezier.rs                   # Bézier evaluation & custom easing
│   ├── bulk.rs                     # bulk_*, reduce_*, prefix_sum, array_*
│   ├── integer.rs                  # int_*, bit_*, shift/rotate, popcount/clz/ctz
│   ├── linalg.rs                   # vec3/mat4/quat
│   └── tests.rs                    # Unit tests
├── runtime.rs                      # WatchVm struct, execute(), primary eval()
├── runtime/
│   ├── compiled_graph.rs, display_list.rs, easing.rs, events.rs, helpers.rs, memory.rs, op_policy.rs, timing.rs
│   ├── eval_function.rs            # Stage 5 (optional)
│   ├── eval_compiled.rs            # Stage 5 (optional)
│   └── tests/                      # Stage 2: memory_and_policy, math_ops, control_flow, host_and_draw
├── watch_runtime.rs                # WatchRuntime struct, checkpoints, frame()
├── watch_runtime/                  # Stage 3: replay, profile, parallel, bindings, tests
├── sono_gcc.rs                     # Public API, coverage, precompile entrypoints (desktop-only)
└── sono_gcc/                       # Stage 4: codegen, cache, abi, cfg_emitter, tests
```

## 3. Staged Behavior-Preserving Migration Order
1. **Stage 1 (complete):** `src/experimental_vm/` (mode, registry, dispatch, memory, scalar_math, bezier, bulk, integer, linalg, tests). Zero new instructions, zero behavior changes.
2. **Stage 2:** `src/runtime/tests/` (split 6,193-line test monolith into domain files; zero production binary/WASM impact).
3. **Stage 3 (complete):** `src/watch_runtime/` (`tests.rs`, `parallel.rs`, `profile.rs`, `replay.rs`, `bindings.rs`).
4. **Stage 4:** `src/sono_gcc/` (`tests.rs`, `cache.rs`, `abi.rs`, `cfg_emitter.rs`, `codegen.rs` — desktop-only).
5. **Stage 5 (optional):** `src/runtime/{eval_function,eval_compiled}.rs`, keeping `WatchVm::eval` in `src/runtime.rs` as the fallback implementation.

## 4. Permanent Maintenance Conventions
- Place new functions inside their cohesive functional module; do not grow root hubs, dispatchers, or miscellaneous helper files into monoliths.
- Extend existing subsystems rather than duplicating helpers across desktop and browser.
- Introduce nested directories only when a subsystem holds multiple distinct responsibilities (no trivial single-wrapper dirs).
- Keep `#[path]` declarations explicit for every submodule compiled into `web/crates/renderer-core`.
- Keep tests aligned with their owning subsystem and preserve independent oracle/parity/benchmark suites.
