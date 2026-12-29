# Cross-Platform & GPU Vendor Compatibility Matrix

Status definitions:
- **Implemented**: Code exists on `dev`.
- **Compilation verified**: Builds cleanly on target toolchain/CI.
- **Runtime verified**: Executed end-to-end on real OS/runtime (CPU or software backend).
- **Hardware verified**: Executed end-to-end on actual vendor GPU hardware.
- **Unsupported**: Not implemented; falls back cleanly to software/standard path.
- **Unverified (no hardware)**: Implemented/unit-tested logic, but physical vendor hardware or runner is unavailable.
- **`OWNER_WAIVED` (v1.2.0)**: Physical runtime verification waived by the project owner for `v1.2.0` only (unavailable hardware); existing compilation, automated test, compatibility audit, and packaging evidence preserved.
- **`OWNER_EXCLUDED`**: Permanently excluded from the roadmap by the project owner.

## Operating System & Frontend Matrix

| Platform | Renderer (CPU / GPU) | Native `egui` UI | Experimental `wry`/`tao` Svelte UI | FFmpeg / Media | Packaging / CI | Status |
| --- | --- | --- | --- | --- | --- | --- |
| **Windows x86_64** | CPU + WGPU (`dx12`, `vulkan`, `gles`) | Runtime verified | Unit-tested IPC (`svelte_ui::` 8/8, 26 handlers, `--features svelte-ui` built) | Bundled FFmpeg 8.1; NVDEC/NVENC + sw fallback | `windows-x86_64` CI `52036146197` **PASSED (10m44s)** + `package-windows.ps1` (live SIGNAL MV Direct NVENC, 4:3 `1440×1080`, full-duration AP audio, 4 arbitrary-res `Auto` exports verified) | **Runtime & NVIDIA hardware verified** |
| **Linux x86_64** | CPU + WGPU (`vulkan`, `gles`) | CI-verified (`ubuntu-24.04`) | CI-verified (`--features svelte-ui` WebKitGTK check passed) | System `ffmpeg`/`ffprobe` on `PATH`; sw encode | `linux-x86_64` CI `52036146197` **PASSED (8m43s)** (`svelte-ui`, `renderer-core` tests, `third_party_licenses/` + `NotoSansJP-VF.ttf` packaging smoke) | **CI-verified; physical Linux desktop GPU runtime `OWNER_WAIVED` for `v1.2.0`** |
| **macOS (Apple Silicon / Intel)** | `wgpu` `"metal"` feature enabled in `Cargo.toml` | Compilation verified (`cargo check --locked`) | Compilation verified (`cargo check --locked --features svelte-ui`) | System `ffmpeg` expected | `macos-build` CI `52036146197` **PASSED** on `macos-latest` (`cargo check --locked`, `svelte-ui`, `chart_presentation::` smoke test) | **Compilation & unit-smoke CI-verified; physical macOS Metal desktop runtime `OWNER_WAIVED` for `v1.2.0`** |
| **Browser (Desktop & Mobile)** | CPU + WebGPU (WASM) | N/A | N/A (native Svelte frontend) | Browser / WebCodecs / FFmpeg.wasm | `browser-renderer-wasm` + both `browser-renderer-production` CI `52036146197` **PASSED**; standalone Node-only `npm --prefix web run build` | **Verified** (`138/138` web tests, `364/364` `renderer-core`, `35/35` bindings, real Chrome `Noto Sans JP 800` raster verified; live WebGPU capture in headless sandbox unavailable) |
| **Native Android APK** | N/A | N/A | N/A | N/A | N/A | **`OWNER_EXCLUDED`** (use mobile browser) |

> **Dated note (2026-12-26):** The `Experimental wry/tao Svelte UI` column records IPC unit tests only. The Svelte desktop frontend does not yet call `createDesktopAdapter`/`DesktopAdapter` (so it would run the browser WASM renderer), the `/_site/renderer` route returns HTTP 404 on owner retest, and the native `captureFrame` IPC returns an unsupported error. The desktop Svelte UI is not user-facing in `v1.2.0`, and no desktop Svelte runtime support is claimed by this matrix. The `v1.2.0` tag exists but the release is not published (latest published release: `v1.1.2`). *(Superseded 2026-12-28: see the note below.)*

