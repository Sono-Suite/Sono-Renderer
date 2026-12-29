# v1.3.0 carried work: reconciliation of v1.2.0 open items (CF-01, CF-02)

## Recheck pass, 2026-12-28 (HEAD `d1d78ab5`; supersedes the counts below where they differ)

Scope: every tracker row in `CAMPAIGN_TRACKER.md` whose status is still unfinished, rechecked against code, docs and GitHub Actions (read-only `gh`). Family-level classes below are assigned from the ID family; OWNER and ENVIRONMENT statuses are class (e). Rows changed this pass: `CA-2-11`, `VM-9-11` and `CA-9-02` are now `VERIFIED` with run IDs; `CA-2-12`, `CA-1-13` have current evidence and stay unfinished.

**Counts (mechanical tally of unfinished status cells, 651 rows; 3 now verified, 648 open):**

| Class | Meaning | Rows |
| --- | --- | ---: |
| (a) done, verified now | Evidence checked this pass | 3 |
| (b) needs real code work | Implementation or test authoring | 308 |
| (c) host verification only | Runnable on this host (commands below) | 135 |
| (d) documentation only | Docs to write; not done in this pass | 135 |
| (e) owner, hardware or app | Owner GUI, release decision, other hardware | 70 |

Class counts are family-level, not per-criterion judgement. Rows still open but unchecked individually are listed under "Not assessed" below.

**(a) Verified this pass:** `CA-2-11` (`ci.yml:291`, `:371`; run `52347936540`, `0d270f6e`, `windows-x86_64` and `linux-x86_64` success); `VM-9-11` (`ci.yml:140`, `:295`, `:176-184`; runs `52347936540`, `52362675223`); `CA-9-02` (`v1.2.0` tag `83bae159`, ancestor of `HEAD`, 53 commits behind; release published 2026-12-27T21:39:47Z).

**(b) Top user-visible class (b) items, most visible first:**
1. Experimental Svelte desktop: the 404 is fixed in code (d9d0eebf); an owner retest in a real window is outstanding (tracker row 139). `captureFrame` is still unsupported. Files: `src/svelte_ui*.rs`.
2. Chart presentation produces no pixels in the browser or the Svelte shell (tracker row 195). Files: `src/` presentation path, `web/src/lib/renderer/`.
3. Replay touch overlay: wired in preview and export (f7fadb7f). Outstanding: a genuine replay file and an owner check (tracker rows 92, 194).
4. Desktop adapter: called by `DesktopRenderer.svelte` (`createDesktopRendererAdapter`); not run in a real WebView (`FP-4-05`, `FP-4-06`, tracker row 132).
5. Browser usability overhaul not started (`FP-3-01`, `CA-7-09`, `CA-3-73`). Files: `web/src/**`.
6. Settings schema and AppService adoption not implemented (`FP-5-02`, tracker row 199; `FP-5-01`). Files: `web/src/lib/renderer/settings-schema.ts`, `src/gui.rs`, `src/main.rs`.
7. Svelte desktop error handling not implemented (`FP-4-15`, `FP-4-20`). Files: `src/svelte_ui*.rs`.
8. Export robustness tests missing: offline WebM backpressure (row 197), browser temp-file cleanup (row 198, `CA-3-57`). Files: `web/src/**`, `web/tests/**`.

**Other (b) groups by file ownership:**
- Testing VM reference and tests (`tests/reference_vm/**`, `docs/VM_TEST_*`): `VM-TEST-02..11`, `VM-V-01..08`, `VM-REF-01`, `VM-INV` research. Protected semantic changes need owner approval.
- Production VM and runtime (`src/runtime*`, `src/sono_gcc*`, `web/crates/renderer-core/src/upstream/**`, `watch_wasm_jit.rs`): `VM-DISP-01..04`, `VM-PRO-02`, `VM-3`, `VM-4` (0 of 91 experimental instructions in the Testing VM), `VM-5`, `VM-6`, `VM-EX`. One worker, heavy Rust build.
- CI and scripts (`.github/workflows/ci.yml`, `scripts/check_*.py`): `CA-2-15` (macOS headless not covered), `CA-2-12` (`ci.yml` runs fmt only; clippy is in `release.yml:284`, so the lint decision is open), `VM-CI-03..05`, `VM-CI-08`, `CA-1-10`, `ART-01..06` (test-directory cleanup).
- Native desktop, export and watermark (`src/video_export*`, `src/watermark.rs`, `src/app_service.rs`, `src/gui*`): `WM-01..10`, AppService remainder (`:123`, `:131`), `CA-3` audit rows that need the native build.
- Audit and documentation ledgers: `FP-1`, `FP-7` and `CA-5` ledger rows are (d); `CA-3` and `CA-4` exploratory rows are (b) and need recorded seeds (`CA-4-13`).

**(c) Host checks this host can run (no owner, no foreground input):**
- Read the docs-only CI result: `gh run view 52369072864 --json jobs` (`411fb57e`, still in progress when checked) for `CA-1-13`.
- Re-run the CPU/WGPU NV12 MV check for `row 149` (waived colour delta; the local MV test fails and is not a pass). Use `cargo test --locked` filtered to the NV12 test name.
- Performance baselines (`VM-2`, `CA-7`, `VM-7`, `VM-8`): run `scripts/benchmark_*.ps1` alone on a quiet host with 5 repetitions and warm-up.
- `FIX-01` packaging: `SONO_RENDERER_GIT_COMMIT=<sha> pwsh scripts/package-windows.ps1`, then compare the recorded commit.
- Native Sono-GCC coverage (`VM-INV`); `CC-01..03` compile matrix via `python scripts/inventory_test_coverage.py`.
- Headless Edge MV export (`FP-6-08`) and matched browser comparison (`VR-02`) where Chromium or Edge is installed.

**(d) Documentation only (not done in this pass):** `CA-2` adequacy review (17 rows), `CA-6` per-target records, `FP-1` per-field matrix, `FP-7` records, `NC-01..09` summary, `DOC-DISC-01` wording audit, `CA-10` report, `XP-03`.

**(e) Owner, hardware or app:** owner GUI acceptance (`FP-4-08..12`, `FP-4-16..18`, `FP-6-01..07`, `FP-6-11..14`, `CA-3-60..61`, `CA-3-64`, `CA-3-66`, `CA-3-72`, `CA-10-05`, `CA-8-05`); AMD, Intel and physical macOS and Linux GPU runtimes (waived for v1.2.0 only); `VM-8-02` and `VM-8-19` (quiet host and Firefox); release and `main` merge (`CA-8`, `CA-9`, `PUB`, `VM-AC`); `AUD-004` reference.

**Not assessed in this pass:**
- Per-criterion checks for the roughly 560 open rows in families `CA-3`, `VM-2`..`VM-10`, `FP-1`, `FP-2`, `FP-3`, `FP-5`, `NC`, `WM`, `VM-BIN`, `VM-EX`. Classes are family-level.
- `CA-2-19`: CI on current `HEAD` is not finished (run `52369072864` in progress). Green results cited here are from earlier commits.
- `OPEN_CRITERIA.md`, `CONTINUATION.md` and `POST_V1_2_0_TRACKER.md` were not re-read in this pass.


**Status date:** 2026-12-28. **Repository state read:** `dev` at `2241005d`, clean working tree at the start of the reconciliation.
**Task:** [POST_V1_2_0_TRACKER.md](POST_V1_2_0_TRACKER.md) rows CF-01 and CF-02. This file only records the reconciliation. It does not pass any criterion, does not change any status in the other trackers, and does not start release work.

Sources reconciled: [CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md) (status column and evidence column), [OPEN_CRITERIA.md](OPEN_CRITERIA.md) (2026-12-27 snapshot of 702 open criteria, which carries no status of its own), [CONTINUATION.md](CONTINUATION.md) (suspended work, backend defects, waivers, and accepted items), and [POST_V1_2_0_TRACKER.md](POST_V1_2_0_TRACKER.md) (CF rows and the packaging defect). Owner rules are in [GOAL.md](GOAL.md) and [AGENTS.md](../AGENTS.md).

## Method and classification rules

