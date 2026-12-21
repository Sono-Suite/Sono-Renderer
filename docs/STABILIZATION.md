# Final stabilization task ledger

Status: audit evidence consolidated; completion criteria are not all met.
This ledger distinguishes audited code from verification limits and does not
claim that the project is free of defects or formally conforms to Sonolus.

## Scope and work status

The active scope follows [the project goal](GOAL.md). Routine work excludes
generated files, vendored dependencies, historical archives, and other
repositories. Each subsystem still needs its own evidence-based audit; a
passing test suite does not establish complete conformance.

| Scope | Current status | Remaining evidence or decision |
|---|---|---|
| Security, licensing, data integrity and provenance | First-party project licensing is aligned with `AGPL-3.0-or-later` (plus `LICENSE-EXCEPTIONS.md`). Third-party asset terms and attribution remain separately documented. | Independent review of the native and browser Sono-Overlay scoring adaptation remains unresolved. Do not claim legal clearance or third-party relicensing. Continue security and data-integrity review. |
| Sonolus Watch runtime and VM | Native and browser shared-source behavior received source review; current renderer-core suite and seven-chart native/WASM comparison pass. | No official-client runtime instrumentation; several Linux-only/private-fixture cases are unavailable. |
| CPU/GPU rendering and presentation | Frame, raster, UI, particle, and real export paths have source and targeted test coverage; release suite passed. | No broad GPU vendor/driver matrix; ignored reference calibration and manual benchmarks remain out. |
| Browser and WebAssembly | Fresh WASM generation, 295 renderer-core tests, 43 web unit tests, Svelte check, web production build, and seven-chart differential passed in the release harness. Native GUI worker panic/recovery has a regression test. | No comprehensive browser/device/codec matrix or official-client parity. Some browser harness scenarios remain outside `npm test`; `RendererWorkerClient` lifecycle is not directly instantiated by Node tests. |
| Audio, video, export and acquisition | Native mixer, media pipeline, project/export, targeted FFmpeg exports and browser export checks have audit evidence. | Real device capture, external service delivery, Linux media/private fixtures, and all codec/driver combinations are not qualified. |
| Scoring | Replacement is committed at `b109e86`; baseline characterization, differential checks, real charts, release benchmark, and mutation gate passed as recorded below. | Technical provenance clearance for the legacy adaptation remains unresolved; do not infer it from behavioral parity or license-preservation checks. |
| Resource management, configuration and persistence | Profile, project, workspace, cache, history, manifest, updater, job state, and persistence paths have bounded audits and tests recorded below. | Cross-process crash recovery, Windows power-loss durability, and all hostile-input/concurrency cases are not established. |
| CI, test infrastructure and packaging | Verified release report for exact source `882d650f7562878b4637bfb26d16fa5d741fba00` passed all ten Windows release-harness jobs; hosted comprehensive CI run 50863718021 passed at that SHA. | This local report is Windows-only and includes private fixture hashes. No matching local Linux release report is available. Hosted CI is not a substitute for private fixture certification. |
| External developer readiness | Active architecture, development, usage, operations, maintenance, conformance, and test coverage guides describe interfaces and workflows. | Several integration/failure paths remain bounded or unverified; use the individual rows and caveats below rather than treating this guide as a complete API guarantee. |

## Historical native baseline and current release evidence

The 2026-12-20 baseline is retained for historical comparison. Its original
inventory counted 964 cases, with 949 passed and 15 ignored. It is superseded
for the final source by the release harness report described below, whose
inventory counts 971 cases: 954 passed and 17 ignored. The two additional
ignored cases are the real-chart qualification and scoring benchmark targets;
the five additional executed cases are four library tests and one scoring
regression test.
The exact per-target current inventory is generated in [TEST_COVERAGE.md](TEST_COVERAGE.md).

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

The historical scoring suite’s expected values were captured on the restored baseline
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

## Remaining bounded work

1. Resolve or explicitly retain the scoring adaptation provenance question
   after independent review. Existing evidence is behavioral and technical,
   not legal clearance.
2. Continue bounded review of cross-process failure, power-loss durability,
   worker/device-loss and external service/media paths where appropriate.
3. Keep client conformance, universal platform compatibility, and defect-free
   claims out of release notes without evidence for those exact claims.

## Scoring replacement and evidence

The replacement is committed at `b109e86` and mirrored into renderer-core.
The preserved implementation checkpoint `cbc5b6e` remains the behavioral
comparison baseline. The release report runs 20 scoring regression tests and
the seven-chart real chart qualification; renderer-core runs 295 tests with
three fixture/presentation cases ignored. Earlier seeded, per-event and
per-frame comparisons against Baumkuchen, DISPLAYHOLIC, and bike found no
discrete differences and numerical values within the recorded tolerance.
Details and provenance limits are in [SCORING_COVERAGE.md](SCORING_COVERAGE.md).

Independent review identified an intermediate reverse-scan regression in
`Forecast::state_at`; the committed replacement retains the checkpoint's
binary-search selection. The release lookup harness checks exact frame
identity against a linear reference over seven trial mixes and a mutant gate;
the current candidate is not the linear mutant. On this Windows run it
passed the 4x mutant speedup gate and had 1.48x scaling from 10k to 100k synthetic events
(threshold 3.5x). Timing is local evidence only, not a cross-machine claim.
F review marked input, normalized parity, and scope evidence **PASS**; full
access log **UNVERIFIED**, noting filesystem isolation was not enforced. E
approved the final binary-search candidate. The rejected intermediate
linear-scan attempt is not included.

A separate earlier release smoke sample measured 397 microseconds versus 314
microseconds per Baumkuchen simulation and peak working sets of 14,000,128
versus 14,176,256 bytes for baseline and candidate. It is preliminary; no
stable performance conclusion or allocation profile is established.

## Cross-platform qualification dispatch

`.github/workflows/ci.yml` accepts `workflow_dispatch` with the required
`comprehensive` boolean. Dispatching against `refactor` with
`comprehensive: true` classifies all paths and enables integration, native,
and browser jobs; a non-comprehensive dispatch uses changed-path classification
and may select only fast checks. Push CI includes the `refactor` branch. The
workflow requests only `contents: read`; no repository write is performed by
these checks.

Read-only `gh` inspection found the earlier remote refactor push run,
`50715985911` at `4a63e8c`, failed in the Rust formatting step on then
unformatted scoring regression expressions. Native tests and Windows, Linux,
Wasm, and browser integration jobs were skipped by that non-comprehensive run.
This historical result was superseded by the successful exact-source
comprehensive run `50863718021` recorded below.

The classic branch-protection endpoint reports `Branch not protected` for
`refactor`; the repository branch-rules endpoint returned HTTP 404. No classic
branch protection was found, and repository ruleset status is **UNVERIFIED**.
The full qualification dispatch was subsequently run against the exact source
recorded below. Branch protections and repository ruleset status remain
unverified; no remote settings were changed.

## Resource, persistence, desktop state, and license integration review

This bounded review inspected the active native storage roots and package
loaders, named renderer profiles, GUI project open/save transitions, cache
management boundaries, and first-party/third-party license presentation. It
did not inspect every configuration store, browser persistence path, or every
resource decoder.

