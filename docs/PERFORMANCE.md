# Performance audit

> **Note (2026-12-28):** The measurements below are dated records and are not rewritten. Statements that native export "normally hardcodes `libx264`" or that the default encoder "remains x264" describe the builds measured at the time. In current source, `direct_gpu_encode` and `hw_mv_decode` default to `true` (`src/render.rs`), so Windows NVIDIA exports use Direct NVENC unless opted out (`SONO_DIRECT_NVENC=0`), and MV decode prefers CUDA/NVDEC (`SONO_HW_MV_DECODE=0` opts out). The `SONO_RENDERER_EXPERIMENTAL_ENCODER` override still exists (`src/video_export.rs`).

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
three seconds established from the x264 in-app output above. This is a second
generation, not the original lossless RGB frames. Four runs per setting were
made; the first is warm-up. PSNR, SSIM and VMAF are single measurements of
iteration 1 against that established source, not estimates of perceptual quality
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
  unpack are distinct costs; none was measured here. CPU output remains the correctness reference. Hardware video encoding and decoding (NVIDIA; AMD and Intel experimental) is used by default whenever available. GPU output need not match CPU output pixel for pixel; speed is preferred; GPU tests only guard against catastrophic faults.
- **Audio and export:** [audio.rs](../src/audio.rs) caches established SFX and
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
| 4 | Profile callback copies, allocation churn and WebGPU queue/readback stalls only if traces identify them as significant. | Medium to high; buffer lifetime and synchronization are sensitive. | Allocation/queue telemetry and peak memory with matching outputs, device-loss/cancellation tests and native/browser parity checks. |

Avoid summing nested or overlapping stage times. Any future change requires a
fresh baseline on the same hardware and fixtures, bounded repeated trials,
and preservation of Watch behavior, deterministic CPU output, existing GPU
tolerances, supported platforms, and substantive tests.

## Follow-up: native export and browser experiments (2026-12-22)

This section supersedes the earlier statements that export and GPU stages were
unmeasured. Measurements below use 1920×1080 at 60 fps on Windows, NVIDIA
GeForce RTX 3070 and Vulkan, with the existing local FFmpeg 8.1. They are
workload-specific, not a platform guarantee. The older 720p samples above are
historical and are not comparable to these results. The raw logs, precise
argument arrays, frame hashes, profiler records and diagnostic patches are in
`artifacts/native-export-cycle/` (local ignored evidence, not release assets).
The comparisons used existing fixtures and one warmup followed by three runs
unless stated otherwise; no Watch semantics were changed.

On the 40-second Horizon fixture with the existing opt-in NVENC setting at CQ
23, one WGPU worker took a median 19.984 seconds (120.1 frames/s) and two took
17.293 seconds (138.8 frames/s). The 10-second Larp fixture took 7.354 versus
6.755 seconds (81.6 versus 88.8 frames/s); the 40-second Baumkuchen fixture
22.321 versus 19.619 seconds (107.5 versus 122.3 frames/s). Frame and SFX
hashes matched within each comparison. See `workers-runs.json` and
`charts-workers-runs.json` for commands and per-run values. These are not
matched-quality comparisons against x264. Existing `SONO_WGPU_IN_FLIGHT`
controls the worker count; no new default was selected. A trial SSSE3 RGB
unpacker had byte-identical output but was slower on Horizon and was reverted
(`simd-workers-runs.json` and `unpack-candidate.patch`).

A disposable serial diagnostic rendered 600 real Horizon frames per run,
without UI or watermark, waiting for actual GPU completion. Across 1,800
measured frames, completion without readback averaged 0.251 ms (p50 0.234,
p90 0.284, p95 0.374, p99 0.562, min 0.012, max 1.117, standard deviation
0.066 ms; total 452.682 ms). With readback and RGB unpack, it averaged 1.512 ms
(p50 1.418, p90 1.932, p95 2.098, p99 2.523, min 0.933, max 3.350, standard
deviation 0.303 ms; total 2720.780 ms). Draw hashes matched. A separate GPU
timestamp diagnostic measured the main raster pass, not submission or copy:
without readback mean 0.181 ms, p95 0.208 ms, p99 0.214 ms; with readback
mean 0.179 ms, p95 0.197 ms, p99 0.207 ms (1,800 observations each). The
serial diagnostics are not additive critical-path shares in the pipelined
export, and do not establish an end-to-end speedup ceiling. See
`gpu-stage-statistics.json`, `gpu-timestamp-statistics.json`, and corresponding
patches and logs for full distributions and reproduction details.

A separate FFmpeg-only experiment established a common 600-frame source to RGB
and piped it to consumers. Median elapsed was 3.009 s for a null consumer,
4.505 s for x264, and 3.509 s for NVENC. This includes source decoding,
conversion and transport and is not a pure encoder or pipe measurement. The
`nv12-format-runs.json` experiment was faster than RGB transport, but used a
non-equivalent conversion. A real-frame GPU NV12 prototype reduced transport
size; its best tested fixed-point conversion nevertheless differed from the
FFmpeg RGB24 conversion by up to 9 RGB levels, with 22,692 pixels above the
existing two-level comparison threshold on one frame. It was rejected rather
than changing tolerance. Current native export uses GPU readback and an RGB24
pipe to a separate FFmpeg process; GPU-resident texture interop and synchronization
were not implemented or established. The Vulkan/D3D11 shared-texture route is
a possible investigation, not a demonstrated capability or zero-copy claim.

