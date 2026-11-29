# Browser export validation report

## Scope and evidence

This continuation preserves the existing implementation and genuine desktop
reference artifacts. The previous final validation batch was interrupted before
execution, rather than reporting failed tests. Cases are rerun individually
against the existing production build where final muxer/FFmpeg changes require
fresh evidence. The earlier complete full-chart MP4 measurement is retained.

The browser runs use installed Edge 155 and Firefox 158 on Windows, a Ryzen 5
5600H, AMD gcn-5 graphics and approximately 25.1 GB system RAM. They exercise
actual production export workers and the compiled Rust Watch/CPU renderer.
Test-only HTTP handlers serve local fixtures and collect results; they are not
application rendering services. No desktop source or root build is changed.

## Final architecture

The document-lifetime export manager survives Svelte route unmounting. Each job
owns a separate renderer/session, export worker and OffscreenCanvas. Real Watch
evaluation produces backend-independent frame data, rasterized on CPU or WebGPU
with CPU fallback; the native HUD is composited on CPU. Preview state, playback
rates, animation frames and document visibility do not schedule offline export.

WebCodecs encodes frames with bounded queues and deterministic timestamps.
Direct H.264/AAC MP4 uses incremental Mediabunny muxing; VP9/Opus WebM uses an
incremental OPFS spool, keyframe cues and seek metadata. No raw-frame collection
is retained. File sinks apply backpressure; ordinary downloads materialize a
bounded compressed result.

Optional FFmpeg/WASM is lazy and local: compressed remuxing copies video;
the AAC-only path copies WebCodecs H.264 and encodes deterministic PCM as AAC;
the explicit software compatibility path transcodes VP9/Opus to H.264/AAC.
Direct MP4 does not load FFmpeg. Every selected codec is checked. Firefox's
missing native AAC produces an explicit error and a selectable tested fallback.
See [architecture and limits](background-export.md) for budgets and licensing.

## Rendering and fidelity

The retained `artifacts/browser-verification.json` and
`background-renderer-regression-output.txt` passed against the unchanged renderer:
CPU frames 0, 1, 30, 60, 120, HUD frames 0/30/120/600 and late-chart references
at 123/124/126 seconds match genuine desktop references exactly. Tested GPU
frames remain within the existing two-value per-channel tolerance. No raw parity
assertion was relaxed. Device loss visibly falls back to CPU.

Encoded video is lossy. Browser decoding and FFmpeg RGB conversion can differ
from raw output and from each other. Tail comparisons honor the container's
declared BT.709 matrix; default FFmpeg RGB conversion is not evidence of a Watch
regression. Encoded fidelity is reported separately from exact raw CPU parity.

## Limits requiring explicit qualification

- Hidden tabs and SPA navigation are supported where browsers continue workers;
  closing/reloading/discarding the document destroys jobs. OS sleep and physical
  device power-saving behavior are not guaranteed.
- Protocol-driven headless minimization/freeze tests do not establish physical
  desktop minimization, another application's foreground behavior or mobile use.
- The selected-file sink is exercised using OPFS file handles, not an automated
  native file-picker interaction.
- Very early WebM seeking in Edge can fail to emit `seeked`; normal midpoint
  seeking and full decoding are tested separately. Cues do not establish that
  every decoder's seek behavior is fixed.
- GPU preview/export still incurs readback and CPU HUD composition. GPU resident
  memory is unmeasured. Queue bounds and sampled memory are not a heap-leak proof.
- Other engines, indeterminate schedules, unbounded entity creation and unusual
  timescales need manual ranges and additional fixtures. This is not universal
  Sonolus/desktop parity.
- Native-only Sono-GCC remains unavailable in the browser; the actual interpreter,
  entity lifecycle and CPU rasterizer remain functional. No fabricated frames
  or placeholder Watch execution are used.

## Validation results

Recovered checks retained without unnecessary reruns:

| Check | Result | Evidence in `artifacts/` |
|---|---|---|
| Raw CPU/GPU/HUD parity, seek/recovery, Svelte route navigation during export, 390x844 layout | PASS | `browser-verification.json`, `background-renderer-regression-output.txt`; `spaExportSurvived=true` |
| Legacy encoded artifacts, native decoding and alignment | PASS | `background-legacy-video-validation.txt`, `video-validation.json` |
| Node suite | PASS, 26 tests, zero failed/skipped | `background-unit-tests.txt` |
| Native workspace check inside web | PASS, existing warnings | `background-cargo-check.txt` |
| Schedule proof tests and real Horizon scaled-clock fixture | PASS, 2 + 1 tests | `chart-end-proof-tests.txt`, `chart-end-tests.txt` |
| WASM release compilation and bindings | Retained compiled module; actual browser instantiation/execution PASS | `static/renderer-wasm/`; no repeat WASM build in this continuation; `background-wasm-build.txt` is empty and is not build-log evidence |
| Focused renderer TypeScript | PASS | Previous final build/check command exited 0 |
| Svelte checking | PASS, zero errors; one existing Navbar alt warning | `background-svelte-check.txt` |
| Production Vite build, isolated static artifact smoke | PASS | `background-frontend-build.txt`, `background-static-smoke.txt` |
| Full-project TypeScript | Existing failure remains | Implicit-any binding in `src/routes/(site)/_site/levels/+page.ts:4`; unrelated file unchanged |

No full desktop Cargo suite or root release build ran. Existing Navbar image-alt
and unused qrcode warnings remain. The previous full MP4 artifact contains 7,636
frames, 127.266667 seconds and 24,218,936 bytes. It completed while hidden in
139.908 seconds of worker time (54.58 frames/s), with 142.020 seconds observed by
the harness. That earlier measurement is retained, not presented as a new run.

The final WebM muxer was rerun in this continuation: 7,636 frames, 127.266667
seconds, 15,110,759 bytes, 141.974 seconds worker time and 142.057 seconds manager
delivery time (53.78 frames/s). Returning after 180.667 seconds retained completion;
the last hidden progress report contained all 7,636 frames and no temporary spools
remained. WASM allocation stayed at 34,144,256 bytes. Sparse aggregate browser
samples peaked at 1,192,071,168 working-set bytes and 709,734,400 private bytes;
sampled browser CPU time was 187.81 seconds. These include browser/test overhead,
can miss short-lived processes and do not measure GPU resident memory.

### Encoding benchmark

All 12 browser benchmark cases completed, two rounds of the same 320x180,
60 FPS, 120-frame workload. End-to-end time is manager start through delivery,
excluding the harness's later HTML video seek probes. Round order is fixed;
first-round initialization/cache effects matter. These are short samples, not
statistical performance guarantees. CPU values are sampled aggregate browser CPU
seconds, not instantaneous utilization percentages.

| Path | Delivery seconds, rounds 1 / 2 | Round 2 throughput | File bytes | CPU seconds, rounds 1 / 2 | Peak private MiB, rounds 1 / 2 |
|---|---:|---:|---:|---:|---:|
| CPU direct MP4 | 3.039 / 2.056 | 58.36 FPS | 557389 | 6.94 / 3.06 | 583.3 / 530.3 |
| WebGPU direct MP4 | 1.882 / 1.567 | 76.57 FPS | 547203 | 3.46 / 2.37 | 716.2 / 589.9 |
| CPU direct WebM | 2.052 / 2.003 | 59.93 FPS | 410418 | 3.03 / 2.92 | 683.2 / 557.7 |
| CPU MP4 + FFmpeg remux | 2.460 / 2.259 | 53.12 FPS | 556745 | 3.74 / 3.61 | 653.2 / 512.4 |
| CPU VP9 + FFmpeg H.264/AAC software | 2.829 / 2.805 | 42.78 FPS | 375777 | 5.46 / 5.16 | 531.8 / 511.7 |
| CPU H.264 + FFmpeg AAC, video copy | 2.457 / 2.422 | 49.55 FPS | 556509 | 3.85 / 3.81 | 519.6 / 479.1 |

Compressed sizes differ because transcoding/CRF and container overhead differ;
software results are not equal-quality encoder speed comparisons. Lower sampled
memory in later FFmpeg cases does not prove a lower peak requirement: samples
include browser cache/process lifetimes and may miss transient allocations.
Complete working-set/private/phase measurements remain in
`artifacts/benchmark-export-verification.json`.

At the 0.5-second browser-decoded reference checkpoint, MAE was 1.896 for direct,
remux and AAC-only MP4, 1.941 for GPU MP4, 2.005 for WebM and 2.573 for software
MP4. The early rounded WebM seek probe returned false in both Edge rounds; the
0.5-second seek/decode passed. This residual seek issue is not hidden by treating
lossy results as exact raw parity.

### Final individual cases