- **Universe:** 800 IDs (all 702 IDs in OPEN_CRITERIA, plus 98 tracker-only IDs such as WM, VR, ARC, NC, VM-EX, VM-BIN, VM-INV, ART, OV, XP and DOC), and 42 ID-less named rows from the campaign tracker, CONTINUATION and the POST tracker. Every OPEN_CRITERIA ID maps to a tracker row, so each has a status.
- **Mapping from tracker status to class:**
  - `OWNER_EXCLUDED` → permanent exclusion.
  - `OWNER_WAIVED` → version-specific waiver (CF-06: v1.2.0 waivers do not extend to v1.2.1).
  - `OWNER_VERIFICATION_REQUIRED`, `OWNER_DEFERRED`, `ENVIRONMENT_UNVERIFIED` → unavailable verification evidence, but only where the remaining check needs the owner, a missing app or hardware, or a foreground desktop. Checks that this host can run are unfinished.
  - `NOT_YET_IMPLEMENTED`, `PARTIALLY_VERIFIED`, `Implemented but not verified`, `In progress`, `PARTIAL`, `KNOWN_LIMITATION` → unfinished implementation. `PARTIALLY_VERIFIED` counts as unfinished because the unmet verification can be done in code, tests or docs.
  - `VERIFIED`, `DONE`, `NOT_APPLICABLE`, `SUPERSEDED` → done, not carried.
  - `STANDING_CONSTRAINT` → a rule, not a work item. Listed for completeness only.
  - Explicit owner acceptance → explicitly accepted limitation. Only CF-05 and the CONTINUATION accepted list qualify.
- **Overrides (documented per item):** CA-6-07 is `KNOWN_LIMITATION` but the hardware (AMF, QSV, VA-API) is not on this host, so it is unavailable. FP-4-13 is `KNOWN_LIMITATION` with text "until implemented", so it is unfinished (CF-01 says publication does not turn unfinished work into an accepted limitation). FP-6-09 is `ENVIRONMENT_UNVERIFIED`, but a variable-speed export can run on this NVIDIA host through the CLI, so it is unfinished.
- **Stale rows:** an item is "done, record stale" when the repository or CI config now contains the evidence that its row says is missing. I checked each with a file read, a check command, or `git` (listed in the stale table).
- **Not checked here:** whether CI runs pass on `dev` (no CI result was read), and any result that needs an owner or hardware. The doable-now list does not depend on those.

## Summary

| Class | IDs (ID rows) | Named rows | Notes |
| --- | ---: | ---: | --- |
| Permanent exclusion | 0 | 2 | Supernova Editor (`CAMPAIGN_TRACKER.md:94`), native Android APK (`:151`) |
| Explicitly accepted limitation | 0 | 1 | AP audio starts early at non-default ending length (CF-05; CONTINUATION accepted list) |
| Version-specific waiver | 4 | 5 | Hardware and colour waivers in v1.2.0 only. The named rows are the same waivers as the ID rows CA-6-03 to CA-6-06, plus the v1.2.0 `owner_certification_waiver` (5 distinct waivers, 9 rows) |
| Unavailable verification evidence | 36 | 15 | Owner-run GUI, WebView, browser-by-owner, and physical hardware checks |
| Unfinished implementation | 612 | 18 | Includes the verification that this host can run now |
| Done, record stale | 7 | 1 | Evidence in the tree or CI config; the tracker rows were not updated |
| Done, not carried (verified or superseded) | 44 | 0 | Not listed again |
| Standing constraint (not an item) | 97 | 0 | Rules that apply to every release |

ID-row total: 0 + 0 + 4 + 36 + 612 + 7 + 44 + 97 = **800**. Named rows: 2 + 1 + 5 + 15 + 18 + 1 = **42**.

## 1. Permanent exclusion

| Item | Description | Evidence | Next step / needs |
| --- | --- | --- | --- |
| Supernova Editor | Excluded from scope by the owner | `docs/CAMPAIGN_TRACKER.md:94` (`OWNER_EXCLUDED`); CONTINUATION "owner-excluded" | None. Keep excluded. |
| Native Android APK | Excluded from roadmap by the owner; mobile browser support stays | `docs/CAMPAIGN_TRACKER.md:151` (`OWNER_EXCLUDED`) | None. |

## 2. Explicitly accepted limitation

| Item | Description | Evidence | Notes |
| --- | --- | --- | --- |
| CF-05 (AP audio early) | AP audio starts early at non-default ending length, about 6 ms | `docs/POST_V1_2_0_TRACKER.md:90`; CONTINUATION "Waived, excluded or accepted" | Replacing the time stretcher needs owner authorization. Only the limitation is accepted; the fix is not. |

## 3. Version-specific waiver (v1.2.0 only)

| Item | Description | Evidence | Notes |
| --- | --- | --- | --- |
| CA-6-03 to CA-6-06 = tracker rows 146, 147, 148 | Physical macOS Metal, Linux desktop GPU, AMD and Intel GPU runtimes | `docs/CAMPAIGN_TRACKER.md:146-148` (`OWNER_WAIVED`); CI for macOS and Linux builds is green (run IDs in row 146) | Not extended to v1.2.1 (CF-06). The waiver does not cover the build checks. |
| Tracker row 149 | NV12/RGBA colour difference: WGPU +1 LSB, CPU swscale -2 LSB | `docs/CAMPAIGN_TRACKER.md:149`; CONTINUATION "1-step NV12/MV pixel difference (threshold unchanged; the CPU/WGPU MV test fails locally)" | A locally failing test is not a pass. Re-run on this NVIDIA host (no owner needed). Changing the threshold would weaken a test, which needs owner approval. |
| `owner_certification_waiver` (v1.2.0 release) | Windows 10 of 10 and Linux 9 of 10 certification at the release commit | CONTINUATION "v1.2.0 published" section | Release-time waiver only. Do not reuse it for v1.2.1 or later. |

## 4. Unavailable verification evidence

Each item needs the owner (interactive acceptance on their desktop), an app or browser this host lacks, or a physical device this host lacks. None can be done by an agent without foreground input, which is forbidden.

| Family | IDs | Count | Description | Evidence | Needs |
| --- | --- | ---: | --- | --- | --- |
| CA-10 | CA-10-05 | 1 | Actual GUI verification results | `CAMPAIGN_TRACKER.md` (`OWNER_VERIFICATION_REQUIRED`, guide A) | Owner |
| CA-3 | CA-3-33, CA-3-57, CA-3-60 to CA-3-61, CA-3-64, CA-3-66, CA-3-72 | 7 | Preview audio sync, browser temp cleanup (injected-failure tests only), cold startup, restart, failed initialisation, frontend switching, first-time user flow | Tracker rows (owner-run; guide A, B, K) | Owner (CA-3-57 can add a non-GUI test) |
| CA-6 | CA-6-07 | 1 | Hardware-specific encoding and decoding (AMF, QSV, VA-API) | Tracker (`KNOWN_LIMITATION`: "NVENC verified; AMF/QSV/VA-API not available") | Hardware not present on this host |
| CA-8 | CA-8-05 | 1 | Owner verification of final integration | Tracker (`OWNER_VERIFICATION_REQUIRED`) | Owner |
| FP-3 | FP-3-11, FP-3-17 | 2 | Owner-run browser usability checks | Tracker (`OWNER_VERIFICATION_REQUIRED`; guide B, K) | Owner |
| FP-4 | FP-4-05, FP-4-06, FP-4-14 | 3 | Native WebView execution (compiled only) | Tracker (`ENVIRONMENT_UNVERIFIED`: "not run in a WebView") | Needs a launched desktop window. Not done without owner present. |
| FP-4 | FP-4-08 to FP-4-12, FP-4-16 to FP-4-18 | 8 | Owner steps in guide A3 (steps 4–9) | Tracker (`OWNER_VERIFICATION_REQUIRED`) | Owner |
| FP-6 | FP-6-01 to FP-6-07, FP-6-11 to FP-6-14 | 11 | Owner verification of the export and presentation flows | Tracker (`OWNER_VERIFICATION_REQUIRED`) | Owner |
| VM-8 | VM-8-02, VM-8-19 | 2 | Quiet-host measurement owned by the owner; Chromium/Edge and Firefox browser measurements | Tracker (`OWNER_VERIFICATION_REQUIRED`; guide B, C, H) | Owner; Firefox needs to be installed |

Named rows (ID-less), from the campaign tracker and CONTINUATION:

