# Background-resilient chart export

## Diagnosis and architecture

The former route called `cancelWork()` on `visibilitychange` and aborted export
on unmount. Those were explicit cancellations, not merely browser throttling.
Its offline coordinator also awaited `drawFrame()` and encoded the visible
preview canvas. Offline audio already used a deterministic sample mixer, but
its orchestration still belonged to the view.

The offline action now starts a module-lifetime `ExportManager`. Its dedicated
export worker owns a separate renderer worker/session and OffscreenCanvas.
Navigating between Svelte routes detaches the view's subscription without
terminating that job. Returning subscribes to its current progress/result.
Preview disposal, playback rates and visibility handlers affect preview only.

```mermaid
flowchart TD
  Files[Local engine / chart / assets / BGM / optional HUD] --> Job[Persistent document export manager]
  Job --> Export[Dedicated export worker]
  Export --> Watch[Separate Rust Watch renderer worker]
  Watch --> Pixels[CPU or WebGPU / CPU fallback / native HUD]
  Pixels --> Canvas[OffscreenCanvas in export worker]
  Canvas --> Encoder[WebCodecs VideoEncoder]
  Encoder --> MP4[Incremental fragmented MP4 muxer]
  Encoder --> WebM[Incremental WebM / bounded OPFS spool]
  Watch --> Events[Watch audio events]
  Events --> PCM[Existing deterministic PCM mixer]
  Decode[Document OfflineAudioContext decoder / no playback clock] --> PCM
  PCM --> Audio[WebCodecs AAC or Opus]
  Audio --> MP4
  Audio --> WebM
  MP4 --> File[Selected local file or bounded download]
  WebM --> File
  MP4 -. optional compressed remux .-> FFmpeg[Lazy local FFmpeg/WASM worker]
  WebM -. explicit MP4 software compatibility .-> FFmpeg
```

No backend API, preview canvas, `requestAnimationFrame`, audible playback,
HTML video element, or user focus drives export. The document supplies offline
audio decoding because dedicated workers do not expose `decodeAudioData`.
Decoded mono/stereo PCM is transferred to the export worker. This does mean
freezing the whole document can delay initial audio preparation too.

The manager displays frame-render progress and a frame-only ETA separately from
the overall workflow phase. After the final frame, it says that post-processing
remains and does not show a zero-second total ETA. Phases cover preparation,
rendering, encoder flush, encoding, muxing, finalization, file delivery and the
terminal completed/failed/cancelled states. Per-phase elapsed times, encoder
queue depths, pending mux writes, FFmpeg status/progress/input/output and output
delivery are shown when available.

