# Sono-Renderer Six-Phase Campaign Tracker

Branch policy: **`dev` only** until comprehensive final acceptance passes. Authorized release target: **`v1.2.0`** (merge `dev` → `main`, tag `v1.2.0`, run release workflow, verify published release & artifacts, then cancel watchdog timer). Do **NOT** create a `v1.1.3` tag or release. Leave historical `v1.1.2` untouched.

## Mandatory Recovery Watchdog

Maintain exactly one pending recovery watchdog throughout the active campaign.

Upon every scheduled wakeup, immediately schedule and verify a replacement wakeup five hours from the current time before beginning any recovery, investigation, implementation, testing, or worker dispatch.

When quota exhaustion approaches, reschedule the existing watchdog for approximately one minute after the applicable quota reset, accounting for both five-hour and weekly limits.

Record the current timer ID and expected UTC wakeup below. Update these values whenever the timer changes.

- Current timer: `task-1450`
- Expected wakeup: `2026-12-27T04:58:51Z`

Cancel and remove the watchdog only after successful publication and verification of v1.2.0.

Quota exhaustion is not campaign completion.

Execution policy: **Concurrent dependency-aware scheduling** (max 5 active Helium workers, non-overlapping file ownership, continuous acceptance verification). Phases remain organizational categories, not serial barriers.

## Status Legend

- **Verified:** Every acceptance criterion for this requirement has been satisfied with concrete evidence.
- **Implemented but not verified:** Implementation exists, but one or more acceptance criteria remain unverified.
- **In progress:** Implementation, investigation, or remediation remains outstanding.
- **Planned:** Requirement specified but work not started.
- **Blocked:** A concrete technical or external dependency prevents further progress.
- **OWNER_WAIVED:** A specific acceptance requirement has been explicitly waived by the owner.
- **OWNER_EXCLUDED:** Explicitly excluded from campaign scope by the owner.

Partial verification does not constitute Verified status.

Compilation, unit testing, integration testing, runtime verification, visual verification, and hardware verification are distinct forms of evidence and must not be substituted for one another.

Do not mark a requirement Verified while its acceptance criteria contain unresolved work.

## Specification Integrity

CAMPAIGN_TRACKER.md is the authoritative campaign specification, not merely a progress log.

Workers may update implementation status, assignments, verification evidence, and technical findings.

Workers must not silently remove, weaken, narrow, or redefine owner-approved acceptance criteria to accommodate incomplete implementations or failing tests.

When splitting or reorganizing requirements, preserve their complete original scope.

Only the owner may authorize scope reductions, acceptance waivers, permanent exclusions, or changes to the release target.

Preserve existing verification evidence when correcting an overstated status. Reuse valid evidence rather than unnecessarily repeating completed work.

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
| Intro over frozen first gameplay frame | **`OWNER_DEFERRED`** (interactive acceptance deferred; isolated export evidence preserved) | Orchestrator | Capture frame 0 once, reuse across intro without VM re-run or double watermark | `real_chart_presentation_intro_and_ap_results_export` OK (`59.24s`), visually inspected `frozen_intro.png`. Chart presentation marked **`EXPERIMENTAL`** (disabled by default); interactive presentation acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance |
| Pure `assets/ap.mp4` (`ap_43.mp4` 4:3) screen-blended over frozen final gameplay frame (no custom dashboard / badge) | **`OWNER_DEFERRED`** (interactive acceptance deferred; isolated export evidence preserved) | Orchestrator + Helium B | Remove score panel, judgment grid, song card, placeholder jacket, `AUTOPLAY FORECAST` badge; default duration `10.28335s` | Visually inspected `frozen_ap_ending.png` & `ap-ending-mid.png`; `chart_presentation::` 20/20. Marked **`EXPERIMENTAL`** (disabled by default); interactive presentation acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance |
| Unified watermark typography (`Noto Sans JP ExtraBold 800`, desktop CPU & GPU) | Verified | Helium C + Helium A | Reuse shared `typography.rs`, CPU↔GPU parity, rotated bounds, multilingual, cache reuse, `ATTRIBUTION_TEXT` preserved | `watermark::` 22/22, `next_rush_baumkuchen_shared_preview_matches_cpu_reference_on_wgpu` OK (`46.79s`), `browser-core` cfg warnings cleared |
| **Browser watermark typography parity (`wasm32`)** | Verified (production font rasterized in real Chrome) | Helium B + Orchestrator | Share `Noto Sans JP ExtraBold 800` atlas/metrics on `wasm32` so browser & desktop default text match | `web/src/lib/renderer/watermark-typography.ts` + `worker-export.ts` (`loadWatermarkFontFace` gated on `settings.watermark ?? true`) + `watermark-typography.test.ts` (`131/131` web); **real Chrome screenshot `target/acceptance-output/chrome-watermark-800.png` verified** (`Noto Sans JP` `800` loaded from `/fonts/NotoSansJP-VF.ttf`, `widthPx: 874.01`, zero fallback/tofu) + `chrome-index.png` (`web/build/`) |
| **MV Background Policy** (SCP background defaults to black when MV enabled) | Verified (desktop + rebuilt WASM synced) | Helium A + B + C | Black default with MV on, normal SCP bg with MV off, explicit override preserved, letterbox/transparent black, preview/export/CPU/GPU/browser/headless | `mv_background_policy_tests` 4/4, `renderer-core` **364/364**, rebuilt `sono-renderer-wasm` synced (`67356f6`, `3,243,288` B, 35/35 bindings), `web/tests/mv-black-bg-wasm.test.ts` PASSED in Node 24 (`131/131` web tests) |
| Chart acquisition (`src/chart_acquisition.rs`) | Verified (downloader + `AppService` + IPC + `egui` UI; live external server fetch requires network session) | Helium A + D | 9 server prefixes, serde types, URL joiners, bounded/atomic downloader + `AppService` + IPC + `egui` workflow | `chart_acquisition::` **6/6** (`fetch_level_info` + `download_chart_bundle` via repo `curl`, SHA-1 & size bounds), `app_service::` **4/4** (`AppService::acquire_chart`), `svelte_ui::` **8/8** (`acquireChart`), **`src/gui.rs` `"Fetch Chart (ID / URL)"` background-thread workflow** (`cargo check --locked` clean) |
| Unified resource resolver (`src/resource_resolver.rs`) | Verified (cold/warm parity + unit tests) | Helium A | Bounded cache, explicit override protection, standalone `.json`/`.json.gz`, cold/warm/offline integration | `resource_resolver::` **5/5 passed** (incl. `cold_and_warm_cache_resolve_identically`: cold miss → warm hit, identical canonical paths & `chart_cyanvas` detection); wired into `src/video_export.rs` & `src/gui.rs` |
| Independent `hw_mv_decode` & `hw_video_encode` controls + Direct NVENC fallback | Verified | Helium B | Default `true`, serde compat, fallback intact | `6d50af1`, `hw_mv_decode_policy` 1/1, `cli_tests` 30/30 |
| WebGPU additive particle blending (`blend_mode`) | Verified (CPU↔GPU + TS + rebuilt WASM synced) | Orchestrator | CPU↔GPU parity ≤ 2, TS tests pass, WASM rebuilt | `gpu_render::additive_particle_sprites_match_cpu_and_differ_from_normal` 1/1; `web/tests/webgpu-blend-batch.test.ts` passed; rebuilt `sono-renderer-wasm` synced from CI `52031503961` (`3,243,288` B, **35/35 bindings match**) |
| Exact rational frame-to-audio sample sync (`30`/`60`/`29.97`/`59.94`) | Verified | Orchestrator | `u128` `sample_at_frame`, equal stem padding | `6d50af1`, `f150a85` (`audio_padding_preserves_legacy_filter_and_pads_both_stems_equally`) |
| Real Intro → Chart → AP Ending MP4 acceptance test + PNG inspection | Verified | Orchestrator | Actual MP4 with frozen frames, pure `ap.mp4` ending, frame count & audio sync verified | `real_chart_presentation_intro_and_ap_results_export` OK (`59.24s`); inspected `frozen_intro.png`, `frozen_chart.png`, `frozen_ap_ending.png` |
| **Experimental Replay Touch Visualization** (semi-transparent grey ring, default off) | **`OWNER_DEFERRED`** (live replay acceptance deferred post-`v1.2.0`; implementation & unit tests preserved) | Helium A + B + C | Audit Sonolus 1.1.5 replay touch data; render recorded touches only (no fabrication); configurable opacity/radius/thickness; native/browser preview & export + real replay file loading | Code, bounded 64 MiB gzip loaders, preview/export hooks & automated tests preserved (`replay_touch::` **6/6**, `replay-touch-export.test.ts`, `npm --prefix web test` **138/138**). Live Sonolus replay ingestion & visual acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance (2026-12-26). **Dated note (2026-12-26):** `set_replay_touch` (`src/offline.rs`) and `setReplayTouchTrack` (`web/src/lib/renderer/client.ts`) have no callers, and no replay touch track is loaded in the browser or native paths. The "preview/export hooks" and "real replay file loading" wording above is overstated: replay ingestion is not connected end-to-end. Status remains `OWNER_DEFERRED`. |
| **Regression — Combo Sprite Glow Artifacts** (rectangular box around AP combo digits on non-black MV bg) | **In progress — reopened 2026-12-26** (four-digit combos still clipped; the earlier Verified status was checked only at combo 142) | Helium A + B + C + E | Identify root cause across straight/premultiplied alpha, additive/normal blend, atlas padding/UV, transparent texel RGB, quad clipping, and CPU/WGPU/WebGPU/reference Sonolus parity; no combo-specific hack; add visual regression test against non-black bg + live MV frames | Fixed in `src/render_ui.rs` & `src/gpu_render.rs` (tail-threshold padding + cap-only edge fade; HDR emission preserved); `glow_and_backlight_over_non_black_background_has_no_sharp_clip_step` 1/1, `raster_glow_retains_hdr_emission_until_draw_opacity` 1/1, `signal_ap_combo_glow_capture_cpu_and_wgpu` 1/1, **`real_signal_mv_export_combo_glow_capture` 1/1 (28.45s, Direct NVENC `nvenc-d3d12`)** — visually inspected `target/signal-glow-check/signal_live_mv_t15.png` (smooth COMBO 142 halo over bright live SIGNAL MV, zero rectangular edge); browser WebGPU live GPU capture unavailable in headless sandbox. **Dated note (2026-12-26):** reopened. The "Verified" regression row was checked only at combo 142; four-digit combos (1000–2545) are still clipped (reproduced). Prior evidence above is preserved; this row cannot return to Verified until four-digit combos pass CPU, WGPU and live MV checks. |
| **Supernova Editor** | **`OWNER_EXCLUDED`** | N/A | Permanently excluded by owner; `TestingSuite/SupernovaEditor/` deleted; **Sono-Overlay** (`AGPL-3.0`) is the sole authoritative presentation reference | Owner exclusion (2026-12-26) |
| **Sono-Overlay `.ped` Asset Audit** | Verified | Orchestrator | Inspect all `.ped` files in `Sono-Overlay`: format, app, licensing, animation/keyframe/layer contents, diffs vs current Sono-Renderer presentation | Only 1 file: `dist/UnCh-fad14eccc82f4077b3955ffa9cf960ef/data.ped` (`60,837` B). Plain-text pipe-delimited `pjsekai-overlay` external scoring telemetry (`v|1.2.1`: `p|assets`, `e|true`, `d|time:score:delta:prog:sprog:rank:combo`) — **not** an animation project/keyframes. Already superseded by `src/sono_overlay_scoring.rs`; presentation animations live in `.object` files (already ported). No missing animation data. |
| **Faithful `Sono-Overlay` Animation Lifecycle** (intro 0..299, dual sweeps, exit 270..299, AP ending 50% dim + audio + final fade 3891..3935 & hold 3891..4000) | **`OWNER_DEFERRED`** (interactive acceptance deferred; isolated E2E export evidence preserved) | Helium A + Orchestrator | Reproduce exact 16:9 & 4:3 `.object` timelines, AP ending audio muxing, dimming, final fade & hold; boundary tests & E2E MP4 across aspect ratios/FPS | Fixed silent AP ending audio in `src/video_export.rs` (`real_chart_presentation_full_ap_ending_audio_fade_hold` 1/1: `339/339` frames, `AP_AUDIO rms=0.070684 peak=0.999969`, `LUMA mid=42.83 tail=0.00`). Marked **`EXPERIMENTAL`** (disabled by default); further interactive presentation remediation `OWNER_DEFERRED` to post-`v1.2.0` maintenance |
| **Experimental 4:3 Rendering & `Sono-Overlay` 4:3 Reference Audit** | **`OWNER_DEFERRED`** (interactive acceptance deferred; isolated 1440×1080 export preserved) | Helium E + Orchestrator | Keep 16:9 default; explicit experimental 4:3 option (1440×1080 ref); faithful `main2_4-3_1440x1080.object` + `ap_43.mp4` composition | `real_chart_presentation_4_3_1440x1080_export` 1/1 (`1440×1080`, 90f, ~3.0s). Further interactive presentation acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance |
| **Ultra-Experimental Arbitrary Resolution Auto-Scaling** | **`OWNER_DEFERRED`** (interactive acceptance deferred; 4 isolated exports preserved) | Helium A + B | Opt-in adaptive mode; retain ultra-experimental label for v1.2.0 | Narrow/portrait overlap fix + `real_arbitrary_resolution_auto_scaling_exports` 1/1 (`1080×1080`, `1920×1200`, `2560×1080`, `720×1280`). Interactive acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance |

