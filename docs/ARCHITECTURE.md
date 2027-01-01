# Architecture

Sono-Renderer 1.2.2 (version per `Cargo.toml`; corrected from 1.0.3 on 2026-12-26) is a native desktop renderer and browser renderer for
Sonolus 1.1.5 Watch behavior. The native crate is the root Rust package
(`Cargo.toml`, `src/`). The browser Rust workspace is `web/Cargo.toml`, with
`web/crates/renderer-core` and `web/crates/renderer-wasm`. The browser UI is
SvelteKit under `web/src/`; shared browser-facing code and workers are under
`web/src/lib/renderer/` (including its `*.worker.ts` files).

## Runtime and lifecycle

`src/runtime.rs` contains `WatchVm` and Watch evaluation. `src/watch.rs`,
`src/watch_runtime.rs`, and `src/watch_diagnostics.rs` provide Watch frame,
state, and diagnostic integration. `web/crates/renderer-core/src/lib.rs`
compiles these root files directly (via `#[path]` into `../../../../src/`), so
they are not copied. Only `formats.rs`, `particles.rs`, `render_ui.rs`, and
`sono_overlay_scoring.rs` are mirrored under
`web/crates/renderer-core/src/upstream/`; changes to those must preserve that
relationship. Runtime inputs include chart/engine data, level
resources, timing, and selected render resources. A frame evaluates Watch
instructions and emits render state and frame audio events. Callbacks and
per-frame state are tied to VM/context execution; resource and renderer
owners outlive a frame, while frame-local events are consumed by the host.
Consult the implementations before changing callback ownership, memory
layout, evaluation order, or error propagation: those details are semantic.

The VM memory representation and engine-provided arrays are handled alongside
`WatchVm` in `src/runtime.rs` (compiled directly by
`web/crates/renderer-core/src/lib.rs`, so `wasm32` inherits changes
automatically). Entity memory (`ENTITY_MEMORY_BLOCK = 4000`, slots below
`DENSE_ENTITY_MEM_CAP = 4096`) uses a contiguous `Option<Arc<Vec<f64>>>` slab
(`Memory.entity_mem`) as its single authoritative storage, with slots at or
above `4096` and all sparse blocks remaining in `values` (`Arc<BTreeMap<...>>`).
Sequential `invoke_entity` calls use `Memory::callback_view_owned` so unique
entities mutate `entity_mem` in place with zero copy-on-write cloning, and
`into_watch_entity_parts` takes an O(1) fast path whenever `values_dirty` is
false. `differs_outside_overlay` short-circuits in O(1) under the same
condition. Exact arity, evaluation order, numerical edge behavior, and declared
clip/resource bindings are observable behavior. The browser `RendererSession`
in `web/crates/renderer-wasm/src/lib.rs` owns a renderer-core session and
exposes the generated `wasm-bindgen` interface, frame results, diagnostics, and
audio event JSON to JavaScript.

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
(`web/src/lib/renderer/*.worker.ts`) handle browser rendering/export work without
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

Sono-GCC is the optional, experimental native back end for strict Watch
callbacks (`src/sono_gcc.rs`), off by default. The Watch-to-WebAssembly
compiler used by the browser (`web/crates/renderer-core/src/watch_wasm_jit.rs`)
emits a module, and `src/runtime/native_jit.rs` translates it to machine code
with Cranelift inside the renderer process. No Rust toolchain or other compiler
is needed on the user's machine.

Compiled callbacks share the process's memory and call the runtime through
`src/runtime/jit_bridge.rs`, the same bridge the browser uses. Temporary,
Entity Memory, Engine ROM and the entity data and shared arrays are read
directly; other blocks, and operations without a compiled form, go through
`WatchVm`. Tracing, accounting and diagnostics always use the interpreter.

Native code has no guard against running out of stack, so a module whose calls
can recurse or nest too deeply is refused and the graph stays interpreted.
Compiled programs are kept in memory only, at most four per process. Any change
to the emitter affects both the browser and the desktop back end.

## Resources and configuration

Bundled resource packs and presentation packages are verified by `web` npm scripts and workflow checks. Native distribution
resources are installed by packaging scripts. Resource manifests, checksums,
and legal notices must remain consistent. User profiles and cache behavior
are documented in the active configuration and user guides. Do not change
saved-profile formats or resource resolution semantics without compatibility
analysis.

### Frame, presentation, and media boundaries

Native frame requests enter through `RenderConfig::render_frame(s)` in
`src/render.rs`; they are mapped to global frame indices and advanced through
`offline::FrameSession`. Watch evaluation and draw preparation precede CPU or
wgpu rasterization. The GPU path in `src/gpu_render.rs` consumes prepared
sprite/background draws, caches texture and pipeline resources, and returns
CPU-readable RGB output. CPU rasterization remains the deterministic reference
for supported operations. Hardware video encoding and decoding (NVIDIA; AMD and Intel experimental) is used by default whenever available. GPU output need not match CPU output pixel for pixel; speed is preferred; GPU tests only guard against catastrophic faults.

Presentation is layered above the Watch-produced state. `render_ui.rs`
resolves gameplay presentation and custom UI/profile assets, while
`particles.rs` converts Watch particle instances to sprite draws. These are
separate from the low-level rasterizer and can be reused independently if
callers preserve frame coordinates, draw order, blend rules, and resource
bindings. The same prepared draw boundary is consumed by CPU and GPU paths.

Offline effect mixing is provided by `audio.rs::mix_effects_wav*`. It consumes
Watch effect/loop events and declared effect assets, decodes and caches PCM,
resamples clips, and places playback on the export timeline. `ExportTimeline`
is the timing contract used by the renderer and the explicit MV decoder in
`export_mv.rs`; `video_export.rs` coordinates render workers and FFmpeg
encoding/muxing. These components have distinct ownership and cleanup
boundaries: effect PCM is renderer-generated, MV video is timestamp-selected,
and FFmpeg child processes own encoding. Native device playback timing is a
separate concern from offline output timestamps.

Browser code has a parallel integration boundary in `renderer-core`/WASM,
`web/src/lib/renderer/`, worker modules, and FFmpeg WASM. Native wgpu resource
lifetime and native subprocess assumptions do not carry over to browser worker
or WebGPU lifetimes. See the frame/media audit in `docs/STABILIZATION.md` for
coverage and unresolved qualification limits.
