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
2. v1.2.1 is authorized for publication by the owner (2026-12-27). Its scope is the
   hardware-acceleration release recorded in [CONTINUATION.md](CONTINUATION.md).
3. The rest of the post-v1.2.0 roadmap ships as v1.3.0 or later
   ([specification](POST_V1_2_0_SPECIFICATION.md),
   [tracker](POST_V1_2_0_TRACKER.md)); each release needs its own owner authorization.
4. v1.2.1 is verified and published under that authorization. The owner
   authorized v1.2.2 on 2026-12-28 (FIX-14, FIX-15 and FIX-17 only). No other release is
   authorized.

**Release split (owner, 2026-12-27, amended the same day):** v1.2.1 is the
hardware-acceleration release. The rest of the post-v1.2.0 work ships as v1.3.0 (VM verification and
stabilisation), v1.4.0, v1.5.0, v1.6.0, v1.7.0 and v1.8.0, then maintenance. Contents:
[specification](POST_V1_2_0_SPECIFICATION.md).

**Owner amendment 2026-12-29:** the former v1.4.0 is split into v1.4.0 (foundation)
and v1.5.0 (reliable rendering). The former v1.5.0, v1.6.0 and v1.7.0 are now v1.6.0,
v1.7.0 and v1.8.0.

**Owner amendment 2026-12-28:** v1.3.0 is the stabilization release and includes the
watchdog requirements (WD rows). Nothing for v1.4.0 or later is implemented until v1.3.0
has been heavily tested in production; test v1.3.0 extensively before it is offered.

**Owner amendment 2026-12-28 (scope):** v1.3.0 contains fixes only, with their
verification and testing, including the watchdog requirements. Experimental
feature work (new features, and completing or accepting experimental features
such as the Svelte desktop, chart presentation, replay, the experimental VM
modes and NF-06) moves to v1.4.0 or later. Defects stay in v1.3.0, including
defects in experimental features; FIX-18 stays unfixed as already decided. The
moved items remain open: they are not waived or passed.

**Owner amendment 2026-12-28 (carried rows):** carried rows that would take the
most time may be deferred to v1.3.x patch releases; the easy ones are done for
v1.3.0. Deferred rows stay open: they are not waived, passed or removed, and the
v1.3.0 report lists them. Known defects and the watchdog requirements are not
"carried rows" for this purpose and stay in v1.3.0, except where a row here or in
the tracker records the owner's acceptance.

**Owner amendment 2026-12-28 (v1.3.0 release):** publishing v1.3.0 is authorized
without a further approval, once release validation passes and the in-scope
defects are fixed and checked; verify the published assets afterwards. This
replaces "stop at an unpublished release candidate" and the requirement to test
extensively before v1.3.0 is offered: regressions are fixed in v1.3.x patches.
Nothing for v1.4.0 or later is implemented until v1.3.0 has been heavily tested
in production.

**Owner amendment 2026-12-28 (FIX-16 and watchdog gaps):** FIX-16 (Sono-GCC
compile time; Sono-GCC is not enabled by default) and the remaining gaps in
WD-03, WD-04 and WD-05 move to v1.3.x patch releases. What the watchdogs already
do ships in v1.3.0. The moved work stays open, not waived or passed.

The earlier maintenance-only scope that began after v1.0.3 is superseded.
Maintenance mode resumes only after the post-v1.2.0 roadmap (v1.3.0 to v1.8.0).

**Owner amendment 2026-12-27 (current session goal):** finish and publish v1.2.0
only. Verification does not activate v1.2.1 automatically: record it as
deferred, cancel the recovery job and stop. v1.2.1 waits for a new owner
instruction. **Superseded:** the owner later authorized v1.2.1 publication (see
[CONTINUATION.md](CONTINUATION.md)).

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

The VM audit is exhaustive: every official function and their composition, not
only known discrepancies (VM-EX rows). The VM work includes a quantified per-backend comparison with established
Sonolus 1.1.5 behavior (NC rows), repeated after corrections and optimization.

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
requirements carry into v1.3.0 with their priority and evidence.