| Case | Status | Exact outcome |
|---|---|---|
| `full-webm` | PASS | Latest muxer, 7636 frames, hidden through completion, return after three minutes, no spools |
| `benchmark` | PASS, 12/12 | Six paths, two rounds; every artifact decoded by browser and native validator |
| `lifecycle` | PASS, 6/6 | Expected cancellation; 60-frame restart; 300-frame GPU-loss recovery; 60-frame MP4 and WebM file sinks; 600-frame tab/minimize/freeze export |
| `short` | PASS, 4/4 | Direct MP4/WebM, FFmpeg remux, software MP4, 120 frames each |
| `pulse` | PASS, 2/2 | Direct and software MP4, 60 frames each; decoded pulse 0.200-0.300 seconds |
| `rates` | PASS, 1/1 | 59 FPS, 119 frames, sample-quantized presentation boundary |
| Firefox | 3 exports PASS; direct AAC UNSUPPORTED as expected | WebM 120 frames; AAC-only video-copy and software MP4 60 frames each. Native MP4 audio rejected explicitly, not silently substituted |
| `validate-worker-exports.mjs` | PASS, exit 0 | All 29 generated video artifacts across eight report groups, including retained full MP4; cancellation and unavailable Firefox AAC are checked separately |

There are 31 evaluated case records including the retained full MP4: 29 video
outputs, one expected cancellation and one explicit unsupported AAC path. This
does **not** mean every browser can use native AAC or every seek probe passed.
Every resumed command ran independently and exited 0. Full native validation
output is `artifacts/final-worker-artifact-validation.txt`; machine-readable
results are `artifacts/worker-artifact-validation.json`. Browser groups retain
their individual `*-export-output.txt` and `*-export-verification.json` files.

### Container, timestamp and audio evidence

FFprobe identified H.264/AAC in MP4 and VP9/Opus in WebM. Every output passed
dimensions, frame count/rate, fixed video PTS grid, strictly monotonic per-track
timestamps, container duration, full video decoding and non-black content checks.
Both full files decode all 7636 frames. MP4 has 7577 distinct decoded frame hashes
(intro holds/static/lossy quantization can repeat); WebM has 7636. Unique hashes
are not used as a substitute for correct frame counts/timestamps.

| Artifact | Presentation duration | Presented stereo sample frames at 48 kHz | Raw decoded sample frames | Coded padding beyond presentation |
|---|---:|---:|---:|---:|
| Full MP4 | 127.266667 s | 6108800 | 6109184 | 384 |
| Full WebM | 127.266667 s | 6108800 | 6108800 | 0 |
| Two-second MP4 | 2 s | 96000 | 96256 | 256 |
| 59 FPS MP4 | 2.016958 s | 96814 | 97280 | 466 |

AAC's complete coded blocks do not equal its MP4 presentation interval. Final
edit-list/track duration normalization preserves the exact selected audio sample
boundary without another encode. The 59 FPS video lasts 119/59 seconds; audio
extends to the next 48 kHz sample boundary, less than one sample later. No
duration or frame assertion was relaxed to accommodate padding. Software FFmpeg
uses passthrough frame timing and rejects unexpected final frame counts.
Pulse measurements for direct, software and Firefox AAC-only/video-copy output
all locate the expected 0.200-0.300-second interval, zero measured shift at 1 ms
resolution. This verifies these fixtures, not universal long-term PCM parity.

Native late-chart RGB comparisons against genuine desktop references at
123/124/126 seconds have MAE 2.707/2.575/2.545 for MP4 and
2.735/2.446/2.314 for WebM using declared BT.709 conversion. These are lossy
encoded comparisons; raw renderer assertions remain exact CPU / at most 2 GPU.

Firefox 158 exported WebM in 2.038 s, AAC-only MP4 in 1.130 s and software MP4
in 1.277 s (different 120/60-frame workloads, not a speed comparison). Browser
decode and both midpoint/early seek probes passed there. Browser-decoded
checkpoint MAE was 5.324/6.199/5.553 respectively; cross-browser encoder/color
and decoder differences remain distinct from raw rendering parity. Stream-copy
arguments and FFmpeg packet logs confirm the AAC fallback copies H.264 video.

### Background behavior and remaining work

The actual Svelte route test leaves during export, waits for download, returns
and observes the persistent result (`spaExportSurvived=true`). It was already
complete against the unchanged renderer and was reused. Both full exports
reached frame 7636 while hidden. In the fresh lifecycle test the headless window
reported `minimized`; progress went from 228 frames before freezing to 249 after
resume, then completed all 600. A freeze pauses progress; recovery is supported,
continuous execution during suspension is not claimed. GPU-loss export history
contains GPU work followed by a completed CPU backend. All fresh case reports
contain empty remaining-spool lists.

