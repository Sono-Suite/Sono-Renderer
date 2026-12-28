# Sono-Renderer Hardware MV Decoding Audit (vs. v1.1.1 Software NV12)

> **Status note (2026-12-28, superseded):** The status line below and the "No production code modified yet" statement describe the state when this audit was written (2026-12-25). Hardware MV decode now exists in source (`MvDecodePath::CudaNv12` in `src/export_mv.rs`), and `hw_mv_decode` and `direct_gpu_encode` default to `true` (`src/render.rs`). Opt-outs are `SONO_HW_MV_DECODE=0` and `SONO_DIRECT_NVENC=0`. This is in line with the GPU policy in `AGENTS.md`. Whether Gates 0–2 below are complete was not re-verified here.

> **Status:** **Approved & queued (post-VM migration)** — Owner approved Gates 0–2 on `2026-12-25` for autonomous execution **only after** the Sono-VM architectural migration & qualification (`docs/SONO_VM_ARCHITECTURE.md`) completes. No production code modified yet; do not launch a hardware decode implementation worker prematurely.
> **Baseline:** v1.1.1 production pipeline (software NV12 FFmpeg pipe → GPU WGSL NV12→RGBA → WGPU render → Direct D3D12 NVENC).
> **Evidence labeling:** Items grounded in source inspection or prior measured runs are marked **[Verified]**. Projections, bandwidth estimates, and unmeasured prototype outcomes are marked **[Theoretical / Estimate]**.

---

## 1. Current v1.1.1 Pipeline Analysis

### Verified Production Baseline
- **[Verified]** Full export benchmark: **10,763 frames in 55.6 s (193.58 FPS effective)**, including job overhead (MV enabled, WGPU rendering, ProSeka Faithful profile, RTX 3070).
- **[Verified]** Observed hardware utilization during v1.1.1 export: **NVENC ~50–70%**, **CPU approaching 100%**, **hardware video decoder effectively idle**.
- **[Verified]** Prior isolated 600-frame FFmpeg decode ceilings:

| Mode | Isolated Ceiling (FPS) | Notes |
| --- | ---: | --- |
| `sw_rgba_showinfo` | 168.0 | Obsolete pre-NV12 baseline |
| `sw_nv12_showinfo` | 339.1 | **Current v1.1.1 FFmpeg filtergraph** |
| `sw_nv12_noshowinfo` | 442.7 | Shows `showinfo` alone costs ~103.6 FPS (~23% drop) |
| `cuda_nv12_dl` | 394.3 | HW decode + GPU→CPU readback |
| `d3d11va_nv12_dl` | 330.4 | HW decode + GPU→CPU readback |

### Source-Verified Architecture

#### `src/export_mv.rs` (Software NV12 Subprocess Pipeline)
- **[Verified]** `MvDecoder::new_with_format` probes stream metadata via `ffprobe` (`width`, `height`, `sample_aspect_ratio`, `avg_frame_rate`, `start_time`, `duration`, `color_space`, `color_range`, `rotation`).
- **[Verified]** Seeking uses `-ss <seek> -noaccurate_seek -copyts` where `seek = (timeline.output_to_media(0.0) - 1.0 / fps).max(0.0).min(source_end)`. Original source PTS is retained (never reset to zero).
- **[Verified]** `use_nv12 = prefer_nv12 && width % 2 == 0 && height % 2 == 0`. Odd-dimension scaled outputs fall back to RGBA.
- **[Verified]** Current `-vf` chain is either `scale={width}:{height},setsar=1,format=nv12,showinfo` or `setsar=1,format=nv12,showinfo`, piped as `-fps_mode passthrough -f rawvideo -pix_fmt nv12 pipe:1`.
  - **Key bottleneck:** `showinfo` runs on every established frame solely to parse `config in time_base:`, `pts:`, and `duration:` from FFmpeg stderr on a dedicated thread (`sync_channel(8)`).
