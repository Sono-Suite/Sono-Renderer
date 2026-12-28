# Test coverage inventory

This inventory describes the checks present in the maintenance branch and the
limits of the evidence they provide. It is a map for stabilization work, not a
claim of formal Sonolus conformance. The project goal and unsupported claims
are defined in [GOAL.md](GOAL.md).

## Production subsystem map

| Area | Main implementation | Existing evidence | Gaps and limits |
|---|---|---|---|
| App entry, build identity, paths, logging, admin, onboarding, localization | `src/main.rs`, `src/build_info.rs`, `src/store_paths.rs`, `src/app_log.rs`, `src/admin.rs`, `src/onboarding.rs`, `src/localization.rs` | Unit tests for path/configuration/localization behavior; CI validates locale resources and builds the desktop binary | Native UI interaction and filesystem behavior are not exhaustively exercised on every OS; no official-client comparison |
| Watch VM, values, scheduling, runtime, memory and diagnostics | `src/watch.rs`, `src/watch_numeric.rs`, `src/watch_memory_address.rs`, `src/watch_block_policy.rs`, `src/watch_runtime.rs`, `src/watch_diagnostics.rs` | Large unit and integration suites; `tests/watch_scheduler.rs`; `tests/bench_watch_opt.rs` | The benchmark target is ignored by default; available engines/charts cover only selected semantics; official Sonolus instrumentation is unavailable |
| Data formats, engine/resource loading, compatibility and updates | `src/formats.rs`, `src/zip_member.rs`, `src/compatibility.rs`, `src/nse_updater.rs`, `src/content_hash.rs` | Unit tests, `tests/m0.rs`, pinned NSE/skin verification in integration CI | Third-party/legacy formats and malformed archives are sampled, not exhaustively fuzzed; external services are not part of deterministic default tests |
| Renderer, render configuration/history/manifest, diagnostics and UI rasterization | `src/render.rs`, `src/gpu_render.rs`, `src/render_ui.rs`, `src/render_history.rs`, `src/render_manifest.rs`, `src/render_diagnostics.rs`, `src/skin_render_mode.rs` | CPU/reference comparisons, GPU tests, `tests/bench_cpu_raster.rs`, browser presentation tests | Benchmark target is ignored by default; GPU behavior depends on drivers and adapters; platform matrix does not cover every GPU or browser |
| Particles, presentation assets, skin UI and score overlays | `src/particles.rs`, `src/presentation_assets.rs`, `src/sono_overlay_scoring.rs` and browser mirrors in `web/crates/renderer-core/src/upstream/` | Unit/regression tests including checked-in chart fixtures and baseline references; package verification in integration CI | Fixtures cover a finite set of engines and charts; visual reference calibration and all skin variants are not exhaustive |
| Audio decode/mix, inputs, tempo and subtitles | `src/audio.rs`, `src/audio_input.rs`, `src/audio_prepass_profile.rs`, `src/media_audio.rs`, `src/tempo_analysis.rs`, `src/subtitles.rs` | Deterministic unit tests and selected real-file tests | Several real FFmpeg, Whisper and device-dependent cases are ignored; actual device capture and codec/platform combinations remain environment-specific |
| Video, MV, offline rendering and export | `src/offline.rs`, `src/export_control.rs`, `src/export_end.rs`, `src/export_media.rs`, `src/export_mv.rs`, `src/export_progress.rs`, `src/export_timeline.rs`, `src/video_export.rs`, `src/ffmpeg.rs` | Unit tests, fixture-backed frame/export comparisons, `tests/gameplay_ui_asset_import_export.rs`; packaged Linux and browser smoke checks in comprehensive CI | End-to-end codec/export tests are costly or ignored; reference media are incomplete; hardware encoders and all FFmpeg builds are not covered |
| Projects, chart studio, profiles, configuration and composition | `src/project.rs`, `src/chart_studio.rs`, `src/config_profiles.rs`, `src/job_config.rs`, `src/composition.rs`, `src/workspace.rs`, `src/cache_manager.rs` | Unit tests and integration tests for import/export, saved projects, chart edits, and composition; `selected_profile_and_render_config_survive_store_reopen` checks profile selection and render settings across a store reopen | Native dialogs, crash recovery, large projects, and every historical file schema are not exhaustively tested; some real-project checks are ignored |
| Jobs, notifications, media acquisition and performance | `src/job_manager.rs`, `src/notifications.rs`, `src/media_acquisition.rs`, `src/performance.rs`, `src/profiling.rs`, `src/regression.rs`, `src/watermark.rs` | Unit tests for state transitions, validation and selected error cases | Network/service and long-running performance behavior is not represented by regular deterministic tests; no universal performance budget is enforced |
| Browser renderer core and WASM | `web/crates/renderer-core/src/`, `web/crates/renderer-wasm/src/lib.rs` | Rust browser-core unit/integration tests; WASM artifact generation in comprehensive CI | Browser-core native tests do not by themselves prove browser execution; WASM ABI/runtime cases depend on the CI artifact check |
| Browser app, worker renderer, WebGPU/CPU, audio and web export | `web/src/lib/renderer/`, `web/src/routes/`, `web/src/lib/` | `npm test`, `npm run check`, production builds, standalone Node smoke test and Windows real-browser presentation test in comprehensive CI | Browser/device/codec combinations are finite; WebGPU availability varies; real-browser presentation coverage is Windows-only in CI |