| Row | Description | Status and line | Needs |
| --- | --- | --- | --- |
| Intro over frozen first gameplay frame | Interactive acceptance | `OWNER_DEFERRED`, `CAMPAIGN_TRACKER.md:81` | Owner |
| AP ending over frozen final frame | Interactive acceptance | `OWNER_DEFERRED`, `:82` | Owner |
| Experimental Replay Touch Visualization | Live replay acceptance | `OWNER_DEFERRED`, `:92` | Owner |
| Faithful Sono-Overlay animation lifecycle | Interactive acceptance | `OWNER_DEFERRED`, `:96` | Owner |
| Experimental 4:3 rendering | Interactive acceptance | `OWNER_DEFERRED`, `:97` | Owner |
| Ultra-experimental arbitrary resolution | Interactive acceptance | `OWNER_DEFERRED`, `:98` | Owner |
| Persistent experimental Svelte toggle | Restart acceptance | `OWNER_DEFERRED`, `:133` | Owner |
| Settings Experiments tab | GUI acceptance | `OWNER_VERIFICATION_REQUIRED`, `:136` | Owner |
| Settings GUI and runtime acceptance | GUI acceptance | `OWNER_VERIFICATION_REQUIRED`, `:138` | Owner |
| Packaged startup and file-picker round-trip | Only one level pick run; the remainder needs the GUI | `PARTIALLY_VERIFIED`, `:1134` | Owner or a GUI session |
| WebView resize correction | Compiled; not run in a fresh window | `ENVIRONMENT_UNVERIFIED`, `:1135` | GUI session |
| Chart load, preview, playback, audio, settings, export, cancel, replay | Owner run | `OWNER_VERIFICATION_REQUIRED`, `:1136` | Owner |
| AUD-004 (WP-4) | Kept open until the owner supplies a reference | `:1385` | Owner reference |
| WP-11 owner verification | Guide items A–K | `:1392` | Owner |
| Headless GUI Part II: live native window automation | Deferred by the v1.2.0 boundary (Node harness covers the rest) | Verified row `:110` with deferred remainder | Foreground window automation not allowed for agents |

## 5. Unfinished implementation

These are grouped by family. Each family row lists the IDs (ranges from the tracker), the next concrete step, and what it needs. Stale or superseded rows are not listed here (section 6).

| Family | IDs | Count | Description and evidence | Next step | Needs |
| --- | --- | ---: | --- | --- | --- |
| ART | ART-01 to ART-06 | 6 | Test-artifact hygiene; performance-store test directories still accumulate (ART-03) | Add cleanup for the performance-store directories with cleanup-on-failure tests | Doable now (Windows) |
| CA-1 | CA-1-04; CA-1-08 to CA-1-10; CA-1-13 | 5 | CI review with `gh`; CA-1-13 classifier not yet observed on GitHub Actions | After a push to `dev` (already authorised), read runs with `gh run list` and record results | Doable now (push is authorised; no owner step) |
| CA-2 | CA-2-01 to CA-2-10; CA-2-13 to CA-2-14; CA-2-16; CA-2-18 | 14 | Workflow adequacy reviews (adequacy review pending on most rows) | Write the adequacy review against `.github/workflows/ci.yml`; record gaps | Doable now |
| CA-3 | CA-3-01 to CA-3-32; CA-3-34 to CA-3-56; CA-3-58 to CA-3-59; CA-3-62 to CA-3-63; CA-3-65; CA-3-67 to CA-3-71; CA-3-73 to CA-3-84; CA-3-86 | 78 | Application-wide investigative audit; 28 rows are `NOT_YET_IMPLEMENTED` (for example CA-3-03, CA-3-10, CA-3-24, CA-3-30 to CA-3-32, CA-3-45, CA-3-52) | Work row by row. Run CLI, headless and web checks on this host (NVIDIA). Record GUI-only rows as owner items. | Mostly doable now; GUI rows need owner |
| CA-4 | CA-4-01 to CA-4-13 | 13 | Exploratory and adversarial testing; CA-4-13 requires recording seeds | Add scripted adversarial CLI and headless cases with recorded seeds | Doable now |
| CA-5 | CA-5-02 to CA-5-09; CA-5-21 | 9 | Defect ledger (`docs/APPLICATION_AUDIT.md`), prioritisation | Fill the ledger rows and their severity; fix confirmed items with regression tests | Doable now |
| CA-6 | CA-6-01; CA-6-08 to CA-6-15 | 9 | Per-target records for unavailable hardware (what exists, fallback, recommended steps) | Complete per-target records in `docs/COMPATIBILITY_MATRIX.md` and guide E | Doable now (docs) |
| CA-7 | CA-7-01 to CA-7-11 | 11 | Performance preservation; CA-7-02: no confirmed optimisation recorded | Establish baselines (VM-2 and native), then measure | Doable now; needs a quiet host for timing |
| CA-8 | CA-8-01 to CA-8-04; CA-8-06 to CA-8-10; CA-8-12; CA-8-14 | 11 | Final integration: `dev` CI, merge to `main`, working-tree check (CA-8-09: tree clean at 2026-12-28 start, re-check at the end) | Gated; close last | Owner for merge to `main` and release |
| CA-9 | CA-9-02 to CA-9-03 | 2 | Release readiness report | Gated | Owner (release decision) |
| CC | CC-01 to CC-03 | 3 | Compilation coverage matrix and profile-driven gaps | Build the matrix from `scripts/inventory_test_coverage.py`; profile representative charts | Doable now (NVIDIA host, quiet) |
| DOC | DOC-DISC-01 | 1 | Disclosure policy applied to tracked files and history (in progress) | Audit tracked files for restricted wording and correct text; use "compatibility research" | Doable now; policy correction already authorised |
| FP-1 | FP-1-01 to FP-1-05; FP-1-07 to FP-1-15 | 14 | Feature-by-feature parity matrix (`docs/RENDERER_UI_FEATURE_PARITY.md`) | Complete the matrix rows (availability, defaults, persistence, evidence) | Doable now (docs) |
| FP-2 | FP-2-01 to FP-2-26; FP-2-28 | 27 | Bidirectional feature parity (web and native) | Implement the missing features, starting with web gaps; add tests; leave GUI-only checks to the owner | Doable now for code and tests |
| FP-3 | FP-3-01 to FP-3-10; FP-3-12 to FP-3-16 | 15 | Browser usability overhaul | Implement and test with the Node harness; run a headless browser where installed | Doable now (headless Chromium if installed) |
| FP-4 | FP-4-01; FP-4-03 to FP-4-04; FP-4-07; FP-4-13; FP-4-15; FP-4-19 to FP-4-20; FP-4-22 | 9 | Svelte desktop: replay and presentation not in the shell (FP-4-13, `KNOWN_LIMITATION` "until implemented"); directory picker not run (FP-4-07); NOT_YET rows (FP-4-15, FP-4-20) | Implement replay and presentation in the shell (code); unit-test IPC; owner runs the window | Code: doable now. Window checks: owner |
| FP-5 | FP-5-01 to FP-5-07; FP-5-09 | 8 | Shared contracts and settings schema adoption across frontends | Adopt the shared settings schema on each frontend; test | Doable now |
| FP-6 | FP-6-08; FP-6-09; FP-6-10; FP-6-15 | 4 | Browser MV export not run (FP-6-08); variable-speed export not exercised (FP-6-09, moved from unavailable); FP-6-10 and FP-6-15 not yet | Run the CLI variable-speed export on this NVIDIA host; run the browser MV export where a browser is installed | Doable now (CLI) |
| FP-7 | FP-7-04 to FP-7-08 | 5 | Campaign organisation and acceptance records (FP-7-05 and FP-7-08 not yet) | Write the records in the trackers | Doable now (docs) |
| FP-8 | FP-8-05 | 1 | Gate: opens only when FP-2 to FP-6 close | Close last | Gated |
| NC | NC-01 to NC-09 | 9 | Quantified per-backend comparison against established Sonolus 1.1.5 behaviour (baseline only so far) | Produce per-backend counts (agreement, divergence, documented, fallback) from the matrix; fallback is never direct coverage | Doable now |
| PUB | PUB-01 to PUB-05; PUB-08 to PUB-11 | 9 | Publication pipeline and asset verification (PUB-06 and PUB-07 are stale, see section 6) | Nothing to do before the v1.3.0 release is authorised | Owner (release) |
| VM-1 | VM-1-03 to VM-1-20; VM-1-22 to VM-1-23 | 20 | Testing VM completeness and audit. Wiki not fetched for VM-1-03 and VM-1-20. VM-1-06, -07, -17, -23 not yet. | Fetch the official wiki pages with the web-fetch agent and record per-function verdicts; expand instruction tests | Doable now (web research); protected semantic changes need owner |
| VM-10 | VM-10-01 to VM-10-35 | 35 | VM performance report (most rows: "report not written") | Write the report from the existing matrix and the VM-2 baselines | Doable now once VM-2 is measured |
| VM-2 | VM-2-01 to VM-2-63 | 63 | VM performance baselines: none measured (quiet host, five repetitions, warm-up, median, min, max) | Measure on this host with no other load; record in `docs/PERFORMANCE_LEDGER.md` | Doable now on a quiet host; Firefox rows need Firefox installed |
| VM-3 | VM-3-01 to VM-3-19 | 19 | Production VM semantic audit (families) | Audit family by family, using the Testing VM as the only reference | Doable now |
| VM-4 | VM-4-01 to VM-4-27; VM-4-29 to VM-4-31 | 30 | Experimental Sono-VM: 0 of 91 experimental instructions in the Testing VM | Add independent reference cases, then production conformance, starting with the most used. Removing an instruction needs owner. | Doable now (large) |
| VM-5 | VM-5-01 to VM-5-19 | 19 | Differential and adversarial testing; failing seeds recorded (VM-5-14) | Extend the differential tests (`src/runtime/tests/differential_parity.rs`) and record seeds | Doable now |
| VM-6 | VM-6-02 to VM-6-27 | 26 | Defect correction and performance preservation. Per-defect record and benchmark pending (VM-6-02 to -11); rows -12 to -27 not started | Correct confirmed production defects with reference-backed regression tests; record each with benchmark evidence | Doable now; protected Testing VM semantic changes need owner |
| VM-7 | VM-7-01 to VM-7-03; VM-7-05 to VM-7-11; VM-7-13 to VM-7-19; VM-7-24 | 18 | Performance regression acceptance gate | Build the gate after VM-2 baselines exist | Doable now on a quiet host |
| VM-8 | VM-8-01; VM-8-04 to VM-8-05; VM-8-07 to VM-8-15; VM-8-17 to VM-8-18; VM-8-22 to VM-8-23 | 16 | Benchmark methodology and reproducibility | Write the method and run the pass/fail/inconclusive records | Doable now on a quiet host |
| VM-9 | VM-9-01 to VM-9-10; VM-9-12; VM-9-14 to VM-9-15 | 13 | Continuous VM performance regression infrastructure (VM-9-11 is stale, see section 6) | Add timing-free regression checks; keep timing as local evidence | Doable now |
| VM-AC | VM-AC-01 to VM-AC-06; VM-AC-08 to VM-AC-12 | 11 | Final acceptance criteria for the VM campaign; VM-AC-10 needs CI on the final commit | Gated; close after the VM work | Gated |
| VM-BIN | VM-BIN-01 to VM-BIN-10; VM-BIN-13 | 11 | Official instruction verification from official specifications | Research with the web-fetch agent; record verdicts with source classes | Doable now (web research); changes to protected behaviour need owner |
| VM-CI | VM-CI-03 to VM-CI-05; VM-CI-08 | 4 | VM-CI-04: independent semantic review by a Sonnet worker not yet recorded | Run the independent review and record it | Doable now |
| VM-DISP | VM-DISP-01 to VM-DISP-04 | 4 | Dispositions for B1 to B8 findings; production corrections (Clamp, Rem/Mod drafts waited for this phase) | Correct production where the reference shows a defect; leave protected Testing VM semantics unchanged | Doable now; protected semantic changes need owner |
| VM-EX | VM-EX-01 to VM-EX-07 | 7 | Experimental instruction investigation | Investigate usefulness, correctness and cost of each experimental instruction | Doable now |
| VM-INV | VM-INV-01 to VM-INV-03 | 3 | Official inventory: Testing VM run for all 191; compiled graph and JIT routing read from source; native Sono-GCC not run | Run the native Sono-GCC coverage on this host | Doable now |
| VM-PRO | VM-PRO-02 | 1 | Candidate production defect on one fast path (lifecycle stage undocumented) | Confirm against the reference, then fix in production | Doable now |
| VM-REF | VM-REF-01 | 1 | Testing VM expectations derived from or shared with production (for example non-finite `Random` bounds, duplicated numeric helpers) | Establish each expectation independently or stop asserting it | Doable now |
| VM-SEQ | VM-SEQ-01 to VM-SEQ-04 | 4 | Phase order; VM-SEQ-04 browser comparison carried to the next release | Continue phase 1 research, then the browser comparison | Doable now (browser comparison needs a browser) |
| VM-TEST | VM-TEST-02 to VM-TEST-11; VM-TEST-13 | 11 | Test infrastructure restructuring. VM-TEST-13: the oracle split is done (commit `4e0af4ec`); ownership documentation still open | Finish the ownership document; complete the open test rows | Doable now |
| VM-V | VM-V-01 to VM-V-08 | 8 | Specification target verification per backend; precedence runtime tests | Add per-backend runtime checks; record spec version in the matrix | Doable now |
| VR | VR-02 | 1 | Matched browser comparison (native CPU and GPU compared on 11 charts; no browser comparison) | Run matched frames in Chromium if installed | Doable now (Chromium); Firefox needs owner |
| WM | WM-01 to WM-10 | 10 | Watermark audit (static audit only; encoder tag unchecked; WM-09, WM-10) | Check the encoder tag and export metadata with a test; document | Doable now |
| XP | XP-03 | 1 | Official compatibility priority over experimental work | Follow the phase order; no separate deliverable | Doable now (process) |