- **[Verified]** Prefetch thread (`sono-mv-decode`) reads raw NV12 frames (`w * h * 3 / 2` bytes) into a `sync_channel(4)` bounded queue, with buffer recycling via `recycle_tx`/`recycle_rx` (`sync_channel(8)`). `retire_frame` recycles `Vec<u8>` once `Arc::strong_count == 1` (keeping up to 8 retired `Arc<MvFrame>` references).
- **[Verified]** Color metadata (`MvColorMatrix`: `Bt601=0`, `Bt709=1`, `Bt2020=2`, plus `full_range: bool`) is derived once at open time from `ffprobe`. Default fallback when `color_space` is absent is `Bt709` if `height >= 720`, else `Bt601`.
- **[Verified]** Monotonic watch-time selection (`at_watch_time`) holds `current` and `next` `TimedFrame`s, advancing only when `next.media_pts <= time + 1e-9`. A 24/30 FPS MV rendered at 60 FPS naturally reuses the same `Arc<MvFrame>` and `AtlasIdentity::Streaming(generation)`.

#### `src/gpu_render.rs` (NV12 Upload, Conversion & Adapter Selection)
- **[Verified]** On Windows, `gpu()` forces `wgpu::Backends::DX12` whenever `crate::nvenc_d3d12::direct_nvenc_requested()` is true (default: `true`).
- **[Verified]** `request_adapter` uses `PowerPreference::HighPerformance` (`force_fallback_adapter: false`). It does not explicitly query or expose adapter LUID, though `ID3D12Device::GetAdapterLuid()` is directly reachable via `device.as_hal::<wgpu_hal::api::Dx12>()`.
- **[Verified]** `StreamingMvAtlas` owns an `Rgba8Unorm` target texture (`texture`, `target_view`, `bind_group`) plus lazily allocated NV12 plane textures:
  - `nv12_y_tex`: `wgpu::TextureFormat::R8Unorm` (`w × h`, `TEXTURE_BINDING | COPY_DST`)
  - `nv12_uv_tex`: `wgpu::TextureFormat::Rg8Unorm` (`w/2 × h/2`, `TEXTURE_BINDING | COPY_DST`)
  - `nv12_bind_group`: binds Y, UV, linear clamping sampler, and 16-byte uniform buffer.
- **[Verified]** `upload_streaming_mv_nv12(nv12, generation)`:
  - Early-outs (`Ok(false)`) when `mv.uploaded_generation == Some(generation)` — zero upload/shader work on repeated MV frames.
  - Otherwise performs two `queue.write_texture` calls (Y + UV planes from CPU RAM), one `queue.write_buffer` (brightness, `matrix_id`, `full_range`), and submits a single fullscreen render pass using `NV12_TO_RGBA_SHADER` into `mv.target_view`.
- **[Verified]** `NV12_TO_RGBA_SHADER` performs limited/full-range YCbCr→RGB conversion for BT.601, BT.709, and BT.2020, applies `params.brightness`, clamps to `[0, 1]`, and rounds with `floor(dimmed * 255.0 + 0.5) / 255.0`. UV is sampled via `uv = pos.xy / dims` with a linear clamping sampler (no explicit chroma-siting offset).
- **[Verified]** `create_direct_nvenc_encoder` enforces `self.gpu.adapter_info.vendor == 0x10de` and passes WGPU's own `device` and `queue` directly into `NvencD3d12Encoder::new`.

#### `src/nvenc_d3d12.rs` (Direct D3D12 NVENC Interop)
- **[Verified]** Dynamically loads `nvEncodeAPI64.dll` (NVENC 12.1 ABI structs verified with compile-time `size_of` assertions) and opens the encode session directly on WGPU's `ID3D12Device` via `wgpu_hal::api::Dx12`.
- **[Verified]** Because WGPU and NVENC share the exact same `ID3D12Device` and `ID3D12CommandQueue`, there is already **zero cross-adapter copy** between rendering and encoding.
- **[Verified]** Synchronization pattern (proven production template for HW decode interop):
  - Dedicated `copy_fence` and `encode_fence` (`ID3D12Fence`).
  - Per-slot `ID3D12CommandAllocator` + shared `ID3D12GraphicsCommandList` issuing `COMMON -> COPY_SOURCE/COPY_DEST -> COMMON` barriers.
  - `wait_encode_fence` uses a bounded 64-iteration spin loop, then `SetEventOnCompletion` + `WaitForSingleObject` (250 ms poll intervals up to 5 s) with `u64::MAX` device-removal check.
  - `Drop` calls `wait_idle()` before unmapping/unregistering NVENC resources and destroying the encoder.

