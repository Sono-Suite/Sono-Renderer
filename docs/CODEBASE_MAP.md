# Codebase Map

A concise 1-page orientation map for contributors and AI agents.

## Module Ownership

| Path | Responsibility |
| --- | --- |
| `src/main.rs`, `src/gui.rs`, `src/lib.rs` | Native desktop entrypoint, iced GUI, and library exports. |
| `src/runtime.rs`, `src/watch*.rs` | Sonolus Watch VM, scheduler, memory/block policy, numeric helpers, and diagnostics. |
| `src/formats.rs`, `src/zip_member.rs`, `src/compatibility.rs` | SCP/Sonolus package parsing, zip member helpers, and strict/compat validation policy. |
| `src/render.rs`, `src/gpu_render.rs`, `src/render_ui.rs`, `src/particles.rs`, `src/skin_render_mode.rs`, `src/sono_overlay_scoring.rs` | CPU/GPU rendering, HUD/UI compositing, particle simulation, skin render modes, and overlay scoring. |
| `src/audio.rs`, `src/media_audio.rs`, `src/audio_prepass_profile.rs`, `src/audio_input.rs` | Audio decoding, mixing, hold/SFX prepass, and microphone capture. |
| `src/offline.rs`, `src/video_export.rs`, `src/ffmpeg.rs`, `src/export_*.rs` | Offline render jobs, FFmpeg video/MV export pipeline, progress, and end-screen control. |
| `src/presentation_assets.rs`, `src/composition.rs`, `src/chart_studio.rs`, `src/subtitles.rs`, `src/tempo_analysis.rs` | Presentation pack loading, optional Presentation Studio / Chart Studio, subtitles, and tempo analysis. |
| `src/admin.rs`, `src/job_*.rs`, `src/config_profiles.rs`, `src/store_paths.rs`, `src/nse_updater.rs` | Hosted admin console, job queue/config, profiles, storage paths, and NSE asset updates. |
| `web/crates/renderer-core/` | Browser-adapted Rust renderer crate (compiled to WASM via `web/crates/renderer-wasm/`). |
| `web/crates/renderer-wasm/` | `wasm-bindgen` entrypoint that generates `web/static/renderer-wasm/` (do not hand-edit). |
| `web/src/lib/`, `web/src/routes/` | SvelteKit frontend (`(site)` and `(sonolus)` routes), API/server helpers, WebGPU/renderer bridge, and UI components. |
| `web/server.js`, `web/scripts/`, `web/tests/` | Standalone Node server, packaging/WASM build scripts, and Playwright/Node tests. |

## Directly Shared vs `upstream/` Mirrored Files

`web/crates/renderer-core/src/lib.rs` consumes root `src/` in two ways:

- **Directly shared via `#[path = "../../../../src/..."]`** (single source of truth; edit in `src/` only):
  - `src/runtime.rs`
  - `src/watch_block_policy.rs`
  - `src/watch_memory_address.rs`
  - `src/watch_numeric.rs`
  - `src/zip_member.rs`
- **Mirrored under `web/crates/renderer-core/src/upstream/`** (must be kept in sync manually when changing root `src/`):
  - `formats.rs`
  - `particles.rs`
  - `presentation_assets.rs`
  - `render_ui.rs`
  - `skin_render_mode.rs`
  - `sono_overlay_scoring.rs`
  - `watch.rs`
  - `watch_diagnostics.rs`
  - `watch_runtime.rs`
- **Browser-only modules in `web/crates/renderer-core/src/`**: `browser_export_end.rs`, `browser_formats.rs`, `browser_gpu.rs`, `browser_presentation.rs`, `export_control.rs`, `export_progress.rs`, `performance.rs`, `renderer.rs`, `sono_gcc.rs`, `runtime_browser_tests.rs`.

## Benchmark Harnesses

- `tests/bench_watch_opt.rs` — Watch VM scheduling / execution micro-benchmarks.
- `tests/bench_cpu_raster.rs` — CPU rasterization / UI compositing micro-benchmarks.

## Pre-Bundled Assets

- `assets/nse/` — Embedded native Next Sekai Engine bundle (`next-sekai-engine.zip`, `next-sekai-skin.scp`, `next-sekai-defaults.scp`, plus JSON manifests).
- `web/static/nse/` — Mirror of the NSE bundle served by the web frontend.
- `web/static/presentation/` — Pre-packaged UI presentation pack (`next-sekai-ui-pack-6da6e312f308.zip`), `manifest.json`, and pinned `PROSEKA_FAITHFUL_ASSET_TERMS.md` (its LF-normalized SHA-256 is pinned in `web/static/presentation/manifest.json` and `assets/presentation-source-manifest.json`; only update alongside `npm run presentation:package`).
- `web/static/renderer-wasm/` — Generated WASM bindings and metadata (`buildSourceDigest`); rebuild with `npm run renderer:wasm` from `web/`.

## CI & Release Workflows

- `.github/workflows/ci.yml` — Runs native, web, standalone build, and WASM checks on pushes/PRs.
- `.github/workflows/release.yml` — Triggered by `v<version>-preview.<N>` (prerelease on `dev`) or `v<version>` (stable) tags; builds Windows installer + portable ZIP (`renderer.exe`), Linux `.tar.gz`, standalone `web-node.zip`, checksums, and manifests.
