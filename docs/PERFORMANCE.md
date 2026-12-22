# Performance audit

This is a bounded, workload-specific baseline, not a performance target or a
claim of general Sonolus conformance. No production code was changed. Source
review was at `b3ec6f0e9bcfa8ef04b1fba87e01ae00b7489308`; the existing
Windows release executable reports source `4700f05360a1`, with SHA-256
`389b29de9002329c2731e75ea32c12c535e0656b3469a7e0d05c6b62481ada55`.
It predates the documentation/merge commit, so results are not a new build of
the audited commit. The executable and private fixtures must be available to
reproduce these particular measurements.

## Measurements

On 2026-12-22, Windows 10.0.26300 x86-64, Intel Core i7-12700KF,
16 logical processors visible to Node, 68,546,084,864 bytes system RAM,
Node 24.21.0. The executable was built in release mode with Rust 1.99.0.
CPU PPM rendering was used at 1280x720; sequential Watch advancement used
60 fps to timestamp 10 seconds. Each chart ran four times: iteration 1 is a
warm-up and the following three are reported. Each iteration is a new process,
so warm-up does not preserve in-process caches. No GPU, audio, video encoder,
or browser was involved. These values include process startup and fixture
loading; they are not steady-state render FPS.

| Fixture | Direct time-10 process wall ms, runs 2–4 (median) | Sequential process wall ms, runs 2–4 (median) | Sequential Watch sweep seconds, runs 2–4 | Final sequential Watch frame ms, runs 2–4 |
|---|---|---|---|---|
| Horizon dreamer | 349.509, 352.297, 337.374 (349.509) | 414.054, 417.060, 404.917 (414.054) | 0.097, 0.090, 0.091 | 0.203, 0.135, 0.148 |
| larp 64x | 948.347, 967.741, 980.001 (967.741) | 1573.819, 1724.081, 1533.739 (1573.819) | 0.599, 0.673, 0.548 | 0.762, 0.962, 0.541 |
| Baumkuchen | 1095.789, 1092.630, 1109.609 (1095.789) | 1753.556, 1840.777, 1738.026 (1753.556) | 0.743, 0.782, 0.723 | 1.271, 1.290, 0.868 |

The direct case executes a request at 10 seconds; it is not an application
launch-to-interactive measurement. In the sequential case the final-frame
callback counts were 20, 55, and 92 respectively; the runtime entity counts
were 2,229, 647, and 3,615. Counts describe the harness report, not the total
callbacks over the sweep. Profile timings add instrumentation overhead and the
three charts differ in engine and resources, so differences cannot be ascribed
to chart complexity alone. The final PPM hashes were stable across all four
repetitions for each case. The reported Watch sweep has only millisecond-level
precision; it is not an independent measure of CPU raster time.

An export attempt at 640x360, 30 fps, 3 seconds, CPU, UI and BGM disabled,
did not reach rendering: the managed FFmpeg 8.1 dependency was unavailable
and its download was blocked. It produced no export or throughput measurement.
No conclusion about export speed follows. The diagnostic and raw JSON samples
are retained locally under ignored `artifacts/performance-audit-20261222/`;
they contain local fixture paths and are not portable release evidence.

Existing separately recorded scoring lookup measurements and their validation
are in [SCORING_STATE_AT_BENCHMARK.md](SCORING_STATE_AT_BENCHMARK.md).
They are lookup microbenchmarks, not Watch or export throughput. No new peak
RSS, VRAM, GPU submission/readback, encode/audio, browser startup, WebCodecs,
or full-export timings were available in this audit. No claims are made for
Linux, browser devices, or other Windows hardware.

## Reproduction

From the root, with Node and the existing portable executable and private
fixtures, run the following. `--runs 4` produces the warm-up plus three samples;
the harness's own four-run summary includes the warm-up, so calculate the
median from iterations 2–4. The harness writes one JSON report, creates and
deletes temporary PPMs one at a time, and hashes its executable and inputs.
Replace `OUT` with a dedicated evidence directory. Check free space before and
after; do not delete other people's fixtures, evidence, or build environments.

```powershell
$exe = 'target/release-acceptance-2026-12-21/release-stage/portable/Sono-Renderer.exe'
$out = 'artifacts/performance-audit-20261222'
$next = 'TestingSuite/Next Sekai Engine'
node scripts/benchmark_nse_preview.mjs --renderer $exe --engine 'TestingSuite/Horizon/Horizon.zip' --level 'TestingSuite/Horizon/dreamer.json.gz' --resources 'TestingSuite/Horizon/project(1).scp' --output $out --label horizon --runs 4 --time 10 --fps 60 --width 1280 --height 720
node scripts/benchmark_nse_preview.mjs --renderer $exe --engine "$next/engine/Next Sekai Engine.zip" --level "$next/levels/larp 64x/larp 64x.json.gz" --resources "$next/levels/larp 64x/ProSeka Faithful 0.8.4.scp" --output $out --label larp --runs 4 --time 10 --fps 60 --width 1280 --height 720
node scripts/benchmark_nse_preview.mjs --renderer $exe --engine "$next/engine/Next Sekai Engine.zip" --level "$next/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz" --resources "$next/levels/larp 64x/ProSeka Faithful 0.8.4.scp" --output $out --label baumkuchen --runs 4 --time 10 --fps 60 --width 1280 --height 720
```