## Test targets and generated inventory

The Rust target counts, ignored tests, and exact fixture path literals below are
generated by [`scripts/inventory_test_coverage.py`](../scripts/inventory_test_coverage.py).
Regenerate them after changing test targets, ignore annotations, or fixture
references. The generator lists tests; it does not execute them or judge
assertion quality.

<!-- BEGIN GENERATED CARGO INVENTORY -->

Generated by `python scripts/inventory_test_coverage.py`; this command lists tests and does not execute them.

Cargo listed **1414 test cases** across 15 targets.

| Target | Listed cases |
|---|---:|
| `unittests src/lib.rs` | 1059 |
| `unittests src/main.rs` | 37 |
| `tests/arctan2.rs` | 3 |
| `tests/bench_cpu_raster.rs` | 1 |
| `tests/bench_watch_opt.rs` | 1 |
| `tests/cli_stdout_pipe.rs` | 2 |
| `tests/gameplay_ui_asset_import_export.rs` | 2 |
| `tests/m0.rs` | 139 |
| `tests/real_chart_qualification.rs` | 1 |
| `tests/reference_vm_oracle.rs` | 137 |
| `tests/scoring_regression.rs` | 20 |
| `tests/scoring_state_at_benchmark.rs` | 1 |
| `tests/vm_matrix_routing.rs` | 1 |
| `tests/watch_scheduler.rs` | 10 |
| `doctests renderer` | 0 |

Ignored inventory: **24 cases**. Reasons are scanned from adjacent Rust `#[ignore]` attributes; a missing reason is explicitly labeled.

