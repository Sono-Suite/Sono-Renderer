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
with `protected=false`. On 2026-12-28 `main` and `dev` still reported
`protected=false`, and `refactor` returned 404. No remote settings were changed. Branch protections,
required checks, environments, secrets, permissions, and default branch
settings therefore still require owner-managed configuration if desired.

## Branching

- `main`: validated stable production releases; no unvalidated agent changes.
- `dev`: integrated maintenance and prerelease staging.
- `refactor`: temporary workspace for the authorized documentation and CI
  reset; never an automatic release source. It no longer exists on `origin`
  (checked 2026-12-28).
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

Changed paths determine affected scope through `scripts/classify_change.py`
(see "CI trigger policy" below). Unknown/shared changes run conservatively.
Required summary checks (`validation-summary`) always report and handle skipped
jobs without branch-protection deadlock. Concurrency is per pull request for
PR runs and per commit for push, manual and release runs, so a push never
cancels another commit's run. Caches must key platform, toolchain, dependency,
source, and build inputs. Do not reuse artifacts or results across incompatible
commits or configurations.

## CI trigger policy

Implemented in `.github/workflows/ci.yml` (job `classify-change`) with the
classification table in `scripts/classify_change.py`. Regression tests run in
the `harness-validation` job (`scripts/test_classify_change.py`,
`scripts/test_check_doc_links.py`).

**Classification.** Every changed path is assigned one category; the most
expensive category present sets the tier:

| Category | Paths (first matching rule wins) | Effect |
|---|---|---|
| workflow | `.github/**`, `scripts/classify_change.py`, `scripts/test_classify_change.py`, `scripts/check_doc_links.py`, `scripts/test_check_doc_links.py` | Full CI, including integration |
| native+browser | `web/crates/renderer-core/**`, `web/crates/renderer-wasm/**` | Native and browser fast checks |
| browser | `web/**` (except `web/docs/**` Markdown), `web/docs/licenses/**` (copied into the browser build by `web/scripts/prepare-ffmpeg.mjs`) | Browser fast checks |
| native | Default for every other path: `src/`, `tests/`, `scripts/`, `assets/`, `ui-profiles/`, `artifacts/` (test fixtures), `Cargo.*`, `LICENSE*`, `ASSET_LICENSES.md`, `PROSEKA_FAITHFUL_ASSET_TERMS.md`, `docs/LINUX_DEPENDENCIES.txt` (copied by `build-linux.sh`), unknown extensions such as `.svg` | Native fast checks |
| light | `docs/CONFORMANCE.md` and `docs/TEST_COVERAGE.md` (read by scripts), `release-notes/**` (read by release only), and any deleted documentation file | Validation only; no compile |
| docs | `docs/**/*.md`, `docs/**/*.json`, `docs/**/*.csv` (no build or test reader), `web/docs/**/*.md`, `.agents/**/*.md`, `README.md`, `CONTRIBUTING.md`, `AGENTS.md` | Documentation link check only |

Source, dependency, build-script, runtime asset, fixture, workflow, and packaging
paths are never docs. Markdown, JSON, and text files are classified by what reads
them, not by extension. Re-audit this table when a new reader of a `docs/` file is
added (`grep` for the file name in `src/`, `tests/`, `scripts/`, `web/`).

**Range.** Push runs classify `github.event.before..github.sha` (every commit in
the push, not only the last). Pull request runs classify
`base.sha...head.sha`. Renames are reported as delete plus add, so a source file
moved into `docs/` is still implementation.

**Fail-open.** Any uncertainty selects full CI: a zero, missing, malformed,
unreachable, or force-pushed base; an empty change set; a git failure; a new
branch; and a documentation-only push whose base commit has no successful
`ci.yml` run.

**Chained validation.** A documentation-only push may use the lightweight tier
only when the commit it builds on has a successful `ci.yml` run (queried through
the Actions API for `head_sha`). Therefore a documentation commit after a failed,
cancelled, or still-running implementation run receives full CI. A documentation
commit after a validated commit is validated by its own lightweight run, which
keeps the chain intact. This does not depend on the commit message.

**Tiers by event.**

