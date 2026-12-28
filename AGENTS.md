# Agent guidance

Preserve the project disclosure and acknowledgements in the root `README.md`
verbatim during documentation edits. Do not edit the root `LICENSE`.

Sono-Renderer targets Sonolus 1.1.5 Watch behavior on Windows, Linux, and
browsers. Read [the campaign objective](docs/GOAL.md) first, then
[the continuation record](docs/CONTINUATION.md). The maintenance-only scope
after v1.0.3 is superseded by the v1.2.0 and v1.2.1 campaigns. Active
authoritative references are `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`,
`docs/CONFORMANCE.md`, `docs/USAGE.md`, `docs/OPERATIONS.md`, and
`docs/MAINTENANCE.md`. Historical records in `docs/archive/` are
non-authoritative; do not resume their goals.

## Orchestration

Haiku-first: subagents (Haiku) are the primary workers, with **at most 3 active**
at once and non-overlapping file ownership. The orchestrator reviews actual
changes, integrates and owns Git and release; it implements only when a worker
fails or cannot run, or delegation costs more than the fix.
During the four-phase VM campaign the limit is **5 active workers in total**:
the two extra slots are for VM work only, non-VM work never holds more than 3,
and the limit returns to 3 when the VM campaign concludes. Fill slots only with
independent, productive work, with clear file ownership and coordinated builds
and benchmarks. Extra workers do not change phase ordering. Reuse workers for
related follow-ups, keep reports concise, and do not stop running workers to get
under the limit. Avoid CPU-intensive parallel builds during quiet-host
benchmarks. For Codex, Astra orchestrates and Luna is the primary worker; other
platforms use their available equivalent.

## Scope and safeguards

Do not treat archived requirements as authorization. Implement the scope in
`docs/GOAL.md`; obtain owner authorization for anything listed there as
requiring approval or outside that scope. Preserve Watch
semantics, Sonolus 1.1.5 compatibility decisions, saved profiles, public
interfaces, deterministic CPU rendering, the GPU policy below, and native/browser
support. Preserve these four core engineering invariants:
1. Mathematical determinism: keep `libm = "=0.2.16"` pinned; no unsafe fast-math.
2. Exact Z1–Z4/index draw ordering.
3. Deterministic CPU rasterization is the reference. GPU output need not match it
   pixel for pixel; see the GPU policy below.
4. Standalone Node-only web builds without Rust or parent repository files.

Establish rendering, performance, and memory baselines before refactoring. Performance-sensitive architectural refactoring must preserve measured production performance and include controlled before/after benchmarks against an immutable pre-refactoring baseline (identical toolchain, compiler flags, dependencies, hardware, and inputs; isolated snapshots per intermediate milestone so later gains cannot mask earlier regressions; isolated subsystem measurements alongside end-to-end metrics; optimized builds, warmup runs, at least 5 measured repetitions on a quiet host, median/min/max/variability, reproducible pass/fail/inconclusive records, and regression investigation for any reproducible slowdown—especially >2–5%). Never weaken tests, expectations, or licensing. Evaluate lint
changes for floating-point, NaN, memory-layout, allocation, and platform
effects instead of applying them mechanically.

## GPU policy (permanent, owner 2026-12-27)

Hardware video encoding and decoding (NVIDIA; AMD and Intel experimental) is used by default whenever available. GPU output need not match CPU output pixel for pixel; speed is preferred; GPU tests only guard against catastrophic faults.

- NVENC and NVDEC are the default hardware paths. AMD (AMF, D3D11VA) and Intel (QSV,
  VAAPI) paths are experimental, on by default, and not tested on physical AMD or
  Intel hardware.
- Catastrophic faults are crashes, hangs, wrong frame size or count, corrupt or blank
  output, and lost audio sync. A small GPU/CPU colour or pixel difference is not a defect.
- CPU rendering stays deterministic. The pinned `libm`, draw order, Watch semantics and
  the Testing VM are unchanged by this policy.

## Default watermark size (permanent, owner 2026-12-28)

The default attribution watermark scales with the output: its size and margin are
pixels at a 1080 px short edge (`AttributionConfig::default` in `src/watermark.rs`
and the web defaults). When the owner asks for it bigger or smaller, change the
1080p base size and keep the scaling; do not return to a fixed pixel size.

## Delegated engineering decisions (permanent)

Within an authorized campaign scope, ordinary engineering decisions belong to the
agents. Do not ask the owner about implementation choices, correctness fixes,
internal architecture, worker file ownership or investigation of existing defects.
Choose a reasonable, evidence-supported option, test it and record the reason.
Where established default behaviour must be kept, first look for a design that
keeps it and still makes an explicit setting work.

Owner approval is required only for what `docs/GOAL.md` and this file name:
protected Testing VM semantics, publication and release boundaries, destructive
operations, scope changes, waivers, foreground input and the like. Do not invent
further approval steps. Record an item that does need the owner in the campaign
records and continue all independent work. Unavailable external evidence is not a
reason to stop: exhaust what can be done, then state the uncertainty and the
residual check precisely. Include this in worker briefs.

## Reference direction (permanent)

**The Testing VM is always the independent semantic reference. Production
implementations are never the reference for Testing VM semantics.** The
dependency is one-way: production conforms to the independently established
reference. This applies to every instruction, execution mode, supported Sonolus
version and current or future production backend, in all investigations,
regression tests, differential tests, compiler optimizations and version
upgrades. Include it in every VM worker brief.

