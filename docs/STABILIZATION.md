# Final stabilization task ledger

Status: in progress. This ledger records the current audit scope and the
reproducible native test baseline; it does not claim that every subsystem has
been audited or that the project is free of defects.

## Scope and work status

The active scope follows [the project goal](GOAL.md). Routine work excludes
generated files, vendored dependencies, historical archives, and other
repositories. Each subsystem still needs its own evidence-based audit; a
passing test suite does not establish complete conformance.

| Scope | Current status | Remaining evidence or decision |
|---|---|---|
| Security, licensing, data integrity and provenance | First-party project licensing is aligned with `AGPL-3.0-or-later` (plus `LICENSE-EXCEPTIONS.md`). Third-party asset terms and attribution remain separately documented. | Independent review of the native and browser Sono-Overlay scoring adaptation remains unresolved. Do not claim legal clearance or third-party relicensing. Continue security and data-integrity review. |
| Sonolus Watch runtime and VM | Broad characterization and runtime tests pass in the native baseline. | Audit active runtime paths and document confirmed gaps, conditional risks, and unsupported operations. Official-client instrumentation remains unavailable for affected claims. |
| CPU and GPU rendering | Existing unit and fixture paths pass in this run. | Establish workload-specific rendering, performance, and memory evidence before any refactor. The ignored raster and Watch benchmarks have not been run. |
| Browser and WebAssembly | Not validated by this Windows native run. | Run the supported browser checks and Wasm build from `docs/DEVELOPMENT.md`; record toolchain and browser limitations. |
| Audio, video and export | Native tests pass; some FFmpeg and real-export cases are explicitly ignored. | Run only the manually enabled checks when their pinned tools, fixtures, and environment are available. Preserve native and browser paths. |
| Presentation, UI and asset integration | Existing native tests pass, including available fixture-backed tests. | The two real Next Sekai export tests remain ignored; no new presentation audit is claimed here. |
| Sono-Overlay scoring | Baseline characterization suite has 19 tests. The latest run passes against the restored implementation. Baumkuchen timing behavior and negative-BPM/metadata edges are recorded in [the scoring coverage matrix](SCORING_COVERAGE.md). | Reevaluate any replacement only against the preserved baseline and documented mathematical tolerances. Keep the unresolved scoring adaptation provenance review separate from behavioral results. |
| Resource management, configuration and persistence | Existing tests in the full native suite pass. | Audit lifecycle and failure paths subsystem by subsystem; a test pass is not a complete resource or persistence audit. |
| Build scripts, packaging and CI | Native test command passed on this Windows host. The build warned that `rc.exe` was unavailable, so executable version metadata was not embedded. | Verify browser packaging and supported CI jobs. Distinguish missing host tooling from product failures. |
| Test infrastructure and documentation | Cargo test inventory and baseline are recorded below. | Review test reliability and coverage as audits proceed; do not weaken expectations to accept an implementation. |

## Native test inventory and baseline

Inventory command: `cargo test --locked -- --list` (Windows, 2026-12-20).
Execution command: `cargo test --locked --no-fail-fast`.

| Target | Listed | Passed | Failed | Ignored | Classification |
|---|---:|---:|---:|---:|---|
| Library unit tests (`src/lib.rs`) | 757 | 746 | 0 | 11 | Broad unit and fixture-backed integration coverage; eleven cases require optional media tools, manual calibration, or private corpora. |
| Binary unit tests (`src/main.rs`) | 32 | 32 | 0 | 0 | CLI parsing, defaults, and job workflows. |
| `tests/arctan2.rs` | 3 | 3 | 0 | 0 | Focused oracle and argument-order checks. |
| `tests/bench_cpu_raster.rs` | 1 | 0 | 0 | 1 | Manual raster benchmark; not a pass or a measured baseline. |
| `tests/bench_watch_opt.rs` | 1 | 0 | 0 | 1 | Manual Watch benchmark; not a pass or a measured baseline. |
| `tests/gameplay_ui_asset_import_export.rs` | 2 | 0 | 0 | 2 | Explicit real Next Sekai export certification. |
| `tests/m0.rs` | 139 | 139 | 0 | 0 | Broad fixture, renderer, runtime, and Watch integration checks. |
| `tests/scoring_regression.rs` | 19 | 19 | 0 | 0 | Scoring baseline characterization and relationship assertions. |
| `tests/watch_scheduler.rs` | 10 | 10 | 0 | 0 | Focused Watch scheduler and trace checks. |
| Doc tests | 0 | 0 | 0 | 0 | No doc-test cases are currently defined. |
| **Total** | **964** | **949** | **0** | **15** | Full command exited successfully. |

The eleven ignored library tests are `composition::tests::real_ffmpeg_standalone_video_audio_project_preview_and_mp4_export`, `composition::tests::real_ffmpeg_template_reuse_across_ordinary_sources_portrait_and_gameplay`, `offline::dynamic_stage_tests::displayholic_dynamic_stage_draw_trace`, `offline::mv_composition_tests::displayholic_mv_alpha_audit`, `offline::sdb_particle_tests::horizon_sdb_particle_value_ledger`, `project::tests::saved_project_can_queue_and_render_a_real_fixture`, `render_ui::tests::capture_combo_reference_calibration`, `subtitles::tests::real_ffmpeg_transcription_extraction_applies_trim_speed_and_mono_pcm`, `timeline_playback::tests::video_pipe_keeps_animation_and_text_filter_files_alive_until_decode_finishes`, `video_export::tests::real_automatic_ap_chart_export_contains_gameplay_ui`, and `video_export::tests::real_optional_score_count_chart_export`. Their ignore reasons cover optional FFmpeg/FFprobe, explicit real-export qualification, local calibration output, and private Displayholic/Horizon fixtures.