> **Dated note (2026-12-28):** Tags `v1.2.0`, `v1.2.1` and `v1.2.2` exist. GitHub stable releases `v1.2.0` (2026-12-27), `v1.2.1` (2026-12-28T05:58Z) and `v1.2.2` (2026-12-28T10:15Z, marked Latest) are published (checked with `gh release list` on 2026-12-28). v1.2.2 was published 2026-12-28T10:15Z (source `dbca6302`, release run `52268204309`; that run's conclusion is `failure` with `macos-build` cancelled, while the other release-qualification jobs succeeded; the cause of the run-level failure is not established). The GPU rows above were corrected on 2026-12-28 against `src/video_export.rs` (encoder probe order `Nvenc, Amf, Qsv`), `src/export_mv.rs` (`HwDecodeKind::{Cuda, D3d11va, Vaapi}`) and `src/gpu_render.rs` (packed-readback gate). Under the permanent GPU policy, AMD and Intel hardware paths are experimental and on by default. Their physical-hardware status is unchanged: unverified.

## GPU Vendor & Hardware Acceleration Matrix

| Vendor | Graphics Backend | Readback Path | HW MV Decode | HW Video Encode | Fallback | Status |
| --- | --- | --- | --- | --- | --- | --- |
| **NVIDIA GeForce (`0x10DE`)** | D3D12 / Vulkan | Packed RGB readback is on by default on NVIDIA Vulkan (opt-out `SONO_WGPU_EXPERIMENTAL_PACKED_READBACK=0` or GUI; `src/gpu_render.rs:2098`); non-Vulkan backends are allowed to use it; other Vulkan vendors use standard RGBA | CUDA / NVDEC (when available) | Direct NVENC (Windows D3D12) | FFmpeg sw encode / RGBA readback | **Hardware verified (Windows)** |
| **AMD Radeon (`0x1002`)** | D3D12 / Vulkan | Safe standard RGBA readback (`src/gpu_render.rs:2100`) | D3D11VA (Windows) / VA-API (Linux) probe, experimental, on by default; software fallback | AMF probe (`h264_amf`, `src/video_export.rs`), experimental, on by default; falls back to FFmpeg sw encode | FFmpeg sw encode / RGBA readback | **Audit & unit-tested; not tested on physical AMD hardware; physical AMD runtime `OWNER_WAIVED` for `v1.2.0` (owner will verify when hardware is available)** |
| **Intel Arc / iGPU (`0x8086`)** | D3D12 / Vulkan | Safe standard RGBA readback (`src/gpu_render.rs:2100`) | D3D11VA (Windows) / VA-API (Linux) probe, experimental, on by default; software fallback | QSV probe (`h264_qsv`, `src/video_export.rs`), experimental, on by default; falls back to FFmpeg sw encode | FFmpeg sw encode / RGBA readback | **Audit & unit-tested; not tested on physical Intel hardware; physical Intel runtime `OWNER_WAIVED` for `v1.2.0`** |
| **Linux VA-API** | Vulkan / GLES | Safe standard RGBA readback | VA-API decode probe (`src/export_mv.rs`), experimental, on by default | VA-API encode **Unsupported** (no `h264_vaapi` encoder path) | FFmpeg sw encode | **Decode probe experimental and unverified on hardware; encode unsupported** |

## Safety Guarantees
- `hw_mv_decode` and `hw_video_encode` remain independently configurable (default `true`, serde backward-compatible).
- Unsupported hardware acceleration falls back cleanly to software encoding/decoding without blocking ordinary rendering or exporting.
- NVIDIA Direct NVENC on Windows D3D12 is unaffected by cross-vendor safety rules.
- Mobile browser compatibility is preserved through the standalone Svelte/WASM web renderer.

## Per-target records for unavailable validation targets (CA-6-08 to CA-6-15, 2026-12-28)

Each row records what is implemented, what compile or CI evidence exists, the software fallback, the hardware verification that is missing, why it cannot be completed here, and the steps to run when hardware is available. "Known incompatibilities" means recorded incompatibilities; none are recorded for these targets, and none were searched for beyond the source audit cited.

| Target | Implemented functionality | Compile or CI evidence | Software fallback | Hardware verification still missing | Why it cannot be completed now | Steps for future hardware access | Known incompatibilities |
| --- | --- | --- | --- | --- | --- | --- | --- |
| AMD Radeon (`0x1002`) | D3D12/Vulkan WGPU, safe RGBA readback, D3D11VA/VA-API MV decode probe, AMF (`h264_amf`) encode probe (experimental, on by default) | Builds and unit tests in Windows and Linux CI; source audit (`src/video_export.rs`, `src/export_mv.rs`, `src/gpu_render.rs`) | FFmpeg software encode and RGBA readback | Any runtime run on an AMD GPU, including encoder selection and frame output | No AMD hardware available; owner waiver for v1.2.0 (tracker row 137) | Install an AMD GPU or driver host; run an MV export with hardware decode and encode enabled; confirm the probe chooses AMF or D3D11VA; check frame count, size and that output is not blank or corrupt (catastrophic-fault check only, per the GPU policy) | None recorded |
| Intel Arc / iGPU (`0x8086`) | D3D12/Vulkan WGPU, safe RGBA readback, D3D11VA/VA-API MV decode probe, QSV (`h264_qsv`) encode probe (experimental, on by default) | Builds and unit tests in Windows and Linux CI; source audit as above | FFmpeg software encode and RGBA readback | Any runtime run on an Intel GPU | No Intel hardware available; owner waiver for v1.2.0 (tracker row 137) | Install an Intel GPU host; repeat the AMD steps with QSV | None recorded |
| Linux desktop GPU | WGPU `vulkan` and `gles` backends | `linux-x86_64` CI on `ubuntu-24.04` (build, `svelte-ui` and headless protocol checks); no GPU execution on the runner | System `ffmpeg` on `PATH` and software encode | GPU rendering and export on a Linux desktop | No Linux desktop GPU in CI; owner waiver for v1.2.0 (tracker row 136) | Run the packaged Linux build on a desktop with a GPU; compare a CPU and WGPU MV export for catastrophic faults | None recorded |
| macOS Metal (Apple Silicon / Intel) | WGPU `metal` feature enabled in `Cargo.toml` | `macos-build` CI (`cargo check --locked`, `svelte-ui`, `chart_presentation::` smoke test) passed on run `52036146197` (dev `c78beb23`, an older commit); the `macos-build` job was cancelled in release run `52268204309` | System `ffmpeg` expected | Any Metal runtime execution | No macOS hardware in CI; owner waiver for v1.2.0 (tracker row 135) | Run the build on a Mac; execute one CPU and one WGPU export and compare for catastrophic faults only | None recorded |
| Linux VA-API (decode and encode) | Decode probe (`src/export_mv.rs`, experimental, on by default); encode is not implemented | Build and source audit only | FFmpeg software encode; software decode | Any VA-API decode run on hardware | No VA-API hardware in CI | Run the decode probe on a VA-API host and confirm it falls back cleanly when unavailable | Encode unsupported (no `h264_vaapi` path) |
| NVIDIA NVENC / NVDEC (Windows) | Direct NVENC and CUDA/NVDEC MV decode | Windows CI and live export recorded in the table above | FFmpeg software encode and RGBA readback | None for the verified Windows path; Linux NVIDIA is not verified | Linux NVIDIA hardware is not available | Run the same export steps on a Linux NVIDIA host | None recorded |

**CA-6-15 (machine-readable counterpart), 2026-12-28:** the GPU vendor and platform rows of `docs/compatibility-matrix.json` were reconciled with this document by reading the source: AMF and QSV encoder probes (`src/video_export.rs`, `HardwareEncoder::PROBE_ORDER`, on by default through `hw_video_encode`), D3D11VA/VA-API decode probes (`src/export_mv.rs`, `hw_decode_probe_order`), and packed readback on NVIDIA Vulkan (`src/gpu_render.rs`, `allow_packed_readback_backend`). This is a source read only; no export or GPU run was performed.

**Remaining step for CA-6-08 to CA-6-14 to become VERIFIED:** confirm that the cited CI evidence is current at `dev` `HEAD`. Checked read-only on 2026-12-28: run `52351137946` is `success` on `4221c9f9`, which is not `HEAD` (`0c198ff3`), so the currency gap remains.
