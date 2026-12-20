# Web Rendering & Export Optimization Plan

> **Scope**: Read-only architecture audit of the browser/WASM rendering, MV compositing, and export pipeline (`web/`).  
> **Grounded**: Every finding references real inspected code (file path, symbol, line range). No benchmark numbers are fabricated; capture baselines using Section 3 before claiming wins.

---

## 1. Current Architecture Summary

### What is already optimized
- **Instanced WebGPU rasterization**: Watch sprites/particles and Runtime UI quads are batched into instanced vertex buffers (`WebGpuRenderer::render`, [webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L331-L535)) with run-length batching by texture ID (`batches` for sprites, `drawUiItems` for UI quads).
- **Persistent GPU texture & buffer caches**: Skin (`id=0`), background/MV (`id=1`), particle (`id=2`), and presentation (`id>=100`) textures stay resident on GPU with revision checks ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L290-L318)); instance buffers grow geometrically and are reused across frames.
- **GPU-side Runtime UI effects & layers**: Layered UI groups with `glow`, `backlight`, and `light-gain` execute on GPU via `rgba16float` offscreen layer textures ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L194-L241), [webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L357-L508)).
- **Shared authoritative `FramePacket`**: Watch evaluation runs once in Rust/WASM (`BrowserRenderer::evaluate_frame`); CPU fallback reuses the packet without re-running Watch ([renderer.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/renderer.rs#L455-L645)).
- **Sequential MV prefetch**: `MvFrameSource` uses `VideoSampleSink.samples()` with a 1-frame prefetched lookahead for forward playback instead of re-seeking a decoder per frame ([mv-frame-source.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/mv-frame-source.ts#L117-L162), [mv-frame-source.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/mv-frame-source.ts#L204-L247)).
- **Streaming WebM & PCM spooling**: Non-MP4 export streams via `StreamingWebMMuxer` and `ffmpeg-audio` spools PCM via `PcmSpool` ([worker-export.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/worker-export.ts#L140-L157)). Direct MP4 supports `StreamTarget` to a user-selected `FileSystemFileHandle` ([worker-export.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/worker-export.ts#L158-L170)).
- **Bundled asset Cache API**: Raw `.zip`/`.scp` archives are SHA-256 verified and cached in `CacheStorage` (`sono-bundled-assets-v1`, [bundled-assets.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/bundled-assets.ts#L3), [bundled-assets.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/bundled-assets.ts#L325-L374)).
- **Release Cargo profile**: `web/Cargo.toml` already configures `lto = "thin"`, `codegen-units = 1`, and `panic = "abort"` ([Cargo.toml](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/Cargo.toml#L10-L13)).

### What still runs on CPU, copies across JS↔WASM, or stalls
- **Full GPU→CPU→JS→2D-Canvas round-trip per frame**: WebGPU renders RGBA to an offscreen `GPUTexture`, copies to a single `MAP_READ` buffer, waits synchronously for `popErrorScope()` + `mapAsync()`, converts RGBA→RGB on CPU in JS, optionally copies RGB into WASM and back for CPU UI fallback, converts RGB→RGBA *again* on CPU in `bitmapFromRgb()`, uploads via `putImageData()` to a 2D `OffscreenCanvas`, and transfers an `ImageBitmap`.
- **Unconditional per-frame SHA-1 hashing of immutable atlases**: `BrowserRenderer::evaluate_frame()` hashes the full skin, background, and particle RGBA buffers plus all draw/instance arrays every single frame ([renderer.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/renderer.rs#L581-L610)).
- **Full-frame JSON serialization across WASM→JS**: `gpu_frame_json()` serializes every sprite/particle draw (36 floats each) and the entire UI command plan as JSON text on every frame ([lib.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-wasm/src/lib.rs#L105-L116), [renderer.worker.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/renderer.worker.ts#L229)).
- **MV decode→CPU→WASM→CPU→GPU round-trip**: Decoded WebCodecs `VideoSample` frames are read back via `OffscreenCanvas` 2D `getImageData()`, copied into WASM (`rgba.to_vec()`), brightness-scaled in `f64` on CPU, copied back out via `texture_bytes()` (`to_vec()`), and re-uploaded to WebGPU via `writeTexture()`.
- **No double-buffered readback or encoder pipelining**: One `readback` buffer per `WebGpuRenderer` and periodic `await video.flush()` stalls in `worker-export.ts`.
- **No `wasm-opt` / `simd128` build step**: `build-renderer-wasm.mjs` runs `cargo build` + `wasm-bindgen` directly without `wasm-opt` or SIMD/bulk-memory flags.
- **No Sono-GCC in browser**: `web/crates/renderer-core/src/sono_gcc.rs` is a stub; Watch VM always executes via the interpreter ([sono_gcc.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/sono_gcc.rs#L16-L95)).
- **In-memory FFmpeg WASM duplication**: `ffmpegExport()` buffers full input video, full raw PCM, full output container, and a second normalized MP4 `BufferTarget` in JS/MEMFS simultaneously.

---

## 2. Prioritized Optimization Opportunities

### P0 — High Impact / Low-Medium Risk

#### P0.1 Stop hashing immutable atlases on every frame in `evaluate_frame`
- **Where**: `BrowserRenderer::evaluate_frame()` ([renderer.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/renderer.rs#L581-L610)).
- **Current cost**: Every frame computes `sha1_hex(&assets.skin.rgba)`, `sha1_hex(&background.rgba)`, and `sha1_hex(&particles.rgba)` over multi-megabyte raw RGBA buffers, plus `draw_sha1()`, `hash_particle_instances()`, `hash_particle_draws()`, and `hash_particle_draw_components()`—even though the atlases are immutable after `load_resources` and most callers (preview/export) never inspect the hashes.
- **Proposed change**:
  1. Cache `skin_rgba_sha1`, `background_rgba_sha1`, and `particle_rgba_sha1` once at asset load time in `load_resources_with_skin_name()` / `load_next_sekai_skin()`.
  2. Gate per-frame `draw_sha1` / `particle_*_sha1` computation behind an explicit diagnostics/summary mode flag (default off during sustained playback and export, on for parity/conformance tests).
- **Bottleneck targeted**: WASM CPU evaluation time per frame (`evaluationMs`).
- **Risk / parity notes**: Low. Conformance/parity callers that need SHA-1 digests simply opt in; cached atlas SHA-1 values are identical to recomputing them.
- **How to verify**: Compare `FrameSummary` JSON with diagnostics enabled before/after; confirm exact SHA-1 match. Measure `evaluationMs` drop on a 1080p chart.

#### P0.2 Zero-readback WebGPU preview & export via `OffscreenCanvas` / direct `VideoFrame`
- **Where**:
  - `WebGpuRenderer::render()` ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L319-L325), [webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L536-L554)).
  - `render_frame` handler & `bitmapFromRgb()` ([renderer.worker.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/renderer.worker.ts#L225-L253), [renderer.worker.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/renderer.worker.ts#L318-L339)).
  - `runWorkerExport()` ([worker-export.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/worker-export.ts#L202-L217)).
- **Current cost**: For WebGPU frames that do not need CPU fallback UI compositing (`!presentationEnabled || gpuFrame.ui`), the renderer still executes:
  `GPU RGBA` → `copyTextureToBuffer` → `mapAsync` → JS RGBA→RGB loop → `bitmapFromRgb` JS RGB→RGBA loop → `putImageData` → `transferToImageBitmap()` → `context.drawImage()` → `new VideoFrame(canvas)`.
  That performs two full-frame CPU pixel-swizzle loops and one redundant GPU↔CPU round-trip per frame.
- **Proposed change**:
  - Add a WebGPU `OffscreenCanvas` presentation/capture path (`context.configure({ device, format: 'rgba8unorm' | preferredFormat, usage: ... })`) or return an `ImageBitmap` / `VideoFrame` directly from WebGPU (`new VideoFrame(gpuCanvas, { timestamp, duration })` / `gpuCanvas.transferToImageBitmap()`).
  - Retain the `readback` + RGB path only for CPU parity tests and when `presentationEnabled && !gpuFrame.ui` requires CPU UI fallback.
- **Bottleneck targeted**: `rasterMs`, main/worker CPU utilization, and GPU sync stalls during sustained preview and WebCodecs export.
- **Risk / parity notes**: Medium-low. Requires keeping exact `rgba8unorm` blending semantics (no unwanted `bgra8unorm` or color-space conversion mismatch) and handling `alpha: 1` for export frames.
- **How to verify**: Compare `VideoFrame` / `ImageBitmap` output against the `readback` RGB path on representative charts (with and without Runtime UI) verifying `max_err <= 1`.

#### P0.3 2-slot double-buffered async `mapAsync` readback (when readback is still required)
- **Where**: `WebGpuRenderer` fields `readback` / `target` / `rgbBuffer` and `render()` ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L98-L100), [webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L320-L325), [webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L536-L554)).
- **Current cost**: Only one `readback` buffer exists, so frame `N+1` cannot be submitted to the GPU until frame `N` finishes `mapAsync()` + CPU unpack + `unmap()`. This mirrors the single-slot stall previously fixed on desktop (where double-buffering unlocked major throughput gains).
- **Proposed change**: Allocate a 2-slot ring (`readback[2]`, `rgbBuffer[2]`). While the CPU unpacks slot `N % 2` (or feeds `VideoEncoder`), submit GPU work for frame `N+1` into slot `(N+1) % 2`. Flush the final in-flight slot at end-of-export or on cancel/seek.
- **Bottleneck targeted**: GPU/CPU serialization bubble during export and parity readback sweeps.
- **Risk / parity notes**: Low. Pixel output is bit-for-bit identical; ensure proper `unmap()`/cleanup on device loss, cancel, or resize.
- **How to verify**: Run sustained export with readback forced and verify GPU output bytes match single-slot baseline exactly while total export wall time decreases.

#### P0.4 Remove per-frame `pushErrorScope` / `popErrorScope` sync inside hot render loop
- **Where**: `WebGpuRenderer::render()` ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L471), [webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L538-L539)).
- **Current cost**: Calling `await this.device.popErrorScope()` on every frame inserts an asynchronous validation fence before `mapAsync()`, preventing pure submission pipelining.
- **Proposed change**: Keep `pushErrorScope`/`popErrorScope` on initialization, resize, texture upload, and first frame (or behind a debug flag), and rely on `device.onuncapturederror` during steady-state rendering.
- **Bottleneck targeted**: Per-frame GPU command-queue round-trip latency.
- **Risk / parity notes**: Low. Validation errors are still surfaced via `uncapturederror` and during development/CI tests.
- **How to verify**: Verify error recovery test (`lose_device`) and validation-clean export still pass.

#### P0.5 Remove periodic `await video.flush()` stalls in WebCodecs export
- **Where**: `runWorkerExport()` ([worker-export.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/worker-export.ts#L231), [worker-export.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/worker-export.ts#L235)).
- **Current cost**: `if (video.encodeQueueSize >= 4) await video.flush()` and `if (index % settings.fps === settings.fps - 1) await video.flush()` drain the hardware/software video encoder pipeline completely every second (and every 4 queued frames), breaking encoder lookahead/pipelining.
- **Proposed change**: Replace full `flush()` backpressure with bounded yield/wait (`while (video.encodeQueueSize >= 8) await new Promise(...)` or `ondequeue` event) and only call `await video.flush()` once at end-of-export (line 244). Keep `pendingWrites > 32` backpressure for muxer interleaving.
- **Bottleneck targeted**: `encodingMs` and encoder idle bubbles during WebCodecs export.
- **Risk / parity notes**: Medium-low. Confirm encoders still return `encodedFrames.size === total` with exact timestamps and no duplicate/out-of-order chunks across AVC/VP8/VP9.
- **How to verify**: Run WebCodecs MP4 and WebM export tests verifying exact frame count, timestamp monotonicity, and bounded `encodeQueueSize`.

#### P0.6 Add `wasm-opt -O3` and optional SIMD build tuning to WASM build script
- **Where**: [build-renderer-wasm.mjs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/scripts/build-renderer-wasm.mjs#L28-L46), [Cargo.toml](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/Cargo.toml#L10-L13).
- **Current cost**: No `wasm-opt` optimization pass runs after `wasm-bindgen`, and no `wasm32` target features (e.g., `+bulk-memory`) are configured. (`lto = "thin"`, `codegen-units = 1`, `panic = "abort"` are already enabled.)
- **Proposed change**:
  - Run `wasm-opt -O3` (or `-O4` after benchmarking compile time/size) when available in CI (`browser-renderer-wasm` job) and document/test whether `lto = "fat"` improves hot Watch evaluation loops.
  - Keep `libm = "=0.2.16"` pinned and do **not** enable unsafe fast-math flags that break IEEE-754 floating-point parity.
  - Preserve standalone Node-only `npm run build` compatibility (do not require `wasm-opt` or Rust at web-app build time).
- **Bottleneck targeted**: WASM binary size (cold start download/compile) and Watch VM / CPU rasterizer inner-loop speed.
- **Risk / parity notes**: Low if fast-math is avoided. Verify with existing WASM artifact manifest integrity (`renderer-artifact-integrity.mjs`).
- **How to verify**: Compare WASM binary size and CPU/Watch evaluation timings before/after; confirm conformance SHA-1s remain identical.

---

### P1 — High Impact / Larger Scope

#### P1.1 Binary typed-array ABI instead of per-frame `gpu_frame_json()` / `JSON.parse()`
- **Where**:
  - `RendererSession::gpu_frame_json()` ([lib.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-wasm/src/lib.rs#L105-L116)).
  - `PreparedGpuDraw` with heap-allocated `params: Vec<f32>` ([browser_gpu.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/browser_gpu.rs#L32-L35), [browser_gpu.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/browser_gpu.rs#L62)).
  - `JSON.parse(renderer.gpu_frame_json())` and `parameters.set(draw.params, ...)` ([renderer.worker.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/renderer.worker.ts#L229), [webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L343)).
- **Current cost**: Up to 100,000 sprite/particle draws × 36 floats are each allocated in a separate `Vec<f32>`, serialized to decimal ASCII JSON inside WASM, copied as a JS UTF-16 string, parsed back into JS arrays of `number`, and copied one draw at a time into `Float32Array`. Same for `texture_info_json()` and `frame_audio_events_json()`.
- **Proposed change**:
  - Flatten `PreparedGpuFrame.draws` into a contiguous `Vec<f32>` (`instance_data`, stride 36) plus a parallel batch table `(texture_id, first, count)`.
  - Expose pointer + length (or reusable `Float32Array` view into WASM linear memory) so `webgpu.ts` uploads directly via `device.queue.writeBuffer(this.instanceBuffer, 0, wasmView, ...)`.
  - Keep `gpu_frame_json()` only if needed for debugging/tests.
- **Bottleneck targeted**: JS heap allocation/GC pressure, WASM↔JS boundary serialization cost, and `render_frame` latency on dense charts.
- **Risk / parity notes**: Medium. Layout must match `INSTANCE_FLOATS = 36` and preserve exact draw order (`Z1`–`Z4`/`index`). Re-create the typed-array view whenever `wasmMemory.buffer` detaches on memory growth.
- **How to verify**: Differential test comparing binary buffer contents bit-for-bit against `gpu_frame_json()` output across sample frames.

#### P1.2 Direct GPU MV frame upload / brightness shader (eliminate CPU round-trip)
- **Where**:
  - `MvFrameSource::applyAt()` ([mv-frame-source.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/mv-frame-source.ts#L171-L177)).
  - `BrowserRenderer::set_mv_frame_rgba()` ([renderer.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/renderer.rs#L189-L238)).
  - `WebGpuRenderer::render()` texture upload ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L305-L316)).
- **Current cost**: Every new video frame executes:
  `WebCodecs decode` → `sample.draw(2D OffscreenCanvas)` → `getImageData()` (GPU→CPU) → `rgba.to_vec()` (JS→WASM copy) → per-pixel `f64` brightness loop on CPU → `texture_bytes()` `to_vec()` (WASM→JS copy) → `device.queue.writeTexture()` (CPU→GPU).
- **Proposed change**:
  - For the WebGPU backend, import the `VideoSample`/`VideoFrame` directly via `device.queue.copyExternalImageToTexture(...)` (or `device.importExternalTexture()` for zero-copy preview), and apply `brightnessPercent` + opaque `alpha = 1` in `sprites.wgsl` (using an existing unused component or uniform flag on the background draw).
  - Keep `set_mv_frame_rgba()` for CPU fallback only.
- **Bottleneck targeted**: `mvCompositeMs`, WASM heap churn, and 1080p/4K MV playback FPS.
- **Risk / parity notes**: Medium. Ensure `round(channel * brightness / 100)` clamping matches `set_mv_frame_rgba()` (`±1` max_err) and opaque alpha (`1.0`) is preserved.
- **How to verify**: Compare MV frames at `brightness = 0, 50, 100, 150, 200` between CPU and WebGPU paths.

#### P1.3 Reduce `Glow` / `Backlight` blur tap count in `ui-effect.wgsl`
- **Where**: `ui-effect.wgsl` ([ui-effect.wgsl](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/ui-effect.wgsl#L38-L64)) and `fillGaussianWeights()` / `uiSteps` ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L72-L80), [webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L437-L450)).
- **Current cost**: `ui-effect.wgsl` runs two full-resolution separable passes using `unfilterable-float` `textureLoad` loops up to `k = 1..256` (`2 * 256 + 1 = 513` texture loads per pixel per pass when `radius == 256`), sampling from `rgba16float` textures even though horizontal blur only accumulates scalar alpha into `.r`.
- **Proposed change**:
  - Enable a linear `GPUSampler` on the `rgba16float` intermediate layer textures (`sampleType: 'float'`) and use **linearly-paired Gaussian taps** (halving tap count immediately).
  - For large `sigma` / `radius`, run the blur passes at **half resolution** (or quarter resolution for very large radii) with matching upsampling in the vertical combine pass.
  - Reuse a single `r16float` (or `r8unorm` where precision suffices) texture for the horizontal alpha-only intermediate pass (`auxIdx`).
- **Bottleneck targeted**: Fragment shader ALU/bandwidth cost during HUD `glow` and `backlight` effects.
- **Risk / parity notes**: Medium. Half-res blur introduces tiny edge differences; validate against desktop CPU/GPU reference (`max_err` / `MAE` thresholds) before adopting.
- **How to verify**: Differential parity test on presentation HUD frames containing `glow` and `backlight` effects, plus GPU timestamp/frame-time comparison.

#### P1.4 GPU RGB packing shader for export/readback paths
- **Where**: `WebGpuRenderer::render()` CPU unpack loop ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L544-L552)).
- **Current cost**: Reading back `rgba8unorm` transfers 4 bytes/pixel (padded to 256-byte row alignment) and loops in JS to strip alpha (`mapped` → `rgbBuffer`).
- **Proposed change**: When packed RGB bytes are needed (e.g., for parity checks or raw readback callers), add a compact compute or fragment `PACK_RGB_SHADER` (matching desktop's packed readback path) that writes tight `width * height * 3` bytes into a storage buffer, cutting PCIe/readback bandwidth by ~25% and eliminating the JS unpack loop.
- **Bottleneck targeted**: Readback bandwidth and JS main/worker unpack CPU time.
- **Risk / parity notes**: Low-medium; mostly superseded for normal preview/export once P0.2 (zero-readback `OffscreenCanvas`/`VideoFrame`) lands.
- **How to verify**: Byte-exact match against the JS RGBA→RGB loop on both aligned and unaligned widths.

#### P1.5 Streaming / bounded FFmpeg WASM export (eliminate multi-copy near-1-GiB working set)
- **Where**: `ffmpegExport()` and `normalizeMp4Presentation()` ([ffmpeg-export.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/ffmpeg-export.ts#L119-L135), [ffmpeg-export.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/ffmpeg-export.ts#L147-L166)).
- **Current cost**:
  1. `await input.arrayBuffer()` + `ffmpeg.writeFile('input', ...)` holds input in JS heap *and* FFmpeg MEMFS.
  2. `await audioPcm.arrayBuffer()` + `ffmpeg.writeFile('audio.f32', ...)` holds all raw `f32le` stereo PCM in JS heap *and* MEMFS.
  3. `ffmpeg.readFile('output.*')` reads the entire output into JS heap while MEMFS still holds input/output.
  4. `normalizeMp4Presentation()` copies packets into an in-memory `BufferTarget()` and builds a second `Blob`.
- **Proposed change**:
  - Delete `input` and `audio.f32` from MEMFS immediately after `ffmpeg.exec()` completes before reading output.
  - When `fileHandle` is available, stream `normalizeMp4Presentation()` directly to `StreamTarget` instead of `BufferTarget()`.
  - Evaluate FFmpeg.wasm `WORKERFS` / chunked file reads for `input` and `audio.f32` so full JS `ArrayBuffer` copies are never allocated alongside MEMFS.
- **Bottleneck targeted**: Peak JS/WASM heap memory and OOM crashes on long/high-bitrate compatibility exports.
- **Risk / parity notes**: Medium. Preserve exact duration/edit-list timestamp normalization and existing `checkFfmpegInputBudget()` safety checks.
- **How to verify**: Export a large/long clip with memory telemetry (`ffmpegEstimatedWorkingSetBytes`, `jsHeapBytes`) and confirm exact output frame count and duration.

---

### P2 — Polish & Memory

#### P2.1 Cache UI bind groups and uniform scratch buffers in `WebGpuRenderer`
- **Where**: `writeEffectUniform()` ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L225-L237)), masked quad `createBindGroup` ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L421)), effect `createBindGroup` ([webgpu.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/webgpu.ts#L493-L497)).
- **Current cost**: Allocates a fresh `ArrayBuffer(1072)` + `Uint32Array` + `Float32Array` per effect step per frame, and calls `device.createBindGroup()` on every frame for every masked UI quad and every UI effect pass.
- **Proposed change**: Reuse a single module-level scratch `ArrayBuffer`/`Uint32Array`/`Float32Array` for `writeEffectUniform()`, and cache effect/masked-quad `GPUBindGroup`s keyed by `(srcViewId, auxViewId, uniformIdx)` (invalidated on layer resize or `clearTextures()`).
- **Bottleneck targeted**: Minor JS GC churn and WebGPU driver bind-group creation overhead.
- **Risk / parity notes**: Low.
- **How to verify**: Verify HUD rendering parity with masked quads and multi-layer effects after resize and `lose_device`.

#### P2.2 Fix O(n) texture lookup & avoid unnecessary `Vec<u8>` clones on texture fetch
- **Where**:
  - `BrowserRenderer::prepare_gpu()` linear `Arc::ptr_eq` scan ([renderer.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/renderer.rs#L752-L762)).
  - `BrowserRenderer::texture_bytes()` `.values().nth(idx)` ([renderer.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/renderer.rs#L842)).
  - `RendererSession::texture_bytes()` `.map(<[u8]>::to_vec)` ([lib.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-wasm/src/lib.rs#L122-L127)).
- **Current cost**: O(n) scans per UI texture ID and full atlas `Vec<u8>` clones across WASM→JS whenever a texture is uploaded/refreshed (notably on every MV frame change).
- **Proposed change**: Build an `Arc` pointer → `u32` ID map (and `Vec<&UiBitmap>` index table) once in `BrowserPresentation::prepare()`. Return a `Uint8Array` view or slice copy directly into a reusable staging buffer when uploading textures.
- **Bottleneck targeted**: Per-frame preparation CPU overhead and WASM heap spikes during texture uploads.
- **Risk / parity notes**: Low. Re-index whenever `presentation_revision` changes.
- **How to verify**: Unit test texture ID mapping and MV frame upload after presentation reload.

#### P2.3 Persistent IndexedDB/OPFS cache for prepared/decoded assets
- **Where**: `bundled-assets.ts` ([bundled-assets.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/bundled-assets.ts#L3)), `BrowserPresentation::prepare()` ([browser_presentation.rs](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/src/browser_presentation.rs#L222-L264)).
- **Current cost**: `CacheStorage` caches only raw compressed `.zip`/`.scp` bytes. Every page reload re-extracts ZIP archives, re-decodes PNGs, and re-runs `imageops::resize(..., FilterType::Triangle)` inside WASM. Also `fetchVerifiedArchive()` copies `bytes.slice(0)` when writing to `CacheStorage` ([bundled-assets.ts](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/bundled-assets.ts#L362)).
- **Proposed change**: Optionally persist decoded presentation/skin bitmaps (keyed by archive SHA-256 + max dimension + schema version) in OPFS or IndexedDB so cold starts skip PNG decoding and resizing. (Note: native `Sono-GCC` compiled-region caching in `sono_gcc.rs` remains desktop-only.)
- **Bottleneck targeted**: Cold-start time-to-first-frame.
- **Risk / parity notes**: Low; must include strict SHA-256 + format version keying and graceful fallback if storage quota is unavailable.
- **How to verify**: Measure cold vs warm reload initialization time with identical rendered frame output.

#### P2.4 Evaluate hardware-sampled bilinear filtering in `sprites.wgsl` / `ui-quad.wgsl`
- **Where**: `sample_at()` ([sprites.wgsl](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/sprites.wgsl#L79-L88)), `sample_ui_premul_bilinear()` ([ui-quad.wgsl](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/ui-quad.wgsl#L49-L81)), `invbilinear()` ([sprites.wgsl](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/src/lib/renderer/sprites.wgsl#L62-L77)).
- **Current cost**: Both shaders declare `unfilterable-float` textures and issue 4 manual `textureLoad` calls per bilinear sample (8 for masked UI quads). `invbilinear()` runs up to 12 Newton-Raphson iterations per fragment for non-lightweight quads.
- **Proposed change**: Profile fragment time on target GPUs first. Only replace manual `textureLoad` with `textureSampleLevel` where parity testing confirms `max_err` stays within conformance bounds (manual rounding `floor(... * 255 + 0.5) / 255` and premultiplied alpha weighting in `ui-quad.wgsl` exist specifically for exact CPU parity).
- **Bottleneck targeted**: Fragment shader texture-fetch overhead on fill-rate-limited integrated/mobile GPUs.
- **Risk / parity notes**: **High parity sensitivity**—defer until P0/P1 wins are measured.
- **How to verify**: Strict CPU vs WebGPU differential parity suite (`max_err`, `gt2`, `MAE`).

---

## 3. Recommended Benchmark Protocol

Capture identical before/after runs on the same chart, resolution, FPS, browser build, and GPU adapter. Record:

| Metric | How to capture | Target slice |
| --- | --- | --- |
| **Environment** | `adapterInfo` (from `WebGpuRenderer.adapterInfo`), browser version, OS, chart name, resolution, FPS, HUD on/off, MV on/off | Baseline metadata |
| **Cold start** | Time from page load / worker `initialize` to first rendered frame (both uncached and warm CacheStorage) | P0.6, P2.3 |
| **Seek latency (p50 / p95)** | Time for random seeks across chart timeline (includes Watch reset + advance + first render) | P0.1, P0.6 |
| **Sustained preview FPS** | Rolling wall-clock FPS over 600+ contiguous frames; report `evaluationMs`, `rasterMs`, `mvDecodeMs`, `mvCompositeMs` from worker `timings` | P0.1–P0.4, P1.1–P1.3 |
| **Export FPS (WebCodecs)** | `telemetry.throughput` (`frames / renderElapsed`) + `encodingMs` for MP4 (AVC) and WebM (VP9/VP8) | P0.2, P0.3, P0.5 |
| **Export FPS & working set (FFmpeg)** | `elapsedMs`, `ffmpegEstimatedWorkingSetBytes`, `jsHeapBytes` for `ffmpeg-audio` / `ffmpeg-software` | P1.5 |
| **Peak JS & WASM heap** | `rendererWasmBytes` (`memoryInfo()`) and `performance.memory.usedJSHeapSize` (Chromium) | P1.1, P1.5, P2.1–P2.2 |
| **CPU vs WebGPU parity** | Differential pixel comparison (`max_err`, `% pixels > 2` / `gt2`, `MAE`) on representative gameplay, particle, MV, and Runtime UI (`glow`/`backlight`/mask) frames | Every slice |

---

## 4. Invariants & Guardrails

Never break any of the following during optimization work:
1. **Math determinism**: Keep `libm = "=0.2.16"` pinned in [web/crates/renderer-core/Cargo.toml](file:///c:/Users/Admin/Documents/GitHub/Sono-Renderer/web/crates/renderer-core/Cargo.toml#L12) (no unsafe fast-math).
2. **Exact draw order**: Preserve `Z1`–`Z4` / `index` draw ordering across skin, background, particles, and Runtime UI.
3. **CPU/WebGPU differential parity**: WebGPU output must stay parity-verified against `BrowserRenderer::rasterize_packet()`.
4. **Standalone Node-only web build**: `npm run build` / `npm run test:standalone-build` must succeed without Rust or parent repository files.
5. License compliance: Keep all first-party crate and package licensing metadata aligned with the root LICENSE (SPDX identifier AGPL-3.0-or-later). Preserve the specified organizational exceptions and applicable third-party licensing notices.
6. **Generated artifacts**: Never hand-edit `web/static/renderer-wasm/**`; regenerate via `npm run renderer:wasm` (or the `browser-renderer-wasm` CI job).
7. **Pinned presentation terms**: Do not touch `PROSEKA_FAITHFUL_ASSET_TERMS.md` without coordinated repackaging.

---

## 5. Suggested Phased Execution Order

1. **Slice 1 — Quick WASM/JS zero-risk wins (P0.1 + P0.4 + P2.1)**: Cache immutable atlas SHA-1s, gate per-frame draw SHA-1s behind a diagnostics flag, move `pushErrorScope`/`popErrorScope` out of the steady-state frame loop, reuse `writeEffectUniform()` scratch buffers.
2. **Slice 2 — WebGPU zero-readback preview & export (P0.2 + P0.5)**: Add `OffscreenCanvas` WebGPU presentation/capture feeding `VideoFrame`/`ImageBitmap` directly; replace periodic `await video.flush()` with bounded queue backpressure.
3. **Slice 3 — Double-buffered readback & WASM build flags (P0.3 + P0.6)**: Implement 2-slot `readback[2]` overlap for readback/parity paths and enable `wasm-opt -O3` in CI.
4. **Slice 4 — Binary draw ABI & MV GPU path (P1.1 + P1.2 + P2.2)**: Replace `gpu_frame_json()` with flat `Float32Array` view upload; import MV frames directly onto WebGPU with shader brightness scaling; replace O(n) texture ID scans.
5. **Slice 5 — Blur shader & FFmpeg memory (P1.3 + P1.5 + P1.4)**: Optimize `ui-effect.wgsl` blur taps/resolution with strict parity checks; reduce FFmpeg WASM MEMFS/ArrayBuffer duplication; add `PACK_RGB_SHADER` only if readback remains hot.
6. **Slice 6 — Persistent decoded cache (P2.3)** and optional fragment profiling (**P2.4**).
