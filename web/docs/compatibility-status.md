# Browser renderer verification and limits

Charts and resources stay local. These results establish parity for the tested
Horizon workload, not universal Sonolus or desktop feature parity.

The newer dedicated-worker MP4/full-chart export implementation and lifecycle
verification are documented in [background-export.md](background-export.md).
The rendering/reference results below remain separate from encoded-file fidelity.

## Feature matrix

| Feature | Behavior | Evidence and limits |
|---|---|---|
| Watch / CPU | Real interpreter, entity lifecycle, spawning, serial updates, replay | Genuine desktop CPU frames 0, 1, 30, 60, 120 plus 123/124/126-second tail checkpoints are compared at 320x180/60 FPS. Other engines and automatic endpoint inference remain unverified. |
| Skin / particles | Shared particle equations and geometry compiled for browser/WASM; CPU compositor and desktop-derived GPU draws/shader | Current production Edge 159 package comparison covers Next Sekai default and Arrow skins at 0/10/60 seconds: six native-reference frames are pixel-exact, and particle corner/alpha/sprite-color/order fingerprints match. Native Windows/Ubuntu traces are exact across 76 events using pinned libm 0.2.16. Thin-quad, filtering, lightweight-mode, clipping, broad-engine, and official-client semantic coverage remain open. Nonzero background blur is rejected by native and browser paths. See [current particle evidence](../../artifacts/conformance/renderer-particle-platform-parity-20261213/particle-platform-parity.json) and [production browser report](../../artifacts/conformance/renderer-wasm-production-browser-run-20261213-zip-member-selector/browser-verification.json). |
| HUD | Copied desktop layouts, fonts, gauges, life, combo, judgment effects, timeline and scoring | Genuine desktop frames at 0, 0.5, 2, 10 seconds match exactly on browser CPU. At 10 seconds score=25042, animated display=25039, combo=7, life=1000. Values use the native All Perfect forecast, not player replay. |
| Animated score | Native cubic count-up over 30 output frames; authoritative score separate | Source-formula tests at 30/60 FPS, replay tests and an active-transition reference frame pass. |
| Presentation packs | Local ZIP, version 1 manifest, optional profile/events, relative PNG files, `pack://id@aspect` | Real package with 90 images loads. Traversal/duplicate/schema validation is tested. Referenced video/audio/font/composition entries fail explicitly; unreferenced catalog media need not load. |
| WebGPU | Actual shader rasterization of skin/background/particles, cached textures, async readback, Auto/CPU/GPU | Earlier Edge testing used AMD gcn-5; the latest Headless Edge 159 production run used NVIDIA Ampere. Five NVIDIA Watch frames had maximum channel error 1 and zero pixels above 2. Prior HUD composites differed by at most 2. Device loss falls back to CPU visibly. HUD rasterization remains CPU after GPU readback. |
| Audio preview | BGM offset, independent gains, immediate/scheduled effects, loops/stops, rates | Browser playback and live 2x→0.5x change pass. Decode-clock anchoring and source-time offsets avoid drift/double scaling. Watch events provide no positions, so spatial audio is absent. |
| Offline export | Dedicated worker, WebCodecs H.264/AAC direct MP4 or VP9/VP8/Opus WebM; optional lazy FFmpeg compatibility | Short and full-chart artifacts, exact frame clocks, audio presentation counts and measured lifecycle tests are recorded in the newer export report. Opus decoding has exact sample length; AAC coding padding is reported separately from selected presentation length. |
| Entire chart / lifecycle | Conservative actual Watch schedule/clock proof plus decoded BGM/SFX durations and configurable tails; manual end when indeterminate | Horizon full exports use 7636 frames / 127.267 seconds including 0.5 s lead-in and 2 s tail. Hiding a tab no longer intentionally cancels offline work. Browser closing, discard and OS suspension remain limitations. |
| Audio alignment | Incremental PCM mixing/resampling with BGM/Watch timeline | A known pulse at BGM offset +0.1 appears at 0.150–0.250 seconds after decoding: zero measured error at 1 ms measurement resolution. This is not full desktop PCM parity. |
| Recording fallback | Explicit real-time MediaRecorder option preserved | May drop/repeat frames. Its current mixed-audio artifact is not covered by offline validation. |
| Playback / cancellation | Steps, seeks, rates, serialized worker, replay batches, stale-result checks | Frame-500000 seek cancels and recovers. Export cancellation releases encoders and a later frame renders. Individual synchronous callbacks/rasterizations cannot be interrupted internally. Hiding a tab pauses preview; independent offline export continues where the browser permits. |
| Resolution / mobile | Custom output up to 4096 per side / 16 MP; device/encoder checks | Actual 1080p/4K frames rendered. Svelte route fits an emulated 390x844 viewport. No physical tablet/iPad test or universal 4K guarantee. |