- unittests src/lib.rs - `chart_acquisition::tests::live_acquire_signal_from_nexint`: live network test against https://sono.nexint.ca/levels/Signal
- unittests src/lib.rs - `composition::tests::real_ffmpeg_standalone_video_audio_project_preview_and_mp4_export`: requires an already installed FFmpeg/FFprobe pair; does not download tools
- unittests src/lib.rs - `composition::tests::real_ffmpeg_template_reuse_across_ordinary_sources_portrait_and_gameplay`: requires app-discoverable FFmpeg/FFprobe and the checked-in local video fixtures
- unittests src/lib.rs - `offline::dynamic_stage_tests::displayholic_dynamic_stage_draw_trace`: requires private DISPLAYHOLIC level; writes dynamic-stage trace
- unittests src/lib.rs - `offline::mv_composition_tests::displayholic_mv_alpha_audit`: requires private DISPLAYHOLIC media; writes audit artifacts
- unittests src/lib.rs - `offline::sdb_particle_tests::horizon_sdb_particle_value_ledger`: writes particle differential evidence from the private Horizon corpus
- unittests src/lib.rs - `project::tests::saved_project_can_queue_and_render_a_real_fixture`: runs a real fixture render through the persistent queue and FFmpeg
- unittests src/lib.rs - `render::tests::signal_ap_combo_glow_capture_cpu_and_wgpu`: real local SIGNAL visual capture: writes target/signal-glow-check/signal_{cpu,wgpu}_t{15,30}.png
- unittests src/lib.rs - `render_ui::tests::capture_combo_reference_calibration`: local reference calibration: requests and captures live in target/combo-calibration
- unittests src/lib.rs - `subtitles::tests::real_ffmpeg_transcription_extraction_applies_trim_speed_and_mono_pcm`: requires an already-installed, validated FFmpeg/FFprobe pair
- unittests src/lib.rs - `timeline_playback::tests::video_pipe_keeps_animation_and_text_filter_files_alive_until_decode_finishes`: requires the already-installed app-managed FFmpeg/FFprobe pair
- unittests src/lib.rs - `video_export::tests::real_arbitrary_resolution_auto_scaling_exports`: real arbitrary-resolution AspectMode::Auto exports (1:1, 16:10, 21:9, 9:16); requires local TestingSuite fixtures
- unittests src/lib.rs - `video_export::tests::real_automatic_ap_chart_export_contains_gameplay_ui`: real FFmpeg export integration: run explicitly for the current Windows toolchain
- unittests src/lib.rs - `video_export::tests::real_chart_presentation_4_3_1440x1080_export`: real 4:3 1440x1080 Intro -> Chart -> Ending MP4 export; requires local TestingSuite fixtures
- unittests src/lib.rs - `video_export::tests::real_chart_presentation_full_ap_ending_audio_fade_hold`: full-duration AP ending audio, fade-to-black, and hold verification; requires local TestingSuite fixtures
- unittests src/lib.rs - `video_export::tests::real_chart_presentation_intro_and_ap_results_export`: real FFmpeg export integration: verifies Intro -> Chart -> AP Results MP4
- unittests src/lib.rs - `video_export::tests::real_optional_score_count_chart_export`: real FFmpeg export integration: run explicitly for the current Windows toolchain
- unittests src/lib.rs - `video_export::tests::real_signal_mv_export_combo_glow_capture`: real SIGNAL live-MV combo glow frame capture; requires local SIGNAL fixture
- tests/bench_cpu_raster.rs - `bench_cpu_raster_baumkuchen`: manual ignore without an inline reason
- tests/bench_watch_opt.rs - `bench_watch_baumkuchen`: manual ignore without an inline reason
- tests/gameplay_ui_asset_import_export.rs - `bundled_default_hud_exports_static_art_without_gameplay_events`: real Next Sekai engine export; run explicitly for default static HUD certification
- tests/gameplay_ui_asset_import_export.rs - `imported_asset_pack_art_reaches_a_real_gameplay_mp4`: real Next Sekai engine export; run explicitly for media/export certification
- tests/real_chart_qualification.rs - `seven_real_charts_watch_scoring_and_determinism_qualification`: explicit local real-chart qualification; requires all seven engine and level fixtures
- tests/scoring_state_at_benchmark.rs - `scoring_state_at_release_benchmark`: release-only scoring lookup benchmark; requires the checked-in Baumkuchen chart fixture

Static fixture path scan found **26 present** and **0 unresolved** exact path literals with selected chart/media extensions.