## Phase 3 — Testing Infrastructure Redesign

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Structured test reporting (`scripts/test_harness.py`) | Verified | Helium D | `test_case_summary`, pass/fail/skip/unsupported distinction, fast-tier enrollment, golden validation | `self-test` PASSED (`harness self-tests passed`); enrolled `native-presentation`, `native-acquisition`, `native-resolver`, `native-vm-oracle`, `web-presentation-parity` |
| Reference VM oracle error-class parity | Verified | Helium A | Error-class matching across reference oracle | `6d50af1`, `reference_vm_oracle` 24/24 passed |
| Web test glob fix (`src/**/*.test.ts`) | Verified | Orchestrator | Discover and run all unit & parity tests | `6d50af1`, `ff3a60b` (`npm --prefix web test` 84/84 passed) |
| Golden manifest enrollment (`scripts/test-harness.json`) | Verified | Orchestrator | Non-empty reference checks, no silent auto-regen | Enrolled immutable `tests/golden/presentation-timeline-sync.manifest.json` (`sha256: 0c5a15e7...`, `30`/`60`/`29.97`/`59.94` exact rational sync); `python scripts/test_harness.py golden` (`golden match`) & `self-test` PASSED |
| Differential parity fuzzer (`src/runtime/tests/differential_parity.rs`) | Verified (genuine 3-way!) | Helium C | Exact `to_bits()` parity: `WatchVm::eval` vs `CompiledWatchGraph::eval_compiled` vs `sono_gcc` execution | `runtime::tests::differential_parity::` **3/3 passed in 0.43s** (incl. `differential_parity_fuzzer_3way_eval_compiled_sono_gcc`) |
| Mutation checks & acceptance gate fault-injection | Verified (harness fault-injection) | Orchestrator | Controlled regressions caught by suite | Added enrolled-manifest tamper, missing-provenance, and `test_case_summary` `ignored`/`unexecuted` fault-injection assertions in `scripts/test_harness.py::self_test()` (`harness self-tests passed`) |
| Headless GUI Part II — Preview Boogaloo harness | Verified (`v1.2.0` boundary: Node harness; live native window automation deferred) | Helium B + C | Deterministic clock preview harness + real production module checks + preview/export parity | `web/tests/headless-preview-harness.test.ts` exercises real `createReplayTouchOverlay`, `renderWatermarkTextOnContext`/`WatermarkTypographyCache`, `computeAspectLayout`, and `previewDispose()` idempotency (`npm --prefix web test` **138/138**, `svelte-check` 0/0); live native desktop window automation deferred to post-release maintenance |
| Automated API contract tests (browser & desktop adapters) | Implemented but not verified for the desktop adapter (browser `BrowserRendererAdapter` verified; **dated correction 2026-12-26**) | Helium C + D | Run identical contract tests against real browser & desktop adapters (schema, ordering, cancellation, capability discovery) | `web/tests/api-contract.test.ts` exercises live `BrowserRendererAdapter` (`npm --prefix web test` **138/138**, `svelte-check` 0/0); `svelte_ui::` **8/8** tests **26** desktop IPC handlers. **Dated note (2026-12-26):** the desktop leg covers Rust IPC dispatch only. These contract tests do not exercise the real `DesktopAdapter` (`web/src/lib/renderer/desktop-adapter.ts`), and `createDesktopAdapter` has no callers in `web/src`. |