No new rendering/export defect was demonstrated requiring production changes in
this continuation. The unresolved very-early Edge WebM seek event remains a
known defect/decoder interaction requiring a smaller demux/seek reproduction;
midpoint seeks, cues and full decoding do not resolve it. Physical OS focus,
sleep, native file-picker interactions, Safari/iOS and exhaustive long-export
memory/leak behavior remain **UNVERIFIED**. The long WebM run and bounded queues
provide evidence against raw-frame accumulation, not a universal memory proof.
Test-only selected-file handles exercise actual streaming sink code using OPFS.

In the preceding export-validation continuation, only documentation was
intentionally edited; existing implementation and tests were preserved. The
post-render diagnostic follow-up below records its own source and test changes.
New test artifacts remain ignored under `web/artifacts/`. The old isolated
`target/edge-export-VwPI7z` profile was preserved as interruption evidence rather
than deleting an unverified process's profile.

## Files involved

All paths below are relative to `web/`. Earlier work is already present in this
worktree; this continuation primarily validates it and updates documentation.

- Range proof/API: `crates/renderer-core/src/browser_export_end.rs`,
  `crates/renderer-core/src/renderer.rs`, `crates/renderer-core/src/lib.rs`,
  `crates/renderer-core/tests/chart_end.rs`, `crates/renderer-core/UPSTREAM.md`,
  and `crates/renderer-wasm/src/lib.rs`.
- Worker/export integration under `src/lib/renderer/`: `export-types.ts`,
  `export-manager.ts`, `export.worker.ts`, `worker-export.ts`, `ffmpeg-export.ts`,
  `pcm-spool.ts`, `webm.ts`, `offline-export.ts`, `client.ts`, `renderer.worker.ts`.
- UI: `src/routes/(site)/_site/renderer/+page.svelte`.
- Dependencies/build: `package.json`, `package-lock.json`, `vite.config.ts`,
  `server.js` (WASM MIME), `.gitignore`, `scripts/prepare-ffmpeg.mjs`.
- Validation: `scripts/browser-export-check.mjs`, `browser-export-firefox.mjs`,
  `validate-worker-exports.mjs`, `browser-check.mjs`, `tests/browser-export.ts`,
  `tests/offline-export.test.ts`; evidence under `artifacts/`.
- Documentation: `README.md`, `RENDERER.md`, `docs/background-export.md`, this
  report, `docs/renderer-architecture.md`, `compatibility-status.md`,
  `implementation-report.md`, `licenses/GPL-2.0.txt`.

The existing root untracked `assets/default.json` is preserved. Build artifacts,
browser profiles, logs and temporary files for this continuation stay in `web/`.
Final `git --no-optional-locks status --short` and `diff --check` inspection found
no intentional modifications outside `web/` and no tracked whitespace errors.
Most web implementation files are already untracked, so Git's tracked diff alone
does not enumerate them. Artifact hashes for the tested WASM and production
workers are in `artifacts/resumed-validation-manifest.json`.

## Post-render export stall investigation

The reported UI behavior combined completed **frame rendering** with an
unfinished export. The remaining-time display was derived from frame count, so
it could show `0.0 s` as soon as the last frame was rendered. `worker waiting`
represented a period without worker messages; it did not distinguish a silent
worker from FFmpeg still encoding or finalizing. Neither message established
that an output file had been delivered.

The renderer now reports workflow phases, frame-only progress and ETA, phase
elapsed time and aggregate phase timings separately. Post-render phases show no
total-time estimate. Diagnostics include WebCodecs queues, pending mux writes,
FFmpeg status/progress/input/output, renderer and FFmpeg WASM heap sizes, file
delivery and bounded quiet-phase warnings. The watchdog reports at most three
warnings and never cancels a job. Worker heartbeats continue through FFmpeg and
file delivery. The pinned FFmpeg core reports its Emscripten heap buffer size on
progress events; the probe does not change codec behavior.

### Actual Svelte UI reproduction

The production Svelte route was exercised in Edge 155 with local Horizon chart,
engine, resources and BGM fixtures. Settings matched the reported short case:
MP4, H.264 WebCodecs, FFmpeg AAC with H.264 stream copy, automatic encoder
preference, audio enabled at 192 kbps, 24 Mbps requested video bitrate, 60 FPS,
960x540 and a 10-second range. The UI reached 600/600 frames, completed its
post-render phases and handed off a browser download in 9.96 seconds. The
captured file is 25,236,576 bytes; FFprobe identifies H.264/AAC, 600 frames and
10.000 seconds, and FFmpeg decoded the complete file without errors. Edge's
HTML video element loaded it at 960x540, reported 10 seconds and decoded its
first frame. The final UI showed FFmpeg output ready, zero pending writes,
completed delivery and no watchdog warnings. It no longer presents zero seconds
as a total export ETA.

