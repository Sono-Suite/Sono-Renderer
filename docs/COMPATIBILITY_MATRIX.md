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

> **Dated note (2026-12-28):** Tags `v1.2.0`, `v1.2.1` and `v1.2.2` exist. GitHub stable releases `v1.2.0` (2026-12-27) and `v1.2.1` (2026-12-28, marked Latest) are published. v1.2.2 was published 2026-12-28T10:15Z (source `dbca6302`, release run `52268204309`). The GPU rows above were corrected on 2026-12-28 against `src/video_export.rs` (encoder probe order `Nvenc, Amf, Qsv`), `src/export_mv.rs` (`HwDecodeKind::{Cuda, D3d11va, Vaapi}`) and `src/gpu_render.rs` (packed-readback gate). Under the permanent GPU policy, AMD and Intel hardware paths are experimental and on by default. Their physical-hardware status is unchanged: unverified.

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