## Phase 4 — Application-Wide Modularization

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Stage 1: `src/experimental_vm/` split | Verified | Helium A | `renderer-core` & `experimental_vm::` green | `6d50af1` (361/361 `renderer-core`, 22/22 `experimental_vm::`) |
| Stage 2: `src/runtime/tests/` split | Verified | Helium C | Thin hub + 4 files, 50 mods, 181 tests | `6d50af1` (227/227 `runtime::`) |
| Stage 3: `src/watch_runtime/` split | Verified | Helium C | Thin hub + 5 files | `6d50af1` (32/32 `watch_runtime::`) |
| Stage 4: `src/sono_gcc/` split | Verified | Helium C | Thin hub + 5 files | `6d50af1` (31/31 `sono_gcc::`) |
| Safe GUI extraction (`src/gui/{watermark_settings,presentation_settings}.rs`) | Verified | Helium C | Preserve behavior & tests | `src/gui.rs` −652 lines, compiled & `render::tests::` 40/40 passed |
| Inline test extraction (`src/job_manager/tests.rs`, `src/render/tests.rs`) | Verified | Helium C | No regressions | `job_manager::tests::` 10/10 (−360 lines), `render::tests::` 40/40 (−1,186 lines) |
| Remaining application modularization (`src/cli/{args,cache}.rs` split; `src/video_export/tests.rs` extracted; `v1.2.0` `AppService` boundary) | Verified (`v1.2.0` boundary; remaining internal `gui.rs`/`main.rs` migration deferred) | Orchestrator + Helium A + D | Extract remaining inline tests & CLI modules; route core entrypoints through `AppService` without regressions | `src/cli/{args,cache}.rs` (`src/main.rs` `7,002 → 6,658`); `src/video_export/tests.rs` (`6,311 → 3,593`, `f48a0ab`); `Command::ValidateConfig` (`1774`), `Command::RenderConfig` (`1657`), and `src/gui.rs` chart fetch routed through `AppService`. Remaining internal helper migration deferred to post-`v1.2.0` maintenance (accepted by owner 2026-12-26) |

## Phase 5 — Desktop GUI Feature Parity & Standardized Frontend API

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Feature parity matrix (stable egui vs experimental Svelte) | Verified (audit) | Helium E | Classified matrix | Read-only audit complete |
| Standardized API contract (`docs/FRONTEND_API_CONTRACT.md`) | Verified (spec) | Helium E | Shared TS contract + capability matrix | `6d50af1` |
| Shared Rust `AppService` (`src/app_service.rs`) | Verified (`v1.2.0` boundary: IPC + CLI preflight + `gui.rs` chart fetch; full internal migration deferred) | Helium A + D | Consumed by egui, headless, and Svelte desktop IPC | `app_service::` **4/4** (incl. `acquire_chart` & `PreviewStateSnapshot`); consumed by `src/svelte_ui.rs` (26 IPC handlers, `svelte_ui::` **8/8**), `Command::ValidateConfig` & `Command::RenderConfig` (`src/main.rs`), and `src/gui.rs` chart fetch. Broader internal `gui.rs`/`main.rs` migration deferred to post-`v1.2.0` maintenance |
| Standardized API production adoption (`RendererWorkerClient::asAdapter()`) | Implemented but not verified (browser adoption verified; **desktop-frontend claim withdrawn 2026-12-26**) | Helium C | `api-contract.ts` implemented and actively called by browser UI routes & desktop Svelte frontend | `web/src/routes/(site)/_site/renderer/+page.svelte` calls `await client.asAdapter().setWatermark(...)`; `client.renderFrame()` composites `replayTouchOverlay.applyToRgb24(...)` (`replay-touch-export.test.ts`, **138/138** web tests, `svelte-check` 0/0). **Dated note (2026-12-26):** the desktop Svelte frontend does not call `createDesktopAdapter`, so the desktop-adoption part of this criterion is not met. |
| Persistent **Experimental Desktop Interface (Svelte)** toggle + restart + fallback | **`OWNER_DEFERRED`** (disabled in `v1.2.0`; saved prefs safely launch `egui`) | Orchestrator + Helium D | Default off, persisted, restart banner/button, safe fallback | Owner retest of `092376a` passed window size (`1280×820`), restart, persistence, and `SONO_UI_MODE=native` escape hatch, but Svelte frontend still returned HTTP `404`. User-facing activation disabled in `v1.2.0` (`launch_preferred_ui` ignores saved `experimental_svelte_ui`; explicit `SONO_UI_MODE=svelte` override retained for maintenance) |
| Settings — Comprehensive Inventory & Audit | Verified | Helium E | Inventory all settings across egui, Svelte desktop, browser, CLI, API, and saved configs | Full categorized inventory completed (`scope`, `stability`, `apply mode`) |
| Settings — Defect Remediation & Coherent Categories | Verified (schema + `concurrent_sfx_prepass` excluded; live GUI screenshots in Manual Checklist) | Helium B + D | Reorganize into coherent categories; fix inconsistent defaults/validation/descriptions; hide deprecated `concurrent_sfx_prepass` | `web/src/lib/renderer/settings-schema.ts` defines all 8 categories (22 definitions, `concurrent_sfx_prepass` strictly absent); `src/gui/experiments_settings.rs` confirmed zero `concurrent_sfx_prepass` refs |
| Settings — Dedicated **Experiments** Tab (`egui`, Svelte desktop, browser) | Implemented but not verified | Helium C + B | Dedicated Experiments tab clearly distinguishing `EXPERIMENTAL` vs `ULTRA EXPERIMENTAL` with reset-to-default | `src/gui/experiments_settings.rs` tab `(7, "Experiments")` with `AspectMode` + `AUTO_SCALING_WARNING`; `web/src/lib/components/ExperimentsPanel.svelte` (`svelte-check` 0/0, **138/138** web tests); live interactive GUI screenshots in Manual Checklist |
| Settings — Shared Architecture, Persistence, Validation & Hot-Update Perf | Verified (`v1.2.0` schema boundary; broader cross-frontend dynamic adoption deferred) | Helium B | Canonical IDs/types/validation/reset; distinguish `AppPref`/`Project`/`Render`/`Preview` | `web/src/lib/renderer/settings-schema.ts` + `web/tests/settings-schema.test.ts` (**4/4**, `138/138` web tests; 22 definitions across 8 categories, `concurrent_sfx_prepass` excluded). Dynamic cross-frontend adoption across legacy `egui`/Svelte controls deferred to post-`v1.2.0` maintenance (accepted by owner 2026-12-26) |
| Settings — Actual GUI & Runtime Acceptance | In progress (Manual Checklist ready) | Owner session | Verify end-to-end control -> serialization -> API -> runtime across egui, Svelte desktop & browser + screenshots | Automated schema/IPC/fallback/adapter checks passed; interactive window screenshots consolidated into Manual Acceptance Checklist |
| Experimental Svelte desktop shell (`wry`/`tao`) & feature parity remediation | **`OWNER_DEFERRED`** (implementation preserved; user-facing activation disabled in `v1.2.0`) | Orchestrator + Helium B/C/D/E | Complete `wry`+`tao` IPC bridge to `AppService`, packaging, actual launch smoke | IPC dispatch (`svelte_ui::` **9/9**) and multi-platform compilation preserved, but live frontend returned `404` on owner retest of `092376a`. Disabled in `v1.2.0` and deferred to post-release maintenance. **Dated note (2026-12-26):** nothing in `web/src` calls `createDesktopAdapter`, so the shell would run the browser WASM renderer; the `/_site/renderer` route is double-prefixed by `web/src/lib/routing/site.ts` (404); the native `captureFrame` IPC returns an unsupported error (`src/svelte_ui.rs`). Activation remains disabled. |

## Phase 6 — Comprehensive Development Acceptance

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Full extended & release-acceptance tier on `dev` | Planned | Orchestrator | All suites, conformance, parity, packaging, CI green | Pending open items above |
| **macOS Support & Smoke Testing** (Metal, non-publishing CI build, packaging, `wry`/`tao`) | **`OWNER_WAIVED`** (physical Metal desktop runtime; CI build Verified) | Helium D + Orchestrator | Enable `wgpu` `metal` feature on macOS, add non-publishing `macos-latest` CI job + `scripts/build-macos.sh`, distinguish build/package vs runtime smoke | CI `51957770288`, `51994019146`, `52028501719`, `52033284833`, `52036146197` **ALL GREEN** (`macos-build` Apple Silicon + `metal` + `svelte-ui` + `chart_presentation::`); physical Metal desktop runtime `OWNER_WAIVED` for `v1.2.0` |
| **Linux Implementation & WebKitGTK Re-audit** | **`OWNER_WAIVED`** (physical Linux GPU desktop runtime; CI build Verified) | Helium D + E | Audit Linux vs Windows parity (Vulkan, FFmpeg, hw decode/encode, WebKitGTK for `wry`, paths, fonts, presentation, replay, CI/packaging) + green `linux-x86_64` CI | CI `51957770288`, `51994019146`, `52028501719`, `52033284833`, `52036146197` **ALL GREEN** (`linux-x86_64` WebKitGTK `svelte-ui`, `renderer-core`, `third_party_licenses/`); physical Linux desktop GPU runtime `OWNER_WAIVED` for `v1.2.0` |
| **AMD & Intel GPU Vendor Compatibility Re-audit** | **`OWNER_WAIVED`** (physical AMD/Intel runtime; audit Verified) | Helium E | Audit adapter selection, readback, blending, AMF/QSV/VA-API/NVENC/software fallback; preserve NVIDIA Direct NVENC perf; honest hardware-vs-unverified matrix | Zero blocking defects: `wgpu::Limits::default()`, `Features::empty()`, `COPY_BYTES_PER_ROW_ALIGNMENT`, safe Vulkan RGBA readback (`0x1002`/`0x8086`), clean sw fallback; physical AMD/Intel runtime `OWNER_WAIVED` for `v1.2.0` (owner will verify AMD when hardware available) |
| **NV12/RGBA Color-Space Parity Investigation** | **`OWNER_WAIVED`** | Helium A | Original criterion: `max_error <= 2` (NOT globally relaxed). Waiver applies strictly to the measured `1 LSB` `swscale` rounding delta. | `frame=1 (x=0, y=2, c=1)` solid red `[220, 20, 30]` (true `G = 20`): **WGPU = `21` (+1 LSB)** vs **CPU `swscale` = `18` (-2 LSB)** (`max_error = 3`; progression `47 → 13 → 3`). Shader untouched; waived by owner directive (2026-12-26) |
| **Cross-Platform Acceptance Matrix** (machine- + human-readable) | Verified | Orchestrator + Helium B | Distinguish Implemented / Compilation verified / Runtime verified / Hardware verified / Unsupported / Unverified (no hardware) in both Markdown and JSON | Created [COMPATIBILITY_MATRIX.md](COMPATIBILITY_MATRIX.md) & [compatibility-matrix.json](compatibility-matrix.json) (`schemaVersion: 1`, `targetRelease: "v1.2.0"`, JSON validated) |
| **Native Android APK** | **`OWNER_EXCLUDED`** | N/A | Permanently excluded from roadmap by owner; zero workers/deps/CI/time. Preserve mobile browser compatibility via existing web renderer. | Owner scope correction (2026-12-26) |