The full-chart 24 Mbps request was rejected during preparation by the existing
128 MiB FFmpeg compatibility input budget, before rendering. This is an
intentional memory guard, not a post-render stall. To exercise the same full
chart and AAC path within that budget, the UI was then run at 320x180 and 2 Mbps.
It rendered all 7,606 frames, encoded AAC, muxed and delivered a 40,264,915-byte
MP4 in 65.99 seconds. FFprobe found H.264/AAC, 60 FPS and 126.766667 seconds;
FFmpeg decoded the full file. Edge's HTML video element loaded it at 320x180,
reported the same duration and decoded its first frame. The UI reported 59.3
seconds rendering, 4.3 seconds audio encoding and completed
finalization/delivery. During full-chart AAC encoding, FFmpeg progress advanced
from 0 to 102.81 seconds of source, with final status at 126.78 seconds. The
short and full UI traces reported no watchdog warnings. This shows post-render work that can
take several seconds on this machine, but does not reproduce a 75.8-second
stall for the exact short settings.

The isolated Edge download directory was checked for actual files rather than
trusting rendered-frame count or the UI's download-request message. The harness
detects when Edge reuses and overwrites its default filename, then copies each
delivered file to a case-specific artifact before validating it. It records
phase transitions in
[`ui-ffmpeg-export-diagnostic.json`](../artifacts/ui-ffmpeg-export-diagnostic.json);
browser output is in
[`post-render-ui-export-test-output-playback.txt`](../artifacts/post-render-ui-export-test-output-playback.txt).

### Memory finding and limits

During both successful UI exports, renderer WebAssembly memory measured 32.6 MiB
and FFmpeg's WebAssembly linear memory measured 32.0 MiB on FFmpeg progress
callbacks. FFmpeg ran in a separate worker while the renderer instance was
still alive. These measurements do not include JavaScript-managed file buffers,
browser process memory, GPU memory or transient allocations outside the WASM
linear heaps. `performance.memory` is not exposed in the export worker in this
browser, so the JavaScript heap was unavailable. The reported 713.9 MiB
allocation was **not reproduced or attributed**; its original measurement source
and input remain unknown. These results rule out a 713.9 MiB renderer or FFmpeg
WASM heap for these reproductions, but do not rule out process/JS/GPU memory
pressure or a different-input regression.

The short trace entered FFmpeg AAC encoding and completed promptly. The full
chart progressed through AAC encoding, then copied H.264 packets while
finalizing presentation timing. That shows the worker was doing post-render
work in these cases, rather than waiting on an unresolved operation. It cannot
establish the state of the original 75.8-second run because that run's trace,
input and memory capture were not available.

### Changes and regression results

The follow-up changed export phase and diagnostic flow in
`src/lib/renderer/export-types.ts`, `src/lib/renderer/export-progress.ts`,
`src/lib/renderer/export-manager.ts`, `src/lib/renderer/worker-export.ts` and
`src/lib/renderer/ffmpeg-export.ts`; it updates the export view in
`src/routes/(site)/_site/renderer/+page.svelte`. The pinned FFmpeg copy step in
`scripts/prepare-ffmpeg.mjs` and the generated
`static/ffmpeg/ffmpeg-core.js` add heap-size diagnostics. The new
`tests/export-progress.test.ts` covers phase names, render-only ETA, bounded
non-cancelling watchdog warnings and delivery completion. Reproduction is
available as `scripts/browser-ui-export-diagnostic.mjs`.

Validation completed:

- Node tests: **30 passed, 0 failed** (`node --experimental-strip-types --test
  tests/*.test.ts tests/*.test.js`); output in `artifacts/post-render-node-tests.txt`.
- Svelte/TypeScript check: **0 errors, 1 existing Navbar alt warning**; output in
  `artifacts/post-render-svelte-check.txt`.
- Production Vite build and static artifact smoke: **PASS**; outputs in
  `artifacts/background-frontend-build.txt` and
  `artifacts/background-static-smoke.txt`.
- Actual Svelte UI exact 10-second export: **PASS**, 600 frames, file delivered,
  H.264/AAC decoded by FFmpeg and its first frame decoded by Edge playback.
- Full-chart 24 Mbps AAC compatibility request: **EXPECTED PRE-FLIGHT
  REJECTION** at the 128 MiB input budget; it did not render or create an output.
