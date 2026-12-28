# Sono-VM Architecture & Pre-Experimental Preparation Plan

Status: **Audit complete — ready for owner review before structural refactoring or Experimental VM implementation.**
Branch: `dev` (post-`v1.1.1` commit `a4f59afe547f51cb1293c3ba1b86ff3d1eb069e3`).

> **Dated note (2026-12-28), superseded status.** The status line above, the §1 line counts, the §1 mirror-drift list, the §2 test counts and the §7 v1.1.2 queue describe the pre-refactor snapshot and are historical. Current facts checked against source: Phases 2–4 are complete (§6), and the Phase 5 experimental registry exists in `src/experimental_vm/`. `src/runtime.rs` is 4,429 lines, and the VM code is split into `src/runtime/` (`op_policy`, `events`, `memory`, `compiled_graph`, `easing`, `timing`, `helpers`, `display_list`, `tests/`). `web/crates/renderer-core/src/lib.rs` compiles `src/runtime.rs`, `src/watch_runtime.rs`, `src/watch.rs`, `src/watch_block_policy.rs` and the other shared modules directly with `#[path]`. Only `upstream/formats.rs`, `upstream/particles.rs`, `upstream/render_ui.rs` and `upstream/sono_overlay_scoring.rs` are copies. `src/sono_gcc.rs` is 566 lines with tests in `src/sono_gcc/tests.rs`, and `NATIVE_FUNCTION_COUNT` is 80 on both sides. `tests/reference_vm_oracle.rs` has 38 `#[test]` functions, not 18. The current evidence is in `docs/VM_TEST_REPORT.md` and `docs/vm-conformance-matrix.json`.

## 1. Current Subsystem Inventory

| File | Total Lines | Role |
| --- | ---: | --- |
| `src/runtime.rs` | 14,605 | Mixed: DisplayList/rendering (L1–2667), Watch VM (L2668–8704), tests (L8705–14605) |
| `src/watch.rs` | 324 | `EngineNode`, `WatchData`, `WatchArchetype`, block length constants |
| `src/watch_runtime.rs` | 4,174 | `WatchRuntime` host, lifecycle, replay streams, parallel worker pool |
| `src/watch_diagnostics.rs` | 319 | Bounded execution trace (`SharedWatchTrace`) |
| `src/watch_block_policy.rs` | 178 | Official Watch block write permissions (`watch_block_write_allowed`) |
| `src/watch_memory_address.rs` | 131 | Address/index/pointed-value helpers |
| `src/watch_numeric.rs` | 185 | `f32`/`f64` Watch arithmetic (`watch_single`, `mathematical_modulus`, etc.) |
| `src/sono_gcc.rs` | 5,531 | Desktop-only native C/Rust CDYLIB compiler, CFG emitter, disk/process cache |
| `web/crates/renderer-core/src/lib.rs` | 51 | `#[path = "../../../../src/..."]` bridge + `upstream/` mirrors |
| `web/crates/renderer-core/src/sono_gcc.rs` | 192 | Browser stub adapter for `sono_gcc` |
| `web/crates/renderer-core/src/watch_wasm_jit.rs` | 2,313 | Browser Watch-to-WASM JIT bytecode emitter |

### Key Coupling Finding

Neither `src/runtime.rs` nor `src/watch_runtime.rs` depends on `wgpu`, `eframe`, `egui`, `winit`, `cpal`, `axum`, `tokio`, `ffmpeg`, `nvenc`, `d3d12`, `dxgi`, `windows`, or `rfd`.

Exact remaining non-VM dependencies:
1. **`src/runtime.rs` L1–2667 (rendering/display-list section, NOT VM):** imports `formats`, `particles`, `skin_render_mode`, `sha1`, and `hex`. The VM section (L2668–8704) has **zero** rendering/audio/export/FFmpeg/NVENC/WGPU/GUI dependencies.
2. **`src/watch_runtime.rs`:** imports `formats::{LevelData, LevelEntity}`, `export_control::ExportControl`, `export_progress::ExportPhase`, `performance::SonoGccCompilationMetrics`, and `sono_gcc::*`.
3. **`src/watch.rs`:** imports `skin_render_mode::SkinRenderModePreference` for one helper (`parse_skin_render_mode`).
4. **`src/sono_gcc.rs`:** desktop-only coupling to `cache_manager`, `store_paths`, and `export_control::hide_child_window`.

