# Sono-Renderer Six-Phase Campaign Tracker

Branch policy: **`dev` only** until comprehensive final acceptance passes. Authorized release target: **`v1.1.3`** (merge `dev` → `main`, tag `v1.1.3`, run release workflow, verify published release & artifacts, then cancel watchdog timer `task-352`).

Watchdog timer: **`task-352`** (single pending timer, expected UTC wakeup `2026-12-26T13:55:25Z`). Never create duplicate timers.

Execution policy: **Concurrent dependency-aware scheduling** (max 5 active Helium workers, non-overlapping file ownership, continuous acceptance verification). Phases remain organizational categories, not serial barriers.

Status legend:
- **Verified**: Implemented and backed by actual test/CI/visual evidence.
- **Implemented but not verified**: Code landed, awaiting targeted or E2E verification.
- **In progress**: Active implementation or refactoring underway.
- **Planned**: Specified and queued; implementation not started.
- **Blocked**: Cannot proceed due to a concrete technical or external dependency.

## Phase 1 — Establish and Maintain Regression Baseline

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| AGPL-3.0-or-later migration & `v1.1.2` release | Verified | Orchestrator | Root `LICENSE`, `LICENSE-EXCEPTIONS.md`, releases, CI green | `main` `e491ffe`, release `v1.1.2` (12 assets), CI `51927186599` / `51927186479` / `51927238708` SUCCESS |
| Preview auto-engine fallback & watermark hot-update | Verified | Orchestrator | Auto-resolve engine when unset; watermark hot-update & rotated safe bounds | `dev` `ee12f62`; `watermark::` 20/20 passed |
| Extra branch cleanup (`main` and `dev` only) | Verified | Orchestrator | Delete obsolete local/remote branches | Only `main` and `dev` exist |
| Baseline formatting & targeted regression checks | In progress | Orchestrator | `cargo fmt --all -- --check` + targeted suites green per increment | `ff3a60b` passed `cargo fmt`, `typography::` 4/4, `resource_resolver::` 4/4 |