| Subsystem | Evidence and finding | Confidence / coverage gap | Reuse boundary |
|---|---|---|---|
| User data and application resources | `src/store_paths.rs` centralizes data/config/state/cache roots. Windows portable storage requires an exact versioned `portable.mode` marker; otherwise it uses `LOCALAPPDATA`, then `USERPROFILE`, with temp fallback. Unix-like roots follow XDG then `HOME`, with temp fallback. `application_resource_root()` resolves beside packaged executables and uses the Cargo manifest directory for debug/release layouts. No defect was demonstrated. | High for inspected resolver logic. The Windows-only portable marker unit test was not run in this slice; no Linux/browser run or relocation/package smoke test was performed. Fallback-to-temp behavior when environment variables are absent is intentionally observed, but durability in that condition is not tested. | Root resolution is a small native utility; callers should depend on its semantic root rather than reconstructing platform paths. Packaged resource lookup is distinct from mutable user data.
| Profile configuration and import/export | `src/config_profiles.rs` uses a versioned document, validates stored configs/names/IDs/active selection, rejects unknown profile config fields, writes via same-directory temp file plus `sync_all`/persist, and serializes mutations behind a lock file. Export/import validates version/format, uses relative paths, and normalizes the Discord token field before profile storage/export. Targeted `cargo test --locked --lib config_profiles::tests` passed 4/4, covering CRUD/selection/reopen, name validation, unknown/future/missing fields, export round-trip, and credential omission. No concrete defect found. | High for the covered profiles. Tests do not establish crash durability of parent directory metadata, multi-process lock recovery under actual process termination, concurrent-reader/writer behavior, or all RenderConfig field migration compatibility. Lock stale reclamation is based on age and can remove a lock held longer than 30 seconds; this is a conditional concurrency risk for long-running mutations, though current critical sections appear file/JSON bounded. | Profiles are portable snapshots of `RenderConfig`; they deliberately exclude GUI-only profile directory state and credentials. They can be reused independently through `ConfigProfileManager` without depending on GUI state.
| Resource package loading | `src/formats.rs::load_engine` accepts archive or directory forms, requires metadata/configuration/Watch data, treats ROM as optional and decodes optional play data with context. `load_level` handles ZIP, directory, and standalone payload forms and treats absent ZIP/directory `item.json` as no metadata; malformed present metadata errors. This error behavior is explicit in code. Existing fixture-backed tests in `tests/m0.rs` and `web/crates/renderer-core/tests/fixture_smoke.rs` exercise normal formats, but this review did not run those broad suites. No defect demonstrated. | Medium: implementation paths inspected, no adversarial archive/resource-limit test run. Archive entry size/ratio bounds and malformed duplicate/case-colliding member handling were not established in this slice. Do not infer hostile-input safety from fixture coverage. | Format adapters produce decoded engine/level/resource structures and sit before Watch/runtime binding. Native `formats.rs` may be mirrored into browser renderer-core; inspect imports before changing it.
| Cache and durable data boundary | `src/cache_manager.rs` explicitly limits destructive actions to generated caches; cache entry operations acquire manager/entry locks and reject active entries. Documentation and API routes require explicit confirmation for remove/clear. Queue history, profiles, settings, sources and rendered outputs are outside cache deletion. No destructive path was invoked. | Medium: source and nearby locking helpers inspected, but cache-specific tests and failure injection were not run. Cross-process contention and crash recovery remain unverified here. | Cache manager owns regenerable data only. It must not be expanded to user-authored projects, settings, source assets, or retained output.
| Desktop project state and import/export | In `src/gui.rs::open_project`, a valid project is retained for inspection even if profile/config resolution fails; resolved inputs are still installed and a repair error is surfaced. Open failure leaves the existing project assignment untouched. Save serializes an active chart snapshot before writing, reports project-save and recent-list failures separately, and updates `project_path` only after project save succeeds. Recent-list save errors during open are currently ignored (`let _ = ...`), a confirmed observability gap but not evidence of failed project loading. `src/project.rs` owns serialized project resolution; `src/chart_studio.rs` contains deterministic gzip export and overwrite-preservation tests. | High for these transitions. The GUI-specific interaction paths were not exercised; save/open UI tests and filesystem fault injection were not run. Silent recent-list persistence failure is low-impact conditional data loss of recents, and merits a bounded follow-up if desired. | Project files preserve project-owned input references and extras; GUI manages workflow/recent state. Chart export is independently testable via `chart_studio` APIs.
| Licensing integration | `src/build_info.rs` reports `License: AGPL-3.0-or-later; see LICENSE, LICENSE-EXCEPTIONS.md, and ASSET_LICENSES.md`, matching the root project license and an existing asset-notice file. The focused regression passed and the correction was committed as `b5f0c11`. | High for the label and file reference. No legal conclusion is made; release packaging inclusion of every notice was not validated. | Build metadata, installation docs, About UI, and package manifests should name applicable project and asset license documents; third-party obligations remain component-specific.

## Sonolus Watch runtime and VM audit

Inspected `src/runtime.rs`, `src/watch_runtime.rs`, `src/watch.rs`,
`src/watch_block_policy.rs`, `src/watch_memory_address.rs`,
`src/watch_diagnostics.rs`, and the browser shared-source mirror under
`web/crates/renderer-core/src/upstream/`. `web/crates/renderer-core/UPSTREAM.md`
and `src/upstream/` describe the shared-source boundary; the browser has
additional adaptations and test coverage in `runtime_browser_tests.rs`.

| Area | Source evidence and assessment | Confidence / gap | Reuse guidance |
|---|---|---|---|
| VM execution and memory | `src/runtime.rs` owns scalar node evaluation, Watch memory operations, temporary-memory stack ABI, compatibility policy, and bounded diagnostics. It caps execution at 5,000,000 evaluations and call depth at 2,048. `watch_runtime.rs` applies a level-size-scaled callback budget capped at 50,000,000, checks dense storage allocation against 256 MiB, and commits callback memory/output to the host. These are explicit renderer safeguards, not Sonolus protocol limits. | Source inspected; no defect demonstrated. Limits can reject unusually expensive but otherwise valid engine callbacks, a deliberate safety/compatibility tradeoff. Official-client comparison is unavailable. | `WatchVm` and `Memory` are portable but coupled to the operation table and host context. Preserve stack/pointer layout and binary32 storage behavior when reusing or changing them. |
| Lifecycle and scheduler | `WatchRuntime` binds entities, computes spawn/despawn times, preprocesses, then runs update-spawn, terminate/initialize transitions, sequential updates, and parallel updates (`src/watch_runtime.rs`, lifecycle methods around lines 1500?1825). Parallel execution uses isolated callback memory views and ordered commit; callbacks requiring ordering can be rerun serially. | Native characterization exists, including `tests/watch_scheduler.rs` (10 tests), `src/watch_runtime.rs` unit tests, and broad `tests/m0.rs`. This is not proof of official-client ordering equivalence for all engines. No concrete ordering defect found in source review. | Reuse the host lifecycle as a unit; do not independently parallelize callbacks without preserving write permissions, deterministic commit order, and fallback behavior. |
| Callback effects and termination | Callback outputs carry scheduled life changes, effects, looped-effect stops, particle destruction, display commands, and debug events; frame reports retain these outputs. Termination is invoked for leaving active entities before entering entities initialize. | Inspected source, but no new lifecycle/failure-injection regression run here. Entity callback error propagation and effect edge combinations deserve targeted fixtures if a defect is reported. | Treat callback output as an ordered frame transaction. Consumers should apply outputs only after evaluation and respect returned ordering. |
| Diagnostics and memory reporting | Runtime diagnostic target selects one entity/stage; VM diagnostic buffers are bounded. Browser worker export reports renderer Wasm memory and optional JS heap data, with queue counters and watchdog warnings (`web/src/lib/renderer/worker-export.ts`). | No confirmed defect. Browser `performance.memory` is optional and platform-specific; reported Wasm linear memory/heap values are not total process memory. Native/browser diagnostic parity is not established. | Diagnostics are observability aids rather than allocation guarantees; retain the distinction between linear-memory size and process working set. |
| Tests and overlap | `tests/watch_scheduler.rs` focuses scheduler traces; `tests/m0.rs` includes broader Watch integration; runtime and watch-runtime unit tests cover VM semantics, memory bounds, lifecycle, and parallel fallback. Browser `runtime_browser_tests.rs` is separate; fixture smoke tests cover real packaged data. The native baseline inventory above records 10/10 scheduler and 139/139 `m0` tests. | This slice did not rerun these broad suites or browser tests. Unit and fixture coverage overlap at some behavioral boundaries but neither is redundant by name alone. No browser/Wasm result is claimed. | For lifecycle changes, run focused scheduler tests plus the affected runtime test and browser counterpart where the mirrored implementation is involved; use `m0`/fixture smoke for integration. Avoid rerunning unrelated media/export checks. |

No actionable Watch defect was demonstrated in this source audit. Remaining evidence gaps are official-client runtime parity, broader browser/Wasm qualification, and failure-injection coverage for callback lifecycle/output application. These are unresolved verification limits, not confirmed bugs.