### Upstream Mirror Drift (`web/crates/renderer-core/src/upstream/`)

`runtime.rs`, `watch_block_policy.rs`, `watch_memory_address.rs`, `watch_numeric.rs`, and `zip_member.rs` are compiled directly via `#[path]`. The 9 copied mirrors show:
- `watch_diagnostics.rs` & `particles.rs`: **identical**.
- `watch.rs`: `-4` lines drift.
- `skin_render_mode.rs`: `+10/-7` lines drift.
- `watch_runtime.rs`: `+99/-242` lines drift (desktop-only `ExportControl`/`SonoGcc` parallel pool).
- `src/sono_gcc.rs` sets `NATIVE_FUNCTION_COUNT = 80`, while the browser stub `web/crates/renderer-core/src/sono_gcc.rs` still sets `NATIVE_FUNCTION_COUNT = 41`.

## 2. Official Instruction Inventory & Regression Coverage

From `watch_operation_implementation` (`src/runtime.rs:90–248`):
- **188 recognized official Sonolus 1.1.5 Watch operations:**
  - **172 `Supported`** (136 explicit + 36 `Ease*` curves)
  - **16 `Approximate`** (`Random`, `RandomInteger`, 14 `Stack*` ops)
  - Wildcard `_ => Unknown`

### Test Suite Counts
- `src/runtime.rs`: **190** `#[test]`
- `web/crates/renderer-core/src/runtime_browser_tests.rs`: **34** `#[test]`
- `src/sono_gcc.rs`: **32** `#[test]`
- `tests/reference_vm_oracle.rs`: **18** `#[test]` (2,089 lines)
- `tests/watch_scheduler.rs`: **10** `#[test]`
- `web/crates/renderer-core/src/watch_wasm_jit.rs`: **5** `#[test]`
- `src/legacy_memory_oracle.rs`: **2** `#[test]` (5 seeds × 400 randomized steps)

### Reference VM Oracle (`RefVm`) Coverage
- **156 distinct ops `Verified`** differentially against public `WatchVm::execute` (scalar arithmetic 18, comparisons/logic 9, math 19, control flow 11, memory direct/shifted/pointed 39, `Copy` 1, judgment 2, easing 36, stack 14, watch no-ops 2, debug/queries 5).
- **4 `Documented` only:** `Draw`, `Play`, `PlayScheduled`, `Spawn` (plus `RefStage` write-table & checkpoint/restore tests).
- **28 `Pending` (missing from `RefVm`):** `DrawCurved*` (6), `PlayLooped*`/`StopLooped*` (4), particle effects (3), `StreamHas`/`StreamGet*` (4), `JumpLoop` (1), `Random*` (2), `BeatTo*`/`TimeTo*` (8).

### Highest-Priority Regression Gaps
1. Randomized/property-based differential fuzzing between `WatchVm::eval` and `CompiledWatchGraph::eval_compiled` (currently only 10 small cases + 1 limit overflow).
2. Broad differential parity for `web/crates/renderer-core/src/watch_wasm_jit.rs` (currently 5 tests).
3. `NaN`, `±Inf`, `-0.0`, and subnormals inside `RefVm` randomized differential graphs (currently finite `-3.0..=7.0` only).
4. `Set*Shifted`/`Set*Pointed`/`*Pre*`/`*Post*` lifecycle write-permission enforcement in `RefVm` (currently only `Set` and `Copy` call `set_mem_checked`).
5. Parallel execution determinism and mid-evaluation cooperative cancellation tests.
6. Cyclic graphs, dangling node indices, malformed `args`, `max_depth` (`2048`) exhaustion, and `Break` unwind cleanup across all backends.
7. Side-effect (`RefEffect`) read/write ordering differential parity against `WatchVm` execution traces.
8. High-slot sparse accesses and `overlay()` direct checks in `legacy_memory_oracle.rs`.

## 3. Running VM Tests Headlessly (Zero WGPU / NVENC / FFmpeg / GUI)