Named unfinished rows:

| Row | Description | Status and evidence | Next step | Needs |
| --- | --- | --- | --- | --- |
| Baseline formatting and targeted regression checks | Format check passes now (stale part, section 6); targeted suites per increment remain | `CAMPAIGN_TRACKER.md:72` | Run the targeted suites | Doable now |
| Combo sprite glow artifacts (reopened) | Fixed in code; visual verification pending | `:93` | Compare matched renders on NVIDIA | Doable now |
| Automated API contract tests (desktop adapter) | Desktop adapter tests not complete | `:111` | Add the adapter contract tests | Doable now |
| Standardised API production adoption | Desktop front-end not yet on the standard API | `:132` | Adopt the standard API on the desktop front end | Doable now |
| Svelte desktop shell feature parity | Owner retest returned 404 on the live frontend (confirmed defect) | `:139` | Reproduce the 404 with the built binary and a local HTTP request, then fix | Doable now; owner retests |
| Full extended and release-acceptance tier on `dev` | Not started; depends on open items | `:145` | Gated | Gated |
| Svelte desktop (reopened) | Implemented, not verified | `:193` | Add tests | Doable now |
| Replay touches (reopened) | In progress | `:194` | Finish and test | Doable now |
| Chart presentation, intro/AP, 4:3, auto aspect (reopened) | Browser and Svelte produce no presentation pixels | `:195` | Fix the pixel path; test with NVIDIA export | Doable now |
| Browser seeking | Checkpoint seeking; no recorded browser run | `:196` | Record a browser run | Doable now (Chromium if installed) |
| Offline WebM export backpressure | Implemented, not verified | `:197` | Add tests | Doable now |
| Browser-check temp cleanup | Implemented; injected-failure tests only | `:198` | Add cleanup tests | Doable now |
| Settings schema adoption, AppService migration | Not implemented | `:199` | Implement and test | Doable now |
| Replay visualisation, presentation, watermark, preview audio in the shell | `KNOWN_LIMITATION` until implemented | `:1137` | Implement in code; owner verifies interactively | Code: doable now |
| Build information (WP-13) | Web tests and later CI pass; partly verified | `:1394` | Complete the verification | Doable now |
| AppService migration remainder (`gui.rs`, `main.rs`) | Verified boundary; internal migration deferred | `:123` and `:131` | Continue the migration | Doable now (Rust build is heavy; run alone) |
| Settings cross-frontend dynamic adoption | Verified boundary; broader adoption deferred | `:137` | Adopt the shared settings across frontends | Doable now |

