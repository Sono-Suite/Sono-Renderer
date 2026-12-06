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

This is the Pterodactyl/Node production path. It does not spawn Cargo and keeps
the existing Node server startup command. The build checks the manifest,
Cargo.lock-pinned wasm-bindgen version, worker interface, and hashes of every
generated artifact before Vite runs; it repeats the artifact and interface
checks on the production copy. Missing, corrupt, or incompatible artifacts
stop the build. CI also runs `npm run test:standalone-build`, which copies only
`web/` and its matching precompiled renderer artifacts to an OS temporary
directory outside the checkout, omits generated caches and `node_modules`,
installs dependencies with `npm ci` from the copied lockfile, removes Cargo,
rustup, wasm-bindgen, and the checkout's `node_modules/.bin` from `PATH`, then
runs prepare and the standard build.
The current artifact set after the binary32 Watch precision refresh uses source
digest
`a1923044fc0d66855c2c7fd3d638d2de0c6cf95a48a2973f6617a2aebcefa616`,
wasm-bindgen `0.2.129`, and WASM SHA-256
`7f809249521af6dd17c492661f78c7337cd9a27559f302081eab564ac511f3a5`. WASM
generation and the standard frontend production build passed; the first
combined `npm run build:full` invocation reached the Vite stage but the
workspace sandbox denied esbuild's parent-directory metadata read. The same
standard build passed when that access was permitted. The isolated Node-only
build also passed with only `web/` and the matching artifacts available. The
current production build was exercised in Headless Edge 158 against newly
captured native references: ten CPU and four HUD frames matched pixel-exactly;
five NVIDIA Ampere WebGPU comparisons had maximum channel error 1 with no
pixels above 2; default and `coconut-horizon-1` previews each drew 40 sprites;
and audio-bearing offline, trimmed, and UI exports completed, including an
export surviving SPA unmount. The prior native reference directories were
preserved in the evidence folder because the old ones predated the Watch
precision change. See the [current build evidence](../../artifacts/conformance/watch-single-precision.json)
and [browser report](../../artifacts/conformance/renderer-wasm-production-browser-run-20261206-watch-single-precision-current-native/browser-verification.json).
Earlier details from the sprite-resolution build remain in
[the retained evidence](../../artifacts/conformance/skin-sprite-resolution-20261206.json).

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