The build-info label correction is committed as `b5f0c11`; its focused test
passed. The Watch scheduler regression command
`cargo test --locked --test watch_scheduler` passed 10/10 on Windows. The
runtime audit found no confirmed defect, and no runtime implementation was
changed. Notice inclusion in actual packaged artifacts remains unverified.
GUI recents persistence reporting is a separate small reliability
improvement; current evidence establishes only that its error is discarded,
not that data loss occurred in normal operation.

## Frame rendering, presentation, audio, and media audit

This slice inspected the native frame path (`src/render.rs`, `src/offline.rs`,
`src/gpu_render.rs`), UI and particle composition (`src/render_ui.rs`,
`src/particles.rs`), the native offline effect mixer (`src/audio.rs`), and
video/MV export (`src/video_export.rs`, `src/export_mv.rs`,
`src/export_timeline.rs`). Browser parity was reviewed at the integration
boundary only; it is not a browser qualification.

| Area | Source evidence and assessment | Confidence / gaps | Reuse guidance |
|---|---|---|---|
| Frame generation and CPU/GPU | `RenderConfig::render_frame` aligns requests upward to the configured global frame (`src/render.rs`); `render_frames` sorts checkpoint requests by global index and advances a shared `FrameSession`. The session evaluates Watch and produces prepared display draws before backend rasterization (`src/offline.rs`). `gpu_render.rs::render_display_list_rgb*` keeps entity execution, transforms, and ordering on CPU and uses a cached wgpu device/pipeline/atlas path for pixel work. The embedded WGSL uses inverse bilinear mapping, explicit atlas-clamped texel loads, and blend/mask/lightweight sampling flags. No defect was demonstrated. | Source and available unit tests inspected; not every test run in this slice. GPU adapter availability and driver-specific pixel variance remain environment dependent. Existing CPU/GPU fixtures use tolerance comparisons; they do not prove exact cross-device identity. No benchmark was run, so no performance conclusion is made. | `FrameSession` is the stateful Watch-to-frame boundary; prepared draws are the backend-neutral boundary. Reuse the rasterizer only with compatible prepared draw semantics, atlas identity/lifetime, and established tolerances. Keep deterministic CPU output as reference. |
| GPU resources and shaders | Native `gpu_render.rs` owns device initialization, shader/pipeline setup, bind groups, texture upload/cache, and readback. Cache identity includes source/content and atlas geometry (see `AtlasIdentity`); rendering is offscreen and read back to CPU-owned RGB output. Shader and Rust parameter layouts are paired. No resource leak or stale-cache defect was established by inspection. | No forced device-loss, allocation-failure, or concurrent cache stress run. Backend selection and fallback behavior depend on platform/device support. Shader behavior is exercised on available GPU only. | Keep GPU resource handles scoped to the renderer/cache; do not expose wgpu objects as the reusable interface. Texture addressing and linear/lightweight interpolation choices affect pixels and are compatibility-sensitive. |
| HUD/presentation and particles | `render_ui.rs::render_gameplay_ui` resolves configured/default UI state and composes isolated custom groups, fixed gameplay elements, overlays, and watermark layers into the frame. `particles.rs::render_instances[_traced]` builds particle sprite draws from Watch-produced instances and deterministic trace/hash data; those draws feed the same prepared raster path. No concrete composition-order defect found. | Existing UI/particle unit tests are broad but this slice did not rerun their full modules. Pixel fixtures do not cover all profile combinations, custom assets, malformed data, and GPU drivers. | UI profile parsing/state resolution and particle draw generation can be reused separately from rasterization. Preserve layer order, coordinate/aspect conversion, alpha/blend behavior, and Watch event ordering. |
| Native effect audio | `audio.rs::mix_effects_wav_with_pcm_hash` resolves declared clip IDs, decodes clips through FFmpeg with a bounded shared decoded-PCM cache, resamples/interpolates to output rate, places scheduled events on the export timeline, and pairs loop starts/stops by instance ID. Missing resource bindings/payloads are warned and skipped; malformed/non-finite event parameters fail. Output includes WAV and stable PCM hash, intentionally avoiding codec-byte determinism claims. | Unit tests cover play/loop requests, bindings, cache behavior, and deterministic PCM. Native live playback and end-to-end synchronization against real devices were not established here; wall-clock output device latency is outside offline PCM timing. No confirmed mixing defect. | Mixer accepts Watch events and effect assets and returns offline PCM, independent of UI/audio-device playback. Retain event timestamps, loop instance pairing, channel conversion, and declared clip binding rules. |
| Video/MV composition and encoding | `video_export.rs::export` coordinates frame workers, ordered frame consumption, FFmpeg encoding, progress/cancel/error propagation, and temporary output lifecycle. `export_mv.rs::MvDecoder::at_watch_time` selects timestamped MV frames against `ExportTimeline`; MV video audio is intentionally not decoded, while chart/effect audio is mixed through the audio path. Native frame timing uses global frame indices; MV selection uses the canonical timeline. | Tests in these modules cover timeline boundaries, FFmpeg fixtures, cancellation, worker/encoder errors, and output preservation, but this audit did not run the broad integration/export suite. External FFmpeg availability/version and platform process behavior remain variables. No confirmed lifecycle defect was found. | `ExportTimeline` is the shared timing contract; MV decoding, Watch rendering, audio mixing, and mux/encode are separate consumers. Keep frame PTS and audio timeline derived from the same config and propagate child-process failures with context. |
| Browser media pipeline | Browser implementation uses renderer-core/WASM, `web/src/lib/renderer/webgpu.ts` and WGSL shaders for GPU draws, and worker/export modules (`offline-export.ts`, `ffmpeg-export.ts`, `mv-frame-source.ts`, `offline-audio.ts`) for frame/audio assembly and FFmpeg WASM encoding. This slice did not trace every browser cleanup/error branch. | No browser test/build was run here. Browser GPU limits, worker termination, memory budget, and FFmpeg WASM failure behavior remain unqualified by this audit. | Browser worker API and core/WASM frame boundary are reusable within browser environments; do not assume native wgpu or subprocess lifecycle semantics transfer to browser workers. |

No actionable defect was confirmed in this slice. Test names and coverage can be located with `rg -n '#\\[test\\]' src/gpu_render.rs src/audio.rs src/video_export.rs src/export_mv.rs src/particles.rs src/render_ui.rs`; targeted test recommendations are native module tests for mixer, GPU/raster, and particle/UI changes, and export-specific tests in `video_export`/`export_mv` for media lifecycle changes. This is source audit evidence, not full native/browser qualification. A separate reproducible check should include available GPU fixtures and FFmpeg-backed export tests on the target platform; no benchmark or cross-platform claim is made.

Targeted native verification for this slice passed on Windows: `cargo test --locked --lib audio::tests` (14 passed), `cargo test --locked --lib gpu_render::tests` (9 passed), and `cargo test --locked --lib video_export::tests` (11 passed, 2 ignored). The ignored cases are explicitly marked as real FFmpeg export integrations requiring an explicit current-toolchain run. The build emitted the existing `rc.exe unavailable` metadata warning and a dead-code warning in `gpu_render.rs`; neither failed the tests. Particle/UI module tests and browser/WASM checks were not run.

### Follow-up HUD, particle, and real-export verification

Follow-up native checks completed on Windows. `cargo test --locked --lib particles::tests` passed 10/10. `cargo test --locked --lib render_ui::tests` passed 57 tests with 1 ignored local reference-calibration capture (`capture_combo_reference_calibration`, which requires requests/captures under `target/combo-calibration`).

Both real export integrations were explicitly run with `--ignored --exact --nocapture`, using existing local dependencies and checked-out `TestingSuite` fixtures. The engine ZIP, skin package, and Baumkuchen chart paths required by the tests were present. FFmpeg 9.0.2 and ffprobe were available in the local WinGet installation; the integration helper resolved `C:\Users\Admin\Documents\GitHub\addons\ffmpeg.exe` and `ffprobe.exe` from its shared-addons location. `real_automatic_ap_chart_export_contains_gameplay_ui` passed in 44.36 seconds. `real_optional_score_count_chart_export` passed in 137.55 seconds and logged displayed score 63,747 versus authoritative score 64,656; this is the test?fs optional displayed-score behavior, not a failed score assertion. Each test generated its expected MP4 under ignored `target/acceptance-output`; no tracked media or source files were changed. These are Windows/local-fixture results and do not establish cross-platform export behavior.