## 6. Done, record stale

Each row below has evidence that the tracker row does not yet record. Rows were not updated; this is the list to apply later.

| ID or row | Tracker says | Evidence now | Remaining |
| --- | --- | --- | --- |
| CA-2-12 (formatting) | "fmt check currently fails in tests/reference_vm*" | `cargo fmt --all -- --check` exits 0 at `2241005d` (2026-12-28); `.github/workflows/ci.yml:134` and `:337` run it | None for formatting |
| CA-2-11 (headless protocol coverage) | "CI jobs added, not yet observed" | `.github/workflows/ci.yml:290` (Windows) and `:370` (Linux) run `scripts/test_headless_protocol.py` | Observe the CI result (VM-AC-10 style) |
| CA-2-15 (workflow coverage gaps) | "no headless protocol job identified" | Same jobs as CA-2-11 at `ci.yml:290` and `:370` | Observe the CI result |
| VM-9-11 (VM tests in CI) | "ci.yml has no reference_vm reference" | `.github/workflows/ci.yml:140` and `:294` run `cargo test --test reference_vm_oracle`; `:172-177` run the reference-direction check; `:182-184` run the VM matrix and report checks | Observe the CI result |
| FIX-01 (v1.2.0 packaging commit defect; POST tracker row FIX-01) | Packaging must prefer `SONO_RENDERER_GIT_COMMIT` over `GITHUB_SHA` | `scripts/package-windows.ps1:59`, `scripts/build-linux.sh:45`, `scripts/build-macos.sh:137` prefer `SONO_RENDERER_GIT_COMMIT` | Packaging run not performed (no packaging run recorded) |
| PUB-06, PUB-07 | Rows say the v1.2.0 tag is unpublished and must be replaced | `CAMPAIGN_TRACKER.md:701-702` already note the v1.2.0 release was published 2026-12-27 | Superseded; no action in this release |
| CA-9-06 | Post-v1.2.0 campaign blocked until publication | `CAMPAIGN_TRACKER.md:665` note: superseded 2026-12-28 | Superseded |

Also noted, not reclassified:

- **VM-INV-05** (`VERIFIED locally; CI run pending`): `.github/workflows/ci.yml:182-184` runs `check_vm_matrix.py` and the report check. Only the CI result is missing.
- **VM-TEST-13** is kept in unfinished (section 5) because the ownership document is still open, but the oracle split itself is done (`tests/reference_vm/oracle_*.rs`; commit `4e0af4ec`).
- **CA-8-09** (clean working tree) was true at the start of this reconciliation (`git status --short` empty), but the row is gated on completing all v1.2.0 work, so it stays in the final gate.

## 7. Standing constraints (not items)