- Actual Svelte UI full chart at 2 Mbps: **PASS**, 7,606 frames, file delivered,
  H.264/AAC fully decoded by FFmpeg and its first frame decoded by Edge playback.
- The final browser reproduction script exited **0** after validating both
  delivered artifacts. Earlier harness attempts exposed filename reuse and
  premature stop on an informational AAC notice; the harness was corrected and
  the final run captured both file delivery, ordered phase transitions and
  Edge first-frame decoding for each file.
- The final browser reproduction output, including Edge playback results, is in
  `artifacts/post-render-ui-export-test-output-playback.txt` and its JSON report.

No raw renderer, chart parsing, VM or rasterization behavior changed in this
follow-up. Existing CPU/GPU parity artifacts remain applicable. The original
713.9 MiB reading, process-wide peak memory, Safari/iOS and prolonged physical
device/background suspension remain **UNVERIFIED**. A future capture from the
affected browser session should include the export diagnostics and per-process
browser memory if the large allocation recurs.

## Firefox FFmpeg initialization investigation

The reported Firefox failure was reproduced against the actual Svelte renderer
route in Firefox 158.0.1 using the local Horizon chart, which is over two minutes
long. Before the fix, the default 1-second WebM export completed, but both the
1-second and 10-second H.264/AAC compatibility exports rendered every frame and
then remained in preparation until the new 90-second initialization limit. The
last event was `ffmpeg-worker-script-started`; the core JavaScript import,
WASM fetch, and FFmpeg `LOAD` reply had not begun. Vite logged missing optimized
worker paths under `node_modules/.vite/deps/`, including
`worker.js?worker_file&type=module`. This matches the FFmpeg wrapper's worker
module resolution path and was relevant to the development-server failure.
The same failure did not reproduce in the pre-fix production preview; therefore
this identifies the root cause of the reproduced Vite development failure, but
does not attribute the user's original 175-second incident if that occurred in
a deployed production build. The exact UI workflow below passes in both modes
after the fix.

The loader used a runtime bare `import('@ffmpeg/ffmpeg/worker')` from inside its
worker. Vite did not rewrite that dynamic bare import for the development worker
module. Replacing it with the statically resolved side-effect import lets Vite
resolve the upstream worker module before FFmpeg receives `LOAD`. The FFmpeg
package remains excluded from dependency optimization; `mediabunny` is included
so its first-use optimization cannot reload the dev page during an export. The
final dev-server log has no missing optimized FFmpeg worker paths. Production
preview also serves the dedicated emitted loader worker correctly.

The loader now reports worker creation/errors, worker-script readiness, core JS
and WASM preflight URLs/status/content type/size, core import, WASM request and
response, compilation/instantiation, and core readiness. A 90-second hard limit
turns a truly silent initialization into a failed job with the last stage and
asset URLs. It does not cancel healthy encoding jobs. The existing progress UI
shows the stage trace and elapsed time.

### Actual Firefox Svelte UI results

The automated regression ran in both dev server and fresh production preview.
Each run loaded the same large Horizon chart and exercised default export, a
1-second AAC compatibility export, and the reported 10-second/600-frame case at
60 FPS, automatic encoder preference, audio enabled at 192 kbps and requested
24 Mbps video bitrate.

| Mode | Case | Result | Delivered output |
|---|---|---|---|
| Dev | Default 1-second WebM | PASS, 60/60 frames, 5.63 s | VP9/Opus, 388,368 bytes |
| Dev | FFmpeg AAC 1-second MP4 | PASS, 60/60 frames, 6.66 s | H.264/AAC, 217,672 bytes |
| Dev | FFmpeg AAC 10-second MP4 | PASS, 600/600 frames, 44.34 s | H.264/AAC, 7,034,700 bytes |
| Production preview | Default 1-second WebM | PASS, 60/60 frames, 6.63 s | VP9/Opus, 388,368 bytes |
| Production preview | FFmpeg AAC 1-second MP4 | PASS, 60/60 frames, 7.91 s | H.264/AAC, 217,672 bytes |
| Production preview | FFmpeg AAC 10-second MP4 | PASS, 600/600 frames, 45.84 s | H.264/AAC, 7,034,700 bytes |

On the exact 10-second path, FFmpeg initialization took approximately 0.22 s in
dev and 0.50 s in preview. Both MP4s have H.264/AAC tracks starting at zero with
10-second presentation durations, strictly increasing packet timestamps, and
all 600 video frames decoded by FFmpeg. Firefox itself loaded and played the
downloaded MP4 at 960x540 for 10 seconds and presented a video frame. The 10-
second completion time is mostly renderer work (41.6 s dev, 42.6 s preview);
AAC encoding took 0.6 s and 0.5 s, respectively. This is not a 45-second FFmpeg
stall.