Present paths:
- `TestingSuite/Broken/Arrow.scp`
- `TestingSuite/Broken/HoloDreams+.zip`
- `TestingSuite/Broken/Hololive.scp`
- `TestingSuite/Horizon/dreamer.json.gz`
- `TestingSuite/Horizon/Horizon.zip`
- `TestingSuite/Horizon/project(1).scp`
- `TestingSuite/Next RUSH Official (2).zip`
- `TestingSuite/Next RUSH/engine/Next RUSH.zip`
- `TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip`
- `TestingSuite/Next Sekai Engine/levels/ABM - DISPLAYHOLIC/displayholic full.json.gz`
- `TestingSuite/Next Sekai Engine/levels/Ava Max - Choose Your Fighter/Choose_Your_Fighter_1791912757.json.gz`
- `TestingSuite/Next Sekai Engine/levels/bike/bike.json.gz`
- `TestingSuite/Next Sekai Engine/levels/DIAMOND Lapis/DIAMOND Lapis.json.gz`
- `TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp`
- `TestingSuite/Next Sekai Engine/levels/larp 64x/render.mp4`
- `TestingSuite/Next Sekai Engine/levels/Signal/signal.json.gz`
- `TestingSuite/Next Sekai Engine/levels/Signal/SIGNAL_213beda49383667f_CFR60.mp4`
- `TestingSuite/Next Sekai Engine/levels/Touhou - ARMAGEDDON/Armageddon.json.gz`
- `TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/ANIMATION_VIDIO_Baumkuchen_and_Credits_X_Retry_Now_Sub_English_and_jangan_NAKISO_amaamala_1789700599.mp3`
- `TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz`
- `TestingSuite/Next Sekai Engine/levels/Yukopi - Shouji Ichiban/audio.mp3`
- `TestingSuite/Next Sekai Engine/levels/Yukopi - Shouji Ichiban/Yukopi - Shouji Ichiban.json.gz`
- `TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp`
- `TestingSuite/proseka_official+2.scp`
- `TestingSuite/Test1.mp4`
- `TestingSuite/Test2.mp4`

Limit: path scanning does not prove a test exercised the fixture. Runtime skips, conditionals, references assembled from fragments, and indirect asset loaders require manual review.
<!-- END GENERATED CARGO INVENTORY -->

Named integration targets include:

- `tests/m0.rs`: broad compatibility and renderer regression cases.
- `tests/scoring_regression.rs`: deterministic scoring behavior, edge cases,
  display values, and real chart samples.
- `tests/watch_scheduler.rs`: selected level scheduling over fixture data.
- `tests/gameplay_ui_asset_import_export.rs`: import/export and gameplay UI
  paths, including Larp fixture data.
- `tests/arctan2.rs`: focused numeric behavior.
- `tests/bench_cpu_raster.rs` and `tests/bench_watch_opt.rs`: manual timing and
  differential workloads; both have ignored benchmark entry points and are not
  regular performance gates.
- `tests/scoring_state_at_benchmark.rs`: ignored release-only `state_at`
  lookup benchmark; run explicitly using the procedure in
  [SCORING_STATE_AT_BENCHMARK.md](SCORING_STATE_AT_BENCHMARK.md).
- `web/crates/renderer-core/tests/{chart_end,fixture_smoke,presentation}.rs`:
  browser-core integration fixtures; ignored cases require local Horizon or
  genuine desktop reference artifacts.

The current `web/tests/*.test.ts` and `*.test.js` files (44 files on
2026-12-28) contain **263 top-level `test(` calls** (a source scan run on
2026-12-28; the earlier figure of 42 cases in nine files is superseded). The
count is a source scan, not a runtime result; nested or dynamic test
registrations may not be counted. Additional browser-only harness scripts such
as `browser-renderer.ts`, `browser-export.ts`, and
`presentation-pack-browser.ts` are invoked by dedicated package scripts and
are not part of `npm test`.

The generated Cargo inventory is for the root Cargo package. It does not list
the separate `web/Cargo.toml` workspace tests; those are exercised by explicit
renderer-core/WASM CI steps rather than by the root `cargo test` count.

## Selected real-chart fixtures

### Phase 4 strict Watch and scoring qualification

Run the explicit qualification from the repository root with:

```sh
cargo test --locked --release --test real_chart_qualification -- --ignored --nocapture
```

`tests/real_chart_qualification.rs` loads each of the seven required chart
fixtures and its local engine, runs the production scoring forecast and
production `WatchRuntime` at chart times 0 and 1 seconds, then repeats the
Watch frames from a fresh runtime. Missing fixtures and engine packages fail
the test. It compares the complete serialized time-zero report (including
callback order, operation counts, audio events, and ordered display list) and
the time-one draw hash. It also uses `FrameSession` with the CPU backend to
render a 128x72 RGB frame at one second, requires nonempty draw commands and
nonzero pixels, and compares the RGB hash across an independent render. The
test writes stable structured counts and hashes to
`target/real-chart-qualification/artifact.json` (ignored build output).