## Phase 2 — Sono-Overlay Migration, Unified Presentation & MV Background Policy

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| `Sono-Overlay` intro layout (`main2_16-9_1920x1080.object`) & embedded PNGs (`start_grad.png`, `*_bg.png`) | Verified | Orchestrator | Exact coords, decel slide/sweep, cached PNG decode | `70f6156`, `7187234` |
| Bundled `Noto Sans JP` variable font (`500`–`900`) & SIL OFL 1.1 notice | Verified | Orchestrator | Zero bitmap fallback in presentation, multilingual shaping, OFL notice | `ff3a60b`, `assets/fonts/NotoSansJP-VF.ttf`, `web/static/fonts/NotoSansJP-VF.ttf`, `third_party_licenses/NotoSansJP-OFL-1.1.txt` |
| Bounded typography/glyph/measurement caches | Verified | Helium B | FIFO cap, hit/miss stats, determinism, invalidation | `ff3a60b`, `chart_presentation::typography::` 4/4 passed |
| Intro over frozen first gameplay frame | Verified | Orchestrator | Capture frame 0 once, reuse across intro without VM re-run or double watermark | `real_chart_presentation_intro_and_ap_results_export` OK (`59.24s`), visually inspected `frozen_intro.png` |
| Pure `assets/ap.mp4` (`ap_43.mp4` 4:3) screen-blended over frozen final gameplay frame (no custom dashboard / badge) | Verified | Orchestrator + Helium B | Remove score panel, judgment grid, song card, placeholder jacket, `AUTOPLAY FORECAST` badge; default duration `10.28335s` | Visually inspected `frozen_ap_ending.png` (pure `ap.mp4` over dimmed final gameplay frame, zero dashboard/badge/double-watermark); `chart_presentation::` 15/15, `npm --prefix web test` 105/105, `svelte-check` 0/0 |
| Unified watermark typography (`Noto Sans JP ExtraBold 800`, desktop CPU & GPU) | Verified | Helium C + Helium A | Reuse shared `typography.rs`, CPU↔GPU parity, rotated bounds, multilingual, cache reuse, `ATTRIBUTION_TEXT` preserved | `watermark::` 22/22, `next_rush_baumkuchen_shared_preview_matches_cpu_reference_on_wgpu` OK (`46.79s`), `browser-core` cfg warnings cleared |
| **Browser watermark typography parity (`wasm32`)** | Partial (Gap audited by Helium E) | Unassigned | Share `Noto Sans JP ExtraBold 800` atlas/metrics on `wasm32` so browser & desktop default text match | Currently gated `#[cfg(not(target_arch = "wasm32"))]`; `wasm32` uses 5x7 fallback until atlas/loader added |
| **MV Background Policy** (SCP background defaults to black when MV enabled) | Verified (desktop unit tests); Partial (browser `mv_enabled` flag) | Helium A | Black default with MV on, normal SCP bg with MV off, explicit override preserved, letterbox/transparent black, preview/export/CPU/GPU/browser/headless | `mv_background_policy_tests` 4/4 passed; all 4 desktop render paths wired through `select_effective_background` |
| Chart acquisition (`src/chart_acquisition.rs`) | Verified (module); Partial (production wiring) | Helium A | 9 server prefixes, serde types, URL joiners, recorded-fixture tests + workflow integration | `ff3a60b` (`4/4` tests); wired via `src/resource_resolver.rs` into `video_export.rs`; not yet wired in `gui.rs`/`main.rs` |
| Unified resource resolver (`src/resource_resolver.rs`) | Verified (module + `video_export.rs` & `gui.rs` wired) | Helium A | Bounded cache, explicit override protection, standalone `.json`/`.json.gz` | `ff3a60b` (`4/4` tests); wired into `src/video_export.rs:725-742` and `src/gui.rs:19211-19232` (`rustfmt` clean) |
| Independent `hw_mv_decode` & `hw_video_encode` controls + Direct NVENC fallback | Verified | Helium B | Default `true`, serde compat, fallback intact | `6d50af1`, `hw_mv_decode_policy` 1/1, `cli_tests` 30/30 |
| WebGPU additive particle blending (`blend_mode`) | Implemented but not verified (WASM rebuild pending CI) | Orchestrator | CPU↔GPU parity ≤ 2, TS tests pass, WASM rebuilt | `gpu_render::additive_particle_sprites_match_cpu_and_differ_from_normal` 1/1; `web/tests/webgpu-blend-batch.test.ts` passed; `wasm-pack` unavailable locally |
| Exact rational frame-to-audio sample sync (`30`/`60`/`29.97`/`59.94`) | Verified | Orchestrator | `u128` `sample_at_frame`, equal stem padding | `6d50af1`, `f150a85` (`audio_padding_preserves_legacy_filter_and_pads_both_stems_equally`) |
| Real Intro → Chart → AP Ending MP4 acceptance test + PNG inspection | Verified | Orchestrator | Actual MP4 with frozen frames, pure `ap.mp4` ending, frame count & audio sync verified | `real_chart_presentation_intro_and_ap_results_export` OK (`59.24s`); inspected `frozen_intro.png`, `frozen_chart.png`, `frozen_ap_ending.png` |
| **Experimental Replay Touch Visualization** (semi-transparent grey ring, default off) | Verified (modules + `RenderConfig` + CPU/GPU `FrameSession` hook) | Helium A + B | Audit Sonolus 1.1.5 replay touch data; render recorded touches only (no fabrication); configurable opacity/radius/thickness; native/browser preview & export | `replay_touch::` 5/5, `web/tests/replay-touch.test.ts` (`110/110`), `RenderConfig.replay_touch` 1/1, `replay_touch_overlay_is_noop_when_disabled_and_draws_ring_when_enabled` **1/1 passed** |
| **Regression — Combo Sprite Glow Artifacts** (rectangular box around AP combo digits on non-black MV bg) | Verified (general fix + non-black-bg test + real `SIGNAL` CPU/WGPU visual inspection) | Helium A + B + C + E | Identify root cause across straight/premultiplied alpha, additive/normal blend, atlas padding/UV, transparent texel RGB, quad clipping, and CPU/WGPU/WebGPU parity; no combo-specific hack; add visual regression test against non-black bg | Fixed in `src/render_ui.rs` & `src/gpu_render.rs` (tail-threshold padding + cap-only edge fade; HDR emission preserved); `glow_and_backlight_over_non_black_background_has_no_sharp_clip_step` **1/1**, `raster_glow_retains_hdr_emission_until_draw_opacity` **1/1**, `signal_ap_combo_glow_capture_cpu_and_wgpu` **1/1** (`target/signal-glow-check/signal_{cpu,wgpu}_t{15,30}.png` visually inspected — smooth halo, zero rectangular edge, CPU↔WGPU identical) |
| **Supernova Editor** | **`OWNER_EXCLUDED`** | N/A | Permanently excluded by owner; `TestingSuite/SupernovaEditor/` deleted; **Sono-Overlay** (`AGPL-3.0`) is the sole authoritative presentation reference | Owner exclusion (2026-12-26) |
| **Sono-Overlay `.ped` Asset Audit** | Verified | Orchestrator | Inspect all `.ped` files in `Sono-Overlay`: format, app, licensing, animation/keyframe/layer contents, diffs vs current Sono-Renderer presentation | Only 1 file: `dist/UnCh-fad14eccc82f4077b3955ffa9cf960ef/data.ped` (`60,837` B). Plain-text pipe-delimited `pjsekai-overlay` external scoring telemetry (`v|1.2.1`: `p|assets`, `e|true`, `d|time:score:delta:prog:sprog:rank:combo`) — **not** an animation project/keyframes. Already superseded by `src/sono_overlay_scoring.rs`; presentation animations live in `.object` files (already ported). No missing animation data. |
| **Experimental 4:3 Rendering & `Sono-Overlay` 4:3 Reference Audit** | Implemented (core `render.rs` `is_4_3` + test; UI/browser option pending) | Helium E + Orchestrator | Keep 16:9 default; explicit experimental 4:3 option (1440×1080 ref); faithful `main2_4-3_1440x1080.object` + `ap_43.mp4` composition; shared pipeline across desktop/browser/CLI | `is_4_3` + exact 4:3 coords (`Y=+135`, `scale=0.75`, diff `(-855, 511)`, title `(-378.5, 349)`, author `(-380, 413.5)`) added to `src/chart_presentation/render.rs` keeping 16:9 bit-identical; running `task-1273` |
| **Ultra-Experimental Arbitrary Resolution Auto-Scaling** | In progress (frontend contract `aspect-mode.ts` + tests done; native/engine wiring pending) | Helium B | Opt-in adaptive mode (`1920×1080`, `1440×1080`, `1920×1200`, `1080×1080`, `2560×1080`, `1080×1920`); interpolate between 16:9 & 4:3 refs without stretching; warning banner: *"ULTRA EXPERIMENTAL — Arbitrary aspect-ratio auto-scaling may produce visual inconsistencies."*; retain ultra-experimental label for v1.1.3 | `web/src/lib/renderer/aspect-mode.ts` + `web/tests/aspect-mode.test.ts` (**4/4**, full web **115/115**); native/CLI/UI/engine wiring pending |

