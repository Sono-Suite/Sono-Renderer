# Maintenance backlog and future test harness

This backlog records confirmed defects and concrete maintenance risks from the
v1.0.3 source. Items are not implementation authorization. Historical
conformance reports and artifacts remain retrievable using
`docs/archive/README.md`; do not count the ignored local archive or generated
diagnostic files as active documentation or product evidence. Preserve source
fixtures, user resources, signed/provenance files, manifests, and licensed
assets.

## Prioritized backlog

### P1 — Four-digit combo glow clipping (resolved in v1.2.0)

- **Status:** Resolved. `release-notes/v1.2.0.md` lists "Combo digits and their
  glow are no longer clipped", and the owner's combo glow check is recorded in
  the git history (commit `3d172f74`). The entry is kept as regression guidance.
- **Location/behavior:** custom gameplay HUD composition in
  `src/render_ui.rs` and profile-controlled geometry under `ui-profiles/`;
  glow can clip when a combo value reaches four digits.
- **Evidence:** owner-reported reproducible visual issue; inspect the
  corresponding HUD profile and renderer clipping bounds before work.
- **Scope/benefit:** adjust only the relevant glow geometry so four-digit
  values remain fully visible.
- **Risk:** changes to anchoring, scaling, clipping, or sprite ordering can
  affect other combo widths and desktop/browser parity.
- **Acceptance/validation:** before/after screenshots for 3-, 4-, and
  5-digit values on supported aspect ratios; CPU deterministic and GPU
  tolerance checks on native and browser renderer-core. Document intended
  visual difference.

### P1 — Windows browser temporary-directory cleanup failure (confirmed infrastructure defect)

- **Location:** `web/scripts/browser-check.mjs`, invoked by
  `renderer:browser-presentation-test` in `.github/workflows/ci.yml` and
  release qualification.
- **Behavior/evidence:** presentation archive validation and the browser test
  report PASS, then Node can fail removing an Edge temporary directory with
  `EPERM`, failing the process/job. This is cleanup infrastructure, not proof
  of product failure; a nonzero process still remains blocking until cleanup
  is classified safely.
- **Scope/benefit:** future harness rewrite should expose substantive test
  status separately from best-effort ephemeral cleanup.
- **Risk:** broad `continue-on-error` or ignoring all nonzero exits could hide
  real test failures. Current workflow intentionally keeps the test blocking.
- **Acceptance/validation:** injected browser assertion failure remains
  blocking; successful test with cleanup-only EPERM is separately reported as
  warning on ephemeral runner; no state leaks across runs.

### P1 — Four recurring slow audio tests (confirmed cost candidates)

The following exact Rust tests have recurring runs above 60 seconds:

- `looped_sfx_does_not_suppress_subsequent_oneshot_play_on_same_clip`
- `malformed_or_unsupported_present_clip_remains_fatal`
- `missing_and_empty_payload_clips_warn_once_and_valid_clip_still_mixes`
- `mixes_play_and_loop_requests_and_requires_declared_clip_binding`

They exercise audio event/clip and presentation bindings in Rust test modules
under `src/`. The fast tier excludes these named tests; full integration and
release qualification retain the complete suite. Their slowness is a
measurement target, not proof of redundancy or a defect.

- **Benefit:** reduce ordinary iteration latency while preserving full release
  coverage.
- **Risk:** targeted selection syntax or an overly broad exclusion could
  suppress unrelated cases.
- **Acceptance/validation:** report each test's duration independently,
  demonstrate the fast filter excludes only the four named cases, and run all
  four in the complete release suite.

### P2 — Separate external source and presentation permissions (confirmed legal constraints)

- **Locations:** root and embedded third-party asset terms, `ASSET_LICENSES.md`,
  `assets/presentation-source-manifest.json`, `web/static/presentation/`,
  `web/static/ASSET_LICENSES.md`, packaging/CI scripts, and
  `third_party/sono-overlay/` with its separate license and README.
- **Evidence:** baseline `ASSET_LICENSES.md` identifies the vendored source
  fixture as AGPL-3.0, test-only, and excluded from release packages. Its README
  pins the upstream v1.2.4 commit `7b71f95d0786e6ad55be4aa1fb98e51a02614f99`,
  credits Nexint, and identifies TootieJin and Nanashi in fork history.
  Separately, presentation manifests carry an asset-terms path and a
  maintainer-reported permission note. Build and smoke checks require those
  records.
- **Scope/benefit:** maintain Sono-Renderer as a general-purpose Sono-Suite
  renderer while preserving truthful technical provenance, source attribution,
  existing resource terms, and generic/custom resource support.
- **Risk:** changing or removing legal text, hashes, manifests, assets, or
  package checks could violate permissions or invalidate distributions.
- **Acceptance/validation:** preserve fixture attribution and separate
  resource terms. Any media replacement requires written rights
  review, new provenance/digest checks, package validation, and owner
  authorization.
### P2 — Byte-identical tracked files (confirmed, purpose varies)

- **Locations to compare:** `assets/`, `web/static/`, generated presentation
  archives, engine/skin bundles, and extracted `third_party/` inputs.
- **Evidence:** SHA-256 comparison of all tracked files in the current worktree
  found 54 duplicate-content groups, including the same skin archive at
  `assets/nse/skin archive` and
  `web/static/nse/skin archive`, repeated browser screenshots/videos
  under `artifacts/conformance/`, and paired platform probes. Identical bytes
  do not establish redundant storage: many are independent evidence captures
  or intentional distribution copies.