```powershell
# Pure headless — zero wgpu/eframe/winit/cpal compilation:
cargo test --manifest-path web/crates/renderer-core/Cargo.toml

# Desktop oracle & VM suites (no window/GPU/FFmpeg launched at runtime):
cargo test --test reference_vm_oracle
cargo test --test watch_scheduler
cargo test --lib runtime::
cargo test --lib legacy_memory_oracle::
cargo test --lib sono_gcc::
```

## 4. Proposed Modular Decomposition (`src/runtime.rs`)

Zero cross-crate overhead, full LLVM inlining, preserves `wasm32` compatibility:
- `runtime::op_policy` (L43–272) — status & compatibility policy
- `runtime::display_list` (L273–757, L928–2667) — **non-VM**, extract first to isolate `formats`/`particles`/`skin_render_mode`
- `runtime::events` (L758–927) — output event DTOs
- `runtime::memory` (L2668–3363) — dense `entity_mem` slab + sparse `BTreeMap`
- `runtime::compiled_graph` (L3429–3768) — `CompiledWatchGraph`
- `runtime::vm` (L3364–3428, L3769–4691) — `WatchVm`, `VmContext`, `execute`, `eval`
- `runtime::vm_memory_io` (L4692–5152, L6639–6773) — memory read/write & pointed helpers
- `runtime::vm_dispatch` (L5153–6638) — primary production interpreter (fallback)
- `runtime::vm_compiled_dispatch` (L7117–7894) — compiled graph interpreter
- `runtime::vm_sono_gcc_bridge` (L6774–7116) — strict-mode native callback bridge
- `runtime::easing` (L7895–8297) — 36 easing curves
- `runtime::timing` (L8298–8482) — BPM/timescale maps
- `runtime::helpers` (L8483–8704) — shared numeric/stack/trace helpers
- `runtime::tests` (L8705–14605) — differential parity & unit tests

### Workspace Crate Extraction Feasibility
**Verdict: Feasible and low-coupling** once `display_list` is separated and `watch_runtime.rs` uses small trait/DTO hooks for `ExportControl`/`ExportPhase`/`SonoGccCompilationMetrics` (plus a `desktop-sono-gcc` feature gate for `sono_gcc`).

## 5. Strict Compiler Isolation Guarantees

- **Strict mode:** Retains existing `Sono-GCC` (`sono-gcc-codegen-v17-cfg-compact` / `watchvm-callback-abi-v5`) and `watch_wasm_jit.rs` eligibility.
- **Additive experimental mode:** Interpreter-only (native + WASM). Standard engines with no extended instructions remain eligible for strict-mode compilation.
- **Full experimental override mode:** Interpreter-only (native + WASM). Never enters `Sono-GCC` or `watch_wasm_jit`.
- **Cache isolation:** Runtime mode is resolved prior to execution and kept immutable for the session; compiled artifact caches must never be reused across incompatible modes.

## 6. Recommended Phased Migration Order

