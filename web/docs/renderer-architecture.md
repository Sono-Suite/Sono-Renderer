# Browser rendering architecture

```mermaid
flowchart TD
  Files[Local engine / chart / SCP / HUD ZIP] --> Worker[Serialized worker]
  Worker --> Watch[Bounded readers and real Rust Watch runtime]
  Watch --> Packet[FramePacket: draws, particles, transforms, report, HUD state]
  Packet --> CPU[Existing CPU rasterizer]
  Packet --> Draws[Desktop-derived GPU draw preparation]
  Draws --> GPU[WebGPU shader draws and readback]
  CPU --> HUD[Desktop CPU HUD compositor]
  GPU --> HUD
  HUD --> Canvas[Preview canvas / dedicated export OffscreenCanvas]
  Canvas --> Video[WebCodecs fixed-timestamp video]
  Watch --> Audio[Watch events and pre-roll schedules]
  Audio --> PCM[Incremental PCM mixer]
  PCM --> Opus[WebCodecs AAC / Opus]
  Video --> WebM[Direct MP4 / incremental WebM muxer]
  Opus --> WebM
```

## Portable core

`src/upstream` vendors Watch lifecycle, formats, skin modes, particles,
diagnostics, desktop HUD composition and Sono-Overlay scoring. The Watch
evaluator is compiled from the same root `src/runtime.rs` source by both native
and browser crates. Both also compile the shared root modules
`src/watch_block_policy.rs`, `src/watch_memory_address.rs`, and
`src/watch_numeric.rs`. Browser-only evaluator regressions live in
`src/runtime_browser_tests.rs`. Lifecycle orchestration, package formats, and
render adapters remain duplicated or adapted; this is a shared evaluator, not a
fully shared renderer crate. `UPSTREAM.md` records licensing and adaptations.

`BrowserRenderer::evaluate_frame` advances one authoritative runtime and builds
a `FramePacket`. CPU `rasterize_packet` and GPU preparation consume that state.
GPU failure calls `rasterize_last_frame` without executing Watch again. Backward
or equal-frame requests, FPS/aspect changes and data reloads reset/replay. Equal
frame replay recovers initialization audio schedules. Size changes at an unchanged
aspect do not alter the Watch screen geometry.

The worker yields between replay batches of at most 32 frames, reports progress
and checks cancellation generations. Requests are serialized; data/config changes
cannot race a half-rendered frame. The page rejects stale results and closes
their bitmaps. A single callback or rasterization is still synchronous.

## CPU and GPU

`browser_gpu.rs` adapts native draw preparation: sorted geometry, source UVs,
runtime transforms, perspective weights, tint, background/mask and particle draws.
It sends 36-float uniforms and texture identities, never a CPU-rasterized image.
`sprites.wgsl` is copied from the desktop shader.

`webgpu.ts` owns async adapter/device/pipeline creation, texture caching, ordered
blended draws, frame target and aligned readback buffer. Auto/explicit GPU requests
fall back visibly when unavailable or lost. Explicit CPU remains usable. Resources
are reused and temporary uniforms released; limits and validation errors are checked.

HUD currently uses the desktop CPU compositor after GPU readback, preserving its
semantics. GPU HUD is a known limitation. Readback is required by the current
canvas/VideoFrame export path. RGB packing uses direct indexing; the worker
reuses OffscreenCanvas/RGBA storage and the page resizes only when dimensions change.

## Presentation packages

A local ZIP has one `presentation-pack.json`, optional `ui-profile.json`, PNGs
and an optional referenced gameplay-event JSON. Without a profile it uses the
vendored default desktop HUD. Layout/font/scoring/timeline/animation fields are
preserved; the route exposes HUD, animated-score and timeline-duration controls.

`browser_presentation.rs` replaces filesystem access with bounded ZIP reads.
It validates paths/IDs, resolves relative files and `pack://id@aspect`, decodes
needed assets and uses desktop Triangle glyph resizing. Bare URIs choose the
base source, matching native loading; responsive layout remains in the compositor.
Missing resources and referenced unsupported media produce explicit diagnostics.

The forecast is a declared All Perfect model for recognized chart archetypes,
not recorded player performance. Profiles may supply event tracks. Displayed
score uses the original 30-output-frame cubic animation while authoritative
score, combo and life stay separate. FramePacket retains evaluated HUD state.

## Offline export

`export-manager.ts` survives Svelte route changes. `export.worker.ts` and
`worker-export.ts` own a separate renderer worker, OffscreenCanvas and encoders.
`offline-export.ts` retains the shared frame-grid helper and earlier test adapter.
`round(index*1000000/fps)` supplies timestamps independent of preview or wall time.
Pre-roll uses evaluation-only calls and retains frame-zero future schedules.

VideoEncoder checks H.264/VP9/VP8, bounds its queue and closes VideoFrames.
Document-side offline Web Audio decoding supplies local PCM without playback.
The existing voice plan preserves minimum
distance, overlap, loops/stops and BGM offset. PCM mixes/resamples stereo at 48 kHz
in 960-frame blocks. Opus waits for dequeue and flushes only once at the end.

Direct MP4 uses Mediabunny encoded-packet muxing and optional file streaming.
`webm.ts` incrementally writes ordered clusters into worker OPFS, then finalizes
finite segment size, keyframe cues, Opus pre-skip and discard padding. Decoded
audio, compressed downloads, queues and temporary storage have explicit caps.
`ffmpeg-export.ts` lazily loads a local single-thread core only for selected
compatibility remuxing/transcoding. Direct MP4 never requires FFmpeg. See
[background-export.md](background-export.md) for range proofs, exact frame counts,
AAC padding, lifecycle limits, licensing and reproduction commands.
MediaRecorder remains an explicitly labeled real-time fallback.

## Verification and maintenance

Optional native references execute the existing desktop binary against read-only
fixtures. Only test tools need those inputs. Production builds use vendored source
and resources within this workspace. Native FFmpeg/FFprobe are test-only
validators; optional FFmpeg/WASM runs wholly inside browser workers.

Edge verification exercises the production worker and actual Svelte route.
Firefox uses its own isolated profile. Reports, screenshots and videos stay under
this project. See compatibility status for actual evidence and unverified cases.

For upstream updates, compare with the recorded commit, preserve browser loaders
and frame boundaries, update provenance, then rerun native fixture/HUD, WASM,
reference/GPU, audio/video and website checks. Extraction helpers are optional
maintenance tools and refuse to overwrite an existing compositor/shader.
