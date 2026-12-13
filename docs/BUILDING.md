# Building Sono-Renderer

This page is the source of truth for source builds. Release installation is
covered in [Installation](INSTALLATION.md). Platform status and required
acceptance work are tracked in [PROGRESS](PROGRESS.md).

## Windows desktop

Use the stable Rust toolchain configured by the repository and a Windows x64
MSVC toolchain. Python 3.9 or later is required when packaging release notices.
The Windows release workflow sets up Python explicitly. From the repository
root:

```powershell
cargo build --locked --release
cargo run --locked --release -- gui
```

The Windows release workflow also requires Inno Setup and the Windows SDK
resource compiler to create and validate installer metadata. See
[`release-windows.yml`](../.github/workflows/release-windows.yml) and
[Release Process](RELEASE_PROCESS.md).

## Linux x86-64

Native Linux support is mandatory. Ubuntu 24.04 LTS is the initial validation
baseline. The release build, archive, checksum, executable startup, FFmpeg
resolution, and shared-library inspection passed in Ubuntu 24.04.5 LTS under
WSL2. A package-backed 12-frame WGPU video export also succeeded in WSL2. Its
default adapter was llvmpipe even though the host RTX 3070 was available;
prefixing `GALLIUM_DRIVER=d3d12 MESA_GLTHREAD=false` selected the NVIDIA GPU
through Mesa's GL backend. With that adapter, Watch Draw hashes match Windows for all 12 frames. Exact pre-encode RGB hashes match on 3/12; lossless PNG comparison found only 26 differing color channels out of 2,073,600 across the full sample, with a maximum error of 1 and no channel above 1. This verifies within-one-channel parity for this fixture; broader GPU raster parity remains open. See the
[package-backed WGPU evidence](../artifacts/conformance/linux-wgpu-package-parity-20261213.json).
Install the native development packages listed in
[Linux dependencies](LINUX_DEPENDENCIES.txt), then build a reproducible release
archive from the repository root:

```sh
bash scripts/build-linux.sh target/distribution
./target/x86_64-unknown-linux-gnu/release/renderer --help
./target/x86_64-unknown-linux-gnu/release/renderer gui
```

The script requires a native Linux x86-64 host and Python 3; it creates a
versioned `tar.gz` plus SHA-256 file without overwriting existing output. The
archive includes the executable, project license, platform-filtered Cargo
third-party notices, the Linux dependency guide, and the available
asset/profile/localization data. `ffmpeg` and
`ffprobe` must both be available on `PATH` for media decoding and video export;
Sono-Renderer validates that they report matching versions. The installer does
not bundle FFmpeg or graphics drivers. Vulkan/OpenGL runtime support and an
audio device are provided by the Linux system, not by the release archive.

Ubuntu 24.04 LTS is the acceptance baseline. The build and basic executable
checks passed under WSL2, but that does not verify GPU-driver or audio-device
behavior on a physical Linux host. Do not infer complete Linux support from
compiling or launching the binary alone. The remaining acceptance run must
verify the desktop features listed in [Installation](INSTALLATION.md) and
[Conformance](CONFORMANCE.md), then compare Windows and Linux behavior.
The WSLg launch itself failed because Mesa EGL/Zink could not select a graphics
device. The Xvfb probe initially inherited WSLg's `WAYLAND_DISPLAY` and did not
bind to the test display. Unsetting `WAYLAND_DISPLAY` and `WAYLAND_SOCKET` and
setting `WINIT_UNIX_BACKEND=x11` corrected the probe. The current
`x86_64-unknown-linux-gnu` release then created and rendered a named
`Sono-Renderer` window at 1000×790 under Ubuntu 24.04.5 WSL2/Xvfb with Mesa
llvmpipe. The captured welcome screen is
[`linux-xvfb-gui-current-release-20261206.png`](../artifacts/conformance/linux-xvfb-gui-current-release-20261206.png);
its build, window tree, and checksum are in
[`linux-current-release-build-20261206.json`](../artifacts/conformance/linux-current-release-build-20261206.json).
This verifies software-rendered GUI startup and first-frame drawing. Physical
Linux GPU/audio-device behavior and full desktop feature parity remain
unverified; the WSL2 hardware export check is scoped in the evidence above.

To repeat the visible-window check from the repository root in Ubuntu 24.04,
run:

```bash
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
export WINIT_UNIX_BACKEND=x11 XDG_SESSION_TYPE=x11
xvfb-run -a target/x86_64-unknown-linux-gnu/release/renderer gui
```

The check used Xvfb, llvmpipe, and the existing system FFmpeg `x11grab` input
to capture the screen; these are validation tools, not runtime dependencies.

## Browser renderer

The browser renderer is under `web/`. A standard production frontend build
needs Node.js 22.17+ and the matching precompiled WASM artifact set under
`web/static/renderer-wasm/`; it does not need Rust. From `web/`, run:

```sh
npm ci
npm run check
npm test
npm run build
```

`npm run build` validates the generated JavaScript methods and binary exports
against the worker interface, verifies artifact hashes and the locked
wasm-bindgen version, builds the frontend, then validates the copied
production artifacts under `web/build/renderer-wasm/`. The manifest's source
digest is build provenance; the standard build does not compare it against the
Rust sources. The standard production build reads only files under `web/`, so
a standalone `web/` deployment with precompiled artifacts needs no parent
repository or Rust toolchain. Source freshness is checked before and after
WASM generation using the full set of compiler inputs in the full checkout,
including the shared root `src/runtime.rs`. CI generates the
`sono-renderer-wasm` artifact and uses it for both Windows and Linux frontend
builds. Node-only deployments can download that CI artifact and place its
complete contents in `web/static/renderer-wasm/`.

To regenerate locally, use the full repository checkout, install Rust with the
`wasm32-unknown-unknown` target and the `wasm-bindgen-cli` version pinned by
`web/Cargo.lock` (currently 0.2.129), then run `npm run build:full` from
`web/`. Set
`RENDERER_WASM_TARGET_DIR` to a new directory for an isolated clean Cargo
build. Do not deploy the `web/static/` source directory or a frontend bundle
without the complete matching artifact set.

The checked production deployment directory is the complete `web/build/`
directory. The Node server and Docker image both serve that directory; stable
`/renderer-wasm/*` files must retain revalidation/no-cache behavior at any CDN
or reverse proxy. See [WASM production build and deployment](../web/docs/renderer-wasm-deployment.md)
for the incident root cause, exact deployment commands, and cache requirements.
Browser-renderer tests and coverage are described in [Testing](TESTING.md) and
[`web/docs/compatibility-status.md`](../web/docs/compatibility-status.md).
