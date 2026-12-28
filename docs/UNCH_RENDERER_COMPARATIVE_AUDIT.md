# UNCH Renderer Comparative Architecture & Performance Audit

> **Note (2026-12-28):** This is a dated snapshot of `dev` after `v1.1.1`. Only the browser encoder configuration cited in §2.4 item 4 was re-checked: codec selection now goes through `web/src/lib/renderer/video-codec-probe.ts` (which keeps `avc1.420034` as a fallback), so the "hardcodes `avc1.420034`" finding no longer describes `worker-export.ts`. The other §2.4 and §3 items were not re-verified.

- **Upstream Repository:** `https://github.com/UntitledCharts/sonolus-next-rush-preview` (cloned locally under gitignored `TestingSuite/sonolus-next-rush-preview/`)
- **Audited UNCH Commit:** `c21fee82b18ba1ebe32efac6f6d3219335c20a43` (`v0.17.0`)
- **Compared Sono-Renderer Revision:** `dev` (post-`v1.1.1` `a4f59af`, VM Phases 1–4 complete at `f8ac3ab`)
- **Audit Mode:** Strictly read-only, 5 independent parallel auditors. No production code modified.

> **Licensing & Reference Permission Note:** UNCH has **no `LICENSE`, `COPYING`, or `NOTICE` file** anywhere in the repository and no `license` field in `Cargo.toml`, `package.json`, or `desktop/package.json`. On `2026-12-26`, the Sono-Renderer owner directly contacted the UNCH developer, shared the comparative findings, and received **affirmative permission to use UNCH as a source-level architectural reference**. This is **not** unrestricted source-code redistribution or relicensing permission: Sono-Renderer continues to implement optimizations independently within its own architecture and preserves attribution where appropriate.

---

## 1. Executive Summary & Preliminary Observations

Preliminary DisplayHolic full-chart no-MV measurements reported:
- **UNCH Web:** ~40 s
- **Sono-Renderer Native `v1.1.1`:** 48.7 s (7,212 frames)
- **Sono-Renderer Web `v1.1.1`:** ~80.5 s projected (7,332 frames)

**Verified caveat — these runs are NOT fully apples-to-apples:**
1. **UNCH has no separate host-side gameplay UI compositor** — it forwards Sonolus `UiConfiguration` scale/alpha into Watch global block `1006` (`src/data.rs:535-554`, `src/runtime.rs:1194-1200`), so engine-emitted HUD elements (score, rank, life, combo, judgment text, autoplay indicators, confirmed in `web/export.ts:240`) are rendered as ordinary `skin` sprite quads in the single WebGL2 skin batch (`web/graphics.ts:967-978`) with zero extra passes, `Rgba16Float` scratch layers, or glow/backlight shaders. By contrast, in `docs/CONFORMANCE.md:62`, Sono's separate `render_gameplay_ui` compositor (`src/render_ui.rs:3705`, `src/gpu_render.rs:547, 723, 790, 2186, 2226, 3079`) accounted for **9.586 s (45%)** of a 21.246 s 1,200-frame E2E export.
2. **Frame count mismatch:** `7,212` vs `7,332` (+120 frames / +2.0 s @ 60 fps).
3. **Numerical & opcode scope:** UNCH is pure `f32` VM, omits `ExportValue`, `StreamSet`, and all 14 `Stack*` ops, and diverges on `Mod`, `Random`, and `EntityInput` (`4004`) write permissions.
4. **MV support note (separate functionality difference, not part of the no-MV gap):** The owner noted UNCH lacks MV support in the observed workflow; factually, the local checkout `c21fee82` *does* contain MV code (`web/mv.ts:7-215`, `web/graphics.ts:761-776`, `web/worker.ts:156-162`, `desktop/src/renderer.ts:175,214`), though both benchmarks compared here were run **without MV**.

**However, UNCH also exhibits genuine, high-leverage architectural advantages** worth independently designing into Sono-Renderer (especially for browser startup, shader math, Watch-to-WASM JIT, and desktop parallel callback overhead).

