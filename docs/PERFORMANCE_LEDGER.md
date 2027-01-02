# Performance investigation ledger

Opened 2026-12-27. Prior measurements and rejected experiments live in
[PERFORMANCE.md](PERFORMANCE.md); this ledger does not repeat them. No
optimization from this workstream has been implemented yet, and no new baseline
has been measured: timing runs wait for a host with no concurrent builds.

> **Note (2026-12-28):** the sentence above is superseded for one item. The
> Watch parallel stage gates were adopted (section "Parallel gates re-measured and
> adopted" below) and are in source: `src/watch_runtime/parallel.rs` uses 64
> entities and 32 callbacks with four or more workers, and 192 and 128 with fewer.
> The "Before/after results: None yet" line below also predates that section. The
> hypothesis table is unchanged.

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

## Native export: v1.1.2 against dev (2026-12-27)

v1.1.2 (`bfc66c76`) and dev (`f405ffbb`), release builds, rustc 1.98.1, i7-12700KF,
RTX 3070 and RTX 3050 present (driver 32.0.16.1692; adapter in use not recorded).
Interleaved runs on an otherwise idle session, one warmup then five measured,
default interpreter. Reported "execution" seconds, median (min to max).

| Workload | v1.1.2 | dev | Median change |
| --- | --- | --- | --- |
| larp 64x, wgpu, 1080p60, 8 s | 4.467 (4.427 to 4.497) | 4.463 (4.407 to 4.485) | -0.1% |
| larp 64x, cpu, 720p60, 3 s | 20.920 (20.883 to 21.030) | 20.977 (20.860 to 21.003) | +0.3% |
| Baumkuchen, wgpu, 1080p60, 8 s | 4.657 (4.607 to 4.663) | 4.674 (4.663 to 4.703) | +0.4% |

Result: pass for these three workloads. The two builds do not render identical
frames (intentional fixes in between). Not covered: memory, startup, Sono-GCC,
MV against v1.1.2, desktop UI and browser.

Peak working set of the renderer process (child processes excluded), larp 64x,
1080p60, 3 s, three runs each, sampled every 100 ms, MiB, median (min to max):
wgpu v1.1.2 716 (712 to 754), dev 716 (711 to 751); cpu v1.1.2 461 (459 to 462),
dev 460 (457 to 460). No change.

## Production Watch VM: baseline and rejected parallel-threshold candidate (2026-12-27)

Source `9a79cdfb` (dev, clean tree), rustc 1.98.1, cargo 1.98.1, release build.
Baseline binary `renderer.exe`: 108,506,112 bytes, SHA-256
`75fd3a2f8cfc5320f4ba9a98596c11eb74195a9676dc6a83b11d0f8215323aeb`.
Host: i7-12700KF (8 P-cores, 16 threads, 3.6 GHz nominal), 64 GiB RAM,
Windows 11. The host was not quiet: other desktop applications were running and
were left alone.

Measurement: `run-watch` on the Next Sekai Engine engine (`Next Sekai Engine.zip`)
with the `ProSeka Faithful 0.8.3.scp` skin, `--time 10.0 --advance-from-zero-fps 60`
(601 frames from zero, so preprocess and every frame are included),
`--no-ui --no-particles --no-sfx --no-bgm`. The metric is "Watch frame execution
elapsed", which covers VM callbacks and display-list construction. Raster, encode
and GPU time are excluded. One warmup, then five measured runs; median (min to
max) in ms.

Execution paths. Offline export sets `--no-vm-accounting` (`src/offline.rs`).
The compiled graph runs only with accounting off, because `execute` falls through
to `eval` otherwise, so the `no accounting` rows are the production path and the
`accounting on` row is the diagnostic default. The Sono-GCC rows ran through the
compiled Sono-GCC region path, and their logs contain no fallback messages. The
Sono-GCC cache was warm; the first cold compile (11.9 s on larp) is excluded.

| Chart (identity) | Mode | Median (min to max) |
| --- | --- | ---: |
| larp 64x (`larp 64x.json.gz`) | interpreter, accounting on (default) | 3365 (3278 to 3402) |
| larp 64x | interpreter, no accounting (compiled graph) | 495 (490 to 514) |
| larp 64x | sono-gcc, no accounting | 515 (501 to 544) |
| Baumkuchen x Retry Now (`Baumkuchen x Retry Now.json.gz`) | interpreter, accounting on | 3737 (3715 to 3769) |
| Baumkuchen | interpreter, no accounting (compiled graph) | 625 (612 to 647) |
| Baumkuchen | sono-gcc, no accounting | 615 (600 to 636) |

Spread ((max - min) / median) is 1.4% to 8.3%. The draw SHA-1 is identical across
modes for each chart (larp `0dcbe069...`, Baumkuchen `de5665c1...`).

Profile (single-frame `--profile`, compiled graph, Baumkuchen): a steady-state
frame takes about 0.8 to 1.1 ms, of which UpdateParallel is about 0.75 to 1.05 ms
for about 43k dispatches over 92 callbacks. `parallelCallbacks=0` and
`workerSlots=0`, so the stage ran sequentially under the parallel gates
(`MIN_PARALLEL_STAGE_ENTITIES` 192, `MIN_PARALLEL_BATCH_CALLBACKS` 128). The
one-time Preprocess pass takes about 61 ms on Baumkuchen (1,097 ordered callbacks)
and about 10 ms on larp. Sono-GCC gave no gain over the compiled graph (regions
average 2 to 4 nodes).

Candidate (implemented, measured, removed): lower the gates to
`MIN_PARALLEL_STAGE_ENTITIES = 64` and `MIN_PARALLEL_BATCH_CALLBACKS = 32` in
`src/watch_runtime/parallel.rs`. Interleaved baseline and candidate binaries,
compiled graph, one warmup and five measured runs, median (min to max) in ms:

| Chart | Baseline | Candidate | Change |
| --- | ---: | ---: | ---: |
| larp 64x | 513 (501 to 524) | 439 (431 to 450) | -14.4% |
| Baumkuchen | 622 (607 to 636) | 645 (617 to 660) | +3.7% |
| Paparazzi (Dubstep) (Slowed) | 1494 (1452 to 1518) | 1130 (1126 to 1214) | -24.4% |
| DisplayHolic full | 2803 (2788 to 2822) | 2389 (2377 to 2534) | -14.8% |
| Caseoh Ussewa | 966 (961 to 989) | 912 (902 to 919) | -5.6% |
| Sleeping City | 99 (95 to 114) | 98 (94 to 103) | -1.0% |

Output parity: `display-list.json` and the skin-textured `frame.ppm` are
byte-identical (SHA-256) between baseline and candidate on all six charts. Run
stdout differs only in callback-count diagnostics: with `--no-vm-accounting`, the
baseline logs `callbacks: 1` where the candidate logs the parallel callbacks (41
on larp), so the callback log is not equivalent between the two.

Result: not kept. Baumkuchen regressed by 3.7% at the median (ranges overlap),
which is above the 2 to 5% band that requires investigation under
`docs/SONO_VM_PERFORMANCE_REPORT.md`, and the callback-count diagnostic changed.
The gains are real on larp, Paparazzi and DisplayHolic. The next candidate is a
per-stage gate (for example keyed on the chart's active UpdateParallel count or
callback mix), with its own baseline and an investigation of the Baumkuchen loss.

Not measured: the browser Watch-to-WASM JIT (no timing runner exists; the
`web/scripts/watch-jit-*` runners are parity checks only). No GPU, raster or
encode time is included above.

### Parallel gates re-measured and adopted (2026-12-27)

With four or more workers the gates are now 64 entities and 32 callbacks; with
fewer they stay at 192 and 128. Interleaved runs, "Watch frame execution elapsed",
paired median change against `9a79cdfb`:

| Workers | larp 64x | Baumkuchen | Baumkuchen (second chart in that folder) | Runs |
| --- | ---: | ---: | ---: | ---: |
| 16 (automatic) | -14.3% | +2.1% | -36.2% | 7 |
| 16 (automatic, earlier 15-run set) | -15.2% | +1.3% | -36.5% | 15 |
| 4 | -14.2% | +0.6% | -29.2% | 7 |
| 2 (higher gates, unchanged behaviour) | -2.9% | +0.5% | -0.2% | 7 |

Lower gates at 2 workers measured +2.8% on Baumkuchen, hence the condition. The
small Baumkuchen difference at 16 workers is within build-to-build variation:
with `--watch-workers 1`, where no gate applies, the two binaries differed by -1.7%
to +1.4%. A 128-entity stage gate did not remove it and lost most of the larp gain.
A 5 s larp 720p60 wgpu export gave identical video and audio frame hashes with the
lower gates, and 3.78 s against 4.40 s (one run each).

## Phase A: v1.2.2 (dbca6302) against dev (a845b0bd) (2026-12-28)

Baseline: `artifacts/baseline-v1.3.0/bin/renderer-dbca6302.exe`, SHA-256
61341C9B...AB20. Current: `renderer.exe` built from `a845b0bd` with
`cargo +1.99.0 build --locked --release`, copied to
`artifacts/perf-phaseA-20261228/bin/renderer-a845b0bd.exe`, SHA-256
5695EF47...C3BC91. Both use rustc 1.99.0, the same inputs and the same host
(i7-12700KF, RTX 3070 and RTX 3050, driver 32.0.16.1692, Windows 11). Both report
version 1.2.2; identify builds by SHA-256. Every child process ran with a
per-binary LOCALAPPDATA and TEMP under `C:\sono-phaseA-20261228` (each with its
own copy of the managed FFmpeg 8.1), so the owner's caches and performance
history were not written (checked: no owner file changed). Host load was 2-8%
with no other renderer or build running. Variant order alternated each round to
cancel drift.

Export (`render-video`, Horizon, 1280x720, 30 fps, 5 s, CRF 23, interpreter,
`--no-ui`): 1 warm-up, then 5 measured rounds. Median (min to max) wall seconds.

| Workload | Baseline | Current | Median change | Peak WS (MiB) base / cur |
| --- | ---: | ---: | ---: | ---: |
| CPU | 9.379 (9.281 to 9.416) | 9.465 (9.404 to 9.747) | +0.9% | 51.2 / 52.6 |
| WGPU | 2.212 (2.171 to 2.397) | 2.336 (2.225 to 2.389) | +5.6% (see below) | 252.6 / 252.5 |
| CPU + MV (`TestingSuite/dreamer_recording.mp4`, 1170x2532 60 fps) | 10.075 (9.836 to 10.119) | 10.151 (10.061 to 10.171) | +0.8% | 80.1 / 80.2 |
| WGPU + MV | 3.704 (3.545 to 3.949) | 3.801 (3.631 to 4.182) | +2.6% | 272.3 / 270.5 |

Output identity: the MP4 SHA-256 and the decoded-frame hash are identical between
baseline and current in every measured round of all four workloads, and the
sizes match (1,428,609 / 1,900,991 / 2,650,831 / 3,141,633 bytes). PSNR between
the round-1 outputs is infinite (identical).

WGPU follow-up (the +5.6% was not trusted from five rounds):
- 15 alternating rounds, 5 s: baseline 2.213 (2.173 to 2.394), current 2.267 (2.201 to 2.477); median +2.4%, mean +2.3%.
- 30 s export, 5 alternating rounds: baseline 4.303 (4.229 to 4.316), current 4.202 (4.153 to 4.313); median -2.3%.
- One `--profile` pair (5 s): total export 1.992 s baseline, 1.950 s current; render phase 0.743 s and 0.690 s; no stage grew.

The gap is at most about 50 ms per process and turns negative at 30 s, so it reads as fixed per-process cost or run-order noise, not a per-frame regression. The stall watchdog (100 ms monitor tick) has no switch, so it was not isolated; no reproducible per-frame slowdown was found.

Performance benchmark (`performance benchmark`, `--warmup 1 --iterations 5 --compare-vm-gcc`, 3 alternating rounds = 15 measured samples per mode). Median execution ms (min to max):

| Backend | Mode | Baseline | Current | Change |
| --- | --- | ---: | ---: | ---: |
| CPU | interpreter | 8940.9 (8742 to 9040) | 8882.0 (8718 to 9158) | -0.7% |
| CPU | sono-gcc | 8927.6 (8746 to 9089) | 8798.7 (8663 to 9020) | -1.4% |
| WGPU | interpreter | 904.6 (820 to 1051) | 839.1 (752 to 1064) | -7.2% (noisy) |
| WGPU | sono-gcc | 859.4 (761 to 1105) | 884.1 (725 to 986) | +2.9% (noisy) |

run-watch Horizon t=10 (`scripts/benchmark_sono_gcc.ps1`, 3 alternating rounds x 5 runs per mode, Watch ms at 1 ms resolution): interpreter 19 / 19 (0%); sono-gcc 19 / 20 (+5%, which is one millisecond of quantization). Draw SHA-1 `10d402a9...` identical in every run of both builds.

Verdict: pass for CPU exports and the 30 s WGPU export; inconclusive for short WGPU exports (5 s: +2.4% over 15 rounds; with MV +2.6% over 5 rounds), about 50 to 100 ms per process. Recheck on the release candidate. Not covered by this run: AUTO-PLAY badge and overwrite checks (outside the measured export path), the desktop UI (`--no-ui` only), the browser, and GPU timestamps.

## Phase B: production bottleneck screen (2026-12-28)

No optimization was made. Measured for P2 on Horizon (current build,
`run-watch --profile --no-vm-accounting`, 10 s): 6,017 callbacks, 169,501
node evaluations, 73,922 compiled dispatches, 1,567 ordered callbacks,
0 parallel callbacks. The generic-op fallback (`WatchOp::Generic` routed to
`eval`, `src/runtime.rs`) has no counter in the tree, so its share is not
measured and P2 remains open. Changing it would mean adding instrumentation
first. P1 and P5 are UI and GPU paths outside `src/runtime*` and `src/sono_gcc*`.
Decision: nothing was changed in this pass, and no candidate met the bar
(reproducible gain above noise with identical draw hashes). Next step for P2:
count generic fallbacks in a throwaway instrumented build, then decide.

## Watch evaluation alignment with Sonolus 1.1.5 (2027-01-01)

Baseline `de6aec07` against the port including the math routines and resource
changes, release builds with cargo 1.99.0, `render-video` 60 s at 640x360,
`--no-mv --profile --profile-frames`, 5 alternating runs per build and mode.
Per-frame Watch ms, median of runs, first frame excluded, mean / slowest 1%:

| Chart | Interpreter before | Interpreter after | Sono-GCC before | Sono-GCC after |
| --- | --- | --- | --- | --- |
| DisplayHolic | 4.14 / 7.24 | 3.96 / 6.76 | 3.49 / 6.66 | 3.35 / 6.09 |
| bike (10 runs) | 8.94 / 27.45 | 8.61 / 26.45 | 4.91 / 13.99 | 4.80 / 13.79 |
| exorcist | 3.75 / 7.30 | 3.59 / 7.44 | 2.34 / 4.59 | 2.40 / 4.51 |
| Signal | 1.79 / 3.01 | 1.64 / 2.73 | 1.28 / 2.15 | 1.31 / 2.18 |
| DisplayHolic Dense x10 | 28.22 / 53.08 | 28.05 / 55.08 | 22.68 / 46.16 | 22.33 / 45.48 |
| Horizon dreamer | 0.27 / 0.47 | 0.27 / 0.46 | 0.23 / 0.44 | 0.22 / 0.39 |

Compile times are unchanged. Verdict: pass, no reproducible slowdown. The first
bike pass of 5 runs showed Sono-GCC slowest 1% at 15.13 / 16.29 ms, not reproduced
in 10 runs. Interpreter and Sono-GCC frames are identical to each other. Frames
differ from the baseline on all six charts: lossless renders show 48 to 559 of 720
frames differing, worst frame 59.75 dB PSNR (a few pixels), as expected from the
corrected binary32 results. Not covered: the browser build and GPU paths.
