# Developer guide

## Repository map

- `src/`: native desktop application, Watch runtime, rendering, audio, and
  export implementation.
- `web/crates/renderer-core/`: browser workspace shared renderer core and
  mirrored upstream implementation.
- `web/crates/renderer-wasm/`: `wasm-bindgen` interface to renderer-core.
- `web/src/`: SvelteKit interface, renderer controller, browser workers, and
  browser export.
- `scripts/`: packaging, resource verification, localization, and build
  support.
- `ui-profiles/`, `locales/`, `assets/`: profile, translation, and resource
  inputs. Legal terms and third-party notices are maintained separately.
- `.github/workflows/`: CI and release automation.

## Architecture ownership

The root Cargo package builds the native renderer executable and Rust library.
The separate `web/Cargo.toml` workspace builds `renderer-core` and
`renderer-wasm`. The renderer core compiles most shared root implementation
files directly and mirrors four under `web/crates/renderer-core/src/upstream/`;
consult module imports
when assessing whether a source change affects browser parity. Watch
evaluation is centered in `src/runtime.rs::WatchVm`, with execution context,
frame and resource integration in `src/watch*.rs`. The generated JavaScript
boundary is `web/crates/renderer-wasm/src/lib.rs::RendererSession`.

Native rendering combines CPU/GPU implementations, UI/HUD composition,
particles, and resource-backed effects. Browser rendering uses the shared
renderer core and WASM session, then selects WebGPU or CPU fallback. Browser
workers isolate supported rendering/export tasks. Native and browser audio
hosts consume Watch audio events separately from chart playback. MV/video
export combines rendered frames and optional audio inputs through platform
specific pipelines.

## Toolchain and commands

Use the Rust version pinned in workflows (1.99.0), Node.js 24, and locked
dependencies. Linux builds need the native graphics/windowing/audio development
packages installed in CI. Optional media tools are described in
[LINUX_DEPENDENCIES.txt](LINUX_DEPENDENCIES.txt).

Native commands from repository root:

```sh
cargo fmt --all -- --check
cargo build --locked --release --bin renderer
cargo test --locked --lib --no-fail-fast
```

Browser commands from `web/`:

```sh
npm ci
npm test
npm run check
npm run renderer:wasm
npm run build
```

The browser subsystem map, test inventory, and current audit limitations are
recorded in [STABILIZATION.md](STABILIZATION.md). Browser test harness files
are not all included by `npm test`; run their matching package scripts when
qualifying browser behavior.

The renderer WASM CLI version is pinned in the web lockfile/tooling. Linux
packaging uses `scripts/build-linux.sh`; Windows packaging and localization
validation are driven by scripts and workflows. Use the workflow commands as
the source of truth for release packaging and resource validation.

The checked-in files under `web/static/renderer-wasm/` are precompiled
release inputs. Editing Rust under `renderer-core` or `renderer-wasm` does not
update those files: run `npm run renderer:wasm` from `web/` to build and
validate bindings with the pinned toolchain. `npm run build` validates and
packages the existing static bindings but does not rebuild them; use
`npm run build:full` when a source-to-production browser build is required.
The Node-only release archive check (`npm run release:package:web -- v1.2.2`,
then `npm run release:smoke:web -- <archive>`) packages the current `build/`
directory and is not a replacement for browser/WASM build qualification.

## Validation policy

CI has documentation, fast development, integration, and comprehensive
release qualification levels. Documentation changes avoid renderer builds.
Fast validation uses established formatting, unit tests, and browser checks.
Integration on `dev` and explicitly comprehensive events covers affected
native/browser paths and bundled resources. Release qualification runs the
full platform and distribution checks on the exact release source commit.
Path classification is conservative around workflow/shared-source changes.
The trigger policy, classification table, and fail-open rules are in
`docs/OPERATIONS.md` ("CI trigger policy"). Before changing the classifier,
workflow trigger logic, or documentation link scope, run
`python3 scripts/test_classify_change.py` and
`python3 scripts/test_check_doc_links.py`, then `python3 scripts/check_doc_links.py .`.
Adding a new reader of a `docs/` file (a test, script, packaging step, or build
input) requires updating the classification table in `scripts/classify_change.py`.

Do not rewrite tests or fixtures as part of application changes. A renderer
regression test proves current internal behavior unless an independent
specification or official-client source supports the expected result.

## Mirrored files and public behavior

Changes to root Watch/runtime/rendering modules may need a matching browser
renderer-core upstream change. Inspect import paths in
`web/crates/renderer-core/src/` rather than assuming native-only impact.
Preserve exact Watch evaluation order, callback behavior, resource binding,
error behavior, numerical semantics, saved profile compatibility, and
deterministic CPU output. Establish CPU/GPU, performance, and memory baselines
before separately authorized refactoring.

## Release and licensing

`main` is stable production history; `dev` is the integration branch. The
`refactor` branch named in earlier records no longer exists on `origin`
(checked 2026-12-28), and it never authorized application implementation. Preview release sources must
be on `dev`; stable sources must be on `main`. Workflow publication requires
an explicit version tag or manual request, exact source identification, and
comprehensive qualification. Never modify release tags or legal terms as part
of ordinary maintenance.