This qualification does not force an independent Sono-GCC enabled/disabled
comparison; that requires compiler mode control beyond the currently exposed
integration API. The report is internal
determinism evidence, not an official-client conformance claim.

Local Windows result: the release command passed all seven charts in 49.24 s
after a 5m20s release build. The artifact was generated under `target/`.

The current checkout includes these seven requested chart levels. Availability
does not establish that every path is used by a non-ignored test.

| Chart | Fixture path | Present | Existing test/use evidence |
|---|---|---:|---|
| Baumkuchen x Retry Now | `TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz` | Yes | Scoring regression and reference samples; renderer, export, and benchmark workloads also reference it |
| DISPLAYHOLIC | `TestingSuite/Next Sekai Engine/levels/ABM - DISPLAYHOLIC/displayholic full.json.gz` | Yes | Scoring regression parses the fixture; separate dynamic-stage and MV audits require private media and are ignored |
| Horizon / Dreamer | `TestingSuite/Horizon/dreamer.json.gz` | Yes | Browser chart-end/presentation tests are ignored pending local genuine references; watch benchmark and Horizon resource tests reference it |
| ARMAGEDDON | `TestingSuite/Next Sekai Engine/levels/Touhou - ARMAGEDDON/Armageddon.json.gz` | Yes | `src/render.rs` has a fixture-backed renderer initialization and traversal test |
| Larp 64x | `TestingSuite/Next Sekai Engine/levels/larp 64x/larp 64x.json.gz` | Yes | Watch scheduler and import/export tests; performance and render paths reference related Larp files |
| Exorcist | `TestingSuite/Next Sekai Engine/levels/exorcist/exorcist.json.gz` | Yes | No exact reference to this level path found in `src`, `tests`, or browser-core tests. `tests/m0.rs` uses an invented chart, not this one |
| Bike | `TestingSuite/Next Sekai Engine/levels/bike/bike.json.gz` | Yes | Score overlay fixture regression in `src/sono_overlay_scoring.rs` |

Paths and test references are case-sensitive in Linux CI. Large media and
engine files adjacent to a chart may be missing even when the level JSON is
present, so fixture-backed tests can still skip or fail at runtime.

## Local harness

`scripts/test_harness.py` runs composable command sets and writes a JSON report
bound to `git rev-parse HEAD`, with tool versions, normalized locale/time/thread
settings, seed, duration, command output, and hashes for the seven selected
chart fixtures. The fixture list and expected SHA-256 values are maintained in
`scripts/test-harness.json`; dependency paths can be added to each fixture's
`dependencies` array. Hash drift and missing dependencies fail the run. Reports
default to ignored build output under `target/test-harness/`.

```powershell
python scripts/test_harness.py self-test
python scripts/test_harness.py development
python scripts/test_harness.py integration
python scripts/test_harness.py conformance
python scripts/test_harness.py full
python scripts/test_harness.py release
python scripts/test_harness.py full --job native-full --timeout 2400 --seed 17
python scripts/test_harness.py golden references/render.json target/render.json
python scripts/test_harness.py benchmark target/benchmark-samples.json
```

Integration and higher suites now run the ignored seven-chart qualification
and then compare the resulting native artifact against production WASM. Both
are mandatory jobs: a missing native artifact, chart/resource fixture, runtime,
or browser build fails the suite. The Node differential job is registered as
`renderer:native-wasm-differential` in `web/package.json`.
Harness-driven WASM qualification generates and validates fresh bindings under
`target/test-harness/renderer-wasm-stage`; the native/WASM comparison consumes
that staged output. The web packaging job builds from a disposable source
archive with the fresh bindings installed and requires the packaged binding
hashes to match the staged set byte for byte. It requires a clean source tree
before and after, and leaves checked-in browser bindings and user edits
untouched.

For release certification, run the release harness from a clean checkout of
the exact source commit on Windows and Linux, using distinct report paths:

```powershell
python scripts/test_harness.py release --report target/test-harness/windows.json
```