Quiet phases produce at most three watchdog diagnostics; they never cancel a
job. These warnings describe lack of observed progress and are not proof of a
deadlock. Separate renderer and FFmpeg WebAssembly linear-memory measurements
are reported. Worker JS heap usage appears only when the browser exposes it.
These values do not include all browser-process memory or GPU resident memory.
The AAC compatibility path bounds combined compressed and PCM input at 128 MiB;
an over-budget full-chart request is rejected during preparation before rendering.
See the [post-render export investigation](background-export-report.md#post-render-export-stall-investigation)
for actual Svelte UI cases, delivered-file decoding and measurement limits.

## Encoding paths

| Path | Actual work | Constraints |
|---|---|---|
| Direct MP4 | WebCodecs H.264 and AAC, Mediabunny encoded-packet muxing | Both encoders checked at the requested dimensions/rate. No FFmpeg or re-encoding. Fragmented output can stream to File System Access. |
| Direct WebM | WebCodecs VP9 (VP8 fallback) and Opus; existing TOC/sample-clock semantics | Worker OPFS spool writes ordered clusters incrementally, holds the last Opus packet for discard padding, then patches the segment size. Optional direct file delivery. |
| FFmpeg remux | WebCodecs output, FFmpeg `-c copy`, then packet-only MP4 duration normalization | Diagnostic/compatibility selection; no video re-encoding. Not required by direct MP4. |
| FFmpeg audio-only MP4 | WebCodecs H.264, deterministic PCM spool, FFmpeg `-c:v copy` and AAC encoding | Preserves video without transcoding when browser AAC encoding is unavailable. PCM and compressed inputs are bounded. |
| FFmpeg software MP4 | WebCodecs VP9 (VP8 fallback)/Opus intermediate, actual libx264/AAC transcoding, packet-only MP4 duration normalization | Explicit compatibility path when native H.264/AAC is unavailable; requires working VP9/VP8 and Opus WebCodecs. No raw-frame FFmpeg fallback when all WebCodecs are absent. |

FFmpeg paths are chosen explicitly, never silently substituted. Unsupported
native MP4 encoders produce a message explaining the WebM/software alternatives.
Audio codec choices follow the container; incompatible combinations are absent.
Bitrates, resolution, integer FPS, audio/HUD, ranges, encoder hardware preference,
presets and FFmpeg libx264 CRF are configurable. Hardware preference is a request,
not a claim about the selected encoder implementation. CRF applies only to the
tested FFmpeg software path.

Pinned packages: `mediabunny` 1.62.0, `@ffmpeg/ffmpeg` 0.12.15,
`@ffmpeg/core` 0.12.10. `prepare-ffmpeg.mjs` copies the single-thread core into
the static site. Its JS/WASM is loaded only for FFmpeg operations, from this
origin; no runtime CDN is required. Single-thread mode needs no cross-origin
isolation change to unrelated website features.

Actual browser `-version` and `-encoders` output identifies FFmpeg 5.1.4,
Emscripten 3.1.40, libx264, libvpx VP8/VP9, native AAC and libopus. Encoder
availability is checked at runtime before software compatibility conversion.
The reports retain full output/configure flags, including `--enable-gpl`.

The optional core declares GPL-2.0-or-later and includes GPL libraries such as
x264. Its build/source links and notice are copied alongside the binary.
The wrapper is MIT; Mediabunny is MPL-2.0; vendored renderer provenance remains
in `crates/renderer-core/UPSTREAM.md`. Review the complete FFmpeg source/license
distribution obligations before publishing those optional static assets. This
task does not deploy or assert a completed distribution compliance audit.

## Entire-chart range

`browser_export_end.rs` adapts the native `src/export_end.rs` conservative graph
proof and cached schedule evidence. It preprocesses a fresh runtime; it does not
advance or mutate the preview/runtime used for rendering. Unknown post-preprocess
entity/audio creation, open input lifetimes, unsupported clocks or unclosed
audible loops make automatic discovery indeterminate. A manual interval remains
available; last-note beat is never used as a substitute.

The native affine clock proof is retained. Horizon directly reads scaled Runtime
Update time, so the browser additionally supports that exact clock when every
existing timescale segment is finite and strictly positive. It inverts the
actual runtime time-map anchors. Zero/negative scales and arbitrary expressions
are not guessed. Persistent non-input controllers use the existing native
1,000,000/60 timeline-second policy threshold; this is an export policy, not a
Sonolus semantic constant.

The selected end is the maximum proven finite schedule boundary, decoded BGM
duration minus LevelData offset, and known SFX/loop-stop boundary, followed by
the chosen ending tail. Persistent controllers are not treated as forever-long
chart content. Particle and HUD animation continue during that tail. Arbitrary
engine-generated infinite particle lifetimes cannot be proved exhausted by this
policy; increase the tail or use a manual end when necessary.

For frame rate `F`, manual start `S` and selected end `E`:

```
first = ceil(S * F)
exclusiveEnd = ceil(E * F)
chartFrames = exclusiveEnd - first
leadFrames = ceil(leadIn * F)       # whole-chart mode only
outputFrames = leadFrames + chartFrames
outputDuration = outputFrames / F
videoTimestampUs(i) = round(i * 1_000_000 / F)
audioSampleFrames = ceil(outputDuration * 48_000)
```

At rates such as 59 FPS, the final audio presentation boundary can extend less
than one sample beyond the video boundary. MP4 edit-list/track durations retain
that sample-quantized interval. AAC still encodes complete 1024-sample blocks;
the decoder's physical padded suffix is measured separately from presentation
duration. Optional FFmpeg output is packet-normalized without re-encoding to
retain this boundary, and its final video frame count is checked.

Implementation removes small floating point boundary noise before `ceil`.
There is no frame at `exclusiveEnd`. Lead-in holds the initial chart frame
without rerunning frame-zero lifecycle or duplicating audio events. Its repeated
visual content is an explicit intro hold; every output frame still has a distinct
timestamp. BGM/SFX are shifted consistently with the lead-in. Preview speed never
changes this clock. Export guardrails remain 600 chart seconds / 120,000 total
frames and up to 30 seconds each for lead-in/tail.

## Memory, cleanup and lifecycle

- Raw frames are closed immediately. Video encoder queue is bounded to four,
  audio to sixteen blocks, pending MP4 mux writes to approximately 32 packets.
  Both tracks are fed together to respect fragmented-muxer interleaving.
- PCM output is emitted in at most 960-sample blocks. Decoded inputs are capped
  at 128 MiB; audio event count at 200,000. Local audio decoding itself can
  transiently allocate before its decoded-size limit can be checked.
- MP4 uses fragmented muxing; File System Access writes respect sink backpressure.
  WebM keeps at most a 16 MiB interleave window and one final Opus packet, with
  compressed clusters spooled in OPFS. A normal download materializes only the
  final compressed file. Browser download/muxer copies still contribute to peak RAM.
- Downloads are capped at 512 MiB with an estimated-size check before rendering.
  FFmpeg compressed input is capped at 128 MiB; its MEMFS and WASM heap amplify
  memory use. WebM disk spooling/file delivery is capped at 2 GiB. Native device,
  quota, encoder and allocation failures are surfaced, not retried without limit.
- If worker OPFS is unavailable, WebM reports its bounded in-memory fallback.
  Direct WebM file delivery requires OPFS. Neither format stores a whole raw movie.
- Cancellation aborts renderer replay/encoding and closes encoders, muxers and
  FFmpeg workers. Normal completion/error/cancellation removes its own OPFS file.
  A five-second cancellation deadline can terminate a stalled export worker;
  the manager attempts cleanup of its identified temporary file afterward.
  A browser/process crash can still leave site storage until it is cleared.
- HTML document reload/close destroys workers. `beforeunload` requests the browser's
  ordinary confirmation, which browsers may ignore. SPA navigation is supported;
  cross-document navigation, OS sleep, page discard/freezing and power-saving GPU
  suspension cannot be made unconditionally reliable by this browser-only design.
  Export while the browser is closed requires an installed native app or a
  persistent server job, neither introduced here.

## Verification and reproduction

All scripts run from `web/` with `CARGO_TARGET_DIR=web/target` and configurable
TEMP/TMP/cache/profile paths beneath `web/`. Native FFmpeg is used only to
validate browser-generated files. No desktop sources/builds are changed.

```
node scripts/prepare-ffmpeg.mjs
node scripts/build-renderer-wasm.mjs
node node_modules/vite/bin/vite.js build --configLoader runner
node scripts/finalize-build.js
node scripts/browser-export-check.mjs              # four short encoding paths
SONO_EXPORT_CASE=pulse node scripts/browser-export-check.mjs
SONO_EXPORT_CASE=full node scripts/browser-export-check.mjs
SONO_EXPORT_CASE=full-webm node scripts/browser-export-check.mjs
SONO_EXPORT_CASE=lifecycle node scripts/browser-export-check.mjs
node scripts/validate-worker-exports.mjs
```

Set environment variables with `$env:NAME='value'` in PowerShell. The benchmark
scripts sample browser process CPU time through CDP, aggregate Windows working
set/private bytes, renderer WASM allocation and per-phase timings. Short process
sampling can miss terminated workers, and aggregate working set double-counts
shared pages; these are observations, not exact per-export CPU/RAM accounting.
Samples include the whole isolated browser and audio preparation. Encoding time
includes backpressure, while raster timing includes GPU readback where selected.

Actual results, failed probes and remaining conditions are recorded in the
[validation report](background-export-report.md) and
`artifacts/*export-verification.json`. Raw renderer parity remains
separate from lossy codec/color conversion error. No physical-device or fully
closed-browser guarantee is inferred from headless tab tests.
