# Browser renderer WASM production build and deployment

## Root cause of the skin-loading regression

The frontend worker calls
`RendererSession.load_resources_with_skin_name(...)` from
`src/lib/renderer/renderer.worker.ts`. The Rust `renderer-wasm` crate exports
that method, and the generated wasm-bindgen JavaScript wrapper and WASM binary
in the inspected local artifact set both contain it. This was not a missing
Rust implementation.

The production build had a stale-artifact path: `npm run build` compiled the
current TypeScript worker and ran Vite, but did not rebuild the Rust/WASM
module. The module in `static/renderer-wasm/` is ignored by Git, so Vite could
copy an older ignored wasm-bindgen JavaScript/WASM pair alongside a new worker.
The Dockerfile used that same incomplete `npm run build` path. A worker whose
method call is newer than the generated `RendererSession` wrapper produces the
reported `load_resources_with_skin_name is not a function` error.

The original deployed files were not available in this checkout, so their
individual hashes cannot be identified. The repository defect that allowed a
frontend/WASM version mismatch is confirmed. Replacing only web source files
does not rebuild ignored generated files or replace a retained production
build. `npm run build:full` regenerates the Rust/WASM bindings. The regular
`npm run build` stays Node-only and refuses to build unless the generated pair
has a valid integrity manifest. The manifest's source digest is build
provenance: the WASM generator captures it before and after compilation and
checks that the Rust inputs did not change during generation. Because browser
`renderer-core` imports the shared evaluator from repository-root
`src/runtime.rs`, this build-time fingerprint includes that shared source, the
`web/` Rust workspace, and applicable Cargo configuration/toolchain files in
the full checkout. The fingerprint lives in
`scripts/renderer-source-fingerprint.mjs` and is imported only by the WASM
generator. Production validation does not import that module or calculate or
compare this build-host fingerprint. `scripts/renderer-artifact-integrity.mjs`
verifies the Cargo.lock-pinned wasm-bindgen version, the `RendererSession`
interface, and SHA-256 hashes for all generated files.
These checks work from a standalone copy of `web/` with precompiled artifacts
and no Rust toolchain. Use the CI artifact built for the frontend's exact
commit, or run `npm run build:full` in the full checkout, to keep the generated
bindings current with the Rust sources. The source fingerprint explicitly
requires the shared root `src/runtime.rs`, so a `build:full` attempt from an
incomplete web-only deployment fails clearly instead of recording a partial
freshness digest; regular production builds do not call it.

An earlier standalone verification on 2026-12-06, before the binary32 Watch
precision refresh below, copied only `web/` and the matching precompiled
artifact set. `npm.cmd run test:standalone-build` copied only
`web/` and its matching `static/renderer-wasm/` files to
`%TEMP%/sono-renderer-web-zCfkre/web`; generated caches and `node_modules` were
excluded, and the harness removed the copy after the build. The copied
manifest's valid `buildSourceDigest` was kept unchanged and also survived into
`build/renderer-wasm/`. Parent repository sources and Cargo configuration were
absent, and Cargo, rustup, wasm-bindgen, and checkout Node binaries were
unavailable to the build. `npm ci`, `npm run prepare`, and `npm run build`
completed successfully. The 27-method interface check passed before Vite and
against the production copy. Artifact SHA-256 checks, wasm-bindgen `0.2.129`,
and actual WASM exports passed. The source digest is not consulted by the
production validator: it remains full-checkout build provenance and a
before/after freshness check during WASM generation. Thus the production build
does not need, hash, or compare parent repository `src/` or `.cargo/` inputs.
The default workspace sandbox first denied esbuild's read-only metadata probe
on a temp-directory ancestor; the same isolated test completed after that
probe was permitted. Full machine evidence is in the
[standalone build record](../../artifacts/conformance/renderer-wasm-standalone-build-20261206-current.json),
field `latest_isolated_web_only_verification`. The later current-source
standalone result is recorded in
[`watch-single-precision.json`](../../artifacts/conformance/watch-single-precision.json).

