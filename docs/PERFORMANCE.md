# Performance audit

This is a bounded, workload-specific baseline, not a performance target or a
claim of general Sonolus conformance. The follow-up includes an explicitly
authorized experimental encoder override described below. Initial source
review was at `b3ec6f0e9bcfa8ef04b1fba87e01ae00b7489308`; the existing
Windows release executable reports source `4700f05360a1`, with SHA-256
`389b29de9002329c2731e75ea32c12c535e0656b3469a7e0d05c6b62481ada55`.
It predates the documentation/merge commit, so results are not a new build of
the audited commit. The executable and private fixtures must be available to
reproduce these particular measurements.

## Follow-up: 1080p60 native and browser measurements

The source build at `0e3976c9d0215c640b51d1a43c61d1b69bf05816` had
SHA-256 `c57ec121b2555c84e0540195d5156b97df41fd6cede8e0b692165ed518d1139`.
Rust 1.99.0 release, Windows 10.0.26300 x64, Intel i7-12700KF, 16 visible
logical CPUs, NVIDIA RTX 3070 Vulkan, driver 616.92, 8 GiB reported VRAM.
An RTX 3050 was also installed. The source build emitted existing dead-code
warnings and lacked `rc.exe` version metadata; it was a benchmark binary,
not a release package. Matching FFmpeg and FFprobe 8.1 were already installed;
the native run reported managed FFmpeg. No download was needed.

The short 1080p60 WGPU tests used the earlier source build at `ab4cbfd`,
binary SHA-256 `8f3b071d98a4a59b736d75db45b2e23fdd031bee30cce273adec070cf30724ec`,
three seconds, 180 frames, interpreter, UI off, BGM on, default x264 medium
CRF 18. One warm-up preceded three measured new-process runs. FFprobe passed
each output; temporary MP4s were deleted after probing. Process elapsed times
and renderer-only sampled working-set peaks (100 ms polling) were:

| Fixture | Process elapsed seconds, runs 1–3 | Median | Sampled renderer peak range |
|---|---|---:|---:|
| Horizon dreamer | 3.220, 3.121, 3.218 | 3.218 s | 252.2–252.6 MB |
| larp 64x | 4.563, 4.531, 4.729 | 4.563 s | 520.5–524.3 MB |
| Baumkuchen | 4.635, 4.933, 4.926 | 4.926 s | 529.0–533.5 MB |

The browser benchmark started near the end of the native batch; possible
resource contention limits these short comparisons. Working set is sampled
renderer process memory, excludes FFmpeg and GPU memory, and may miss peaks.

For a longer in-app comparison, the exact `0e3976c` build rendered Horizon
from 0 to 40 seconds, 2,400 frames at 1920x1080/60, WGPU/Vulkan, UI off,
BGM on, no MV, interpreter, with `--profile --profile-frames`; each encoder
had a warm-up and three measured processes. Both passed FFprobe. CRF/CQ were
23; x264 used medium, experimental NVENC used p4/VBR. The application sends
CPU RGB24 frames over a pipe to FFmpeg, converts to yuv420p, and muxes audio.

| Encoder | Three process elapsed seconds | Median | Effective end-to-end rate | Output bytes |
|---|---|---:|---:|---:|
| libx264 CRF 23 | 24.562, 24.379, 24.451 | 24.451 s | 98.16 frames/s | 19,425,586 |
| NVENC CQ 23 | 20.295, 20.004, 21.003 | 20.295 s | 118.25 frames/s | 50,559,196 |

NVENC is 1.205x the end-to-end throughput (17.0% less elapsed time) **for
these unequal output sizes and settings**, not an equal-quality speedup.
Renderer-only sampled working-set peaks were 256.5–257.1 MB; FFmpeg CPU,
GPU utilization, encoder utilization and VRAM peaks were not sampled. The
native 3-second and 40-second measurements used different source commits and
quality settings and should not be directly compared.

### Frame and pipeline distributions

Below are 7,200 frame observations per row (2,400 per measured long run,
three runs pooled), rounded by the existing `--profile-frames` output to
0.01 ms. Percentiles use nearest rank; standard deviation is population SD.
Invocation count is 7,200 for each row. `encode` means CPU GPU-command
encoding/submission, **not** H.264 encoding or GPU execution. Frame totals
and stage times overlap across the bounded pipeline; their sums are not
export wall time. The last column is attribution divided by summed frame wall,
not a critical-path share or an Amdahl speedup ceiling.