| Phase | Scope | Status | Evidence / Checkpoint |
| --- | --- | --- | --- |
| **Phase 1** | Expand `RefVm` & differential tests, record strict-mode baseline | **Complete** | Commits `364b168` + `c2def73` (`24/24` `RefVm`, `3/3` `legacy_memory_oracle`, `eval_compiled` 5×50 fuzz + reusability, `312/312` headless `renderer-core` in `12.57s`, `NATIVE_FUNCTION_COUNT = 80`) |
| **Phase 2** | Extract `runtime::display_list` out of `src/runtime.rs` (zero behavioral change) | **Complete** | Commit `7816498`: moved `2,217` lines into `src/runtime/display_list.rs` (`315/315` `renderer-core`, `cargo check --lib` 0 errors, `cargo fmt` clean). **Perf gate PASSED** vs `c2def73`: `ARMAGEDDON-auto` `393 → 380 ms` (−3.31%), `ARMAGEDDON-single` `385 → 378 ms` (−1.82%), 100% `Draw SHA-1` parity. |
| **Phase 3** | Split `src/runtime.rs` into focused submodules under `src/runtime/` | **Complete** | Commit `086ca0a`: split `src/runtime.rs` (`12,684 → 4,302` lines) into `op_policy`, `events`, `memory`, `compiled_graph`, `easing`, `timing`, `helpers`, `tests` (`315/315` `renderer-core`, `24/24` `RefVm`, `cargo check --lib` 0 errors, `cargo fmt` clean). **Perf gate PASSED** vs Phase 2 & `c2def73`: `ARMAGEDDON-auto` `379 ms` (−0.26% vs P2, −3.56% vs `c2def73`), `ARMAGEDDON-single` `378 ms` (0.00% vs P2, −1.82% vs `c2def73`), binary `−0.04%`, 100% `Draw SHA-1` parity. |
| **Phase 4** | Decouple `watch_runtime.rs` via minimal host traits; evaluate `crates/sono-vm` | **Complete** | Commit `f8ac3ab`: direct `#[path]` sharing for `watch.rs`, `skin_render_mode.rs`, `watch_diagnostics.rs`, `watch_runtime.rs` via `WatchHostControl` / `Cow<'a, WatchData>` / `WatchCompileMetrics`; 7 redundant files deleted (`+270 / −5,044`); 3 browser `watch_runtime.rs` perf fixes backported; `316/316` `renderer-core`, `28/28` `watch_runtime::`, `24/24` `RefVm`, `10/10` `watch_scheduler`. **Perf gate PASSED** vs Phase 3 & `c2def73`: `ARMAGEDDON-auto` `276 ms` (**−9.21% vs P3, −7.69% vs `c2def73`**), `Larp-single` `18 ms` (**−5.26%** vs `c2def73`), `Horizon-single` `15 ms` (**0.00%** vs `c2def73`), 100% `Draw SHA-1` parity. |
| **Phase 5** | Experimental VM mode selection, registry, FP64/Int64 storage, core families | **Complete (5.1–5.4)** | `5.1` (`baaa471`), `5.2` (`1cb7a0c`), `5.3a` (`44a8bc6`), `5.3b` (`62e9451`: **91/91** Priority A ops), `5.4`: `FullExperimental` FP64 CPU/WASM VM opt-in + `RenderConfig.experimental_vm_enabled` + GUI toggle (`342/342` `renderer-core`, `22/22` `experimental_vm::`, `32/32` `watch_runtime::`, `24/24` `RefVm`). Next: modularize `src/experimental_vm/` per `docs/RUNTIME_ORGANIZATION.md` + rebuild WASM. |

### Mandatory Performance Qualification Gate (Phases 2–5)

Tracked in [`docs/SONO_VM_PERFORMANCE_REPORT.md`](SONO_VM_PERFORMANCE_REPORT.md).

- **Immutable baseline commit:** `c2def736d7ad706fc98bd3ac273d054b2f081e51` (last validated pre-refactoring Phase 1 commit).
- **Independent milestone benchmarking:** Preserve and independently build every intermediate milestone (`c2def73`, Phase 2 `7816498`, Phase 3 commit, Phase 4 commit, and each Phase 5 milestone) in isolated Git worktrees without resetting `dev`. Compare each milestone against both its immediate predecessor and `c2def73` so later gains never mask earlier regressions.
- **Identical benchmark environments:** All compared builds must share identical Rust/Cargo toolchain (note local host `rustc 1.98.1` vs CI `1.99.0` — never mix compiler versions as equivalent), target, optimization/LTO/codegen flags, compiler flags, target CPU features, dependencies, hardware/power/driver, browser/WASM config, and fixture hashes. If a toolchain upgrade occurs, rebuild and rebenchmark the baseline and milestones under the new toolchain while preserving prior results separately.
- **Phase dependency gates:**
  - Phase 3 must not be marked `Complete` until Phase 2 passes correctness and performance qualification.
  - Phase 4 production implementation must not begin until Phase 3 passes qualification (read-only analysis may proceed concurrently).
  - Phase 5 production integration must not begin until Phases 1–4 independently pass all correctness and performance gates.
  - Inconclusive or missing measurements never count as passing.