## Final Release Gate — v1.2.0

Release authorization is conditional upon comprehensive acceptance of all mandatory campaign requirements.

Before releasing:

- Reconcile every tracker entry against its complete acceptance criteria.
- Resolve stale, contradictory, duplicated, or missing requirements.
- Verify that all mandatory requirements are Verified or explicitly OWNER_WAIVED.
- Exclude OWNER_EXCLUDED requirements from release gating.
- Run the full extended and release acceptance suites.
- Verify required CI workflows, packaging, runtime behavior, and release documentation.
- Record hardware and platform verification limitations honestly.
- Confirm that no mandatory regression tests remain failing.

After acceptance:

- Complete the v1.2.0 version bump.
- Synchronize dev into main.
- Create and push the v1.2.0 tag.
- Execute the official release workflow.
- Verify the published release and downloadable artifacts.
- Cancel and remove the recovery watchdog.
- Verify that no campaign wakeups remain.
- Mark the campaign complete and produce the final consolidated report.

A green CI run alone does not constitute campaign completion.

**Dated note (2026-12-26):** `v1.2.0` is tagged but not published. The release run was cancelled intentionally by the owner, and the latest published release is `v1.1.2`. The campaign is not complete. The recovery watchdog section above is unchanged.
## Claude-led maintenance, 2026-12-26 (uncommitted working tree)

This section is newer than the dated notes in the rows above. Historical rows and deferral records are retained. The owner reopened all `OWNER_DEFERRED` items for maintenance; experimental labels and disabled defaults are unchanged, and `OWNER_WAIVED` / `OWNER_EXCLUDED` items are unaffected.

| Item | Status | Evidence | Remaining |
| --- | --- | --- | --- |
| Four-digit combo clipping | Fixed, awaiting owner visual review | `combo_number_surface_never_clips_real_glyphs_or_effects` and `..._on_wgpu` pass; browser mirror ported and WASM rebuilt | No live MV export or real-browser capture |
| Svelte desktop (reopened) | Implemented but not verified | Compiles with `svelte-ui`; `svelte_ui::` tests pass | Never launched in a WebView; activation stays disabled |
| Replay touches (reopened) | In progress | 1.1.5 format established by compatibility research (see `CONFORMANCE.md`); native export and browser export/preview load a replay file | No genuine replay file established; browser WebGPU bitmap path has no overlay; `egui` preview not wired; no real-browser run |
| Chart presentation, intro/AP, 4:3, auto aspect (reopened) | In progress | Audit; camelCase IPC keys now accepted | Browser and Svelte produce no presentation pixels; timing questions open |
| Browser seeking | Planned | Backward seek still replays from frame zero | Checkpoint design needs owner approval |
| Offline WebM export backpressure | Implemented but not verified | Web unit tests | No browser throughput measurement |
| Browser-check temp cleanup | Implemented but not verified | Injected-failure tests | No real Windows Edge run |
| Settings schema adoption, `AppService` migration | Planned | Not started | |

## Subsequent campaign (inactive)

The post-v1.2.0 feature campaign is registered separately and is
`BLOCKED_PENDING_RELEASE`: see [POST_V1_2_0_TRACKER.md](POST_V1_2_0_TRACKER.md)
and [POST_V1_2_0_SPECIFICATION.md](POST_V1_2_0_SPECIFICATION.md). No work on it
is authorized until its activation gate is satisfied.

## v1.2.0 scope amendment: frontend parity and usability (owner, 2026-12-27)

Part of the v1.2.0 acceptance gate; not deferred to the post-v1.2.0 campaign.
Each row quotes its acceptance criterion. Status: Planned, In progress,
Implemented (not verified), Verified, Blocked. "Planned" does not assert the
capability is missing; the parity audit establishes that. The feature matrix
is [RENDERER_UI_FEATURE_PARITY.md](RENDERER_UI_FEATURE_PARITY.md).

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-0-01 | Expand the current v1.2.0 campaign to include comprehensive, bidirectional feature parity between the native desktop application, browser renderer and experimental Svelte desktop application. | Planned | — |
| FP-0-02 | This is authorized v1.2.0 work. Do not defer it to the post-v1.2.0 campaign. | Planned | — |

### 1. Comprehensive feature parity audit

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-1-01 | Audit the actual implementations of: Native egui desktop application. | Planned | — |
| FP-1-02 | Audit the actual implementations of: Browser-based Svelte renderer. | Planned | — |
| FP-1-03 | Audit the actual implementations of: Experimental Svelte desktop application. | Planned | — |
| FP-1-04 | Audit the actual implementations of: Shared application services and frontend adapter contracts. | Planned | — |
| FP-1-05 | Audit the actual implementations of: CLI and headless interfaces where relevant. | Planned | — |
| FP-1-06 | Update `docs/RENDERER_UI_FEATURE_PARITY.md` to establish a comprehensive feature-by-feature matrix. | Planned | — |
| FP-1-07 | For every feature and setting, record: Availability in each frontend. | Planned | — |
| FP-1-08 | For every feature and setting, record: Actual runtime implementation. | Planned | — |
| FP-1-09 | For every feature and setting, record: Default values. | Planned | — |
| FP-1-10 | For every feature and setting, record: Configuration persistence. | Planned | — |
| FP-1-11 | For every feature and setting, record: Functional differences. | Planned | — |
| FP-1-12 | For every feature and setting, record: Platform limitations. | Planned | — |
| FP-1-13 | For every feature and setting, record: Verification evidence. | Planned | — |
| FP-1-14 | For every feature and setting, record: Missing implementation or integration. | Planned | — |
| FP-1-15 | Do not confuse a visible UI control with working functionality. | Planned | — |