| Encoder / stage | Mean ms | p50 | p90 | p95 | p99 | Min | Max | SD | Sum ms | Attribution % |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| x264 frame wall | 43.55 | 43.01 | 48.24 | 50.43 | 56.50 | 10.95 | 82.29 | 4.24 | 313579.70 | 100.00 |
| x264 Watch VM | 0.53 | 0.52 | 0.64 | 0.69 | 0.85 | 0.12 | 21.43 | 0.37 | 3806.24 | 1.21 |
| x264 preparation | 0.19 | 0.14 | 0.38 | 0.43 | 0.56 | 0.02 | 2.24 | 0.15 | 1391.66 | 0.44 |
| x264 GPU submit | 0.74 | 0.70 | 0.84 | 1.00 | 2.12 | 0.26 | 10.11 | 0.30 | 5336.12 | 1.70 |
| x264 wait/map | 0.07 | 0.05 | 0.07 | 0.08 | 0.53 | 0.02 | 3.57 | 0.12 | 475.86 | 0.15 |
| x264 unpack | 3.19 | 3.17 | 3.73 | 3.95 | 4.56 | 0.94 | 8.76 | 0.47 | 22944.00 | 7.32 |
| x264 FFmpeg handoff | 1.60 | 1.57 | 1.91 | 2.07 | 2.56 | 0.67 | 10.26 | 0.36 | 11536.13 | 3.68 |
| NVENC frame wall | 35.55 | 34.79 | 39.09 | 40.59 | 46.12 | 11.39 | 184.10 | 6.87 | 255944.04 | 100.00 |
| NVENC Watch VM | 0.45 | 0.43 | 0.56 | 0.60 | 0.71 | 0.12 | 23.94 | 0.38 | 3252.23 | 1.27 |
| NVENC preparation | 0.16 | 0.12 | 0.31 | 0.35 | 0.47 | 0.02 | 1.28 | 0.11 | 1128.27 | 0.44 |
| NVENC GPU submit | 0.56 | 0.55 | 0.68 | 0.72 | 0.86 | 0.27 | 3.83 | 0.14 | 4024.89 | 1.57 |
| NVENC wait/map | 0.04 | 0.04 | 0.05 | 0.06 | 0.09 | 0.01 | 5.25 | 0.09 | 301.63 | 0.12 |
| NVENC unpack | 2.54 | 2.47 | 3.09 | 3.29 | 3.76 | 0.84 | 7.19 | 0.42 | 18305.27 | 7.15 |
| NVENC FFmpeg handoff | 1.20 | 1.09 | 1.52 | 1.65 | 1.90 | 0.74 | 146.31 | 2.81 | 8625.06 | 3.37 |

The per-frame `total` is pipeline frame residence, not serial elapsed per
output frame. In the first measured x264 run, render phase wall was 21.725 s,
queue reached 2/2, producer blocked 19.640 s, and summed queue residence was
62.365 s. Corresponding NVENC values were 17.528 s, 2/2, 15.783 s, and
50.234 s. These overlap: backpressure is observed, but does not identify its
cause. Per frame, 8,294,400 bytes were read back. In that first NVENC run,
Watch recorded 51,995 callbacks and 32,271,793 evaluations over 2,400 frames;
callback evaluator attribution was 525.10 ms, 48.8% of measured Watch VM
time. Callback latency percentiles, GPU execution timestamps, and encoder
utilization were not collected. Startup was 727.8 ms and post-render audio
preparation 518.1 ms in that run; each is one sample. The strongest measured
signals are queue backpressure and readback/unpack/handoff work; these do not
prove whether GPU execution, CPU conversion, FFmpeg, or another stage is on
the critical path. No reliable speedup ceiling is established.

### Encoder comparison and platform support

Native export normally hardcodes `libx264`; it does not automatically select
NVENC, AMD AMF, Intel QSV, VA-API, Media Foundation or VideoToolbox. This audit
added a deliberately experimental override: set
`SONO_RENDERER_EXPERIMENTAL_ENCODER=nvenc` to request `h264_nvenc`, p4,
VBR, CQ equal to `--video-crf`, `-b:v 0`. Unset it for the unchanged x264
default. Unknown override values fail; unavailable hardware is an FFmpeg
failure, with no silent fallback. This is an experiment, not a supported
auto-selection policy. The existing Windows FFmpeg 8.1 lists x264, NVENC,
AMF, QSV, Media Foundation and VA-API encoders; listing is not proof of
runtime availability. NVENC was actually exercised; the other hardware
encoders and VideoToolbox were not. Browser WebCodecs selection is separate.

