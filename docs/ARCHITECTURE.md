# Architecture

Sono-Renderer 1.0.3 is a native desktop renderer and browser renderer for
Sonolus 1.1.5 Watch behavior. The native crate is the root Rust package
(`Cargo.toml`, `src/`). The browser Rust workspace is `web/Cargo.toml`, with
`web/crates/renderer-core` and `web/crates/renderer-wasm`. The browser UI is
SvelteKit under `web/src/`; shared browser-facing code and workers are under
`web/src/lib/renderer/` and `web/src/lib/workers/`.

## Runtime and lifecycle

`src/runtime.rs` contains `WatchVm` and Watch evaluation. `src/watch.rs`,
`src/watch_runtime.rs`, and `src/watch_diagnostics.rs` provide Watch frame,
state, and diagnostic integration. The same upstream source is mirrored in
`web/crates/renderer-core/src/upstream/`; changes to mirrored sources must
preserve that relationship. Runtime inputs include chart/engine data, level
resources, timing, and selected render resources. A frame evaluates Watch
instructions and emits render state and frame audio events. Callbacks and
per-frame state are tied to VM/context execution; resource and renderer
owners outlive a frame, while frame-local events are consumed by the host.
Consult the implementations before changing callback ownership, memory
layout, evaluation order, or error propagation: those details are semantic.

The VM memory representation and engine-provided arrays are handled alongside
`WatchVm` in `src/runtime.rs` and shared renderer-core upstream modules. Exact
arity, evaluation order, numerical edge behavior, and declared clip/resource
bindings are observable behavior. The browser `RendererSession` in
`web/crates/renderer-wasm/src/lib.rs` owns a renderer-core session and exposes
the generated `wasm-bindgen` interface, frame results, diagnostics, and audio
event JSON to JavaScript.

## Native rendering

The native application entry and desktop UI are in `src/main.rs` and the
native UI modules in `src/`. Watch rendering feeds the renderer's CPU and GPU
paths. `wgpu` is configured for Vulkan, GLES, DX12, and WGSL in `Cargo.toml`;
GPU availability and backend selection vary by platform. CPU output is a
deterministic reference path for supported operations. GPU comparisons use
the established regression tolerances rather than assuming identical pixels.

`src/render_ui.rs` and related profile/render-mode modules compose gameplay
HUD layers, score, life, combo, judgement, and custom presentation data.
`ui-profiles/` contains profile configuration. `src/particles.rs` and effect
modules provide particle and effect rendering. Resource selection remains generic for compatible engines and custom packages.

## Browser rendering

`renderer-core` shares Watch/runtime and rendering code with the native
application through its upstream imports. `renderer-wasm` wraps the core for
JavaScript. `web/src/lib/renderer/` manages browser sessions and backend
selection; browser rendering can use WebGPU or CPU fallback. Worker modules
under `web/src/lib/workers/` handle browser rendering/export work without
requiring the Svelte UI to own low-level frame processing. The UI route
`web/src/routes/(site)/_site/renderer/+page.svelte` connects chart/resource
selection, preview, audio event playback, and export controls.

Generated WASM and interface files are under `web/static/renderer-wasm/` in
the checked-out release tree. They are generated and validated by
`npm run renderer:wasm` from `web/`, using the pinned wasm-bindgen toolchain.
Do not hand-edit generated bindings.

## Audio, video, and export

Watch emits effect audio events; browser playback and decoding are implemented
in `web/src/lib/renderer/audio-effects.ts`. Native audio uses the Rust audio
stack. Chart audio and effect audio have separate roles. Browser media export
and frame composition are implemented in the web renderer/export modules,
including FFmpeg WebAssembly integration. Native MV composition/export lives
in the root Rust export modules and `scripts/` packaging helpers. Video/audio
inputs, frame timing, composition, and output packaging have distinct
lifetimes; see the focused historical evidence available from
`docs/archive/README.md` before changing those pipelines.

## Sono-GCC

Sono-GCC is an optimization path in the Watch/runtime implementation, with
source and coverage in `src/` and historical design/performance evidence
listed by the archive index. It is not a standing optimization target.
Preserve Watch semantics and compare performance against measured baselines
before any separately authorized change.

## Resources and configuration

Bundled resource packs and presentation packages are verified by `web` npm scripts and workflow checks. Native distribution
resources are installed by packaging scripts. Resource manifests, checksums,
and legal notices must remain consistent. User profiles and cache behavior
are documented in the active configuration and user guides. Do not change
saved-profile formats or resource resolution semantics without compatibility
analysis.