"Non-blocking" means unavailable hardware, missing external evidence,
environment limits or impractical verification cannot delay the release
indefinitely. It never means dropping achievable work. No new release gates.

## Already authorized

Implementation, defect fixes, measured optimization, tests, documentation,
commits and pushes to `dev`, merge to `main`, replacing the unpublished `v1.2.0`
tag (*historical: v1.2.0 was published 2026-12-27; see tracker*), dispatching the release (with `owner_certification_waiver` if Windows and
Linux certification cannot be completed, disclosed in the release notes), and
the documentation-policy correction of history, tags and release descriptions.

## Requires owner approval

- Publishing v1.3.0 or any later release, or any tag other than v1.2.0 and v1.2.1 (except the v1.3.x to v1.8.x patch releases authorized below).
- Patch releases after v1.2.1 are allowed without limit, but v1.2.2 and later numbers are only for fixes the owner asks for after their own regression testing of v1.2.0 and v1.2.1. No patch work starts without a new owner instruction. This limit applies to the v1.2.x line only (amended 2026-12-28, next item).
- Owner amendment 2026-12-28: each release line from v1.3.x to v1.8.x may have any number of patch releases, because bug fixing, optimization and similar work may need many. Publishing these patch releases is authorized in advance (owner, 2026-12-28): publish each once it passes the release validation, then verify the published assets. The first release of each line (v1.4.0 and so on) still needs owner authorization; v1.3.0 is authorized (see the amendment above).
- Changing protected (`independent`) Testing VM behavior.
- New VM instructions, removing instructions, or redesigning execution modes.
- Scope reductions, new waivers or exclusions, or changing the release target.
- Using the physical keyboard, mouse or foreground desktop.
- Modifying or deleting published release assets, except the historical release
  archive remediation below.
- Deploying to or modifying the production server.
- Editing the root `LICENSE`, or deleting genuine user resources or
  `TestingSuite/` content.

## Historical release archive remediation (authorized 2026-12-27)

The one exception to the rule on published assets. The owner authorizes
replacing affected historical release archives after orchestrator review and
verification, without further approval, only to remove or sanitize restricted
material:

- keep every original affected asset, checksum and manifest in the private
  backup;
- keep executables, libraries, engine resources, runtime behavior and unrelated
  archive contents byte for byte, and keep licences, attribution and third-party
  notices;
- update affected checksums and manifests consistently;
- verify extraction, contents, executable hashes, directory structure and
  published download integrity;
- preserve release versions and publication dates, trigger no duplicate release
  workflow, add a neutral packaging revision notice where appropriate and keep
  detailed records private;
- leave installers, standalone executables and unrelated assets unchanged.

Installer changes, executable replacement, unrelated asset changes and release
deletion each need separate explicit authorization.

## Documentation and disclosure policy (permanent)

Tracked files, commit messages, tags, release descriptions, release notices and
other public text never describe restricted research methods, in wording or by
implication. They may say "compatibility research" and that records are kept in
the local TestingSuite workspace. Detailed records stay private.

## Execution policy

Haiku workers do investigation, implementation, tests, profiling, parity and
documentation, with at most **three** active at once, except during the
four-phase VM campaign: **five** in total, the two extra slots for VM work only
and never more than three on non-VM work (authorized 2026-12-27). The limit
returns to three when the VM campaign concludes. The orchestrator reviews
actual changes, integrates, and owns Git and release; it implements only when a
worker fails or cannot run, or delegation costs more than the fix. Workers do
not certify their own results. Do not stop running workers to get under the
limit. Stop only programs you started, by id. Recovery and resumption are in
[CONTINUATION.md](CONTINUATION.md).

Preserve the invariants in [AGENTS.md](../AGENTS.md): pinned `libm`, draw order,
deterministic CPU output, standalone web build, licensing and the README
disclosure and acknowledgements. Never weaken tests or tolerances. Hardware video encoding and decoding (NVIDIA; AMD and Intel experimental) is used by default whenever available. GPU output need not match CPU output pixel for pixel; speed is preferred; GPU tests only guard against catastrophic faults. The
historical goal inventory is in [the archive index](archive/README.md).