The experimental encoder selection at commits `d814cb7` and `8536cb6` remains
opt-in (`SONO_RENDERER_EXPERIMENTAL_ENCODER=auto`); the normal default remains
x264. Auto probes NVENC at requested dimensions and frame rate, caches the
result briefly, and retries an encoder-classified failure once using a fresh
software session. On this host, a functional hardware probe, a disabled-CUDA
probe and an injected post-probe encoder failure each produced 180 frames in a
three-second test, with identical pre-encode frame and SFX hashes. Logs and
commands are in `auto2-fallback-validation.json` and `auto2-*.log`. The two
focused Rust tests passed. These tests do not establish matched visual quality,
adapter affinity, cancellation under load, other vendors, platform support,
or readiness to make hardware selection the default. The experimental build
was from `8536cb6`; its executable SHA-256 was
`caaa322244ea508d47d76145a38ad2b3a8d6620ef4f262b831f096acb9b8925e`.

Browser source already transfers an ImageBitmap to VideoFrame on its direct
WebGPU path; this does not prove a zero-copy implementation or hardware encoder
selection. On Edge 159 with a fresh source WASM and an existing frontend worker
bundle of unverified build provenance, one 40-second Horizon warmup produced a
2,400-frame MP4 in 10.932 seconds to blob (219.5 frames/s). The existing browser
decode check timed out, although ffprobe and a full FFmpeg decode accepted the
artifact. It is a failed test and not an accepted throughput baseline. Reported
2.940 s evaluation, 0.810 s raster and 5.228 s encoding intervals are
instrumentation totals and may overlap; the encoding interval also includes
audio work and bounded-queue waits. A matching test of original unmodified WASM
reproduced the pre-existing MV pixel discrepancy: two pixels exceeded the
existing tolerance by at most two further channel levels. Neither this failure
nor the decode timeout was suppressed. Evidence is in `browser-gpu-long/`,
`browser-decode-diagnostic/`, and `browser-mv*/`. Valid repeated browser
throughput, source-matched worker provenance, per-frame tail latency, GPU/video
engine utilization and playback remain open.

These experiments did not achieve or validate sustained 300 frames/s and do
not meet release acceptance. Further work needs an equivalent-color GPU
conversion or proven shared-surface interop, verified browser playback and
parity, cross-platform encoder selection and fallback, quality, memory,
cancellation, full semantic checks, and required CI and package validation.
Do not infer a safe optimization from these measurements alone.

### Source-built browser queue follow-up

A subsequent diagnostic built the export worker from `8536cb6` source with
stage instrumentation and an explicit Vite worker-URL mapping; it used the
same fresh-source WASM and existing renderer worker bundle as above. Unlike
the earlier long-run attempt, all four 40-second 1080p60 baseline exports here
passed the browser decode and seek checks. Instrumentation costs and the
renderer worker's unverified build provenance still limit interpretation.
The post-warmup request-to-blob runs were 9.457, 8.986 and 8.836 seconds.
Across 2,400 frame samples per run, video queue waits summed to 4.57–4.92
seconds, audio mixing and enqueue to 0.19–0.21 seconds, and VideoFrame plus
encode calls to 0.08–0.09 seconds. These are elapsed sections, not exclusive
encoder execution; rendering and the browser's encoder can overlap. Full
per-frame distributions are in `browser-stage/stage-summary.json`.

An event-driven video queue wait with a 10 ms fallback was compared in
interleaved baseline/candidate pairs with one warmup and three measured
40-second exports. Request-to-blob baseline times were 8.821, 8.743 and
8.409 seconds; candidate times were 8.146, 8.591 and 8.395 seconds. Median
throughput increased from 274.5 to 285.9 frames/s (about 4.1%) on this one
fixture; pair-to-pair variation is material and this does not establish a
300 fps result. All eight exports passed browser decode and seek. One full
baseline/candidate pair had identical FFmpeg-established video frame hashes and
audio hashes, 2,400 frames at 60 fps, 40-second audio/video durations and zero
start offsets. Cancellation followed by restart passed in the browser harness.
The bounded event wait was retained in `worker-export.ts`; it does not change
frame generation, encoding settings or queue size. Raw observations,
reproduction scripts, output checksums and reports are in
`browser-stage-paired/` and `browser-event-lifecycle/`. More browsers,
devices, workload shapes, fidelity cases and release validation remain needed.

In those measured Edge pairs, sampled peak combined browser working set ranged
from 1.08 to 1.21 GB for baseline and 1.07 to 1.11 GB for candidate; sampling
was infrequent and does not establish the true process peak or VRAM usage. The
observed video queue maximum was seven in both cases. The event wait always
rechecks after at most 10 ms even if no dequeue event is delivered. Firefox 162
also completed and browser-established a 120-frame 1080p60 WebM/Opus export with
the candidate and CPU rendering; the local MP4/AAC case reported that the
audio encoder was unavailable. This is a compatibility check, not a WebGPU
performance result. See `browser-firefox-event/`.

### Further native and browser follow-up

On Windows 11, Intel i7-12700KF, NVIDIA driver 616.92, FFmpeg 8.1 and
RTX 3070/Vulkan, two WGPU workers exported the 40-second Horizon fixture at
1080p60 using experimental NVENC p4/VBR CQ23, with UI off. Without profiler
or per-frame diagnostics, three post-warmup baseline runs took 15.851, 15.792
and 15.703 s (median 15.792 s, 152.0 fps); forcing the existing GPU RGB
packer experimentally took 14.538, 13.880 and 13.437 s (median 13.880 s,
172.9 fps). These unprofiled runs did not emit frame hashes. Separate profiled
comparisons matched all RGB and audio-event sequence hashes on Horizon, Larp
and Baumkuchen; a 180-frame UI/moving-watermark deterministic preflight also
matched. Repeated profiled Larp medians were 6.833 versus 6.229 s and
Baumkuchen medians 19.595 versus 17.986 s. Per-frame observations and exact
commands are retained in `artifacts/native-export-cycle/vulkan-packer-*`.
Profiled samples include diagnostic hashing overhead and overlapping workers;
their stage totals cannot be added to derive a wall-time critical path.