- **Isolated VM separation:** End-to-end rendering FPS alone is insufficient and must not mask or offset isolated VM regressions (measure VM execution separately from GPU rasterization, MV decode/color conversion, encoding, readback/sync, audio, file I/O, and browser presentation).
- **No phase may be marked `Complete` until its performance qualification passes** against both its immediate predecessor and baseline `c2def73`.
- **Protocol:** Optimized release-equivalent builds, warmup runs, at least 5 measured repetitions sequentially on a quiet host (no concurrent heavy builds, tests, or renders). Record source/baseline commits, binary identity, exact command, toolchain/config, fixture hashes, raw measurements, median/min/max/variability, Δ vs predecessor and baseline, correctness parity (`SHA-1`/`SHA-256`), pass/fail/inconclusive classification, and any environmental limitations.
- **Thresholds:**
  - `≤ 2%`: potentially measurement noise; verify against observed variability.
  - `2–5%`: investigate and repeat under controlled conditions.
  - `> 5%`: presumptive regression — blocks phase completion until resolved.
- **Required coverage:** recursive interpreter, compiled-graph interpreter, Sono-GCC native, WASM interpreter & JIT (where executable), sequential & parallel Watch callbacks, dense/sparse memory & checkpointing, DisplayList construction, graph compile/init latency, dispatch/host overhead, allocation counts/bytes, compiler eligibility/cache reuse, real-chart workloads (`DISPLAYHOLIC`, `Larp`, `Horizon` where available), and end-to-end renderer separation of VM time from raster/decode/encode.
- **Architectural risks to audit:** lost inlining/cross-crate LTO, extra heap allocations/refcounts/clones, dynamic dispatch on hot paths, extra bounds/policy checks, host abstraction overhead, lock contention, cache locality, WASM binary size/init time, and compiler eligibility/cache reuse.

