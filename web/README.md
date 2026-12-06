# Sono-Renderer Web

Sono-Renderer Web is the supplied SvelteKit website with a standalone Rust
workspace under `web/`. The browser renderer loads the user's engine, level,
and resource files locally, evaluates the real Sonolus Watch VM in
WebAssembly, and rasterizes frames on CPU or browser WebGPU. The rendering route does not
send those files to an API or require server-side application logic.

## Run the website

Use Node.js 22.17 or later. From this directory:

```sh
npm ci
npm run dev
```

Development requires the Rust target and matching `wasm-bindgen` CLI version
described below. Run `npm run renderer:wasm` before `npm run dev` when generated
files are absent or the renderer Rust code changes.

Open the `/renderer` route served by Vite. The rest of the supplied website
remains intact; this local-rendering guarantee applies to the renderer route.

Select a local engine ZIP, LevelData, SCP and optionally music. Automatic backend
selection uses WebGPU when a device works and reports CPU fallback otherwise.
The optional presentation ZIP supplies `presentation-pack.json`, PNG files and
optionally `ui-profile.json` plus its gameplay event track. Desktop HUD layouts,
score animation and `pack://` references are supported for these local assets.
The renderer route also provides seeking, frame stepping, playback-speed,
output-size and frame-rate controls, EngineConfiguration options, BGM/Watch-SFX
gain controls, and local presentation-profile selection. Verified coverage and
unsupported features are listed in the [browser compatibility matrix](docs/compatibility-status.md).

Offline MP4/WebM export runs in a dedicated worker with an explicit range or
conservative entire-chart discovery, resolution, FPS and encoding settings.
WebCodecs encodes H.264/AAC directly into MP4 or VP9/VP8/Opus into WebM, with
capability checks, fixed timestamps and deterministic local audio mixing.
FFmpeg/WASM is a lazy optional remux/software compatibility path. Direct export
can save to a selected file where supported. SPA navigation and hiding the tab
do not intentionally cancel offline work; browser/OS suspension can still pause it.
Real-time MediaRecorder is an explicit fallback and may drop/repeat frames.
See [background export architecture and limits](docs/background-export.md).

## Build the browser renderer

The standard frontend build requires Node.js and a complete precompiled renderer
artifact set under `static/renderer-wasm/`. It runs the compatibility and
artifact-integrity checks without invoking Cargo, rustup, or wasm-bindgen-cli.
It can run from a standalone copy of `web/`; it does not inspect the parent
repository. The manifest records the source digest captured during WASM
generation. That build-time fingerprint includes the repository-root shared
Watch evaluator because the browser Rust crate imports it. Source freshness is
checked when regenerating WASM, while the standard build verifies artifact
SHA-256 hashes, the locked wasm-bindgen version, and the `RendererSession`
interface:

```sh
npm ci
npm run build
```

CI publishes that artifact set as `sono-renderer-wasm`. For a source build that
regenerates WASM locally, use the full repository checkout, install the Rust
target and `wasm-bindgen-cli` version matching `Cargo.lock`, then run:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked
npm run build:full
```

Build output is written to `web/build/`. Deploy that entire directory, including
`build/renderer-wasm/` and `build/_app/`; see
[WASM production build and deployment](docs/renderer-wasm-deployment.md) for
the exact release commands and cache rules.

```sh
npm run preview
```

## Validate

From this directory, use a project-local target directory for Rust commands.
In PowerShell:

```sh
$env:CARGO_TARGET_DIR = (Join-Path (Get-Location).Path 'target')
cargo check --offline -j 2 --workspace
```

On Linux or macOS, use the corresponding shell syntax:

```sh
CARGO_TARGET_DIR="$(pwd)/target" cargo check --offline -j 2 --workspace
```

See [`docs/renderer-architecture.md`](docs/renderer-architecture.md) for the
module map and browser boundary. [`RENDERER.md`](RENDERER.md) is a short guide
to the authoritative browser documentation. [`docs/compatibility-status.md`](docs/compatibility-status.md)
records verified behavior, remaining limitations, and all current stubs and
unsupported layers. Upstream provenance and update instructions are
in [`crates/renderer-core/UPSTREAM.md`](crates/renderer-core/UPSTREAM.md).

The [implementation report](docs/implementation-report.md) lists acceptance
results, changed files, test commands, measured GPU performance, and the
verification boundary exception discovered and corrected during this iteration.
