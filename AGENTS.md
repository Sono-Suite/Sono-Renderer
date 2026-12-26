# Agent guidance

Preserve the project disclosure and acknowledgements in the root `README.md`
verbatim during documentation edits. Do not edit the root `LICENSE`.

Sono-Renderer targets Sonolus 1.1.5 Watch behavior on Windows, Linux, and
browsers and entered maintenance mode after v1.0.3. Read [the current scope
and maintenance goal](docs/GOAL.md) first. Active authoritative references are
`docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, `docs/CONFORMANCE.md`,
`docs/USAGE.md`, `docs/OPERATIONS.md`, and `docs/MAINTENANCE.md`.
Historical records in `docs/archive/` are non-authoritative; do not resume
their goals.

## Orchestration

Orchestrate with up to 4 active parallel subagents with non-overlapping file
ownership (reusing workers for related follow-ups, keeping reports concise, and
avoiding duplicate investigations). Run read-only research, audits, and design
subagents concurrently with builds and benchmarks whenever practical (avoid
CPU-intensive parallel builds during quiet-host benchmarks). For Codex, Astra
orchestrates and Luna is the primary worker. If the platform lacks those named
agents, use its available equivalent without inventing capabilities.

## Scope and safeguards

Do not treat archived requirements as authorization. Obtain separate owner
authorization for implementation beyond maintenance scope. Preserve Watch
semantics, Sonolus 1.1.5 compatibility decisions, saved profiles, public
interfaces, deterministic CPU rendering, GPU tolerances, and native/browser
support. Establish rendering, performance, and memory baselines before
refactoring. Never weaken tests, expectations, or licensing. Evaluate lint
changes for floating-point, NaN, memory-layout, allocation, and platform
effects instead of applying them mechanically.

## Authoritative runtime and downstream sync

The desktop non-compiled Watch interpreter (`WatchVm::eval` in `src/runtime.rs`)
is the sole authoritative oracle for Sonolus Watch semantics and fallback.
`web/crates/renderer-core/src/lib.rs` compiles `src/runtime.rs` (plus
`watch_block_policy.rs`, `watch_memory_address.rs`, `watch_numeric.rs`, and
`zip_member.rs`) directly from the repository root, so changes there must keep
`wasm32` compatibility clean.

When the owner asks to update desktop Sonolus Watch behavior, propagate and
verify the same semantic change across every downstream implementation:

1. Desktop non-compiled interpreter (`src/runtime.rs::eval`) — authoritative oracle.
2. Desktop `CompiledWatchGraph::eval_compiled` (`src/runtime.rs`).
3. Desktop `src/sono_gcc.rs` (when compiled ops, helpers, or ABI are affected).
4. Mirrored browser runtime files under `web/crates/renderer-core/src/upstream/`.
5. Browser Watch-to-WASM JIT (`web/crates/renderer-core/src/watch_wasm_jit.rs`).
6. Fast differential parity tests in `src/runtime.rs` (shared automatically by
   both desktop and `web/crates/renderer-core`), plus `sono_gcc` / `watch_wasm_jit`
   parity tests and a WASM rebuild (`npm --prefix web run renderer:wasm`).

## Validation and releases

Use the CI tier appropriate to the change. Prefer targeted local checks,
batch related changes, avoid repeat work for unchanged components, preserve
substantive release coverage, and distinguish infrastructure failure from
product failure. Never conceal a failed test or publish a release without
authorization. Preview publication must remain explicit and source-validated;
stable releases are manual owner decisions. Keep third-party provenance and
`AGPL-3.0-or-later` (plus `LICENSE-EXCEPTIONS.md`) intact.

Supported native/web Rust workspace commands and validation tiers are in
`docs/DEVELOPMENT.md` and `docs/OPERATIONS.md`. If any GitHub Actions task
has been running for more than 1 hour without a known cause, investigate why.
