# Performance investigation ledger

Opened 2026-12-27. Prior measurements and rejected experiments live in
[PERFORMANCE.md](PERFORMANCE.md); this ledger does not repeat them. No
optimization from this workstream has been implemented yet, and no new baseline
has been measured: timing runs wait for a host with no concurrent builds.

## Confirmed by recorded measurements (not re-measured)

- DisplayHolic native export is Watch-VM bound: 5.452 ms/frame Watch and draw
  preparation against 0.032 ms/frame encoder lock wait.
- Horizon and Larp direct NVENC exports are encoder bound (lock wait
  1.3-1.7 ms/frame).
- Recorded native runs almost all used `--no-ui`, so HUD cost has no baseline.

## Open hypotheses, in investigation order

| # | Hypothesis | First measurement |
| --- | --- | --- |
| P1 | The combo clipping fix enlarged combo HUD surfaces and so added GPU blur cost (full-surface separable passes, `src/gpu_render.rs` effect passes) | Before/after export with UI on: `ee1d976` build against the working tree, same chart, at least 5 runs each |
| P2 | Interpreter string-dispatch fallback (`WatchOp::Generic`) is a material share of evaluations | `run-watch --profile --no-vm-accounting`: `dispatches` / `evals` on DisplayHolic and Horizon |
| P3 | MV decode drops to software whenever the MV needs scaling (`src/export_mv.rs`, `use_cuda` requires no scaling) | MV dimensions against output size, then `--profile` with MV on and off |
| P4 | Post-render SFX mix and the Annex-B temporary-file remux add fixed finalization time | `--profile` "Post-render audio preparation" and "FFmpeg finalization", 5 runs |
| P5 | Per-frame UI state clones (`src/offline.rs`, `global_memory`, `ui_gameplay_state`) | `--profile` default UI against `--no-ui` |

P2 changes to the interpreter must preserve established semantics (checked against the Testing VM) and follow
the downstream sync list in `AGENTS.md`. No new VM instructions.

## Browser

Recorded (PERFORMANCE.md, one Edge fixture, older instrumented build): export
waits on the video encoder queue for about 4.6-4.9 s of a 9-9.5 s run. The
chosen encoder configuration was not recorded. No current-source baseline
exists.

| # | Hypothesis or gap | First step |
| --- | --- | --- |
| B1 | Encoder backpressure is still the limit (`worker-export.ts`, queue cap 8) | Record chosen codec and acceleration and time blocked on the queue; then matched `prefer-hardware` / `no-preference` runs |
| B2 | The committed WASM may not be `wasm-opt`ed: the step runs only if `WASM_OPT_JS_PATH` is set and the manifest records nothing | Check the artifact, then compare an `-O3` build in a separate snapshot |
| B3 | The CPU path converts RGB to RGBA per pixel in JavaScript (`renderer.worker.ts`, `bitmapFromRgb`) | `transferToBitmapMs` diagnostic; a WASM RGBA output must stay bit-exact |
| B4 | FFmpeg WASM post-processing holds several full copies of input and output | Peak memory and wall time on a long MP4 export |
| B5 | Export creates a second WASM session and reloads every resource | Stage timers; any change is architectural and needs a proposal |

Harness limits: `web/scripts/browser-export-check.mjs` drives headless Edge
with the Horizon fixture only; the Firefox harness records no export timing.

## Rejected previously (see PERFORMANCE.md)

SSSE3 RGB unpacker, 1 MiB anonymous pipe, GPU NV12 conversion (tolerance),
NVENC `-preset p1` (difference), RGBA transport, pipeline depth 4, Sono-GCC as
default, Vulkan-to-CUDA hwmap.

## Missing instrumentation

No GPU timestamp queries, VRAM sampling or allocation profiling exist in-tree.
`run-watch` keeps VM accounting on unless `--no-vm-accounting` is passed.

## Fixtures

Present: SIGNAL, DisplayHolic, Horizon, Larp 64x, Baumkuchen, several MV charts.
Not found locally: What's Up? Pop!.

## Before/after results

None yet.

## Scope

Application-wide (owner, 2026-12-27): rendering, GPU use, encoding, decoding,
audio, resource management, memory, startup, frontend responsiveness and the
export pipeline. VM benchmarks are coordinated with these and recorded here;
VM acceptance alone does not complete the performance campaign. Correctness,
output quality, feature parity and existing performance must be preserved.

## Firefox export measurement (owner, 2026-12-27)

Existing campaign order; not a release blocker. Measure on an otherwise idle
machine. Record Firefox version, hardware, codec, export settings, stage timings
and comparable Chromium results. Investigate encoder queue behavior from
measurements without assuming it is the bottleneck. No Firefox-specific
optimization before a baseline exists.
