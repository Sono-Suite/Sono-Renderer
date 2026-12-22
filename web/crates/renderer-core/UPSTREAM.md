# Shared source and browser adaptations

`src/upstream/` contains shared implementation source mirrored from this
repository's root Rust package at the v1.0.3 baseline. Files include
`watch.rs`, `watch_runtime.rs`, `formats.rs`, `skin_render_mode.rs`,
`particles.rs`, `watch_diagnostics.rs`, `render_ui.rs`,
`sono_overlay_scoring.rs`, and `presentation_assets.rs`. The mirror is an
internal source-sharing arrangement; it does not indicate dependence on or
affiliation with an external product project.

`resources/default-ui.json` corresponds to the root UI profile at the baseline.
`src/browser_gpu.rs` adapts draw preparation from the native GPU renderer, and
`web/src/lib/renderer/sprites.wgsl` contains the corresponding shader source.
Browser loading and filesystem differences may require local adaptations.
Inspect import and generation scripts before changing a mirrored file.

## Historical source-sharing details

`resources/default-ui.json` is copied from `ui-profiles/default.json` at the same
commit. `src/browser_gpu.rs` adapts draw preparation from `src/gpu_render.rs`,
and `web/src/lib/renderer/sprites.wgsl` vendors its shader. Current Sono-Renderer
project-owned software uses `AGPL-3.0-or-later` in the repository
root `LICENSE` (with organization-only additional permissions in `LICENSE-EXCEPTIONS.md`); shader extraction does not run during application builds.

The browser crate compiles the shared Watch evaluator directly from the
repository-root `src/runtime.rs`; it is not a copied file under `src/upstream/`.
Shared block-write policy, memory-address, and numeric helpers also live at the
root and are compiled by both crates. Browser-only evaluator regressions are in
`src/runtime_browser_tests.rs`.

Browser-specific edits to copied files are limited to reusable boundaries:

- `formats.rs` exposes the existing skin-transform and PNG decoders within the
  crate and factors particle decoding to accept verified in-memory data and
  texture bytes. Desktop particle ZIP loading calls the same decoder.
- `watch_runtime.rs` stores a clone of `WatchData` so `BrowserRenderer` can
  retain its Watch runtime across frames without a self-referential borrow. The
  clone shares the Watch node `Arc`. A profiling helper was split into field
  inputs to keep mutable profiling updates disjoint from interpreter graph
  borrows.
- `render_ui.rs` uses the vendored default profile and exposes decoded local
  asset/event injection. The original compositor, animation formulas and scoring
  behavior are retained. Browser ZIP loading replaces image/filesystem import;
  PNG decode and Triangle resizing use the same `image` dependency as desktop.
- `presentation_assets.rs` retains manifest serialization types; filesystem
  inspection and native media probing are replaced by bounded browser loading.

The portable crate adds `browser_formats.rs` for bounded in-memory package
loading and `renderer.rs` for the browser frame boundary. Watch operation
semantics come from the shared root evaluator; browser lifecycle evaluation and
rasterizer adapters remain their own implementations.

Native Sono-GCC compilation is represented by a browser-only stub in
`src/sono_gcc.rs`. It reports compilation as unsupported and returns no native
regions, so the shared Watch evaluator remains the browser's only execution
path.
Desktop GUI/server/FFmpeg implementations and synchronous native WGPU device
setup are not compiled into this workspace. Browser `webgpu.ts` owns asynchronous
device setup and consumes the adapted draw preparation/shader. HUD composition
currently remains CPU after GPU readback.

To incorporate upstream changes, compare the listed vendored files against a
newer Sono-Renderer revision; compare the shared `src/runtime.rs` separately
because it is the active evaluator source. Port relevant vendored changes into
`src/upstream/`, preserve the separate browser input boundary and renderer
adapter, update this commit identifier, then rerun native/WASM, genuine CPU/HUD
reference, GPU, audio/video artifact and frontend checks. Extraction scripts are maintenance helpers only;
they require an explicitly available upstream checkout and refuse to overwrite
an existing browser compositor or shader. Normal builds require no sibling repo.

`src/browser_export_end.rs` adapts `src/export_end.rs`'s conservative graph proof,
affine-clock analysis and finite/persistent schedule policy. Browser audio duration
comes from the document's offline decoder rather than native audio/FFmpeg. The
browser additionally supports a direct scaled Runtime Update clock by inverting
the existing runtime time-map when all scales are positive. Unknown clocks and
dynamic entity/audio creation remain indeterminate; explicit manual ranges are
required. Discovery creates a fresh runtime and does not modify playback state.
