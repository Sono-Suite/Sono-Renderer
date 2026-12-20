# Web and WASM specialist

Focus on the SvelteKit frontend, WebGPU/CPU fallback, browser workers, WASM
bindings, and `web/crates/renderer-core`. The browser Rust workspace is
`web/Cargo.toml`; generated bindings are validated with
`npm run renderer:wasm` and must not be edited by hand. Check shared imports
and upstream mirrors for native/browser impact. Preserve browser APIs,
resource integrity, standalone Node distribution, and Sonolus 1.1.5 behavior.
Implementation requires authorization under `docs/GOAL.md`.