Renderer WebAssembly memory remained 32.6 MiB. FFmpeg's separate WebAssembly
linear heap measured 32.0 MiB while processing. The reported 713.9 MiB was not
reproduced or attributed; these measurements do not include browser JavaScript
heaps, total process memory, GPU allocations, or transient peaks. The failure
reproduced on both a one-second and ten-second selection from the same large
chart, then disappeared after resolving the worker import. A separate short
chart fixture was not available in this regression, so different chart assets
were not compared.

### Regression and parity checks

- `node scripts/browser-firefox-ffmpeg-ui.mjs dev`: **PASS**, all three exports,
  local downloads, FFprobe/FFmpeg checks, phase trace assertions, and Firefox
  playback. Report: `artifacts/firefox-ui-dev-report.json`.
- `node scripts/browser-firefox-ffmpeg-ui.mjs preview`: **PASS**, same checks on
  the production build. Report: `artifacts/firefox-ui-preview-report.json`.
- `node --experimental-strip-types --test tests/*.test.ts tests/*.test.js`:
  **PASS**, 30 passed, 0 failed or skipped.
- `node node_modules/svelte-check/bin/svelte-check --tsconfig ./tsconfig.json`:
  **PASS**, 0 errors and the existing Navbar image-alt warning.
- Fresh Vite production build and `scripts/finalize-build.js`: **PASS**.
- `node scripts/browser-firefox.mjs`: **PASS**, CPU raw-frame comparisons had
  zero pixel mismatches at all 10 reference frames; four HUD references also had
  zero mismatches. Firefox returned no WebGPU adapter, so this run did not
  retest GPU parity. The Watch VM and rasterizer sources were not changed.

The browser harness is `scripts/browser-firefox-ffmpeg-ui.mjs`. It asserts the
full initialization trace and refuses to pass an MP4 case without a real
download, native decoding, timestamp/audio checks, and Firefox playback. A
distinct short-chart fixture and GPU parity on Firefox remain unverified.

## MV implementation continuation

This continuation resumed the existing MV implementation without replacing its
renderer or export pipeline. The current path is present in
`src/lib/renderer/mv-frame-source.ts`, `src/lib/renderer/renderer.worker.ts`,
`src/lib/renderer/worker-export.ts`,
`crates/renderer-core/src/renderer.rs`, and the renderer route. It uses
timestamp-based WebCodecs samples on demand, retains only the current decoded
sample and RGBA transfer, applies brightness to the MV pixels before the normal
gameplay/HUD compositor, and leaves the static Sonolus background available
when a video sample is outside its timestamp range.

### Firefox UI validation

The final run exercised the actual Svelte route in Firefox 158.0.1 with the
large Horizon chart. The deterministic local MP4 fixture is 128 seconds long,
with red frames for its first four seconds and blue frames afterward.

| Case | Result |
|---|---|
| Preview brightness | PASS: MV blue-pixel count was 0 at 0%, 55,865 at 100%, and 56,574 at 200%; non-MV gameplay remained visible at 0%. |
| Remote CORS preview | PASS: identical 100% pixel signature to local preview; one request and one byte-range request. |
| Preview clock | PASS: playback advanced the renderer's chart-frame clock. |
| Local MV direct WebM export | PASS: 120 frames, 2.000 s, VP9/Opus, 330,043 bytes; FFmpeg full decode and Firefox playback passed. |
| Remote MV FFmpeg AAC MP4 export | PASS: 120 frames, 2.000 s, H.264/AAC, 238,657 bytes; one MV request and one range request; FFmpeg full decode and Firefox playback passed. |
| Long-MV full-chart export | PASS: 7,606 frames, 126.766667 s, VP9/Opus, 23,660,498 bytes; FFmpeg full decode and Firefox playback passed. |

For the nonzero 4.25–6.25 second range, both local WebM and remote-source MP4
contained the expected blue MV sample. For the full-chart export, the decoded
opening sample was red and the 4.25-second sample was blue. Video and audio
tracks started at zero and had strictly increasing packet timestamps. The
full-chart export took 173.896 seconds end to end in this run; the renderer
reported 40.77 seconds of MV decoding and 6.38 seconds of frame conversion and
compositing. The last RGBA transfer was 0.22 MiB, and the worker reported that
only the current video frame is retained. Renderer WASM linear memory measured
32.6 MiB. These figures do not measure total browser-process, JavaScript, or GPU
memory.