1. Expand `RefVm` & differential tests (gaps #1–#8 above) and record strict-mode VM throughput baseline.
2. Extract `runtime::display_list` out of `src/runtime.rs` (zero behavioral change).
3. Split `src/runtime.rs` into focused submodules under `src/runtime/` while keeping `wasm32` builds green.
4. Decouple `watch_runtime.rs` from `ExportControl`/`ExportPhase` via minimal host traits; optionally extract `crates/sono-vm`.
5. Only after phases 1–4 pass review: recover/adapt Experimental VM from `exp/vm-foundation-checkpoint` and integrate incrementally.

## 7. Expanded `v1.1.2` Scope & Persistent Queue

- **Active `v1.1.2` Release Scope (authorized `2026-12-26`):**
  1. Complete **Phase 5** Experimental VM (`5.1` ✅ `baaa471`, `5.2` ✅ `1cb7a0c`, `5.3a` in progress → remaining Priority A families + `FullExperimental` FP64 memory opt-in + GUI toggle).
  2. **Already integrated for `v1.1.2`:** WASM cache-bust & compat hotfix (`f750e98` on `main`, `bddadc3` on `dev`) + Firefox WebGPU texture lifetime fix (`c8c40a1` on `dev`).
  3. **Clean-room UNCH-audit optimizations ([`docs/UNCH_RENDERER_COMPARATIVE_AUDIT.md`](UNCH_RENDERER_COMPARATIVE_AUDIT.md), concepts-only — UNCH has no LICENSE, zero upstream code copied):**
     - **Perf-1 (Browser Init & Encoding):** Parallelize `worker-export.ts` init with bounded concurrency (`Promise.all`), parallel SFX decoding with memory caps, eliminate redundant `chartEndEvidence()`→`reset()`, probe supported H.264 profiles/levels & `latencyMode` (`quality` vs `realtime`).
     - **Perf-2 (Graphics Pipeline):** Independently implemented closed-form quadratic inverse bilinear (parallelogram/trapezoid fast paths) + hardware `sampler2D` (pixel-parity tested vs 12-iter Newton-Raphson); evaluate reducing 144 B instance stride.
     - **Perf-3 (Desktop Parallel VM):** Eliminate `entity_memory.clone()`, `task.clone()`, `batch.context.clone()` in `ParallelWorkerPool`; evaluate reusable worker-local `WatchVm` instances with explicit reset guarantees.
     - **Perf-4 (Fast HUD Mode — Opt-in Experimental):** Configurable **Faithful HUD (Default)** vs **Fast HUD (Experimental)** in native + browser UI & profiles (retains score, rank, life, combo, judgment, gameplay indicators — skips unnecessary `rgba16float` scratch layers/passes). Benchmark Faithful vs Fast vs HUD-disabled.
     - **Perf-5 (Evaluate & qualify separately):** Straight-subtree bytecode loop + batched step accounting, `watch_wasm_jit.rs` outlining/expanded linear-memory blocks, native `createImageBitmap` PNG decode, optional `SharedArrayBuffer` WASM threads.
     - **Custom Watermark System (Optional, v1.1.2):** Attribution-gated custom watermark (Attribution OFF = zero watermarks, custom disabled & preserved; ON + custom OFF = default Sono-Renderer attribution only; ON + custom ON = default unchanged + custom above it or deterministic frame-time moving over background/MV behind gameplay/HUD). Supports text, font size, opacity, color/outline, stationary bottom-left / moving background + speed; cached text rasterization; native + browser + CPU/GPU + Faithful/Fast HUD + profiles/projects.
  4. **Final `v1.1.2` qualification:** Each substantial optimization benchmarked against immutable baseline (`DisplayHolic`, `Larp`, `Horizon`, native + web, ≥5 quiet-host reps), strict Sonolus parity preserved, `Sono-Server` compat verified, merge `dev` → `main`, changelog, publish stable `v1.1.2` (leaving `v1.1.1` untouched).
- **MV Decoding Optimization (Moved into `v1.1.2` Release Scope `2026-12-26`):** [`docs/SONO_HARDWARE_DECODE_AUDIT.md`](SONO_HARDWARE_DECODE_AUDIT.md) Gates 0 → 1 → 2 (CPU profiling & lower-overhead replacement for `showinfo` on SW NV12 → conditional Windows D3D12VA zero-CPU-copy prototype → qualification vs. Gate 0 SW NV12). Keep experimental/opt-in if unqualified for default activation. Real-world v1.1.1 reference: **10,763 frames in 55.6 s (193.58 effective FPS)**, MV enabled, WGPU, ProSeka Faithful, RTX 3070.
- **Experimental Additive Particle Blending (Promoted into `v1.1.2` Release Scope `2026-12-26`):**
  - **Audit finding (`2026-12-26`):** Particle rendering currently uses `wgpu::BlendState::ALPHA_BLENDING` only (`src/gpu_render.rs:1891`). However, both native WGPU (`src/gpu_render.rs:626`, `ui_blend_state`) and browser WebGPU (`web/src/lib/renderer/webgpu.ts:91`, `uiBlendState`) already implement `UiBlendMode::Add` / additive blend pipelines for UI quads — reuse that blend state directly.
  - **Scope:** Explicit experimental `ParticleBlendMode::{Normal, Additive}` extension (default `Normal`; Strict mode preserves official Sonolus behavior; Additive/FullExperimental modes may opt in with clear unsupported diagnostics). Carry blend mode through VM, particle instances, display lists, and native CPU, native WGPU, browser CPU, and browser WebGPU backends while preserving draw order, batching compatible runs without reordering overlaps, zero unnecessary allocations/pipelines, and documenting interface, blend equations, compatibility requirements, and examples. Independent of future programmable shaders.
  - **Validation:** Overlapping particles, transparent textures, varying opacity, bright/dark backgrounds, mixed normal/additive particles, seeking, preview/export parity, CPU/GPU consistency, and particle-heavy benchmarks (confirming no regression on ordinary Sonolus-compatible charts).
- **Public Headless Export Interface (`v1.1.2` Release Scope, after additive particle blending):**
  - Versioned, language-independent CLI/JSON interface for external tools (e.g., Supernova) without opening GUI or linking Rust.
  - Reuse existing CLI/config/job infrastructure; support structured JSON config, existing resources/settings (incl. resolution, FPS, encoder, HUD, watermark, experimental VM & additive particles), machine-readable capability discovery, structured stdout progress/completion/warning/error events (logs on stderr), graceful cancellation, exit codes, safe output handling, zero GUI-preference mutation, schema/CLI docs, and packaged-binary integration tests.
- **Interactive Preview Integration (Queued Post-`v1.1.2`, NOT implemented in `v1.1.2`):**
  - Persistent bidirectional IPC, preview session lifecycle, playback/seeking/resizing, incremental chart/resource updates, shared-memory frame transport, optional shared GPU textures, audio sync, capability negotiation, resource limits, and process isolation.
- **Long-Term API-First Frontend Architecture (Queued Post-`v1.1.2`, NOT implemented in `v1.1.2`):**
  - Both the experimental Svelte desktop frontend and existing Svelte web frontend consume the same documented, versioned Sono-Renderer integration contract exposed to external applications (avoiding private frontend-only interfaces).
  - Shared configuration schemas, capability negotiation, commands, events, and session semantics across:
    - **Native IPC transport** (desktop & external apps like Supernova).
    - **WASM worker transport** (fully client-side offline browser rendering).
  - Shared Svelte components, state management, integration logic, and cross-backend protocol conformance tests.
  - Backend-specific capability discovery (no false assumption of identical native vs browser features).
  - Efficient binary frame transport (shared memory / optional shared GPU textures) without unnecessary serialization or GPU readbacks.
  - Independent frontend/backend evolution preserving existing egui/web functionality, performance, offline operation, and Sonolus compatibility.
  - **Sequencing:** `v1.1.2` headless export CLI (`docs/HEADLESS_EXPORT_API.md`) → post-`v1.1.2` interactive preview IPC → API-first Svelte frontend convergence.
  - **Other consolidated long-term post-`v1.1.2` improvements:**
    - **`v1.1.3` Priority — Automatic Hardware Acceleration Policy with Explicit Opt-Out:**
      - Prefer **CUDA/NVDEC MV decoding** (`505.8 FPS` vs `423.3 FPS` Gate 0 SW NV12, **+19.5%**) on supported NVIDIA hardware once qualified, with automatic fallback to Gate 0 SW NV12 when unavailable, disabled, or failing.
      - Continue preferring **Direct NVENC encoding** on supported NVIDIA hardware with existing opt-out preserved and FFmpeg encoding fallback.
      - Independent opt-out settings for hardware decoding and hardware encoding exposed consistently across GUI, saved profiles, and public headless export API (`docs/HEADLESS_EXPORT_API.md`); zero mandatory NVIDIA dependency.
    - True zero-CPU-copy Windows D3D12VA HW MV decoding via shared FFmpeg `libav*` DLLs or MediaFoundation `IMFSourceReader` (after Gate 0 `showinfo` elimination in `v1.1.2`).
    - Remaining runtime hierarchical organization stages 2–5 (`docs/RUNTIME_ORGANIZATION.md`).
    - Experimental Svelte desktop UI shell (`--features svelte-ui`, `wry` + `tao`, `docs/EXPERIMENTAL_SVELTE_UI.md`).
    - Remaining experimental VM instruction families (`docs/SONO_VM_ARCHITECTURE.md`) & WASM JIT expansion.
- **Browser Artifact Hardening (Additional follow-ups beyond `f750e98`):**
  - Startup validation across dev/preview/production (**done in `f750e98`/`bddadc3`**).
  - Verify standalone `web-node` distribution and `Sono-Server` cannot silently serve incompatible artifacts (**unverified limitation:** `Sono-Server` returned `Access is denied` inside sandbox; verify when access is available).
- **Firefox WebGPU Destroyed-Texture Fix:** Root cause found (non-atomic destroy-before-upload + unlabeled textures in `webgpu.ts`) and **fixed on `dev` in `c8c40a1`**; validate in real Firefox during `v1.1.2` qualification.
- **Experimental Svelte Desktop UI (Feasibility Audit Complete, Queued Post-`v1.1.2`):** [`docs/EXPERIMENTAL_SVELTE_UI.md`](EXPERIMENTAL_SVELTE_UI.md) — optional `--features svelte-ui` (`wry` + `tao`, `app://`, closed `AppCommand` IPC) reusing existing SvelteKit 2 / Svelte 5 components via `RendererBackendAdapter` + native Rust `AppService` (100% native backend, zero-readback child `wgpu::Surface` preview, `Native UI (Recommended)` default + safe fallback). Zero React introduced.