The 40-second in-app runs can be repeated from the repository root with the
following command after building that exact commit. Set the variable only for
the experimental run and remove it afterward. The profile writes one line per
frame; FFprobe must verify the output before temporary video cleanup.

```powershell
$env:SONO_RENDERER_EXPERIMENTAL_ENCODER = 'nvenc' # omit for x264
target/performance-audit-build/release/renderer.exe render-video 'TestingSuite/Horizon/Horizon.zip' 'TestingSuite/Horizon/project(1).scp' 'TestingSuite/Horizon/dreamer.json.gz' 'TestingSuite/Horizon/dreamer.mp3' 'OUTPUT.mp4' --start-time 0 --duration 40 --fps 60 --width 1920 --height 1080 --backend wgpu --no-ui --video-crf 23 --profile --profile-frames --no-notifications
Remove-Item Env:SONO_RENDERER_EXPERIMENTAL_ENCODER
```

The native FFmpeg video command uses `-f rawvideo -pixel_format rgb24
-video_size 1920x1080 -framerate 60 -i pipe:0 -vf format=yuv420p
-frames:v 2400 -t 40 -c:v libx264 -preset medium -crf 23 -pix_fmt yuv420p
-video_track_timescale 60 -movflags +faststart -an` for the video stream;
the experimental selector substitutes the NVENC options above. Audio is
prepared and muxed separately. Current readback plus CPU RGB pipe and color
conversion prevent describing this as a GPU-resident encode path. Avoiding
them would require separately authorized cross-API resource/format and
synchronization work, not just selecting an FFmpeg encoder.

For controlled quality comparisons, both encoders received the same first
three seconds decoded from the x264 in-app output above. This is a second
generation, not the original lossless RGB frames. Four runs per setting were
made; the first is warm-up. PSNR, SSIM and VMAF are single measurements of
iteration 1 against that decoded source, not estimates of perceptual quality
against the original chart. Video-only file sizes include container overhead.

| Case | x264 options; median seconds / bytes / PSNR / SSIM / VMAF | NVENC options; median seconds / bytes / PSNR / SSIM / VMAF |
|---|---|---|
| Practical defaults | medium CRF 23; 0.991 / 631341 / 48.14 / 0.99550 / 94.77 | p4 VBR CQ 23; 0.702 / 1667983 / 49.22 / 0.99466 / 97.30 |
| Approximate size | medium VBR 1700k, max 3400k, buffer 3400k; 1.001 / 464989 / 43.37 / 0.98570 / 87.86 | p4 VBR 900k, max 1600k, buffer 2000k; 0.698 / 399357 / 40.04 / 0.97055 / 78.25 |
| Approximate PSNR | medium CRF 23; 1.035 / 631341 / 48.14 / 0.99550 / 94.77 | p4 VBR CQ 27; 0.727 / 1039155 / 47.63 / 0.99208 / 96.18 |

The approximate-size outputs still differ by 14%; approximate PSNR differs
by 0.50 dB while SSIM, VMAF and size differ. Short VBR clips are especially
sensitive to rate-control buffering. These are controlled transcodes, not
native application speedups or universal quality equivalence. Raw FFmpeg
commands and metric logs are retained in the local evidence JSON.

At 1080p60, the existing Edge 159 browser harness completed its 120-frame
CPU warm-up at 7.82 request-to-blob fps; the WebGPU warm-up rendered 120
frames but artifact decoding timed out, so no measured repetitions or valid
browser comparison were obtained. Its pre-existing web build's exact source
revision is unverified. The partial report and failure are preserved; the
browser profile, temporary harness copy, bundle and videos were removed.
Earlier 320x180 browser cases are historical and not comparable to 1080p60.

The focused override test passed with `cargo test --locked --release --lib
video_export::tests::experimental_encoder_is_opt_in_and_default_is_unchanged
-- --exact`. The one isolated compilation cache and all generated videos
were removed after the experiments; raw logs, frame statistics and probe/quality
reports remain under ignored `artifacts/performance-audit-20261222/`. Exact
commands and input hashes are included there. Do not publish private fixture
paths or treat the reports as release qualification.

## Initial historical 720p preview measurements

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