No service-worker registration or service-worker source was found in this
application. `web/server.js` uses `Cache-Control: no-cache` for stable assets
such as `/renderer-wasm/sono_renderer_renderer.js` and
`/renderer-wasm/sono_renderer_renderer_bg.wasm`, while hashed
`/_app/immutable/*` assets are immutable. A CDN or reverse proxy must preserve
revalidation for `/renderer-wasm/*`; after deploying this fix, purge any
previously cached renderer WASM files and reload the page. Do not apply a
year-long immutable cache policy to the stable WASM URLs.

The bundled NSE Engine, NxSk SCP, and presentation ZIP use SHA-256 query
parameters in their request URLs and receive immutable cache headers. Their
small JSON manifests remain revalidated. The presentation asset is pinned at
`web/static/presentation/manifest.json`; `npm run presentation:verify` checks
its archive digest, size, format, profile, and asset inventory before the
standard frontend build. The source archive stays in `TestingSuite`; desktop
packagers verify the same pin and expand the runtime files into `assets/`.
Web release packages keep the checked archive in `build/presentation/`, so
the Node deployment works offline after extracting the release package.

## Node-only deployment build

The Windows/Linux CI workflow creates and uploads the `sono-renderer-wasm`
artifact from the current commit. It contains the generated JS, WASM, type
declarations, and integrity manifest. Download and extract that artifact so its
files are in `web/static/renderer-wasm/`. With GitHub CLI, from the repository
root, use the run for the commit being deployed:

```sh
gh run download <run-id> --name sono-renderer-wasm --dir web/static/renderer-wasm
```

Then from `web/` run:

```sh
npm ci
npm run build
npm start
```

This is the Pterodactyl/Node production path. Deploy the complete `web/`
directory, or the published standalone web ZIP. It does not spawn Cargo and
keeps the existing Node server startup command. The build checks the manifest,
Cargo.lock-pinned wasm-bindgen version, worker interface, and hashes of every
generated artifact before Vite runs; it repeats the artifact and interface
checks on the production copy. Missing, corrupt, or incompatible artifacts
stop the build. CI also runs `npm run test:standalone-build`, which copies only
`web/` and its matching precompiled renderer artifacts to an OS temporary
directory outside the checkout, omits generated caches and `node_modules`,
installs dependencies with `npm ci` from the copied lockfile, removes Cargo,
rustup, wasm-bindgen, and the checkout's `node_modules/.bin` from `PATH`, then
runs prepare and the standard build.

To regenerate the WASM from the full checkout, run `npm run build:full` from
`web/` on a machine with the pinned Rust and wasm-bindgen toolchain. For Node
production, CI distributes the matching `sono-renderer-wasm` artifact; copy
its files into `web/static/renderer-wasm/`, then run `npm ci`, `npm run build`,
and `npm start` from `web/`. `npm run release:package:web -- v1.0.3-preview.1`
is not used by deployment and should only be run through the release pipeline,
which adds versioned manifests, notices, checksums, and an extracted-package
smoke test.
The previous pre-stack-ABI artifact set (2026-12-13) used full-checkout source digest 2faab54c578cc9706971e7eb69e6df4b540a27771d6f05ca4b59f68dc8358bdd, wasm-bindgen 0.2.129, interface digest 2e3eafd5a4fa53dfc9dd395e3218a8000dce64250af755ffa19b19cbb4156ce9, manifest SHA-256 eb4a86ab5bbcc9470212c6e4ffa4f97ada31506b1230fe8a2341dc988a1c8453, and WASM SHA-256 91a41e79ef0590a7f8fba41bd9b7dcd601f364365da6bce73274410ff68c1d4e.
A previous full-checkout npm run build:full invocation regenerated and validated its then-current bindings. Its first Vite phase was sandbox-blocked; rerunning npm.cmd run build with workspace access completed the production frontend build. An earlier npm.cmd run test:standalone-build copied only web/ and matching precompiled artifacts to %TEMP%/sono-renderer-web-rLwJov/web, installed locked Node dependencies, and passed the standard build without parent repository files, Cargo, rustup, or wasm-bindgen. All four generated artifact hashes, pinned wasm-bindgen version, 27 RendererSession methods, and actual WASM exports passed before and after Vite. The copy was removed. See [current standalone machine evidence](../../artifacts/conformance/renderer-wasm-standalone-build-20261213.json).