# Browser frontend stabilization audit

This audit records the active first-party browser application and its test
boundaries. It is an evidence map, not a claim of complete browser or Sonolus
conformance. It follows the maintenance scope in [GOAL.md](GOAL.md).

## Runtime map

- `web/src/routes/+layout.ts` disables SSR and enables prerendering; the static
  client resolves host-specific layouts in `web/src/lib/routing/site.ts`.
  `web/src/routes/(site)` contains the site pages and `web/src/routes/(sonolus)`
  contains the Sonolus-compatible server routes. Route and server behavior is
  exercised by `web/tests/routing.test.ts` and `web/tests/server.test.js`.
- `web/src/lib/renderer/client.ts` is the page-side request/reply client. It
  owns one module worker, correlates requests by numeric IDs, transfers input
  file buffers and exposes `dispose()` and `cancelPending()`.
- `web/src/lib/renderer/renderer.worker.ts` serializes commands through a
  promise queue and owns the WASM `RendererSession`, `MvFrameSource`, optional
  `WebGpuRenderer`, and reusable CPU presentation buffers. WASM is loaded from
  the app base path. WebGPU is selected when available and usable; failures
  are recorded and rendering falls back to CPU. `lose_device` is a recovery
  diagnostic hook. A fresh worker is the full session reset boundary.
- `web/crates/renderer-wasm/src/lib.rs` exposes `RendererSession`. Its
  `evaluate_frame` clears the previous packet before evaluation and stores a
  successful packet; raster and presentation operations consume that packet.
  The `renderer-core` workspace mirrors selected root Rust modules; inspect
  `web/crates/renderer-core/src` imports before changing either copy.
- Browser export is coordinated by the singleton
  `web/src/lib/renderer/export-manager.ts`, run in
  `web/src/lib/renderer/export.worker.ts` and `worker-export.ts`, and uses a
  separate renderer worker. The page performs audio decoding because
  `decodeAudioData` is unavailable in dedicated workers. Export can use WebCodecs
  and WebM muxing, FFmpeg fallback, OPFS temporary files, and an optional file
  handle. Cancellation aborts the worker job and has a five-second termination
  timeout; a quiet-worker watchdog is diagnostic and does not cancel work.
- `web/src/lib/renderer/mv-frame-source.ts` owns MV demux/decode and closes
  replaced frames and decoder inputs. `web/src/lib/renderer/webgpu.ts` owns
  textures, buffers, targets, and readback slots and destroys them on cache
  invalidation/device reset. Export cleanup is in `worker-export.ts`,
  `ffmpeg-export.ts`, `webm.ts`, and `pcm-spool.ts`.

Reusable boundaries for another browser client are `RendererWorkerClient`, the
`RendererSession` WASM API, `WebGpuRenderer`, the pure offline timeline/audio
helpers, and the media mux/export helpers. The worker protocol and GPU prepared
frame JSON/binary layout are internal implementation interfaces; consumers
should not assume they are stable public APIs without a separate compatibility
decision.

## Test inventory and coverage

`web/package.json` defines `npm test` as Node's built-in test runner over
`tests/*.test.ts` and `tests/*.test.js`. The current inventory is:

- `audio-effects.test.ts`: Watch effect scheduling, offsets, loops, volume,
  and async decode ordering.
- `bundled-assets.test.ts`: cache, hashes, update behavior, and fallback.
- `client.test.ts`: Sono API URL validation, HTTP/schema/network errors, and
  request timeout behavior. It does not instantiate `RendererWorkerClient`.
- `export-progress.test.ts`: lifecycle telemetry, ETA and watchdog semantics.
- `ffmpeg-input-budget.test.ts`: projected input memory limits.
- `mv-frame-source.test.ts`: MV fit geometry and metadata handling.
- `offline-export.test.ts`: timeline arithmetic, PCM mix consistency, WebM
  container behavior, and temporary spool cleanup.
- `routing.test.ts`, `server.test.js`: host routing and standalone server/deep
  links.
- `browser-renderer.ts`, `browser-phase-two-readback.ts`,
  `browser-mv-parity.ts`, `browser-export.ts`, and
  `presentation-pack-browser.ts` are browser harnesses, not selected by the
  Node test glob. Package scripts expose browser checks, export diagnostics,
  Firefox and presentation checks.

At the time of this initial browser audit, the Node suite was run directly with
`node --experimental-strip-types --test tests/*.test.ts tests/*.test.js`:
43 passed, 0 failed, 0 skipped. The `npm test` and `npm run check` entrypoints
were blocked before execution by the installed NVM shim (NVM4306: npm script
not trusted). This is an environment/tooling block, not a product test result.
Svelte type checking therefore remains unverified in this audit. Browser
harnesses, full production build, actual browser GPU/CPU parity, WASM rebuild,
and native/WASM mirror checks were not run here.

Tests cover helper-level audio/export logic, routing, server behavior, and
selected browser harness scenarios. They do not establish comprehensive
worker lifecycle or UI state coverage. In particular, the Node test suite
does not instantiate `RendererWorkerClient` to test startup failure, pending
request rejection on worker error, renderer-client disposal, cancellation
while a request is queued, or route-navigation cleanup. The native GUI worker
panic/recovery regression (`gui::tests::worker_panic_preserves_payload_origin_and_allows_recovery`)
is a separate native check and passed in the release run. These remain browser
client/lifecycle coverage gaps, not confirmed defects. Dedicated real-browser
runs are needed to validate browser resource behavior.

## Lifecycle and compatibility observations

Confirmed source behavior:

- `RendererWorkerClient.dispose()` terminates the worker and rejects requests
  currently in its pending map. The worker's `onerror` rejects and clears the
  map, while `cancelPending()` posts a cancellation epoch marker. `send()` does
  not catch a synchronous `postMessage` exception; whether that can strand a
  request depends on browser/transfer state and is not established as a
  reproducible defect here.
- Renderer worker requests are serialized, and cancellation increments an
  epoch checked by render work. Session memory and cached state live for the
  worker lifetime. UI bitmap outputs are transferred; worker-side pending
  bitmaps are closed on request failure. GPU resources have explicit destroy
  paths. This does not substitute for checking every caller's client lifetime.
- Export manager is intentionally module-scoped across route navigation.
  `finish()` terminates its worker, clears timers and unload protection, and
  attempts removal of its named OPFS temporary file. The export worker finally
  disposes the renderer, MV source, encoders and spool resources. Page reload
  or close interrupts a browser export, as its source comment states.
- WASM API consumes and returns typed arrays/JSON and reports Rust errors as
  `JsValue`. `gpu_instance_data_ptr/len` exposes a pointer into WASM memory;
  callers must copy/read it before any call that can mutate/reallocate that
  vector. Binding validation scripts and generated binding files define a
  compatibility boundary that must be checked after WASM changes.

No production defect was confirmed by this documentation audit. No application
code or generated artifact was changed. A possible audit follow-up is to map
all Svelte renderer client owners to `dispose()` calls and exercise worker
startup/error and GPU loss paths in real browsers before considering code
changes. Any confirmed defect should receive a focused regression test before
the smallest fix where practical.

## Validation commands

From `web/`, the project-supported commands are `npm test`, `npm run check`,
`npm run renderer:wasm`, `npm run build`, and the browser scripts listed in
`package.json`. For Rust/WASM changes, also inspect mirrored upstream imports
and use the workspace validation documented in [DEVELOPMENT.md](DEVELOPMENT.md)
and [OPERATIONS.md](OPERATIONS.md). A successful Node test run alone does not
qualify the Svelte build, generated WASM bindings, WebGPU, CPU/GPU parity, or
browser media support.

## Follow-up browser verification (2026-12-21)

- Invoked `svelte-kit sync` and `svelte-check` through the installed `node.exe`
  directly (Node v26.8.2), bypassing the NVM `npm` shim. Svelte config loading
  reached esbuild, which reported `Cannot read directory "../../../..": Access
  is denied` and could not resolve `web/vite.config.ts`. The check invocation
  repeated a denied parent-path read and was stopped after it did not progress.
  Type checking remains unverified; this run points to environment access, not
  a diagnosed source error.