```sh
python scripts/test_harness.py release --report target/test-harness/linux.json
python scripts/verify-release-certification.py <full-source-sha> target/test-harness/windows.json target/test-harness/linux.json
```

The verifier requires clean reports for the same full source SHA, identical
SHA-256 values for all seven charts and their engine/resource dependencies,
Windows and Linux hosts, exactly one correct command and working directory per
required job, consistent all-passed counts, zero return codes, and test jobs
with at least one executed case. It rejects duplicate,
extra, missing, skipped, unsupported,
failed, or unverified job blocks certification. Keep reports and generated
qualification artifacts private; do not upload chart, engine, or media
fixtures to GitHub Actions or public artifacts. Public CI continues to run
ordinary tests and harness self-tests without requiring private fixtures.

For a stable tag, the release workflow rejects tag pushes and requires a
manual workflow dispatch with `local_certification_verified: true`, after the
maintainer has run the verifier above against the tag's exact source SHA.
This is an explicit human attestation; GitHub cannot inspect the private local
reports. Hosted comprehensive CI must also pass at that exact source. This
gate does not make an official-client conformance claim or authorize release
publication independently of the owner's decision.

The suite registry is deliberately small and command based. Add a named job to
`JOBS` and include it in suites as appropriate; jobs run sequentially. Missing
tools are reported `unsupported` and make the invocation nonzero. Filtered
empty runs are argument errors. The report schema reserves explicit
`passed`, `failed`, `skipped`, `unsupported`, and `unverified` states; only an
all-passed report exits zero. Ignored test counts inside Cargo output remain
visible and are not converted into passes. This runner does not claim official
client conformance. Golden/reference checks must use separately reviewed,
checked-in immutable hash manifests; the runner never blesses or rewrites
references. A golden manifest has `schema: 1`, nonempty `provenance.revision`
and `provenance.source`, an `artifact` path relative to the manifest, the
artifact SHA-256, and optional `tolerances` keyed by JSON Pointer. Missing and
extra object keys, array lengths/order, strings, booleans, and integer/state
values compare exactly. Numeric fields compare exactly unless that precise
pointer declares nonnegative `absolute` and/or `relative` tolerance. Nonfinite
values fail. Diagnostics report the first differing path(s). The manifest hash
must match before comparison; changing expected bytes requires a reviewed
manifest update.

Benchmark input JSON requires `workload`, `configuration`, and a `samples`
object mapping metric names to nonempty finite numeric arrays. The harness
retains the samples and emits per-metric medians in machine-readable JSON;
record workload, renderer/configuration, platform and units as appropriate.
Benchmark results are evidence, not pass/fail budgets, unless a separately
reviewed job defines a threshold.

The self-test exercises process failure, watchdog kill/reap, mixed-result and
unverified status
fail-closed behavior, golden tolerance/exact/missing/extra/hash mutation,
nonfinite numeric rejection, benchmark empty/NaN rejection, and median
calculation. It does not replace each suite's actual tests.

## CI validation levels

The authoritative workflow is [`.github/workflows/ci.yml`](../.github/workflows/ci.yml).

| Level | Main checks | What it establishes | What it does not establish |
|---|---|---|---|
| Fast change-scoped | Rust formatting and selected native library tests; browser `npm test` and type checks when paths require them | Fast regression signal for changed code | Full integration, release packaging, all integration targets, and several skipped audio cases |
| Documentation-only | Local Markdown link validation | Relative link targets exist under the workflow's rule | Content correctness, external links, code behavior, or complete test coverage |
| Integration/comprehensive | Pinned engine/skin bundle verification; Windows and Linux native build/test; Linux WASM; Ubuntu and Windows browser build/test/package; Windows real-browser presentation check | Selected cross-platform build and packaging paths at pinned toolchain/runtime versions | Every OS, browser, GPU, media codec, driver, device, locale, or official Sonolus runtime |
| Release qualification | Operational release process and explicit owner decision | Release artifacts and process checks when invoked through the authorized release path | Automatic stable-release authorization or universal conformance |