Before the stack ABI refresh, Headless Edge 159 exercised the then-current production output. The broad regression report records exact CPU and HUD comparisons, five NVIDIA Ampere WebGPU comparisons with maximum channel error 1 and zero pixels over two, device-loss fallback to CPU, default and coconut-horizon-1 previews with 40 sprites each, and audio-bearing 120-frame, trimmed 60-frame, synchronized 60-frame, and UI video exports. Cancellation recovery passed, and a UI export survived SPA unmount. The earlier Next Sekai production probe matched default and Arrow skins against native references at 0/10/60 seconds: all six frames were pixel-exact and particle corner/alpha/sprite-color/order fingerprints matched. Native Windows and Ubuntu 24.04.5 WSL2 76-event particle traces also match exactly using pinned libm 0.2.16, and their 10-second PPMs are byte-identical. Raw browser coordinate arrays and official-client behavior remain unverified; full particle semantic conformance remains PARTIAL.
See the [general browser report](../../artifacts/conformance/renderer-wasm-production-browser-run-20261213-zip-member-selector-full/browser-verification.json), [Arrow particle trace](../../artifacts/conformance/renderer-particle-platform-parity-20261213/particle-platform-parity.json), [current Arrow browser report](../../artifacts/conformance/renderer-wasm-production-browser-run-20261213-zip-member-selector/browser-verification.json), and [ZIP member resolution evidence](../../artifacts/conformance/zip-engine-member-resolution-20261212.json).
Earlier details from the sprite-resolution build remain in [the retained evidence](../../artifacts/conformance/skin-sprite-resolution-20261206.json).
Earlier details from the sprite-resolution build remain in
[the retained evidence](../../artifacts/conformance/skin-sprite-resolution-20261206.json).

### Current post-stack-ABI production verification (2026-12-13)

The latest full-checkout `npm.cmd run build:full` regenerated the WASM and
wasm-bindgen artifacts from the corrected shared stack evaluator. Its manifest
records source digest `7db577e580f323ade588fce75fc83fba3dcb9e94581c91ece8aee5b50edfea76`,
wasm-bindgen `0.2.129`, interface digest
`2e3eafd5a4fa53dfc9dd395e3218a8000dce64250af755ffa19b19cbb4156ce9`,
manifest SHA-256 `4dbe21264831f06ca3eba9c60b407da0581072a2a204fe76485e67aa71c4f24e`,
and WASM SHA-256
`0c0caf7cc9675fa062257b2dc0419ff4b68d23867ff3f0be9d78b9a2cbd2e04a`.
`npm.cmd run build` completed the standard frontend build using these
precompiled artifacts. `npm.cmd run test:standalone-build` then passed in an
isolated copy containing only `web/`; it used Node `v24.21.0`, installed from
the copied lockfile, and ran with no parent repository, Cargo, rustup, or
wasm-bindgen-cli. The pre/post-build checks verified four artifact hashes,
the lockfile-pinned wasm-bindgen version, 27 `RendererSession` methods, and
actual WASM exports. The build-source digest remains provenance only in this
production path. Machine evidence is in the
[standalone build record](../../artifacts/conformance/renderer-wasm-standalone-build-20261213.json).

Headless Edge 159 exercised the resulting production build served by the
application's production server path. It loaded `Horizon.zip`,
`dreamer.json.gz`, `project(1).scp`, and the local presentation ZIP; default and
`coconut-horizon-1` previews each rendered 40 skin draws. Ten CPU frames matched
the retained native references exactly. Five NVIDIA Ampere WebGPU comparisons
had maximum channel error 1 and no pixels over error 2. The run also completed
an audio-bearing 120-frame WebM, trimmed and synchronized 60-frame exports,
a 30-frame HUD export, cancellation recovery, and an export that survived SPA
navigation. The current source/build/artifact/browser/output hashes and metrics
are in the [post-stack production checkpoint](../../artifacts/conformance/renderer-wasm-production-browser-run-20261213-stack-abi/checkpoint.json)
and [raw Edge report](../../artifacts/conformance/renderer-wasm-production-browser-run-20261213-stack-abi/browser-verification.json).

