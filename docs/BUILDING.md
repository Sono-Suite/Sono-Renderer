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
WSL2. Full desktop feature and cross-platform parity checks remain open.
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

## Browser renderer

The browser renderer is under `web/`; Node.js 22.17+ and Rust with the
`wasm32-unknown-unknown` target are required. As pinned by the current
`web/Cargo.lock`, install `wasm-bindgen-cli` 0.2.129 and then, from `web/`:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked
npm ci
npm run renderer:wasm
npm run check
npm test
npm run build
```

`renderer:wasm` builds the Rust renderer and writes generated glue/WASM under
`web/static/renderer-wasm/`. `npm run build` prepares the optional FFmpeg/WASM
compatibility assets and builds the static site. Browser-renderer tests and
coverage are described in [Testing](TESTING.md) and
[`web/docs/compatibility-status.md`](../web/docs/compatibility-status.md).