#### `src/offline.rs` & `Cargo.toml`
- **[Verified]** `set_mv` calls `MvDecoder::new_with_format(..., self.render.gpu.is_some())`, so all GPU rendering paths request NV12. All three GPU submission paths call `gpu.upload_streaming_mv_nv12(nv12, generation)?` prior to rendering.
- **[Verified]** `Cargo.toml` already includes `wgpu = "30.0.1"` (`dx12`, `gles`, `std`, `vulkan`, `wgsl`), `wgpu-hal = "30.0.1"` (`dx12`), and `windows = "0.62.2"` (`Win32_Graphics_Direct3D12`, `Win32_Graphics_Dxgi`, `Win32_Graphics_Dxgi_Common`, `Win32_Media_MediaFoundation`).
- **[Verified]** `Win32_Media_MediaFoundation` is already enabled because `src/d3d12_video_encode.rs` imports `ID3D12VideoDevice`, `ID3D12VideoDevice3`, and D3D12 video encoder types from that module.

---

## 2. Feasible Interoperability Approaches

| Approach | Zero-Copy GPU NV12? | Subprocess vs In-Process | Extra Deps / ABI Risk | Assessment |
| --- | --- | --- | --- | --- |
| **A. FFmpeg subprocess (`-hwaccel cuda/d3d11va` + `hwdownload`)** | **No** (GPU→CPU→GPU) | Subprocess pipe | Minimal | **Not worthwhile as primary win.** Prior isolated ceilings (`cuda_nv12_dl` 394.3 FPS, `d3d11va_nv12_dl` 330.4 FPS) are equal to or slower than `sw_nv12_noshowinfo` (442.7 FPS), because readback + `rawvideo` pipe serialization negate much of the HW decode gain. |
| **B. Removing `showinfo` on SW NV12 (low-risk baseline optimization)** | No (CPU→GPU) | Subprocess pipe | Very low | **[Verified opportunity]** Eliminates ~103.6 FPS decode-side ceiling loss (`339.1 -> 442.7 FPS`). Evaluate **before** committing to complex HW decode interop. |
| **C. In-process FFmpeg `libav*` + D3D12VA (`AV_HWDEVICE_TYPE_D3D12VA`)** | **Yes** (`ID3D12Resource` NV12 directly) | In-process shared DLLs | Medium–High (`libavcodec`/`libavformat`/`libavutil` DLL loading & version pinning) | Best cross-vendor zero-copy path *if* bundled FFmpeg ships shared `av*.dll` with `d3d12va` enabled. Decoded `AVD3D12VAFrame` wraps `ID3D12Resource` + `ID3D12Fence` (`sync_ctx`), matching WGPU DX12 and `nvenc_d3d12.rs` natively. |
| **D. In-process FFmpeg `libav*` + CUDA/NVDEC** | **Partial / Complex** (CUDA→D3D12 requires DXGI/external semaphore interop) | In-process shared DLLs | High (CUDA driver API + external memory/semaphore import) | NVIDIA-only, adds CUDA context + external interop complexity compared to native D3D12VA on Windows. No advantage over D3D12VA when WGPU already runs on DX12. |
| **E. Direct D3D12 Video Decode (`ID3D12VideoDecoder`)** | **Yes** | In-process Rust + Win32 | Very high (must implement container demuxing, bitstream parsing, SPS/PPS/DPB ordering) | **Not recommended** without a demuxer/parser library. High engineering & conformance risk. |
| **F. Windows MediaFoundation (`IMFSourceReader` / MFT + DXGI Device Manager)** | **Yes (via D3D11 shared handle → D3D12)** | In-process COM (`windows` crate already has `Win32_Media_MediaFoundation`) | Medium (no FFmpeg DLL ABI dep, but codec/container coverage depends on OS/installed MFTs) | Viable Windows-only zero-copy option using D3D11→D3D12 NT shared handles + shared fence. Weaknesses: cross-API D3D11↔D3D12 sync, weaker MKV/VP9/AV1/VFR edge-case coverage than FFmpeg, Windows-only. |