## Phase 3 — Testing Infrastructure Redesign

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Structured test reporting (`scripts/test_harness.py`) | Verified | Helium D | `test_case_summary`, pass/fail/skip/unsupported distinction, fast-tier enrollment, golden validation | `self-test` PASSED (`harness self-tests passed`); enrolled `native-presentation`, `native-acquisition`, `native-resolver`, `native-vm-oracle`, `web-presentation-parity` |
| Reference VM oracle error-class parity | Verified | Helium A | Error-class matching across reference oracle | `6d50af1`, `reference_vm_oracle` 24/24 passed |
| Web test glob fix (`src/**/*.test.ts`) | Verified | Orchestrator | Discover and run all unit & parity tests | `6d50af1`, `ff3a60b` (`npm --prefix web test` 84/84 passed) |
| Golden manifest enrollment (`scripts/test-harness.json`) | Planned | Unassigned | Non-empty reference checks, no silent auto-regen | Queued after Phase 2 |
| Differential parity fuzzer (`src/runtime/tests/differential_parity.rs`) | Verified (genuine 3-way!) | Helium C | Exact `to_bits()` parity: `WatchVm::eval` vs `CompiledWatchGraph::eval_compiled` vs `sono_gcc` execution | `runtime::tests::differential_parity::` **3/3 passed in 0.43s** (incl. `differential_parity_fuzzer_3way_eval_compiled_sono_gcc`) |
| Mutation checks & acceptance gate fault-injection | Planned | Unassigned | Controlled regressions caught by suite | Queued |
| Headless GUI Part II — Preview Boogaloo harness | Verified (TS contract harness) | Helium B | Deterministic clock preview harness + preview/export parity | `web/tests/headless-preview-harness.test.ts` (`npm --prefix web test` 96/96) |
| Automated API contract tests (browser & desktop adapters) | Verified (contract + mock adapter) | Helium B | Schema, ordering, cancellation, capability discovery | `web/src/lib/renderer/api-contract.ts` + `web/tests/api-contract.test.ts` (`96/96`) |