The fixture-backed harness and optional export arguments are defined in
[benchmark_nse_preview.mjs](../scripts/benchmark_nse_preview.mjs). For
export use an installed supported FFmpeg, record the exact encoder and settings,
and verify and remove temporary video files even on failure. Hardware, GPU
driver/backend, source commit, fixture hashes, frame count, resolution, FPS,
audio/UI choices, warm-up and output destination belong with every result.

## Existing mechanisms and investigation points

- **Watch and callbacks:** [watch_runtime.rs](../src/watch_runtime.rs) records
  callback setup, evaluation, commits, copied memory entries, worker busy and
  scheduler waits; ordered and speculative paths preserve callback semantics.
  Compare profiling enabled and disabled before attributing costs to callbacks.
  The measured direct requests show substantial scheduling time in their
  final-frame profile, but do not establish an end-to-end bottleneck.
- **Sono-GCC:** [sono_gcc.rs](../src/sono_gcc.rs) provides opt-in compiled
  scalar regions, a compiler/cache identity, and ordered VM cuts and fallback
  for unsupported work. Separate cold compile, warm cache, native execution
  and VM cuts; these runs used the interpreter and do not measure GCC speedup.
- **Copies, allocation and synchronization:** Watch profiling exposes copied
  memory and parallel wait counters; browser frame and resource structures in
  [renderer.rs](../web/crates/renderer-core/src/renderer.rs) include reusable
  shared resources and owned frame data. Counters do not measure total heap
  allocations. An allocation profile and peak-memory measurement are needed
  before identifying a specific allocation bottleneck.
- **Raster and GPU:** [gpu_render.rs](../src/gpu_render.rs) has atlas and
  texture caches, readback buffers and device polling. Browser
  [webgpu.ts](../web/src/lib/renderer/webgpu.ts) caches textures and allows
  bounded deferred readback slots. GPU submission, wait, mapping and CPU
  unpack are distinct costs; none was measured here. CPU output and established
  GPU tolerances remain correctness references.
- **Audio and export:** [audio.rs](../src/audio.rs) caches decoded SFX and
  mixes PCM; [video_export.rs](../src/video_export.rs) supports a bounded
  Watch/render pipeline and records producer/consumer waits. Pipeline stage
  durations overlap and must not be added as wall time. The profiler in
  [profiling.rs](../src/profiling.rs) and records in
  [performance.rs](../src/performance.rs) already distinguish attribution
  from elapsed time. No audio or encode measurement succeeded here.
- **Browser:** [worker-export.ts](../web/src/lib/renderer/worker-export.ts)
  uses bounded WebCodecs queues and reports optional JS heap and WASM linear
  memory. These are not total process RAM or VRAM. Browser measurements need
  a named browser, device, encoder, output path and hardware acceleration state.

## Priorities for future authorized work

These are hypotheses, not demonstrated defects or permission to optimize.

| Priority | Investigation | Complexity and correctness risk | Acceptance evidence before any change |
|---|---|---|---|
| 1 | Profile fixture loading, first Watch frame and scheduling separately; compare warm and cold process runs. | Low to measure; changing scheduling is high risk for ordering and determinism. | Three post-warm-up samples plus cold-start samples and memory peaks on the same fixtures; exact Watch traces and CPU frames unchanged. |
| 2 | Measure real export end-to-end and separate Watch, preparation, CPU raster or GPU submit/readback, encode, mux and audio. | Medium instrumentation; pipeline changes are high risk for frame/audio ordering and cancellation. | Same encoder/config, elapsed and throughput, peak RAM/VRAM, individual stage attribution and existing export regressions. |
| 3 | Compare interpreter with Sono-GCC cold/warm and VM cuts on representative charts. | High; numerical precision, fallback and side-effect order can change. | Identical traces/frames and existing tolerance gates, cache-state and compile-time disclosure, repeated paired timings. |
| 4 | Profile callback copies, allocation churn and WebGPU queue/readback stalls only if traces identify them as significant. | Medium to high; buffer lifetime, synchronization and GPU tolerances are sensitive. | Allocation/queue telemetry and peak memory with matching outputs, device-loss/cancellation tests and native/browser parity checks. |

Avoid summing nested or overlapping stage times. Any future change requires a
fresh baseline on the same hardware and fixtures, bounded repeated trials,
and preservation of Watch behavior, deterministic CPU output, existing GPU
tolerances, supported platforms, and substantive tests.