- Retried the same direct Node commands with escalated filesystem access:
  `svelte-kit sync` passed, then `svelte-check --tsconfig ./tsconfig.json`
  completed with 0 errors and 0 warnings. This supersedes the earlier blocked
  type-check result above; the sandbox-only failure is not a current check
  failure.
- `node scripts/validate-renderer-bindings.mjs static/renderer-wasm` passed:
  all 32 frontend `RendererSession` methods matched generated declarations and
  WASM exports, and the generated bindings instantiated successfully. This
  validates current checked-in/static artifacts, not a fresh compilation.
- `wasm32-unknown-unknown` is installed; `cargo` and `wasm-bindgen` are
  available on PATH. The existing Rust WASM output and static browser WASM are
  present. A fresh `renderer:wasm` build was not run because its script
  regenerates files under tracked `web/static/renderer-wasm`; freshness/build
  compatibility remains unverified.
- Browser harness sources are present, but browser checks were not executed in
  this follow-up. They create verification bundles/reports and require a
  suitable installed browser plus workload fixtures. No claim is made about
  optional fixture availability or actual browser behavior. This historical
  slice limitation is superseded for selected jobs by the exact-source release
  report at the end of this ledger; the broader device/browser matrix remains
  unqualified.

## Build scripts, packaging, CI, notices, and remaining audit map

This review inspected `.github/workflows/ci.yml`, `.github/workflows/release.yml`,
`scripts/build-linux.sh`, `scripts/package-windows.ps1`,
`scripts/generate-third-party-notices.py`,
`scripts/generate-third-party-notices.ps1`,
`scripts/smoke-test-windows-package.ps1`, `web/scripts/package-web-release.mjs`,
and `web/scripts/smoke-web-release.mjs`.

### Workflow dispatch and qualification coverage

The proposed `gh workflow run ci.yml --ref refactor -f comprehensive=true`
dispatch is routed through the `workflow_dispatch` input in `ci.yml`. The
classifier treats `comprehensive=true` as `ALL`, enabling integration plus
native and browser scopes. This dispatch runs pinned resource verification and
bundling, Windows formatting/build/library tests/localization validation,
Linux focused resource/compatibility tests plus package smoke, WASM generation
and binding validation, and the Ubuntu and Windows browser production checks.
`validation-summary` rejects failed applicable jobs while allowing skipped
jobs. Neither this dispatch path nor its workflow permissions call the
publisher in `release.yml`; artifacts may be uploaded, but no release/tag is
created.

Pull requests also classify changed paths and always reach
`validation-summary`. PRs targeting `dev` or `main` classify as integration;
other PRs run scoped fast or docs checks. Workflow edits force native/browser
integration. The PR classifier fetches its base branch from `origin` and
compares `origin/$base...$GITHUB_SHA`; this is plausible for same-repository
PRs but was not exercised against a fork PR in this review. No Actions run was
started here.

Comprehensive CI dispatch is not equivalent to release qualification. The
reusable CI Windows job runs `cargo test --locked --lib --no-fail-fast`, and
the Linux job runs focused NSE, subtitle, packaging, and executable checks; it
does not run the full generic Rust integration suite. By comparison,
`release.yml` runs `cargo clippy --locked --all-targets` and
`cargo test --locked --no-fail-fast` on Windows. Thus comprehensive dispatch
covers the platform build/package and browser production paths, but leaves
some release-only test/lint coverage out. This is an explicit coverage limit,
not evidence of a defect. The pre-existing ignored media, private-corpus, and
manual-calibration tests described above remain outside ordinary CI.

### Package and licensing evidence

`build-linux.sh` builds the Linux executable, stages runtime assets and the
presentation pack, copies `LICENSE` and `ASSET_LICENSES.md`, generates Cargo
notices, and produces archive/checksum/manifest outputs. CI and release smoke
checks require the root asset terms and embedded presentation terms in the
archive. `package-windows.ps1` stages installed and portable trees, copies the
same project/asset notices, generates `THIRD_PARTY_NOTICES.md`, and the
Windows smoke script checks the package contents. The web package embeds
`LICENSE`, `ASSET_LICENSES.md`, dependency license files, and a generated
`THIRD_PARTY_NOTICES.md`; `smoke-web-release.mjs` checks the resulting archive.
The optional FFmpeg preparation path separately copies GPL-2.0 and Mediabunny
MPL-2.0 notice texts. These boundaries keep `AGPL-3.0-or-later` (and `LICENSE-EXCEPTIONS.md`) scoped to first-party
material and retain component-level terms; no legal clearance is implied.

On this Windows host, `python scripts/generate-third-party-notices.py
--target x86_64-pc-windows-msvc --output target/stabilization-third-party-notices.md`
completed and enumerated 255 locked Cargo registry packages. The generated
file contained the expected notice header and `wgpu` entry. The
`scripts/verify-sono-overlay-reference.py` source/license hash check passed.
Actionlint 1.7.12 passed against both `.github/workflows/ci.yml` and
`.github/workflows/release.yml`. The configured NVM shim had no active Node
version, so the release packaging check was run directly with Node.js 24.20.0:
`node scripts/package-web-release.mjs v1.0.3` followed by
`node scripts/smoke-web-release.mjs target/distribution/web/Sono-Renderer-1.0.3-web-node.zip`.
Both passed. This validated packaging of the existing production `build/`
tree and archive smoke checks; it did not rebuild WASM or the browser
production bundle, and it is not release qualification. The package contains
the checked-in precompiled renderer WASM and generated JS bindings only.
No native Windows or Linux release archive was produced in this review.

The notice generator and archive checks establish that distribution records
are present; they do not grant or establish legal clearance. Existing
third-party asset terms, attribution, and package notices are unchanged. The
vendored `third_party/sono-overlay` historical source fixture is marked
AGPL-3.0, test-only, and excluded from release packages; its README records
its upstream commit and credits. The scoring code in the native and browser
renderer is treated in this work as an independent replacement, and the
preserved fixture/source checks protect the historical reference bytes. Those
safeguards and behavioral comparisons do not resolve whether every legacy
adaptation provenance obligation has been met. The independent scoring
replacement's numerical and discrete behavior was compared with the preserved
legacy baseline; that comparison is not a legal opinion or clearance of the
legacy implementation or its provenance. Retain the separate provenance
review as unresolved.

### Audit coverage and remaining evidence

The source audits below cover the job/config/workspace/history/manifest and
diagnostics family; export control/progress/media/end; updater, notifications,
onboarding, admin, localization and content hashing; project/chart studio,
cache, user-data paths and subtitles; native Watch, rendering, UI/audio/video;
and browser renderer, worker, API and server routing boundaries. They are
bounded source audits, not proof that every code path has been exhaustively
reviewed. `media_acquisition`, `media_audio`, `audio_input`,
`timeline_playback`, and `tempo_analysis` received the bounded audit below;
their tests passed as part of the release suite, but no dedicated targeted
filter or external device/service matrix was run for this audit. Deeper
failure-path review remains for
`src/project.rs` and `src/chart_studio.rs` serialization/import/export,
`src/subtitles.rs` archive extraction and external-tool handling,
`src/cache_manager.rs` cross-process recovery, and `src/store_paths.rs`
packaged-resource relocation. `src/gui.rs` project/recent-state transitions
have targeted source observations but no UI or filesystem fault-injection
exercise. Browser `web/src/lib/renderer/client.ts` has Node tests for worker
error, disposal, and recovery behavior, but not broad real-browser lifecycle
coverage; WebGPU device-loss remains unverified across browser/driver
combinations. These are audit and verification gaps, not confirmed defects.
Any external-developer claim should distinguish documented interfaces from
subsystem-by-subsystem audit completion.

### Updater, notifications, admin, localization, hash, and Sono-Server API audit

Focused Windows checks passed: `cargo test --locked --lib
nse_updater::tests` (7 passed), `notifications::tests` (17 passed),
`onboarding::tests` (6 passed), `admin::tests` (16 passed),
`localization::tests` (4 passed), and `content_hash::tests` (2 passed).
The build emitted the existing `rc.exe unavailable` version-resource warning,
`C:\Users\Admin` canonicalization warning, and an unrelated dead-code warning.

