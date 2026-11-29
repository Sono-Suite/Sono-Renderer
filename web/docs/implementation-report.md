# Browser parity implementation report

This is the preceding parity milestone's report. For the subsequent independent
export worker, MP4/FFmpeg integration and background/full-chart results, see
[background-export.md](background-export.md) and its linked current verification.

This iteration implements real local Watch rendering, native-derived HUD and
presentation packages, offline audio/video export, and actual WebGPU draws.
The scope of demonstrated parity is the Horizon fixture and checkpoints below.
It is not a claim of universal desktop parity.

## Acceptance results

| Gate | Result | Evidence |
|---|---|---|
| Real Horizon Watch execution | PASS | Production WASM worker in Edge 155 and Firefox 158; 2229 entities loaded. |
| Genuine desktop comparison | PASS | CPU opening checkpoints plus backward seek/step: zero pixel mismatches, zero max/mean error in both browsers. The three genuine native tail references at 123/124/126 seconds also match exactly in both browsers, including 29 active entities. |
| Material discrepancies investigated | PASS for tested fixtures | Native PNG decoding and glyph resizing retained for exact HUD parity; Firefox Opus timing discrepancy diagnosed and fixed. Exhaustive engine/geometry and endpoint coverage remains UNVERIFIED. |
| Real deterministic offline video | PASS | Actual browser playback and FFmpeg decoding of VP9/WebM output, explicit fixed frame grid and trimmed interval. |
| Frame/timestamp/duration/dimension validation | PASS | Edge four files and Firefox three files; main output 320x180, 60 FPS, 120 distinct non-black frames, two seconds. |
| Audio synchronization | PASS for clock tests | 96000 stereo sample frames at 48 kHz; known offset pulse decoded at 0.150–0.250 seconds, zero measured error at 1 ms resolution in both browsers. Full desktop PCM equivalence is UNVERIFIED. |
| HUD and animated score | PASS | Four genuine desktop checkpoints: zero mismatches; frame 600 has score 25042 and animated display 25039. Native 30/60 FPS transition tests pass. |
| Presentation packages and URIs | PASS for supported PNG resources | Local 90-image ZIP, original `pack://` references, validation and native-derived layout. Referenced unsupported media fails explicitly. |
| Actual GPU rasterization | PASS | AMD gcn-5 shader draws render sprites/background/particles; not a CPU texture upload. HUD remains CPU. |
| GPU/CPU parity | PASS for tested checkpoints | Watch max channel error 1; HUD composite max 2; no tested pixel exceeds 2. |
| CPU fallback | PASS | Forced Edge device loss and Firefox's absent adapter both recover through CPU. |
| Playback/seeking | PASS for exercised paths | Forward/backward seek, step, actual Svelte route loading, live 2x to 0.5x rate change. |
| Cancellation/cleanup | PASS for exercised paths | Frame-500000 seek cancellation, export cancellation and subsequent rendering; isolated profiles removed. Individual synchronous callbacks remain uninterruptible. |
| Production build | PASS | Vite static build, finalizer and isolated production artifact test. |
| Filesystem boundary | FINAL PROJECT DIFF PASS; SESSION TEMPORARY-WRITE GATE FAILED | Intentional source/build/artifact changes are confined to web. Inherited server tests initially used and cleaned OS temporary fixtures; corrected to web/target/test-tmp and rerun. This exception cannot be retroactively described as compliant. |

No physical mobile device was tested. The 390x844 result is an emulated viewport
in headless Edge with scroll width 390. Firefox's worker/WASM/export path ran in
the actual installed headless browser; its Svelte UI was not separately automated.

## Commands and results

Commands run from `web/` with `CARGO_TARGET_DIR=web/target` for every Cargo build.
Remaining checks also set `TEMP`/`TMP=web/target/test-tmp`; scripts use local
profiles/output directories. No full desktop test suite or root build ran.

| Check | Command | Result |
|---|---|---|
| Rust workspace | `cargo check --offline -j 2 --workspace` | PASS; copied native-only adapters retain unused-code warnings. |
| Rust formatting | Targeted `rustfmt --edition 2021` on browser adapters, bridge, presentation test and newly vendored presentation files | Applied and checked; no root formatting. |
| Watch fixture | `cargo test --offline -j 2 -p renderer-core --test fixture_smoke -- --test-threads=1 --nocapture` | PASS; actual Horizon sprites, particles and six effect clips exercised. |
| Presentation | `cargo test --offline -j 2 -p renderer-core --test presentation -- --include-ignored --test-threads=1 --nocapture` | PASS, 3/3 including genuine native HUD PNGs at frames 0, 30, 120, 600. |
| WASM/bindings | `CARGO_NET_OFFLINE=true node scripts/build-renderer-wasm.mjs` (PowerShell environment assignment) | PASS; actual release WASM and wasm-bindgen output generated locally. |
| Node unit suite | `node --experimental-strip-types --test tests/*.test.ts tests/*.test.js` | PASS, 23/23. |
| Renderer TypeScript | `tsc --ignoreConfig --noEmit --strict --skipLibCheck --allowImportingTsExtensions --target ES2022 --module ESNext --moduleResolution Bundler --lib ES2022,DOM` with renderer modules and browser test | PASS. |
| Full project TypeScript | Existing project `tsc --noEmit` | FAIL: pre-existing levels route line 4 implicit-any binding; unrelated file preserved. |
| Svelte | `node node_modules/svelte-check/bin/svelte-check --tsconfig ./tsconfig.json` | PASS, zero errors; one existing Navbar alt warning. |
| Production | `node node_modules/vite/bin/vite.js build --configLoader runner` then `node scripts/finalize-build.js` | PASS; existing unused qrcode import warning retained. |
| Independent static artifact | `node scripts/smoke-build.js` | PASS without source, node_modules or renderer backend. |
| Edge | `node scripts/browser-check.mjs` | PASS including actual route, GPU, HUD, cancellation, export and mobile viewport. |
| Firefox | `node scripts/browser-firefox.mjs` | PASS; no adapter, visible CPU fallback. |
| Export validation | `node scripts/validate-video.mjs` and `node scripts/validate-video.mjs firefox-` | PASS, seven actual artifacts, real decoder validation and exact sample lengths. |

