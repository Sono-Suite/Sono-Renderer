# Browser renderer

The SvelteKit application provides the browser renderer and related web tools.
It uses the shared Rust `renderer-core` crate through generated WebAssembly,
with browser-side CPU fallback paths where GPU facilities are unavailable.

Install locked dependencies with `npm ci`. `npm test` runs web unit tests,
`npm run check` validates Svelte and TypeScript, `npm run renderer:wasm`
generates and validates the renderer WASM interface, and `npm run build`
builds production frontend files from the available WASM and bundled
resources. The CI workflow performs the integration and distribution checks.

See [renderer architecture](docs/renderer-architecture.md),
[WASM deployment](docs/renderer-wasm-deployment.md), and the shared
[upstream renderer reference](../docs/DEVELOPMENT.md).