The production browser package probe also exercised the local Arrow/Next Sekai
candidate on these exact assets: default and `coconut-next-sekai-1` rendered at
0, 10, and 60 seconds in Headless Edge 159. The six browser RGB outputs match
the freshly rebuilt Windows native PPMs exactly; particle component
fingerprints pass as well. See the [Arrow browser output](../../artifacts/conformance/renderer-wasm-production-browser-run-20261213-stack-abi-arrow/browser-verification.json)
and [same-source native comparison](../../artifacts/conformance/renderer-wasm-production-browser-run-20261213-stack-abi-arrow/native-vs-browser-current-source.json).
A separate fresh Windows/Linux release pair rendered the same Arrow/Next Sekai
5–6 second CPU/MV interval at 40% brightness. The Watch RGB and SFX fingerprints
matched; decoded 12-frame RGB24 and stereo 44.1 kHz PCM SHA-256 values matched
exactly. This is one bounded parity case, not full Linux feature parity. See the
[current package parity evidence](../../artifacts/conformance/watch-stack-package-parity-refresh-20261213/package-parity.json).
Hosted CI, deployment-origin cache checks, official-client differential
behavior, and complete Sonolus conformance remain outstanding.
## Reproducible WASM generation

Use Node.js 22.17 or later, Rust, the `wasm32-unknown-unknown` target, and the
`wasm-bindgen-cli` version pinned by `web/Cargo.lock` (currently 0.2.129). From
the repository root, PowerShell commands are:

```powershell
Set-Location .\web
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked
npm.cmd ci
$env:RENDERER_WASM_TARGET_DIR = 'target/renderer-wasm-production'
npm.cmd run build:full
```

On Linux, from the repository root:

```sh
cd web
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.129 --locked
npm ci
RENDERER_WASM_TARGET_DIR=target/renderer-wasm-production npm run build:full
```

`RENDERER_WASM_TARGET_DIR` is relative to `web/` unless it is an absolute path.
Use a new or cleaned target directory when a fully fresh Cargo build is
required. The production build runs these steps in order:

1. Build the Rust `renderer-wasm` crate.
2. Generate wasm-bindgen JavaScript and WASM in `web/static/renderer-wasm/`.
3. Compare worker-interface method names with the generated `.d.ts` file,
   callable methods from the generated JS module, and exports from the actual
   compiled WASM binary.
4. Build Vite's frontend and copy the generated pair into
   `web/build/renderer-wasm/`.
5. Repeat the JS/WASM interface check on the copied production artifacts.

`npm run renderer:wasm` performs steps 1 through 3 and can be used for development.
`npm run build:full` performs all five steps. The normal `npm run build` starts
with the manifest and interface checks and does not require a Rust toolchain.

## Production deployment directory and commands

For the Node server, run the build above, then start the server from `web/`:

```sh
npm start
```

`web/server.js` serves the complete `web/build/` directory. Deploy that entire
directory, including both `build/_app/` and `build/renderer-wasm/`; do not
publish `web/static/`, `web/dist/`, or only the HTML/JS frontend bundle.

The Docker image runs the same verified Node-only production build. Stage the
matching `web/static/renderer-wasm/` CI artifact first. From the repository
root:

```sh
docker build -t sono-renderer-web -f web/Dockerfile web
```

The Docker build context is `web/`, and the final image serves the generated
`/app/build/` directory. Confirm the deployed origin returns both
`/renderer-wasm/sono_renderer_renderer.js` and
`/renderer-wasm/sono_renderer_renderer_bg.wasm`, and that the JS response
exposes `RendererSession.load_resources_with_skin_name`. The WASM response
must have `Content-Type: application/wasm`; the Node server sets this MIME type
and sends stable renderer assets with `Cache-Control: no-cache`.

For a real production-build browser verification, prepare the existing Horizon
renderer reference fixtures, then run `npm run renderer:browser-test` from
`web/`. It launches Edge against the built output served by the production
server code, loads the engine, level, SCP, and presentation packages, exercises
default skin loading, an explicit skin-name override, preview rendering, and
offline WebM export. To keep generated reports and video files out of the
existing ignored artifact directory, set `SONO_BROWSER_TEST_OUTPUT_DIR` to a
new directory under `web/target/`.


