# Cross-Platform & GPU Vendor Compatibility Matrix

Status definitions:
- **Implemented**: Code exists on `dev`.
- **Compilation verified**: Builds cleanly on target toolchain/CI.
- **Runtime verified**: Executed end-to-end on real OS/runtime (CPU or software backend).
- **Hardware verified**: Executed end-to-end on actual vendor GPU hardware.
- **Unsupported**: Not implemented; falls back cleanly to software/standard path.
- **Unverified (no hardware)**: Implemented/unit-tested logic, but physical vendor hardware or runner is unavailable.
- **`OWNER_EXCLUDED`**: Permanently excluded from the roadmap by the project owner.

## Operating System & Frontend Matrix

| Platform | Renderer (CPU / GPU) | Native `egui` UI | Experimental `wry`/`tao` Svelte UI | FFmpeg / Media | Packaging / CI | Status |
| --- | --- | --- | --- | --- | --- | --- |
| **Windows x86_64** | CPU + WGPU (`dx12`, `vulkan`, `gles`) | Runtime verified | Unit-tested IPC (`svelte_ui::` 5/5, `--features svelte-ui`) | Bundled FFmpeg 8.1; NVDEC/NVENC + sw fallback | `windows-x86_64` CI `52030022034` **PASSED** + `package-windows.ps1` (live SIGNAL MV Direct NVENC + 4:3 `1440×1080` verified) | **Runtime & NVIDIA hardware verified** |
| **Linux x86_64** | CPU + WGPU (`vulkan`, `gles`) | CI-verified (`ubuntu-24.04`) | CI-verified (`--features svelte-ui` WebKitGTK check passed) | System `ffmpeg`/`ffprobe` on `PATH`; sw encode | `linux-x86_64` CI `51957770288` **PASSED (6m29s)** (`svelte-ui`, `renderer-core` tests, `third_party_licenses/` + `NotoSansJP-VF.ttf` packaging smoke) | **CI-verified (no desktop runtime smoke locally)** |
| **macOS (Apple Silicon / Intel)** | `wgpu` `"metal"` feature enabled in `Cargo.toml` | Compilation verified (`cargo check --locked`) | Compilation verified (`cargo check --locked --features svelte-ui`) | System `ffmpeg` expected | `macos-build` CI `51957770288` **PASSED (8m22s)** on `macos-latest` (`cargo check --locked`, `svelte-ui`, `chart_presentation::` smoke test) | **Compilation & unit-smoke CI-verified (live desktop GUI/Metal runtime smoke unverified locally)** |
| **Browser (Desktop & Mobile)** | CPU + WebGPU (WASM) | N/A | N/A (native Svelte frontend) | Browser / WebCodecs / FFmpeg.wasm | `browser-renderer-wasm` + both `browser-renderer-production` CI `52030022034` **PASSED**; standalone Node-only `npm --prefix web run build` | **Verified** (CI `52030022034`, `119/119` web tests, `364/364` `renderer-core`, `35/35` bindings; headless live WebGPU capture unavailable) |
| **Native Android APK** | N/A | N/A | N/A | N/A | N/A | **`OWNER_EXCLUDED`** (use mobile browser) |

## GPU Vendor & Hardware Acceleration Matrix

| Vendor | Graphics Backend | Readback Path | HW MV Decode | HW Video Encode | Fallback | Status |
| --- | --- | --- | --- | --- | --- | --- |
| **NVIDIA GeForce (`0x10DE`)** | D3D12 / Vulkan | Opt-in packed RGB on Vulkan (`SONO_WGPU_EXPERIMENTAL_PACKED_READBACK`); standard RGBA default | CUDA / NVDEC (when available) | Direct NVENC (Windows D3D12) | FFmpeg sw encode / RGBA readback | **Hardware verified (Windows)** |
| **AMD Radeon (`0x1002`)** | D3D12 / Vulkan | Safe standard RGBA readback (`src/gpu_render.rs:2100`) | Software fallback | AMF **Unsupported** | FFmpeg sw encode / RGBA readback | **Unit-tested logic; unverified (no AMD hardware)** |
| **Intel Arc / iGPU (`0x8086`)** | D3D12 / Vulkan | Safe standard RGBA readback (`src/gpu_render.rs:2100`) | Software fallback | QSV / VA-API **Unsupported** | FFmpeg sw encode / RGBA readback | **Unit-tested logic; unverified (no Intel hardware)** |
| **Linux VA-API** | Vulkan / GLES | Safe standard RGBA readback | Software fallback | VA-API **Unsupported** | FFmpeg sw encode | **Unsupported** |

## Safety Guarantees
- `hw_mv_decode` and `hw_video_encode` remain independently configurable (default `true`, serde backward-compatible).
- Unsupported hardware acceleration falls back cleanly to software encoding/decoding without blocking ordinary rendering or exporting.
- NVIDIA Direct NVENC on Windows D3D12 is unaffected by cross-vendor safety rules.
- Mobile browser compatibility is preserved through the standalone Svelte/WASM web renderer.