### 2. Bidirectional feature parity

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-2-01 | Implement missing functionality in both directions. | Planned | — |
| FP-2-02 | Features available on desktop but missing from the browser should be implemented in the browser. | Planned | — |
| FP-2-03 | Features available in the browser but missing from desktop should be implemented on desktop. | Planned | — |
| FP-2-04 | Features available in either frontend should be accessible through the experimental Svelte desktop application where applicable. | Planned | — |
| FP-2-05 | Audit all existing functionality, not merely the following examples: Chart acquisition and resource management. | Planned | — |
| FP-2-06 | Audit all existing functionality, not merely the following examples: Engine selection and configuration. | Planned | — |
| FP-2-07 | Audit all existing functionality, not merely the following examples: Quick Render. | Planned | — |
| FP-2-08 | Audit all existing functionality, not merely the following examples: Preview and playback controls. | Planned | — |
| FP-2-09 | Audit all existing functionality, not merely the following examples: Timeline seeking. | Planned | — |
| FP-2-10 | Audit all existing functionality, not merely the following examples: Video export. | Planned | — |
| FP-2-11 | Audit all existing functionality, not merely the following examples: Audio controls. | Planned | — |
| FP-2-12 | Audit all existing functionality, not merely the following examples: Variable playback speed and pitch. | Planned | — |
| FP-2-13 | Audit all existing functionality, not merely the following examples: MV configuration. | Planned | — |
| FP-2-14 | Audit all existing functionality, not merely the following examples: Background configuration. | Planned | — |
| FP-2-15 | Audit all existing functionality, not merely the following examples: HUD and presentation profiles. | Planned | — |
| FP-2-16 | Audit all existing functionality, not merely the following examples: Intro and AP ending presentation. | Planned | — |
| FP-2-17 | Audit all existing functionality, not merely the following examples: Replay touch visualization. | Planned | — |
| FP-2-18 | Audit all existing functionality, not merely the following examples: Watermark configuration. | Planned | — |
| FP-2-19 | Audit all existing functionality, not merely the following examples: Aspect ratios and output resolution. | Planned | — |
| FP-2-20 | Audit all existing functionality, not merely the following examples: Encoder, decoder and rendering backend selection. | Planned | — |
| FP-2-21 | Audit all existing functionality, not merely the following examples: Quality and performance settings. | Planned | — |
| FP-2-22 | Audit all existing functionality, not merely the following examples: Experimental VM functionality. | Planned | — |
| FP-2-23 | Audit all existing functionality, not merely the following examples: Render history. | Planned | — |
| FP-2-24 | Audit all existing functionality, not merely the following examples: Progress reporting and cancellation. | Planned | — |
| FP-2-25 | Audit all existing functionality, not merely the following examples: Settings persistence and reset behavior. | Planned | — |
| FP-2-26 | Audit all existing functionality, not merely the following examples: Error reporting and recovery. | Planned | — |
| FP-2-27 | Preserve existing functionality. Do not achieve parity by removing features from the more capable frontend. | Planned | — |
| FP-2-28 | Where browser security restrictions, hardware capabilities or platform APIs make identical functionality impossible, implement the closest technically appropriate equivalent and document the precise limitation. | Planned | — |
| FP-2-29 | Do not use platform limitations as a blanket excuse for incomplete implementation. | Planned | — |

### 3. Browser usability overhaul

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-3-01 | Make the browser renderer substantially easier to use without reducing its capabilities. | Planned | — |
| FP-3-02 | Review the complete workflow from opening the renderer to exporting a finished video. | Planned | — |
| FP-3-03 | Prioritize: A straightforward Quick Render workflow comparable to native desktop. | Planned | — |
| FP-3-04 | Prioritize: Clear chart and resource acquisition. | Planned | — |
| FP-3-05 | Prioritize: Automatic resource resolution where supported. | Planned | — |
| FP-3-06 | Prioritize: Sensible defaults. | Planned | — |
| FP-3-07 | Prioritize: Logical grouping of settings. | Planned | — |
| FP-3-08 | Prioritize: Progressive disclosure of advanced options. | Planned | — |
| FP-3-09 | Prioritize: A dedicated Experiments section. | Planned | — |
| FP-3-10 | Prioritize: Clear preview and export controls. | Planned | — |
| FP-3-11 | Prioritize: Responsive layouts across desktop and tablet screen sizes. | Planned | — |
| FP-3-12 | Prioritize: Elimination of duplicate, confusing or nonfunctional controls. | Planned | — |
| FP-3-13 | Prioritize: Clear validation and actionable error messages. | Planned | — |
| FP-3-14 | Prioritize: Accurate progress and stage reporting. | Planned | — |
| FP-3-15 | Prioritize: Appropriate hardware and codec recommendations. | Planned | — |
| FP-3-16 | Prioritize: Accessible explanations for unsupported configurations. | Planned | — |
| FP-3-17 | Ordinary users should not need to understand WASM, WebGPU, WebCodecs or internal renderer architecture to export a chart. | Planned | — |
| FP-3-18 | Preserve access to advanced controls. | Planned | — |
| FP-3-19 | Do not perform an unnecessary visual redesign or sacrifice functionality for simplicity. | Planned | — |

### 4. Experimental Svelte desktop GUI

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-4-01 | The experimental Svelte desktop application must actually work before v1.2.0 acceptance. | Planned | — |
| FP-4-02 | Complete the existing implementation rather than replacing it with another frontend framework. | Planned | — |
| FP-4-03 | Correct native window initialization and routing. | Planned | — |
| FP-4-04 | Correct loading of bundled frontend assets. | Planned | — |
| FP-4-05 | Functional native DesktopRendererAdapter integration. | Planned | — |
| FP-4-06 | Native backend execution rather than accidentally running the browser WASM backend. | Planned | — |
| FP-4-07 | Native file and directory selection. | Planned | — |
| FP-4-08 | Chart acquisition and resource loading. | Planned | — |
| FP-4-09 | Responsive preview and playback. | Planned | — |
| FP-4-10 | Seeking and audio synchronization. | Planned | — |
| FP-4-11 | Functional export, progress reporting and cancellation. | Planned | — |
| FP-4-12 | Settings and profile persistence. | Planned | — |
| FP-4-13 | Replay and presentation integration. | Planned | — |
| FP-4-14 | Appropriate access to native rendering capabilities. | Planned | — |
| FP-4-15 | Clear error handling. | Planned | — |
| FP-4-16 | Reliable switching between egui and Svelte. | Planned | — |
| FP-4-17 | Safe fallback to egui if Svelte initialization fails. | Planned | — |
| FP-4-18 | Recovery from invalid saved frontend preferences. | Planned | — |
| FP-4-19 | Retain the experimental classification and disabled-by-default policy. | Planned | — |
| FP-4-20 | Once actual end-to-end validation succeeds, restore the user-facing experimental activation control. Do not expose a known-broken activation path. | Planned | — |
| FP-4-21 | Compilation, mocked IPC tests and successful frontend builds are insufficient acceptance evidence. | Planned | — |
| FP-4-22 | Launch the actual packaged desktop application and exercise representative workflows. | Planned | — |

### 5. Shared contracts and implementation

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-5-01 | Consolidate shared functionality where appropriate. | Planned | — |
| FP-5-02 | Continue adoption of: The canonical settings schema. | Planned | — |
| FP-5-03 | Continue adoption of: Shared validation and default values. | Planned | — |
| FP-5-04 | Continue adoption of: RendererBackendAdapter. | Planned | — |
| FP-5-05 | Continue adoption of: AppService. | Planned | — |
| FP-5-06 | Continue adoption of: Shared configuration and resource contracts. | Planned | — |
| FP-5-07 | Ensure frontend settings reach the actual runtime and are not silently ignored. | Planned | — |
| FP-5-08 | Avoid unnecessary duplication of business logic between egui, Svelte desktop and browser implementations. | Planned | — |
| FP-5-09 | Preserve the standalone Node-only web build and existing headless protocol compatibility. | Planned | — |
| FP-5-10 | Do not force browser-specific abstractions onto native rendering hot paths where doing so would introduce unnecessary overhead. | Planned | — |

### 6. Acceptance testing

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-6-01 | Validate actual user workflows across all three graphical frontends. | Planned | — |
| FP-6-02 | At minimum, exercise: Cold application startup. | Planned | — |
| FP-6-03 | At minimum, exercise: Chart acquisition. | Planned | — |
| FP-6-04 | At minimum, exercise: Resource loading. | Planned | — |
| FP-6-05 | At minimum, exercise: Preview playback and seeking. | Planned | — |
| FP-6-06 | At minimum, exercise: Settings changes and persistence. | Planned | — |
| FP-6-07 | At minimum, exercise: Standard video export. | Planned | — |
| FP-6-08 | At minimum, exercise: MV export. | Planned | — |
| FP-6-09 | At minimum, exercise: Variable-speed export. | Planned | — |
| FP-6-10 | At minimum, exercise: Presentation-enabled export. | Planned | — |
| FP-6-11 | At minimum, exercise: Replay visualization where genuine compatible data is available. | Planned | — |
| FP-6-12 | At minimum, exercise: Export cancellation and error recovery. | Planned | — |
| FP-6-13 | At minimum, exercise: Experimental settings. | Planned | — |
| FP-6-14 | At minimum, exercise: Frontend switching and fallback. | Planned | — |
| FP-6-15 | Compare equivalent configurations across frontends using representative real charts. | Planned | — |
| FP-6-16 | Preserve deterministic execution, rendering order, numerical correctness, audio synchronization and CPU/WGPU/browser parity. | Planned | — |
| FP-6-17 | Distinguish: Implemented but unverified functionality. | Planned | — |
| FP-6-18 | Distinguish: Verified real application functionality. | Planned | — |
| FP-6-19 | Distinguish: Genuine platform limitations. | Planned | — |
| FP-6-20 | Distinguish: Outstanding defects. | Planned | — |
| FP-6-21 | Distinguish: Existing owner-approved waivers. | Planned | — |
| FP-6-22 | Do not declare full feature parity while known missing functionality remains undocumented or unresolved. | Planned | — |