The WASM source uses the existing interpreter, entity lifecycle, particles and CPU
rasterizer. Native Sono-GCC remains a declared unavailable acceleration stub;
serial execution replaces native parallelism. Native filesystem/editor imports
and export progress adapters are replaced by local ZIP loading and worker/export
progress. No stub supplies fabricated frames. Every exclusion is described in
[compatibility status](compatibility-status.md).

## Implementation files

Paths below are relative to `web/`. Existing unrelated website changes were
preserved; Git tracks much of this supplied website as untracked, so `git diff`
alone cannot enumerate its contents.

| Area | Files added or updated in this iteration |
|---|---|
| Portable rendering boundary | `crates/renderer-core/src/renderer.rs`, `src/lib.rs`, `src/browser_gpu.rs`, `src/browser_presentation.rs` |
| Native presentation reuse | `crates/renderer-core/src/upstream/render_ui.rs`, `sono_overlay_scoring.rs`, `presentation_assets.rs`; `resources/default-ui.json`; `UPSTREAM.md` |
| Dependencies and WASM | `crates/renderer-core/Cargo.toml`, `Cargo.lock`, `crates/renderer-wasm/src/lib.rs`; generated `static/renderer-wasm/` JS, WASM and declarations |
| Browser backends/bridge | `src/lib/renderer/renderer.worker.ts`, `client.ts`, `webgpu.ts`, `sprites.wgsl`, `assets.d.ts` |
| Audio/export | `src/lib/renderer/audio-effects.ts`, `offline-audio.ts`, `offline-export.ts`, `webm.ts` |
| Existing renderer route | `src/routes/(site)/_site/renderer/+page.svelte` |
| Tests | `tests/browser-renderer.ts`, `offline-export.test.ts`, `audio-effects.test.ts`, `server.test.js`; `crates/renderer-core/tests/presentation.rs` |
| Reproduction helpers | `scripts/desktop-reference.mjs`, `presentation-fixture.mjs`, `extract-presentation.mjs`, `extract-gpu-shader.mjs`, `browser-check.mjs`, `browser-firefox.mjs`, `validate-video.mjs`, `smoke-build.js`, `build-renderer-wasm.mjs` |
| Project/docs | `.gitignore`, `package.json`, `README.md`, `RENDERER.md`, `docs/archive/parity-roadmap.md`, `renderer-architecture.md`, `compatibility-status.md`, `implementation-report.md` |

Generated references, isolated configs, native executable SHA-256/logs, benchmark
samples, videos and screenshots are in ignored `artifacts/`. Cargo output and
temporary profiles are in `target/`. Static output is in `build/` and
`.svelte-kit/`. No stage, commit or deployment was performed. Root
`assets/default.json` remains untouched.

## Measurements and remaining work

The [feature matrix and measured benchmark table](compatibility-status.md) records
CPU/WebGPU timings and exact coverage. Edge's warmed raster/readback means were
289.13 vs 14.83 ms at 1080p and 1133.33 vs 59.67 ms at 4K (19.49x/18.99x).
GPU memory usage was not measured. These three-frame samples do not promise
universal device performance or GPU export speedup.

Remaining work is concrete: broader geometry/blending/mode and additional chart-tail
fixtures; other engines; physical mobile tests; native PCM comparison; streaming
large exports; GPU-resident HUD/presentation and encoder input; video/MV,
watermark and non-PNG presentation media. MP4 muxing and automatic chart-end
inference are absent. Desktop asset-root overrides must be flattened into local
package-relative resources. Existing MediaRecorder behavior is retained but its
mixed-audio artifact was not revalidated in this iteration.

Evidence files: `artifacts/browser-verification.json`,
`firefox-full-verification.json`, `video-validation.json`,
`firefox-video-validation.json`, `desktop-horizon/reference.json`,
`desktop-horizon-hud/reference.json`, `desktop-horizon-end/reference.json`, and
the corresponding genuine PNGs/videos. Horizon's only BPM is 150 and its last
authored beat is 310 (nominal 124 seconds); the three tail checkpoints surround
that boundary. They do not establish an API for inferring an engine's completion.