The guarded experiment is enabled only by setting
`SONO_WGPU_EXPERIMENTAL_PACKED_READBACK=1` on NVIDIA Vulkan; the default
Vulkan path and the existing AMD/Intel exclusion remain in place. One adapter
and a limited set of fixtures do not establish cross-device correctness.
A separate FFmpeg-only 600-frame Windows transport experiment requested a
1 MiB anonymous pipe buffer. Three post-warmup medians were 3.873 s with the
system-default request and 3.487 s with the larger request; all eight encoded
files had matching SHA-256 hashes. These times include source decoding,
conversion and encoding and do not establish in-app improvement. See
`pipe-capacity-runs.json` and `pipe-capacity.py` in the same evidence directory.

A source-built browser export worker and source-built renderer worker passed
cancellation and a 120-frame restart/playback check using fresh-source WASM.
A 2,400-frame export then again timed out in the existing browser playback
check, despite successful independent FFprobe and full FFmpeg decode. This
failed browser check remains a release blocker; see `browser-current-source/`.

A tested FFmpeg Vulkan-to-CUDA `hwmap` path returned `Function not implemented`
on this host. CUDA initialization and the NVENC driver version query did
succeed. This does not rule out direct interop: NVIDIA documents
[Vulkan/CUDA external-memory and synchronization](https://docs.nvidia.com/cuda/cuda-programming-guide/04-special-topics/graphics-interop.html)
and [NVENC external DirectX resources](https://docs.nvidia.com/video-technologies/video-codec-sdk/13.0/nvenc-video-encoder-api-prog-guide/index.html).
The application currently does not request WGPU's external-memory feature or
implement the required shared-resource lifetime, device affinity, GPU ordering
and encoder integration. Neither a working in-app GPU-resident path nor its
correctness or performance has been established.

### Validation and follow-up experiments (2026-12-25)

All measurements below were run on branch `perf/native-export-optimization`
(`ba1889f75b086d0dda046e82567e8081c9108e50`) with ~403 GiB free disk. During
this session the RTX 3070 had active background GPU contention (~40%
utilization reported by `nvidia-smi`, alongside a second RTX 3050 adapter on
driver `616.92`), so absolute times are slower than the earlier quiet-host
runs and only paired within-suite comparisons should be used. The pre-draft
exact-source binary `target/native-export-cycle/release/renderer-gate-exact.exe`
was verified intact (SHA-256
`2CC76C7532C0F9762B899A661339766E1FB61E3460F79FDB16A6BE0451ECED45`).

**Windows 1 MiB pipe-capacity prototype (reverted).** The draft diff in
`src/video_export.rs` matched `artifacts/native-export-cycle/pipe-prototype-draft.patch`.
It used an anonymous `CreatePipe(..., 1_048_576)` (avoiding named-pipe ACL or
collision issues), but left `command` alive until function return so the
parent retained the `read` handle — creating an early-exit deadlock hazard
where `write()` would block forever instead of returning `BrokenPipe` if
FFmpeg exited early. It also lacked error context and fallback to
`Stdio::piped()`. In paired non-profiled in-app runs (1080p60, NVENC, 2 WGPU
workers, packed readback, 1 warmup + 3 interleaved pairs;
`pipe-prototype-paired-runs.json`), Horizon (2,400f) medians were `21.014 s`
(default) versus `21.032 s` (1 MiB, 0.0% delta), and Larp (600f) medians were
`8.720 s` versus `8.636 s` (+1.0%, within noise). All 17 outputs (including a
`renderer-gate-exact.exe` parity run on Larp) passed FFprobe and produced
identical SHA-256 hashes per chart. The prototype was reverted from
`src/video_export.rs`.

**FFmpeg `h264_nvenc` conversion-path microbenchmark (300 real Horizon
1080p60 frames).** Reading pre-extracted raw `rgb24` (1.87 GB) and `rgba`
(2.49 GB) files with 1 warmup + 3 measured runs (`ffmpeg-nvenc-paths.py` /
`ffmpeg-nvenc-paths.json`):
- Raw `rgb24` null read (no conversion, no encoder): median `1.427 s`
  (`210.2 fps`), proving raw `rgb24` transport alone blocks sustained 300+ fps.
- `rgb24` + `-vf format=yuv420p` null: `1.829 s` (`164.0 fps`).
- Baseline `h264_nvenc p4` (`-vf format=yuv420p`): `2.144 s` (`139.9 fps`).
- Baseline + `-filter_threads 8 -threads 8`: `1.954 s` (`153.5 fps`, **+9.7%**,
  established RGB `max_diff = 0`, bit-exact).
- `-gpu 0` (RTX 3070) `2.110 s` versus `-gpu 1` (RTX 3050) `2.078 s`
  (within noise, both `max_diff = 0`); `-preset p1` `2.166 s` (`max_diff = 61`).
- `rgba` inputs were strictly slower (`2.359 s` sws null, `2.515–2.529 s`
  NVENC) due to +33% raw bytes.
- FFmpeg 8.1 `hwupload_cuda,scale_cuda=format=nv12|yuv420p` failed with
  `CUDA_ERROR_NOT_FOUND: named symbol not found`, and `colorspace_cuda=all=bt709`
  failed with `Option 'all' not found`.

**Opt-in `SONO_EXPERIMENTAL_FILTER_THREADS` (kept in `src/video_export.rs`).**
Eight lines of safe opt-in code parse `SONO_EXPERIMENTAL_FILTER_THREADS` (`> 0`)
and pass `-filter_threads <N> -threads <N>` before `-i pipe:0`. In paired
non-profiled in-app runs (`filter-threads-paired-runs.json`, 1 warmup + 3
interleaved pairs, packed readback, 2 WGPU workers), Horizon (2,400f) medians
improved from `22.424 s` (`107.0 fps`) to `21.722 s` (`110.5 fps`, **+3.13%**
wall-time reduction, winning 4/4 pairs including warmup); Larp (600f) was
`9.005 s` versus `8.966 s` (+0.43%, within noise). All 16 runs passed FFprobe
with identical MP4 SHA-256 hashes per chart.

**Browser 1-frame render prefetch (kept in `web/src/lib/renderer/worker-export.ts`).**
In `browser-stage/stage-summary.json`, `video_queue_wait` was `4623.8 ms`
(54.5% of loop time) and serialized after `client.renderFrame()`. The prefetch
starts `client.renderFrame(nextChartFrame)` when `leadFrames === 0` before
entering the `video.encodeQueueSize >= 8` wait, preserving FIFO order and
closing any unused `ImageBitmap` in `finally` on abort/error. `npm run check`
reported 0 errors/0 warnings and `npm test` passed 43/43. On paired Edge
1080p60 40s (2,400f) runs under host contention (`browser-prefetch-paired/summary.json`,
1 warmup + 3 interleaved pairs), post-warmup medians were `18727.3 ms`
(`128.2 fps`, baseline) versus `18293.3 ms` (`131.2 fps`, prefetch, **+2.3%**).
Decoded video (`746b5e67e5b2...`) and audio (`a78e2a908c74...`) SHA-256 hashes
matched identically (`2400` video / `1875` audio frames, `40.000000 s`), and
cancel/restart passed. A quiet-host re-measure is still needed.

**Edge `<video>` decode timeout and `fastStart` test.** The diagnostic
timeout reported `["loadstart","stalled"]`, `readyState: 0`, `networkState: 2`
on an MP4 that passed `ffprobe` and full `ffmpeg` decode. A paired Edge test of
`fastStart: 'fragmented'` versus `'in-memory'` for `BufferTarget`
(`browser-faststart-paired/summary.json`, 3 interleaved pairs of Horizon 2,400f)
matched established video/audio SHA-256 identically, but `in-memory` did **not**
eliminate the timeout (`fragmented`: `19.8 s` timeout, `12.6 s` pass, `17.9 s`
timeout; `in-memory`: `12.9 s` pass, `12.5 s` pass, `18.7 s` timeout). Across
all 14 Edge runs in this session, **6/6 fast runs (`12.5–13.7 s`) passed** and
**8/8 slow runs (`17.1–22.5 s`) timed out**, strongly implicating host/GPU
load contention during `<video>` `onloadeddata` rather than `fastStart` mode
or render prefetch. The `fastStart` change was reverted.

**Environment/test note and remaining goal status.** During `cargo test
--release --lib video_export`, 12/13 tests passed and 2 were ignored; the
single failure (`single_watch_export_audio_pipeline_offsets_and_failure_cleanup`)
reproduced on isolated re-run with `Access is denied. (os error 5)` while
publishing in Windows `%TEMP%` (with `SONO_EXPERIMENTAL_FILTER_THREADS` unset,
unrelated to the changes). Sustained **300+ fps** native export at 1080p60
cannot be reached through a raw `rgb24` FFmpeg pipe (`210.2 fps` null-read
ceiling) and still requires an opt-in direct GPU-resident encoder path (e.g.
in-process `nvEncodeAPI64.dll` via DX12/Vulkan or CUDA interop) with verified
color tolerance and clean FFmpeg fallback. Quiet-host baselines remain needed
for both native and browser suites.

## Direct GPU-Resident DX12 + NVENC, Browser WASM JIT & Sono-GCC Follow-Up (2026-12-25)

All native measurements below ran on Windows 11, Intel i7-12700KF, NVIDIA driver
`616.92`, dual-GPU host (`GPU 0: RTX 3070`, `GPU 1: RTX 3050`), FFmpeg `8.1`,
`1920×1080 @ 60 fps`, `--backend wgpu --no-ui --video-crf 23`. Recorded
`nvidia-smi` load before runs: **RTX 3070 at 24% util (P3, 48 °C)** for the
`ffmpeg_nvenc` vs `direct_nvenc` suite and **45% → 23% util (P5/P3, 52/49 °C)**
for the `libx264` baseline (`RTX 3050` at 0%).

### Benchmark Chart Added: DisplayHolic

- Fixture: `TestingSuite\Next Sekai Engine\levels\DisplayHolic` (`level.json.gz` + `music.mp3`)
- Rating 32 workload with `avgActive = 972.3` entities/frame and
  `avgVmEvals = 636,353` evaluations/frame (heavily Watch-VM bound compared to
  Horizon and Larp).

### Native 3-Tier `1080p@60fps` Matrix

Raw evidence: `artifacts/native-export-cycle/direct-nvenc-async-bench.json`
(1 warmup + 3 interleaved pairs per chart, 24/24 passed `ffprobe`) and
`x264-baseline-bench.json` (1 warmup + 2 measured runs per chart, 9/9 passed
`ffprobe`). All temporary `.mp4` files were deleted after probing/diffing.

| Chart | `libx264` (default) | `ffmpeg_nvenc` (2w packed + `filter_threads=8`) | **`direct_nvenc` (4-slot async DX12→NVENC)** | Speedup vs `libx264` | Speedup vs `ffmpeg_nvenc` |
|---|---|---|---|---:|---:|
| **Horizon (2,400f)** | Wall `32.946 s` (`72.8 fps`)<br>Render `29.022 s` (`82.7 fps`) | Wall `16.963 s` (`141.5 fps`)<br>Render `13.579 s` (`176.7 fps`) | Wall **`9.988 s` (`240.3 fps`)**<br>Render **`6.164 s` (`389.3 fps`)** | **3.30× wall / 4.71× render** | **1.70× wall / 2.20× render** |
| **Larp (600f)** | Wall `11.599 s` (`51.7 fps`)<br>Render `7.327 s` (`81.9 fps`) | Wall `7.789 s` (`77.0 fps`)<br>Render `3.750 s` (`160.0 fps`) | Wall **`5.804 s` (`103.4 fps`)**<br>Render **`1.775 s` (`338.1 fps`)** | **2.00× wall / 4.13× render** | **1.34× wall / 2.11× render** |
| **DisplayHolic (2,400f)** | Wall `42.947 s` (`55.9 fps`)<br>Render `36.758 s` (`65.3 fps`) | Wall `26.442 s` (`90.8 fps`)<br>Render `20.386 s` (`117.7 fps`) | Wall **`21.768 s` (`110.3 fps`)**<br>Render **`15.660 s` (`153.3 fps`)** | **1.97× wall / 2.35× render** | **1.21× wall / 1.30× render** |

*Note:* `libx264` CRF 23 and NVENC VBR CQ 23 are not matched-bitrate/VMAF
curves (`libx264` files are ~2.5–3× smaller: Horizon `19.42` vs `50.56` vs
`58.96 MB`).

### Direct DX12 + NVENC 12.1 Architecture, Color Parity & Stage Breakdown

- Implemented in `src/nvenc_d3d12.rs` using MSVC-verified `sizeof`/`offsetof`
  layouts from `nvEncodeAPI-12.1.h` (API 12.1 on driver 616.92 / max 13.1),
  zero new external crates (`wgpu-hal 30.0.1` + `windows 0.62.2` already in
  `Cargo.lock`).
- Uses `NV_ENC_BUFFER_FORMAT_ARGB` (`DXGI_FORMAT_B8G8R8A8_UNORM`), because
  D3D12 `nvEncRegisterResource` accepts `ARGB` and `NV12` (`status = 0`) while
  rejecting `ABGR` (`NVENCSTATUS 8`) even though `nvEncGetInputFormats` lists it.
- Runs a GPU-only `Rgba8Unorm -> Bgra8Unorm` pass (`return textureLoad(...)`
  — no double-swizzle), per-slot `ID3D12CommandAllocator`s, pinned per-slot
  `NV_ENC_OUTPUT_RESOURCE_D3D12`, separate `copy_fence` / `encode_fence` to
  prevent cross-engine overtaking, and writes Annex-B H.264 to a temp file
  muxed via FFmpeg `-c:v copy`.

**Color parity vs FFmpeg `h264_nvenc` (10 sampled frames per chart):**
- Horizon: mean diff **`1.05`**, p95 `4`, p99 `6`, max `81`, **`PSNR 43.53 dB`**
- Larp: mean diff **`1.88`**, p95 `6`, p99 `9`, max `84`, **`PSNR 39.41 dB`**
- DisplayHolic: mean diff **`2.43`**, p95 `7`, p99 `10`, max `82`, **`PSNR 37.58 dB`**

**Per-frame stage breakdown (`Direct NVENC timings`):**
| Chart | `swizzle_submit` | `copy_submit` | `nvenc_submit` | `lock_wait` | Residual (Watch VM + DrawPrep) |
|---|---:|---:|---:|---:|---:|
| Horizon (2,400f) | `0.344 ms/f` | `0.140 ms/f` | `0.325 ms/f` | **`1.009 ms/f`** | `0.775 ms/f` |
| Larp (600f) | `0.345 ms/f` | `0.096 ms/f` | `0.293 ms/f` | `0.331 ms/f` | `1.893 ms/f` |
| DisplayHolic (2,400f) | `0.415 ms/f` | `0.098 ms/f` | `0.318 ms/f` | **`0.032 ms/f`** | **`5.452 ms/f`** |

On DisplayHolic, `lock_wait` is `0.032 ms/f` (0.5%) — NVENC is completely
hidden behind Watch VM (`86%` of render time). On Horizon, render already hits
`389.3 fps` and `Preparing` + `AudioMixing` + `AudioEncoding` dominate the
remaining wall time.

### Default-ON Policy, Fallback & Desktop Settings UX

- **ON by default / opt-out** (`#[serde(default = "default_true")]` on
  `RenderConfig`, env opt-out via `0|false|off|no`):
  - `direct_gpu_encode` (`SONO_EXPERIMENTAL_DIRECT_NVENC`): Windows DX12 NVENC
    on NVIDIA; Intel/AMD D3D12 Video Encode is unvalidated and falls back to
    FFmpeg automatically. Any init/encode/EOS failure logs a clear warning and
    completes via FFmpeg (`h264_nvenc` → `libx264`).
  - `packed_gpu_readback` (`SONO_WGPU_EXPERIMENTAL_PACKED_READBACK`): NVIDIA
    Vulkan fallback path (AMD/Intel exclusion preserved).
  - `ffmpeg_filter_threads` (`SONO_EXPERIMENTAL_FILTER_THREADS`): multithreaded
    FFmpeg filter graph (`available_parallelism().clamp(1, 8)`).
- **Desktop Settings (`src/gui.rs`):** Re-sorted `Render / Video` into
  **Render range → Video → Audio & Layers → MV background → Performance
  (Optimizations) → Compatibility → Validation → Compiler cache**, with pinned
  `.id_salt(...)` on collapsing headers so toggling options never alters widget
  IDs or auto-closes sections.

### Browser `1080p@60fps`, Watch-to-WASM JIT & Desktop Sono-GCC Summary

- **Browser `1080p@60fps`:**
  - Horizon (no HUD): **`249.96–268.38 FPS`**.
  - Horizon (`hud: true` + 1.5× outlined OFL-1.1 watermark): **`256.8 render FPS`**.
  - DisplayHolic: **`26.8 → 113.04 render FPS` (`4.21×`)**; eval time
    **`51.03 → 7.81 ms/f` (`6.54×`)**.
  - Direct WebGPU preview: `startupMs = 204.3`, `p50 = 1.9 ms/f`,
    `p95 = 2.8 ms/f`, `0` `VideoEncoder` calls.
- **Browser Watch-to-WASM JIT (Phase 5):** `5/5` valid `.wasm` modules,
  `100%` coverage (Horizon `39/39`, `59.4 KB` / `0.54 ms`; NSE `51/51`,
  `9.17 MB` / `38.78 ms`), `14/14` live `WebAssembly.Instance` parity checks.
- **Desktop Sono-GCC (Phase 1 & Phase 2):** fixed `eval_compiled` bypass,
  added fast structural cache, expanded native ops from **`40 → 80`**, caught
  3 parity bugs (including a 1-ULP `powi` mismatch), passed **`28/28`** tests
  and shared `self.eval()` parity checks.

## Final Session Results: Audio/Pipeline Overlap, `aac_mf`, & Watch-to-WASM JIT Phase 6 (2026-12-25)

All native end-to-end measurements below ran on Windows 11, Intel i7-12700KF,
`1920×1080 @ 60 fps`, RTX 3070 (`direct_nvenc` DX12→NVENC, **zero env vars** —
all defaults). During runs `nvidia-smi` reported RTX 3070 utilization of
**24%–43%**.

### Native End-to-End Export Pipeline Progression (Stages 1–3)

| Chart | Baseline | Stage 1 (BGM overlap) | Stage 2 (+SFX predecode) | Stage 3 (+`aac_mf`) | Total delta |
|---|---:|---:|---:|---:|---:|
| **Horizon (2,400f)** | `9.768 s` (`245.7 fps`) | `9.363 s` (`256.3 fps`) | `8.952 s` (`268.1 fps`) | **`8.406 s` (`285.5 fps` median; `8.090 s` / `296.7 fps` best; `396.7 fps` render)** | **`-1,362 ms` (`+16.2%`)** |
| **Larp (600f)** | `5.725 s` (`104.8 fps`) | `5.061 s` (`118.6 fps`) | `4.633 s` (`129.5 fps`) | **`4.324 s` (`138.7 fps`)** | **`-1,401 ms` (`+32.4%`)** |
| **DisplayHolic (2,400f)** | `20.917 s` (`114.7 fps`) | `19.294 s` (`124.4 fps`) | `18.080 s` (`132.7 fps`) | **`16.884 s` (`142.1 fps`; `16.315 s` best)** | **`-4,033 ms` (`+23.9%`)** |

- **`aac_mf` microbenchmark:** `348.2 ms` vs `1,145.0 ms` software `aac`
  (**3.29× faster**, with automatic fallback to `aac` if unavailable).

### Browser Watch-to-WASM JIT Phase 6 (`b83412c`)

- Reduced host imports from **21 → 10 function imports** + `env.memory`
  (growable, min 1 page) with direct bounds-checked `f32.load` / `f32.store`
  slabs for constant blocks `10000` (`TEMPORARY_MEMORY`), `4000`
  (`ENTITY_MEMORY`), `4101` (`ENTITY_DATA_ARRAY`), `4102`
  (`ENTITY_SHARED_MEMORY_ARRAY`), and `3000` (`ENGINE_ROM`, read-only).
- Inlined **11 pure math ops** (`Round`, `Mod`, `Rem`, `Sign`, `Frac`, `Lerp`,
  `LerpClamped`, `Unlerp`, `UnlerpClamped`, `Remap`, `RemapClamped`) as native
  WASM MVP `f32` instructions matching `src/runtime.rs`.
- **Coverage:** Horizon `39/39` (`100%`), DisplayHolic/NSE `51/51` (`100%`).
- **Live `WebAssembly.Instance` parity:** **`32/32` passed, `0` failed**
  (`direct_slab_write=true`, `oob_fallback=true`).
- **Node `v24.21.0` V8 linear-memory slab timing (`636,353` `Get+Set` pairs/frame):**
  **`0.351 ms/f` median** (`0.440 ms` avg, `0.341–0.831 ms` range) — **~38×
  faster** than JS import trampolines (`13.32 ms/f`).
- **Compile timings (`WebAssembly.validate() === true` for 5/5):**
  `horizon-host.wasm` **`0.23 ms`** (`156,675 B`), `nse-host.wasm` **`25.52 ms`**
  (`17,298,269 B`).

### Other Verified Fixes & Features

- Desktop direct real-time WGPU preview (`777cbb5`).
- HUD combo glow clipping fix (`68ac33d`).
- Bounded LRU Watch state checkpoints (`b02befa`).
- Edge `<video>` decode timeout root cause (`46b660e`): headless Edge
  same-process media-pipeline stall after heavy WebCodecs export (`0/13`
  same-process probes vs **`332.7 ms` PASS** in a fresh Edge process).
- Windows CI `$ProgressPreference='SilentlyContinue'` download speedup
  (`23m 4s → 10m 23s`).
- Sono-GCC `EaseOutExpo` `.exp_m1()` precision fix (`31/31` pass).

## Sono-GCC Whole-Callback CFG (`v11 → v15-cfg-compound`) & Edge 159 Decode Fix (2026-12-25)

Raw evidence: `artifacts/native-export-cycle/sono-gcc-paired-bench.json` (`v11`),
`sono-gcc-v14-cfg-bench.json` (`v14-cfg-live`), and
`sono-gcc-v15-cfg-bench.json` (`v15-cfg-compound`). All runs used
`1920×1080 @ 60 fps`, `direct_nvenc` (zero env vars), warm cache, 1 warmup +
2 interleaved non-profiled pairs + 1 separate `--profile` run per mode.

### Cut Boundary Elimination & RGB Parity

Wiring `CfgEmitter` (80 pure scalar/math/easing ops, `Switch*`, `And`/`Or`,
`Block`/`Break` depth sync, exact `watch_int`/`watch_idx`/`watch_mem_idx`
validation, `Set` return value fix, all 38 shifted/pointed/compound/inc/dec
ops, and `runtime_background` `1004` slab) + `SONO_CALLBACK_TABLE` /
`execute_sono_gcc_callback` collapsed VM-to-native scalar cut boundary calls
with **100% bit-exact RGB sequence SHA-1 parity** on all 3 charts:

| Chart | `v11` Cuts (`regions`) | `v14`/`v15` Cuts (`callbacks`) | Reduction | `producer Watch` (`v11 → v14`) | RGB SHA-1 |
|---|---:|---:|---:|---:|---|
| **Horizon (2,400f)** | `2,700,031` (`1,270,938`) | **`5,504` (`48,785`)** | **-99.80% (490×)** | `2,416.5 → 1,629.1 ms` (**-32.6%**) | `a879d3c5...` ✅ |
| **Larp (600f)** | `6,346,674` (`1,811,816`) | **`47,923` (`80,446`)** | **-99.24% (132×)** | `4,686.4 → 2,310.8 ms` (**-50.7%**) | `a8ac6724...` ✅ |
| **DisplayHolic (2,400f)** | **`94,241,631` (`30,690,573`)** | **`511,308` (`1,032,614`)** | **-99.46% (184×)** | `45,032.3 → 26,813.9 ms` (**-40.5%**) | `c7c36d67...` ✅ |

- DisplayHolic `VM scalar cut evaluation`: **`15.403 s` → `0.286 s` (53.9× faster)**.
- End-to-end non-profiled medians (`v14-cfg-live`): Horizon `8.164 s`
  (`294.0 fps` interp) vs `8.170 s` (`293.8 fps` gcc); Larp `4.149 s`
  (`144.6 fps`) vs `4.423 s` (`135.7 fps`); DisplayHolic `15.572 s`
  (`154.1 fps`) vs `16.445 s` (`145.9 fps`).
- **Why `--vm interpreter` (`eval_compiled`) remains default:** `entity_mem`
  (`block 4000`) is stored in `WatchVm.memory` (`Arc<BTreeMap<(i64, usize), f64>>`),
  not a contiguous `Vec<f64>`, so `4000` accesses inside `sono_cb_*` still hit
  `cfg_mem_get` / `cfg_mem_set` trampolines into `BTreeMap`.
- `sono_gcc::`: **31/31 passed**; `eval_compiled_matches_authoritative_interpreter_on_adversarial_ops` (renamed 2026-12-27 to `eval_compiled_matches_interpreter_consistency_on_adversarial_ops`): **passed**.

### Edge 159 `<video>` Decode Stall Fix

Controlled reproducer confirmed a headless Edge (`Edg/159.0.4402.78`)
renderer-process bug: even an empty HTML page doing only `setTimeout(16000)`
stalled `<video>` (`readyState: 0`, `networkState: 2`, `["loadstart","stalled"]`).
Extracted strict `verifyBrowserDecode(source, hud)` in
`web/tests/browser-export.ts` (unchanged 10 s timeouts/checks) and ran it in a
fresh CDP tab (`Target.createTarget`) in `web/scripts/browser-export-check.mjs`
via HTTP Range-enabled `/__export__/artifact`. **3/3 consecutive 2,400f
`1080p@60fps` Horizon WebGPU exports passed** (`decodeTabMs: 601, 469, 440 ms`).
`npm --prefix web run check`: 0/0; `npm --prefix web test`: 43/43 pass.

## Dense Entity Memory Slab (`block 4000`) & Legacy Oracle (2026-12-25)

Replaced `BTreeMap` storage for `ENTITY_MEMORY_BLOCK` (`4000`, slots
`< DENSE_ENTITY_MEM_CAP = 4096`) with contiguous `Memory.entity_mem:
Option<Arc<Vec<f64>>>` inside `src/runtime.rs` (inherited automatically by
`web/crates/renderer-core` on `wasm32`), added `Memory::callback_view_owned`
(zero CoW clone on sequential `invoke_entity` in both desktop and browser
`watch_runtime.rs`), O(1) `into_watch_entity_parts` / `differs_outside_overlay`
fast paths when `!values_dirty`, dense preservation in `retain_only` /
`compact_if_deep`, and wired `WatchMemView.entity_mem` directly in
`execute_sono_gcc_callback`.

- **Correctness oracles:**
  - `src/legacy_memory_oracle.rs` (test-only verbatim pre-migration `BTreeMap`
    oracle from `e19098c`): **2/2 passed in `0.17 s`** (step-by-step + 5 seeds ×
    400 random ops = 2,000 steps bit-exact). Caught & fixed two real bugs before
    commit (`Memory::get` returning `0.0` when `entity_mem` is `None` after
    compaction, and `entity_mem_set` masking / skipping `+0.0` overwrite of
    non-zero parent `base` entries).
  - `memory_partition_tests`: **10/10 passed**; `sono_gcc::`: **31/31 passed**;
    `renderer-core`: check passed; all 3 chart RGB SHA-1 hashes bit-exact
    (`a879d3c5...`, `a8ac6724...`, `c7c36d67...`).
- **Paired `1080p@60fps` `direct_nvenc` results** (`sono-gcc-v15-entity-slab-bench.json`,
  measured *concurrently* with the `target/ref-vm-oracle` full compile):
  - **Horizon (2,400f):** `interp` `8.851 s` (`271.1 fps`, `producer Watch 1,708.0 ms`)
    vs `gcc` **`8.689 s` (`276.2 fps`, `1.019×`, `producer Watch 1,696.3 ms`)**.
  - **Larp (600f):** `interp` `6.015 s` (`99.8 fps`) vs `gcc` `6.415 s` (`93.5 fps`, `0.938×`).
  - **DisplayHolic (2,400f):** `interp` `22.600 s` (`106.2 fps`, `producer Watch 30.25 s`)
    vs `gcc` `25.410 s` (`94.5 fps`, `0.889×`, `producer Watch 33.20 s`, `511,308` cuts).
- **Remaining identified bottleneck for future work:** Inside `sono_cb_*`,
  row-indexed `entity_data` (`4001`) and `entity_shared_memory` (`4002`) are
  not yet exposed as direct slab pointers in `WatchMemView`, and `CfgEmitter`
  still emits dynamic `watch_int`/`watch_idx` + `Result<f64, i32>` checking on
  every constant-block memory access.

## Direct NVENC Producer/Consumer Pipeline Depth Sweep & Win32 Event Fence (2026-12-25)

Moved `NvencD3d12Encoder` and `BufWriter` strictly onto the consumer thread behind a bounded queue (`SONO_DIRECT_NVENC_QUEUE_DEPTH`, default `2`, clamped `1..=8`) and replaced the busy-spin `wait_encode_fence` with a 64-iteration bounded spin followed by `SetEventOnCompletion` + `WaitForSingleObject`. Controlled quiet-host `1920×1080 @ 60fps` sweep (`artifacts/native-export-cycle/nvenc-pipeline-depth-bench.json`, 3 runs per depth, zero software encoding):

| Chart | Depth | Median Wall | Median Wall FPS | Render FPS (min–max) | Median `lock_wait` |
|---|---:|---:|---:|---:|---:|
| **Horizon (2,400f)** | 1 | `8.197 s` | `292.81` | `392.8–397.5` | `1.702 ms/f` |
| **Horizon (2,400f)** | 2 | `8.397 s` | `285.83` | `393.5–396.8` | `1.585 ms/f` |
| **Horizon (2,400f)** | 4 | `8.449 s` | `284.04` | `398.4–399.2` | `1.581 ms/f` |
| **Larp (600f)** | 1 | `4.493 s` | `133.53` | `366.7–379.2` | `1.339 ms/f` |
| **Larp (600f)** | 2 | **`4.406 s`** | **`136.18`** | `367.9–379.4` | `1.440 ms/f` |
| **Larp (600f)** | 4 | `4.449 s` | `134.87` | `375.3–379.8` | `1.420 ms/f` |
| **DisplayHolic (2,400f)** | 1 | `15.429 s` | `155.55` | `196.8–214.4` | `0.165 ms/f` |
| **DisplayHolic (2,400f)** | 2 | `15.652 s` *(best `14.195 s`)* | `153.34` *(best `169.07`)* | `194.9–228.9` | `0.165 ms/f` |
| **DisplayHolic (2,400f)** | 4 | `15.430 s` | `155.54` | `204.2–214.2` | `0.185 ms/f` |

Depth `2` is retained as the default: Horizon and Larp are already NVENC-bound (`lock_wait` `1.3–1.7 ms/f`), while DisplayHolic improved dramatically from `17.311 s` / `128–139 fps` render to `14.20–15.65 s` / `195–229 fps` render.

## Decisive Quiet-Host Benchmark: Sono-GCC `v17-cfg-compact` vs Optimized Interpreter (2026-12-25)

Compact flat SSA CFG emission, batched `ctx.evaluations += K`, constant-block/slot specialization across shifted/compound/inc/dec ops, and `MIN_CFG_CALLBACK_NODES = 8` (`artifacts/native-export-cycle/sono-gcc-v17-compact-quiet-bench.json`, Direct DX12 + NVENC 2-slot pipeline + Win32 Event fence, 1 warmup + 2 interleaved pairs, quiet host):

- Precompile times: Horizon `9.687 s` (`0.019 s` codegen, `9.666 s` rustc, `0.026 s` DLL load, `222` regions); Next Sekai Engine `16.203 s` (`0.990 s` codegen, `15.204 s` rustc, `0.028 s` DLL load, `7,337` regions).

| Chart | Optimized Interpreter (`eval_compiled`) | Sono-GCC `v17-cfg-compact` | Speedup | 300f RGB SHA-1 Parity |
|---|---:|---:|---:|---|
| **DisplayHolic (2,400f)** *(decisive)* | **`13.943 s` (`172.1 fps`, best `13.329 s` / `242.9 fps` render)** | `14.849 s` (`161.6 fps`, render `209.9–229.4 fps`) | **`0.939×`** | Bit-exact (`585c91d6...`) |
| **Larp (600f)** | **`4.112 s` (`145.9 fps`, `377 fps` render)** | `4.359 s` (`137.7 fps`, `376 fps` render) | **`0.943×`** | Bit-exact (`21337e2b...`) |
| **Horizon (2,400f)** | **`8.224 s` (`291.8 fps`, `401–402 fps` render)** | `8.529 s` (`281.4 fps`, `400 fps` render) | **`0.964×`** | Bit-exact (`9e5e4bef...`) |

**Classification Decision:** Because `v17-cfg-compact` remained `3.6%–6.1%` slower than the optimized interpreter across all three charts — including the decisive DisplayHolic benchmark — **`Optimized Interpreter (Recommended)`** remains the default for v1.1.0, and **`Sono-GCC (Experimental)`** (along with **`WASM JIT (Experimental)`** in the browser) is kept opt-in only with an explicit warning.