`nse_updater` keeps mutable updates under the user data root and treats
application-bundled resources as immutable. It verifies manifest identity,
archive size and SHA-256, upstream integrity where available, and rejects
unsafe tar paths/types while bounding downloaded and expanded data. Embedded
fallback writes are same-directory atomic replacements. Tests exercise
fallback selection, integrity mismatch, prerelease comparison, and traversal
rejection. Network update/download behavior, crash/power-loss behavior, and
hostile concurrent modification remain untested; no defect was demonstrated.

Notifications tolerate malformed/future config by disabling delivery and
recording diagnostics, bound queue submission, isolate backend failures and
panics, validate destination/template inputs, escape platform payload text,
and use bounded Discord retry/rate-limit delays. Credentials are redacted in
diagnostics. The reviewed tests use fake backends or unavailable-command
paths; successful external Discord and OS notification delivery is not
qualified. Onboarding state uses versioned preferences and preserves
unsupported schemas as errors rather than silently resetting. Migration,
first-run, skip/reset, and completion persistence tests passed; abrupt-write
failure and multi-process preference access were not exercised.

The admin service defaults disabled and loopback-only, rejects hostnames for
bind configuration, and requires strong token plus both TLS files for remote
binding. Routes use bearer authorization, loopback Host validation, browser
security headers, bounded list/log responses, and redaction. Config saves
validate before replacement and update in-memory state after persistence.
Tests cover binding failure, auth, host guard, routes, config, and local
frontend delivery. They do not exercise remote TLS handshakes, adversarial
HTTP load, or lock poisoning; the admin configuration update route persists
settings but does not itself restart/rebind the already running listener.
That is the observed interface behavior, with runtime reconfiguration
semantics unverified rather than a demonstrated defect.

Localization embeds bounded registries/catalogs, rejects duplicate JSON keys,
validates release catalog completeness and placeholder parity, falls back to
English for runtime-invalid catalogs, and keeps locale out of render identity.
System font loading is optional and limited to known host paths. Hashing uses
streaming SHA-256 and standard empty, short, and multiblock vectors passed;
file hashing reports I/O errors with path context. No defect was demonstrated.

The web API client validates its HTTP(S) or root-relative base URL, rejects
credentials/query/fragment, uses an abort timeout and `redirect: error`,
classifies HTTP/network/timeout/response failures, and validates server info
with the shared schema. Browser client construction makes no import-time
request; server configuration is private and schema-parsed. The Sonolus
catch-all route and request hooks were inspected as routing boundaries; this
slice did not inspect every legacy route handler or exercise requests against
a live Sono-Server. `npm test` and `npm run check` were blocked at that time by
the installed NVM shim. The later exact-source release harness passed
web-unit and web-check, superseding that limitation for those commands; it
does not establish live external service behavior.

### Serialization and persistence follow-up

### Job production and reproducibility audit

Focused Windows checks passed: `cargo test --locked --lib
job_manager::tests` (10 passed), `render_manifest::tests` (6 passed),
`render_history::tests` (5 passed), `export_control::tests` (3 passed), and
`workspace::tests` (11 passed). Builds reported the existing unavailable
`rc.exe` version-resource warning and an unrelated dead-code warning.

`job_config` bounds worker count to 1..=8 and defaults to one worker. The job
manager validates config and output reservations, snapshots submitted config,
uses priority aging, merges queue state between GUI/CLI managers, and persists
cancellation, terminal results, attempts, and history acknowledgment. Startup
recovery does not infer successful completion without confirmation. Cancellation
is cooperative for renderer work and terminates/reaps registered media child
processes. Staging cleanup paths use best-effort deletion; deletion failures
can leave temporary output behind and are not surfaced. No reproducible
incorrect state transition was established. Multi-manager races beyond the
included merge/cancel test and abrupt process termination during publication
remain unverified.

Workspace preferences use versioned serde data, migrate legacy layout, reject
future schemas and invalid shortcuts, and save through a synced temporary file
and replacement. UI workflow fallback preserves stored IDs. History writes
immutable per-attempt records, validates IDs/schema, isolates corrupt entries
as issues, redacts token-like config references, and applies retention while
preserving pinned entries and failures. Diagnostics sanitize text and use
atomic writes; no dedicated `render_diagnostics` test filter was run in this
slice. Manifests validate schema and hashes, preserve unknown fields while
blocking exact-reproduction claims, distinguish missing/mismatched inputs,
redact app-only config, and support relocation through content identities.
Manifest tests cover round trips, future fields, path relocation, missing and
changed inputs, and comparison categories. Atomic replacement durability on
Windows power loss and hostile concurrent modification of source files during
hashing were not exercised.

`ExportControl` shares cancellation state and warnings and its tests confirm
child-process reap on cancellation. Export progress validates completion
accounting and exposes bounded progress data; export media delegates duration
and BGM preparation to FFmpeg helpers; `export_end` defines chart-end data.
These small modules did not have dedicated tests selected beyond control;
actual FFmpeg execution remains covered only by optional/ignored integration
tests. This audit found no demonstrated defect in the reviewed paths. It does
not establish real-media export reliability, Windows crash durability, or
complete lifecycle coverage.

### Media input, playback, and tempo audit

The bounded source review covered `src/media_acquisition.rs`,
`src/media_audio.rs`, `src/audio_input.rs`, `src/timeline_playback.rs`, and
`src/tempo_analysis.rs`. These modules define separate boundaries: yt-dlp
acquisition publishes a validated local file; PCM/WAV helpers inspect media;
CPAL capture writes recoverable WAV takes; timeline playback uses FFmpeg
streams and CPAL's output clock; tempo analysis streams a reduced onset
envelope and stores versioned source-hash-keyed results. They do not change
Watch scoring or renderer frame semantics.

`media_acquisition` pins a managed yt-dlp version/hash, disallows ambient
plugins/config, bounds URL/metadata/tool and diagnostic data, rejects
playlists/live input, stages downloads under the destination, probes actual
streams, and publishes generated filenames after validation. It uses child
process APIs and explicit cancellation. Network availability, upstream site
changes, hostile concurrent destination edits, and real service behavior are
not established by deterministic tests. `audio_input` requires explicit UI
capture, validates finite nonnegative timeline positions, bounds its writer
queue and WAV size, stores partial-take metadata atomically, and offers
bounded recovery scans. Existing tests cover recoverable file writes and
safe enumeration with unavailable devices or permission, but do not qualify
physical capture hardware or long-running backpressure. `media_audio`
validates PCM WAV format and bounded waveform summaries; malformed media and
all codec/container variants are not exhaustively fuzzed. `timeline_playback`
couples decoder child/reader lifetimes to a bounded audio queue and CPAL
callback clock; real-device timing, FFmpeg build differences, and forced
process termination remain unverified. `tempo_analysis` hashes inputs
cancelably, streams a bounded-rate onset envelope, caps duration/cache entries,
versions cache keys by detector parameters, and labels confidence heuristic
rather than probability. It does not establish musically correct BPM for
arbitrary material.

No defect was demonstrated by source inspection or the passing current native
suite. This run did not separately execute module-filtered commands, physical
audio capture, yt-dlp network acquisition, or complete FFmpeg/codec
combinations. Treat this as bounded audit evidence, not end-to-end media
qualification.

Focused Windows tests passed: `cargo test --locked --lib project::tests`
(14 passed, one ignored real FFmpeg render), `cargo test --locked --lib
chart_studio::tests` (14 passed), `cargo test --locked --lib
cache_manager::tests` (5 passed), and `cargo test --locked --lib
subtitles::tests` (5 passed, one ignored real FFmpeg extraction). The two
Linux whisper archive tests are target-gated and did not run on Windows. These
commands emitted the existing `rc.exe unavailable` version-resource warning;
it did not affect library tests.

`src/project.rs` bounds project files to 16 MiB, validates/migrates after
decode, serializes a copy with paths relative to the destination directory,
and atomically replaces via same-directory temporary file. Tests cover schema
migration/future-schema refusal, unknown-field retention, project moves,
relative-path containment, and replacement behavior. `RecentProjects` defaults
on missing, unreadable, oversized, malformed, or future-schema input; saves
use atomic replacement. The GUI discards the recent-list save result after an
otherwise successful open. Since recents are optional navigation state and
project loading remains successful, no blocking project error was added. The
save flow reports recent-list failure after the primary project file has
already saved. This asymmetry remains an observability gap, not evidence of
project data loss.