The fast native CI command skips four named audio tests. Full native CI runs the
library suite without those skips. Test binaries outside `--lib` (including
most integration targets) are not automatically covered by the listed native
CI commands. Browser checks exercise a bounded Node/browser matrix. Official
Sonolus runtime instrumentation is unavailable, so Watch behavior claims remain
limited to local references and available differential fixtures.

## Ignored, unavailable, and unverified paths

The generated ignore list covers Rust `#[ignore]` cases in the root Cargo
package's test targets on the current Windows host. Separate `web/Cargo.toml`
workspace targets are not included in that generated list: renderer-core's
ignored Horizon chart-end test and Horizon/presentation fixture tests are noted
above. Root ignored categories include manual CPU/Watch benchmarks; tests requiring
private DISPLAYHOLIC inputs; tests requiring genuine Horizon presentation
references; real FFmpeg/Whisper or network/media setup; and costly export
workloads. Ignored tests must not be counted as executed validation.

Environment coverage is bounded to the CI runners listed above (Windows Server
2022 and Ubuntu 24.04, plus browser checks on those runners). Other native OSes,
older OS releases, ARM, GPU vendors/drivers, Safari/Firefox and mobile browsers
are not covered by that matrix. Some host-specific tests are conditionally
compiled or require local files; a passing test run on one host does not show
those cases ran elsewhere.

No complete fixture catalog exists for every format, engine revision, codec,
locale, skin, chart archetype, or damaged-input variant. The selected real-chart
table gives representative locators, not an exhaustive corpus. Fixture paths
assembled dynamically, private paths, generated temporary media, and indirect
resource references may be absent from the generated literal scan.

## Assertion quality and evidence limits

The generator intentionally does not label an assertion effective from text
matching. A test can contain an assertion that never distinguishes the target
behavior, and a test can validate behavior through a helper or expected error
without a direct `assert_*` token. Review test bodies and their oracle when
adding or changing tests. Useful review questions are whether the assertion
would fail for the regression in scope, whether expected values come from an
independent source, whether intermediate states and error paths are checked,
and whether boundary cases distinguish neighboring inputs.

One concrete weak-coverage pattern was found: several fixture tests print a
"skipping" message and `return` when local inputs are missing. For example,
`src/render.rs::next_rush_armageddon_shared_preview_initialization_succeeds`
returns successfully if any of its engine, skin, or chart paths are absent.
That run is green but does not establish ARMAGEDDON rendering. Similar
fixture-availability guards occur in Baumkuchen render/export tests. Check
runtime logs and fixture preconditions before treating a passing test count as
evidence that those workloads ran. This inventory does not automatically
classify nonempty-result or `is_ok()` checks as ineffective: some intentionally
test only successful initialization, while others may need stronger behavioral
oracles depending on the stated requirement.

Existing evidence includes exact comparisons for deterministic discrete
results, tolerance-based comparisons for continuous numeric/render values,
fixture-based references, and selected fast/reference differential tests.
These are not formal proofs. Golden values derived from the implementation
under test, broad smoke assertions, silently skipped fixtures, and benchmark
output without thresholds provide weaker evidence and should be described as
such in their test or report.

On Windows, `cargo test --locked --lib
native_regions_and_vm_cuts_match_watch_vm_over_adversarial_numbers` exercises
the compiled Sono-GCC regions against WatchVm for hand-picked exceptional
values and 128 deterministic generated finite input tuples. The comparison
checks result bits (and NaN class), errors, memory, evaluation and function
accounting. This test is `#[cfg(windows)]` because native DLL compilation is
Windows-only; it does not run as a differential oracle on other hosts.
The `active_update_orders_track_entity_spawn_and_despawn_boundaries` unit test
also compares sequential/backward frame evaluation with fresh direct seeks at
each tested lifecycle boundary, including active entity membership and update
order.

## Verification note (2026-12-28, Owner G)

The test inventory was not regenerated in this pass. The one check made was the `fast-check` skip list at `.github/workflows/ci.yml` line 137 (four skipped SFX tests), which matches `TESTING_STRATEGY.md`. Run-level CI state on `dev` is recorded in `TESTING_STRATEGY.md`.
