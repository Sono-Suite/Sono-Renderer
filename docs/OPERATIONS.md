# Operations

## Infrastructure on v1.0.3 and this branch

At the v1.0.3 baseline, `.github/workflows/ci.yml` ran the pinned resource
bundle, Windows/Linux native jobs, renderer WASM, and a two-OS browser
production matrix on each configured push/PR. `.github/workflows/release.yml`
ran on `v*` tags or manual dispatch, verified stable tags against `main` and
preview tags against `dev`, then built pinned resources, Linux, Windows,
WASM, and Node web artifacts before publishing. The refactor workflow adds
documentation/fast/integration/release qualification tiers, path classification,
per-branch concurrency, scoped checks, and reusable comprehensive release
qualification. Static configuration passed actionlint 1.7.12. Hosted
comprehensive CI run [50863718021](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50863718021)
completed successfully on source `882d650f7562878b4637bfb26d16fa5d741fba00`.
This confirms the hosted jobs for that source, not private-fixture local
release certification or release publication.

## Observed baseline timings

Recent GitHub Actions history on 2026-12-20 shows successful baseline
`Windows and Linux build validation` runs ranging about 11 to 29 minutes
(dev and main examples), and release workflow runs ranging about 16 to 27
minutes. The v1.0.3 release build run completed with failure after about 16
minutes despite the stable release being successfully published by the
preceding release process; inspect run `50691273987` for the failure context.
Runs `50690523851` and `50685557524` succeeded in about 19 and 10 minutes.
These are wall-clock durations, not summed runner minutes; matrices run in
parallel. Job-level timings are available through `gh run view <run-id>
--json jobs`. No new-tier savings have been measured yet. The expected saving
is the avoided full baseline fan-out for docs-only and ordinary scoped changes;
it should be reported only after comparing actual job-minute totals for
representative runs.

## Remote repository controls

Read-only branch metadata inspection reported `main`, `dev`, and `refactor`
with `protected=false`. No remote settings were changed. Branch protections,
required checks, environments, secrets, permissions, and default branch
settings therefore still require owner-managed configuration if desired.

## Branching

- `main`: validated stable production releases; no unvalidated agent changes.
- `dev`: integrated maintenance and prerelease staging.
- `refactor`: temporary workspace for the authorized documentation and CI
  reset; never an automatic release source.
- `fix/*`, `refactor/*`, and `feature/*`: scoped temporary work branches when
  explicitly justified. Release branches are temporary only when needed.

Preserve existing branch and tag history. Ordinary pushes do not publish
releases. Explicit version tags or documented manual release dispatch are
required. Preview tags must resolve to `dev`; stable tags must resolve to
`main`. Release qualification and all artifact jobs must use the exact
validated source commit. Existing releases and assets must never be replaced.
Remote protections, secrets, environments, permissions, and default branch
settings are owner-managed.

## CI validation tiers

1. **Documentation** checks local link structure without compiling native or
   browser applications.
2. **Fast development** checks formatting and relevant deterministic native
   unit or browser unit/type checks for ordinary source changes.
3. **Integration** checks affected native/browser platforms, shared core,
   resources, packaging smoke checks, and compatibility tests on `dev` and
   explicitly comprehensive events.
4. **Release qualification** preserves full Windows, Linux, WASM, browser
   production, presentation, audio/video, rendering, compatibility, and
   packaging validation for explicit release candidates and releases.

Workflow paths and shared imports determine affected scope. Unknown/shared
changes run conservatively. Required summary checks must handle skipped jobs
without branch-protection deadlock. CI concurrency cancels superseded ordinary
runs; release publication is not canceled by development pushes. Caches must
key platform, toolchain, dependency, source, and build inputs. Do not reuse
artifacts or results across incompatible commits or configurations.

## Publication and failure handling

Build/validation artifacts are traceable to source and configuration. Publish
only complete artifacts after qualification, with checksums/manifests and
correct version/platform identity. Infrastructure, cleanup, product, build,
packaging, and compatibility failures must be distinguished. Required tests
remain blocking. A cleanup exception is only a warning when independently
proven nonessential and unable to mask a failed test; do not broadly ignore
nonzero exits.

The known Windows Edge browser presentation test can pass before Node fails
removing a temporary directory with EPERM. This is test infrastructure debt;
the test implementation remains unchanged until the authorized harness work.
The recurring slow audio tests are listed in `MAINTENANCE.md`.

## Platform operations

Windows uses setup or portable archives; Linux uses the x86-64 archive and
`LINUX_DEPENDENCIES.txt`; browser production is a standalone Node distribution
with validated generated WASM. Use the release workflow and versioned release
notes for actual packaging procedures. Recover by retaining the previous
release, verifying checksums/manifests, and publishing a corrected version
only through the authorized release flow. Do not overwrite existing assets.

## Long-running agent session cadence

When starting a new project, ask the user for the next usage-limit refresh
time. For long-running tasks that span multiple usage windows, chain
one-shot wakeup schedules every **5 hours and 5 minutes** (`18300` seconds)
until the task is complete, and cancel all remaining schedules once done.