---

## 2. Five-Area Architecture Comparison (Verified Source Findings)

### 2.1 VM & JIT Architecture
| Dimension | UNCH (`c21fee82`) | Sono-Renderer |
| --- | --- | --- |
| **Execution Tiers** | 1. Interpreter + straight-subtree stack bytecode (`run_code<4/64>`, `src/vm.rs:149-206, 488-837`).<br>2. Direct Watch-to-WASM JIT (`src/vm/jit.rs:1-1905`) with 7 host imports, shared-memory support, and function outlining (`uses >= 2 && size >= 24`, `size >= 1000`, 256-node `Execute` splits, 64-branch `JumpLoop` groups). | 1. Authoritative `WatchVm::eval` (`src/runtime.rs`).<br>2. `CompiledWatchGraph::eval_compiled` (`src/runtime/compiled_graph.rs`) — recursive tree walk, no flat bytecode loop.<br>3. Desktop `sono_gcc` (`src/sono_gcc.rs`, Strict-only Rust `cdylib`).<br>4. Browser `watch_wasm_jit.rs` — WASM MVP, 10 host imports, 5 slab globals, no outlining/GC/tail-call. |
| **Modern WASM Features** | Builds `modern` (`+simd128,+tail-call`), `threads` (`+atomics,+bulk-memory,+mutable-globals`), `memory64`. Uses WASM GC `array.new_fixed` + `return_call_ref` for `<= 10,000` roots (`src/vm/jit.rs:1699-1777`). | Single WASM MVP target (`renderer-wasm`). |
| **Memory Representation** | Dense contiguous `f32` everywhere (`Vec<f32>`, flat `Block { stride, values }`, inline `[f32; 4096]` temp). **20** hot `JIT_BLOCKS` exposed directly to WASM via `f32.load`/`f32.store` (`src/runtime.rs:361-382`). | `f64` storage holding `watch_single`-rounded values (2× bandwidth). Dense COW block `4000` + sparse `Arc<BTreeMap>` overlay (`src/runtime/memory.rs`). Browser JIT exposes **5** slab globals. |
| **Step Accounting** | Batched once per straight subtree (`straight_costs`, `src/vm/jit.rs:480-496`). | Per-node recursive accounting. |
| **Build Profile** | `lto = true`, `codegen-units = 1`, `wasm-opt -O4` (`Cargo.toml:15-17`, `scripts/build.ts:32`). | Default release profile (`codegen-units = 16`, `lto = false`). |

### 2.2 Parallel Execution
| Dimension | UNCH (`c21fee82`) | Sono-Renderer |
| --- | --- | --- |
| **Desktop / Native** | Single-threaded (no `rayon`/`std::thread` in `Cargo.toml`). | Persistent `std::thread` pool (`ParallelWorkerPool`, `src/watch_runtime.rs:576-660`) with strict AST purity scan, dynamic write-violation fallback, and deterministic entity-order commit. **Per-task overhead:** clones `entity_memory` (`:2419`), clones `task` on pop (`:686`), constructs fresh `WatchVm` (`:718-719`), clones `batch.context` & constructs `Memory::callback_view` (`:743`). |
| **Browser / WASM** | **2 parallel backends** for `Phase::Parallel`: shared-memory WASM threads (`SharedArrayBuffer` + `memory_atomic_wait32`/`notify`, max 8 workers, zero-copy `ManuallyDrop` shallow `ptr::read`, `src/runtime/threads.rs`) + copy-based multi-worker `ShareGroup` fallback (`web/parallel.ts:132-218`). | Single-threaded per worker (no `SharedArrayBuffer` / `Atomics`). |
| **Frame-Level Parallelism** | None (frames serialized on `queue` promise chain, `web/worker.ts:76-80`). | None (serialized request/epoch pipeline). |