`src/chart_studio.rs::export_level_gzip` validates canonical LevelData,
requires explicit overwrite, writes deterministic gzip (`mtime=0`) to a
same-directory temporary file, reparses and compares semantic data through the
production loader, then uses no-clobber persistence unless overwrite was
explicit. Tests verify deterministic bytes, round-trip of unknown data, and
that refused implicit overwrite preserves the previous file. No export defect
was demonstrated. Unix directory synchronization is explicit; Windows
power-loss durability was not tested.

`src/subtitles.rs` uses process argument APIs (no shell interpolation) for
FFmpeg, curl, and the installed Whisper runtime; runtime/model installation is
version-pinned, validates installed file types, and stages before publication.
Windows ZIP extraction caps entry count and total uncompressed size and
selects expected runtime leaf names. Linux x86-64 tar extraction bounds entry
count/expanded bytes and validates permitted symlink targets. Archive
traversal and symlink tests are Linux-only and unavailable in this run.
Transcription cache reads reject symlinks/non-files and oversized or malformed
JSON; invalid entries are treated as misses and best-effort removed. No
concrete defect found. Real FFmpeg extraction and network installer
integration remain unverified.

`src/cache_manager.rs` protects entry deletion with a store-wide OS file lock
and a per-key lock located outside the removable directory. It checks entry
type using `symlink_metadata`, refuses symlink/non-directory targets, and
keeps the manager lock through entry removal and lock-file cleanup. Tests
passed for active lease protection, independent keys, read-only inspection,
path-safe IDs, and prune ordering. Tests exercise locks in-process on Windows;
cross-process contention, forced-termination recovery, and network filesystem
semantics remain unverified, not demonstrated defects.

CLI profile/project commands route through the same validated
`ConfigProfileManager` and `RenderProject` APIs; reviewed adapters do not
implement separate persistence formats. GUI project open leaves existing
project state untouched on decode failure and retains a successfully decoded
project for inspection when profile resolution fails. No filesystem
fault-injection coverage was found for dialogs, recent-list writes, or Windows
replace failures. Storage roots have explicit platform resolution; the
Windows portable marker has a Windows-only test, but was not separately run
here, and packaged executable relocation was not exercised.

### Harness qualification correction (2026-12-21)

The private Windows report for source `3666e8e5b3714ef2da7b9b97def165d608822fd5`
recorded all 10 release harness jobs passed, including the native GPU render
unit tests (9 passed), the worker panic/recovery test
(`gui::tests::worker_panic_preserves_payload_origin_and_allows_recovery`),
and seven-chart native/WASM differential. There is no
matching Linux release harness report because the local private chart/engine
fixtures were not available there; cross-platform release certification stays
unverified.

A later targeted clean-source run after the isolated-build correction passed
web-unit (43 passed), web-check, fresh WASM generation, seven-chart native/WASM
parity, and production web packaging. The package was built from a disposable
source archive with fresh bindings, and all five packaged binding SHA-256
values matched the newly generated stage. The `9ca36f5` report records this
separate packaging check. The final exact-source report below also runs the
isolated package path: it archives the reported Git revision, stages bindings
from that run's fresh WASM job, replaces the archived static inputs, builds,
validates the packaged interface, and records all five packaged binding
hashes. The harness verifier self-test uses synthetic temporary fixtures, so
it runs without private `TestingSuite` files while still rejecting missing or
modified local fixture bytes during real report verification.

### Exact-source Windows release qualification (2026-12-21)

The final local report `target/test-harness/verified-release-882d650.json`
records source `882d650f7562878b4637bfb26d16fa5d741fba00`,
`source_verified: true`, and `source_clean: true`. All ten jobs passed on
Windows 10 with Rust 1.99.0, Node 24.20.0, and npm 11.19.0:

- Native full command: `cargo test --locked --no-fail-fast` — **954 passed,
  0 failed, 17 ignored** across the listed Cargo targets. The inventory is
  971 total cases; ignored cases include three benchmarks, two explicit UI
  export integrations, one real-chart qualifier, and eleven optional/private
  library cases. See [TEST_COVERAGE.md](TEST_COVERAGE.md)
  for the per-target inventory and ignore reasons.
- Browser core: `cargo test --locked` — 295 passed; three optional fixture or
  presentation cases ignored. Web unit tests: 43 passed. `npm run check`
  reported zero errors and warnings. Fresh WASM generation, resource
  verification, production web build, and generated-interface validation all
  passed in the isolated harness workspace.
- The seven-chart native/WASM differential passed with no errors. The
  post-native-suite real-chart qualification passed for Baumkuchen,
  DISPLAYHOLIC, Horizon dreamer, Armageddon, larp 64x, exorcist, and bike.
  Baumkuchen recorded 755 scoring events, 756 frames, and zero scoring
  diagnostics in `target/real-chart-qualification/artifact.json`.
- The subsequent release scoring lookup harness passed seven trial mixes,
  exact frame-identity comparison against its linear reference, a 4x
  linear-mutant gate, and 100k/10k scaling of 1.48x against a 3.5x ceiling.
  See `target/test-harness/scoring-state-at-samples.json`. This is one Windows
  machine and workload; it is not a general performance guarantee.
- Resource verification and the web production build passed. The separate
  `web-build` job archived this exact Git revision into a disposable source
  tree, copied the fresh `wasm-build` outputs into it, built and validated the
  resulting package, and recorded all five packaged WASM/binding hashes in
  the report. This confirms packaged binding parity for this source report.

Hosted comprehensive CI run [50863718021](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50863718021)
also completed successfully on this exact source SHA. It is hosted CI
evidence, not the local private-fixture release report. There is no matching
Linux local release report: private chart/engine fixtures were unavailable
there. The local report and detailed fixture hashes live under ignored
`target/` and should not be published. The ordinary test inventory includes
deterministic seeded scoring sequences and rule/boundary checks; these are
finite property-style regressions, not exhaustive fuzzing or a formal
property-testing framework. Harness self-tests inject failures, skips,
malformed/unverified reports, watchdog termination, golden-file mutations,
and invalid benchmark values; those verify the runner's fail-closed behavior,
not product behavior. No official-client comparison, all-browser/GPU/codec
matrix, or complete subsystem audit is established. Remaining evidence gaps
and the legacy scoring provenance status above remain in force.

### Additional native module and application-entry audits

These source reviews close the remaining native module groups previously
listed only in the test inventory. They are bounded reviews of active source
at the current refactor tip; they do not turn the Windows release report into
exhaustive functional, security, performance, or platform verification. The
release run exercised the current default native suite (954 passed, 17
ignored); module-filtered verification was not repeated for these notes.