| Event | Classification | Integration jobs (native/browser platforms, WASM, packaging smoke) |
|---|---|---|
| `push` to `dev`/`main` or `pull_request` into `dev`/`main` | Range rules above | Run only for build-relevant changes (native, browser, or workflow) |
| `push` to `refactor`, `fix/**`, `refactor/**` or `feature/**` (other branches do not trigger `ci.yml`), `pull_request` into other branches | Range rules above | Run only for workflow changes |
| `push` on a new branch, unknown base | Full (fail-open) | Run |
| `workflow_dispatch` (manual full-CI override) | Full | Run |
| `workflow_call` from `release.yml` (`comprehensive: true`) | Full | Run |
| Release tags (`v*-preview.*`, etc.) and stable release dispatch | `release.yml` always calls full CI, then runs its own pinned-resource, package, and publication jobs | Run |

Documentation-only pushes never run native compilation, WASM builds, browser
suites, GPU or regression suites, or cross-platform packaging.

**Concurrency.** Pull request runs share one group per PR and cancel superseded
PR runs. Push, manual, and release runs are keyed by ref and commit, and never
cancel. A documentation-only push therefore cannot cancel an implementation run.
The trade-off is that rapid pushes each run to completion.

**Required checks.** `validation-summary` is required and runs with `if: always()`.
Skipped tiers are accepted; failed or cancelled applicable jobs fail the summary.
`docs-validation` runs for every classification.

**Manual full CI.** Use `workflow_dispatch` on `ci.yml` (any ref). Every manual
dispatch runs full CI; the `comprehensive` input is kept for compatibility.

**Documentation link check.** `scripts/check_doc_links.py` covers README, `docs/`,
and `web/docs/`, excluding `docs/archive/`. The archive is non-authoritative
history per `AGENTS.md`, and its links to files no longer in the repository were
not repaired. Dead links in active documentation are repaired or converted to
code references only when the target is absent from the repository.

**Limits.** The lightweight tier is not evidence that compiled code still builds.
Classification trusts git history reachable from the checkout; a rewritten
history that cannot be resolved falls back to full CI. Branch protection must
require `validation-summary` (not individual jobs) so skipped tiers do not block.

## CI adequacy record (CA-2-05 to CA-2-14, source read 2026-12-28)

Read of `.github/workflows/ci.yml` and `Cargo.toml` only. No workflow run was
inspected for this record, and no test was run for it. Job scope: `fast-check`
runs on non-integration branches; `windows-x86_64`, `linux-x86_64`,
`macos-build`, `browser-jit-parity` and the browser jobs run on integration
branches (`dev`, `main`) per their `if:` conditions.

| Area | Covered by | Not covered by CI (per the workflow text) |
| --- | --- | --- |
| Native CPU rendering (CA-2-05) | `cargo test --locked --lib` in `windows-x86_64` (`ci.yml:293`); `fast-check` runs the same lib command with a named skip list (`ci.yml:135-137`) | Linux runs the lib suite minus the skip list; the skipped tests are not run in that job |
| WGPU rendering (CA-2-06) | Lib tests run on hosted runners that have no GPU | No job has a GPU. `ci.yml` does not state whether GPU tests skip or run on a software adapter; the skip report (`ci.yml:296-306`) lists only what a test writes to `target/test-skips.log` |
| Experimental Svelte desktop (CA-2-09) | `cargo check --locked --features svelte-ui` on `linux-x86_64` (`ci.yml:339-340`) and `macos-build` (`ci.yml:396-397`) | `windows-x86_64` builds without the feature (`ci.yml:289`), and `fast-check` tests run without it (`Cargo.toml:9` defines the feature). No job starts the shell or a WebView |
| Packaging and artifact integrity (CA-2-13) | Linux tarball checksum, member list and headless smoke (`ci.yml:349-372`); Node-only web package build and smoke (`browser-renderer-production`) | `ci.yml` does not run `scripts/package-windows.ps1`; it runs in `release.yml`, which was not reviewed in this record |
| Regression and differential testing (CA-2-14) | Testing VM oracle and routing (`ci.yml:140`, `:295`); WASM JIT parity (`ci.yml:151-158`, `browser-jit-parity`); web `npm test` and `npm run check` (`ci.yml:149`) | No CPU-versus-GPU output comparison job. GPU output need not match CPU output (`AGENTS.md`, GPU policy), so this is a policy gap, not a defect |

Open decisions recorded here, not resolved: the adequacy of the GPU test
skip behaviour (CA-2-06) needs a CI log read; whether `release.yml` covers
Windows packaging integrity (CA-2-13) needs its own review. Lint scope
(CA-2-12) is recorded in the tracker.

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