## Phase 4 — Application-Wide Modularization

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Stage 1: `src/experimental_vm/` split | Verified | Helium A | `renderer-core` & `experimental_vm::` green | `6d50af1` (361/361 `renderer-core`, 22/22 `experimental_vm::`) |
| Stage 2: `src/runtime/tests/` split | Verified | Helium C | Thin hub + 4 files, 50 mods, 181 tests | `6d50af1` (227/227 `runtime::`) |
| Stage 3: `src/watch_runtime/` split | Verified | Helium C | Thin hub + 5 files | `6d50af1` (32/32 `watch_runtime::`) |
| Stage 4: `src/sono_gcc/` split | Verified | Helium C | Thin hub + 5 files | `6d50af1` (31/31 `sono_gcc::`) |
| Safe GUI extraction (`src/gui/{watermark_settings,presentation_settings}.rs`) | Verified | Helium C | Preserve behavior & tests | `src/gui.rs` −652 lines, compiled & `render::tests::` 40/40 passed |
| Inline test extraction (`src/job_manager/tests.rs`, `src/render/tests.rs`) | Verified | Helium C | No regressions | `job_manager::tests::` 10/10 (−360 lines), `render::tests::` 40/40 (−1,186 lines) |
| Shared Rust `AppService` (`src/app_service.rs`) | Verified (module) | Helium C | Consumed by egui, headless, and future IPC | `app_service::` 2/2 passed |

## Phase 5 — Desktop GUI Feature Parity & Standardized Frontend API

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Feature parity matrix (stable egui vs experimental Svelte) | Verified (audit) | Helium E | Classified matrix | Read-only audit complete |
| Standardized API contract (`docs/FRONTEND_API_CONTRACT.md`) | Verified (spec) | Helium E | Shared TS contract + capability matrix | `6d50af1` |
| Standardized API production adoption (`RendererWorkerClient::asAdapter()`) | Verified (browser client wired + tested) | Helium B | `api-contract.ts` implemented by `RendererWorkerClient` & future desktop adapter | `web/src/lib/renderer/browser-adapter.ts` + `client.ts::asAdapter()` (`105/105`, `svelte-check` 0/0, `web run build` passed) |
| Persistent **Experimental Desktop Interface (Svelte)** toggle + restart + fallback | Verified (prefs + GUI toggle + fallback); Svelte shell still spec-only | Helium A | Default off, persisted, restart banner/button, safe fallback (`--ui-mode native` escape hatch) | `WorkspacePreferences.experimental_svelte_ui` (`src/workspace.rs`), `launch_preferred_ui()` (`src/main.rs`), Settings toggle + banner + Restart (`src/gui.rs`), `rustfmt` clean |
| Experimental Svelte desktop shell (`wry`/`tao`) & feature parity remediation | Verified (shell compiles + IPC adapter tested; runtime launch pending bundling) | Orchestrator + Helium B/E | Add mutually compatible `wry`+`tao` (isolated from WASM/headless/renderer-core, no full Tauri), custom app protocol for bundled assets, restricted validated IPC to `AppService`, safe fallback to `egui`, switch-back toggle | `cargo check --features svelte-ui` **exit 0** (`wry 0.51.2`, `tao 0.33.0`, `http 1`, `src/svelte_ui.rs`); `desktop-adapter.ts` + tests (`npm --prefix web test` **110/110**, `svelte-check` **0/0**) |