The two ignored tests in `tests/gameplay_ui_asset_import_export.rs` require
explicit real Next Sekai engine exports. The two ignored benchmark targets are
manual benchmark harnesses. No performance or memory comparison was run.

The scoring suite’s expected values were captured on the restored baseline
`181fe7921b73c192d9e457a493202cbf03257259`. It contains both characterization
assertions (including the strict Baumkuchen timestamp boundary) and
rule-oriented assertions for event ordering, score/rank relationships,
malformed inputs, and metadata precedence. It is not exhaustive fuzzing and
does not validate a replacement implementation. Continuous values use an
absolute/relative tolerance; discrete state, event order, classifications,
rank, and strict query boundaries remain exact.

## Run conditions and limitations

- Environment: Windows native workspace; `rc.exe` was unavailable, and the
  build script reported that executable version metadata was not embedded.
- Cargo emitted a path-canonicalization warning for `C:\Users\Admin`; it did
  not cause a test failure.
- The complete native command passed. It does not validate Linux, browser,
  Wasm, or cross-platform equivalence.
- Passing fixture-backed cases apply only to fixtures available in this
  checkout. Ignored private-corpus tests remain unverified.
- No benchmark result, production-code change, browser result, legal opinion,
  universal compatibility claim, or complete conformance claim is established
  by this baseline.

## Next bounded work

1. Keep the scoring regression vectors and matrix as the baseline checkpoint;
   evaluate candidate scoring changes separately, with exact discrete results
   and justified tolerance for continuous calculations.
2. Resolve or explicitly retain the scoring adaptation provenance question
   after independent review.
3. Inventory and audit the remaining active subsystems in priority order from
   `GOAL.md`, recording findings as defects, conditional risks, tradeoffs, or
   unsupported concerns.
4. Run browser/Wasm and optional real-media qualification only when their
   documented tools and inputs are available, and record the exact commands
   and skipped coverage.
5. Close only after the goal completion criteria have evidence; do not infer
   completion from this ledger or from test quantity alone.

## Current scoring candidate checkpoint (C05)

The owner-approved timing-corrected C05 is integrated locally for independent
review; it is not committed. Against checkpoint `cbc5b6e`, the native scoring
unit suite passes **13/13**, the scoring regression suite passes **20/20**,
and browser `renderer-core` passes **295 tests** (three optional fixture or
presentation cases ignored). Five seeded cases across both score modes and
both flick settings match; full event/frame comparisons for Baumkuchen,
DISPLAYHOLIC, and bike report no differences. The positive anchor vectors
and Go comparison details are in [the scoring matrix](SCORING_COVERAGE.md).

Independent review identified an intermediate reverse-scan regression in
`Forecast::state_at`; the final local C05 uses the checkpoint's binary-search
selection. The retained seven-trial release harness now reports zero semantic
differences for normal, exact/adjacent, duplicate, NaN, and infinite queries.
The corrected version measures within 4% of baseline on the Baumkuchen query
set and is faster in the synthetic duplicate-time query set. This is one
machine/run and not a performance claim. F review marked input, normalized
parity, and scope evidence **PASS**; full access log **UNVERIFIED**; and noted
filesystem isolation was not enforced. E approved the final binary-search
candidate. The intermediate linear-scan attempt is rejected and is not part
of the accepted implementation.

A single local release smoke sample measured 397 microseconds versus 314
microseconds per Baumkuchen simulation and peak working sets of 14,000,128
versus 14,176,256 bytes for baseline and C05. Treat this as preliminary only;
no stable performance conclusion or allocation profile is established.

## Cross-platform qualification dispatch

`.github/workflows/ci.yml` accepts `workflow_dispatch` with the required
`comprehensive` boolean. Dispatching against `refactor` with
`comprehensive: true` classifies all paths and enables integration, native,
and browser jobs; a non-comprehensive dispatch uses changed-path classification
and may select only fast checks. Push CI includes the `refactor` branch. The
workflow requests only `contents: read`; no repository write is performed by
these checks.

Read-only `gh` inspection found the latest remote refactor push run,
`50715985911` at `4a63e8c`, failed in the Rust formatting step on the then
unformatted scoring regression expressions at line 900. Native tests and the
Windows, Linux, Wasm, and browser integration jobs were skipped by that
non-comprehensive run. The local formatting fix and final scoring commit are
not yet on the remote branch.

The classic branch-protection endpoint reports `Branch not protected` for
`refactor`; the repository branch-rules endpoint returned HTTP 404. No classic
branch protection was found, and repository ruleset status is **UNVERIFIED**.
For full qualification after the approved commit is available remotely, run
`gh workflow run ci.yml --ref refactor -f comprehensive=true`; this sets the
classifier to all paths and enables integration, native, and browser jobs.
This dispatch has not been run and no push was performed here.