### 7. Campaign organization

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-7-01 | Add this scope amendment to the canonical v1.2.0 campaign tracker with individual acceptance criteria. | Planned | — |
| FP-7-02 | Sonnet remains responsible for architecture, integration, scheduling, review and acceptance. | Planned | — |
| FP-7-03 | Maintain a maximum of five concurrently active Haiku workers. | Planned | — |
| FP-7-04 | Use available worker slots for: Frontend feature inventory and parity audit. | Planned | — |
| FP-7-05 | Use available worker slots for: Browser usability and missing functionality. | Planned | — |
| FP-7-06 | Use available worker slots for: Native desktop missing functionality. | Planned | — |
| FP-7-07 | Use available worker slots for: Experimental Svelte desktop integration. | Planned | — |
| FP-7-08 | Use available worker slots for: Cross-frontend acceptance testing. | Planned | — |
| FP-7-09 | These are scheduling suggestions, not permission to exceed the existing concurrency limit. | Planned | — |
| FP-7-10 | Do not interrupt or restart current performance investigations or other active assignments. | Planned | — |
| FP-7-11 | Coordinate shared file ownership and avoid redundant builds. | Planned | — |

### 8. Scope and release restrictions

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-8-01 | This amendment concerns parity and usability for existing Sono-Renderer functionality. | Planned | — |
| FP-8-02 | Do not prematurely implement the 14-feature post-v1.2.0 campaign. | Planned | — |
| FP-8-03 | Preserve existing experimental classifications, architectural invariants, owner-approved waivers and permanent exclusions. | Planned | — |
| FP-8-04 | Do not commit, push, modify tags or publish releases without owner authorization. | Planned | — |
| FP-8-05 | Full applicable frontend feature parity, improved browser usability and a genuinely functional experimental Svelte desktop GUI are now part of the v1.2.0 acceptance gate. | Planned | — |
| FP-8-06 | Register these requirements, integrate them into the current execution queue and continue working. | Planned | — |

## v1.2.0 scope amendment: CI/CD, application audit and final acceptance (owner, 2026-12-27)

Supersedes the earlier prohibition on commits and pushes: reviewed increments
may be committed and pushed to `dev`, and accepted v1.2.0 work may be merged
into `main` after the criteria below. Publishing, moving tags and release
changes still need explicit owner authorization. Findings are recorded in
[APPLICATION_AUDIT.md](APPLICATION_AUDIT.md).

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-0-01 | Expand the current v1.2.0 campaign with continuous CI/CD validation, comprehensive application investigation and final integration requirements. | Planned | — |

### 1. Incremental Git and CI/CD authorization

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-1-01 | You are now authorized to commit and push completed, reviewed implementation increments to `dev`. | Planned | — |
| CA-1-02 | This supersedes the previous prohibition on commits and pushes within the scope of the current v1.2.0 campaign. | Planned | — |
| CA-1-03 | Keep `dev` as the primary integration branch. | Planned | — |
| CA-1-04 | Create logically grouped commits with accurate descriptions. | Planned | — |
| CA-1-05 | Preserve unrelated owner changes and untracked files. | Planned | — |
| CA-1-06 | Review worker changes before committing. | Planned | — |
| CA-1-07 | Run appropriate targeted local tests before pushing. | Planned | — |
| CA-1-08 | Push meaningful implementation increments rather than waiting until the entire campaign is complete. | Planned | — |
| CA-1-09 | Use the GitHub CLI (`gh`) to inspect workflow runs, job statuses, failures and artifacts. | Planned | — |
| CA-1-10 | Investigate and correct CI failures incrementally. | Planned | — |
| CA-1-11 | Distinguish infrastructure failures from implementation failures. | Planned | — |
| CA-1-12 | Reuse existing successful build and test evidence where valid. | Planned | — |
| CA-1-13 | Avoid triggering redundant workflows for trivial or incomplete changes. | Planned | — |
| CA-1-14 | Do not bypass branch protection, disable required checks, weaken tests or manipulate workflow results to obtain a passing status. | Planned | — |
| CA-1-15 | Sonnet owns Git operations and integration. Haiku workers must not independently push competing changes. | Planned | — |

### 2. Continuous acceptance through GitHub Actions

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-2-01 | Use CI/CD as an ongoing validation mechanism, not merely a final release step. | Planned | — |
| CA-2-02 | Review the existing workflows and determine whether they adequately cover: Windows builds and tests. | Planned | — |
| CA-2-03 | Review the existing workflows and determine whether they adequately cover: Linux builds and tests. | Planned | — |
| CA-2-04 | Review the existing workflows and determine whether they adequately cover: macOS builds and tests. | Planned | — |
| CA-2-05 | Review the existing workflows and determine whether they adequately cover: Native CPU rendering. | Planned | — |
| CA-2-06 | Review the existing workflows and determine whether they adequately cover: WGPU rendering where available. | Planned | — |
| CA-2-07 | Review the existing workflows and determine whether they adequately cover: Browser and WASM builds. | Planned | — |
| CA-2-08 | Review the existing workflows and determine whether they adequately cover: Standalone Node-only web builds. | Planned | — |
| CA-2-09 | Review the existing workflows and determine whether they adequately cover: Experimental Svelte desktop builds. | Planned | — |
| CA-2-10 | Review the existing workflows and determine whether they adequately cover: Frontend tests and type checking. | Planned | — |
| CA-2-11 | Review the existing workflows and determine whether they adequately cover: CLI and headless protocol compatibility. | Planned | — |
| CA-2-12 | Review the existing workflows and determine whether they adequately cover: Formatting and applicable lint checks. | Planned | — |
| CA-2-13 | Review the existing workflows and determine whether they adequately cover: Packaging and artifact integrity. | Planned | — |
| CA-2-14 | Review the existing workflows and determine whether they adequately cover: Regression and differential testing. | Planned | — |
| CA-2-15 | Improve workflow coverage where justified by identified gaps. | Planned | — |
| CA-2-16 | Use `gh run list`, `gh run view`, `gh run watch`, `gh run download` and related commands as appropriate. | Planned | — |
| CA-2-17 | Continue independent implementation and investigation while CI runs, provided the work does not invalidate the tested snapshot. | Planned | — |
| CA-2-18 | Track which exact commit each successful workflow validates. | Planned | — |
| CA-2-19 | A passing workflow on an older commit is not evidence that subsequent changes pass. | Planned | — |