### Zero-Copy `ID3D12Resource` Interop with `wgpu 30` / `wgpu-hal::dx12`
- **[Verified]** `wgpu-hal 30.0.1` (`dx12`) is already used in `src/nvenc_d3d12.rs` to extract raw `ID3D12Device`, `ID3D12CommandQueue`, and `ID3D12Resource` via `as_hal::<wgpu_hal::api::Dx12>()`.
- **[Theoretical / Requires Prototype Verification]** For incoming GPU-resident NV12 textures:
  - **Preferred safe path:** Issue a D3D12 `CopyTextureRegion` on the shared `ID3D12CommandQueue` (waiting on the decoder's `ID3D12Fence` first) from the established NV12 subresource into **two WGPU-owned persistent textures** (`R8Unorm` Y plane + `Rg8Unorm` UV plane), instead of wrapping external DPB reference surfaces directly as long-lived `wgpu::Texture`s.
  - **Why:**
    1. Immediately releases the decoder's DPB reference surface once the GPU copy fence completes.
    2. Avoids `wgpu` resource-state tracking mismatches on externally mutated `ID3D12Resource`s.
    3. Reuses `NV12_TO_RGBA_SHADER` verbatim (preserving BT.601/BT.709/BT.2020 matrices, range, and brightness math).
    4. Cost of an on-GPU 1080p NV12 VRAM→VRAM copy (~3.1 MB) on RTX 3070 (448 GB/s memory bandwidth) is **[Theoretical]** ~0.01–0.05 ms/frame.

### Same-Adapter Matching & Multi-GPU Implications
- **[Verified]** `nvenc_d3d12.rs` already operates on WGPU's `ID3D12Device` — same-adapter is guaranteed between WGPU and Direct NVENC.
- **[Theoretical]** Any HW decoder must be created on the exact adapter matching `d3d_device.GetAdapterLuid()`. On hybrid laptops or multi-GPU desktops, mismatching adapters causes failures or implicit PCIe round-trips through system RAM. Always match by DXGI `LUID`; if that adapter cannot decode the codec/profile, explicitly fall back to software NV12.

### Synchronization & Surface Lifetime
1. Decoder signals `decode_fence` at value `N` when the NV12 surface is ready.
2. Renderer's D3D12 queue calls `Wait(decode_fence, N)` before `CopyTextureRegion` into owned Y/UV textures.
3. Renderer's D3D12 queue signals `copy_done_fence` at value `M`.
4. Decoder surface is only recycled/released after `copy_done_fence >= M`.
5. Reuse the `nvenc_d3d12.rs` teardown pattern (`wait_idle` with bounded timeout + `u64::MAX` device-removal check) for cancellation and device loss.
6. Flush DPB on seek, discard pre-target frames by exact source PTS, and drain reordered frames on EOF.

---

## 3. Platform & Hardware Compatibility Matrix

| Platform / Vendor | D3D12VA (via FFmpeg `libav*`) | MediaFoundation (D3D11→D3D12) | CUDA/NVDEC | VA-API | Fallback |
| --- | --- | --- | --- | --- | --- |
| **Windows + NVIDIA (RTX 3070)** | Strong (H.264/HEVC/VP9/AV1, native DX12) | Good (H.264/HEVC; AV1/VP9 depend on MS Store extensions) | Strong, but extra CUDA↔DX12 interop complexity | N/A | SW NV12 |
| **Windows + AMD (RDNA2+)** | Strong (H.264/HEVC/VP9/AV1) | Good (H.264/HEVC) | N/A | N/A | SW NV12 |
| **Windows + Intel (Iris Xe / Arc)** | Strong (H.264/HEVC/VP9/AV1) | Good | N/A | N/A | SW NV12 |
| **Windows (older drivers / unsupported profile / 10-bit / odd dims)** | May fail init → must fallback | May fail init → must fallback | N/A | N/A | SW NV12 |
| **Linux (NVIDIA / AMD / Intel)** | N/A | N/A | Requires Vulkan/CUDA interop | Possible via FFmpeg `vaapi` + Vulkan/DMA-BUF (future phase) | SW NV12 |

---

## 4. Expected Benefits vs. Risks

### Verified Facts
- v1.1.1 full export runs at **193.58 FPS** (10,763 f in 55.6 s) with **CPU near 100%**, **NVENC ~50–70%**, and **HW decoder idle**.
- Removing `showinfo` alone raises the isolated 600f FFmpeg software NV12 ceiling from **339.1 FPS to 442.7 FPS** (+30.5%).
- GPU→CPU readback (`cuda_nv12_dl` 394.3 FPS, `d3d11va_nv12_dl` 330.4 FPS) does **not** beat `sw_nv12_noshowinfo` (442.7 FPS) in isolation.
- `StreamingMvAtlas` already skips NV12 upload and shader conversion whenever `mv.uploaded_generation == Some(generation)` (24/30 FPS MVs at 60 FPS only pay decode/upload on unique frames).

### Theoretical / Estimated Impacts
- **CPU contention relief:** Offloading H.264/HEVC/AV1 decode from CPU reduces contention with Watch VM, draw preparation, and audio/job threads.
- **NVENC saturation:** Relieving CPU decode *could* raise overall export FPS — upper-bounded by Watch VM / draw-prep CPU time (**[Estimate]** 5–25% on strong desktops, potentially larger on weaker/laptop CPUs).
- **Memory bandwidth / PCIe:** Eliminates ~3.1 MB/unique-1080p-frame CPU→GPU upload and rawvideo pipe copy (~186 MB/s at 60 unique FPS; ~75–93 MB/s for 24–30 FPS MVs).
- **Power / thermals:** Fixed-function HW decode uses less power than multi-threaded CPU decode on laptops.

### Risks
- **Low ROI if Watch VM dominates CPU:** Per-stage CPU profiling of the v1.1.1 55.6 s export isolating FFmpeg decode vs. Watch VM vs. `showinfo` parsing vs. pipe I/O has not yet been performed.
- **DLL packaging / ABI risk (in-process `libav*`):** Current repo uses external `ffmpeg`/`ffprobe` binaries. Bundling/loading shared FFmpeg DLLs adds version-matching, licensing/provenance tracking, and packaging maintenance.
- **Color/range/chroma parity:** HW decoders may emit slightly different chroma siting or metadata than `ffprobe` + `swscale`.
- **Codec/container edge cases:** VFR, nonzero start times, display rotation (`side_data_list`), non-square SAR, odd dimensions, and B-frame reordering require exact PTS parity with `MvDecoder`.
- **Driver quirks:** D3D12VA/MediaFoundation edge cases around DPB pool sizing, cancellation, and adapter resets require automatic fallback to SW NV12.

---

## 5. Approved Conditional Implementation Plan (Queued Post-VM Migration)

> **Prerequisite:** Do not begin Gate 0 until `docs/SONO_VM_ARCHITECTURE.md` Phases 1–4 (and any active Phase 5 qualification) are complete. Keep single-writer policy, quiet-host benchmarking, and quota-aware scheduled resumption active. Do not modify `v1.1.1` or publish a new release without separate authorization.

| Gate | Status | Prerequisite | Summary |
| --- | --- | --- | --- |
| **Gate 0** | **Queued** | VM migration & perf qualification complete | Profile real MV export CPU share (Watch VM vs. FFmpeg decode vs. timestamp parsing vs. frame prep). Reproduce `showinfo` overhead. Replace `showinfo` with an equivalent lower-overhead PTS mechanism (preserving VFR, seeking, frame selection, reuse, color metadata, sync). Benchmark vs. v1.1.1 SW NV12 + run correctness/cancel/lifetime/visual tests. |
| **Gate 1** | **Queued (conditional)** | Gate 0 shows meaningful remaining CPU decode overhead/contention | Isolated Windows **D3D12VA zero-CPU-copy** prototype via in-process FFmpeg `libav*` matching `ID3D12Device::GetAdapterLuid()`, GPU-resident NV12, fenced `CopyTextureRegion` into persistent WGPU `R8Unorm`/`Rg8Unorm` planes (reusing `NV12_TO_RGBA_SHADER`), releasing DPB surfaces only after dependent GPU work finishes. Evaluate CUDA/NVDEC or D3D11VA if D3D12VA proves unsuitable. Objective: **zero CPU pixel-copy** (GPU→GPU copy is acceptable). |
| **Gate 2** | **Queued (conditional)** | Gate 1 prototype passes basic correctness | Compare HW prototype vs. **Gate 0 optimized SW NV12** (≥5 quiet-host reps after warmup). Measure end-to-end FPS, CPU %/time, isolated Watch VM perf, HW decode/encode %, GPU sync overhead, RAM/VRAM, startup, sustained perf, cancellation. Keep SW NV12 + RGBA fallbacks. Do not enable HW decode by default until correctness, compatibility, and measured capability-based selection pass (meaningful CPU reduction without throughput regression is also a valid win). |

### Gate 0 — Software NV12 Optimization & CPU Profiling
1. Profile actual CPU workload during representative MV-enabled exports (separating Watch VM, FFmpeg decode, timestamp processing, frame preparation, and other overhead).
2. Reproduce existing `showinfo` measurements under controlled conditions (`339.1 -> 442.7 FPS` isolated reference).
3. Replace or eliminate `showinfo` overhead **without dropping required PTS data** (equivalent lower-overhead timestamp mechanism).
4. Preserve VFR, seeking, frame selection, repeated-frame reuse, color metadata, and MV sync.
5. Benchmark against v1.1.1 SW NV12 (real-world reference: **10,763 frames in 55.6 s / 193.58 effective FPS**, MV enabled, WGPU, ProSeka Faithful, RTX 3070).
6. Run correctness, cancellation, resource-lifetime, and visual regression tests.

### Gate 1 — Windows D3D12VA Zero-CPU-Copy Prototype
- In-process FFmpeg libraries with compatible versions and documented distribution requirements.
- Strict adapter selection using the rendering device's DXGI `LUID`; fallback to SW NV12 on mismatch or unsupported codec/profile.
- GPU-resident NV12 surfaces + fenced GPU-to-GPU copy (`CopyTextureRegion`) into persistent WGPU-compatible Y/UV texture planes; reuse `NV12_TO_RGBA_SHADER`.
- Correct resource transitions, queue synchronization, and surface ownership; release decoder surfaces only after dependent GPU ops complete.
- No CPU pixel readback in the accelerated path. Evaluate CUDA/NVDEC or D3D11VA if D3D12VA proves unsuitable.

### Gate 2 — Qualification & Capability-Based Backend Selection
- Compare against Gate 0 optimized SW NV12 (never obsolete SW RGBA) using ≥5 quiet-host repetitions after warmup.
- Validate CFR/VFR, seeking, timestamp discontinuities, color range/matrix, odd dims, unsupported codecs, device loss, repeated exports, and cancellation.
- Retain SW NV12 and SW RGBA fallbacks; enable HW decode by default only after validated capability-based selection and measured benefits are proven.

---

## 6. Proposed Correctness & Performance Qualification Plan

### Correctness Suite (vs. v1.1.1 SW NV12 oracle)
1. **Exact PTS & VFR parity:** CFR + VFR + nonzero start time + seek offset; assert identical `media_pts` per frame.
2. **Pixel parity:** BT.601, BT.709, BT.2020, limited vs. full range, brightness 0%/50%/100% (`max_err`, `MAE`, chroma edge checks).
3. **Frame reuse:** 24/30 FPS MV at 60 FPS skips redundant GPU copy/conversion when `generation` is unchanged.
4. **Edge cases & fallback:** Rotation (90°/180°/270°), non-square SAR, odd dimensions, unsupported profile, multi-GPU LUID mismatch, early cancellation mid-decode, EOF drain with B-frames.
5. **Lifetime & leak check:** Bounded VRAM and DPB surface usage over a full 10,763-frame export with zero leaked handles/fences.

### Performance Benchmark Protocol (per `AGENTS.md`)
- Controlled before/after on identical hardware (RTX 3070), toolchain, compiler flags, input MV, chart, and ProSeka Faithful profile.
- Quiet host, optimized release build, warmup run, **at least 5 measured repetitions** reporting median/min/max/variability.
- Record subsystem metrics (MV decode time, GPU copy/fence wait, NV12→RGBA shader, NVENC %, total CPU %, decoder CPU %, peak VRAM) alongside end-to-end wall time and effective FPS vs. v1.1.1 baseline (**193.58 FPS / 55.6 s**).
- Include one constrained/laptop-style CPU case (or reduced thread affinity) if available.
- Pass criterion: Reproducible end-to-end gain (or meaningful CPU/power reduction without >2% regression on any path) and zero correctness/stability regressions; otherwise retain SW NV12 as default.