## Phase 6 — Comprehensive Development Acceptance

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Full extended & release-acceptance tier on `dev` | Planned | Orchestrator | All suites, conformance, parity, packaging, CI green | Pending open items above |
| **macOS Support & Smoke Testing** (Metal, non-publishing CI build, packaging, `wry`/`tao`) | Implemented (awaiting `macos-latest` CI run) | Helium D + Orchestrator | Enable `wgpu` `metal` feature on macOS, add non-publishing `macos-latest` CI job + `scripts/build-macos.sh`, distinguish build/package vs runtime smoke | `Cargo.toml` macOS `wgpu` `metal` added; `.github/workflows/ci.yml` `macos-build` & `scripts/build-macos.sh` added; unverified locally (Windows host) |
| **Linux Implementation & WebKitGTK Re-audit** | Verified (audit + packaging/CI fixes applied) | Helium D + E | Audit Linux vs Windows parity (Vulkan, FFmpeg, hw decode/encode, WebKitGTK for `wry`, paths, fonts, presentation, replay, CI/packaging) | `scripts/build-linux.sh` now copies `third_party_licenses/` (`NotoSansJP-OFL-1.1.txt`); `.github/workflows/ci.yml` adds WebKitGTK dev deps, `svelte-ui` check, and font/license smoke tests (PyYAML valid); `docs/LINUX_DEPENDENCIES.txt` updated |
| **AMD & Intel GPU Vendor Compatibility Re-audit** | Verified (deep audit; zero blocking defects) | Helium E | Audit adapter selection, readback, blending, AMF/QSV/VA-API/NVENC/software fallback; preserve NVIDIA Direct NVENC perf; honest hardware-vs-unverified matrix | `wgpu::Limits::default()`, `Features::empty()`, spec-compliant `COPY_BYTES_PER_ROW_ALIGNMENT`, safe Vulkan RGBA readback (`0x1002`/`0x8086`), clean sw fallback for NVDEC/Direct NVENC; live AMD/Intel HW unverified (no local hardware) |
| **NV12/RGBA Color-Space Parity Investigation** | Verified (root cause proven; 4:2:0 fixture follow-up queued) | Helium A | Verify `NV12_TO_RGBA_SHADER` coefficients/range/rounding without weakening tolerance | Shader & `upload_streaming_mv_nv12` verified correct; `max_error = 47` in `mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition` proven to be 4:4:4→4:2:0 subsampling loss on 1px white-on-blue `32×16` `ffv1` fixture (`1.772×(255/224)×24.25 ≈ 48.9`) |
| **Cross-Platform Acceptance Matrix** (machine- + human-readable) | Verified (human-readable) | Orchestrator | Distinguish Implemented / Compilation verified / Runtime verified / Hardware verified / Unsupported / Unverified (no hardware) | Created [COMPATIBILITY_MATRIX.md](COMPATIBILITY_MATRIX.md) |
| **Native Android APK** | **`OWNER_EXCLUDED`** | N/A | Permanently excluded from roadmap by owner; zero workers/deps/CI/time. Preserve mobile browser compatibility via existing web renderer. | Owner scope correction (2026-12-26) |