### 3. Application-wide investigative audit

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-3-01 | Conduct a comprehensive investigation of Sono-Renderer for existing functionality that may be broken, incomplete, misleading, inconsistent or incorrectly implemented. | Planned | — |
| CA-3-02 | Do not limit the investigation to currently known defects. | Planned | — |
| CA-3-03 | Approach the application as both a developer and an ordinary user attempting to render charts. | Planned | — |
| CA-3-04 | Audit all supported interfaces, including native egui, browser Svelte, experimental Svelte desktop, CLI and headless APIs. | Planned | — |
| CA-3-05 | Investigate the following categories and any additional existing functionality discovered during the audit. | Planned | — |
| CA-3-06 | A. Controls and configuration: Controls that do nothing. | Planned | — |
| CA-3-07 | A. Controls and configuration: Settings that never reach the runtime. | Planned | — |
| CA-3-08 | A. Controls and configuration: Incorrect defaults. | Planned | — |
| CA-3-09 | A. Controls and configuration: Settings that fail to persist. | Planned | — |
| CA-3-10 | A. Controls and configuration: Reset behavior. | Planned | — |
| CA-3-11 | A. Controls and configuration: Conflicting or duplicate controls. | Planned | — |
| CA-3-12 | A. Controls and configuration: Invalid configuration combinations. | Planned | — |
| CA-3-13 | A. Controls and configuration: Experimental options that activate unintended behavior. | Planned | — |
| CA-3-14 | A. Controls and configuration: Settings that appear supported but are ignored. | Planned | — |
| CA-3-15 | A. Controls and configuration: Incorrect capability detection. | Planned | — |
| CA-3-16 | B. Rendering correctness: HUD placement and clipping. | Planned | — |
| CA-3-17 | B. Rendering correctness: Particle rendering and blending. | Planned | — |
| CA-3-18 | B. Rendering correctness: Background and MV behavior. | Planned | — |
| CA-3-19 | B. Rendering correctness: Watermark positioning and scaling. | Planned | — |
| CA-3-20 | B. Rendering correctness: Presentation sequences. | Planned | — |
| CA-3-21 | B. Rendering correctness: Replay visualization. | Planned | — |
| CA-3-22 | B. Rendering correctness: Aspect-ratio handling. | Planned | — |
| CA-3-23 | B. Rendering correctness: Unusual resolutions and frame rates. | Planned | — |
| CA-3-24 | B. Rendering correctness: Variable-speed rendering. | Planned | — |
| CA-3-25 | B. Rendering correctness: Scoring and gameplay timing. | Planned | — |
| CA-3-26 | B. Rendering correctness: CPU, WGPU and browser discrepancies. | Planned | — |
| CA-3-27 | B. Rendering correctness: First-frame and final-frame behavior. | Planned | — |
| CA-3-28 | B. Rendering correctness: Long-duration rendering. | Planned | — |
| CA-3-29 | C. Audio and synchronization: Missing or duplicated sound effects. | Planned | — |
| CA-3-30 | C. Audio and synchronization: BGM offsets. | Planned | — |
| CA-3-31 | C. Audio and synchronization: Pitch preservation and pitch shifting. | Planned | — |
| CA-3-32 | C. Audio and synchronization: Audio muting. | Planned | — |
| CA-3-33 | C. Audio and synchronization: Preview audio synchronization. | Planned | — |
| CA-3-34 | C. Audio and synchronization: MV synchronization. | Planned | — |
| CA-3-35 | C. Audio and synchronization: Presentation audio. | Planned | — |
| CA-3-36 | C. Audio and synchronization: Audio duration and sample timing. | Planned | — |
| CA-3-37 | C. Audio and synchronization: Seeking and playback transitions. | Planned | — |
| CA-3-38 | D. Resource and engine handling: Chart acquisition. | Planned | — |
| CA-3-39 | D. Resource and engine handling: Engine resolution. | Planned | — |
| CA-3-40 | D. Resource and engine handling: Resource overrides. | Planned | — |
| CA-3-41 | D. Resource and engine handling: Missing or corrupted resources. | Planned | — |
| CA-3-42 | D. Resource and engine handling: Cache behavior. | Planned | — |
| CA-3-43 | D. Resource and engine handling: Resource hash validation. | Planned | — |
| CA-3-44 | D. Resource and engine handling: Invalid URLs and failed downloads. | Planned | — |
| CA-3-45 | D. Resource and engine handling: Engine compatibility. | Planned | — |
| CA-3-46 | D. Resource and engine handling: Cold-cache and warm-cache behavior. | Planned | — |
| CA-3-47 | D. Resource and engine handling: Offline behavior where currently supported. | Planned | — |
| CA-3-48 | E. Export and encoding: Codec selection. | Planned | — |
| CA-3-49 | E. Export and encoding: Hardware acceleration selection. | Planned | — |
| CA-3-50 | E. Export and encoding: Software fallbacks. | Planned | — |
| CA-3-51 | E. Export and encoding: Incorrect container or pixel-format combinations. | Planned | — |
| CA-3-52 | E. Export and encoding: Encoder initialization failures. | Planned | — |
| CA-3-53 | E. Export and encoding: Export cancellation. | Planned | — |
| CA-3-54 | E. Export and encoding: Progress reporting and ETA accuracy. | Planned | — |
| CA-3-55 | E. Export and encoding: Output duration and frame counts. | Planned | — |
| CA-3-56 | E. Export and encoding: Incomplete or corrupted output. | Planned | — |
| CA-3-57 | E. Export and encoding: Temporary file cleanup. | Planned | — |
| CA-3-58 | E. Export and encoding: Repeated exports. | Planned | — |
| CA-3-59 | E. Export and encoding: Resource leaks. | Planned | — |
| CA-3-60 | F. Application lifecycle and reliability: Cold startup. | Planned | — |
| CA-3-61 | F. Application lifecycle and reliability: Restart behavior. | Planned | — |
| CA-3-62 | F. Application lifecycle and reliability: Application shutdown. | Planned | — |
| CA-3-63 | F. Application lifecycle and reliability: Closing the application during export. | Planned | — |
| CA-3-64 | F. Application lifecycle and reliability: Failed initialization. | Planned | — |
| CA-3-65 | F. Application lifecycle and reliability: Invalid saved settings. | Planned | — |
| CA-3-66 | F. Application lifecycle and reliability: Frontend switching. | Planned | — |
| CA-3-67 | F. Application lifecycle and reliability: GPU device loss where testable. | Planned | — |
| CA-3-68 | F. Application lifecycle and reliability: Repeated preview initialization. | Planned | — |
| CA-3-69 | F. Application lifecycle and reliability: Memory growth over extended use. | Planned | — |
| CA-3-70 | F. Application lifecycle and reliability: Error recovery. | Planned | — |
| CA-3-71 | F. Application lifecycle and reliability: Unexpected crashes, hangs or deadlocks. | Planned | — |
| CA-3-72 | G. Usability and edge cases: First-time user workflows. | Planned | — |
| CA-3-73 | G. Usability and edge cases: Quick Render. | Planned | — |
| CA-3-74 | G. Usability and edge cases: Narrow windows and tablet layouts. | Planned | — |
| CA-3-75 | G. Usability and edge cases: Long chart titles and filenames. | Planned | — |
| CA-3-76 | G. Usability and edge cases: Unicode and international filenames. | Planned | — |
| CA-3-77 | G. Usability and edge cases: Missing permissions. | Planned | — |
| CA-3-78 | G. Usability and edge cases: Unavailable output directories. | Planned | — |
| CA-3-79 | G. Usability and edge cases: Empty or invalid inputs. | Planned | — |
| CA-3-80 | G. Usability and edge cases: Repeated user actions. | Planned | — |
| CA-3-81 | G. Usability and edge cases: Rapid settings changes. | Planned | — |
| CA-3-82 | G. Usability and edge cases: Unusual but valid configurations. | Planned | — |
| CA-3-83 | G. Usability and edge cases: Misleading error messages. | Planned | — |
| CA-3-84 | G. Usability and edge cases: Controls that appear available when unsupported. | Planned | — |
| CA-3-85 | This list is not exhaustive. | Planned | — |
| CA-3-86 | Actively investigate other suspicious behavior discovered through source inspection, existing documentation, tests and actual application usage. | Planned | — |

### 4. Exploratory and adversarial testing

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-4-01 | Do not rely exclusively on existing automated tests. | Planned | — |
| CA-4-02 | Perform structured exploratory testing against real application builds and representative charts. | Planned | — |
| CA-4-03 | Include: Boundary-value testing. | Planned | — |
| CA-4-04 | Include: Unusual combinations of existing settings. | Planned | — |
| CA-4-05 | Include: Repeated operations. | Planned | — |
| CA-4-06 | Include: Rapid state transitions. | Planned | — |
| CA-4-07 | Include: Invalid input handling. | Planned | — |
| CA-4-08 | Include: Cancellation during different execution stages. | Planned | — |
| CA-4-09 | Include: Configuration persistence across restarts. | Planned | — |
| CA-4-10 | Include: Cross-frontend comparison. | Planned | — |
| CA-4-11 | Include: Long-running preview and export sessions where justified. | Planned | — |
| CA-4-12 | Use bounded, reproducible randomized configuration testing where appropriate. | Planned | — |
| CA-4-13 | Record random seeds and failing configurations so discovered failures can be reproduced. | Planned | — |
| CA-4-14 | Avoid meaningless random testing that merely consumes time or resources. | Planned | — |
| CA-4-15 | Do not modify genuine user resources or delete existing data during destructive or failure-injection tests. Use isolated temporary fixtures. | Planned | — |

### 5. Defect investigation and correction authorization

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-5-01 | You may investigate and fix confirmed defects in existing Sono-Renderer functionality without requesting individual owner authorization for every bug. | Planned | — |
| CA-5-02 | 1. Record the observed or suspected behavior. | Planned | — |
| CA-5-03 | 2. Establish the intended behavior. | Planned | — |
| CA-5-04 | 3. Reproduce the defect where feasible. | Planned | — |
| CA-5-05 | 4. Identify the root cause. | Planned | — |
| CA-5-06 | 5. Implement an appropriate correction. | Planned | — |
| CA-5-07 | 6. Add regression coverage. | Planned | — |
| CA-5-08 | 7. Verify the correction through the relevant actual application path. | Planned | — |
| CA-5-09 | 8. Record any remaining limitations. | Planned | — |
| CA-5-10 | Distinguish confirmed defects from speculative concerns. | Planned | — |
| CA-5-11 | Do not undertake large speculative rewrites or implement post-v1.2.0 features under the justification of bug fixing. | Planned | — |
| CA-5-12 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Unique issue identifiers. | Planned | — |
| CA-5-13 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Affected interfaces. | Planned | — |
| CA-5-14 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Severity and user impact. | Planned | — |
| CA-5-15 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Reproduction steps. | Planned | — |
| CA-5-16 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Root cause. | Planned | — |
| CA-5-17 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Implementation status. | Planned | — |
| CA-5-18 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Relevant commits. | Planned | — |
| CA-5-19 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Verification evidence. | Planned | — |
| CA-5-20 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Remaining limitations. | Planned | — |
| CA-5-21 | Prioritize crashes, incorrect rendering, data loss, unusable workflows and silent failures over minor cosmetic issues. | Planned | — |