The 10-second-equivalent FFmpeg initialization telemetry was exercised by the
short AAC MP4 case: initialization took 0.4 seconds, FFmpeg WASM linear memory
was 32.0 MiB, and the projected staged working set was 35 MiB. The report's
actual FFmpeg/AAC case includes the worker trace, encoder/mux phases, input and
output sizes, file handoff, native decode, timestamp checks, and Firefox
playback.

An initial attempt timed out while creating Firefox's Marionette WebDriver
session; it had not loaded the application or started a test case. The harness
was adjusted to capture Firefox startup output, allow a bounded 90-second
session-creation interval, and clean up its own process/profile on setup error.
The subsequent run completed all cases above. This was a harness startup issue,
not a reproduced MV export failure. The cleanup change is in
`scripts/browser-firefox-mv-export.mjs`.

### Edge and Rust checks

The refreshed production build was loaded in actual Edge 155 with the AMD gcn-5
WebGPU adapter. CPU output passed the brightness 0/100/200 checks. CPU/WebGPU
parity reported 331 differing pixels, maximum channel error 1, no pixels above
the existing two-value tolerance, and mean absolute error 0.00213. This validates
the tested fixture and output size, not GPU memory use or every browser adapter.
The focused Rust MV tests passed 2/2, including exact brightness scaling at
0/50/100/150/200 percent and invalid size/brightness rejection. Firefox's
WebGPU path was not tested in this continuation.

The Node suite passed 37/37 tests. Svelte checking found zero errors and the
existing Navbar image-alt warning. The production Vite build and static
finalization passed, with the existing Navbar warning and unused `qrcode`
warning. The focused Rust command was
`cargo test --offline -p renderer-core mv_browser_tests -- --nocapture`; its
`CARGO_TARGET_DIR` and temporary directory were under `web/target`.

### FFmpeg 1 GiB limit: still unresolved for near-1-GiB inputs

The UI exposes a configurable FFmpeg input ceiling from 128 MiB through 1,024
MiB, and the saved configuration can retain that selection. The default remains
128 MiB. This is an input ceiling, not evidence that a 1 GiB video can safely be
processed. `src/lib/renderer/ffmpeg-input-budget.ts` separately estimates
`32 MiB + 2 × (video input + PCM input) + 3 × output` and rejects requests above
a 1 GiB projected working-set budget before allocation or rendering. Its unit
tests confirm that a 160 MiB input plus a 160 MiB output estimate passes the
configured 1 GiB ceiling, while a 1 GiB input/output case is rejected before
allocation.

The current FFmpeg/WASM path materializes input with `Blob.arrayBuffer()` and
`ffmpeg.writeFile`, stages input and output in FFmpeg MEMFS/WASM memory, reads
the output back into JavaScript, and may normalize MP4 into another
`Mediabunny.BufferTarget`. This pipeline makes near-1-GiB input unsafe under the
current guard; with equal-sized video input and output, the heuristic reaches
the 1 GiB working-set guard at roughly 198 MiB before accounting for PCM. The
estimate is a conservative preflight heuristic, not a measured browser-process
peak. No 160 MiB real browser encode, near-1-GiB file, or peak-memory stress run
was performed in this continuation. A reliable near-1-GiB capability remains
unverified and requires a streaming/chunked FFmpeg and mux path that avoids
these full-buffer copies. The direct WebCodecs export path remains separate and
was not changed here.

The full Firefox and Edge machine-readable results are
[`firefox-mv-export-report.json`](../artifacts/firefox-mv-export-report.json)
and
[`edge-mv-backend-verification.json`](../artifacts/edge-mv-backend-verification.json).
The pre-resume versions of both reports were retained alongside them in
`artifacts/`.

### Remaining unverified MV cases

- A near-1-GiB FFmpeg input, high-memory behavior, and empirical validation of
  the projected working-set estimate.
- MV export while the tab is hidden, cancellation during decode/export, and
  explicit resource cleanup after cancellation or switching to another MV.
- Firefox WebGPU parity, Safari/iOS, alternative MV codecs/containers, and
  automatic MV association from every Sonolus chart/resource format.
- A separate short-chart fixture, 30 FPS MV export, and GPU-resident memory.

The validated outputs establish Firefox local/remote preview, timestamped
nonzero-range export, long-MV full-chart rendering, and Edge CPU/WebGPU
compositing for the tested fixtures. They do not establish universal MV or
near-1-GiB FFmpeg compatibility.