### 2.3 Graphics Pipeline
| Dimension | UNCH (`c21fee82`) | Sono-Renderer |
| --- | --- | --- |
| **Backend** | WebGL2 → WebGL1 → Canvas 2D (`web/graphics.ts:493-505`). | WebGPU (`web/src/lib/renderer/webgpu.ts`) + CPU fallback; native `wgpu` DX12 (`src/gpu_render.rs`). |
| **Bilinear Quad Shader** | **Closed-form quadratic inverse bilinear** with vertex-classified fast paths (`mode 0` parallelogram, `mode 1` trapezoid without `sqrt`, `mode 2` general quad) + **hardware `sampler2D`** (`web/graphics.ts:44-131`). | **12-step Newton-Raphson `invbilinear`** + 4× manual `textureLoad` (`src/gpu_render.rs:76-103, 124-134`). |
| **Instance Stride & Batching** | `bilinear`: **52 B (13 f32)**, `projective`: **68 B (17 f32)**, `particle`: **64 B (16 f32)**. Strictly ~1 draw call per layer (`web/graphics.ts:32, 953-996`). | Watch sprite/particle: **144 B (36 f32)**; UI quad: **112 B (28 f32)**. Consecutive-texture run batching + UI pre-passes. |
| **Frame IPC** | Flat `Float32Array` (`Frame::encode`, `src/runtime.rs:126-211`) — zero per-draw JSON/object allocations. | JSON frame packet + separate instance buffer. |
| **HUD / UI Compositing** | **No separate host compositor** — engine-drawn UI sprites (via `UiConfiguration` in global block `1006`, `src/runtime.rs:1194-1200`) are batched inside the single `skin` draw call (`web/graphics.ts:967-978`), plus optional Canvas 2D tap indicators (`web/touches.ts`) and cached watermark stamp (`web/export.ts:244-279`). | Full GPU Runtime UI compositor (`ui-quad.wgsl`, `ui-effect.wgsl`, `rgba16float` separable Gaussian glow/backlight layers). |
| **Web Export Readback** | Zero CPU readback (`new VideoFrame(canvas)` / `transferToImageBitmap()`). | Zero CPU readback on direct path; 2-slot `BoundedReadbackRing` only for readback/parity tests. |

### 2.4 Export & Browser Initialization (~9.5 s Root Cause)
Four concrete, compounding causes explain Sono-Renderer's ~9.5 s browser preparation vs UNCH's fast start:
1. **Strictly sequential init waterfall vs nested `Promise.all`:** `worker-export.ts:72-120` awaits every step serially, including a **serial `for` loop** round-tripping each SFX clip from export worker → main thread for `decodeAudioData` → back (`:97-100`). UNCH decodes assets/WASM/BGM/MV concurrently (`web/index.ts:147-179`).
2. **Single-threaded WASM software PNG decoding & SHA-1 hashing:** `browser_formats.rs` parses `.scp` ZIPs, SHA-1 hashes every blob (`:389-393`), double-parses `EngineWatchData` (`:116-122`), and software-decodes every PNG (`:443`). UNCH uses parallel native `createImageBitmap(blob)` + pooled worker/WASM reuse (`web/engine.ts:138-145, 250-275`).
3. **Wasted runtime build/drop:** When `entireChart` is true, `worker-export.ts:104-110` runs `chartEndEvidence()` (building the full runtime), then `:198-199` calls **`client.reset()`** (immediately discarding it!) and rebuilds it on frame 0.
4. **WebCodecs encoder config & audio:** `worker-export.ts:141` hardcodes `avc1.420034` (Constrained Baseline L5.2) + `latencyMode: "realtime"` and mixes audio inline per video frame (`:264-275`). UNCH probes lowest-level H.264 High/Main/Baseline + `hardwareAcceleration: ["prefer-hardware", "no-preference"]` + `latencyMode: "quality"` (`web/export.ts:74-93`) and mixes audio post-encode in 10 s `OfflineAudioContext` segments (`:147-205`). UNCH also fires async `bridge.compile()` without blocking startup (`web/engine.ts:174-175`).