### 6. Hardware and platform limitations

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-6-01 | Complete all feasible software implementation, compatibility checks and validation using available resources. | Planned | — |
| CA-6-02 | Where physical hardware or operating systems are unavailable, explicitly document the limitation. | Planned | — |
| CA-6-03 | Examples include: AMD Radeon hardware. | Planned | — |
| CA-6-04 | Examples include: Intel Arc and integrated graphics. | Planned | — |
| CA-6-05 | Examples include: Physical macOS Metal execution. | Planned | — |
| CA-6-06 | Examples include: Linux desktop GPU execution. | Planned | — |
| CA-6-07 | Examples include: Hardware-specific encoding and decoding configurations. | Planned | — |
| CA-6-08 | For each unavailable validation target, record: What functionality is implemented. | Planned | — |
| CA-6-09 | For each unavailable validation target, record: What compile-time or CI evidence exists. | Planned | — |
| CA-6-10 | For each unavailable validation target, record: What software fallback exists. | Planned | — |
| CA-6-11 | For each unavailable validation target, record: What actual hardware verification remains unavailable. | Planned | — |
| CA-6-12 | For each unavailable validation target, record: Why the verification cannot currently be completed. | Planned | — |
| CA-6-13 | For each unavailable validation target, record: Exact recommended verification steps for future hardware access. | Planned | — |
| CA-6-14 | For each unavailable validation target, record: Any known incompatibilities. | Planned | — |
| CA-6-15 | Update `docs/COMPATIBILITY_MATRIX.md` and its machine-readable counterpart. | Planned | — |
| CA-6-16 | Preserve existing owner-approved hardware waivers. | Planned | — |
| CA-6-17 | Do not claim hardware compatibility merely because a build succeeds. | Planned | — |
| CA-6-18 | Unavailable physical hardware does not automatically constitute a software defect, nor does it justify removing support. | Planned | — |
| CA-6-19 | Do not introduce new acceptance waivers without owner approval. | Planned | — |

### 7. Preserve all current workstreams

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-7-01 | Continue all existing v1.2.0 requirements, including: Native and browser performance investigation. | Planned | — |
| CA-7-02 | Continue all existing v1.2.0 requirements, including: Confirmed performance optimizations. | Planned | — |
| CA-7-03 | Continue all existing v1.2.0 requirements, including: Combo clipping validation. | Planned | — |
| CA-7-04 | Continue all existing v1.2.0 requirements, including: Replay correctness and integration. | Planned | — |
| CA-7-05 | Continue all existing v1.2.0 requirements, including: Presentation and aspect-ratio correctness. | Planned | — |
| CA-7-06 | Continue all existing v1.2.0 requirements, including: Browser checkpoint seeking. | Planned | — |
| CA-7-07 | Continue all existing v1.2.0 requirements, including: Shared settings and AppService integration. | Planned | — |
| CA-7-08 | Continue all existing v1.2.0 requirements, including: Bidirectional frontend feature parity. | Planned | — |
| CA-7-09 | Continue all existing v1.2.0 requirements, including: Browser usability improvements. | Planned | — |
| CA-7-10 | Continue all existing v1.2.0 requirements, including: Functional experimental Svelte desktop GUI. | Planned | — |
| CA-7-11 | Continue all existing v1.2.0 requirements, including: Documentation reconciliation. | Planned | — |
| CA-7-12 | Use a maximum of five concurrently active Haiku workers. | Planned | — |
| CA-7-13 | Schedule investigative audits and implementation tasks through available worker slots. | Planned | — |
| CA-7-14 | Sonnet remains responsible for architecture, prioritization, integration, CI/CD, review and final acceptance. | Planned | — |
| CA-7-15 | Avoid competing GPU benchmarks, overlapping source edits and redundant builds. | Planned | — |

### 8. Final integration into main

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-8-01 | Once all current v1.2.0 work is complete: Review the complete campaign tracker. | Planned | — |
| CA-8-02 | Once all current v1.2.0 work is complete: Resolve all outstanding actionable defects. | Planned | — |
| CA-8-03 | Once all current v1.2.0 work is complete: Document genuinely unavailable validation and approved limitations. | Planned | — |
| CA-8-04 | Once all current v1.2.0 work is complete: Verify frontend parity and usability acceptance. | Planned | — |
| CA-8-05 | Once all current v1.2.0 work is complete: Verify the experimental Svelte desktop GUI through actual application execution. | Planned | — |
| CA-8-06 | Once all current v1.2.0 work is complete: Complete required regression and compatibility testing. | Planned | — |
| CA-8-07 | Once all current v1.2.0 work is complete: Verify CI on the final `dev` commit. | Planned | — |
| CA-8-08 | Once all current v1.2.0 work is complete: Confirm documentation accurately describes the final implementation. | Planned | — |
| CA-8-09 | Once all current v1.2.0 work is complete: Confirm the working tree contains no unintended changes. | Planned | — |
| CA-8-10 | Once all current v1.2.0 work is complete: Review the complete `dev` versus `main` difference. | Planned | — |
| CA-8-11 | You are authorized to integrate the completed, accepted v1.2.0 work into `main` after these requirements are satisfied. | Planned | — |
| CA-8-12 | Push the integrated `main` branch and verify its CI workflows. | Planned | — |
| CA-8-13 | Do not force-push or rewrite published branch history unnecessarily. | Planned | — |
| CA-8-14 | If integration introduces failures, investigate and correct them before declaring completion. | Planned | — |

### 9. Release authorization boundary

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-9-01 | Authorization to push `dev` and integrate into `main` is not authorization to publish a release. | Planned | — |
| CA-9-02 | The existing unpublished v1.2.0 tag may point to an outdated commit. | Planned | — |
| CA-9-03 | Report its relationship to the final accepted commit. | Planned | — |
| CA-9-04 | Do not move the tag, initiate publication or modify historical releases without explicit owner authorization. | Planned | — |
| CA-9-05 | After final main CI succeeds, report readiness for official v1.2.0 publication. | Planned | — |
| CA-9-06 | The post-v1.2.0 campaign remains blocked until official publication and asset verification are complete. | Planned | — |

### 10. Final acceptance report

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-10-01 | Produce a consolidated report containing: Completed implementation work. | Planned | — |
| CA-10-02 | Produce a consolidated report containing: Application-wide audit findings. | Planned | — |
| CA-10-03 | Produce a consolidated report containing: Confirmed and corrected defects. | Planned | — |
| CA-10-04 | Produce a consolidated report containing: Frontend feature parity matrix. | Planned | — |
| CA-10-05 | Produce a consolidated report containing: Actual GUI verification results. | Planned | — |
| CA-10-06 | Produce a consolidated report containing: Performance measurements. | Planned | — |
| CA-10-07 | Produce a consolidated report containing: Relevant commits and GitHub workflow runs. | Planned | — |
| CA-10-08 | Produce a consolidated report containing: Platform and hardware compatibility evidence. | Planned | — |
| CA-10-09 | Produce a consolidated report containing: Unavailable hardware validation. | Planned | — |
| CA-10-10 | Produce a consolidated report containing: Owner-approved waivers. | Planned | — |
| CA-10-11 | Produce a consolidated report containing: Remaining limitations. | Planned | — |
| CA-10-12 | Produce a consolidated report containing: Final dev and main commit identities. | Planned | — |
| CA-10-13 | Produce a consolidated report containing: Release readiness. | Planned | — |
| CA-10-14 | Produce a consolidated report containing: Post-v1.2.0 campaign activation status. | Planned | — |
| CA-10-15 | Do not declare the campaign complete while actionable defects or required implementation work remain. | Planned | — |
| CA-10-16 | Register this amendment in the current campaign tracker and continue execution without restarting existing work. | Planned | — |

## v1.2.0 amendment: automatic publication and transition (owner, 2026-12-27)

Supersedes the earlier "do not publish" restrictions, including the earlier
release cancellation. Once every acceptance requirement is met and `main` CI
passes, publish v1.2.0 without further authorization.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| PUB-01 | All actionable v1.2.0 requirements complete and confirmed defects in scope resolved | Planned |
| PUB-02 | Actual frontend workflows verified; regression and compatibility testing complete | Planned |
| PUB-03 | Unavailable hardware validation documented; only existing owner waivers apply, no new ones | Planned |
| PUB-04 | Documentation and tracker accurate | Planned |
| PUB-05 | Final `dev` CI passes; accepted changes merged to `main`; `main` CI passes | Planned |
| PUB-06 | Version numbers, release notes and packaging verified; existing v1.2.0 tag confirmed unpublished | Planned |
| PUB-07 | Unpublished annotated v1.2.0 tag replaced on the accepted `main` commit (no other tag or published release touched) | Planned |
| PUB-08 | Official release workflow run and monitored; failures fixed through `dev` and re-accepted; qualification not bypassed | Planned |
| PUB-09 | Published release, all expected assets and integrity checks verified | Planned |
| PUB-10 | Consolidated v1.2.0 report records commit, tag, workflow runs and assets | Planned |
| PUB-11 | Post-v1.2.0 campaign then activated without further confirmation: audit all 14 areas, reuse evidence, baseline, implement. Its later releases follow its own specification | Planned |