| Area | Source review and observed boundary | Evidence limits / unresolved questions |
|---|---|---|
| CLI and desktop entry points | `src/main.rs` uses typed Clap subcommands and value enums for Watch policy, execution mode, backend, priority, and export controls; adapters route into renderer, job, profile, cache, diagnostics, compatibility, and manifest APIs. `src/gui.rs::launch` initializes workspace/profile/job services and UI state; project open/save, job start/cancel, diagnostics/history/manifest, presentation and chart-authoring transitions have focused source observations and tests. GUI export panics are caught with payload context and worker recovery is tested. | The hundreds of UI interaction branches were not exhaustively traced; no interactive full-app matrix or filesystem fault injection was run. CLI parsing tests do not establish every command's end-to-end behavior. Current Linux GUI behavior remains outside the local fixture run. |
| Compatibility and Sono-GCC | `compatibility.rs` keeps its legacy JSON fields and adds explicit support categories, structural findings, resource integrity statuses, VM/GCC operation coverage, and an optional capped single-thread preprocess probe. It does not infer reachability from static graph presence or claim full engine validity. `sono_gcc.rs` compiles eligible Watch regions for the Windows native backend, caches by graph/toolchain identity, and routes ineligible operations through VM fallback; runtime cuts preserve ordered memory/effect/draw state. | The dynamic analyzer covers preprocess only and refuses inputs over fixed caps. GCC coverage depends on Windows compiler/runtime availability; no all-engine/client parity or general speed claim follows from its passing unit tests. Only the scoring-state benchmark has a current quantitative release result. |
| FFmpeg and media composition | `ffmpeg.rs` validates an ffmpeg/ffprobe pair by file and version banner; Windows resolution prefers shared add-ons then a pinned managed 8.1 archive with SHA-256 verification, an OS file lock, staged extraction and validation before activation. Non-Windows uses a matching PATH pair and does not auto-provision. `composition.rs` is a separate file-based timeline format (schema 21), bounded project/template loaders, editable media/shape/text/adjustment clips, and path/proxy identity metadata; it does not depend on Watch data. | Network downloads, hostile concurrent destination edits, all archives/codecs, crash recovery during install, and Linux package variation were not exercised here. Two real FFmpeg composition tests remain ignored; selected gameplay exports passed separately (see above). Composition UI and all media effects are not covered by those exports. |
| Performance records and profiling | `performance.rs` records workload/config/input fingerprints and renderer environment, distinguishes exclusive export wall spans from overlapping attribution, computes distributions, and stores records/reports atomically with no-clobber behavior and bounded retention. `profiling.rs` summarizes opt-in durations and pipeline overlap without implying concurrent lane times can be summed as wall time. `audio_prepass_profile.rs` is test-only instrumentation that aggregates Watch/runtime counts and stage timings at bounded checkpoints; it does not change callback/scheduling behavior. | No general renderer/profile/telemetry-overhead benchmark or memory baseline was produced by the release suite. Results remain workload-specific; nested/overlapping timings are attribution, not additive duration. The test-only audio prepass checkpoint is not production telemetry. |
| Layered regression capture | `regression.rs` provides opt-in, bounded snapshots for runtime semantics, operation counts, display/UI/particle/audio layers, RGB frames and optional media metadata; comparison reports classify semantic, pixel and timing differences separately. Capture limits cap checkpoints, resolutions, frames, pixels and timing samples. The benchmark and scoring qualification reports are separate evidence paths. | Captures and references do not prove correctness when their expected output came from this renderer. No broad golden corpus or all-engine capture campaign was run. Timing thresholds explicitly absorb noise and are not an optimization acceptance result. |
| Watermark and presentation assets | `watermark.rs` validates profiles/assets and makes moving pose a deterministic function of seed/config/dimensions/time; fixed attribution and moving protection marks have separate layers and a master switch. `presentation_assets.rs` validates package manifests and reference/hash data before resolving source assets; `skin_render_mode.rs` resolves engine preference against user choice and uses projective UV interpolation with affine fallback for degenerate/concave cases. `zip_member.rs` selects candidate basenames by declared priority and rejects ambiguous case-insensitive duplicates. | Tests cover finite arithmetic, modes, manifest/reference and duplicate-member cases; not every image/archive decoder, custom font or profile combination. Lightweight interpolation and malformed-quad fallback are implementation decisions, not independently measured official-client pixel results. Attribution/user controls are documented; no universal tamper resistance is claimed. |
| Process log and diagnostics support | `app_log.rs` installs an optional process logger only when the admin service is enabled, retains at most 2,000 records with bounded target/message text, redacts captured secret environment values, and leaves an embedding host's preinstalled logger intact. Admin diagnostics consume this process-local store separately from persistent render-job history. | Redaction catches known values, not every secret pattern or arbitrary user content. The log is in-memory process diagnostics, not durable or complete audit logging. Existing bounded/order/redaction tests passed in the native suite; no hostile-volume or secret-discovery guarantee is claimed. |

The `src/main.rs` and `src/gui.rs` review establishes routing and state
boundaries, not that every CLI command or visual interaction is correct.
Likewise, passing tests for these modules remain internal regression evidence.
Open work listed above (GUI fault injection, platform-specific FFmpeg and
audio behavior, broad Sono-GCC compatibility/performance, and omitted browser
client/device combinations) remains unresolved verification, not a confirmed
defect.

### Final bounded browser routes, API, client lifecycle, and tooling audit

This review covers the remaining active `web/src` route groups and library API
helpers, plus first-party script families. It is source evidence on current
`refactor`; it is not an exhaustive route-by-route UI test or an audit of
third-party packages.

- `web/src/hooks.ts` uses public runtime settings and the pure
  `resolveSitePath` helper to map configured personal and Sonolus hostnames,
  localhost, and unknown hosts under the configured base path. Host overlap
  and invalid local-site configuration throw. Current source deliberately
  routes recognized hosts through `/_site`; the internal `/_sonolus` route is
  an intentionally blank share-URL placeholder. This is documented behavior
  in source, not a proven missing endpoint. The catchall site page returns 404;
  unknown hosts also return 404. Site pages use explicit loaders for static
  content/levels and `LegacyContent.svelte` filters link targets to HTTP(S) or
  same-origin-root paths. There is no blanket `handle` hook or active
  application API route in this tree.
- `web/src/lib/api/client.ts` validates HTTP(S) or single-slash root-relative
  bases, disallows credentials/query/fragment, applies a positive timeout,
  rejects redirects, maps network/HTTP/timeout/schema failures to
  `SonoApiError`, and validates only a loose subset of `/sonolus/info`. The
  private server constructor reads validated private environment values; the
  browser constructor uses public configuration and makes no request on
  import. Current route pages do not call these client constructors; they are
  integration boundaries for future interface use, not evidence that a live
  browser-to-Sono-Server flow is currently exposed.
- `RendererWorkerClient` is instantiated by the renderer route and in the
  export worker. The renderer route's `onMount` cleanup removes the visibility
  listener, unsubscribes export state, pauses preview, disposes the renderer
  worker, and revokes the audio object URL. `dispose()` rejects pending client
  requests and terminates the worker; `onerror` rejects and clears pending
  requests. The Node client tests cover the separate `SonoClient` HTTP API and
  do not instantiate `RendererWorkerClient`. The browser harness
  `tests/browser-renderer.ts`, run by `scripts/browser-check.mjs`, directly
  exercises worker invalid-message and malformed-load errors, long-seek
  cancellation and subsequent recovery, CPU/WebGPU parity, GPU UI effects,
  readback, export, and device-loss fallback when WebGPU is available.
  `scripts/browser-export-check.mjs` separately includes export cancellation,
  worker restart, GPU-loss export and file/tab-switch cases. Release-harness
  browser checks passed at the exact source `882d650` as recorded above; that
  does not establish every browser/driver combination. Still unverified are
  `RendererWorkerClient` startup-error handling specifically, transfer-clone
  failure, teardown races, `postMessage` throwing synchronously, and cancel
  ordering with multiple queued requests. No defect is confirmed in these
  paths.
- Script review grouped `scripts/` and `web/scripts/` by purpose. Release and
  CI helpers classify changed paths, build/verify release evidence and package
  assets; renderer helpers fingerprint shared Rust inputs, generate WASM,
  validate generated bindings, and run native/WASM comparisons; browser
  harnesses cover renderer worker validation/recovery, CPU/WebGPU parity and
  GPU loss/readback, MV, presentation and export flows;
  NSE/presentation helpers verify pinned resources and deterministic
  packaging; FFmpeg preparation copies the pinned local core and license
  notices; other scripts package/smoke standalone web output, validate media,
  reproduce ZIP bytes, or run benchmark/reference tools. These are tooling
  boundaries, not one unit-tested API. Some intentionally write under static,
  target, artifacts, or distribution paths; generated-output checks were not
  rerun here. This is a family inventory rather than a line-by-line security
  audit of every maintenance/benchmark helper.

The exact-source release qualification row above remains authoritative for
fresh WASM generation, production build and seven-chart differential at
`882d650`; the later direct local `svelte-check` result (0 errors, 0 warnings)
corroborates type checking on the current docs-only tip. Earlier local notes
that called type checking unverified describe the failed sandboxed attempt and
are superseded by the escalated successful run. The route/API review adds no
confirmed product defect. Remaining web coverage limits are real browser and
device matrices, direct worker-client lifecycle tests, and actual use of the
API helper boundary.

An initial working-tree link scan included the ignored, untracked
`docs/archive/pre-v1.0.3-reset/` directory and reported its intentionally
historical missing targets. That did not match a clean CI checkout. The exact
workflow link validation was subsequently run over tracked Markdown files and
passed across 14 files. The ignored archive is absent from the tracked tree;
therefore the earlier local failure is superseded and does not indicate a
current docs CI failure.