- **Scope/benefit:** hash exact candidates, identify every packaging/runtime
  consumer, then reduce only demonstrably redundant storage if separately
  authorized.
- **Risk:** apparent duplicates may differ in licensing, version, platform,
  manifest identity, or runtime path.
- **Acceptance/validation:** preserve licenses and provenance, compare SHA-256,
  test desktop/browser loading and release packages, and confirm no manifest
  references removed paths.

### P2 — Shared implementation mirrors (confirmed maintenance coupling)

- **Locations:** root Watch/render modules such as `src/watch.rs`,
  `src/watch_runtime.rs`, `src/formats.rs`, `src/particles.rs`,
  `src/render_ui.rs`, `src/skin_render_mode.rs`,
  `src/sono_overlay_scoring.rs`, `src/watch_diagnostics.rs`. The browser crate
  compiles most of them directly from the root (`web/crates/renderer-core/src/lib.rs`);
  only `formats.rs`, `particles.rs`, `render_ui.rs`, and `sono_overlay_scoring.rs`
  are mirrored under `web/crates/renderer-core/src/upstream/`.
- **Evidence:** `web/crates/renderer-core/UPSTREAM.md`, generation scripts,
  and renderer-core imports describe the shared/mirrored relationship.
- **Benefit:** reduce drift and make platform impact obvious.
- **Risk:** mechanical mirroring can break browser loading, filesystem
  assumptions, conditional compilation, or behavior parity.
- **Acceptance/validation:** inspect imports/generation scripts; validate both
  native and browser renderer-core for shared changes, and compare CPU outputs
  exactly; GPU outputs follow the GPU policy in AGENTS.md.

### P3 — Historical documentation archival candidates (retrieval-only)

The archive index maps 158 original document paths to the validated baseline
commit. Current local archive copies are ignored and disposable. Additional
tracked records under `artifacts/conformance/` are evidence inputs, not
documentation to purge. Older dated diagnostic reports may eventually be
archived from active metrics when their purpose is documented, but fixtures,
expected outputs, release validation records, manifests, and provenance inputs
must remain available. No evidence files were deleted in the reset.

### P3 — Official-client runtime verification blocker

Official-client instrumentation is unavailable to the project owner. This is
a verification limitation rather than a confirmed implementation defect.
Existing static specification/client evidence and internal regressions must
retain their accurately scoped claims. Revisit only if the owner obtains
instrumentation or an upstream update requires compatibility work.

## Future test harness architecture

The separately authorized rewrite should separate:

1. Fast deterministic unit tests.
2. Watch semantic conformance tests with sourced expected results.
3. Internal regression tests.
4. Engine and resource compatibility tests.
5. Native/browser parity tests.
6. Visual regression tests.
7. Audio and video integration tests.
8. Browser automation.
9. End-to-end rendering tests.
10. Performance benchmarks.
11. Packaging and distribution tests.

For each test, record expected-result provenance (pinned specification,
official-client observation, or internal regression), fixture requirements,
platforms, duration, and failure class. Current renderer output is not
automatically proof of Sonolus behavior. Prefer minimal synthetic fixtures
where valid, parameterized cases, deterministic isolation, bounded
subprocesses, explicit per-test timeouts, duration summaries, and appropriate
resource sharing. Evaluate `cargo-nextest` without introducing it until
dependency and behavior changes are authorized. Establish equivalent or
improved coverage before retiring old tests. Cleanup warnings may be
non-blocking only when a test's substantive outcome is independently known;
product/build/compatibility failures and timeouts remain blocking.

## Future refactoring safeguards

- Establish rendering, performance, and memory baselines first.
- Preserve Watch semantics, callback lifecycle, numerical behavior, public
  interfaces, saved profiles, configuration compatibility, and workflows.
- Preserve deterministic CPU output. Hardware video encoding and decoding (NVIDIA; AMD and Intel experimental) is used by default whenever available. GPU output need not match CPU output pixel for pixel; speed is preferred; GPU tests only guard against catastrophic faults. Document intended cosmetic differences.
- Preserve Sonolus 1.1.5 decisions and native/browser support.
- Never modify test expectations to fit a refactor.
- Make small reviewable commits and avoid needless dependencies/abstractions.
- Investigate performance and memory regressions.
- Evaluate lint suggestions for floating-point results, NaN behavior, memory
  layout, allocation, features, and platform-specific code.
- Do not suppress warnings to achieve a zero-warning count. Distinguish truly
  dead code from platform-, feature-, and test-specific code.

## Metrics exclusions

Do not count ignored `docs/archive/pre-v1.0.3-reset/` local copies as tracked
documentation. Generated build outputs and dated diagnostic captures are not
active documentation or current validation results. Preserve their bytes and
provenance where tracked; classify by purpose before considering any future
archival. This reset adds no ignore patterns for diagnostics or evidence.

The vendored AGPL-3.0 fixture is test-only; do not infer that it licenses maintained renderer modules or bundled media. Before reusing or redistributing additional fixture code, obtain a licensing review of the precise source and its relationship to the root `AGPL-3.0-or-later` code (see `LICENSE` and `LICENSE-EXCEPTIONS.md`). Do not infer compatibility from AI assistance, attribution, or successful builds. Preserve the fixture attribution and separate resource terms.
