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
support. Preserve these four core engineering invariants:
1. Mathematical determinism: keep `libm = "=0.2.16"` pinned; no unsafe fast-math.
2. Exact Z1–Z4/index draw ordering.
3. CPU/WebGPU differential parity against `BrowserRenderer::rasterize_packet()`.
4. Standalone Node-only web builds without Rust or parent repository files.

Establish rendering, performance, and memory baselines before refactoring. Performance-sensitive architectural refactoring must preserve measured production performance and include controlled before/after benchmarks against an immutable pre-refactoring baseline (identical toolchain, compiler flags, dependencies, hardware, and inputs; isolated snapshots per intermediate milestone so later gains cannot mask earlier regressions; isolated subsystem measurements alongside end-to-end metrics; optimized builds, warmup runs, at least 5 measured repetitions on a quiet host, median/min/max/variability, reproducible pass/fail/inconclusive records, and regression investigation for any reproducible slowdown—especially >2–5%). Never weaken tests, expectations, or licensing. Evaluate lint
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

**Runtime hierarchical organization:** Follow [`docs/RUNTIME_ORGANIZATION.md`](docs/RUNTIME_ORGANIZATION.md).
Place new functions in their appropriate functional module, keep root hubs and
dispatchers thin, introduce nested directories when a subsystem develops
multiple distinct responsibilities, and use explicit `#[path = "<dir>/<child>.rs"]`
for every submodule inside files shared with `web/crates/renderer-core`.

**Browser artifact workflow:** `web/static/renderer-wasm/` is tracked in Git and
updated by `npm --prefix web run renderer:wasm`. `web/build/` is gitignored and
updated by `npm --prefix web run build` (which runs
`validate-renderer-bindings.mjs`). Never run/deploy a pre-existing `web/build/`
without rebuilding or validating it against `web/static/renderer-wasm/` and the
current `RendererSession` interface.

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

## Quota-Aware Agent Orchestration and Scheduled Resumption

When starting a new project, ask the owner whether quota-aware scheduled
resumption should be enabled and what refresh interval applies before creating
any scheduled job. Do not assume every model, account, or project shares the
same quota refresh schedule.

- **Intended interval:** **301 minutes** (5 hours and 1 minute = `18060`
  seconds), providing a 60-second safety buffer after an expected 5-hour quota
  refresh. Always compute timestamps in **UTC** to avoid midnight and DST drift.
- **Why `1 */5 * * *` is incorrect:** Standard 5-field cron evaluates hour and
  minute fields independently, producing 5-hour gaps during the day
  (`00:01`, `05:01`, `10:01`, `15:01`, `20:01`) and a **4-hour** gap across
  midnight (`20:01` → `00:01`).
- **Scheduler limitation & supported fallback:** In environments where every
  cron trigger invokes a full model turn, a `* * * * *` eligibility poll would
  consume model quota every minute instead of conserving it. Use **chained
  one-shot timers** (`DurationSeconds: 18060`) as the zero-waste exact-interval
  fallback when lightweight zero-quota scheduler-side guards are unavailable.
- **Successor timer lifecycle & safeguards:** Maintain **at most one** pending
  recovery timer while authorized work remains incomplete; one-shot timers do
  not automatically recur, so every wakeup must manage its own successor:
  1. Recover persisted project state and inspect actual repository/CI progress.
  2. If all authorized work is complete, cancel any remaining scheduled jobs
     and do **not** create a successor.
  3. Verify actual quota availability and the next refresh timestamp where
     supported — never assume quota has refreshed merely because a timer fired.
  4. If quota remains exhausted, schedule a single successor for the next
     eligible refresh plus a 60-second buffer (`DurationSeconds: 18060` fallback).
  5. If quota is available, establish the next recovery wakeup **before**
     launching substantial work so unexpected exhaustion cannot break the chain.
  6. Reconcile persisted timer IDs against actual scheduler state on every
     manual or scheduled resumption to prevent duplicate timers.
  7. Persist the successor timer ID and expected UTC wakeup timestamp
     immediately after scheduling. If scheduling fails, report the failure
     explicitly rather than assuming automatic resumption.
  8. Never use frequent model-turn polling to check quota availability.
- **Persistent state & resumption checks:** Track the last confirmed refresh
  timestamp (UTC), next eligible resumption timestamp (UTC), active project and
  phase, active implementation worker ID, last completed commit, outstanding
  tasks/validations, scheduled job ID, and completion status. On wakeup:
  1. If the project is complete, cancel all scheduled jobs and verify none remain.
  2. If an implementation worker is already active, do not spawn a duplicate.
  3. If current UTC time precedes the next eligible timestamp, exit immediately.
  4. Verify actual quota availability where supported before resuming.
  5. Inspect the repository, active workers, CI jobs, and persisted docs rather
     than relying solely on prior conversation context.
  6. Never reset the refresh timestamp solely because a polling wakeup ran.
- **Concurrency & worker hierarchy:** Keep one primary orchestrator, at most one
  active implementation worker modifying overlapping files, parallel read-only
  auditors/reviewers where appropriate, and one level of delegation by default.
  Avoid heavy parallel builds during quiet-host benchmarks.
- **Productive work between wakeups:** Scheduled resumption is a recovery
  mechanism, not a pause; continue implementing, reviewing, testing, and
  committing approved phases whenever sufficient quota remains.
- **Project gates & cleanup:** Never let scheduling override authoritative
  project gates (for Sono-VM, complete and validate Phases 1–4 in
  `docs/SONO_VM_ARCHITECTURE.md` before integrating Phase 5 experimental work).
  When all authorized work finishes, cancel all remaining schedules, confirm all
  workers have exited, preserve final commits/docs, and report completion.

## VM compatibility maintenance

For a new Sonolus release, follow "Updating compatibility for new Sonolus
releases" in `docs/REFERENCE_VM.md`.
