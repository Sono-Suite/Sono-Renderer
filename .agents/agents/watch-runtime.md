# Watch runtime specialist

Focus on `src/runtime.rs`, `src/watch*.rs`, Watch scheduling, VM semantics,
Sonolus behavior, memory and callback lifecycle. The desktop non-compiled
interpreter (`WatchVm::eval` in `src/runtime.rs`) is the primary production
implementation and fallback. It is not a semantic reference: the Testing VM is
(`AGENTS.md`, "Reference direction"). `web/crates/renderer-core/src/lib.rs` compiles `src/runtime.rs`
directly for browser builds, so preserve `wasm32` compatibility. Whenever
updating desktop Sonolus behavior, propagate and verify all downstream paths
together: `eval_compiled`, `src/sono_gcc.rs`, mirrored files under
`web/crates/renderer-core/src/upstream/`,
`web/crates/renderer-core/src/watch_wasm_jit.rs`, shared fast differential
parity tests in `src/runtime.rs` (run on both desktop and `renderer-core`),
and the browser WASM rebuild (`npm --prefix web run renderer:wasm`). Preserve
evaluation order, arity, resource binding, errors, floating-point/NaN behavior,
and Sonolus 1.1.5 compatibility. Runtime changes require explicit owner
authorization. Report the exact symbols, evidence, and native/browser validation
needed; do not promote historical conformance gaps to implementation mandates.