- Establish Testing VM semantics from official application behavior, official
  specifications and appropriately classified supporting evidence. Where
  version-specific application behavior contradicts the specification, record
  the discrepancy and follow the application.
- Never derive an expected result from production output, and never change the
  Testing VM to remove a production conformance failure.
- Agreement between production backends does not establish correctness.
  Agreement between the Testing VM and production is not by itself independent
  verification.
- On a discrepancy, check both against independent evidence. Correct production
  where the established reference shows a defect. If independent evidence shows
  the Testing VM is wrong, follow the correction procedure; protected semantics
  need explicit owner authorization.
- Reference code and expected-value calculations must not use production
  execution helpers where sharing would compromise independence.
- The Testing VM puts correctness, clarity and traceability first. Production
  backends may be optimized aggressively while preserving established semantics.

## Production runtime and downstream sync

The desktop non-compiled Watch interpreter (`WatchVm::eval` in `src/runtime.rs`)
is the primary production implementation and the fallback for every other
production backend. It is not a semantic reference for the Testing VM (see
"Reference direction").
`web/crates/renderer-core/src/lib.rs` compiles `src/runtime.rs` (plus
`watch_block_policy.rs`, `watch_memory_address.rs`, `watch_numeric.rs`, and
`zip_member.rs`) directly from the repository root, so changes there must keep
`wasm32` compatibility clean.

When the owner asks to update desktop Sonolus Watch behavior, propagate and
verify the same semantic change across every downstream implementation:

1. Desktop non-compiled interpreter (`src/runtime.rs::eval`) — primary implementation and fallback.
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
stable releases are owner decisions. v1.2.0
publication is already authorized; v1.2.1 publication was authorized by the owner on
2026-12-27; v1.2.2 publication was authorized by the owner on
2026-12-28. Keep third-party provenance and
`AGPL-3.0-or-later` (plus `LICENSE-EXCEPTIONS.md`) intact.

Supported native/web Rust workspace commands and validation tiers are in
`docs/DEVELOPMENT.md` and `docs/OPERATIONS.md`. If any GitHub Actions task
has been running for more than 1 hour without a known cause, investigate why.

## Disclosure and published assets

Tracked files, commit messages, tags and release text never describe restricted
research methods, in wording or by implication; say "compatibility research" and
that records are kept in the local TestingSuite workspace. State this in worker
briefs. Published release assets are not modified or deleted without owner
authorization. The single standing exception is the historical release archive
remediation, with its limits, in `docs/GOAL.md`.

## Quota-Aware Agent Orchestration and Scheduled Resumption

Scheduled resumption is enabled for the current campaign; see
`docs/CONTINUATION.md`. Each agent platform manages only its own timers.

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

## Test artifacts and temporary directories (permanent)

Applies to isolated tests, exploratory runs, browser automation, benchmarks and
temporary build environments. Include it in every worker brief.

- Use a uniquely identified, isolated temporary directory per run, and track the
  files, directories and subprocesses it creates.
- Remove disposable artifacts after success, failure, cancellation or timeout,
  using RAII, `finally`, context managers or equivalents. Stop subprocesses and
  release file handles before removing directories.
- Detect abandoned directories from interrupted runs and remove them only once
  confirmed as test-owned and inactive.
- Retaining artifacts is an explicit option, disabled by default. On failure,
  prefer keeping the relevant diagnostics over the whole workspace.
- Do not duplicate large build caches, engine resources or media fixtures
  without need.
- Keep compact reports, regression evidence, benchmark results, certification
  records and explicitly retained diagnostics.
- Automatic cleanup never deletes owner files, original fixtures, golden
  references, private research records, active worker directories or shared
  build caches. In `TestingSuite/`, only explicitly designated test-owned
  temporary subdirectories may be removed.
- Record disk usage for unusually large test campaigns and investigate
  unexpected growth.

## VM compatibility maintenance

For a new Sonolus release, follow "Updating compatibility for new Sonolus
releases" in `docs/REFERENCE_VM.md`.

## Testing VM protection

The Testing VM puts correctness, independence, readability and stability ahead of
performance; do not optimize it for speed. An instruction independently verified
against a supported Sonolus version is protected reference behavior: do not change
it without explicit owner authorization, and never to match production or to make
a differential test pass. See "Testing VM protection" in `docs/REFERENCE_VM.md`.

Where the official specification and the established behavior of the
corresponding official release disagree, the Testing VM follows the application's
behavior for that version (see `docs/REFERENCE_VM.md`); changing protected
semantics still needs owner authorization.

## Production VM optimization

Testing VM protection does not restrict production optimization. Substantial
internal changes to production backends are authorized and encouraged within the
current campaign when profiling and reproducible benchmarks justify them:
dispatch, specialization and fusion; constant folding and redundant work; memory
layout and allocation; semantically safe SIMD and parallelism; compiled graph,
Sono-GCC and Watch-to-WASM JIT; caching, checkpoints and startup; native and
browser-specific paths. Earlier minimal-change limits apply to correctness fixes
only, not to measured performance work.

Architecture boundaries, floating-point requirements, draw order, compatibility
and experimental-mode isolation still apply. For each optimization: baseline,
identify the bottleneck, implement, run independent reference, differential and
integration tests, benchmark again under comparable conditions, and keep only
what both kinds of evidence support. Never weaken the Testing VM, expected
results or tolerances; existing authorized exceptions are not broadened. No new
VM instructions or unrelated features.
