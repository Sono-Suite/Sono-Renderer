# Sono-Renderer campaign objective

This is the single authoritative campaign objective (updated 2026-12-27).
Trackers, specifications and continuation records are subordinate to it. Where
older text disagrees, this document and the newest dated owner amendment win.

Sono-Renderer is a native desktop and browser renderer targeting Sonolus 1.1.5
Watch behavior on Windows, Linux and browsers, with generic engine and custom
resource support.

## Objective

1. Complete the v1.2.0 campaign, publish v1.2.0 and verify the published
   release and assets. Publication is already authorized.
2. That verification activates the v1.2.1 campaign automatically.
3. Implement every registered v1.2.1 requirement
   ([specification](POST_V1_2_0_SPECIFICATION.md),
   [tracker](POST_V1_2_0_TRACKER.md)), including the legacy subsystem audit and
   the external backend API, and prepare a verified release candidate.
4. **Stop there.** v1.2.1 stays unpublished until the owner authorizes it
   separately.

The earlier maintenance-only scope that began after v1.0.3 is superseded.
Maintenance mode resumes only after the v1.2.1 campaign.

## Active v1.2.0 workstreams

Scope and acceptance rows are in [the campaign tracker](CAMPAIGN_TRACKER.md).

- Documentation policy correction of tracked files and repository history
  (DOC-DISC-01).
- Comprehensive verification of every official instruction, including official
  specification research (VM-* and VM-BIN-* rows).
- Application audit and defect correction.
- Measured production performance optimization.
- Frontend parity, the experimental Svelte desktop, build information, CI,
  integration into `main` and release.

VM work runs in order: independent Testing VM verification and test
infrastructure restructuring, production correctness fixes, production
optimization, then the major visual regression audit (VM-SEQ rows). The order
is not a release gate. The Testing VM is the only semantic reference; no
production backend is.

VM and performance work is actively pursued before v1.2.0 is published:
instruction verification, achievable correctness fixes and meaningful measured
optimization. Successful packaging does not end it. Publication does not require
complete instruction verification or exhaustive optimization: the non-blocking
verification policy applies, limitations are documented, and unfinished
requirements carry into v1.2.1 with their priority and evidence.

"Non-blocking" means unavailable hardware, missing external evidence,
environment limits or impractical verification cannot delay the release
indefinitely. It never means dropping achievable work. No new release gates.

## Already authorized

Implementation, defect fixes, measured optimization, tests, documentation,
commits and pushes to `dev`, merge to `main`, replacing the unpublished `v1.2.0`
tag, dispatching the release (with `owner_certification_waiver` if Windows and
Linux certification cannot be completed, disclosed in the release notes), and
the documentation-policy correction of history, tags and release descriptions.

## Requires owner approval

- Publishing v1.2.1, or any release or tag other than v1.2.0.
- Changing protected (`independent`) Testing VM behavior.
- New VM instructions, removing instructions, or redesigning execution modes.
- Scope reductions, new waivers or exclusions, or changing the release target.
- Using the physical keyboard, mouse or foreground desktop.
- Modifying or deleting published release assets.
- Deploying to or modifying the production server.
- Editing the root `LICENSE`, or deleting genuine user resources or
  `TestingSuite/` content.

## Execution policy

Haiku workers do investigation, implementation, tests, profiling, parity and
documentation, with at most **three** active at once. The orchestrator reviews
actual changes, integrates, and owns Git and release; it implements only when a
worker fails or cannot run, or delegation costs more than the fix. Workers do
not certify their own results. Do not stop running workers to get under the
limit. Stop only programs you started, by id. Recovery and resumption are in
[CONTINUATION.md](CONTINUATION.md).

Preserve the invariants in [AGENTS.md](../AGENTS.md): pinned `libm`, draw order,
CPU/WebGPU differential parity, standalone web build, licensing and the README
disclosure and acknowledgements. Never weaken tests or tolerances. The
historical goal inventory is in [the archive index](archive/README.md).
