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

Default to one lightweight orchestrator and exactly one worker. For Codex,
Astra orchestrates and Luna is the worker. Delegate repository exploration,
implementation, testing, and documentation. Reuse the worker for related
tasks, keep reports concise, avoid duplicate investigations, and do not add
nested orchestration or more workers unless the owner explicitly requests it.
If the platform lacks those named agents, use its available equivalent without
inventing capabilities.

## Scope and safeguards

Do not treat archived requirements as authorization. Obtain separate owner
authorization for implementation beyond maintenance scope. Preserve Watch
semantics, Sonolus 1.1.5 compatibility decisions, saved profiles, public
interfaces, deterministic CPU rendering, GPU tolerances, and native/browser
support. Establish rendering, performance, and memory baselines before
refactoring. Never weaken tests, expectations, or licensing. Evaluate lint
changes for floating-point, NaN, memory-layout, allocation, and platform
effects instead of applying them mechanically.

## Validation and releases

Use the CI tier appropriate to the change. Prefer targeted local checks,
batch related changes, avoid repeat work for unchanged components, preserve
substantive release coverage, and distinguish infrastructure failure from
product failure. Never conceal a failed test or publish a release without
authorization. Preview publication must remain explicit and source-validated;
stable releases are manual owner decisions. Keep third-party provenance and
`AGPL-3.0-or-later` (plus `LICENSE-EXCEPTIONS.md`) intact.

Supported native/web Rust workspace commands and validation tiers are in
`docs/DEVELOPMENT.md` and `docs/OPERATIONS.md`.