### 2.5 Correctness & Semantic Divergences
- **Missing opcodes in UNCH:** `ExportValue`, `StreamSet`, and all 14 `Stack*` ops (`src/vm.rs:59-81`).
- **Arithmetic / PRNG / permissions:** UNCH uses `a - (a / b).floor() * b` for `Mod` (vs Sono v1.1.5 `fmodf`), different xorshift32 scaling/ordering for `Random`/`RandomInteger`, and allows `EntityInput` (`4004`) writes outside `Preprocess` (vs Sono preprocess-only).
- **Determinism:** UNCH relies on the `Phase::Parallel` contract and assigns non-deterministic audio/particle handles & per-chunk RNG; Sono guarantees exact serial equivalence.

---

## 3. Ranked Optimization Opportunities (Clean-Room Concepts, Queued Post-VM Qualification)

| Rank | Concept | Target | Est. Impact | Complexity / Risk |
| --- | --- | --- | --- | --- |
| **1** | **Parallelize browser export init** (`Promise.all`, parallel SFX decode, reuse runtime instead of `chartEndEvidence`→`reset()`, skip redundant preflight HEADs) | Web startup (~9.5 s → target <2 s) | **Very High** | Low / Low |
| **2** | **Probe H.264 High/Main/Baseline lowest level + `latencyMode: "quality"`** in `worker-export.ts` + avoid redundant inline audio plan rebuilds | Web encode speed & quality | **High** | Low / Low |
| **3** | **Closed-form quadratic inverse bilinear + parallelogram/trapezoid fast paths + hardware sampler** (replacing 12-iter Newton-Raphson + 4× manual `textureLoad`) | Both Native WGPU & Web WebGPU | **High** | Medium / Low (pixel parity test) |
| **4** | **Eliminate per-task cloning in `ParallelWorkerPool`** (reuse `WatchVm`, avoid `entity_memory.clone()` + `task.clone()` on pop + `batch.context.clone()`) | Native parallel Watch | **Medium–High** | Medium / Low |
| **5** | **Compact sprite/particle instance stride** (52–68 B vs 144 B) + flat typed array IPC | Native & Web GPU bandwidth / IPC | **Medium** | Medium / Medium |
| **6** | **Straight-subtree bytecode loop + batched step accounting** inside `CompiledWatchGraph` | Native & Web interpreter | **Medium–High** | Medium–High / Low (diff fuzz) |
| **7** | **Expand `watch_wasm_jit.rs`:** outline shared/large subtrees & 64-branch `JumpLoop` groups, expose all hot blocks via linear memory globals (not just 5), trigger async background compile | Web Watch throughput | **High** | High / Medium |
| **8** | **Optional `SharedArrayBuffer` + `Atomics` WASM threads** for `Phase::Parallel` when `crossOriginIsolated` (strict determinism preserved) | Web parallel Watch | **High** | High / High |
| **9** | **Native `createImageBitmap` PNG decoding** in browser instead of WASM software PNG decode | Web startup | **Medium** | Medium / Low |

---

## 4. Controlled Apples-to-Apples Benchmark Plan (Queued)

Hold identical LevelData, Engine, Skin, Particles, Audio, resolution (`1920×1080`), fps (`60`), exact `[t_start, t_end]` yielding the **same frame count `N`**, and report Sono with **gameplay UI/HUD disabled** (isolating engine+scene rendering) **separately from `+UI`** (since UNCH renders engine-emitted HUD quads directly inside the `skin` batch with no `Rgba16Float` UI post-process passes). Run 1 warmup + ≥5 quiet-host reps across 5 isolated subsystems:
- **T1:** Watch VM only (no draw/particles/GPU/encode)
- **T2:** Watch + Particle simulation
- **T3:** GPU draw only (pre-recorded draws, no readback/encode)
- **T4:** Readback + Encode only (dummy frames)
- **T5:** Full E2E export (with/without audio, with/without UI)

Record median, min, max, CV%, frame/draw/particle counts, resolved encoder/HW-vs-SW, bitrate, CPU/GPU %, and peak memory.
