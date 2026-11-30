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
provenance: the WASM generator captures it before compilation and checks that
the Rust inputs did not change during generation. The standard build does not
recompute this digest or read anything outside `web/`, so it works from a
standalone copy of that directory. It verifies the manifest format and
provenance digest shape, the Cargo.lock-pinned wasm-bindgen version, the
`RendererSession` interface, and SHA-256 hashes for all generated files.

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
stop the build. For source freshness, regenerate artifacts with
`npm run build:full` from the full checkout or download the CI artifact made
from the same commit as the frontend.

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

`npm run renderer:wasm` performs steps 1–3 and can be used for development.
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