97 IDs (for example ARC-04, OV-01 to OV-04, XP-01 to XP-02, VM-REF-02, WM-11) state rules that apply to every release (licensing, disclosure, reference direction, the owner's approval list). They are not work to complete and are not counted as carried work.

## 8. Doable-now work, by non-overlapping file ownership

Work items are ordered by dependency. Owners do not share files. At most three non-VM workers and five total during the VM campaign (AGENTS.md). Benchmarks run alone on a quiet host with no parallel builds.

1. **Owner A, Testing VM reference tests and docs (VM work).** Files: `tests/reference_vm/**`, `tests/reference_vm_oracle.rs`, `tests/vm_matrix_routing.rs`, `docs/VM_TEST_*.md`, `docs/VM_CONFORMANCE_AUDIT.md`, `docs/REFERENCE_VM.md`. Items: VM-REF-01, VM-TEST-02 to VM-TEST-11 and VM-TEST-13, VM-INV-01 to VM-INV-03, VM-V-01 to VM-V-08, VM-1 audit rows, VM-BIN research rows. No protected semantic change; any change needs owner.
2. **Owner B, CI and workflow review (non-VM).** Files: `.github/workflows/ci.yml`, `scripts/check_*.py`, `scripts/test_headless_protocol.py`. Items: CA-1-04, CA-1-08 to CA-1-10, CA-1-13, CA-2 rows (adequacy review), VM-CI-03 to VM-CI-05 and VM-CI-08, VM-AC-10 (after a push to `dev`, which is already authorised).
3. **Owner D, web frontend (non-VM).** Files: `web/src/**`, `web/tests/**`. Items: FP-2 (web side), FP-3, FP-5 (shared settings schema), WP-13 build information, VR-02 (browser comparison), FP-6-08 (browser MV export). No runtime change, so no WASM rebuild; if the runtime changes, run `npm --prefix web run renderer:wasm` alone.
4. **Owner C, production VM and runtime (VM work; after A).** Files: `src/runtime*`, `src/runtime/tests/**`, `src/sono_gcc*`, `web/crates/renderer-core/src/upstream/**` and `watch_wasm_jit.rs` (mirrored and downstream, per AGENTS.md). Items: VM-DISP-01 to VM-DISP-04, VM-PRO-02, VM-3, VM-4, VM-5, VM-6, VM-EX. One worker: these touch the heavy Rust build.
5. **Owner E, native desktop, export and watermark (non-VM).** Files: `src/svelte_ui*`, `src/gui*`, `src/video_export*`, `src/watermark.rs`, `src/app_service.rs`, `src/main.rs`. Items: FP-4 (code rows), FP-6-09 (CLI variable-speed export on NVIDIA), FP-6-10, FP-6-15, WM-01 to WM-10, AppService remainder (`:123`, `:131`), Svelte 404 (`:139`), CA-3 audit rows that need the native build.
6. **Owner G, audit and documentation ledgers (non-VM).** Files: `docs/APPLICATION_AUDIT.md`, `docs/RENDERER_UI_FEATURE_PARITY.md`, `docs/COMPATIBILITY_MATRIX.md`, `docs/TESTING_STRATEGY.md`, `docs/TEST_COVERAGE.md`. Items: FP-1, FP-7, CA-5, CA-6 per-target records, DOC-DISC-01, NC-01 to NC-09 summary.
7. **Owner F, benchmarks and performance (VM work; last).** Files: `scripts/benchmark_*`, `docs/PERFORMANCE.md`, `docs/PERFORMANCE_LEDGER.md`, `docs/VM_TEST_REPORT.md`, `docs/vm-test-report.json`. Items: VM-2, VM-7, VM-8 (except VM-8-02 and VM-8-19), VM-9, VM-10, CA-7, CC-01 to CC-03. Runs on a quiet host, alone, after owners C and E have landed their changes.
8. **Orchestrator (tracker docs only).** Files: `docs/CAMPAIGN_TRACKER.md`, `docs/OPEN_CRITERIA.md`, `docs/CONTINUATION.md`, `docs/POST_V1_2_0_TRACKER.md`. Apply the section 6 stale corrections and this file's classes. Not a worker task.

**Owner decisions needed (not doable by agents):** owner interactive acceptance (section 4), owner-supplied AUD-004 reference, any protected Testing VM semantic change (VM-DISP, VM-BIN, VM-EX), removing an instruction or redesigning a mode, changing the NV12 threshold (a test tolerance), replacing the time stretcher (CF-05), merge to `main` and release decisions (CA-8, CA-9, CA-10, PUB), and any hardware not on this host (AMD, Intel, macOS, Linux GPU).

## 9. Checks run for this file

- `python scripts/check_doc_links.py .`: run on this file after writing (see the summary).
- `python scripts/check_reference_direction.py`: run on this file after writing (see the summary).
- `cargo fmt --all -- --check`: exit 0 (no build; used as evidence for CA-2-12).
- No build, test run, keyboard, mouse or foreground input was used. No `git` command changed the tree.

## Unfinished-row classification for v1.3.0, 2026-12-28

Scope: the ID rows of `CAMPAIGN_TRACKER.md` whose status is still unfinished, classified under the 2026-12-28 scope amendment in `GOAL.md` (v1.3.0 = fixes, verification and testing; experimental feature work moves to v1.4.0 or later and stays open, not waived or passed; defects stay in v1.3.0, including in experimental features). No tracker status was changed and nothing was marked done.

**Counts.** The tracker parse found 800 ID rows, 652 with unfinished status cells. Four of them (`CA-6-03` to `CA-6-06`) are `OWNER_WAIVED` for v1.2.0 and are excluded, so **648 rows are classified** (this matches the 648 open count in the reconciliation above). Named rows without IDs (about 18, listed in section 5) are not counted here; see action 4 and 5 below for the defect-type ones.

| Class | Meaning | Rows |
| --- | --- | ---: |
| F | v1.3.0 defect fix (correction plus regression test) | 21 |
| V | v1.3.0 verification or testing, runnable on this host | 372 |
| D | v1.3.0 documentation or record | 102 |
| O | Needs owner, GUI, hardware or release decision | 48 |
| M | Moved to v1.4.0 or later (experimental feature or new feature work) | 105 |
| | Total classified | 648 |

**Method and basis.** Rows were judged by their text and status cell. Read individually: all `FP-*`, all `CA-2`..`CA-10` rows, `VM-3`, `VM-4`, `VM-5`, `VM-6`, `VM-DISP`, `VM-EX`, `VM-PRO`, `WM`. Assigned by family or ID range without individual reading: `VM-1`, `VM-2`, `VM-7`..`VM-10`, `VM-AC`, `VM-BIN`, `VM-CI`, `VM-INV`, `VM-SEQ`, `VM-TEST`, `VM-V`, `NC`, `PUB`, `ART`, `CC`, `DOC-DISC-01`, `VR-02`, `XP-03`. Family-level assignments are a first pass and should be confirmed when each row is worked. `VM-2` contains Firefox rows (need Firefox installed); they are classed V here and would move to O if Firefox is absent.

**Rules applied.** Defect correction is F even inside experimental areas (for example `FP-4-19`, whose evidence says the saved toggle is ignored at `src/main.rs:1322`). Rows that complete, adopt or extend an experimental or new feature are M (for example Svelte shell replay, presentation, the experimental VM modes `VM-4`, `VM-EX`, and browser usability overhaul `FP-3`). Performance optimisation (`VM-6-12` to `VM-6-27`, `CA-7-02`) is not a fix and is M. Protected Testing VM semantic changes still need owner approval even where a row is F.

### Row IDs per class (compact ranges)

**F (21):** FP-3-12; FP-4-03..04, FP-4-06, FP-4-19; FP-5-07; CA-1-10; CA-3-84; CA-5-05..06, CA-5-21; CA-8-02, CA-8-14; VM-6-06; WM-02..04; VM-REF-01; VM-PRO-02; ART-03; VM-DISP-03

**V (372):** FP-2-05..15, FP-2-18..21, FP-2-23..26; FP-3-02; FP-5-09; FP-6-08, FP-6-15; FP-7-08; CA-1-04, CA-1-08..09, CA-1-13; CA-2-01, CA-2-15..16; CA-3-01..19, CA-3-22..32, CA-3-34, CA-3-36..59, CA-3-62..63, CA-3-65, CA-3-67..71, CA-3-75..83, CA-3-86; CA-4-01..13; CA-5-04, CA-5-07..08; CA-6-01; CA-7-01, CA-7-03, CA-7-06; CA-8-04, CA-8-06..07, CA-8-09; CA-10-06; VM-1-03..20, VM-1-22..23; VM-2-01..63; VM-3-01..19; VM-5-01, VM-5-03..19; VM-6-02..05, VM-6-07..11; VM-7-01..03, VM-7-05..11, VM-7-13..19, VM-7-24; VM-8-01, VM-8-04..05, VM-8-07..15, VM-8-17..18, VM-8-22..23; VM-9-01..10, VM-9-12, VM-9-14..15; VM-CI-03..05, VM-CI-08; VM-AC-01..06, VM-AC-08..12; VM-V-01..08; WM-01, WM-06, WM-08..10; VM-BIN-01..10, VM-BIN-13; VR-02; CC-01..03; VM-SEQ-01..04; VM-TEST-02..11; VM-INV-01..03; ART-01..02, ART-04..06; VM-DISP-01..02

**D (102):** FP-1-01..05, FP-1-07..15; FP-2-28; FP-7-04; CA-2-02..10, CA-2-12..14, CA-2-18; CA-5-02..03, CA-5-09; CA-6-08..15; CA-7-11; CA-8-01, CA-8-03, CA-8-08; CA-10-01..04, CA-10-07..11, CA-10-14; VM-10-01..35; DOC-DISC-01; VM-TEST-13; NC-01..09; VM-DISP-04; XP-03

**O (48):** FP-3-11, FP-3-17; FP-4-07..12, FP-4-16..18, FP-4-22; FP-6-01..07, FP-6-12, FP-6-14; CA-3-33, CA-3-60..61, CA-3-64, CA-3-66, CA-3-72; CA-6-07; CA-8-05, CA-8-10, CA-8-12; CA-9-03; CA-10-05, CA-10-12..13; PUB-01..11; VM-8-02, VM-8-19

**M (105):** FP-2-01..04, FP-2-16..17, FP-2-22; FP-3-01, FP-3-03..10, FP-3-13..16; FP-4-01, FP-4-05, FP-4-13..15, FP-4-20; FP-5-01..06; FP-6-11, FP-6-13; FP-7-05..07; FP-8-05; CA-3-20..21, CA-3-35, CA-3-73..74; CA-7-02, CA-7-04..05, CA-7-07..10; VM-4-01..27, VM-4-29..31; VM-5-02; VM-6-12..27; WM-07; VM-EX-01..07

### Prioritised next actions for v1.3.0 (most user-visible first)

1. **Svelte desktop saved toggle and 404.** (Correction: the ignored toggle is deliberate under `FP-4-20`, which keeps activation disabled until the Svelte desktop works; it is not to be "fixed". Only the 404 owner retest remains.) Fix `FP-4-19` (saved frontend toggle ignored in `launch_preferred_ui`, `src/main.rs:1322`) and tracker row 139 (404 on the live frontend; `src/svelte_ui*.rs`). Reproduce with the built binary and a local HTTP request, add a unit test, then the owner retests in a window (`FP-4-08`..`FP-4-12` stay with the owner).
2. **Svelte shell drops custom watermark text and mode.** Fix `WM-03` and the parity gaps in `WM-02` and `WM-04`: `web/src/lib/renderer/` and `src/watermark.rs`. Add a case to `web/tests/watermark-runtime.test.ts` (`npm --prefix web test`).
3. **Settings silently ignored.** Fix `FP-5-07`: trace each frontend setting to the runtime call (`src/gui.rs`, `web/src/lib/renderer/settings-schema.ts`), and add a test that fails when a setting does not reach the runtime. `FP-5-09` (Node-only build and headless protocol) is verified by `scripts/test_headless_protocol.py` in CI.
4. **Chart presentation produces no pixels** (named tracker row 195; defect, so it stays in v1.3.0). Fix the presentation pixel path in `src/` and `web/src/lib/renderer/`; the feature completion (`FP-2-16`, `CA-3-20`) moves to v1.4.0.
5. **Offline WebM export backpressure and browser temp cleanup** (named rows 197 and 198; `CA-3-57`). Add non-GUI tests under `web/tests/**` with injected failures, and fix any leak found.
6. **Controls that look available but are not** (`CA-3-84` fix; `FP-3-12` duplicate or nonfunctional controls). Audit `web/src/**` controls, disable or explain unsupported ones, and add tests (`npm --prefix web test`).
7. **Defect ledger for confirmed items** (`CA-5-05`, `CA-5-06`, `CA-5-21`). Record each confirmed defect in `docs/APPLICATION_AUDIT.md` with severity; fix crashes, wrong rendering, data loss and silent failures first, each with a regression test.
8. **Production VM discrepancies.** Confirm `VM-PRO-02` (read-only block write difference) against the Testing VM and fix production in `src/runtime*`; close `VM-DISP-03` the same way. Never change Testing VM semantics to match production; protected changes need owner approval. Run `cargo test --locked --test reference_vm_oracle` alone.
9. **Test expectations derived from production** (`VM-REF-01`). Replace shared or production-derived expectations in `tests/reference_vm/**` with independently derived values, and record each one.
10. **Smallest correction with regression coverage** (`VM-6-06`). Apply after action 8 for the defect found, with the benchmark record required by `VM-6-05` and `VM-6-10`.
11. **Test-artifact cleanup** (`ART-03`). Remove performance-store test directories on success, failure and cancellation; add a test for cleanup on failure.
12. **CI failures** (`CA-1-10`, `CA-8-14`). Read results with `gh run list --branch dev` and `gh run view <id> --log-failed`, fix any failure, and re-run only the affected job. Observe the `CA-1-13` docs-only run result as well.
13. **CLI and browser export checks** (`FP-6-08` MV export, `CA-7-06` browser checkpoint seeking, `VR-02`). Run the MV export through the CLI, and the browser seek and matched-frame checks in Chromium where it is installed (Firefox rows need the owner).
14. **Cross-frontend equivalence** (`FP-6-15`). Extend the existing CLI comparison (byte-identical CPU frames on Horizon) to egui, Svelte and browser output for the same start time, and record the result.
15. **Application audit sweep** (`CA-3-01..19`, `CA-3-22..32`, `CA-3-36..59`, `CA-3-62..71`, `CA-3-75..83`). Run CLI and headless checks on this NVIDIA host and record each result in `docs/APPLICATION_AUDIT.md`; leave `CA-3-33`, `CA-3-60..61`, `CA-3-64`, `CA-3-66`, `CA-3-72` to the owner.
16. **Scripted adversarial cases** (`CA-4-01..13`, `VM-5-14`). Add bounded randomized CLI and headless cases that log seeds and failing configurations, so each failure can be reproduced. Extend `src/runtime/tests/differential_parity.rs` for `VM-5`.
17. **Production VM semantic audit** (`VM-3-01..19`). Audit the strict interpreter, Watch-to-WASM JIT and Sono-GCC against the Testing VM as the only reference, family by family; record each comparison in the VM conformance audit doc.
18. **Official specification verification** (`VM-BIN-01..10`, `VM-BIN-13`, `VM-1-03..20`, `VM-V-01..08`). Use the web-fetch agent for official pages and record per-function verdicts with source classes in `docs/VM_CONFORMANCE_AUDIT.md` and `docs/REFERENCE_VM.md`.
19. **Performance baselines and gate** (`VM-2-01..63`, `VM-7`, `VM-8`, `VM-9`). On a quiet host, run `scripts/benchmark_*.ps1` alone with 5 repetitions and a warm-up, and record median, min, max and variability in `docs/PERFORMANCE_LEDGER.md`. Do not run this while builds are running.
20. **Documentation and records** (`CA-2-02..14`, `CA-2-18`, `FP-1-01..15`, `CA-6-08..15`, `NC-01..09`, `DOC-DISC-01`, `VM-10-01..35`, `VM-TEST-13`). Write the adequacy review against `.github/workflows/ci.yml`, the parity matrix in `docs/RENDERER_UI_FEATURE_PARITY.md`, per-target records in `docs/COMPATIBILITY_MATRIX.md`, and the disclosure wording audit. Use "compatibility research" wording throughout.

**Owner items (O, 48 rows) to raise, not to do:** owner GUI acceptance (`FP-4-07..12`, `FP-4-16..18`, `FP-4-22`, `FP-6-01..07`, `FP-6-12`, `FP-6-14`, `CA-3-33`, `CA-3-60..61`, `CA-3-64`, `CA-3-66`, `CA-3-72`, `FP-3-11`, `FP-3-17`); hardware not on this host (`CA-6-07`); quiet host and Firefox (`VM-8-02`, `VM-8-19`); release and `main` decisions (`CA-8-05`, `CA-8-10`, `CA-8-12`, `CA-9-03`, `CA-10-05`, `CA-10-12..13`, `PUB-01..11`).

**Moved to v1.4.0 or later (M, 105 rows), kept open:** Svelte shell completion (`FP-4-01`, `FP-4-05`, `FP-4-13..15`, `FP-4-20`), replay and presentation feature work (`FP-2-16..17`, `CA-3-20..21`, `CA-3-35`, `FP-6-11`), experimental VM modes and instructions (`VM-4-*`, `VM-EX-*`, `VM-5-02`, `FP-2-22`, `FP-6-13`), browser usability overhaul (`FP-3-01`, `FP-3-03..10`, `FP-3-13..16`, `CA-3-73..74`), parity and settings adoption (`FP-2-01..04`, `FP-5-01..06`, `FP-7-05..07`, `FP-8-05`, `WM-07`), and optimisation (`VM-6-12..27`, `CA-7-02`, `CA-7-04..05`, `CA-7-07..10`).

**Not covered by this classification:** the watchdog (WD) rows, which the 2026-12-28 amendment places in v1.3.0, are in `POST_V1_2_0_TRACKER.md`, not in `CAMPAIGN_TRACKER.md`; they need their own pass. Named unfinished rows other than those cited above (for example rows 92, 93, 132, 139, 194, 195, 196, 197, 198, 199) are not separately classified.

**Checks run for this section:** `python scripts/check_doc_links.py .` and `python scripts/check_reference_direction.py` (both passed: 45 active Markdown files checked, exit 0; reference-direction check 0 findings). No build, test run, git command, keyboard, mouse or foreground input was used. No tracker status was changed.

## Carried-row pass, 2026-12-28 (v1.3.0 easy-row pass; HEAD `0c198ff3`)

Scope: class D (102 rows) and the cheap class V rows, per the owner's carried-rows amendment in `GOAL.md`. Rules: a row is `VERIFIED` only when its whole criterion has evidence; otherwise `PARTIALLY_VERIFIED` with the gap stated. No GUI, hardware or foreground input; no build, benchmark or full test run; read-only `gh`.

**Rows closed to `VERIFIED` in this pass: 0.** No class D row was fully evidenced. The candidates checked were blocked by a gap the tracker itself names: CA-6-08..14 need CI on `HEAD`, and the cited run (`52351137946`) is `success` on `4221c9f9`, not `0c198ff3`. CA-6-15's JSON counterpart holds only the GPU vendor and platform fields, not the per-target steps or known-incompatibility fields. VM-INV-02 has two functions whose official pages return 404 (no alternate official source recorded).

**Rows whose evidence was refreshed, still `PARTIALLY_VERIFIED`: 10.** CA-6-08..15 (run currency, and the JSON gap for CA-6-15) and CA-1-09 (today's read-only `gh` results: run `52412516170` in progress on `a4fa4998`; run `52409001753` on `df1e6fe5` failed with only `macos-build` cancelled). `docs/COMPATIBILITY_MATRIX.md` carries the same CI-currency note.

**Deferred to v1.3.x patch releases (open, not waived or passed): all 102 class D rows.** The class D rows need substantive authoring or depend on work not done yet:

| Reason | Rows |
| --- | --- |
| Implementation re-audit and per-field matrix (long document work) | FP-1-01..05, FP-1-07..15 (14) |
| Worker-slot and parity records | FP-2-28, FP-7-04 (2) |
| CI adequacy reviews (per-platform review of `ci.yml`, plus lint and packaging decisions) | CA-2-02..10, CA-2-12..14, CA-2-18 (13) |
| Per-step ledger for every audit entry | CA-5-02, CA-5-03, CA-5-09 (3) |
| Per-target records waiting on CI at `HEAD` | CA-6-08..15 (8) |
| Documentation reconciliation and final-accuracy checks (after the v1.3.0 work is done) | CA-7-11, CA-8-01, CA-8-03, CA-8-08 (4) |
| Consolidated report (depends on completed work; CA-10-01..03 and CA-10-07 not started) | CA-10-01..04, CA-10-07..11, CA-10-14 (10) |
| VM performance report and per-instruction fields; the report rows (VM-10-13, VM-10-16..32) need quiet-host benchmarks | VM-10-01..35 (35; VM-10-36 is already VERIFIED and not counted) |
| Disclosure implied-meaning review of prose and release assets | DOC-DISC-01 (1) |
| Shared-helper consolidation (duplication kept deliberately for independence) | VM-TEST-13 (1) |
| Baseline repeat after corrections (NC-09 needs the corrections first) | NC-01..09 (9) |
| Register carry-forward under CF-01; policy row | VM-DISP-04, XP-03 (2) |

Note on the classification: the D class is not purely documentation. VM-10-13 and VM-10-16..32 need benchmark data, and NC-09 needs later corrections. These are deferred for that reason, not for the wording alone.

**V rows not closed in this pass (all remain open):** `CA-1-13` (docs-only run `52369072864` succeeded with native jobs running; the skip is not shown for docs-only pushes, so the row stays `Implemented but not verified`); `VM-INV-02` (two 404 functions); the remaining V rows, which need code, test or CI runs beyond the cheap read-only checks used here.

**Counts (this pass):** closed to VERIFIED 0; refreshed PARTIALLY_VERIFIED 10; D rows still open 102 (deferred to v1.3.x, as above).

**Defects seen, not fixed (no code changed):** none in product code. CI on `dev`: run `52409001753` (`df1e6fe5`) failed because the `macos-build` job was cancelled; the same job was cancelled with no runner in earlier runs (`CA-2-04`). Not investigated to a cause (read-only scope). Run `52405618449` (`3cf2b946`) also `failure`; its jobs were not read.

**Checks run (2026-12-28, after the edits above):** `python scripts/check_doc_links.py .` (45 files, no broken links); `python scripts/check_reference_direction.py` (0 findings); `python scripts/check_vm_matrix.py` (191 official, 91 experimental, 0 findings); `python scripts/generate_vm_test_report.py --check` (up to date). Read-only `gh run list` and `gh run view` only. No build, test run, keyboard, mouse or foreground input.

## CLI and review pass, 2026-12-28 (v1.3.0 carried rows; repo `dev` `3eec8547`)

Scope: the easiest carried rows, under the owner's carried-rows amendment in `GOAL.md`. Rules as before: `VERIFIED` only when the whole criterion is evidenced; otherwise `PARTIALLY_VERIFIED` with the gap stated. No GUI, hardware, benchmark, keyboard, mouse or foreground input. No source, web, script or release change; no commit or push.

**Binary provenance.** `target/release/renderer.exe` (reports `Sono-Renderer 1.2.2`) has mtime 2026-12-28 18:14 (local). It was not rebuilt: other `cargo` processes were running when this pass started. Its source is between `3cf2b946` (18:09) and `ba64fd58` (18:15), so it predates `2d83b979` (skip denied entity memory writes) and `a4fa4998` (export speed, watermark modes, Next SEKAI fallback). Every CLI result below is therefore for that binary, not for `dev` `HEAD`. A rebuild and re-run at the final commit is still needed before the release report.

**Commands (isolated; TEMP and LOCALAPPDATA set per run, ffmpeg copied from the owner's store as `scripts/ca4-export-matrix.sh` does, all run roots removed):**

- `TEMP=<run dir> FFMPEG_SRC="$LOCALAPPDATA/Sono-Renderer/dependencies/ffmpeg/8.1" bash scripts/ca4-export-matrix.sh --seed 1 --random 0` (boundary and failure matrix, 28 cases): **28 pass, 0 fail, 0 unexpected success.** Odd size `321x181` and `1x1` exit 1 with `H.264 yuv420p output requires even frame dimensions`; `0` width exits 1 with `render dimensions must be in 1..=8192`.
- `renderer.exe render-video <NSE zip> <ProSeka Faithful 0.8.3.scp> <DISPLAYHOLIC level> <DISPLAYHOLIC AUDIO.mp3> <out> --width 320 --height 180 --fps 12 --duration 1 --video-crf 30 --video-preset ultrafast --backend cpu`, run three times, then once with `--backend wgpu`, then once more with `cpu`:
  - the three `cpu` runs and the run after the `wgpu` run each produced 53282 bytes with the same decoded video MD5 `362baa820a79ef685580fb1efe4d98da`; the `wgpu` run produced a different MD5 (`c9f6b79d…`), which the GPU policy allows;
  - TEMP held 0 entries after every run.
- The same command with `--mv "TestingSuite/La Piece Background.mp4" --mv-background 100`: exit 0, `wrote MP4`, `MV decoder: cuda (NVDEC, automatic download)`, 12 frames at 320x180 (`h264`) and one `aac` audio stream, TEMP empty.
- `renderer.exe nse-status`: Engine `2.20.2 (bundled)`, Skin `coconut-next-sekai-1 v4 (bundled)`, defaults `effects@v5, particles@v3, backgrounds@v2`.
- Output-directory cases (under a regular file, and the reserved name `CON`), and a missing parent directory: see the defects and observations below.

**Defects found (open; no code changed):**

- **DEF-CLI-01 (misleading failure summary).** For every failed render tested the structured `summary` reads `Render ended as Failed during an unknown phase.`, although the cause is known and printed in plain text: `H.264 yuv420p output requires even frame dimensions` (odd size), `render dimensions must be in 1..=8192` (width 0), `creating output directory <path>/blocker: Cannot create a file when that file already exists. (os error 183)` (output path under a regular file). Reproduce: `renderer.exe render-video ... <out> --width 321 --height 181` and look at the JSON `summary` versus the plain-text line. Tracker rows `CA-3-83` and `CA-3-78` stay partial because of it.
- **DEF-CLI-02 (reserved Windows device name accepted).** With `--out "<dir>/CON/x.mp4"` the run exits 0 and writes `x.mp4` inside a directory named `CON`. The cause (the Win32 path layer or the code creating the directory) was not investigated. Reproduce as above with that output path.

**Observations (not defects until the owner decides):**

- A missing parent output directory is created silently and the export succeeds (exit 0). `f-output-dir-missing` in the matrix records this as `any`. Decide whether this is the intended behaviour.
- Odd frame sizes are rejected at export time with a clear message rather than rounded. The matrix row `b-odd-res` is `any` and was written before this was checked. Decide whether the UI should round or prevent odd sizes.

**Tracker rows closed or partially evidenced in this pass (status set in `CAMPAIGN_TRACKER.md`):**

- `VERIFIED`: `CA-2-02`..`CA-2-14` review rows (except `CA-2-11`, already verified), `CA-6-15`, `FP-6-08`.
- `PARTIALLY_VERIFIED` with evidence: `CA-2-15`, `CA-2-16`, `CA-2-18`, `CA-3-45`, `CA-3-58`, `CA-3-59`, `CA-3-75`, `CA-3-78`, `CA-3-83`, `CA-4-02`, `CA-4-03`, `CA-4-05`, `CA-4-07`, `CA-10-07`, `CA-10-12`, `NC-09`.

**CA-2 workflow adequacy:** verdicts and line citations are in `docs/CI_ADEQUACY_REVIEW.md`. Gaps carried to `CA-2-15`: `ci.yml` runs no full `cargo test` on push (only `release.yml`); no clippy in `ci.yml`; no GPU execution; Windows packaging only in `release.yml`; `macos-build` is a compile check; `svelte-ui` compile-only on Linux and macOS.

**CA-6-15:** `docs/compatibility-matrix.json` now has a `targetRecords` array with the six per-target records from the Markdown table (the eight fields of each row, copied by script; 6 records, no empty field). The GPU vendor and platform rows are unchanged. CI currency for `CA-6-08`..`CA-6-14` is still open (see the CA-6 notes).

**CA-10-07 and CA-10-12 (record of current identities, not final):** `dev` `3eec8547`; `main` `a5992e09` (`docs(release): add release-notes/v1.2.0.md`). Recent `dev` push runs (`gh run list --branch dev --limit 6`, read-only): `52412516170` in progress on `a4fa4998`; `52409001753` failure on `df1e6fe5`; `52408495521` success on `ba64fd58`; `52405618449` failure on `3cf2b946`; `52402834365` success on `a3579c5d`; `52400168336` success on `a9b584c9`. The two failures are the ones already recorded under `CA-2-04` and the carried-row pass above; they were not read to a cause.

**Deferred (open, not waived):** `CA-10-01..03` (consolidated report sections), `CA-10-06` and all `VM-10-13..32` rows (benchmark or quiet-host evidence), `NC-01..08` (per-instruction matrix; baseline only), `DOC-DISC-01` (implied-meaning review of prose and release assets), `CA-4-06`, `CA-4-09`, `CA-4-11` (GUI or long-running sessions), `CA-3-62`, `CA-3-63`, `CA-3-68`, `CA-3-80`, `CA-3-81` (GUI actions).

**Checks run for this section:** `python scripts/check_doc_links.py .`, `python scripts/check_reference_direction.py`, `python scripts/check_vm_matrix.py`, `python scripts/generate_vm_test_report.py --check` (results appended below after the run).

Results: `check_doc_links.py` 46 files, no broken links; `check_reference_direction.py` 0 findings; `check_vm_matrix.py` 191 official, 91 experimental, 0 findings; `generate_vm_test_report.py --check` up to date.