## Reference provenance and tolerances

`scripts/desktop-reference.mjs` executes the existing native binary with CPU,
interpreter, serial updates and identical Horizon data/settings. Generated configs,
binary SHA-256 and logs remain in `artifacts/`. Genuine PNGs/manifests are in
`desktop-horizon/` and `desktop-horizon-hud/`; browser frames are never used to
fabricate references.

The installed desktop regression hasher treats `pack://` as filesystem paths.
HUD capture therefore resolves URIs to the genuine source PNG paths in the
generated desktop config. Browser loading still resolves the original URI profile
from ZIP. No desktop source was modified.

CPU tolerance is zero. GPU f32 arithmetic and 8-bit alpha blending introduce small
rounding differences. GPU tolerance is 2 per channel, consistent with the native
particle GPU test in `src/gpu_render.rs`. Mismatch counts and mean/max errors are
retained; no tested pixel exceeds 2. Wider geometry/mode coverage is unverified.

## Browser, video and performance evidence

- Commits `4f51a67f9829eb1ce5d0a766568a57d75bc127ac` (`v1.0.3-preview.6`) and
  `903e7818579a1a299da05366ed780416998c618b` (`v1.0.3-preview.7`, 2026-12-19):
  Live GitHub prerelease
  [`v1.0.3-preview.7`](https://github.com/Sono-Suite/Sono-Renderer/releases/tag/v1.0.3-preview.7)
  passed `ci.yml` run
  [`50535796625`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50535796625)
  (`6/6` `success`) and `release.yml` run
  [`50537831840`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50537831840)
  (`7/7` `success`, publishing `Sono-Renderer-1.0.3-web-node.zip` `77,361,746`
  B, SHA-256
  `a64d9da774c15ab545668bf119b11f76e042b94aaee8c03ecb28cf2dde224e77`); prior
  [`v1.0.3-preview.6`](https://github.com/Sono-Suite/Sono-Renderer/releases/tag/v1.0.3-preview.6)
  passed `ci.yml` (`50522970485`, `6/6`) and `release.yml` (`50524911327`,
  `7/7`). `web/` is wired with `next-sekai-defaults.scp` (`effects@v5`,
  `particles@v3`, `backgrounds@v2`, `6,653,575` B, SHA-256
  `0734dc5cf5ad522fd2d7a36c10a0b5492f5b0708e30c2c71b27d45392bd363ac`); current
  WASM manifest records `buildSourceDigest`
  `3a7847feb04b1f89bb3082e0b7ed0cd6dcf3949673a5e83afe602e68e35fd820`,
  `sono_renderer_renderer_bg.wasm` `3,012,773` B (SHA-256
  `936798bcbfb7b6899cfb34c295bb676135b9c809e4fb17b102e36b3177eaf0a3`); local
  `web/` checks pass: `npm test` `43/43`, `npm run check` `0 errors, 0
  warnings`, `tsc --noEmit` `0` errors, and `npm run build` PASS. Also included
  are `render_ui.rs` + `upstream/render_ui.rs` + `renderer.rs` cached
  validation & O(N) isolation groups (UI `-34%` to `-37%`, `0.110 -> 0.073 ms`),
  `webgpu.ts` reusable `rgbBuffer` (`-6.22 MiB/frame` at 1080p),
  `Navbar.svelte` (`0 errors, 0 warnings`), `src/runtime.rs` `QuadInverse` CPU
  rasterizer (`364.35 -> 146.91 ms`, 2.48x, `12/12` identical SHA-1),
  `CompiledWatchGraph` `Const`/`GetConst`/`SetConst` (`2.638 -> 1.466 ms`,
  1.80x / 4.46x cumulative), 7 `src/gui.rs` + `src/job_manager.rs` UI-thread
  fixes, and the real 1,200-frame 1080p60 E2E video export benchmark (`Runtime
  UI` `81.696 s -> 9.586 s`, 8.52×; total E2E `95.25 s -> 21.246 s`, 4.48×;
  Render FPS `13.37 -> 67.1 FPS`, 5.02×; `0` CPU pixel diffs vs `HEAD`).
  External deployment-origin HTTP cache checks and ARM64 Android runtime
  differential remain open.
- Commit `5d14c16651f8b25594083c64f176dc10c02a696c` on `dev` (2026-12-19):
  GitHub Actions CI run
  [`50475151936`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50475151936)
  succeeded across all 6 jobs (`nse-engine-bundle` `155744783904` 29s,
  `windows-x86_64` `155744935909` **10m56s** down from 32m48s,
  `browser-renderer-wasm` `155744935913` 1m37s, `linux-x86_64` `155744936010`
  4m15s, `browser-renderer-production (ubuntu-24.04)` `155745419186` 1m24s,
  `browser-renderer-production (windows-2022)` `155745419275` 2m24s) and
  uploaded all 5 artifacts. Prerelease `v1.0.3-preview.1` run
  [`50476550178`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50476550178)
  **failed** (`release not found`): `release-metadata` (18s),
  `pinned-resources` (23s), `linux-x86_64` (9m41s), `renderer-wasm` (3m9s), and
  `web-node` (2m13s) succeeded, while `windows-x86_64` (`155749369076`, 9m34s)
  failed in `cargo clippy --locked --all-targets`
  (`examples/watermark_validation.rs:165:5` `error[E0061]`: missing argument
  #23 `Option<&Path>`), skipping `publish` (`155752068494`).
  WASM for `5d14c16` had `buildSourceDigest`
  `92a309eecdb84316036a5fa6cd8ad3ed18a7b378ea6cc8623fbed7bfe684ccdb`,
  `sono_renderer_renderer_bg.wasm` SHA-256
  `58233410c075f2ed7f6db8ef875f024fc1c290a87230d7b1c7123c9ee4fd7dca` (28/28
  frontend methods matched), mirrored `particles.rs` (byte-identical to
  `src/particles.rs`, SHA-256
  `255E0A91187CCD6E805637F2D1181A3B2A5A5901025A0B0D99C4B3B50C540A4D`), mirrored
  `watch_runtime.rs` (flat `CompiledWatchGraph` / zero-clone `VmContext` /
  linear `pending` partition), WebGPU instanced same-atlas draw batching
  (`web/src/lib/renderer/sprites.wgsl`, `web/src/lib/renderer/webgpu.ts`,
  `stepMode: 'instance'`, `arrayStride: 144`), and
  `web/src/lib/renderer/bundled-assets.ts` opt-in NSE/Skin update check, SHA-1
  verified `fflate` `.scp` Cache API override, `Reset to bundled`, and
  pre-bundled helper banner. Local checks passed: `renderer-core` `293/0`,
  `web/` `npm test` `42/42`, `npm run check` `0` errors, `tsc --noEmit` `0`
  errors, `npm run build` PASS, and Edge 159 (`amd / gcn-5`) MV parity PASS
  (`maximumChannelError: 1`, `pixelsOverTwo: 0`,
  `meanAbsoluteError: 0.0021064814814814813`).
- Commit `b7a024692cf01c8dadbc8e6dd44f2831c7819436` (2026-12-19): WASM manifest
  `web/static/renderer-wasm/sono_renderer_renderer.manifest.json` records
  `formatVersion` `2`, `bindgenVersion` `0.2.129`, `buildSourceDigest`
  `4370d6175dea5e18ff0c92d7083b2d137aee2f1a93ca581be6f5c6c2df175ec1`, and
  `rendererSessionInterfaceDigest`
  `053249036258c7a63eb9957f1bf9d16756201db2419e41317255aa654ed26ff7`. GitHub
  Actions CI run
  [`50453538593`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50453538593)
  succeeded across all 6 jobs (`browser-renderer-wasm` `155677046533`,
  `browser-renderer-production (ubuntu-24.04)` `155677548839`,
  `browser-renderer-production (windows-2022)` `155677548852`, plus desktop and
  NSE jobs) and uploaded all 5 artifacts. After fixing
  `web/tests/browser-renderer.ts` (reset MV brightness to `100` before capturing
  the WebGPU parity frame), headless Edge 159 (`amd / gcn-5`)
  `node scripts/browser-edge-mv-parity.mjs` passed (`pixelMismatchCount: 328`,
  `maximumChannelError: 1`, `pixelsOverTwo: 0`,
  `meanAbsoluteError: 0.0021064814814814813`). Web asset loading also uses
  parallel/cached `web/src/lib/renderer/bundled-assets.ts`, incremental
  `ensureFilesLoaded()`, and passes `nextSekaiSkin` to the export worker.
- Headless Edge 159 production build (2026-12-12): ten CPU references and four
  HUD references matched pixel-exactly; five NVIDIA Ampere WebGPU comparisons
  had maximum channel error 1 and zero pixels over 2. The default and custom
  `coconut-horizon-1` skin previews each drew 40 sprites. Offline, trimmed,
  synchronized, and UI exports completed, including audio-bearing exports and
  an export surviving SPA unmount; cancellation recovery passed. Full report:
  [`browser-verification.json`](../../artifacts/conformance/renderer-wasm-production-browser-run-20261212-linux-whisper/browser-verification.json).
- Edge 155 headless: real local files, production worker/WASM, CPU/AMD WebGPU,
  HUD/pack, live rate changes, device loss, seek/export cancellation, offline
  download and emulated mobile layout exercised. No unsafe WebGPU flag needed.
- Firefox 158 headless: CPU/HUD references match exactly. WebGPU is exposed but
  returns no adapter, and Auto falls back correctly. Its actual offline exports
  also pass decoder, exact audio-length and pulse-alignment checks.
- Browser decoding plus test-only FFprobe/FFmpeg validate codec, dimensions,
  frames/rate/duration, strictly monotonic per-track timestamps, exact audio
  length and distinct non-black frames. Encoded first-frame MAE is recorded
  separately from exact raw-render parity because encoded output is lossy.
- `artifacts/browser-verification.json` retains comparisons, adapter/environment,
  1080p/4K samples and export timings. Worker timing separates evaluation from
  raster/readback; the page measures canvas presentation. GPU initialization and
  initial uploads are visible in the first GPU observation. Warmed benchmarks
  use matching frames and settings; they do not imply universal device speedups.

Previous-milestone Edge warmed samples (frames 60, 61, 62; frame 59 warm-up; HUD disabled):

| Output | CPU raster mean | WebGPU raster/readback mean | Ratio |
|---|---:|---:|---:|
| 1920x1080 | 289.13 ms | 14.83 ms | 19.49x |
| 3840x2160 | 1133.33 ms | 59.67 ms | 18.99x |

Hardware: Ryzen 5 5600H, AMD gcn-5 adapter, Windows x64, 12 logical CPUs,
25,131,765,760 bytes system RAM. Cold GPU raster/setup/upload observation was
253.1 ms at 320x180. These short samples include readback but exclude Watch
evaluation (separately recorded) and page presentation. GPU resident memory was
not measured; the 256 MiB texture cap is a limit, not a measurement.

Edge's 120-frame CPU export took 1708 ms (70.26 output FPS); GPU plus CPU HUD
export took 620.8 ms for 30 frames (48.33 output FPS). These are different settings,
so they are not an export speedup comparison. Firefox's CPU export took 4037 ms
for 120 frames (29.73 output FPS). Files are 320x180; these rates do not describe
1080p/4K encoding. Raw frame benchmarks establish the measured GPU acceleration.

### Export timing diagnosis

Firefox initially decoded 312 extra samples (6.5 ms). Its Opus encoder exposes
priming-adjusted timestamps that differ from Chromium for the same continuous
PCM input. The muxer now derives packet time from the actual Opus TOC durations,
applies the supplied pre-skip once, and writes final discard padding against the
exact requested sample count. TOC interpretation follows
[RFC 6716 sections 3.1 and 3.2](https://www.rfc-editor.org/rfc/rfc6716.html#section-3.1).
It requires a real stereo Opus identification header rather than guessing one.
The regression unit test reproduces Firefox's chunk timestamps.

Both rebuilt browsers now produce exactly 96000 samples for two seconds and
48000 for trimmed one-second output. All video PTS match the fixed frame clock
within the probe's microsecond precision, and Opus packets form a continuous
clock. Both decoded pulse tests measure 0.150–0.250 seconds at 1 ms resolution.
No tolerance was increased to accommodate the original failure.

`artifacts/video-validation.json` contains four passing Edge files, including a
30-frame GPU/HUD export. `artifacts/firefox-video-validation.json` contains three
passing Firefox files. Every decoded frame is non-black and distinct. Lossy
first-frame MAE ranges from 2.45 to 2.82 channel values across those files;
this is separate from zero-error raw CPU/HUD reference comparisons.

## Resource limits and unsupported features

- Sono-GCC remains an explicit native-compilation stub returning no native
  regions. The real interpreter remains active. Parallel Watch speedup is disabled.
- Native filesystem/editor HUD import methods are excluded from the vendored
  compositor. Browser ZIP loading replaces I/O; rendering/scoring semantics and
  JSON concepts are retained. The PNG-only `image` dependency provides the same
  decoding and Triangle glyph resizing as desktop.
- A desktop profile relying on a separate filesystem `asset_root` must be packaged
  with relative resources resolved into its ZIP. Arbitrary filesystem roots and
  native absolute paths cannot be followed in the browser.
- Presentation ZIP: 128 MiB input, 10000 entries, 16 MiB per file, 16 MP per image,
  128 MiB retained decoded bitmaps. Missing required resources report their names.
- Export: 600 seconds / 120000 frames, 512 MiB compressed packets, 128 MiB decoded
  audio, 200000 Watch audio events. Video queue: four frames; audio queue: sixteen
  blocks. PCM is emitted in 960-frame blocks and VideoFrames close promptly.
  The final compressed file remains in memory; streaming to disk is absent.
- Audio export supports mono/stereo and 48 kHz stereo output. Unsupported clips
  warn; unsupported selected BGM fails. Browser decoding/resampling differences
  prevent a claim of native PCM equivalence. Opus is flushed once, and final
  discard padding preserves the requested sample boundary.
- GPU textures are capped at 256 MiB; device limits are checked. Readback and
  CPU HUD composition remain costs. GPU HUD, watermark and video/MV composition
  are not implemented. Automatic chart-end inference is deliberately conservative;
  arbitrary dynamic engines need a manual end. MP4/H.264/AAC is implemented with
  capability checks; optional FFmpeg/WASM fallback has additional memory/licensing costs.
- Source forecast is not recorded-player replay. Custom event-track profiles can
  supply score/combo/life/judgment. Unknown-chart scoring diagnostics stay visible.
- The copied native export phase/log adapter remains inactive; browser progress
  is emitted by the worker/export coordinator. No renderer stub fabricates frames.

## Reproduction

Run from `web/`; always set `CARGO_TARGET_DIR` to `web/target`. References/fixtures
read the original checkout only as optional test input; application builds are
independent. Generate fixtures/references before running the ignored HUD test.

```powershell
$env:CARGO_TARGET_DIR = Join-Path (Get-Location) 'target'
$env:TEMP = Join-Path (Get-Location) 'target/test-tmp'
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Force $env:TEMP | Out-Null
cargo check --offline -j 2 --workspace
node scripts/desktop-reference.mjs
$env:SONO_REFERENCE_END = '1'
node scripts/desktop-reference.mjs
$env:SONO_REFERENCE_END = '0'
$env:SONO_REFERENCE_HUD = '1'
node scripts/desktop-reference.mjs
node scripts/presentation-fixture.mjs
cargo test --offline -j 2 -p renderer-core --test presentation -- --include-ignored --test-threads=1 --nocapture
$env:CARGO_NET_OFFLINE = 'true'
node scripts/build-renderer-wasm.mjs
node ./node_modules/vite/bin/vite.js build --configLoader runner
node scripts/finalize-build.js
node scripts/browser-check.mjs
node scripts/validate-video.mjs
node scripts/browser-firefox.mjs
node scripts/validate-video.mjs firefox-
node --experimental-strip-types --test tests/*.test.ts tests/*.test.js
node scripts/smoke-build.js
node ./node_modules/svelte-check/bin/svelte-check --tsconfig ./tsconfig.json
```

Reference generation refuses to overwrite an existing bundle. Profiles live
under `target/` and are removed after tests. All reports, videos, screenshots and
fixture ZIPs stay in `artifacts/`. Native FFmpeg is used only for verification,
never by the application.

Tail coverage uses genuine desktop frames at 123, 124 and 126 seconds, around
Horizon's last authored beat (310 at 150 BPM, nominally 124 seconds). Edge and
Firefox match all three exactly and retain the same 29 active stage/event entities
as desktop. A return seek to frame zero/one also matches exactly afterward.
The desktop reports a separate transformed timeline; these test times describe
the output frame clock, not a newly inferred engine completion signal.

The earlier browser-specific Node suite passed 26/26 tests. On `b7a0246`
(Node v26.8.2), the web `npm test` suite passes 39/39, `renderer-core` passes
`294 passed; 0 failed; 0 ignored` (including `TestingSuite/Broken/HoloDreams+.zip`
and `Hololive.scp`), `npm run build` passes, and `npm run test:standalone-build`
passes with only `web/` and precompiled bindings, without Rust tools or parent
sources. On `5d14c16`, `web/` `npm test` passed `42/42` and `renderer-core`
passed `293/0`. On `4f51a67` (`v1.0.3-preview.6`) and `903e781`
(`v1.0.3-preview.7`), `web/` `npm test` passes `43/43`, `npm run check` reports
`0 errors, 0 warnings`, `tsc --noEmit` reports `0` errors, `npm run build`
passes, and `release.yml` job `web-node` (`155939635157`) verified the
standalone build and Edge smoke test against the generated WASM and
presentation archive. Current Edge 159 checks cover CPU/GPU, MV parity (max
channel error 1, zero pixels over 2), default/custom skin previews,
audio-bearing exports, cancellation recovery, and SPA unmount.

`npx tsc --noEmit` reports zero errors (the earlier implicit-any binding in
`src/routes/(site)/_site/levels/+page.ts` is resolved). `Navbar.svelte` now
reports zero errors and zero warnings (the pre-existing image-alt warning is
resolved).

## Acceptance scope

Horizon execution, genuine reference comparison, HUD/animated score, local
packs/URIs, real WebGPU, CPU fallback, playback, cancellation, offline files and
audio-clock alignment have direct evidence. Physical mobile support, universal
desktop parity, all media kinds, automatic chart endpoints, engines and exhaustive GPU edge
cases remain **UNVERIFIED** or unsupported as listed. Do not describe this build
as universally desktop parity complete.

## Filesystem audit

The browser-only filesystem note from the earlier audit snapshot does not describe the active repository-wide conformance work: shared and desktop Rust sources are also in scope, and current changes are tracked in [the consolidated progress record](../../docs/PROGRESS.md). No staging, commit, or deployment was performed during the current validation. Browser profiles, references, video files, and build outputs remain under this project.

Boundary exception discovered during verification: inherited Node server tests
initially created and cleaned up fixtures in the OS temporary directory. Their
default scratch location, and the production smoke script's default, have now
been changed to `web/target/test-tmp`. Both were rerun successfully there. Thus
the entire session cannot be described as having kept every temporary write
inside `web/`, even though the final project changes and artifacts are confined.
