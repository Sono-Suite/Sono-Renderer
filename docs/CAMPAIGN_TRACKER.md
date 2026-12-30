# Sono-Renderer Six-Phase Campaign Tracker

Branch policy: **`dev` only** until comprehensive final acceptance passes (merge to `main` for v1.2.0 is since authorized, see [GOAL.md](GOAL.md)). Authorized release target: **`v1.2.0`** (merge `dev` → `main`, tag `v1.2.0`, run release workflow, verify published release & artifacts, then cancel watchdog timer). Do **NOT** create a `v1.1.3` tag or release. Leave historical `v1.1.2` untouched.

**Status note (2026-12-28, superseded statements in this file are marked below):** v1.2.0 was
published 2026-12-27 and v1.2.1 on 2026-12-28 (`gh release view`). v1.2.2 was published and
verified on 2026-12-28. The branch-policy, release-target
and watchdog text in this section describes the v1.2.0 campaign and is historical.

## Mandatory Recovery Watchdog

> The timer recorded below belongs to the Gemini/Antigravity watchdog, which is
> independent. Claude Code does not create, change or cancel it. Claude Code
> recovery is described in [CONTINUATION.md](CONTINUATION.md).

Maintain exactly one pending recovery watchdog throughout the active campaign.

Upon every scheduled wakeup, immediately schedule and verify a replacement wakeup five hours from the current time before beginning any recovery, investigation, implementation, testing, or worker dispatch.

When quota exhaustion approaches, reschedule the existing watchdog for approximately one minute after the applicable quota reset, accounting for both five-hour and weekly limits.

Record the current timer ID and expected UTC wakeup below. Update these values whenever the timer changes.

- Current timer: `task-1450`
- Expected wakeup: `2026-12-27T04:58:51Z`

Cancel and remove the watchdog only after successful publication and verification of v1.2.0.

Quota exhaustion is not campaign completion.

> **Superseded 2026-12-27:** at most three Haiku workers; see [GOAL.md](GOAL.md).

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
| AGPL-3.0-or-later migration & `v1.1.2` release | Verified | Orchestrator | Root `LICENSE`, `LICENSE-EXCEPTIONS.md`, releases, CI green | `main` `46a0aca`, release `v1.1.2` (12 assets), CI `51927186599` / `51927186479` / `51927238708` SUCCESS |
| Preview auto-engine fallback & watermark hot-update | Verified | Orchestrator | Auto-resolve engine when unset; watermark hot-update & rotated safe bounds | `dev` `363e45b`; `watermark::` 20/20 passed |
| Extra branch cleanup (`main` and `dev` only) | Verified | Orchestrator | Delete obsolete local/remote branches | Only `main` and `dev` exist |
| Baseline formatting & targeted regression checks | PARTIALLY_VERIFIED (was: In progress) | Orchestrator | `cargo fmt --all -- --check` + targeted suites green per increment | `2c46027` passed `cargo fmt`, `typography::` 4/4, `resource_resolver::` 4/4 |

## Phase 2 — Sono-Overlay Migration, Unified Presentation & MV Background Policy

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| `Sono-Overlay` intro layout (`main2_16-9_1920x1080.object`) & embedded PNGs (`start_grad.png`, `*_bg.png`) | Verified | Orchestrator | Exact coords, decel slide/sweep, cached PNG decode | `5ac8d82`, `81ec97f` |
| Bundled `Noto Sans JP` variable font (`500`–`900`) & SIL OFL 1.1 notice | Verified | Orchestrator | Zero bitmap fallback in presentation, multilingual shaping, OFL notice | `2c46027`, `assets/fonts/NotoSansJP-VF.ttf`, `web/static/fonts/NotoSansJP-VF.ttf`, `third_party_licenses/NotoSansJP-OFL-1.1.txt` |
| Bounded typography/glyph/measurement caches | Verified | Helium B | FIFO cap, hit/miss stats, determinism, invalidation | `2c46027`, `chart_presentation::typography::` 4/4 passed |
| Intro over frozen first gameplay frame | **`OWNER_DEFERRED`** (interactive acceptance deferred; isolated export evidence preserved) | Orchestrator | Capture frame 0 once, reuse across intro without VM re-run or double watermark | `real_chart_presentation_intro_and_ap_results_export` OK (`59.24s`), visually inspected `frozen_intro.png`. Chart presentation marked **`EXPERIMENTAL`** (disabled by default); interactive presentation acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance |
| Pure `assets/ap.mp4` (`ap_43.mp4` 4:3) screen-blended over frozen final gameplay frame (no custom dashboard / badge) | **`OWNER_DEFERRED`** (interactive acceptance deferred; isolated export evidence preserved) | Orchestrator + Helium B | Remove score panel, judgment grid, song card, placeholder jacket, `AUTOPLAY FORECAST` badge; default duration `10.28335s` | Visually inspected `frozen_ap_ending.png` & `ap-ending-mid.png`; `chart_presentation::` 20/20. Marked **`EXPERIMENTAL`** (disabled by default); interactive presentation acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance |
| Unified watermark typography (`Noto Sans JP ExtraBold 800`, desktop CPU & GPU) | Verified | Helium C + Helium A | Reuse shared `typography.rs`, CPU↔GPU parity, rotated bounds, multilingual, cache reuse, `ATTRIBUTION_TEXT` preserved | `watermark::` 22/22, `next_rush_baumkuchen_shared_preview_matches_cpu_reference_on_wgpu` OK (`46.79s`), `browser-core` cfg warnings cleared |
| **Browser watermark typography parity (`wasm32`)** | Verified (production font rasterized in real Chrome) | Helium B + Orchestrator | Share `Noto Sans JP ExtraBold 800` atlas/metrics on `wasm32` so browser & desktop default text match | `web/src/lib/renderer/watermark-typography.ts` + `worker-export.ts` (`loadWatermarkFontFace` gated on `settings.watermark ?? true`) + `watermark-typography.test.ts` (`131/131` web); **real Chrome screenshot `target/acceptance-output/chrome-watermark-800.png` verified** (`Noto Sans JP` `800` loaded from `/fonts/NotoSansJP-VF.ttf`, `widthPx: 874.01`, zero fallback/tofu) + `chrome-index.png` (`web/build/`) |
| **MV Background Policy** (SCP background defaults to black when MV enabled) | Verified (desktop + rebuilt WASM synced) | Helium A + B + C | Black default with MV on, normal SCP bg with MV off, explicit override preserved, letterbox/transparent black, preview/export/CPU/GPU/browser/headless | `mv_background_policy_tests` 4/4, `renderer-core` **364/364**, rebuilt `sono-renderer-wasm` synced (`4bc9029`, `3,243,288` B, 35/35 bindings), `web/tests/mv-black-bg-wasm.test.ts` PASSED in Node 24 (`131/131` web tests) |
| Chart acquisition (`src/chart_acquisition.rs`) | Verified (downloader + `AppService` + IPC + `egui` UI; live external server fetch requires network session) | Helium A + D | 9 server prefixes, serde types, URL joiners, bounded/atomic downloader + `AppService` + IPC + `egui` workflow | `chart_acquisition::` **6/6** (`fetch_level_info` + `download_chart_bundle` via repo `curl`, SHA-1 & size bounds), `app_service::` **4/4** (`AppService::acquire_chart`), `svelte_ui::` **8/8** (`acquireChart`), **`src/gui.rs` `"Fetch Chart (ID / URL)"` background-thread workflow** (`cargo check --locked` clean) |
| Unified resource resolver (`src/resource_resolver.rs`) | Verified (cold/warm parity + unit tests) | Helium A | Bounded cache, explicit override protection, standalone `.json`/`.json.gz`, cold/warm/offline integration | `resource_resolver::` **5/5 passed** (incl. `cold_and_warm_cache_resolve_identically`: cold miss → warm hit, identical canonical paths & `chart_cyanvas` detection); wired into `src/video_export.rs` & `src/gui.rs` |
| Independent `hw_mv_decode` & `hw_video_encode` controls + Direct NVENC fallback | Verified | Helium B | Default `true`, serde compat, fallback intact | `8e8cf34`, `hw_mv_decode_policy` 1/1, `cli_tests` 30/30 |
| WebGPU additive particle blending (`blend_mode`) | Verified (CPU↔GPU + TS + rebuilt WASM synced) | Orchestrator | CPU↔GPU parity ≤ 2, TS tests pass, WASM rebuilt | `gpu_render::additive_particle_sprites_match_cpu_and_differ_from_normal` 1/1; `web/tests/webgpu-blend-batch.test.ts` passed; rebuilt `sono-renderer-wasm` synced from CI `52031503961` (`3,243,288` B, **35/35 bindings match**) |
| Exact rational frame-to-audio sample sync (`30`/`60`/`29.97`/`59.94`) | Verified | Orchestrator | `u128` `sample_at_frame`, equal stem padding | `8e8cf34`, `6733a95` (`audio_padding_preserves_legacy_filter_and_pads_both_stems_equally`) |
| Real Intro → Chart → AP Ending MP4 acceptance test + PNG inspection | Verified | Orchestrator | Actual MP4 with frozen frames, pure `ap.mp4` ending, frame count & audio sync verified | `real_chart_presentation_intro_and_ap_results_export` OK (`59.24s`); inspected `frozen_intro.png`, `frozen_chart.png`, `frozen_ap_ending.png` |
| **Experimental Replay Touch Visualization** (semi-transparent grey ring, default off) | **`OWNER_DEFERRED`** (live replay acceptance deferred post-`v1.2.0`; implementation & unit tests preserved) | Helium A + B + C | Audit Sonolus 1.1.5 replay touch data; render recorded touches only (no fabrication); configurable opacity/radius/thickness; native/browser preview & export + real replay file loading | Code, bounded 64 MiB gzip loaders, preview/export hooks & automated tests preserved (`replay_touch::` **6/6**, `replay-touch-export.test.ts`, `npm --prefix web test` **138/138**). Live Sonolus replay ingestion & visual acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance (2026-12-26). **Dated note (2026-12-26):** `set_replay_touch` (`src/offline.rs`) and `setReplayTouchTrack` (`web/src/lib/renderer/client.ts`) have no callers, and no replay touch track is loaded in the browser or native paths. The "preview/export hooks" and "real replay file loading" wording above is overstated: replay ingestion is not connected end-to-end. Status remains `OWNER_DEFERRED`. 2026-12-28 (f7fadb7f): wired in native and browser preview and export; the overlay forces RGB readback; no genuine replay file decoded or end-to-end replay export run. |
| **Regression — Combo Sprite Glow Artifacts** (rectangular box around AP combo digits on non-black MV bg) | PARTIALLY_VERIFIED (was: In progress — reopened 2026-12-26) | Helium A + B + C + E | Identify root cause across straight/premultiplied alpha, additive/normal blend, atlas padding/UV, transparent texel RGB, quad clipping, and CPU/WGPU/WebGPU/reference Sonolus parity; no combo-specific hack; add visual regression test against non-black bg + live MV frames | Fixed in `src/render_ui.rs` & `src/gpu_render.rs` (tail-threshold padding + cap-only edge fade; HDR emission preserved); `glow_and_backlight_over_non_black_background_has_no_sharp_clip_step` 1/1, `raster_glow_retains_hdr_emission_until_draw_opacity` 1/1, `signal_ap_combo_glow_capture_cpu_and_wgpu` 1/1, **`real_signal_mv_export_combo_glow_capture` 1/1 (28.45s, Direct NVENC `nvenc-d3d12`)** — visually inspected `target/signal-glow-check/signal_live_mv_t15.png` (smooth COMBO 142 halo over bright live SIGNAL MV, zero rectangular edge); browser WebGPU live GPU capture unavailable in headless sandbox. **Dated note (2026-12-26):** reopened. The "Verified" regression row was checked only at combo 142; four-digit combos (1000–2545) are still clipped (reproduced). Prior evidence above is preserved; this row cannot return to Verified until four-digit combos pass CPU, WGPU and live MV checks. |
| **Supernova Editor** | **`OWNER_EXCLUDED`** | N/A | Permanently excluded by owner; `TestingSuite/SupernovaEditor/` deleted; **Sono-Overlay** (`AGPL-3.0`) is the sole authoritative presentation reference | Owner exclusion (2026-12-26) |
| **Sono-Overlay `.ped` Asset Audit** | Verified | Orchestrator | Inspect all `.ped` files in `Sono-Overlay`: format, app, licensing, animation/keyframe/layer contents, diffs vs current Sono-Renderer presentation | Only 1 file: `dist/UnCh-fad14eccc82f4077b3955ffa9cf960ef/data.ped` (`60,837` B). Plain-text pipe-delimited `pjsekai-overlay` external scoring telemetry (`v|1.2.1`: `p|assets`, `e|true`, `d|time:score:delta:prog:sprog:rank:combo`) — **not** an animation project/keyframes. Already superseded by `src/sono_overlay_scoring.rs`; presentation animations live in `.object` files (already ported). No missing animation data. |
| **Faithful `Sono-Overlay` Animation Lifecycle** (intro 0..299, dual sweeps, exit 270..299, AP ending 50% dim + audio + final fade 3891..3935 & hold 3891..4000) | **`OWNER_DEFERRED`** (interactive acceptance deferred; isolated E2E export evidence preserved) | Helium A + Orchestrator | Reproduce exact 16:9 & 4:3 `.object` timelines, AP ending audio muxing, dimming, final fade & hold; boundary tests & E2E MP4 across aspect ratios/FPS | Fixed silent AP ending audio in `src/video_export.rs` (`real_chart_presentation_full_ap_ending_audio_fade_hold` 1/1: `339/339` frames, `AP_AUDIO rms=0.070684 peak=0.999969`, `LUMA mid=42.83 tail=0.00`). Marked **`EXPERIMENTAL`** (disabled by default); further interactive presentation remediation `OWNER_DEFERRED` to post-`v1.2.0` maintenance |
| **Experimental 4:3 Rendering & `Sono-Overlay` 4:3 Reference Audit** | **`OWNER_DEFERRED`** (interactive acceptance deferred; isolated 1440×1080 export preserved) | Helium E + Orchestrator | Keep 16:9 default; explicit experimental 4:3 option (1440×1080 ref); faithful `main2_4-3_1440x1080.object` + `ap_43.mp4` composition | `real_chart_presentation_4_3_1440x1080_export` 1/1 (`1440×1080`, 90f, ~3.0s). Further interactive presentation acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance |
| **Ultra-Experimental Arbitrary Resolution Auto-Scaling** | **`OWNER_DEFERRED`** (interactive acceptance deferred; 4 isolated exports preserved) | Helium A + B | Opt-in adaptive mode; retain ultra-experimental label for v1.2.0 | Narrow/portrait overlap fix + `real_arbitrary_resolution_auto_scaling_exports` 1/1 (`1080×1080`, `1920×1200`, `2560×1080`, `720×1280`). Interactive acceptance `OWNER_DEFERRED` to post-`v1.2.0` maintenance |

## Phase 3 — Testing Infrastructure Redesign

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Structured test reporting (`scripts/test_harness.py`) | Verified | Helium D | `test_case_summary`, pass/fail/skip/unsupported distinction, fast-tier enrollment, golden validation | `self-test` PASSED (`harness self-tests passed`); enrolled `native-presentation`, `native-acquisition`, `native-resolver`, `native-vm-oracle`, `web-presentation-parity` |
| Reference VM oracle error-class parity | Verified (production consistency only, not independent evidence) | Helium A | Error-class matching across reference oracle | `8e8cf34`, `reference_vm_oracle` 24/24 passed |
| Web test glob fix (`src/**/*.test.ts`) | Verified | Orchestrator | Discover and run all unit & parity tests | `8e8cf34`, `2c46027` (`npm --prefix web test` 84/84 passed) |
| Golden manifest enrollment (`scripts/test-harness.json`) | Verified | Orchestrator | Non-empty reference checks, no silent auto-regen | Enrolled immutable `tests/golden/presentation-timeline-sync.manifest.json` (`sha256: 0c5a15e7...`, `30`/`60`/`29.97`/`59.94` exact rational sync); `python scripts/test_harness.py golden` (`golden match`) & `self-test` PASSED |
| Differential parity fuzzer (`src/runtime/tests/differential_parity.rs`) | Verified as 3-way production consistency only (not semantic evidence) | Helium C | Exact `to_bits()` parity: `WatchVm::eval` vs `CompiledWatchGraph::eval_compiled` vs `sono_gcc` execution | `runtime::tests::differential_parity::` **3/3 passed in 0.43s** (incl. `differential_parity_fuzzer_3way_eval_compiled_sono_gcc`) |
| Mutation checks & acceptance gate fault-injection | Verified (harness fault-injection) | Orchestrator | Controlled regressions caught by suite | Added enrolled-manifest tamper, missing-provenance, and `test_case_summary` `ignored`/`unexecuted` fault-injection assertions in `scripts/test_harness.py::self_test()` (`harness self-tests passed`) |
| Headless GUI Part II — Preview Boogaloo harness | Verified (`v1.2.0` boundary: Node harness; live native window automation deferred) | Helium B + C | Deterministic clock preview harness + real production module checks + preview/export parity | `web/tests/headless-preview-harness.test.ts` exercises real `createReplayTouchOverlay`, `renderWatermarkTextOnContext`/`WatermarkTypographyCache`, `computeAspectLayout`, and `previewDispose()` idempotency (`npm --prefix web test` **138/138**, `svelte-check` 0/0); live native desktop window automation deferred to post-release maintenance |
| Automated API contract tests (browser & desktop adapters) | PARTIALLY_VERIFIED (was: Implemented but not verified for the desktop adapter (browser `Browser) | Helium C + D | Run identical contract tests against real browser & desktop adapters (schema, ordering, cancellation, capability discovery) | `web/tests/api-contract.test.ts` exercises live `BrowserRendererAdapter` (`npm --prefix web test` **138/138**, `svelte-check` 0/0); `svelte_ui::` **8/8** tests **26** desktop IPC handlers. **Dated note (2026-12-26):** the desktop leg covers Rust IPC dispatch only. These contract tests do not exercise the real `DesktopAdapter` (`web/src/lib/renderer/desktop-adapter.ts`), and `createDesktopAdapter` has no callers in `web/src`. |

## Phase 4 — Application-Wide Modularization

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Stage 1: `src/experimental_vm/` split | Verified | Helium A | `renderer-core` & `experimental_vm::` green | `8e8cf34` (361/361 `renderer-core`, 22/22 `experimental_vm::`) |
| Stage 2: `src/runtime/tests/` split | Verified | Helium C | Thin hub + 4 files, 50 mods, 181 tests | `8e8cf34` (227/227 `runtime::`) |
| Stage 3: `src/watch_runtime/` split | Verified | Helium C | Thin hub + 5 files | `8e8cf34` (32/32 `watch_runtime::`) |
| Stage 4: `src/sono_gcc/` split | Verified | Helium C | Thin hub + 5 files | `8e8cf34` (31/31 `sono_gcc::`) |
| Safe GUI extraction (`src/gui/{watermark_settings,presentation_settings}.rs`) | Verified | Helium C | Preserve behavior & tests | `src/gui.rs` −652 lines, compiled & `render::tests::` 40/40 passed |
| Inline test extraction (`src/job_manager/tests.rs`, `src/render/tests.rs`) | Verified | Helium C | No regressions | `job_manager::tests::` 10/10 (−360 lines), `render::tests::` 40/40 (−1,186 lines) |
| Remaining application modularization (`src/cli/{args,cache}.rs` split; `src/video_export/tests.rs` extracted; `v1.2.0` `AppService` boundary) | Verified (`v1.2.0` boundary; remaining internal `gui.rs`/`main.rs` migration deferred) | Orchestrator + Helium A + D | Extract remaining inline tests & CLI modules; route core entrypoints through `AppService` without regressions | `src/cli/{args,cache}.rs` (`src/main.rs` `7,002 → 6,658`); `src/video_export/tests.rs` (`6,311 → 3,593`, `ab1d6ef`); `Command::ValidateConfig` (`1774`), `Command::RenderConfig` (`1657`), and `src/gui.rs` chart fetch routed through `AppService`. Remaining internal helper migration deferred to post-`v1.2.0` maintenance (accepted by owner 2026-12-26) |

## Phase 5 — Desktop GUI Feature Parity & Standardized Frontend API

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Feature parity matrix (stable egui vs experimental Svelte) | Verified (audit) | Helium E | Classified matrix | Read-only audit complete |
| Standardized API contract (`docs/FRONTEND_API_CONTRACT.md`) | Verified (spec) | Helium E | Shared TS contract + capability matrix | `8e8cf34` |
| Shared Rust `AppService` (`src/app_service.rs`) | Verified (`v1.2.0` boundary: IPC + CLI preflight + `gui.rs` chart fetch; full internal migration deferred) | Helium A + D | Consumed by egui, headless, and Svelte desktop IPC | `app_service::` **4/4** (incl. `acquire_chart` & `PreviewStateSnapshot`); consumed by `src/svelte_ui.rs` (26 IPC handlers, `svelte_ui::` **8/8**), `Command::ValidateConfig` & `Command::RenderConfig` (`src/main.rs`), and `src/gui.rs` chart fetch. Broader internal `gui.rs`/`main.rs` migration deferred to post-`v1.2.0` maintenance |
| Standardized API production adoption (`RendererWorkerClient::asAdapter()`) | PARTIALLY_VERIFIED (was: Implemented but not verified (browser adoption verified; **desktop-fro) | Helium C | `api-contract.ts` implemented and actively called by browser UI routes & desktop Svelte frontend | `web/src/routes/(site)/_site/renderer/+page.svelte` calls `await client.asAdapter().setWatermark(...)`; `client.renderFrame()` composites `replayTouchOverlay.applyToRgb24(...)` (`replay-touch-export.test.ts`, **138/138** web tests, `svelte-check` 0/0). **Dated note (2026-12-26):** the desktop Svelte frontend does not call `createDesktopAdapter`, so the desktop-adoption part of this criterion is not met. |
| Persistent **Experimental Desktop Interface (Svelte)** toggle + restart + fallback | **`OWNER_DEFERRED`** (disabled in `v1.2.0`; saved prefs safely launch `egui`) | Orchestrator + Helium D | Default off, persisted, restart banner/button, safe fallback | Owner retest of `454b80a` passed window size (`1280×820`), restart, persistence, and `SONO_UI_MODE=native` escape hatch, but Svelte frontend still returned HTTP `404`. User-facing activation disabled in `v1.2.0` (`launch_preferred_ui` ignores saved `experimental_svelte_ui`; explicit `SONO_UI_MODE=svelte` override retained for maintenance) |
| Settings — Comprehensive Inventory & Audit | Verified | Helium E | Inventory all settings across egui, Svelte desktop, browser, CLI, API, and saved configs | Full categorized inventory completed (`scope`, `stability`, `apply mode`) |
| Settings — Defect Remediation & Coherent Categories | Verified (schema + `concurrent_sfx_prepass` excluded; live GUI screenshots in Manual Checklist) | Helium B + D | Reorganize into coherent categories; fix inconsistent defaults/validation/descriptions; hide deprecated `concurrent_sfx_prepass` | `web/src/lib/renderer/settings-schema.ts` defines all 8 categories (22 definitions, `concurrent_sfx_prepass` strictly absent); `src/gui/experiments_settings.rs` confirmed zero `concurrent_sfx_prepass` refs |
| Settings — Dedicated **Experiments** Tab (`egui`, Svelte desktop, browser) | OWNER_VERIFICATION_REQUIRED (was: Implemented but not verified) | Helium C + B | Dedicated Experiments tab clearly distinguishing `EXPERIMENTAL` vs `ULTRA EXPERIMENTAL` with reset-to-default | `src/gui/experiments_settings.rs` tab `(7, "Experiments")` with `AspectMode` + `AUTO_SCALING_WARNING`; `web/src/lib/components/ExperimentsPanel.svelte` (`svelte-check` 0/0, **138/138** web tests); live interactive GUI screenshots in Manual Checklist |
| Settings — Shared Architecture, Persistence, Validation & Hot-Update Perf | Verified (`v1.2.0` schema boundary; broader cross-frontend dynamic adoption deferred) | Helium B | Canonical IDs/types/validation/reset; distinguish `AppPref`/`Project`/`Render`/`Preview` | `web/src/lib/renderer/settings-schema.ts` + `web/tests/settings-schema.test.ts` (**4/4**, `138/138` web tests; 22 definitions across 8 categories, `concurrent_sfx_prepass` excluded). Dynamic cross-frontend adoption across legacy `egui`/Svelte controls deferred to post-`v1.2.0` maintenance (accepted by owner 2026-12-26) |
| Settings — Actual GUI & Runtime Acceptance | OWNER_VERIFICATION_REQUIRED (was: In progress (Manual Checklist ready)) | Owner session | Verify end-to-end control -> serialization -> API -> runtime across egui, Svelte desktop & browser + screenshots | Automated schema/IPC/fallback/adapter checks passed; interactive window screenshots consolidated into Manual Acceptance Checklist |
| Experimental Svelte desktop shell (`wry`/`tao`) & feature parity remediation | **`OWNER_DEFERRED`** (implementation preserved; user-facing activation disabled in `v1.2.0`) | Orchestrator + Helium B/C/D/E | Complete `wry`+`tao` IPC bridge to `AppService`, packaging, actual launch smoke | IPC dispatch (`svelte_ui::` **9/9**) and multi-platform compilation preserved, but live frontend returned `404` on owner retest of `454b80a`. Disabled in `v1.2.0` and deferred to post-release maintenance. **Dated note (2026-12-26):** nothing in `web/src` calls `createDesktopAdapter`, so the shell would run the browser WASM renderer; the `/_site/renderer` route is double-prefixed by `web/src/lib/routing/site.ts` (404); the native `captureFrame` IPC returns an unsupported error (`src/svelte_ui.rs`). Activation remains disabled. 2026-12-28: the 404 is fixed in code by d9d0eebf (launch path `/renderer`); owner retest pending. |

## Phase 6 — Comprehensive Development Acceptance

| Requirement | Status | Worker | Acceptance Criteria | Verification Evidence |
| --- | --- | --- | --- | --- |
| Full extended & release-acceptance tier on `dev` | NOT_YET_IMPLEMENTED (was: Planned) | Orchestrator | All suites, conformance, parity, packaging, CI green | Pending open items above |
| **macOS Support & Smoke Testing** (Metal, non-publishing CI build, packaging, `wry`/`tao`) | **`OWNER_WAIVED`** (physical Metal desktop runtime; CI build Verified) | Helium D + Orchestrator | Enable `wgpu` `metal` feature on macOS, add non-publishing `macos-latest` CI job + `scripts/build-macos.sh`, distinguish build/package vs runtime smoke | CI `51957770288`, `51994019146`, `52028501719`, `52033284833`, `52036146197` **ALL GREEN** (`macos-build` Apple Silicon + `metal` + `svelte-ui` + `chart_presentation::`); physical Metal desktop runtime `OWNER_WAIVED` for `v1.2.0` |
| **Linux Implementation & WebKitGTK Re-audit** | **`OWNER_WAIVED`** (physical Linux GPU desktop runtime; CI build Verified) | Helium D + E | Audit Linux vs Windows parity (Vulkan, FFmpeg, hw decode/encode, WebKitGTK for `wry`, paths, fonts, presentation, replay, CI/packaging) + green `linux-x86_64` CI | CI `51957770288`, `51994019146`, `52028501719`, `52033284833`, `52036146197` **ALL GREEN** (`linux-x86_64` WebKitGTK `svelte-ui`, `renderer-core`, `third_party_licenses/`); physical Linux desktop GPU runtime `OWNER_WAIVED` for `v1.2.0` |
| **AMD & Intel GPU Vendor Compatibility Re-audit** | **`OWNER_WAIVED`** (physical AMD/Intel runtime; audit Verified) | Helium E | Audit adapter selection, readback, blending, AMF/QSV/VA-API/NVENC/software fallback; preserve NVIDIA Direct NVENC perf; honest hardware-vs-unverified matrix | Zero blocking defects: `wgpu::Limits::default()`, `Features::empty()`, `COPY_BYTES_PER_ROW_ALIGNMENT`, safe Vulkan RGBA readback (`0x1002`/`0x8086`), clean sw fallback; physical AMD/Intel runtime `OWNER_WAIVED` for `v1.2.0` (owner will verify AMD when hardware available) |
| **NV12/RGBA Color-Space Parity Investigation** | **`OWNER_WAIVED`** | Helium A | Original criterion: `max_error <= 2` (NOT globally relaxed). Waiver applies strictly to the measured `1 LSB` `swscale` rounding delta. | `frame=1 (x=0, y=2, c=1)` solid red `[220, 20, 30]` (true `G = 20`): **WGPU = `21` (+1 LSB)** vs **CPU `swscale` = `18` (-2 LSB)** (`max_error = 3`; progression `47 → 13 → 3`). Shader untouched; waived by owner directive (2026-12-26). Re-run 2026-12-28 (HEAD `3f6332ea`, `cargo test --locked`, managed FFmpeg 8.1 through a redirected LOCALAPPDATA junction): `export_mv::tests::` 10 passed; `video_export::tests::mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition` passed (CPU/WGPU mean-diff and non-catastrophic checks); `gpu_render::tests::interleaved_streaming_mv_streams_keep_their_own_frames` and `released_streaming_mv_stream_frees_its_gpu_slot` passed. No cargo test is NV12-named or asserts the strict `max_error <= 2` on the frame-1 pixel, so this re-run does not re-measure the 3-LSB delta. That comparison is in `artifacts/mv-milestone/validate_mv.py` (not run: it writes tracked artifacts). The 'local MV test fails' note in `docs/V1_3_0_CARRIED_WORK.md` was not reproduced by these tests. |
| **Cross-Platform Acceptance Matrix** (machine- + human-readable) | Verified | Orchestrator + Helium B | Distinguish Implemented / Compilation verified / Runtime verified / Hardware verified / Unsupported / Unverified (no hardware) in both Markdown and JSON | Created [COMPATIBILITY_MATRIX.md](COMPATIBILITY_MATRIX.md) & [compatibility-matrix.json](compatibility-matrix.json) (`schemaVersion: 1`, `targetRelease: "v1.2.0"`, JSON validated) |
| **Native Android APK** | **`OWNER_EXCLUDED`** | N/A | Permanently excluded from roadmap by owner; zero workers/deps/CI/time. Preserve mobile browser compatibility via existing web renderer. | Owner scope correction (2026-12-26) |

## Final Release Gate — v1.2.0

> **Superseded 2026-12-27:** publication is pre-authorized and incomplete
> verification does not block it (see the publication and non-blocking
> amendments below). Achievable work still continues.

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
| Browser seeking | PARTIALLY_VERIFIED (checkpoint seeking, renderer-wasm rebuilt per docs/CONTINUATION.md; no recorded browser run) | Checkpoint restore on backward seek added in `41a90424` | Headless browser run and restore-equivalence check; no approval needed |
| Offline WebM export backpressure | Implemented but not verified | Web unit tests | No browser throughput measurement |
| Browser-check temp cleanup | Implemented but not verified | Injected-failure tests | No real Windows Edge run |
| Settings schema adoption, `AppService` migration | NOT_YET_IMPLEMENTED | Not started | |

## Subsequent campaign (inactive)

The post-v1.2.0 feature campaign is registered separately and is
`BLOCKED_PENDING_RELEASE` (superseded 2026-12-28: the activation gate opened after v1.2.0 was published, and v1.2.1 is published): see [POST_V1_2_0_TRACKER.md](POST_V1_2_0_TRACKER.md)
and [POST_V1_2_0_SPECIFICATION.md](POST_V1_2_0_SPECIFICATION.md). No work on it
is authorized until its activation gate is satisfied. Activation is automatic
after verified v1.2.0 publication.

## v1.2.0 scope amendment: frontend parity and usability (owner, 2026-12-27)

Part of the v1.2.0 acceptance gate; not deferred to the post-v1.2.0 campaign.
Each row quotes its acceptance criterion. Status: Planned, In progress,
Implemented (not verified), Verified, Blocked. "Planned" does not assert the
capability is missing; the parity audit establishes that. The feature matrix
is [RENDERER_UI_FEATURE_PARITY.md](RENDERER_UI_FEATURE_PARITY.md).

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-0-01 | Expand the current v1.2.0 campaign to include comprehensive, bidirectional feature parity between the native desktop application, browser renderer and experimental Svelte desktop application. | VERIFIED | this amendment; docs/RENDERER_UI_FEATURE_PARITY.md |
| FP-0-02 | This is authorized v1.2.0 work. Do not defer it to the post-v1.2.0 campaign. | STANDING_CONSTRAINT | — |

### 1. Comprehensive feature parity audit

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-1-01 | Audit the actual implementations of: Native egui desktop application. | PARTIALLY_VERIFIED | parity matrix sections 1-21 cover each frontend; implementation not re-audited |
| FP-1-02 | Audit the actual implementations of: Browser-based Svelte renderer. | PARTIALLY_VERIFIED | parity matrix sections 1-21 cover each frontend; implementation not re-audited |
| FP-1-03 | Audit the actual implementations of: Experimental Svelte desktop application. | PARTIALLY_VERIFIED | parity matrix sections 1-21 cover each frontend; implementation not re-audited |
| FP-1-04 | Audit the actual implementations of: Shared application services and frontend adapter contracts. | PARTIALLY_VERIFIED | parity matrix sections 1-21 cover each frontend; implementation not re-audited |
| FP-1-05 | Audit the actual implementations of: CLI and headless interfaces where relevant. | PARTIALLY_VERIFIED | parity matrix sections 1-21 cover each frontend; implementation not re-audited |
| FP-1-06 | Update `docs/RENDERER_UI_FEATURE_PARITY.md` to establish a comprehensive feature-by-feature matrix. | VERIFIED | docs/RENDERER_UI_FEATURE_PARITY.md (sections 1-21, verification summary) |
| FP-1-07 | For every feature and setting, record: Availability in each frontend. | PARTIALLY_VERIFIED | matrix present; per-field completeness not reconciled |
| FP-1-08 | For every feature and setting, record: Actual runtime implementation. | PARTIALLY_VERIFIED | matrix present; per-field completeness not reconciled |
| FP-1-09 | For every feature and setting, record: Default values. | PARTIALLY_VERIFIED | matrix present; per-field completeness not reconciled |
| FP-1-10 | For every feature and setting, record: Configuration persistence. | PARTIALLY_VERIFIED | matrix present; per-field completeness not reconciled |
| FP-1-11 | For every feature and setting, record: Functional differences. | PARTIALLY_VERIFIED | matrix present; per-field completeness not reconciled |
| FP-1-12 | For every feature and setting, record: Platform limitations. | PARTIALLY_VERIFIED | matrix present; per-field completeness not reconciled |
| FP-1-13 | For every feature and setting, record: Verification evidence. | PARTIALLY_VERIFIED | matrix present; per-field completeness not reconciled |
| FP-1-14 | For every feature and setting, record: Missing implementation or integration. | PARTIALLY_VERIFIED | matrix present; per-field completeness not reconciled |
| FP-1-15 | Do not confuse a visible UI control with working functionality. | PARTIALLY_VERIFIED | matrix section 19 (duplicate/confusing controls) |

### 2. Bidirectional feature parity

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-2-01 | Implement missing functionality in both directions. | PARTIALLY_VERIFIED | egui and browser parity commits per docs/CONTINUATION.md |
| FP-2-02 | Features available on desktop but missing from the browser should be implemented in the browser. | PARTIALLY_VERIFIED | browser parity finished per CONTINUATION (web tests 207); owner check pending |
| FP-2-03 | Features available in the browser but missing from desktop should be implemented on desktop. | PARTIALLY_VERIFIED | egui parity completed per CONTINUATION; not re-verified |
| FP-2-04 | Features available in either frontend should be accessible through the experimental Svelte desktop application where applicable. | PARTIALLY_VERIFIED | Svelte gaps committed; activation disabled (src/main.rs:1322) |
| FP-2-05 | Audit all existing functionality, not merely the following examples: Chart acquisition and resource management. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-06 | Audit all existing functionality, not merely the following examples: Engine selection and configuration. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-07 | Audit all existing functionality, not merely the following examples: Quick Render. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-08 | Audit all existing functionality, not merely the following examples: Preview and playback controls. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-09 | Audit all existing functionality, not merely the following examples: Timeline seeking. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-10 | Audit all existing functionality, not merely the following examples: Video export. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-11 | Audit all existing functionality, not merely the following examples: Audio controls. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-12 | Audit all existing functionality, not merely the following examples: Variable playback speed and pitch. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-13 | Audit all existing functionality, not merely the following examples: MV configuration. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-14 | Audit all existing functionality, not merely the following examples: Background configuration. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-15 | Audit all existing functionality, not merely the following examples: HUD and presentation profiles. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-16 | Audit all existing functionality, not merely the following examples: Intro and AP ending presentation. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-17 | Audit all existing functionality, not merely the following examples: Replay touch visualization. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-18 | Audit all existing functionality, not merely the following examples: Watermark configuration. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-19 | Audit all existing functionality, not merely the following examples: Aspect ratios and output resolution. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-20 | Audit all existing functionality, not merely the following examples: Encoder, decoder and rendering backend selection. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-21 | Audit all existing functionality, not merely the following examples: Quality and performance settings. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-22 | Audit all existing functionality, not merely the following examples: Experimental VM functionality. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-23 | Audit all existing functionality, not merely the following examples: Render history. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-24 | Audit all existing functionality, not merely the following examples: Progress reporting and cancellation. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-25 | Audit all existing functionality, not merely the following examples: Settings persistence and reset behavior. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-26 | Audit all existing functionality, not merely the following examples: Error reporting and recovery. | PARTIALLY_VERIFIED | audited in parity matrix; implementation gaps remain |
| FP-2-27 | Preserve existing functionality. Do not achieve parity by removing features from the more capable frontend. | STANDING_CONSTRAINT | — |
| FP-2-28 | Where browser security restrictions, hardware capabilities or platform APIs make identical functionality impossible, implement the closest technically appropriate equivalent and document the precise limitation. | PARTIALLY_VERIFIED | limits recorded in parity matrix |
| FP-2-29 | Do not use platform limitations as a blanket excuse for incomplete implementation. | STANDING_CONSTRAINT | — |

### 3. Browser usability overhaul

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-3-01 | Make the browser renderer substantially easier to use without reducing its capabilities. | NOT_YET_IMPLEMENTED | — |
| FP-3-02 | Review the complete workflow from opening the renderer to exporting a finished video. | PARTIALLY_VERIFIED | parity matrix sections 1, 4, 19 |
| FP-3-03 | Prioritize: A straightforward Quick Render workflow comparable to native desktop. | PARTIALLY_VERIFIED | preflight, summary and grouped settings exist; no queue or first-run guidance; no GUI check |
| FP-3-04 | Prioritize: Clear chart and resource acquisition. | PARTIALLY_VERIFIED | parity matrix sections 1, 4, 19 |
| FP-3-05 | Prioritize: Automatic resource resolution where supported. | PARTIALLY_VERIFIED | bundled engine, resources and presentation pack auto-selected; chart acquisition not automated in the browser |
| FP-3-06 | Prioritize: Sensible defaults. | PARTIALLY_VERIFIED | web/src/lib/renderer/settings-schema.ts (8 categories) |
| FP-3-07 | Prioritize: Logical grouping of settings. | PARTIALLY_VERIFIED | web/src/lib/renderer/settings-schema.ts (8 categories) |
| FP-3-08 | Prioritize: Progressive disclosure of advanced options. | PARTIALLY_VERIFIED | Advanced groups use native details, including the moving text watermark (`browser-ui-disclosure.test.ts`, headless screenshots); no GUI check |
| FP-3-09 | Prioritize: A dedicated Experiments section. | PARTIALLY_VERIFIED | web/src/lib/components/ExperimentsPanel.svelte exists |
| FP-3-10 | Prioritize: Clear preview and export controls. | PARTIALLY_VERIFIED | Labelled Preview and Export sections (`browser-ui-disclosure.test.ts`, headless screenshots); no GUI check |
| FP-3-11 | Prioritize: Responsive layouts across desktop and tablet screen sizes. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md B, K |
| FP-3-12 | Prioritize: Elimination of duplicate, confusing or nonfunctional controls. | PARTIALLY_VERIFIED | duplicate controls mostly already removed; desktop export label derived from submitted config; no GUI check |
| FP-3-13 | Prioritize: Clear validation and actionable error messages. | PARTIALLY_VERIFIED | browser quick-render preflight with tests exists (quick-render-preflight.ts); no GUI check |
| FP-3-14 | Prioritize: Accurate progress and stage reporting. | PARTIALLY_VERIFIED | phase, step, frame count and progress bar exist; accuracy not measured |
| FP-3-15 | Prioritize: Appropriate hardware and codec recommendations. | PARTIALLY_VERIFIED | heuristic encoder recommendation (export-recommendation.ts, web tests 256); no encoder probe |
| FP-3-16 | Prioritize: Accessible explanations for unsupported configurations. | PARTIALLY_VERIFIED | preflight explains blocking errors; codec-probe failures not surfaced |
| FP-3-17 | Ordinary users should not need to understand WASM, WebGPU, WebCodecs or internal renderer architecture to export a chart. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md B, K |
| FP-3-18 | Preserve access to advanced controls. | STANDING_CONSTRAINT | — |
| FP-3-19 | Do not perform an unnecessary visual redesign or sacrifice functionality for simplicity. | STANDING_CONSTRAINT | — |

### 4. Experimental Svelte desktop GUI

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-4-01 | The experimental Svelte desktop application must actually work before v1.2.0 acceptance. | PARTIALLY_VERIFIED | packaged startup and one level pick (guide A) |
| FP-4-02 | Complete the existing implementation rather than replacing it with another frontend framework. | STANDING_CONSTRAINT | — |
| FP-4-03 | Correct native window initialization and routing. | PARTIALLY_VERIFIED | packaged window opened; routing history AUD-003 |
| FP-4-04 | Correct loading of bundled frontend assets. | PARTIALLY_VERIFIED | bundled assets loaded in packaged run (guide A) |
| FP-4-05 | Functional native DesktopRendererAdapter integration. | ENVIRONMENT_UNVERIFIED | compiled only; not run in a WebView |
| FP-4-06 | Native backend execution rather than accidentally running the browser WASM backend. | ENVIRONMENT_UNVERIFIED | compiled only; not run in a WebView |
| FP-4-07 | Native file and directory selection. | PARTIALLY_VERIFIED | one file-picker round-trip; directory picker not run |
| FP-4-08 | Chart acquisition and resource loading. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md A3, steps 4-9 |
| FP-4-09 | Responsive preview and playback. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md A3, steps 4-9 |
| FP-4-10 | Seeking and audio synchronization. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md A3, steps 4-9 |
| FP-4-11 | Functional export, progress reporting and cancellation. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md A3, steps 4-9 |
| FP-4-12 | Settings and profile persistence. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md A3, steps 4-9 |
| FP-4-13 | Replay and presentation integration. | KNOWN_LIMITATION | replay/presentation not in shell (guide A4) |
| FP-4-14 | Appropriate access to native rendering capabilities. | ENVIRONMENT_UNVERIFIED | compiled only; not run in a WebView |
| FP-4-15 | Clear error handling. | NOT_YET_IMPLEMENTED | — |
| FP-4-16 | Reliable switching between egui and Svelte. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md A3, steps 4-9 |
| FP-4-17 | Safe fallback to egui if Svelte initialization fails. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md A3, steps 4-9 |
| FP-4-18 | Recovery from invalid saved frontend preferences. | OWNER_VERIFICATION_REQUIRED | docs/OWNER_VERIFICATION_GUIDE.md A3, steps 4-9 |
| FP-4-19 | Retain the experimental classification and disabled-by-default policy. | PARTIALLY_VERIFIED | launch_preferred_ui ignores saved toggle (src/main.rs:1322) |
| FP-4-20 | Once actual end-to-end validation succeeds, restore the user-facing experimental activation control. Do not expose a known-broken activation path. | NOT_YET_IMPLEMENTED | conditional on FP-4-08..18 passing; stays disabled |
| FP-4-21 | Compilation, mocked IPC tests and successful frontend builds are insufficient acceptance evidence. | STANDING_CONSTRAINT | — |
| FP-4-22 | Launch the actual packaged desktop application and exercise representative workflows. | PARTIALLY_VERIFIED | one packaged launch; representative workflows owner-run |

### 5. Shared contracts and implementation

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-5-01 | Consolidate shared functionality where appropriate. | PARTIALLY_VERIFIED | AppService boundary (app_service:: 4/4); migration remaining |
| FP-5-02 | Continue adoption of: The canonical settings schema. | NOT_YET_IMPLEMENTED | cross-frontend schema adoption not started (tracker row 184) |
| FP-5-03 | Continue adoption of: Shared validation and default values. | PARTIALLY_VERIFIED | settings-schema.test.ts 4/4 |
| FP-5-04 | Continue adoption of: RendererBackendAdapter. | PARTIALLY_VERIFIED | browser adapter in /renderer; desktop adapter has no web/src callers |
| FP-5-05 | Continue adoption of: AppService. | PARTIALLY_VERIFIED | AppService boundary (app_service:: 4/4); migration remaining |
| FP-5-06 | Continue adoption of: Shared configuration and resource contracts. | PARTIALLY_VERIFIED | AppService boundary (app_service:: 4/4); migration remaining |
| FP-5-07 | Ensure frontend settings reach the actual runtime and are not silently ignored. | PARTIALLY_VERIFIED | The unapplied-settings path is not reachable from the web UI, which only calls `setWatermark` on the adapter; export applies these settings itself (guard test `browser-ui-disclosure.test.ts`) |
| FP-5-08 | Avoid unnecessary duplication of business logic between egui, Svelte desktop and browser implementations. | STANDING_CONSTRAINT | — |
| FP-5-09 | Preserve the standalone Node-only web build and existing headless protocol compatibility. | PARTIALLY_VERIFIED | npm --prefix web test 223/223 (AUDIT); standalone build not re-run here |
| FP-5-10 | Do not force browser-specific abstractions onto native rendering hot paths where doing so would introduce unnecessary overhead. | STANDING_CONSTRAINT | — |

### 6. Acceptance testing

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-6-01 | Validate actual user workflows across all three graphical frontends. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-02 | At minimum, exercise: Cold application startup. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-03 | At minimum, exercise: Chart acquisition. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-04 | At minimum, exercise: Resource loading. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-05 | At minimum, exercise: Preview playback and seeking. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-06 | At minimum, exercise: Settings changes and persistence. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-07 | At minimum, exercise: Standard video export. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-08 | At minimum, exercise: MV export. | VERIFIED | MV export exercised through the CLI: `render-video ... --mv "TestingSuite/La Piece Background.mp4"` exit 0, 12 frames 320x180 h264 + aac, NVDEC MV decode, TEMP empty (docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"). Binary predates `2d83b979`/`a4fa4998`; re-run at the final commit before release |
| FP-6-09 | At minimum, exercise: Variable-speed export. | VERIFIED | CLI on NVIDIA (2026-12-28): Horizon at 1.0x, 0.5x preserve-pitch, 2.0x pitch-shift and 0.5x mute gave the expected duration and frame count through direct NVENC; GUI path not exercised |
| FP-6-10 | At minimum, exercise: Presentation-enabled export. | VERIFIED | CLI `render-config` with intro and results (2026-12-28, 72 frames with audio) and `real_chart_presentation_intro_and_ap_results_export` |
| FP-6-11 | At minimum, exercise: Replay visualization where genuine compatible data is available. | OWNER_VERIFICATION_REQUIRED | no genuine replay file; guide D |
| FP-6-12 | At minimum, exercise: Export cancellation and error recovery. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-13 | At minimum, exercise: Experimental settings. | OWNER_VERIFICATION_REQUIRED | guide J (Experiments/Settings GUI) |
| FP-6-14 | At minimum, exercise: Frontend switching and fallback. | OWNER_VERIFICATION_REQUIRED | owner-run GUI workflows; guide A, J |
| FP-6-15 | Compare equivalent configurations across frontends using representative real charts. | PARTIALLY_VERIFIED | CLI flags and JSON config give byte-identical CPU frames on Horizon when start time matches (2026-12-28); egui, Svelte and browser not compared |
| FP-6-16 | Preserve deterministic execution, rendering order, numerical correctness, audio synchronization and CPU/WGPU/browser parity. | STANDING_CONSTRAINT | — |
| FP-6-17 | Distinguish: Implemented but unverified functionality. | VERIFIED | tracker and guide distinguish these categories |
| FP-6-18 | Distinguish: Verified real application functionality. | VERIFIED | tracker and guide distinguish these categories |
| FP-6-19 | Distinguish: Genuine platform limitations. | VERIFIED | tracker and guide distinguish these categories |
| FP-6-20 | Distinguish: Outstanding defects. | VERIFIED | tracker and guide distinguish these categories |
| FP-6-21 | Distinguish: Existing owner-approved waivers. | VERIFIED | tracker and guide distinguish these categories |
| FP-6-22 | Do not declare full feature parity while known missing functionality remains undocumented or unresolved. | STANDING_CONSTRAINT | — |

### 7. Campaign organization

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-7-01 | Add this scope amendment to the canonical v1.2.0 campaign tracker with individual acceptance criteria. | VERIFIED | amendment registered in this tracker |
| FP-7-02 | Sonnet remains responsible for architecture, integration, scheduling, review and acceptance. | STANDING_CONSTRAINT | — |
| FP-7-03 | Maintain a maximum of five concurrently active Haiku workers. | STANDING_CONSTRAINT | non-VM cap 3; five total only during the VM campaign (GOAL.md execution policy, owner 2026-12-27) |
| FP-7-04 | Use available worker slots for: Frontend feature inventory and parity audit. | PARTIALLY_VERIFIED | parity audit and egui/Svelte gaps committed |
| FP-7-05 | Use available worker slots for: Browser usability and missing functionality. | NOT_YET_IMPLEMENTED | — |
| FP-7-06 | Use available worker slots for: Native desktop missing functionality. | PARTIALLY_VERIFIED | parity audit and egui/Svelte gaps committed |
| FP-7-07 | Use available worker slots for: Experimental Svelte desktop integration. | PARTIALLY_VERIFIED | parity audit and egui/Svelte gaps committed |
| FP-7-08 | Use available worker slots for: Cross-frontend acceptance testing. | NOT_YET_IMPLEMENTED | — |
| FP-7-09 | These are scheduling suggestions, not permission to exceed the existing concurrency limit. | STANDING_CONSTRAINT | — |
| FP-7-10 | Do not interrupt or restart current performance investigations or other active assignments. | STANDING_CONSTRAINT | — |
| FP-7-11 | Coordinate shared file ownership and avoid redundant builds. | STANDING_CONSTRAINT | — |

### 8. Scope and release restrictions

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| FP-8-01 | This amendment concerns parity and usability for existing Sono-Renderer functionality. | STANDING_CONSTRAINT | — |
| FP-8-02 | Do not prematurely implement the 14-feature post-v1.2.0 campaign. | STANDING_CONSTRAINT | — |
| FP-8-03 | Preserve existing experimental classifications, architectural invariants, owner-approved waivers and permanent exclusions. | STANDING_CONSTRAINT | — |
| FP-8-04 | Do not commit, push, modify tags or publish releases without owner authorization. | SUPERSEDED (was STANDING_CONSTRAINT) | — |
| FP-8-05 | Full applicable frontend feature parity, improved browser usability and a genuinely functional experimental Svelte desktop GUI are now part of the v1.2.0 acceptance gate. | NOT_YET_IMPLEMENTED | gate open until FP-2 to FP-6 close |
| FP-8-06 | Register these requirements, integrate them into the current execution queue and continue working. | VERIFIED | registered and queued in this tracker |

## v1.2.0 scope amendment: CI/CD, application audit and final acceptance (owner, 2026-12-27)

Supersedes the earlier prohibition on commits and pushes: reviewed increments
may be committed and pushed to `dev`, and accepted v1.2.0 work may be merged
into `main` after the criteria below. Publishing, moving tags and release
changes still need explicit owner authorization. Findings are recorded in
[APPLICATION_AUDIT.md](APPLICATION_AUDIT.md).

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-0-01 | Expand the current v1.2.0 campaign with continuous CI/CD validation, comprehensive application investigation and final integration requirements. | VERIFIED | this amendment |

### 1. Incremental Git and CI/CD authorization

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-1-01 | You are now authorized to commit and push completed, reviewed implementation increments to `dev`. | VERIFIED | owner authorization recorded in this tracker |
| CA-1-02 | This supersedes the previous prohibition on commits and pushes within the scope of the current v1.2.0 campaign. | VERIFIED | owner authorization recorded in this tracker |
| CA-1-03 | Keep `dev` as the primary integration branch. | STANDING_CONSTRAINT | — |
| CA-1-04 | Create logically grouped commits with accurate descriptions. | PARTIALLY_VERIFIED | commits 15ec594, ebec66a; 16 tracked files uncommitted |
| CA-1-05 | Preserve unrelated owner changes and untracked files. | STANDING_CONSTRAINT | — |
| CA-1-06 | Review worker changes before committing. | STANDING_CONSTRAINT | — |
| CA-1-07 | Run appropriate targeted local tests before pushing. | STANDING_CONSTRAINT | — |
| CA-1-08 | Push meaningful implementation increments rather than waiting until the entire campaign is complete. | PARTIALLY_VERIFIED | increments pushed; large uncommitted backlog remains |
| CA-1-09 | Use the GitHub CLI (`gh`) to inspect workflow runs, job statuses, failures and artifacts. | PARTIALLY_VERIFIED | 2026-12-28 read-only `gh run list`/`gh run view` pass: 52345916747 (1c98f74a) success; 52343364748 (3c7e67e5) run failure with `macos-build` cancelled before any runner; 52287836057 `linux-x86_64` failure | 2026-12-28 later read-only check: run 52412516170 (`a4fa4998`) in progress; run 52409001753 (`df1e6fe5`) `failure` with only `macos-build` cancelled (other 12 jobs success).
| CA-1-10 | Investigate and correct CI failures incrementally. | PARTIALLY_VERIFIED | 58ba9f9 Linux packaging fixes; 2026-12-28 classifier gap for web-tree inputs read by the native build fixed locally (scripts/classify_change.py), WASM JIT parity job added for integration runs (`browser-jit-parity`); not yet observed on GitHub |
| CA-1-11 | Distinguish infrastructure failures from implementation failures. | STANDING_CONSTRAINT | — |
| CA-1-12 | Reuse existing successful build and test evidence where valid. | STANDING_CONSTRAINT | — |
| CA-1-13 | Avoid triggering redundant workflows for trivial or incomplete changes. | Implemented but not verified | 15ec594 classifier; 2026-12-28 web-only run 52345916747 skipped native jobs as designed; web-only run 52362675223 (`ae3a9ed1`) skipped `windows-x86_64`, `linux-x86_64` and `macos-build`; docs-only run 52369072864 (`411fb57e`) still in progress when checked. Docs-only run 52369072864 (`411fb57e`, one-file docs change) completed with conclusion success (13 jobs, native jobs included). Its classify-change log says a docs-only push takes the lightweight tier only when the base commit has a successful CI run, and fails open to full CI otherwise, so this run does not show the skip. Stays `Implemented but not verified` |
| CA-1-14 | Do not bypass branch protection, disable required checks, weaken tests or manipulate workflow results to obtain a passing status. | STANDING_CONSTRAINT | — |
| CA-1-15 | Sonnet owns Git operations and integration. Haiku workers must not independently push competing changes. | STANDING_CONSTRAINT | — |

### 2. Continuous acceptance through GitHub Actions

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-2-01 | Use CI/CD as an ongoing validation mechanism, not merely a final release step. | PARTIALLY_VERIFIED | CI runs cited in tracker rows 135-136 |
| CA-2-02 | Review the existing workflows and determine whether they adequately cover: Windows builds and tests. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md (2026-12-28, `ci.yml` 288-295): release build, headless protocol v1, `cargo test --lib`, VM oracle run on push. Gap (CA-2-15): `tests/` integration suite and Windows packaging run only in `release.yml` |
| CA-2-03 | Review the existing workflows and determine whether they adequately cover: Linux builds and tests. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: `ci.yml` 309-377 runs fmt, svelte-ui check, pinned NSE tests, packaging and packaged smoke test, headless protocol. Gap: full `--lib` and `tests/` suites run only in `release.yml` 284-286 |
| CA-2-04 | Review the existing workflows and determine whether they adequately cover: macOS builds and tests. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: NOT adequate. `ci.yml` 379-399 runs `cargo check` (two feature sets) and chart-presentation tests only; no CPU or WGPU render, no headless protocol. Cancelled runs with no runner remain uninvestigated |
| CA-2-05 | Review the existing workflows and determine whether they adequately cover: Native CPU rendering. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: partly covered. CPU unit tests run in the Windows `--lib` step and in `release.yml`; CPU-versus-reference integration tests (`tests/m0.rs`) do not run on push |
| CA-2-06 | Review the existing workflows and determine whether they adequately cover: WGPU rendering where available. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: not covered in CI. No `ci.yml` step selects or requires a GPU adapter; hosted runners are not GPU hosts. Runtime GPU evidence needs owner hardware (CA-6 waivers) |
| CA-2-07 | Review the existing workflows and determine whether they adequately cover: Browser and WASM builds. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: covered. `browser-renderer-wasm` (`ci.yml` 444-476), `browser-renderer-production` (478-534) and `browser-jit-parity` (401-443) |
| CA-2-08 | Review the existing workflows and determine whether they adequately cover: Standalone Node-only web builds. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: covered. `test:standalone-build` in `ci.yml` 513-514; Node-only package smoke test in `release.yml` 369-389 |
| CA-2-09 | Review the existing workflows and determine whether they adequately cover: Experimental Svelte desktop builds. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: compile check only (`cargo check --features svelte-ui` on Linux `ci.yml` 340 and macOS 397). Windows does not build `svelte-ui`; no runtime test in CI |
| CA-2-10 | Review the existing workflows and determine whether they adequately cover: Frontend tests and type checking. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: covered. `npm test` and `npm run check` in `browser-renderer-production` (`ci.yml` 505-510) and `fast-check` (149) |
| CA-2-11 | Review the existing workflows and determine whether they adequately cover: CLI and headless protocol compatibility. | VERIFIED | `scripts/test_headless_protocol.py` in `windows-x86_64` (`ci.yml:291`, step `Headless export protocol v1 compatibility`) and `linux-x86_64` (`ci.yml:371`, step `Smoke-test packaged Linux executable`); both `success` on run `52347936540` (`0d270f6e`); passed locally 2026-12-28 (3 groups). Not re-observed at current HEAD (see CA-2-19) |
| CA-2-12 | Review the existing workflows and determine whether they adequately cover: Formatting and applicable lint checks. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: fmt covered (`ci.yml` 134, 338). Clippy is not in `ci.yml` (only `release.yml` 284); the lint decision is not made, so lint is not adequately covered on push |
| CA-2-13 | Review the existing workflows and determine whether they adequately cover: Packaging and artifact integrity. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: Linux packaged and smoke-tested in `ci.yml` 347-371 with SHA-256 check; Windows packaging and smoke test only in `release.yml` 322-330; checksums and attestations `release.yml` 471-477 |
| CA-2-14 | Review the existing workflows and determine whether they adequately cover: Regression and differential testing. | VERIFIED | Review verdict in docs/CI_ADEQUACY_REVIEW.md: covered on Windows and in `release.yml` (`differential_parity` is a lib test module, `src/runtime/tests.rs:3-4`); Linux runs filtered lib tests only; VM oracle on both (`ci.yml` 140, 295) |
| CA-2-15 | Improve workflow coverage where justified by identified gaps. | PARTIALLY_VERIFIED | Gaps listed in docs/CI_ADEQUACY_REVIEW.md ('Gaps carried to CA-2-15'): no full suite on push, no clippy in `ci.yml`, no GPU execution, Windows packaging only in `release.yml`, `macos-build` compile check only, `svelte-ui` compile-only. Not yet changed in workflows |
| CA-2-16 | Use `gh run list`, `gh run view`, `gh run watch`, `gh run download` and related commands as appropriate. | PARTIALLY_VERIFIED | Read-only `gh run list --branch dev --limit 6 --json databaseId,headSha,conclusion,status` on 2026-12-28 (run IDs in the carried-work section). `gh run view` for the failures not yet read |
| CA-2-17 | Continue independent implementation and investigation while CI runs, provided the work does not invalidate the tested snapshot. | STANDING_CONSTRAINT | — |
| CA-2-18 | Track which exact commit each successful workflow validates. | PARTIALLY_VERIFIED | Commit per run recorded for the six most recent `dev` runs (`gh run list`, docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"). Older runs and the final validated commit not yet recorded |
| CA-2-19 | A passing workflow on an older commit is not evidence that subsequent changes pass. | STANDING_CONSTRAINT | — |

### 3. Application-wide investigative audit

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-3-01 | Conduct a comprehensive investigation of Sono-Renderer for existing functionality that may be broken, incomplete, misleading, inconsistent or incorrectly implemented. | PARTIALLY_VERIFIED | docs/APPLICATION_AUDIT.md (12 entries) |
| CA-3-02 | Do not limit the investigation to currently known defects. | PARTIALLY_VERIFIED | docs/APPLICATION_AUDIT.md (12 entries) |
| CA-3-03 | Approach the application as both a developer and an ordinary user attempting to render charts. | NOT_YET_IMPLEMENTED | — |
| CA-3-04 | Audit all supported interfaces, including native egui, browser Svelte, experimental Svelte desktop, CLI and headless APIs. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-05 | Investigate the following categories and any additional existing functionality discovered during the audit. | PARTIALLY_VERIFIED | docs/APPLICATION_AUDIT.md (12 entries) |
| CA-3-06 | A. Controls and configuration: Controls that do nothing. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-07 | A. Controls and configuration: Settings that never reach the runtime. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-08 | A. Controls and configuration: Incorrect defaults. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-09 | A. Controls and configuration: Settings that fail to persist. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-10 | A. Controls and configuration: Reset behavior. | NOT_YET_IMPLEMENTED | — |
| CA-3-11 | A. Controls and configuration: Conflicting or duplicate controls. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-12 | A. Controls and configuration: Invalid configuration combinations. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-13 | A. Controls and configuration: Experimental options that activate unintended behavior. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-14 | A. Controls and configuration: Settings that appear supported but are ignored. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-15 | A. Controls and configuration: Incorrect capability detection. | NOT_YET_IMPLEMENTED | — |
| CA-3-16 | B. Rendering correctness: HUD placement and clipping. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-17 | B. Rendering correctness: Particle rendering and blending. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-18 | B. Rendering correctness: Background and MV behavior. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-19 | B. Rendering correctness: Watermark positioning and scaling. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-20 | B. Rendering correctness: Presentation sequences. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-21 | B. Rendering correctness: Replay visualization. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-22 | B. Rendering correctness: Aspect-ratio handling. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-23 | B. Rendering correctness: Unusual resolutions and frame rates. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-24 | B. Rendering correctness: Variable-speed rendering. | NOT_YET_IMPLEMENTED | — |
| CA-3-25 | B. Rendering correctness: Scoring and gameplay timing. | NOT_YET_IMPLEMENTED | — |
| CA-3-26 | B. Rendering correctness: CPU, WGPU and browser discrepancies. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-27 | B. Rendering correctness: First-frame and final-frame behavior. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-28 | B. Rendering correctness: Long-duration rendering. | NOT_YET_IMPLEMENTED | — |
| CA-3-29 | C. Audio and synchronization: Missing or duplicated sound effects. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-30 | C. Audio and synchronization: BGM offsets. | NOT_YET_IMPLEMENTED | — |
| CA-3-31 | C. Audio and synchronization: Pitch preservation and pitch shifting. | NOT_YET_IMPLEMENTED | — |
| CA-3-32 | C. Audio and synchronization: Audio muting. | NOT_YET_IMPLEMENTED | — |
| CA-3-33 | C. Audio and synchronization: Preview audio synchronization. | OWNER_VERIFICATION_REQUIRED | owner-run; guide A, B, K |
| CA-3-34 | C. Audio and synchronization: MV synchronization. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-35 | C. Audio and synchronization: Presentation audio. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-36 | C. Audio and synchronization: Audio duration and sample timing. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-37 | C. Audio and synchronization: Seeking and playback transitions. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-38 | D. Resource and engine handling: Chart acquisition. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-39 | D. Resource and engine handling: Engine resolution. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-40 | D. Resource and engine handling: Resource overrides. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-41 | D. Resource and engine handling: Missing or corrupted resources. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-42 | D. Resource and engine handling: Cache behavior. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-43 | D. Resource and engine handling: Resource hash validation. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-44 | D. Resource and engine handling: Invalid URLs and failed downloads. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-45 | D. Resource and engine handling: Engine compatibility. | PARTIALLY_VERIFIED | `renderer.exe nse-status` (2026-12-28, binary 18:14): Engine 2.20.2 (bundled), Skin coconut-next-sekai-1 v4, defaults effects@v5 particles@v3 backgrounds@v2. Compatibility with the Sonolus 1.1.5 Watch target is covered by other rows; not a full engine compatibility run |
| CA-3-46 | D. Resource and engine handling: Cold-cache and warm-cache behavior. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-47 | D. Resource and engine handling: Offline behavior where currently supported. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-48 | E. Export and encoding: Codec selection. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-49 | E. Export and encoding: Hardware acceleration selection. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-50 | E. Export and encoding: Software fallbacks. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-51 | E. Export and encoding: Incorrect container or pixel-format combinations. | NOT_YET_IMPLEMENTED | — |
| CA-3-52 | E. Export and encoding: Encoder initialization failures. | NOT_YET_IMPLEMENTED | — |
| CA-3-53 | E. Export and encoding: Export cancellation. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-54 | E. Export and encoding: Progress reporting and ETA accuracy. | NOT_YET_IMPLEMENTED | — |
| CA-3-55 | E. Export and encoding: Output duration and frame counts. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-56 | E. Export and encoding: Incomplete or corrupted output. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-57 | E. Export and encoding: Temporary file cleanup. | ENVIRONMENT_UNVERIFIED | browser temp cleanup: injected-failure tests only |
| CA-3-58 | E. Export and encoding: Repeated exports. | PARTIALLY_VERIFIED | CLI repeated export (`render-video`, same config three times plus a `wgpu` run and a repeat): decoded video MD5 identical for the three `cpu` repeats and the repeat after `wgpu`; docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28". GUI repeated exports not run |
| CA-3-59 | E. Export and encoding: Resource leaks. | PARTIALLY_VERIFIED | TEMP held 0 entries after each CLI export, including failed exports in the 28-case matrix (`scripts/ca4-export-matrix.sh --seed 1 --random 0`, docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"). No handle or memory measurement; GUI not run |
| CA-3-60 | F. Application lifecycle and reliability: Cold startup. | OWNER_VERIFICATION_REQUIRED | owner-run; guide A, B, K |
| CA-3-61 | F. Application lifecycle and reliability: Restart behavior. | OWNER_VERIFICATION_REQUIRED | owner-run; guide A, B, K |
| CA-3-62 | F. Application lifecycle and reliability: Application shutdown. | NOT_YET_IMPLEMENTED | — |
| CA-3-63 | F. Application lifecycle and reliability: Closing the application during export. | NOT_YET_IMPLEMENTED | — |
| CA-3-64 | F. Application lifecycle and reliability: Failed initialization. | OWNER_VERIFICATION_REQUIRED | owner-run; guide A, B, K |
| CA-3-65 | F. Application lifecycle and reliability: Invalid saved settings. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-66 | F. Application lifecycle and reliability: Frontend switching. | OWNER_VERIFICATION_REQUIRED | owner-run; guide A, B, K |
| CA-3-67 | F. Application lifecycle and reliability: GPU device loss where testable. | NOT_YET_IMPLEMENTED | — |
| CA-3-68 | F. Application lifecycle and reliability: Repeated preview initialization. | NOT_YET_IMPLEMENTED | — |
| CA-3-69 | F. Application lifecycle and reliability: Memory growth over extended use. | NOT_YET_IMPLEMENTED | — |
| CA-3-70 | F. Application lifecycle and reliability: Error recovery. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-71 | F. Application lifecycle and reliability: Unexpected crashes, hangs or deadlocks. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-72 | G. Usability and edge cases: First-time user workflows. | OWNER_VERIFICATION_REQUIRED | owner-run; guide A, B, K |
| CA-3-73 | G. Usability and edge cases: Quick Render. | NOT_YET_IMPLEMENTED | — |
| CA-3-74 | G. Usability and edge cases: Narrow windows and tablet layouts. | NOT_YET_IMPLEMENTED | — |
| CA-3-75 | G. Usability and edge cases: Long chart titles and filenames. | PARTIALLY_VERIFIED | Matrix case `f-long-output-name` (180-character output name) and `f-unicode-output` (Unicode directory and file name) export and pass (`scripts/ca4-export-matrix.sh --seed 1 --random 0`, 2026-12-28). Long chart titles not tested |
| CA-3-76 | G. Usability and edge cases: Unicode and international filenames. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-77 | G. Usability and edge cases: Missing permissions. | NOT_YET_IMPLEMENTED | — |
| CA-3-78 | G. Usability and edge cases: Unavailable output directories. | PARTIALLY_VERIFIED | Output path under a regular file: exit 1, no output, TEMP empty (clean failure). Missing parent directory: created and exported (exit 0). Reserved name `CON`: exit 0 and a directory `CON` created (DEF-CLI-02). Summary text misleading (DEF-CLI-01). See docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28" |
| CA-3-79 | G. Usability and edge cases: Empty or invalid inputs. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-80 | G. Usability and edge cases: Repeated user actions. | NOT_YET_IMPLEMENTED | — |
| CA-3-81 | G. Usability and edge cases: Rapid settings changes. | NOT_YET_IMPLEMENTED | — |
| CA-3-82 | G. Usability and edge cases: Unusual but valid configurations. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-83 | G. Usability and edge cases: Misleading error messages. | PARTIALLY_VERIFIED | DEF-CLI-01 (open defect, not fixed): every failed CLI render reports `Render ended as Failed during an unknown phase.` in the structured summary, although the plain-text cause line is correct (odd size, width 0, output path under a file). docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28" |
| CA-3-84 | G. Usability and edge cases: Controls that appear available when unsupported. | PARTIALLY_VERIFIED | partial: see APPLICATION_AUDIT.md and tracker evidence rows |
| CA-3-85 | This list is not exhaustive. | STANDING_CONSTRAINT | — |
| CA-3-86 | Actively investigate other suspicious behavior discovered through source inspection, existing documentation, tests and actual application usage. | PARTIALLY_VERIFIED | docs/APPLICATION_AUDIT.md (12 entries) |

### 4. Exploratory and adversarial testing

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-4-01 | Do not rely exclusively on existing automated tests. | PARTIALLY_VERIFIED | AUD test runs; parity matrix comparison |
| CA-4-02 | Perform structured exploratory testing against real application builds and representative charts. | PARTIALLY_VERIFIED | Boundary and failure matrix re-run on a real chart (DISPLAYHOLIC level, ProSeka Faithful skin): 28 pass, 0 fail (`scripts/ca4-export-matrix.sh --seed 1 --random 0`, docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"). GUI exploratory testing not run; binary predates `a4fa4998` |
| CA-4-03 | Include: Boundary-value testing. | PARTIALLY_VERIFIED | Boundary set re-run (28-case matrix, docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"): 1x1 and 321x181 exit 1 with `H.264 yuv420p output requires even frame dimensions` (not exported; observation, decide on rounding); 2x2, fps 1 and 120, speed 0.5, 2 and mute all pass. Wide, long and high-resolution boundaries not run |
| CA-4-04 | Include: Unusual combinations of existing settings. | PARTIALLY_VERIFIED | combinations in seed 1 random rows (odd size x speed x audio mode x backend x watermark mode x start); cpu and wgpu both exercised; NVENC/FFmpeg encoder override not yet matrixed |
| CA-4-05 | Include: Repeated operations. | PARTIALLY_VERIFIED | CLI repeated identical exports: three runs with the same arguments give the same decoded video MD5 and 0 TEMP residue; alternating `wgpu` then repeating gives the same MD5 again (docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"). GUI and profile repeats not run |
| CA-4-06 | Include: Rapid state transitions. | NOT_YET_IMPLEMENTED | — |
| CA-4-07 | Include: Invalid input handling. | PARTIALLY_VERIFIED | Matrix failure cases re-run (2026-12-28): truncated, corrupt and empty level; corrupt music; missing level and music; Unicode missing path; zero width/fps/duration/speed all exit 1 with no partial output and no TEMP residue (docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"). Invalid-input messages are not all clear (DEF-CLI-01) |
| CA-4-08 | Include: Cancellation during different execution stages. | PARTIALLY_VERIFIED | SIGKILL mid-render (no graceful cancel tested): leaves sono-final-*.mp4 and sono-video-*.h264 in the output directory and a .pcm in TEMP; unfixed, see notes |
| CA-4-09 | Include: Configuration persistence across restarts. | NOT_YET_IMPLEMENTED | — |
| CA-4-10 | Include: Cross-frontend comparison. | PARTIALLY_VERIFIED | AUD test runs; parity matrix comparison |
| CA-4-11 | Include: Long-running preview and export sessions where justified. | NOT_YET_IMPLEMENTED | — |
| CA-4-12 | Use bounded, reproducible randomized configuration testing where appropriate. | PARTIALLY_VERIFIED | bounded seeded randomized matrix (scripts/ca4-export-matrix.sh --seed N --random 12); seed 1 run 21/21 consistent with expectations |
| CA-4-13 | Record random seeds and failing configurations so discovered failures can be reproduced. | PARTIALLY_VERIFIED | seed 1 recorded in this row; reproduce with `scripts/ca4-export-matrix.sh --seed 1 --random 12 --only '^(f-|r-)'` |
| CA-4-14 | Avoid meaningless random testing that merely consumes time or resources. | STANDING_CONSTRAINT | — |
| CA-4-15 | Do not modify genuine user resources or delete existing data during destructive or failure-injection tests. Use isolated temporary fixtures. | STANDING_CONSTRAINT | — |

### 5. Defect investigation and correction authorization

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-5-01 | You may investigate and fix confirmed defects in existing Sono-Renderer functionality without requesting individual owner authorization for every bug. | STANDING_CONSTRAINT | — |
| CA-5-02 | 1. Record the observed or suspected behavior. | PARTIALLY_VERIFIED | applied to AUD-001..012 entries, not every step |
| CA-5-03 | 2. Establish the intended behavior. | PARTIALLY_VERIFIED | applied to AUD-001..012 entries, not every step |
| CA-5-04 | 3. Reproduce the defect where feasible. | PARTIALLY_VERIFIED | applied to AUD-001..012 entries, not every step |
| CA-5-05 | 4. Identify the root cause. | PARTIALLY_VERIFIED | applied to AUD-001..012 entries, not every step |
| CA-5-06 | 5. Implement an appropriate correction. | PARTIALLY_VERIFIED | applied to AUD-001..012 entries, not every step |
| CA-5-07 | 6. Add regression coverage. | PARTIALLY_VERIFIED | applied to AUD-001..012 entries, not every step |
| CA-5-08 | 7. Verify the correction through the relevant actual application path. | PARTIALLY_VERIFIED | applied to AUD-001..012 entries, not every step |
| CA-5-09 | 8. Record any remaining limitations. | PARTIALLY_VERIFIED | applied to AUD-001..012 entries, not every step |
| CA-5-10 | Distinguish confirmed defects from speculative concerns. | VERIFIED | ledger labels Confirmed / Suspected / Fixed |
| CA-5-11 | Do not undertake large speculative rewrites or implement post-v1.2.0 features under the justification of bug fixing. | STANDING_CONSTRAINT | — |
| CA-5-12 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Unique issue identifiers. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-13 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Affected interfaces. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-14 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Severity and user impact. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-15 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Reproduction steps. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-16 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Root cause. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-17 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Implementation status. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-18 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Relevant commits. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-19 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Verification evidence. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-20 | Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Remaining limitations. | VERIFIED | docs/APPLICATION_AUDIT.md columns present (checked) |
| CA-5-21 | Prioritize crashes, incorrect rendering, data loss, unusable workflows and silent failures over minor cosmetic issues. | PARTIALLY_VERIFIED | AUD-001 ranked first; ordering not formalized |

### 6. Hardware and platform limitations

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-6-01 | Complete all feasible software implementation, compatibility checks and validation using available resources. | PARTIALLY_VERIFIED | feasible software checks run per host |
| CA-6-02 | Where physical hardware or operating systems are unavailable, explicitly document the limitation. | VERIFIED | docs/COMPATIBILITY_MATRIX.md and guide E |
| CA-6-03 | Examples include: AMD Radeon hardware. | OWNER_WAIVED | tracker row 137 (AMD) |
| CA-6-04 | Examples include: Intel Arc and integrated graphics. | OWNER_WAIVED | tracker row 137 (Intel) |
| CA-6-05 | Examples include: Physical macOS Metal execution. | OWNER_WAIVED | tracker row 135 (macOS Metal) |
| CA-6-06 | Examples include: Linux desktop GPU execution. | OWNER_WAIVED | tracker row 136 (Linux GPU) |
| CA-6-07 | Examples include: Hardware-specific encoding and decoding configurations. | KNOWN_LIMITATION | NVENC verified; AMF/QSV/VA-API not available |
| CA-6-08 | For each unavailable validation target, record: What functionality is implemented. | PARTIALLY_VERIFIED | COMPATIBILITY_MATRIX.md per-target records (2026-12-28); CI currency at HEAD still to confirm (2026-12-28 read-only check: latest cited run 52351137946 is `success` on `4221c9f9`, not `HEAD` `0c198ff3`; no run on `HEAD` yet) |
| CA-6-09 | For each unavailable validation target, record: What compile-time or CI evidence exists. | PARTIALLY_VERIFIED | COMPATIBILITY_MATRIX.md per-target records (2026-12-28); CI currency at HEAD still to confirm (2026-12-28 read-only check: latest cited run 52351137946 is `success` on `4221c9f9`, not `HEAD` `0c198ff3`; no run on `HEAD` yet) |
| CA-6-10 | For each unavailable validation target, record: What software fallback exists. | PARTIALLY_VERIFIED | COMPATIBILITY_MATRIX.md per-target records (2026-12-28); CI currency at HEAD still to confirm (2026-12-28 read-only check: latest cited run 52351137946 is `success` on `4221c9f9`, not `HEAD` `0c198ff3`; no run on `HEAD` yet) |
| CA-6-11 | For each unavailable validation target, record: What actual hardware verification remains unavailable. | PARTIALLY_VERIFIED | COMPATIBILITY_MATRIX.md per-target records (2026-12-28); CI currency at HEAD still to confirm (2026-12-28 read-only check: latest cited run 52351137946 is `success` on `4221c9f9`, not `HEAD` `0c198ff3`; no run on `HEAD` yet) |
| CA-6-12 | For each unavailable validation target, record: Why the verification cannot currently be completed. | PARTIALLY_VERIFIED | COMPATIBILITY_MATRIX.md per-target records (2026-12-28); CI currency at HEAD still to confirm (2026-12-28 read-only check: latest cited run 52351137946 is `success` on `4221c9f9`, not `HEAD` `0c198ff3`; no run on `HEAD` yet) |
| CA-6-13 | For each unavailable validation target, record: Exact recommended verification steps for future hardware access. | PARTIALLY_VERIFIED | COMPATIBILITY_MATRIX.md per-target records (2026-12-28); CI currency at HEAD still to confirm (2026-12-28 read-only check: latest cited run 52351137946 is `success` on `4221c9f9`, not `HEAD` `0c198ff3`; no run on `HEAD` yet) |
| CA-6-14 | For each unavailable validation target, record: Any known incompatibilities. | PARTIALLY_VERIFIED | COMPATIBILITY_MATRIX.md per-target records (2026-12-28); CI currency at HEAD still to confirm (2026-12-28 read-only check: latest cited run 52351137946 is `success` on `4221c9f9`, not `HEAD` `0c198ff3`; no run on `HEAD` yet) |
| CA-6-15 | Update `docs/COMPATIBILITY_MATRIX.md` and its machine-readable counterpart. | VERIFIED | `docs/COMPATIBILITY_MATRIX.md` per-target table and `docs/compatibility-matrix.json` `targetRecords` (six records, all eight fields, copied from the Markdown by script, docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"). CI currency for CA-6-08..14 is still open |
| CA-6-16 | Preserve existing owner-approved hardware waivers. | STANDING_CONSTRAINT | — |
| CA-6-17 | Do not claim hardware compatibility merely because a build succeeds. | STANDING_CONSTRAINT | — |
| CA-6-18 | Unavailable physical hardware does not automatically constitute a software defect, nor does it justify removing support. | STANDING_CONSTRAINT | — |
| CA-6-19 | Do not introduce new acceptance waivers without owner approval. | STANDING_CONSTRAINT | — |

### 7. Preserve all current workstreams

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-7-01 | Continue all existing v1.2.0 requirements, including: Native and browser performance investigation. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-02 | Continue all existing v1.2.0 requirements, including: Confirmed performance optimizations. | NOT_YET_IMPLEMENTED | no confirmed optimization implemented (PERFORMANCE_LEDGER) |
| CA-7-03 | Continue all existing v1.2.0 requirements, including: Combo clipping validation. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-04 | Continue all existing v1.2.0 requirements, including: Replay correctness and integration. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-05 | Continue all existing v1.2.0 requirements, including: Presentation and aspect-ratio correctness. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-06 | Continue all existing v1.2.0 requirements, including: Browser checkpoint seeking. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-07 | Continue all existing v1.2.0 requirements, including: Shared settings and AppService integration. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-08 | Continue all existing v1.2.0 requirements, including: Bidirectional frontend feature parity. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-09 | Continue all existing v1.2.0 requirements, including: Browser usability improvements. | NOT_YET_IMPLEMENTED | — |
| CA-7-10 | Continue all existing v1.2.0 requirements, including: Functional experimental Svelte desktop GUI. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-11 | Continue all existing v1.2.0 requirements, including: Documentation reconciliation. | PARTIALLY_VERIFIED | workstream active; see tracker evidence rows |
| CA-7-12 | Use a maximum of five concurrently active Haiku workers. | STANDING_CONSTRAINT (superseded: three) | — |
| CA-7-13 | Schedule investigative audits and implementation tasks through available worker slots. | STANDING_CONSTRAINT | — |
| CA-7-14 | Sonnet remains responsible for architecture, prioritization, integration, CI/CD, review and final acceptance. | STANDING_CONSTRAINT | — |
| CA-7-15 | Avoid competing GPU benchmarks, overlapping source edits and redundant builds. | STANDING_CONSTRAINT | — |

### 8. Final integration into main

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-8-01 | Once all current v1.2.0 work is complete: Review the complete campaign tracker. | PARTIALLY_VERIFIED | this reconciliation pass |
| CA-8-02 | Once all current v1.2.0 work is complete: Resolve all outstanding actionable defects. | NOT_YET_IMPLEMENTED | — |
| CA-8-03 | Once all current v1.2.0 work is complete: Document genuinely unavailable validation and approved limitations. | PARTIALLY_VERIFIED | waivers and limitations in tracker and guide |
| CA-8-04 | Once all current v1.2.0 work is complete: Verify frontend parity and usability acceptance. | NOT_YET_IMPLEMENTED | — |
| CA-8-05 | Once all current v1.2.0 work is complete: Verify the experimental Svelte desktop GUI through actual application execution. | OWNER_VERIFICATION_REQUIRED | guide A |
| CA-8-06 | Once all current v1.2.0 work is complete: Complete required regression and compatibility testing. | NOT_YET_IMPLEMENTED | — |
| CA-8-07 | Once all current v1.2.0 work is complete: Verify CI on the final `dev` commit. | NOT_YET_IMPLEMENTED | — |
| CA-8-08 | Once all current v1.2.0 work is complete: Confirm documentation accurately describes the final implementation. | PARTIALLY_VERIFIED | documentation reconciliation in progress |
| CA-8-09 | Once all current v1.2.0 work is complete: Confirm the working tree contains no unintended changes. | NOT_YET_IMPLEMENTED | 16 tracked files and untracked artifacts/scripts pending |
| CA-8-10 | Once all current v1.2.0 work is complete: Review the complete `dev` versus `main` difference. | NOT_YET_IMPLEMENTED | — |
| CA-8-11 | You are authorized to integrate the completed, accepted v1.2.0 work into `main` after these requirements are satisfied. | STANDING_CONSTRAINT | — |
| CA-8-12 | Push the integrated `main` branch and verify its CI workflows. | NOT_YET_IMPLEMENTED | — |
| CA-8-13 | Do not force-push or rewrite published branch history unnecessarily. | STANDING_CONSTRAINT | — |
| CA-8-14 | If integration introduces failures, investigate and correct them before declaring completion. | NOT_YET_IMPLEMENTED | — |

### 9. Release authorization boundary

> **Superseded 2026-12-27** by the automatic publication amendment below, for
> v1.2.0 only: CA-9-01, CA-9-04, CA-9-05 and FP-8-04. v1.2.1 still needs
> separate publication approval.

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-9-01 | Authorization to push `dev` and integrate into `main` is not authorization to publish a release. | SUPERSEDED (was STANDING_CONSTRAINT) | — |
| CA-9-02 | The existing unpublished v1.2.0 tag may point to an outdated commit. | VERIFIED | `git rev-parse v1.2.0^{commit}` = `83bae159`, an ancestor of `HEAD` (53 commits behind at `d1d78ab5`); `gh release view v1.2.0`: published 2026-12-27T21:39:47Z, targetCommitish `main`. Whether `83bae159` is the final accepted commit is CA-9-03 |
| CA-9-03 | Report its relationship to the final accepted commit. | NOT_YET_IMPLEMENTED | — |
| CA-9-04 | Do not move the tag, initiate publication or modify historical releases without explicit owner authorization. | SUPERSEDED (was STANDING_CONSTRAINT) | — |
| CA-9-05 | After final main CI succeeds, report readiness for official v1.2.0 publication. | SUPERSEDED (was NOT_YET_IMPLEMENTED) | — |
| CA-9-06 | The post-v1.2.0 campaign remains blocked until official publication and asset verification are complete. | STANDING_CONSTRAINT | Superseded 2026-12-28: v1.2.0 published 2026-12-27 (`gh release view`); the gate opened. Row text kept as history. |

### 10. Final acceptance report

| ID | Acceptance criterion | Status | Evidence / limitations |
| --- | --- | --- | --- |
| CA-10-01 | Produce a consolidated report containing: Completed implementation work. | NOT_YET_IMPLEMENTED | — |
| CA-10-02 | Produce a consolidated report containing: Application-wide audit findings. | NOT_YET_IMPLEMENTED | — |
| CA-10-03 | Produce a consolidated report containing: Confirmed and corrected defects. | NOT_YET_IMPLEMENTED | — |
| CA-10-04 | Produce a consolidated report containing: Frontend feature parity matrix. | PARTIALLY_VERIFIED | docs/RENDERER_UI_FEATURE_PARITY.md |
| CA-10-05 | Produce a consolidated report containing: Actual GUI verification results. | OWNER_VERIFICATION_REQUIRED | guide A |
| CA-10-06 | Produce a consolidated report containing: Performance measurements. | NOT_YET_IMPLEMENTED | no baseline measured |
| CA-10-07 | Produce a consolidated report containing: Relevant commits and GitHub workflow runs. | PARTIALLY_VERIFIED | Recent commits and `dev` runs listed in docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"; not the final consolidated list (final `dev` and `main` identities come at release) |
| CA-10-08 | Produce a consolidated report containing: Platform and hardware compatibility evidence. | PARTIALLY_VERIFIED | guide E; tracker waivers; POST_V1_2_0 blocked |
| CA-10-09 | Produce a consolidated report containing: Unavailable hardware validation. | PARTIALLY_VERIFIED | guide E; tracker waivers; POST_V1_2_0 blocked |
| CA-10-10 | Produce a consolidated report containing: Owner-approved waivers. | PARTIALLY_VERIFIED | guide E; tracker waivers; POST_V1_2_0 blocked |
| CA-10-11 | Produce a consolidated report containing: Remaining limitations. | PARTIALLY_VERIFIED | guide E; tracker waivers; POST_V1_2_0 blocked |
| CA-10-12 | Produce a consolidated report containing: Final dev and main commit identities. | PARTIALLY_VERIFIED | Identities on 2026-12-28: `dev` `3eec8547`, `main` `a5992e09` (docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"). Final identities depend on the release commit |
| CA-10-13 | Produce a consolidated report containing: Release readiness. | NOT_YET_IMPLEMENTED | — |
| CA-10-14 | Produce a consolidated report containing: Post-v1.2.0 campaign activation status. | PARTIALLY_VERIFIED | guide E; tracker waivers; POST_V1_2_0 blocked |
| CA-10-15 | Do not declare the campaign complete while actionable defects or required implementation work remain. | STANDING_CONSTRAINT | — |
| CA-10-16 | Register this amendment in the current campaign tracker and continue execution without restarting existing work. | VERIFIED | this amendment registered |

## v1.2.0 amendment: automatic publication and transition (owner, 2026-12-27)

Supersedes the earlier "do not publish" restrictions, including the earlier
release cancellation. Once every acceptance requirement is met and `main` CI
passes, publish v1.2.0 without further authorization.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| PUB-01 | All actionable v1.2.0 requirements complete and confirmed defects in scope resolved | NOT_YET_IMPLEMENTED |
| PUB-02 | Actual frontend workflows verified; regression and compatibility testing complete | NOT_YET_IMPLEMENTED |
| PUB-03 | Unavailable hardware validation documented; only existing owner waivers apply, no new ones | PARTIALLY_VERIFIED — guide documents limitations; tracker reconciled in part |
| PUB-04 | Documentation and tracker accurate | PARTIALLY_VERIFIED — guide documents limitations; tracker reconciled in part |
| PUB-05 | Final `dev` CI passes; accepted changes merged to `main`; `main` CI passes | NOT_YET_IMPLEMENTED |
| PUB-06 | Version numbers, release notes and packaging verified; existing v1.2.0 tag confirmed unpublished | NOT_YET_IMPLEMENTED — *superseded 2026-12-28: v1.2.0 is published (`gh release view v1.2.0`, publishedAt 2026-12-27T21:39:47Z); the "unpublished" premise no longer holds. Not re-evaluated here.* |
| PUB-07 | Unpublished annotated v1.2.0 tag replaced on the accepted `main` commit (no other tag or published release touched) | NOT_YET_IMPLEMENTED — *superseded 2026-12-28: the tag was not replaced after publication; whether it was ever replaced is not verified here.* |
| PUB-08 | Official release workflow run and monitored; failures fixed through `dev` and re-accepted; qualification not bypassed | NOT_YET_IMPLEMENTED |
| PUB-09 | Published release, all expected assets and integrity checks verified | NOT_YET_IMPLEMENTED |
| PUB-10 | Consolidated v1.2.0 report records commit, tag, workflow runs and assets | NOT_YET_IMPLEMENTED |
| PUB-11 | Post-v1.2.0 campaign then activated without further confirmation: audit all 14 areas, reuse evidence, baseline, implement. Its later releases follow its own specification | NOT_YET_IMPLEMENTED |

## v1.2.0 scope amendment: VM semantics, conformance and performance (owner, 2026-12-27)

Each row quotes its acceptance criterion; all are Planned until evidence is
recorded in `VM_CONFORMANCE_AUDIT.md` or `PERFORMANCE_LEDGER.md`. Correctness
and performance acceptance must both pass.

### 1. Testing VM completeness and correctness

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-1-01 | This phase must precede substantive production VM conformance conclusions. | STANDING_CONSTRAINT |
| VM-1-02 | Locate and audit the existing Testing VM, reference interpreter, conformance harnesses, instruction registries and associated fixtures. | VERIFIED — docs/VM_CONFORMANCE_AUDIT.md sections 1-2 |
| VM-1-03 | Establish the exact supported upstream Sonolus specification and instruction set. | PARTIALLY_VERIFIED — 1.1.5 compatibility research only; wiki not fetched |
| VM-1-04 | Investigate: Missing or partially implemented instructions. | PARTIALLY_VERIFIED — audit sections 3-5; Bounce, DrawCurved, AddLifeScheduled gaps |
| VM-1-05 | Investigate: Incorrect instruction semantics. | PARTIALLY_VERIFIED — audit section 6 (suspected) |
| VM-1-06 | Investigate: Incorrect argument evaluation order. | NOT_YET_IMPLEMENTED |
| VM-1-07 | Investigate: Incorrect arity handling. | NOT_YET_IMPLEMENTED |
| VM-1-08 | Investigate: Memory access and mutation behavior. | PARTIALLY_VERIFIED — audit sections 3, 6.1 (denied Set write) |
| VM-1-09 | Investigate: Entity, shared and runtime memory semantics. | PARTIALLY_VERIFIED — audit section 8 (EntityMemoryLength) |
| VM-1-10 | Investigate: Control flow and callback execution. | PARTIALLY_VERIFIED — audit section 8 (callback ordering not established) |
| VM-1-11 | Investigate: Numerical precision and floating-point behavior. | PARTIALLY_VERIFIED — audit section 6.2-6.5 |
| VM-1-12 | Investigate: Integer conversion and bitwise semantics. | PARTIALLY_VERIFIED — audit section 3 (Mod/Round) |
| VM-1-13 | Investigate: Random number generation and determinism. | PARTIALLY_VERIFIED — tests/reference_vm/random.rs (ebec66a); seed assumed |
| VM-1-14 | Investigate: NaN, infinity, signed zero and exceptional numerical inputs. | PARTIALLY_VERIFIED — audit section 6.8 |
| VM-1-15 | Investigate: Boundary conditions and invalid inputs. | PARTIALLY_VERIFIED — audit section 6.9 |
| VM-1-16 | Investigate: Engine lifecycle and callback ordering. | PARTIALLY_VERIFIED — audit section 8 |
| VM-1-17 | Investigate: Observable side effects. | NOT_YET_IMPLEMENTED |
| VM-1-18 | Complete the Testing VM against the applicable official Sonolus specification. | PARTIALLY_VERIFIED — 182/191 official in RefVm; 0/91 experimental (audit section 11) |
| VM-1-19 | Do not merely copy production VM implementations into the Testing VM. Preserve sufficient implementation independence to detect shared semantic errors. | PARTIALLY_VERIFIED — audit section 7 independence assessment |
| VM-1-20 | Use authoritative upstream documentation, available legitimate reference implementations, existing compatibility evidence and reproducible observations to establish expected behavior. | PARTIALLY_VERIFIED — wiki not fetched; expectations marked uncertain |
| VM-1-21 | Where semantics remain ambiguous, document the uncertainty instead of inventing behavior. | VERIFIED — audit sections 1 and 6 record uncertainties |
| VM-1-22 | Establish comprehensive instruction-level tests with independently justified expected results. | PARTIALLY_VERIFIED — instruction-level tests exist for 182 entries |
| VM-1-23 | Include normal cases, boundary cases, exceptional cases, stateful sequences and nested expressions. | NOT_YET_IMPLEMENTED |
| VM-1-24 | The Testing VM must not be considered complete simply because it agrees with the production VM. | STANDING_CONSTRAINT |
| VM-1-25 | The Testing VM should prioritize transparency, correctness and reproducibility. Its independence and clarity take precedence over throughput. The former "improve execution efficiency" wording is superseded by the Testing VM protection policy (the Testing VM is not optimised for speed; see docs/REFERENCE_VM.md). | STANDING_CONSTRAINT |

### 2. Establish VM performance baselines

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-2-01 | Before modifying production VM implementations, establish reproducible performance baselines. | NOT_YET_IMPLEMENTED — no baseline measured (PERFORMANCE_LEDGER) |
| VM-2-02 | Read existing performance documentation, benchmark records, rejected optimization investigations and runtime architecture documentation. | PARTIALLY_VERIFIED — ledger cites PERFORMANCE.md rejected list |
| VM-2-03 | Reuse valid existing benchmark infrastructure. | PARTIALLY_VERIFIED — scripts/benchmark_*.ps1 exist |
| VM-2-04 | Record the exact baseline commit, build configuration, compiler version, hardware, runtime mode, engine version, chart identity and resource hashes. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-05 | Benchmark applicable execution paths: Testing VM. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-06 | Benchmark applicable execution paths: Native strict interpreter. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-07 | Benchmark applicable execution paths: Browser/WASM strict interpreter. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-08 | Benchmark applicable execution paths: Existing optimized interpreter paths. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-09 | Benchmark applicable execution paths: Sono-GCC. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-10 | Benchmark applicable execution paths: Watch-to-WASM JIT. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-11 | Benchmark applicable execution paths: Additive mode. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-12 | Benchmark applicable execution paths: Full Experimental mode. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-13 | Benchmark applicable execution paths: Other existing execution backends discovered during the audit. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-14 | Use release-optimized builds for production performance comparisons. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-15 | Measure both isolated VM execution and representative end-to-end rendering workloads. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-16 | Instruction-level microbenchmarks: Measure representative instruction categories: Scalar arithmetic. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-17 | Instruction-level microbenchmarks: Measure representative instruction categories: Floating-point operations. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-18 | Instruction-level microbenchmarks: Measure representative instruction categories: Mathematical functions. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-19 | Instruction-level microbenchmarks: Measure representative instruction categories: Comparisons and conditional expressions. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-20 | Instruction-level microbenchmarks: Measure representative instruction categories: Control flow. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-21 | Instruction-level microbenchmarks: Measure representative instruction categories: Memory reads and writes. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-22 | Instruction-level microbenchmarks: Measure representative instruction categories: Entity and shared memory access. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-23 | Instruction-level microbenchmarks: Measure representative instruction categories: Random number generation. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-24 | Instruction-level microbenchmarks: Measure representative instruction categories: Integer and bitwise operations. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-25 | Instruction-level microbenchmarks: Measure representative instruction categories: Bulk memory operations. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-26 | Instruction-level microbenchmarks: Measure representative instruction categories: Array operations and reductions. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-27 | Instruction-level microbenchmarks: Measure representative instruction categories: Vector, matrix and quaternion operations. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-28 | Instruction-level microbenchmarks: Measure representative instruction categories: Nested expression evaluation. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-29 | Instruction-level microbenchmarks: Measure representative instruction categories: Callback dispatch. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-30 | Instruction-level microbenchmarks: Ensure benchmarked computations produce observable results and are not eliminated by compiler optimization. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-31 | Runtime-level benchmarks: Measure: Instruction dispatch throughput. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-32 | Runtime-level benchmarks: Measure: Callback execution throughput. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-33 | Runtime-level benchmarks: Measure: Watch evaluation time per frame. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-34 | Runtime-level benchmarks: Measure: Entity traversal and active-entity processing. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-35 | Runtime-level benchmarks: Measure: Memory allocation and initialization overhead. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-36 | Runtime-level benchmarks: Measure: Memory access and cache behavior. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-37 | Runtime-level benchmarks: Measure: Runtime initialization. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-38 | Runtime-level benchmarks: Measure: Engine loading and compilation. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-39 | Runtime-level benchmarks: Measure: Cold-start and warm-cache performance. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-40 | Runtime-level benchmarks: Measure: Checkpoint creation and restoration where applicable. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-41 | Runtime-level benchmarks: Measure: Seeking and state reconstruction. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-42 | Runtime-level benchmarks: Measure: Peak and sustained memory usage. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-43 | Runtime-level benchmarks: Measure: JIT compilation overhead. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-44 | Runtime-level benchmarks: Measure: JIT break-even points. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-45 | Real-engine benchmarks: Use representative locally available charts and engines, including where available: SIGNAL. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-46 | Real-engine benchmarks: Use representative locally available charts and engines, including where available: DisplayHolic. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-47 | Real-engine benchmarks: Use representative locally available charts and engines, including where available: Horizon. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-48 | Real-engine benchmarks: Use representative locally available charts and engines, including where available: What's Up? Pop! | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-49 | Real-engine benchmarks: Use representative locally available charts and engines, including where available: Particle-heavy charts. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-50 | Real-engine benchmarks: Use representative locally available charts and engines, including where available: Entity-heavy charts. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-51 | Real-engine benchmarks: Use representative locally available charts and engines, including where available: Long-duration charts. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-52 | Real-engine benchmarks: Use representative locally available charts and engines, including where available: Charts with substantial callback or memory activity. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-53 | Real-engine benchmarks: Include multiple engines where available to avoid optimizing exclusively for NSE or Project SEKAI workloads. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-54 | Real-engine benchmarks: Measure: Total execution time. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-55 | Real-engine benchmarks: Measure: Simulation and Watch evaluation time. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-56 | Real-engine benchmarks: Measure: Render preparation time. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-57 | Real-engine benchmarks: Measure: Steady-state frame throughput. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-58 | Real-engine benchmarks: Measure: End-to-end export throughput. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-59 | Real-engine benchmarks: Measure: Frame-time distributions. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-60 | Real-engine benchmarks: Measure: Peak memory usage. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-61 | Real-engine benchmarks: Measure: Relevant CPU and GPU utilization. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-62 | Real-engine benchmarks: Separate VM costs from rasterization, decoding, encoding and unrelated application overhead. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |
| VM-2-63 | Real-engine benchmarks: Do not claim a VM performance improvement solely because end-to-end rendering became faster. | NOT_YET_IMPLEMENTED — no VM baseline measured; quiet host required |

### 3. Production VM semantic audit

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-3-01 | After establishing the relevant Testing VM semantics and production performance baselines, investigate the production execution paths. | PARTIALLY_VERIFIED — audit sections 3-6 family comparison |
| VM-3-02 | Include: Native strict interpreter. | PARTIALLY_VERIFIED — audit sections 3-6 family comparison |
| VM-3-03 | Include: Browser/WASM strict interpreter. | PARTIALLY_VERIFIED — audit sections 3-6 family comparison |
| VM-3-04 | Include: Existing optimized interpreter paths. | NOT_YET_IMPLEMENTED |
| VM-3-05 | Include: Sono-GCC. | PARTIALLY_VERIFIED — audit sections 3-6 family comparison |
| VM-3-06 | Include: Watch-to-WASM JIT. | PARTIALLY_VERIFIED — audit sections 3-6 family comparison |
| VM-3-07 | Include: Any other existing execution backend discovered during the audit. | NOT_YET_IMPLEMENTED |
| VM-3-08 | Compare each applicable instruction and observable runtime behavior against the validated Testing VM. | PARTIALLY_VERIFIED — audit sections 3-6 family comparison |
| VM-3-09 | Investigate whether optimizations alter: Evaluation order. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-10 | Investigate whether optimizations alter: Floating-point results. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-11 | Investigate whether optimizations alter: Memory mutation. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-12 | Investigate whether optimizations alter: Random state. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-13 | Investigate whether optimizations alter: Control flow. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-14 | Investigate whether optimizations alter: Callback ordering. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-15 | Investigate whether optimizations alter: Scoring. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-16 | Investigate whether optimizations alter: Audio event generation. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-17 | Investigate whether optimizations alter: Draw packet generation. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-18 | Investigate whether optimizations alter: Particle behavior. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-19 | Investigate whether optimizations alter: Runtime determinism. | NOT_YET_IMPLEMENTED — optimization-alteration investigation not performed |
| VM-3-20 | Preserve the pinned libm version, existing numerical correctness requirements and exact rendering order. | STANDING_CONSTRAINT |
| VM-3-21 | Do not introduce unsafe fast-math transformations. | STANDING_CONSTRAINT |
| VM-3-22 | Do not replace optimized production execution paths with slower reference implementations merely to simplify conformance. | STANDING_CONSTRAINT |

### 4. Experimental Sono-VM investigation

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-4-01 | Audit all existing 91 experimental instructions and runtime extensions. | PARTIALLY_VERIFIED — audit section 2: 91 registry entries, dispatch arms |
| VM-4-02 | Investigate: Instruction registration and dispatch. | PARTIALLY_VERIFIED — audit section 2: 91 registry entries, dispatch arms |
| VM-4-03 | Investigate: Arity and argument validation. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-04 | Investigate: Numerical behavior. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-05 | Investigate: Bulk memory operations. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-06 | Investigate: Array operations and reductions. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-07 | Investigate: Integer and bitwise operations. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-08 | Investigate: Vector, matrix and quaternion operations. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-09 | Investigate: FP64 memory behavior. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-10 | Investigate: Additive mode. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-11 | Investigate: Full Experimental mode. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-12 | Investigate: Official instruction precedence. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-13 | Investigate: Mode isolation. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-14 | Investigate: Cache namespace isolation. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-15 | Investigate: Native and browser consistency where supported. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-16 | Investigate: Unsupported backend behavior. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-17 | Establish explicit semantics for existing experimental instructions where documentation is incomplete. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-18 | Create independent reference implementations or independently derived expected-value tests where appropriate. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-19 | Investigate whether experimental instructions are actually useful, correctly implemented, internally consistent and computationally efficient. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-20 | Where applicable, benchmark experimental instructions against semantically equivalent sequences of official Sonolus instructions. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-21 | Compare: Execution time. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-22 | Compare: Dispatch overhead. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-23 | Compare: Memory traffic. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-24 | Compare: Allocation overhead. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-25 | Compare: Numerical correctness. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-26 | Compare: Scaling with input size. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-27 | Compare: Native and browser performance. | NOT_YET_IMPLEMENTED — not started (0/91 in Testing VM) |
| VM-4-28 | Do not assume that a dedicated experimental instruction is faster merely because it replaces multiple standard instructions. | STANDING_CONSTRAINT |
| VM-4-29 | Measure the actual benefit. | NOT_YET_IMPLEMENTED |
| VM-4-30 | Investigate whether enabling experimental runtime modes introduces unnecessary overhead for engines that do not use experimental instructions. | NOT_YET_IMPLEMENTED |
| VM-4-31 | Record defects, redundant functionality, performance concerns and questionable design decisions, but do not remove instructions or redesign execution modes without owner authorization. | PARTIALLY_VERIFIED — defects recorded in audit section 2 |
| VM-4-32 | Strict mode must remain the default and must not be affected by experimental functionality. | STANDING_CONSTRAINT |
| VM-4-33 | Do not introduce new VM instructions. | STANDING_CONSTRAINT |
| VM-4-34 | Preserve the experimental classification and disabled-by-default policies for Sono-GCC and WASM JIT. | STANDING_CONSTRAINT |

### 5. Differential and adversarial testing

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-5-01 | Expand the existing conformance infrastructure to cover: Every applicable official instruction. | PARTIALLY_VERIFIED — 182/191 official entries in RefVm |
| VM-5-02 | Expand the existing conformance infrastructure to cover: Every existing experimental instruction. | NOT_YET_IMPLEMENTED |
| VM-5-03 | Expand the existing conformance infrastructure to cover: Cross-backend differential execution. | PARTIALLY_VERIFIED — differential_parity 3-way; RefVm vs native only |
| VM-5-04 | Expand the existing conformance infrastructure to cover: Nested expression evaluation. | NOT_YET_IMPLEMENTED |
| VM-5-05 | Expand the existing conformance infrastructure to cover: Stateful instruction sequences. | NOT_YET_IMPLEMENTED |
| VM-5-06 | Expand the existing conformance infrastructure to cover: Memory boundary conditions. | NOT_YET_IMPLEMENTED |
| VM-5-07 | Expand the existing conformance infrastructure to cover: Repeated callback execution. | NOT_YET_IMPLEMENTED |
| VM-5-08 | Expand the existing conformance infrastructure to cover: Deterministic seeded randomized programs. | NOT_YET_IMPLEMENTED |
| VM-5-09 | Expand the existing conformance infrastructure to cover: Numerically difficult inputs. | NOT_YET_IMPLEMENTED |
| VM-5-10 | Expand the existing conformance infrastructure to cover: Optimizer-sensitive expressions. | NOT_YET_IMPLEMENTED |
| VM-5-11 | Expand the existing conformance infrastructure to cover: Real engine callback traces. | NOT_YET_IMPLEMENTED |
| VM-5-12 | Expand the existing conformance infrastructure to cover: Representative real chart execution. | NOT_YET_IMPLEMENTED |
| VM-5-13 | Use bounded, reproducible fuzzing or property-based testing where appropriate. | NOT_YET_IMPLEMENTED |
| VM-5-14 | Record failing seeds, inputs, execution modes and minimal reproductions. | NOT_YET_IMPLEMENTED |
| VM-5-15 | Distinguish: Instruction-level correctness. | PARTIALLY_VERIFIED — distinction in audit section 7 |
| VM-5-16 | Distinguish: Runtime-level correctness. | PARTIALLY_VERIFIED — distinction in audit section 7 |
| VM-5-17 | Distinguish: Engine-level compatibility. | NOT_YET_IMPLEMENTED |
| VM-5-18 | Distinguish: Rendering-level parity. | NOT_YET_IMPLEMENTED |
| VM-5-19 | Distinguish: Performance equivalence. | NOT_YET_IMPLEMENTED |
| VM-5-20 | A successful instruction test alone does not establish complete engine compatibility. | STANDING_CONSTRAINT |
| VM-5-21 | Do not silently widen tolerances, weaken assertions or modify expected outputs merely to make production implementations pass. | STANDING_CONSTRAINT |
| VM-5-22 | Investigate discrepancies before deciding whether the reference implementation, production implementation or test expectation is incorrect. | STANDING_CONSTRAINT |

### 6. Defect correction and performance preservation

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-6-01 | You are authorized to correct confirmed VM semantic defects and implement justified VM performance improvements within the current v1.2.0 campaign. | STANDING_CONSTRAINT |
| VM-6-02 | For each meaningful defect or optimization: 1. Establish the intended semantics. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-03 | For each meaningful defect or optimization: 2. Reproduce the discrepancy or measured bottleneck. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-04 | For each meaningful defect or optimization: 3. Identify the affected execution paths. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-05 | For each meaningful defect or optimization: 4. Record the applicable performance baseline. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-06 | For each meaningful defect or optimization: 5. Implement the smallest appropriate correction. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-07 | For each meaningful defect or optimization: 6. Add regression coverage. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-08 | For each meaningful defect or optimization: 7. Verify against the validated Testing VM. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-09 | For each meaningful defect or optimization: 8. Verify relevant real-engine behavior. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-10 | For each meaningful defect or optimization: 9. Repeat the applicable performance benchmarks. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-11 | For each meaningful defect or optimization: 10. Record correctness and performance results. | PARTIALLY_VERIFIED — 5d14c16 and ebec66a fixes; per-defect record and benchmark pending |
| VM-6-12 | Investigate existing optimization opportunities involving: Instruction dispatch. | NOT_YET_IMPLEMENTED |
| VM-6-13 | Investigate existing optimization opportunities involving: Expression evaluation. | NOT_YET_IMPLEMENTED |
| VM-6-14 | Investigate existing optimization opportunities involving: Callback execution. | NOT_YET_IMPLEMENTED |
| VM-6-15 | Investigate existing optimization opportunities involving: Memory layout and locality. | NOT_YET_IMPLEMENTED |
| VM-6-16 | Investigate existing optimization opportunities involving: Dense entity memory. | NOT_YET_IMPLEMENTED |
| VM-6-17 | Investigate existing optimization opportunities involving: Allocation reuse. | NOT_YET_IMPLEMENTED |
| VM-6-18 | Investigate existing optimization opportunities involving: Redundant copying. | NOT_YET_IMPLEMENTED |
| VM-6-19 | Investigate existing optimization opportunities involving: Active-entity traversal. | NOT_YET_IMPLEMENTED |
| VM-6-20 | Investigate existing optimization opportunities involving: Repeated expression evaluation. | NOT_YET_IMPLEMENTED |
| VM-6-21 | Investigate existing optimization opportunities involving: Forecast evaluation. | NOT_YET_IMPLEMENTED |
| VM-6-22 | Investigate existing optimization opportunities involving: Runtime initialization. | NOT_YET_IMPLEMENTED |
| VM-6-23 | Investigate existing optimization opportunities involving: Cache behavior. | NOT_YET_IMPLEMENTED |
| VM-6-24 | Investigate existing optimization opportunities involving: Native and WASM execution overhead. | NOT_YET_IMPLEMENTED |
| VM-6-25 | Investigate existing optimization opportunities involving: JIT compilation and execution overhead. | NOT_YET_IMPLEMENTED |
| VM-6-26 | Investigate existing optimization opportunities involving: Safe deterministic parallelism where technically appropriate. | NOT_YET_IMPLEMENTED |
| VM-6-27 | Review historical optimization attempts before proposing changes. | PARTIALLY_VERIFIED — PERFORMANCE_LEDGER rejected list |
| VM-6-28 | Do not repeat previously rejected optimizations without new evidence or materially different circumstances. | STANDING_CONSTRAINT |
| VM-6-29 | Do not perform speculative VM rewrites. | STANDING_CONSTRAINT |
| VM-6-30 | Preserve existing engine compatibility and distinguish intentional experimental behavior from strict Sonolus semantics. | STANDING_CONSTRAINT |

### 7. Performance regression acceptance gate

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-7-01 | Production VM performance must not regress materially as a result of this campaign. | NOT_YET_IMPLEMENTED |
| VM-7-02 | Establish repeatable benchmark conditions and characterize normal measurement variability before defining regression thresholds. | NOT_YET_IMPLEMENTED |
| VM-7-03 | Record thresholds before evaluating candidate changes. | NOT_YET_IMPLEMENTED |
| VM-7-04 | Do not redefine thresholds after observing unfavorable results. | STANDING_CONSTRAINT |
| VM-7-05 | Preserve or improve representative native strict VM throughput. | NOT_YET_IMPLEMENTED |
| VM-7-06 | Preserve or improve representative browser strict VM throughput. | NOT_YET_IMPLEMENTED |
| VM-7-07 | Preserve existing optimized execution paths. | NOT_YET_IMPLEMENTED |
| VM-7-08 | Preserve or improve callback execution performance. | NOT_YET_IMPLEMENTED |
| VM-7-09 | Preserve or improve representative real-engine Watch evaluation performance. | NOT_YET_IMPLEMENTED |
| VM-7-10 | Avoid material increases in startup overhead. | NOT_YET_IMPLEMENTED |
| VM-7-11 | Avoid material increases in memory consumption. | NOT_YET_IMPLEMENTED |
| VM-7-12 | Avoid introducing experimental-mode overhead into strict execution. | STANDING_CONSTRAINT |
| VM-7-13 | Preserve existing end-to-end rendering performance where VM changes affect it. | NOT_YET_IMPLEMENTED |
| VM-7-14 | Evaluate individual representative workloads as well as aggregate results. | NOT_YET_IMPLEMENTED |
| VM-7-15 | An aggregate improvement must not conceal a substantial regression in an individual supported engine, execution backend or common workload. | NOT_YET_IMPLEMENTED |
| VM-7-16 | Where a correctness correction necessarily increases execution cost: Establish why the additional work is required. | NOT_YET_IMPLEMENTED |
| VM-7-17 | Where a correctness correction necessarily increases execution cost: Investigate alternative implementations. | NOT_YET_IMPLEMENTED |
| VM-7-18 | Where a correctness correction necessarily increases execution cost: Recover the lost performance where feasible. | NOT_YET_IMPLEMENTED |
| VM-7-19 | Where a correctness correction necessarily increases execution cost: Measure and document the remaining regression. | NOT_YET_IMPLEMENTED |
| VM-7-20 | Where a correctness correction necessarily increases execution cost: Obtain explicit owner approval before accepting an unavoidable material regression. | STANDING_CONSTRAINT |
| VM-7-21 | Do not preserve an incorrect implementation merely because it is faster. | STANDING_CONSTRAINT |
| VM-7-22 | Do not silently accept slower execution merely because the replacement implementation is easier to maintain. | STANDING_CONSTRAINT |
| VM-7-23 | No material unresolved VM performance regression may be marked accepted without owner authorization. | STANDING_CONSTRAINT |
| VM-7-24 | The Testing VM is a correctness oracle and is not required to match production throughput. Nevertheless, avoid unnecessary inefficiency that would make comprehensive conformance testing impractical. | PARTIALLY_VERIFIED — Testing VM is a correctness oracle; not throughput matched |

### 8. Benchmark methodology and reproducibility

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-8-01 | Use controlled and reproducible measurements. | NOT_YET_IMPLEMENTED |
| VM-8-02 | Run performance benchmarks on a quiet host. | OWNER_VERIFICATION_REQUIRED — quiet host; guide H |
| VM-8-03 | Do not benchmark while other workers are compiling or performing competing CPU-intensive or GPU-intensive tasks. | STANDING_CONSTRAINT |
| VM-8-04 | Use equivalent build optimization levels. | NOT_YET_IMPLEMENTED |
| VM-8-05 | Use equivalent engine, chart and resource configurations. | NOT_YET_IMPLEMENTED |
| VM-8-06 | Use identical numerical correctness and output quality requirements. | STANDING_CONSTRAINT |
| VM-8-07 | Separate cold-cache and warm-cache measurements. | NOT_YET_IMPLEMENTED |
| VM-8-08 | Separate startup overhead from steady-state execution. | NOT_YET_IMPLEMENTED |
| VM-8-09 | Perform sufficient repetitions to characterize measurement noise. | NOT_YET_IMPLEMENTED |
| VM-8-10 | Report median results and relevant distributions. | NOT_YET_IMPLEMENTED |
| VM-8-11 | Record hardware and software configuration. | NOT_YET_IMPLEMENTED |
| VM-8-12 | Record exact benchmark commands. | NOT_YET_IMPLEMENTED |
| VM-8-13 | Preserve raw measurement results where practical. | NOT_YET_IMPLEMENTED |
| VM-8-14 | Compare against the recorded baseline commit. | NOT_YET_IMPLEMENTED |
| VM-8-15 | Verify that measured workloads actually execute the intended backend. | NOT_YET_IMPLEMENTED |
| VM-8-16 | Do not compare experimental execution paths against deliberately unoptimized strict implementations. | STANDING_CONSTRAINT |
| VM-8-17 | Sono-GCC and WASM JIT must be compared against the current optimized interpreter. | NOT_YET_IMPLEMENTED |
| VM-8-18 | Distinguish compilation overhead from steady-state execution performance. | NOT_YET_IMPLEMENTED |
| VM-8-19 | For browser measurements, distinguish Chromium and Firefox where supported. | OWNER_VERIFICATION_REQUIRED — Chromium/Edge and Firefox; guide B, C |
| VM-8-20 | Do not attribute browser performance differences to a specific subsystem without profiling evidence. | STANDING_CONSTRAINT |
| VM-8-21 | Do not manufacture improvements through skipped instructions, reduced callback execution, altered numerical precision, omitted side effects, dropped frames or reduced rendering quality. | STANDING_CONSTRAINT |
| VM-8-22 | Use deterministic output comparison alongside performance measurements. | NOT_YET_IMPLEMENTED |
| VM-8-23 | If a benchmark cannot be executed, document the limitation. Do not invent measurements. | PARTIALLY_VERIFIED — limitation documented; no measurements invented |

### 9. Continuous VM performance regression infrastructure

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-9-01 | Integrate VM correctness and performance regression testing into the existing test infrastructure. | PARTIALLY_VERIFIED — reference_vm_oracle and scripts/test_harness.py exist |
| VM-9-02 | Provide: Reusable instruction microbenchmarks. | NOT_YET_IMPLEMENTED |
| VM-9-03 | Provide: Reusable runtime benchmarks. | NOT_YET_IMPLEMENTED |
| VM-9-04 | Provide: Representative real-engine benchmark configurations. | NOT_YET_IMPLEMENTED |
| VM-9-05 | Provide: Machine-readable benchmark output. | NOT_YET_IMPLEMENTED |
| VM-9-06 | Provide: Baseline comparison tooling. | NOT_YET_IMPLEMENTED |
| VM-9-07 | Provide: Clear regression reporting. | NOT_YET_IMPLEMENTED |
| VM-9-08 | Provide: Reproducible benchmark commands. | NOT_YET_IMPLEMENTED |
| VM-9-09 | Provide: Correctness verification associated with benchmark workloads. | NOT_YET_IMPLEMENTED |
| VM-9-10 | Reuse existing infrastructure wherever possible. | PARTIALLY_VERIFIED — reuses scripts/test_harness.py |
| VM-9-11 | Integrate deterministic VM conformance tests into appropriate GitHub Actions workflows. | VERIFIED — `ci.yml:140` and `:295` run `cargo test --locked --test reference_vm_oracle --test vm_matrix_routing`; `ci.yml:176-177` reference-direction and `:182-184` matrix and report checks. Observed: run `52347936540` (`0d270f6e`, `windows-x86_64` `Testing VM independent reference oracle` = success) and run `52362675223` (`ae3a9ed1`, `docs-validation` reference-direction and VM-matrix steps = success) |
| VM-9-12 | Use CI performance checks only where the execution environment supports meaningful and sufficiently repeatable comparisons. | NOT_YET_IMPLEMENTED |
| VM-9-13 | Do not introduce flaky release gates based on noisy shared-runner timings. | STANDING_CONSTRAINT |
| VM-9-14 | Where reliable CI timing comparisons are unavailable, use dedicated local benchmark evidence for performance acceptance. | NOT_YET_IMPLEMENTED |
| VM-9-15 | CI should still verify benchmark compilation, execution correctness and output schema compatibility where appropriate. | NOT_YET_IMPLEMENTED |
| VM-9-16 | Do not prematurely implement the separate post-v1.2.0 user-facing benchmark and render comparison feature. This work concerns internal VM development and regression infrastructure. | STANDING_CONSTRAINT |

### 10. Documentation and acceptance

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-10-01 | Create `docs/VM_CONFORMANCE_AUDIT.md`, a machine-readable instruction conformance matrix and a dedicated VM performance report. | PARTIALLY_VERIFIED — audit and vm-conformance-matrix.json exist; performance report absent |
| VM-10-02 | Integrate relevant findings into the existing performance ledger. | PARTIALLY_VERIFIED — PERFORMANCE_LEDGER scope note |
| VM-10-03 | Record, for each instruction: Instruction name and category. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-04 | Record, for each instruction: Official or experimental classification. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-05 | Record, for each instruction: Applicable specification. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-06 | Record, for each instruction: Expected semantics. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-07 | Record, for each instruction: Testing VM implementation status. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-08 | Record, for each instruction: Native implementation status. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-09 | Record, for each instruction: Browser implementation status. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-10 | Record, for each instruction: Alternative backend support. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-11 | Record, for each instruction: Test coverage. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-12 | Record, for each instruction: Verification evidence. | PARTIALLY_VERIFIED — vm-conformance-matrix.json fields present; content partial |
| VM-10-13 | Record, for each instruction: Relevant performance evidence. | NOT_YET_IMPLEMENTED — no performance evidence in matrix |
| VM-10-14 | Record, for each instruction: Known limitations. | PARTIALLY_VERIFIED — matrix notes and evidence fields |
| VM-10-15 | Record, for each instruction: Unresolved discrepancies. | PARTIALLY_VERIFIED — matrix notes and evidence fields |
| VM-10-16 | The VM performance report must contain: Baseline commit and configuration. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-17 | The VM performance report must contain: Benchmark environment. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-18 | The VM performance report must contain: Exact reproduction commands. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-19 | The VM performance report must contain: Before-and-after measurements. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-20 | The VM performance report must contain: Instruction-level results. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-21 | The VM performance report must contain: Runtime-level results. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-22 | The VM performance report must contain: Real-engine results. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-23 | The VM performance report must contain: Native and browser comparisons. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-24 | The VM performance report must contain: Strict and experimental mode comparisons. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-25 | The VM performance report must contain: Sono-GCC and WASM JIT comparisons. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-26 | The VM performance report must contain: Startup and memory measurements. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-27 | The VM performance report must contain: Identified bottlenecks. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-28 | The VM performance report must contain: Implemented optimizations. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-29 | The VM performance report must contain: Rejected optimizations. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-30 | The VM performance report must contain: Remaining performance concerns. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-31 | The VM performance report must contain: Measurement uncertainty. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-32 | The VM performance report must contain: Any owner-approved unavoidable regressions. | NOT_YET_IMPLEMENTED — performance report not written |
| VM-10-33 | Update existing VM architecture, reference VM, conformance, testing and performance documentation. | PARTIALLY_VERIFIED — audit section 7 and 8 |
| VM-10-34 | Clearly distinguish verified semantics and measured performance from assumptions. | PARTIALLY_VERIFIED — audit section 7 and 8 |
| VM-10-35 | Testing VM completeness and correctness must be evaluated independently of production VM agreement. | PARTIALLY_VERIFIED — audit section 7 and 8 |
| VM-10-36 | Any unresolved specification ambiguity or unavailable reference evidence must be documented explicitly. | VERIFIED — audit sections 1 and 6 |

### CI. Campaign integration

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-CI-01 | Register this workstream in the canonical v1.2.0 campaign tracker with individual correctness and performance acceptance criteria. | VERIFIED — registered in this tracker |
| VM-CI-02 | Maintain the existing maximum of five concurrently active Haiku workers. | STANDING_CONSTRAINT (superseded: three) |
| VM-CI-03 | Schedule the Testing VM investigation in the next available worker slot. Do not interrupt existing implementation tasks. | PARTIALLY_VERIFIED — Testing VM work proceeding in worker slots |
| VM-CI-04 | Sonnet must independently review reference semantics, conformance conclusions and performance methodology. | NOT_YET_IMPLEMENTED — independent Sonnet semantic review not recorded |
| VM-CI-05 | Once the Testing VM foundation is established, distribute independent production VM and experimental VM investigations across available workers. | PARTIALLY_VERIFIED — Testing VM work proceeding in worker slots |
| VM-CI-06 | Coordinate performance measurements with the existing native and browser performance workstreams. | STANDING_CONSTRAINT |
| VM-CI-07 | Do not create redundant benchmark systems or competing measurement processes. | STANDING_CONSTRAINT |
| VM-CI-08 | Continue incremental commits to dev and GitHub CI/CD validation. | PARTIALLY_VERIFIED — incremental commits (ebec66a, 0f5710d) |
| VM-CI-09 | Preserve existing hardware waivers, permanent exclusions, experimental policies and automatic v1.2.0 publication requirements. | STANDING_CONSTRAINT |
| VM-CI-10 | This is a correctness, conformance and performance campaign for existing VM functionality, not authorization to develop a new engine ecosystem, compiler architecture or instruction set. | STANDING_CONSTRAINT |
| VM-CI-11 | Do not begin the post-v1.2.0 feature campaign prematurely. | STANDING_CONSTRAINT |

### AC. Final acceptance criteria

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-AC-01 | This workstream is complete only when: The Testing VM is complete against the applicable supported specification, with independently justified correctness evidence. | NOT_YET_IMPLEMENTED |
| VM-AC-02 | This workstream is complete only when: All applicable official instructions have documented conformance coverage. | PARTIALLY_VERIFIED — audit sections 2-6, 11 |
| VM-AC-03 | This workstream is complete only when: All 91 existing experimental instructions have been investigated. | PARTIALLY_VERIFIED — audit sections 2-6, 11 |
| VM-AC-04 | This workstream is complete only when: Production execution paths have been compared against the validated reference. | PARTIALLY_VERIFIED — audit sections 2-6, 11 |
| VM-AC-05 | This workstream is complete only when: Confirmed semantic defects have been corrected and regression-tested. | PARTIALLY_VERIFIED — audit sections 2-6, 11 |
| VM-AC-06 | This workstream is complete only when: Representative real engines and charts have been verified. | NOT_YET_IMPLEMENTED |
| VM-AC-07 | This workstream is complete only when: Existing strict and experimental execution policies remain intact. | STANDING_CONSTRAINT |
| VM-AC-08 | This workstream is complete only when: Reproducible before-and-after performance benchmarks have been completed. | NOT_YET_IMPLEMENTED |
| VM-AC-09 | This workstream is complete only when: No material unapproved production VM performance regressions remain. | NOT_YET_IMPLEMENTED |
| VM-AC-10 | This workstream is complete only when: Relevant CI checks pass. | Implemented but not verified — CI on final commit not yet observed |
| VM-AC-11 | This workstream is complete only when: All remaining limitations are accurately documented. | PARTIALLY_VERIFIED — audit sections 2-6, 11 |
| VM-AC-12 | Correctness and performance acceptance must both be satisfied before declaring the VM workstream complete. | NOT_YET_IMPLEMENTED |
| VM-AC-13 | Register this amendment and continue dependency-aware execution without restarting completed work. | VERIFIED — registered in this tracker |

Owner note, 2026-12-27: the VM workstream is additive to the application-wide
performance campaign (see `PERFORMANCE_LEDGER.md`). The worker cap is now 3.

### VM specification target: Sonolus v1.1.5 (owner, 2026-12-27)

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-V-01 | Sonolus v1.1.5, not v1.1.4, is the authoritative target of the whole VM workstream; v1.1.4 is historical compatibility only and never defines correctness or optimization acceptance. | PARTIALLY_VERIFIED — target declared in audit header; v1.1.4 stack layout remains in stack layout |
| VM-V-02 | The Testing VM is audited against the complete v1.1.5 instruction set and runtime semantics. | PARTIALLY_VERIFIED — 17 stack methods and 3 changed sequences checked; not full set |
| VM-V-03 | v1.1.4 to v1.1.5 differences are established from authoritative evidence: added instructions, changed semantics, memory behavior and callback requirements. A version identifier change is not evidence. | PARTIALLY_VERIFIED — maintainer research record (not published); official package record (official SHA-256 2b469e01...) |
| VM-V-04 | Outdated v1.1.4 assumptions are identified in production and reference implementations, fixtures, registries, optimization passes and documentation. | PARTIALLY_VERIFIED — audit sections 6 and 8 |
| VM-V-05 | Native, browser/WASM, Sono-GCC and Watch-to-WASM JIT preserve applicable v1.1.5 semantics. | NOT_YET_IMPLEMENTED — not yet verified per backend |
| VM-V-06 | Experimental extensions do not conflict with official v1.1.5 instructions; Additive mode keeps official v1.1.5 instruction precedence. | PARTIALLY_VERIFIED — name collision check only; precedence needs runtime test |
| VM-V-07 | Every VM optimization is designed, implemented and validated against v1.1.5 semantics, with benchmarks exercising representative v1.1.5-compatible workloads. | NOT_YET_IMPLEMENTED |
| VM-V-08 | The conformance matrix and performance reports record the specification version and reference evidence. | PARTIALLY_VERIFIED — audit header records spec; matrix spec_version field |
| VM-V-09 | Existing supported backward compatibility is preserved. | STANDING_CONSTRAINT |

## Owner amendment 2026-12-27: non-blocking verification and release policy

Supersedes earlier rows and gates that block release solely because
verification is incomplete, unavailable or needs the owner. Earlier rows and
decisions stay as historical record.

- Classifications: VERIFIED, PARTIALLY_VERIFIED, OWNER_VERIFICATION_REQUIRED,
  ENVIRONMENT_UNVERIFIED, KNOWN_LIMITATION, OWNER_DEFERRED, OWNER_WAIVED,
  OWNER_EXCLUDED. Incomplete verification is never recorded as VERIFIED.
- No acceptance criterion is a release blocker. Achievable implementation and
  defect work continues. Failures that stop release artifacts from being built
  or published must still be fixed. No weakened tests or fabricated results.
- Owner- and environment-dependent items go to `OWNER_VERIFICATION_GUIDE.md`
  with criterion, status, evidence, prerequisites, exact commands, numbered
  steps, pass/fail conditions, logs, limitations and recovery.
- Experimental interfaces stay restricted until actually ready; publication
  does not require enabling them.
- Release workflow: attempt Windows and Linux certification. Never set
  `local_certification_verified=true` without both real reports. If it cannot
  be completed, dispatch with `owner_certification_waiver=true`, citing this
  amendment, and say so in the release notes.

| Svelte desktop item (2026-12-27) | Status |
| --- | --- |
| Packaged startup, bundled assets, native IPC, file-picker token round-trip | PARTIALLY_VERIFIED (real packaged app, one level pick) |
| WebView resize correction | ENVIRONMENT_UNVERIFIED (compiled, not run in a fresh window) |
| Chart load, preview, playback, audio, settings, export, cancel, replay, recovery, egui fallback, save dialog | OWNER_VERIFICATION_REQUIRED |
| Replay visualization, presentation, watermark/profiles, preview audio, real-time playback in the shell; `durationSeconds` probe | KNOWN_LIMITATION until implemented |

Later clarification: the last row above is unfinished implementation work, not
an accepted limitation (OV-03, POST_V1_2_0_TRACKER CF-01/02).

Svelte desktop record update (2026-12-27, non-VM worker): export output choices
are now single-use (`pickPath('output')` tokens are consumed by `submitExport`,
cleared in the shell after submit) and an output naming the chart, engine,
resources or replay file is refused. Verified: `cargo test --features svelte-ui
--lib svelte_ui::` 21/21 (includes `export_output_choice_is_single_use_and_never_an_input`,
which checks the refusal and retained-token paths; the consumption-on-success path
starts a real export and is not exercised by a test); `npm --prefix web run check`
0 errors. Not run: any WebView, preview audio, real-time playback, acquireChart UI.
Parity matrix rows for replay, watermark mode and overwrite corrected in
`docs/RENDERER_UI_FEATURE_PARITY.md`.

Svelte desktop follow-up (2026-12-27): `acquireChart` runs off the IPC state lock
(`start_acquire_chart`, `acquisitionId` plus an `acquireChart` event; test
`acquire_chart_download_does_not_hold_the_state_lock` uses a local stub, no network);
the shell has a chart ID input, backend, output size, HUD mode, playback speed and
audio speed controls, and shows export fps and ETA from the native progress event.
Verified only by `svelte_ui::` 22/22, `npm --prefix web test` 263/263 and
`npm --prefix web run check` 0 errors. Not run in a WebView. Not done: preview audio,
real-time playback, replay opacity/radius controls, moving the remaining
`playbackConfig` fields to the shared schema.

Svelte desktop follow-up 2 (2026-12-27, headless): (a) `docs/RENDERER_UI_FEATURE_PARITY.md` Svelte cells corrected; §23 is the authoritative shell inventory. (b) BGM-only preview audio (`src/svelte_preview_audio.rs`, `setPreviewAudio`, `previewPlay.audio`) implemented and unit/IPC tested; sound effects, sample-clocked playback and audio sync are not verified and no audio was heard. (c) Replay opacity, radius and thickness controls added in the shell; native range checks tested. (d) `submitExport` output-token consumption on success is tested with an injected export runner (`DesktopUiState::export_runner`); no encode runs. Verified: `cargo test --features svelte-ui --lib svelte_` 31/31, `npm --prefix web test` 264/264, `npm --prefix web run check` 0 errors. Not run: any WebView, window, real audio output or shell export. Preview audio and real-time playback rows above stay OWNER_VERIFICATION_REQUIRED until heard and seen in a real session.

Owner confirmation 2026-12-27: attempt Windows and Linux certification wherever
reasonably possible. If it cannot be completed, `owner_certification_waiver` is
explicitly authorized for v1.2.0 without further approval. Document the exact
missing evidence, reasons, alternative evidence and manual verification steps,
and disclose the waiver in the release notes. Waived is never reported as
certified. Detected regressions are still investigated and corrected.

Testing VM evidence rule (owner, 2026-12-27): keep independently established
semantics separate from assumptions derived from production behavior. Agreement
with a production-derived assumption is not independent conformance evidence and
is not counted as such.

## Owner amendment 2026-12-27: build resources, process ownership and recovery

Applies to Sonnet and all workers, this campaign and the next.

- Coordinate Cargo, linking, test and WASM builds; reuse artifacts; serialize
  only conflicting builds; track who owns running builds and tests.
- On locks or hangs, investigate before retrying. Terminate only processes whose
  ownership is established (PID, path, command line, parent, start time,
  assignment). No name-based, tree-wide or system-wide kills.
- Isolated target directories only when justified; reuse them and record why.
- Track large temporary directories; remove confirmed worker-owned ones that are
  not needed. Never delete owner files, unknown artifacts, fixtures, golden
  references or active caches.
- Infrastructure failures are neither pass nor fail: fix, rerun, record. Use
  bounded waits. An achievable test is not "unavailable" because its first run
  hit an infrastructure problem.
- Existing input and foreground restrictions and the three-worker cap stand.

## Owner assignment 2026-12-27: periodic repository cleanup

Standing maintenance: remove only individually identified, confirmed obsolete
artifacts after checking processes, assignments and references. Never touch
`TestingSuite/`, active test suites, golden references, fixtures, benchmark
inputs, acceptance evidence, continuation records, owner files or useful build
caches. No `git clean -fdx` or blanket deletion.

First pass (2026-12-27): 84 unreferenced scratch outputs in `target/` (106 MB),
`scripts/__pycache__/`, 21 superseded incremental cache directories (17.6 GiB);
ignore rules for Python bytecode added.

## Owner amendment: production VM optimization policy

Registered in AGENTS.md ("Production VM optimization"). Testing VM protection
(docs/REFERENCE_VM.md) does not restrict production optimization. Measured
production performance work is authorized and encouraged: dispatch, specialization,
fusion, constant folding, memory layout, allocation, semantically safe SIMD and
parallelism, compiled graph, Sono-GCC, Watch-to-WASM JIT, caching and native or
browser paths. Each optimization needs a baseline, a bottleneck, reference,
differential and integration tests, and repeated benchmarks. Correctness,
determinism, tolerances, draw order, compatibility and experimental isolation
stay in force. No new VM instructions. Earlier minimal-change limits apply to
correctness fixes only and are superseded for measured performance work.

## Owner amendment 2026-12-27: VM modification scope

Supersedes conflicting restrictions on Testing VM changes and targeted
production VM correctness fixes. It cancels no optimization work, authorizes no
unrelated architectural expansion and does not change the release policy.

- Testing VM: may be changed extensively (missing official 1.1.5 instructions,
  semantics, evaluation order, memory and numeric behavior, coverage,
  diagnostics, differential infrastructure, refactoring, adversarial tests).
  Expectations are established independently where authoritative evidence
  exists; verified semantics stay distinct from implementation-derived
  assumptions.
- Production VMs (native interpreter and compiled, browser/WASM interpreter,
  Sono-GCC, Watch-to-WASM JIT, additive and full experimental modes): minimal
  targeted fixes (this limit applies to correctness fixes only; superseded for
  measured performance work by the Production VM optimization policy) for a demonstrated missing feature, incorrect behavior,
  discrepancy or compatibility defect. Fix every affected backend with
  differential regression coverage. No broad rewrites, speculative expansion or
  new experimental instructions without separate authorization.
- Performance: the existing optimization authorization is unchanged; larger
  internal changes need reproducible measurements and respect existing approval
  requirements. Preserve determinism, semantics, pinned math and precision,
  evaluation, memory and draw order, cross-backend compatibility, experimental
  defaults and safeguards, rendering quality and A/V sync.
- Record each VM change as one of: Testing VM; production correctness;
  production performance; shared infrastructure. Record justification, affected
  backends, regression coverage, benchmarks and remaining limitations.

AP ending audio (2026-12-27): a non-default ending length starts early because
of ffmpeg `atempo`'s own offset (measured about -7 ms near the start, -20 to
-30 ms for later sounds); mixing, delay, AAC and mux add none. KNOWN_LIMITATION,
no compensation applied; a different time stretcher needs an owner decision.

Owner decisions 2026-12-27: authorized (a) a minimal accessor in
`src/runtime/memory.rs` for accurate checkpoint memory accounting, preserving
encapsulation and VM semantics, and (b) `src/offline.rs` rejecting checkpoints
made under incompatible configurations, with invalidation and deterministic
restore tests, plus a browser/desktop invalidation audit (resource, engine,
replay, speed and other state-affecting changes). Standing: small supporting
infrastructure changes needed for correctness, resource accounting, cache
invalidation or authorized optimization need no separate approval if existing
architectural and semantic constraints hold. The AP `atempo` discrepancy is
accepted as a documented known limitation; the stretcher is not replaced.

## Owner amendment 2026-12-27: watermark consolidation (v1.2.0)

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| WM-01 | Backend supports four independent modes: default only; custom with default; custom only; none. | PARTIALLY_VERIFIED | 968de39c | src/watermark.rs mode tests, web/tests/watermark-runtime.test.ts; browser WASM rebuilt in the commit; later dev CI passed | No GUI or cross-backend visual check recorded here (guide L) |
| WM-02 | Official graphical applications offer default, custom with default, and none. Custom only stays available through backend and programmatic configuration, with no privileged or organization-specific restriction. | PARTIALLY_VERIFIED | 968de39c | src/watermark.rs mode tests, web/tests/watermark-runtime.test.ts; browser WASM rebuilt in the commit; later dev CI passed | No GUI or cross-backend visual check recorded here (guide L) |
| WM-03 | The Svelte shell no longer drops custom text and mode. | PARTIALLY_VERIFIED | 968de39c | src/watermark.rs mode tests, web/tests/watermark-runtime.test.ts; browser WASM rebuilt in the commit; later dev CI passed | No GUI or cross-backend visual check recorded here (guide L) |
| WM-04 | Browser customization matches the supported desktop options. | PARTIALLY_VERIFIED | 968de39c | src/watermark.rs mode tests, web/tests/watermark-runtime.test.ts; browser WASM rebuilt in the commit; later dev CI passed | No GUI or cross-backend visual check recorded here (guide L) |
| WM-05 | CLI mode reporting is correct and programmatic callers can select all four modes. | VERIFIED | 968de39c | src/watermark.rs mode tests, web/tests/watermark-runtime.test.ts; browser WASM rebuilt in the commit; later dev CI passed | No GUI or cross-backend visual check recorded here (guide L); 2026-12-28: CLI accepts all four modes, rejects others, and `validate-config` reports them; four different outputs |
| WM-06 | Existing saved configurations and default behavior are preserved. | PARTIALLY_VERIFIED | 968de39c | src/watermark.rs mode tests, web/tests/watermark-runtime.test.ts; browser WASM rebuilt in the commit; later dev CI passed | No GUI or cross-backend visual check recorded here (guide L) |
| WM-07 | Watermark configuration and validation are shared, not reimplemented per frontend. | PARTIALLY_VERIFIED | 968de39c | src/watermark.rs mode tests, web/tests/watermark-runtime.test.ts; browser WASM rebuilt in the commit; later dev CI passed | No GUI or cross-backend visual check recorded here (guide L) |
| WM-08 | Placement, typography, scaling, opacity, preview/export consistency and CPU/GPU/browser parity verified by regression tests. | PARTIALLY_VERIFIED | 968de39c | src/watermark.rs mode tests, web/tests/watermark-runtime.test.ts; browser WASM rebuilt in the commit; later dev CI passed | No GUI or cross-backend visual check recorded here (guide L) |
| WM-09 | Export metadata audited for undisclosed branding. | PARTIALLY_VERIFIED | static audit: no metadata writes or privileged attribution; encoder tag unchecked (APPLICATION_AUDIT) | — | — |
| WM-10 | No mandatory branding, hidden attribution, privileged removal or paid restriction. | PARTIALLY_VERIFIED | static audit: no metadata writes or privileged attribution; encoder tag unchecked (APPLICATION_AUDIT) | — | — |
| WM-11 | Software licensing and third-party legal notices preserved independently of watermark settings. | STANDING_CONSTRAINT | — | — | — |

Owner clarification (WM-02): custom only is a backend, CLI and programmatic
capability. egui, browser and Svelte expose exactly three modes and no
independent default-watermark toggle. A loaded custom-only configuration is kept
unmodified and shown accurately without becoming a selectable option;
explicitly choosing a supported mode replaces it.

Owner change (WM-02, 2026-12-30): the owner asked for custom only to be selectable
in the graphical menus so users are not forced to show the project watermark. The
desktop egui, Svelte desktop and browser menus now offer four modes, with custom only
as an explicit choice; the default mode is unchanged. The earlier three-mode
clarification above is superseded. Verification of the new menu items is recorded
in the v1.3.3 work, not here.

## Owner assignment 2026-12-27: CI trigger optimization (v1.2.0 maintenance)

- Documentation-only changes (trackers, continuation, audits, ledgers and other
  non-runtime docs) get lightweight validation only: no native or WASM builds,
  GPU suites or cross-platform packaging.
- Source, dependencies, build scripts, runtime assets, fixtures, workflows and
  packaging keep full coverage, as do mixed commits. Audit real build and test
  dependencies before treating any Markdown, JSON or text file as documentation.
- Keep branch-protection checks from staying pending: classify, then run jobs
  conditionally. Handle multi-commit pushes, pull requests, new branches and
  manual dispatch; provide a full-CI override.
- Release tags, release, certification and publication always verify fully.
- A documentation push must not cancel an active implementation run.
- Add classification regression coverage and document the trigger policy.

## Owner assignment 2026-12-27: build information (v1.2.0, small maintenance)

- Show renderer version, git short SHA and, where applicable, WASM runtime
  version and build identifier, unobtrusively in the existing About, Settings or
  footer area of each graphical interface. No new page, no workspace clutter.
- Generate from authoritative version metadata and build provenance, reusing the
  existing infrastructure. Distinguish the frontend build from the loaded WASM
  runtime so stale bundles and mismatches are visible.
- Standalone Node-only web builds must not need Rust, Git or the parent
  repository. Unknown provenance shows an explicit unavailable value; never a
  fabricated version or commit. No local paths or sensitive environment data.
- Lightweight regression coverage. Purpose: identify what is deployed at
  sono.nexint.ca/renderer. Do not deploy or modify the production server.

## Open-criteria reconciliation (owner-approved, 2026-12-27)

Reconciles every still-open criterion above against files and records that
exist in the tree. Status cells in the amendment tables now carry the
classification; evidence cells cite what was checked. Historical rows and
dated notes are unchanged except where noted. No criterion was removed,
weakened or re-scoped. The 2026-12-27 non-blocking policy applies: no
criterion is a release blocker by itself.

Method: the classification is applied per criterion ID. Evidence was read
from the repository (files, tests named in the tree, tracker rows, ledgers).
No build, test, CI query, GUI or input action was run in this pass.
`VERIFIED` requires a cited file or record that exists and was checked.
Procedural rows (authorizations, standing constraints, principles) are
`STANDING_CONSTRAINT`, a label added for rows that are not deliverables.

### Counts (this reconciliation, 722 open rows)

| Classification | Rows |
| --- | ---: |
| VERIFIED | 29 |
| PARTIALLY_VERIFIED | 255 |
| OWNER_VERIFICATION_REQUIRED | 33 |
| ENVIRONMENT_UNVERIFIED | 5 |
| KNOWN_LIMITATION | 2 |
| OWNER_WAIVED | 4 |
| OWNER_EXCLUDED | 0 (existing rows untouched) |
| OWNER_DEFERRED | 0 new (existing rows untouched) |
| NOT_YET_IMPLEMENTED | 296 |
| STANDING_CONSTRAINT | 88 |
| Implemented but not verified | 10 |

Existing `OWNER_DEFERRED`, `OWNER_WAIVED` and `OWNER_EXCLUDED` rows keep
their original wording. Their counts are not included above. Items with no
evidence and no recorded procedure default to `NOT_YET_IMPLEMENTED`.

### Corrections found during reconciliation

1. CI trigger: commit `15ec594` ("ci: classify changed paths") is already on
   `HEAD`. The working-tree diffs of `ci.yml` and `release.yml` are
   line-ending only (`git diff --ignore-cr-at-eol` is empty). The statement
   "not yet committed" is stale. The classifier is not yet observed on GitHub
   Actions (CA-1-13).
2. Four-digit combo evidence conflicts. `APPLICATION_AUDIT.md` AUD-001 cites
   real MV exports at five aspect ratios. The 2026-12-26 maintenance table says
   "No live MV export". One of them must be corrected. Status stays
   `PARTIALLY_VERIFIED`.
3. Stale references to removed supporting records. Some documents still cite
   paths to research files that were removed from the tracked tree. Re-point them
   to the retained private record. Historical comparisons are labelled as not
   1.1.5 evidence.
4. Worker cap: FP-7-03, CA-7-12 and VM-CI-02 say five. The owner amendment of
   2026-12-27 sets three. Three applies.
5. Superseded rules: FP-8-04 (no commit or push) is superseded by CA-1-01 and
   CA-1-02. CA-9-04 (do not move the tag) is superseded by PUB-07.
6. Lib test failure: `video_export::tests::mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition`
   (`src/video_export/tests.rs:1539`) fails locally (CPU/WGPU difference 3,
   limit 2). It is under separate investigation. Its tolerance must not be
   widened (VM-5-21, AGENTS.md).
7. `real_signal_mv_export_combo_glow_capture` exists (`src/video_export/tests.rs:2419`)
   but skips without SIGNAL fixtures. Its evidence depends on fixtures being
   present.

### Work packages (non-overlapping file ownership)

| WP | Scope and owned files | Criteria | Next step |
| --- | --- | --- | --- |
| WP-1 Watermark | `src/watermark.rs`, `src/gui/watermark_settings.rs`, `src/main.rs` (CLI watermark), `src/svelte_ui.rs` (watermark IPC), `web/src/lib/renderer/components/watermark-runtime.ts`, `web/tests/watermark-runtime.test.ts`; WASM via `npm --prefix web run renderer:wasm` | WM-01..11 | Finish WASM rebuild, run tests, commit; audit export metadata (WM-09, WM-10) |
| WP-2 CI | `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `scripts/classify_change.py`, `scripts/test_classify_change.py` | CA-1-13, CA-2-*, VM-9-11, VM-AC-10 | Observe runs on the next dev push and PR with `gh run list`; add VM conformance and headless-protocol jobs (CA-2-11, CA-2-15, VM-9-11) |
| WP-3 Lib test | `src/video_export/tests.rs` (`mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition`) and its render path | CA-2-12, CA-8-06 | Root-cause the 3-LSB difference under separate investigation; do not widen the limit |
| WP-4 App defects | AUD-008 (`src/config_profiles.rs`), AUD-011 (`web/src/lib/renderer/client.ts`), AUD-012 (`StoreLock`), AUD-004 (needs owner reference frame); commit fixes already in tree (AUD-002, 006, 007, 009, 010) with their tests | CA-3-*, CA-5-* | Fix confirmed items with regression tests; keep AUD-004 open until the owner supplies a reference |
| WP-5 Svelte desktop | `src/svelte_ui.rs`, `web/src/lib/components/DesktopRenderer.svelte`, `web/src/lib/renderer/desktop-adapter.ts`, `desktop-transport.ts` | FP-4-*, CA-7-10 | Automated checks: backend identity (FP-4-06), directory picker (FP-4-07). Owner items in WP-11 |
| WP-6 Browser and parity | `web/src/routes/(site)/_site/renderer/+page.svelte`, `ExperimentsPanel.svelte`, `web/src/lib/renderer/settings-schema.ts` | FP-2-*, FP-3-*, FP-5-02, FP-5-04, FP-5-07, CA-7-09 | Usability items (FP-3-03, 05, 08, 10, 12–16); settings adoption (FP-5-02) |
| WP-7 Testing VM | `tests/reference_vm_oracle.rs`, `tests/reference_vm/`, `docs/VM_CONFORMANCE_AUDIT.md`, `docs/vm-conformance-matrix.json`, `docs/REFERENCE_VM.md` | VM-1-*, VM-4-*, VM-5-*, VM-AC-01..03 | Update the RefVm denied-write behavior to the 1.1.5 silent skip (audit section 6.1). Implement the 9 missing official instructions. Begin experimental coverage (0/91). Label independent versus production-derived expectations |
| WP-8 Provenance docs | `docs/VM_CONFORMANCE_AUDIT.md`, `docs/CONFORMANCE.md` (stale paths only) | VM-V-03, VM-V-04, VM-V-08, VM-10-33 | Re-point deleted paths as in Correction 3 |
| WP-9 Production VM | `src/runtime.rs`, `src/runtime/*.rs`, `src/sono_gcc/*`, `web/crates/renderer-core/src/watch_wasm_jit.rs` | VM-3-*, VM-6-*, VM-V-05, VM-V-06 | Targeted fixes for correctness; measured performance work is governed by the Production VM optimization policy. Check the Bounce easing gap (WASM-only) and the Sign/Frac conventions against evidence |
| WP-10 Performance | `docs/PERFORMANCE_LEDGER.md` hypotheses P1–P5 and B1–B5; `scripts/benchmark_*` | VM-2-*, VM-7-*, VM-8-*, VM-10-13..32, CA-7-02 | No timing until a quiet host is available (guide H). Serialize with WP-1 WASM builds |
| WP-11 Owner verification | `docs/OWNER_VERIFICATION_GUIDE.md` (items A–K) | FP-4-08..18, FP-6-01..14, CA-3-33, CA-3-60/61/64/66/72, VM-8-02, VM-8-19 | Owner runs. Not a release blocker |
| WP-12 Documentation | `docs/CAMPAIGN_TRACKER.md`, `docs/CONTINUATION.md`, `docs/COMPATIBILITY_MATRIX.md`, `docs/OPERATIONS.md` (release notes), `docs/RENDERER_UI_FEATURE_PARITY.md` (FP-1-07..14 fields), `docs/APPLICATION_AUDIT.md` (AUD-001 conflict) | PUB-04, CA-7-11, CA-8-08, CA-10-* | Reconcile after WP-1..4 land |
| WP-13 Build information | Renderer version, git short SHA and WASM build ID in About, Settings or footer of each graphical interface (no ID in the amendment; new work) | Owner assignment 2026-12-27 (build information) | Committed (f2904cdc, with egui and CLI version data already present); PARTIALLY_VERIFIED: web/tests/build-info.test.ts, later dev CI passed; displayed values not checked in a running GUI |
| WP-14 Release | Version bump, `dev` to `main`, tag replacement on the accepted commit, release dispatch | PUB-01..11, CA-8-11..12, CA-9-03 | Sequenced after the critical path below |

### Critical path to publication

1. WP-1: finish the watermark WASM rebuild and tests; commit the watermark work.
2. WP-3: resolve the lib test failure without changing its tolerance.
3. WP-4 and WP-5/6: land the remaining achievable implementation fixes that are in scope. Keep FP-4-20 (activation) disabled unless the owner-run checks pass.
4. WP-13: build information display.
5. WP-12: reconcile the documents (stale paths, AUD-001 conflict, tracker).
6. WP-2: final dev CI on the final commit (CA-8-07, PUB-05). Fix any product failure. Treat infrastructure failures separately and rerun.
7. Merge `dev` into `main`; `main` CI must pass (CA-8-12, PUB-05).
8. WP-14: version bump, replace the unpublished tag on the accepted `main` commit (PUB-07), then dispatch the release workflow. Attempt Windows and Linux certification (`docs/OWNER_VERIFICATION_GUIDE.md` F). If it cannot be completed, use `owner_certification_waiver=true` as the owner authorized, and disclose it in the release notes. Then verify the published assets (PUB-09, PUB-10).

WP-7, WP-9, WP-10 and WP-11 run in parallel and do not gate steps 1–8 under the
2026-12-27 non-blocking policy. They must still be recorded before the campaign
is declared complete (CA-10-15).

### Not verified in this pass

- No builds, tests, CI runs, `gh` queries, GUI sessions or input were used. All
  statuses are from repository reading only.
- The uncommitted watermark, Svelte and checkpoint changes were not tested.
- The CI classifier tests (`scripts/test_classify_change.py`) were not run.
- The fixture-dependent tests (SIGNAL, Horizon, Next RUSH) were not run.
- Owner-run items are in `docs/OWNER_VERIFICATION_GUIDE.md`. None were performed.

## Owner clarification 2026-12-27: non-blocking does not mean deferred

Performance and VM work stay active v1.2.0 workstreams: keep implementing,
auditing, benchmarking and verifying them, and make reasonable efforts to finish
everything achievable before publication. The non-blocking policy only prevents
indefinite delay from unavailable hardware, unresolved external evidence,
environment limits or impractical verification. Unfinished requirements stay
listed explicitly and are carried forward. No new release gates.

## Owner amendment 2026-12-27: semantic verification of all official instructions

Extends the 30-entry evidence re-audit to the whole official Sonolus 1.1.5 set,
inside the existing VM campaign. Source: official 1.1.5
behaviour. Compatibility research is not runtime verification. Non-blocking under the release
policy, but not deferred; no new release gate. Worker conclusions are not
accepted until Sonnet has reviewed them.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-BIN-01 | Establish the authoritative official instruction inventory from the 1.1.5 release and reconcile it with the project's 191 entries. | NOT_YET_IMPLEMENTED |
| VM-BIN-02 | Complete the re-audit of the 30 entries previously marked independent. | NOT_YET_IMPLEMENTED — in progress |
| VM-BIN-03 | Verify every other official instruction with the same semantic verification method, including the nine missing from the Testing VM. | NOT_YET_IMPLEMENTED |
| VM-BIN-04 | Investigate each Set-family variant individually; shared evidence only where the shared implementation is demonstrated. | NOT_YET_IMPLEMENTED |
| VM-BIN-05 | Verify the semantics of the relevant instruction paths, helpers and execution-context behaviour needed to establish semantics. | NOT_YET_IMPLEMENTED |
| VM-BIN-06 | Establish evaluation order, arity, precision, memory behavior, side effects, return values, exceptional inputs and mode-specific behavior. | NOT_YET_IMPLEMENTED |
| VM-BIN-07 | Record structured per-instruction evidence, helpers, findings, assumptions, limitations and classification in the matrix; separate mathematical, documentation, compatibility-research and runtime evidence. | NOT_YET_IMPLEMENTED |
| VM-BIN-08 | Compare each finding with the Testing VM and every applicable production backend. | NOT_YET_IMPLEMENTED |
| VM-BIN-09 | Extend the Testing VM and add independently justified regression tests. | NOT_YET_IMPLEMENTED |
| VM-BIN-10 | Correct demonstrated production divergences across affected backends within existing VM authorization, determinism and performance requirements. | NOT_YET_IMPLEMENTED |
| VM-BIN-11 | Sonnet reviews semantic conclusions and accepts each evidence classification. | STANDING_CONSTRAINT |
| VM-BIN-12 | Work in logical family batches with durable incremental records; reuse internal verification records and helper findings. | STANDING_CONSTRAINT |
| VM-BIN-13 | Consult official specifications, release notes and repositories per instruction; keep a local source index with URLs, versions, retrieval dates and snapshots; record specification discrepancies. Official application behaviour takes precedence. | NOT_YET_IMPLEMENTED |
| DOC-DISC-01 | Apply the documentation and disclosure policy to tracked files, repository history, tags and release descriptions, preserving published release assets (except ARC-01) and third-party attribution. | PARTIALLY_VERIFIED — keyword scan of tracked tree (excluding docs/archive), docs/archive, commit messages, all 25 tags and v1.1.0–v1.2.2 release bodies found no restricted wording (2026-12-28). Not done: implied-meaning review of prose, reading docs/archive, release assets, and history correction (none needed by the scan) |

Scope is
VM compatibility and interoperability, not other client functionality.

## Owner amendment 2026-12-27: authoritative objective

[GOAL.md](GOAL.md) holds the single campaign objective, approval boundaries and
execution policy. This tracker holds acceptance rows and is subordinate to it.

- Superseded: maintenance-only scope; "optimization is not a standing
  objective"; minimal-change limits as applied to measured production
  optimization (they still apply to correctness fixes); the five-worker limit.
- v1.2.0 publication is authorized; v1.2.1 publication was authorized by the owner on 2026-12-27.
- DOC-DISC-01 authorization includes correcting history, tags and release
  descriptions. Published release assets, manifests and checksums are not
  changed, and third-party attribution is preserved. Narrowed later the same day:
  the historical archive remediation (ARC-01) is the one exception.
- VM and performance work is actively pursued before publication, is not a new
  gate, and carries into v1.3.0 with priority and evidence if unfinished.

## Owner amendment 2026-12-27: post-VM visual regression audit

Downstream of production VM changes; not run before or alongside them, and no
worker is assigned until the current production VM correctness fixes and
optimization work are done. Follows the worker limit, evidence, continuation and
non-blocking policies; it is not a publication gate.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VR-01 | Preserve baseline evidence before production behaviour changes where practical: record the baseline commit and keep matched renders. For changes already made in v1.2.0, the baseline is the commit before "fix(vm): match Sonolus 1.1.5 Sign, Frac and JudgeSimple". | DONE (baseline `101cf22d`) |
| VR-02 | Compare updated production backends with the baseline using identical charts, engines, resources, timestamps and settings, on representative real charts, matched frames and short sequences, across affected native and browser paths. | PARTIAL: native CPU and GPU compared on 11 charts, 33 three-second segments (2026-12-27). Browser (Chromium/Edge headless, 2026-12-28): Horizon only, 320x180. Browser CPU matches a fresh native CPU render exactly for intro frames 0, 1, 30, 60, 120, results-tail frames 7380, 7440, 7560 and, with the presentation package and HUD reference regenerated from current assets, HUD frames (0 differing pixels). An earlier HUD difference came from outdated local fixtures, not the renderer; the v1.2.2 and current builds draw the HUD identically. Not run: other charts, Chrome, Firefox. |
| VR-03 | Look only for major regressions: missing or severely distorted gameplay elements; broken note geometry, position, timing or animation; particle, blending, transparency or draw-order failures; missing or corrupted backgrounds, MV or HUD; black or frozen frames or substantial corruption. Minor pixel, antialiasing and unrelated cosmetic differences are out of scope. | DONE for the native comparison: no major regression (two `larp 64x` cases differ slightly, the rest are identical) |
| VR-04 | Separate intended semantic corrections from unintended regressions; a difference from historical output is not by itself a defect. | STANDING_CONSTRAINT |
| VR-05 | Fix confirmed major regressions with targeted regression coverage, preserving established Testing VM semantics and existing tolerances. | NOT_APPLICABLE so far: no major regression found |

## Owner amendment 2026-12-27: reference direction (permanent)

The Testing VM is the independent semantic reference and production is never its
reference; see "Reference direction" in `AGENTS.md`. Earlier wording that called
the desktop interpreter an authoritative oracle for Watch semantics is
superseded.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-REF-01 | Find Testing VM expectations derived from or shared with production (for example the non-finite `Random` bounds error and the duplicated numeric helpers) and either establish each independently or stop asserting it. | PARTIALLY_VERIFIED (2026-12-28, Owner A): shared-expectation audit done. (a) JumpLoop: the 0 for fractional, NaN and infinite selectors is a production-shared convention; no test asserts it now (`tests/reference_vm/streams_loops.rs`); integer selectors with no branch stay asserted under the official "return 0 if no branch is found". (b) Random non-finite and reversed bounds: no test asserts the RefVm error (`tests/reference_vm/random.rs`, documented as unspecified). (c) f32, Mod and fold helpers: independent std-only copies in `oracle_helpers.rs`, guarded by `guard_shared_reference_helpers_are_defined_once`; no production import. (d) Sign and Frac: expectations now rest on recorded compatibility research, not production; matrix class partly-assumed. (e) Min NaN (B2-D3a) and Clamp reversed bounds: retained on Rust `f64::min` convention and on the literal wiki text; the official sources conflict (REFERENCE_VM.md), so the rows stay partly-assumed. No protected semantic changed. Matrix: 0 production-derived rows (`docs/vm-conformance-matrix.json`). |
| VM-REF-02 | Give every parity or differential expectation an independent source, or label it as backend consistency only. | STANDING_CONSTRAINT |

## Owner amendment 2026-12-27: production compilation coverage

Record: [VM_COMPILATION_COVERAGE.md](VM_COMPILATION_COVERAGE.md), kept separate
from conformance evidence.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| CC-01 | Keep a cumulative per-instruction, per-backend coverage matrix across all investigation batches, distinguishing direct, partial, intentional fallback, unsupported, divergent and unverified. | NOT_YET_IMPLEMENTED — started. 2026-12-28 inventory render (`scripts/inventory_test_coverage.py` render, not written): 1414 cases across 15 targets; the tracked generated block in `docs/TEST_COVERAGE.md` lists 971 across 12 and is stale. |
| CC-02 | After semantics are established, use representative real-engine profiles to find gaps that materially affect performance. | NOT_YET_IMPLEMENTED |
| CC-03 | Expand coverage only where justified, not to raise a percentage; verify by actual compiled execution, differential tests, representative workloads and VR-01..05, preserving established semantics. | NOT_YET_IMPLEMENTED |

## Owner amendment 2026-12-27: VM execution order

Order of VM engineering work; not a release gate. Non-blocking verification,
authorization boundaries, worker limits and publication instructions are
unchanged. Completed work is kept.

| ID | Phase and acceptance criterion | Status |
| --- | --- | --- |
| VM-SEQ-01 | Phase 1: finish B0 to B8 research, documentation and inventory reconciliation; resolve independently verifiable Testing VM deficiencies (missing instructions, wrong semantics, weak coverage of edge cases, memory, evaluation order, side effects, lifecycle, numerics); expected values independent of production; unresolved semantics documented, not guessed. The Testing VM is not optimized for speed; protected semantics need authorization. | NOT_YET_IMPLEMENTED — in progress |
| VM-SEQ-02 | Phase 2: correct the interpreter, compiled graph, Sono-GCC and WASM JIT against established expectations; verify actual execution paths (compiled or fallback) and add regression coverage. Never change the Testing VM to pass production. | NOT_YET_IMPLEMENTED |
| VM-SEQ-03 | Phase 3: once correctness work is reasonably complete, optimize production (dispatch, memory access, coverage, specialization, fusion, caching), driven by measured bottlenecks and representative workloads, keeping only changes backed by independent regression tests, differential comparison and reproducible measurements. | NOT_YET_IMPLEMENTED |
| VM-SEQ-04 | Phase 4: run the major visual regression audit (VR-01..05) on native and browser paths and fix confirmed major regressions. | PARTIAL: native audit done with no major regression; browser comparison carries to v1.2.1 |

Substantive production VM optimization does not start during Phase 1.
Reproduction tests, evidence collection, baseline measurements and unrelated
renderer maintenance may run alongside.

## Owner amendment 2026-12-27: VM test infrastructure restructuring

Part of Phase 1 (VM-SEQ-01), done alongside Testing VM verification and before
substantive production VM optimization; reused in Phases 2 to 4. Not a release
gate. Substantial changes to test architecture, harnesses, fixtures, adapters,
reporting and organization are authorized; production interfaces may be adjusted
minimally to expose testing and instrumentation. Keep valid coverage, unique
fixtures, golden outputs, evidence and `TestingSuite/`; never drop a failing
test to pass, weaken expectations or change protected semantics.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-TEST-01 | Audit the existing test infrastructure and record the target architecture and migration decisions before restructuring. | DONE (2026-12-27): audit and target architecture recorded in docs/VM_TEST_ARCHITECTURE.md sections 1-3; stale unreachable-backend list corrected (tests/reference_vm/backend_adapters.rs). Gap: the restructuring itself is VM-TEST-13 |
| VM-TEST-02 | Separate Testing VM with independent expectations and no production helpers for semantic correctness. | PARTIALLY_VERIFIED: `tests/reference_vm/guard.rs` passes in `cargo test --locked --test reference_vm_oracle` (137 passed, 2026-12-28, including the new `guard_shared_reference_helpers_are_defined_once`, which closes the helper-duplication gap by a definition check). Duplication of f32, Mod and fold helpers stays deliberate and is recorded per row. Gap: the guard is lexical; comparison modules (`backend_runs.rs`, `mode_backends.rs`) are unscanned by design and name production backends. |
| VM-TEST-03 | Reusable execution adapters for the interpreter, compiled graph, Sono-GCC and Watch-to-WASM JIT. | PARTIALLY_VERIFIED: adapters for interpreter, compiled graph and Sono-GCC run through `src/vm_test_entry.rs` (`backend_runs.rs`; tests pass 2026-12-28). Gap: no Rust adapter for the WASM JIT; it runs only in `web/scripts/watch-jit-parity-run.mjs` and `watch-jit-findings-run.mjs`, which CI runs (`.github/workflows/ci.yml`) but were not run in this pass. |
| VM-TEST-04 | Report compiled, partial, fallback, unsupported, skipped and failed execution distinctly; compiling successfully is not behavioural verification. | PARTIALLY_VERIFIED: ExecutionClass Direct/Fallback/Rejected/Unreachable is emitted; the finding backend test (208 runs, 2026-12-28) reports compiled graph 40 direct and 64 fallback, and Sono-GCC fallback for all 104 roots (`findings_compiled_graph_and_sono_gcc_agree_or_are_known`, run with --nocapture). Gap: no native Sono-GCC callback is established for these roots; compiling is not behavioural verification. |
| VM-TEST-05 | Instruction-level coverage of every official instruction: evaluation order, return values, memory changes, side effects, exceptional values, lifecycle. | PARTIALLY_VERIFIED: RefVm executes 189 of 191 official operations (`scripts/check_vm_matrix.py` passes 2026-12-28; `docs/vm-conformance-matrix.json` evidence: 8 independent, 181 partly-assumed, 0 production-derived). Missing: BeatToStartingScaledTime, BeatToTimeScale. Gap: 181 rows rest partly on assumptions or documentation; evaluation order, side effects and lifecycle are not independently established for each. |
| VM-TEST-06 | Compare complete relevant execution state, not only scalar results. | PARTIALLY_VERIFIED: `assert_parity_with_memory` and `state_mismatches` compare result or error kind, memory over candidate blocks and comparable effects. New (2026-12-28): the finding backend test compares the block state of each run (`LITERAL_RAW_BLOCK`) with RefVm's block state; all 208 runs match. Gap: other blocks, memory read/write traces and break signals are not compared there. |
| VM-TEST-07 | Differential runs across backends against independent reference expectations. | PARTIALLY_VERIFIED: `backend_runs.rs` passes (composition, literal tables, arity, native roots, 208 finding runs on compiled graph and Sono-GCC, all agreeing in scalar and block state). WatchVm agrees with every Rust finding case (empty known list). The JIT parity runner's known list is empty (`KNOWN_DIVERGENCES = {}`), so the earlier "9 known divergences" is stale. Gap: WASM JIT is not in the Rust differential; Sono-GCC native execution is not established for the finding cases. |
| VM-TEST-08 | Deterministic seeded, boundary, nested-expression and overlapping-memory cases with reproducible reduction where practical. | PARTIALLY_VERIFIED: seeded randomized differential (`differential_randomized_seeded_graphs`, 5 seeds x 50, depth 3); boundary PATTERN arrays, nested composition and overlapping Copy cases exist. New (2026-12-28): a failing graph prints seed, case index, the RefVm/WatchVm divergence and a reduced graph from `reduce_graph` (greedy call-to-constant reduction, self-tested by `reduction_keeps_the_failing_node_and_drops_the_rest`); a seed and case index regenerate the graph. Gap: no property-based generator; the reducer does not shrink constants or operands. |
| VM-TEST-09 | Separate Strict, Additive and FullExperimental verification: official precedence, FP64, cache isolation. | PARTIALLY_VERIFIED (2026-12-27, not re-audited 2026-12-28): literal mode contracts in `tests/reference_vm/mode_contracts.rs` compared with `src/experimental_vm` in `mode_backends.rs`; the reference_vm_oracle target passes (2026-12-28). Gaps as recorded: the Testing VM is Strict-only, so Additive and FullExperimental precedence is not exercised by RefVm. |
| VM-TEST-10 | Connect instruction tests to real-engine callbacks, scoring, draw packets and rendered-output regression coverage. | PARTIALLY_VERIFIED: `tests/reference_vm/effects.rs` covers looped audio, particle, draw, debug and spawn records against official contracts (passes 2026-12-28). Scoring tests (`tests/scoring_regression.rs`) and draw-packet tests are not driven by Testing VM expectations; no rendered-output link. Gap: real-engine callback, scoring and rendered-output connection. |
| VM-TEST-11 | Separate reusable production benchmark infrastructure without timing-based CI failures or effect on reference correctness. | PARTIALLY_VERIFIED: `tests/bench_watch_opt.rs`, `tests/bench_cpu_raster.rs` and `tests/scoring_state_at_benchmark.rs` each hold an `#[ignore]` benchmark; CI (`.github/workflows/ci.yml`) runs `--lib` and the reference and routing targets, not these. Gap: no shared benchmark module and no documented timing policy; not reviewed further in 2026-12-28. |
| VM-TEST-12 | Structured per-instruction, per-backend report distinguishing independent verification, implementation agreement, fallback, unresolved semantics and known discrepancies. | DONE (2026-12-27): scripts/generate_vm_test_report.py writes docs/VM_TEST_REPORT.md and docs/vm-test-report.json from the matrix and the registries (191 operations; per-backend routes, WASM JIT runner cases, 29 registry entries; --check passes). Gap: not wired into CI (ci.yml is outside this pass); JIT execution is shown only for the 39 runner cases |
| VM-TEST-13 | Consolidate duplicated helpers, split oversized test modules, remove obsolete or misleading infrastructure, document ownership. | PARTIALLY_VERIFIED (2026-12-28): the oracle is split into `tests/reference_vm/oracle_*.rs` (pure move; the 134 test names are identical before and after; `reference_vm_oracle` passes; guard scans every new file; ownership in docs/VM_TEST_ARCHITECTURE.md section 7). Gap: shared helpers were not consolidated (duplication is deliberate for independence, matrix testing_vm_expected_values_independent) |
| VM-TEST-14 | Document architecture, migration, coverage changes, limitations and failure reproduction commands. | DONE (2026-12-27): docs/VM_TEST_ARCHITECTURE.md sections 4-6 record coverage changes, limitations, reproduction commands and failure triage; the listed commands were run in this pass. Gap: the WASM JIT finding cases are not executable without an emitter change in web/crates |

## Owner amendment 2026-12-27: historical release archive remediation

Limits and verification duties are in [GOAL.md](GOAL.md).

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| ARC-01 | Replace affected historical release archives to remove or sanitize restricted material, keeping originals privately and all executables, libraries, resources, licences and unrelated contents byte for byte. | VERIFIED for the ten portable archives (2026-12-27). Installers were not opened and are unchanged, so they likely still bundle the original documents; owner decision pending |
| ARC-02 | Update affected checksums and manifests consistently and add a neutral packaging revision notice where appropriate. | VERIFIED: checksums, asset index and notices updated on all ten releases |
| ARC-03 | Verify extraction, inventory, executable hashes, directory structure and published download integrity; keep versions and publication dates; trigger no duplicate workflow. | VERIFIED: published digests match, one download re-verified, dates and flags unchanged, no workflow dispatched; revised files carry no build attestation |
| ARC-04 | Installers, standalone executables and unrelated assets stay unchanged. | STANDING_CONSTRAINT |

## Status note 2026-12-27: reopened items

Rows above marked `OWNER_DEFERRED` were reopened by the owner for maintenance
(see "Claude-led maintenance"). Treat them as open work. Their experimental
labels and disabled defaults are unchanged, and no verification is implied.

## Owner amendment 2026-12-27: quantified comparison with native Sonolus 1.1.5

Extends the existing VM investigation; not a publication gate. The standard is
independently established Sonolus 1.1.5 application behavior. Documentation is
consulted for every instruction and recorded separately; no production backend
is authoritative, and the Testing VM is authoritative only per independently
verified semantic. Protected semantics change only with owner authorization.
Detailed evidence stays in the local TestingSuite workspace.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| NC-01 | Compare separately: Testing VM, Watch interpreter, compiled graph, Sono-GCC, Watch-to-WASM JIT, and the browser WASM runtime with its platform differences from native. | PARTIALLY_VERIFIED (baseline, docs/VM_CONFORMANCE_AUDIT.md section 17; NC-09 repeat outstanding) |
| NC-02 | For every official instruction applicable to Watch mode record documented behavior, established application behavior, their discrepancies, Testing VM and each backend's behavior. | PARTIALLY_VERIFIED (baseline, docs/VM_CONFORMANCE_AUDIT.md section 17; NC-09 repeat outstanding) |
| NC-03 | Record evaluation order, return values, precision, state and memory effects, lifecycle restrictions and exceptional cases. | PARTIALLY_VERIFIED (baseline, docs/VM_CONFORMANCE_AUDIT.md section 17; NC-09 repeat outstanding) |
| NC-04 | Record each backend's execution class: direct, partial, intentional fallback, rejected or unsupported. Fallback is never counted as direct coverage. | PARTIALLY_VERIFIED (baseline, docs/VM_CONFORMANCE_AUDIT.md section 17; NC-09 repeat outstanding) |
| NC-05 | Record evidence strength and a reproducible verification method, distinguishing runtime observation, static evidence, documentation, mathematics, implementation agreement and assumption. | PARTIALLY_VERIFIED (baseline, docs/VM_CONFORMANCE_AUDIT.md section 17; NC-09 repeat outstanding) |
| NC-06 | Per implementation, counts and percentages for: verified agreement with native; confirmed divergence from native; divergence from documentation; documented agreement unverified against native; suspected divergence; implemented but insufficiently verified; intentional fallback; unsupported or missing; not applicable to Watch. | PARTIALLY_VERIFIED (baseline, docs/VM_CONFORMANCE_AUDIT.md section 17; NC-09 repeat outstanding) |
| NC-07 | Report instruction-level and test-case-level statistics separately, with denominators and overlapping categories stated. Untested never counts as conformant; agreement between backends never counts as verification. | PARTIALLY_VERIFIED (baseline, docs/VM_CONFORMANCE_AUDIT.md section 17; NC-09 repeat outstanding) |
| NC-08 | Produce the per-instruction matrix and an aggregate comparison with severity and likely practical impact, reusing B1 to B8, contested-behaviour and baseline findings. | PARTIALLY_VERIFIED (baseline, docs/VM_CONFORMANCE_AUDIT.md section 17; NC-09 repeat outstanding) |
| NC-09 | Phase 1 produces the baseline; repeat after the Phase 2 corrections and after Phase 3 optimization, so changes are measurable. | PARTIALLY_VERIFIED (baseline in docs/VM_CONFORMANCE_AUDIT.md section 17). The repeat needs the Phase 2 corrections, which are not made; deferred to a v1.3.x patch, open and not waived. Re-checked 2026-12-28 (docs/V1_3_0_CARRIED_WORK.md, section "CLI and review pass, 2026-12-28"): no repeat run exists |

## Owner clarification 2026-12-27: exhaustive VM audit scope

Clarifies the VM campaign and NC-01..09. No new instructions, features,
architecture changes or publication gate; phase order, protection, disclosure and
worker limits are unchanged.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-EX-01 | The audit covers the entire VM, not only known discrepancies, contested instructions or previously selected cases. The complete version-specific official function inventory is established from sources beyond this repository's registry and reconciled with it. Functions absent from implementations, and functions not applicable to Watch (with the reason), stay listed. | NOT_YET_IMPLEMENTED |
| VM-EX-02 | Every function is audited individually, variants included: one memory operation, easing or compound assignment never establishes another. | NOT_YET_IMPLEMENTED |
| VM-EX-03 | Evidence first: documented semantics that are unambiguous serve as the reference; undocumented, ambiguous, contradictory or insufficient behavior is investigated by independent compatibility research. Documented behavior, established application behavior and runtime observation stay distinct; completed research is reused. | NOT_YET_IMPLEMENTED |
| VM-EX-04 | Each applicable function is compared across the Testing VM, interpreter, compiled graph, Sono-GCC, WASM JIT and browser WASM runtime, tracing shared helpers, compiler transformations, host bridges, fallbacks and context differences: arity, evaluation order, returns, precision, exceptional inputs, memory and state effects, side effects, lifecycle restrictions. | NOT_YET_IMPLEMENTED |
| VM-EX-05 | Composition is verified with independently derived expectations (differential, property-based, seeded adversarial, integration): nesting, control flow, state, initialization, callbacks, memory lifetimes, checkpoint restore, replay determinism, execution-mode isolation. | NOT_YET_IMPLEMENTED |
| VM-EX-06 | The experimental registry and execution modes are audited separately against their own definitions and never presented as official functionality. | NOT_YET_IMPLEMENTED |
| VM-EX-07 | An exhaustive per-function matrix records applicability, evidence, Testing VM status, each backend's behavior and execution class, confirmed and suspected discrepancies, exceptional-case coverage and remaining work. No function is dropped for rarity, difficulty or lack of support; unobtainable verification is recorded as the exact remaining uncertainty. | NOT_YET_IMPLEMENTED |

## Owner clarification 2026-12-27: owner checks are not dependencies

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| OV-01 | Owner verification never suspends implementation, testing or publication. All automated work is done first; only checks needing the owner, absent hardware or applications, or new authorization remain, recorded with exact steps and expected results (guide section 0). | STANDING_CONSTRAINT |
| OV-02 | Performance measurement is campaign work: schedule windows with no builds or tests running. | STANDING_CONSTRAINT |
| OV-03 | Reopened presentation, replay, Svelte, 4:3 and arbitrary-resolution items are open work. Earlier deferrals do not apply; experimental labels and disabled defaults stay. Svelte activation (FP-4-20) follows successful end-to-end validation. | STANDING_CONSTRAINT |
| OV-04 | Existing hardware and numerical waivers stay as written and are not extended to other failures. | STANDING_CONSTRAINT |

## Owner clarification 2026-12-27: scope of semantic protection

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-PRO-01 | Protection applies to individually established, independently verified behaviour only; unverified behaviour may be corrected in Phase 1 on reviewed independent evidence, never to match production. | STANDING_CONSTRAINT |
| VM-PRO-02 | Investigate the read-only block write difference across all affected functions and execution contexts, establish whether it is protected, and seek owner authorization with old and new evidence if it is. | PARTIALLY_VERIFIED: not protected; no change yet. Without a lifecycle stage is undocumented (likely harness-only). Candidate production defect on one fast path for Phase 2 |

## Owner clarification 2026-12-27: conformance inventory audit

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-INV-01 | Implementation coverage in the machine-readable matrix is established by source inspection and executed verification; references, text matches and test mentions prove neither implementation nor correctness. Includes the 61 contradictory Testing VM flags (70 gap flags, 9 missing). | PARTIALLY_VERIFIED (2026-12-28 recount): `docs/vm-conformance-matrix.json` lists 191 official rows, 189 executed by RefVm and 2 missing (BeatToStartingScaledTime, BeatToTimeScale); the earlier "182 run, 9 missing" is superseded. `scripts/check_vm_matrix.py` passes with 0 findings. Compiled graph and JIT routing are source-read; native Sono-GCC is unrun for most rows. The 61 contradictory flags were not re-audited in this pass. |
| VM-INV-02 | Available official online documentation is consulted and cited per function; absence of a pinned copy is not a substitute. | PARTIALLY_VERIFIED (2026-12-28): every official row has a `spec_source_url` and `spec_source_accessed` date; 189 pages read and 2 not found (BeatToStartingScaledTime, BeatToTimeScale, both HTTP 404 per the matrix). No version statements: each page is versionless. |
| VM-INV-03 | Inventory, coverage, evidence class, direct compilation, fallback and executed test results are reconciled. | PARTIALLY_VERIFIED (2026-12-28): matrix routing and counts reconcile under `scripts/check_vm_matrix.py` and `scripts/generate_vm_test_report.py --check` (both pass). Still differ: Sono-GCC reports fallback for all 104 finding roots, and the WASM JIT is executed only by the Node runners. 2026-12-28: `cargo test --locked --lib sono_gcc` 38 passed (gcc from PATH is `C:\Strawberry\c\bin\gcc.exe`); this is unit and differential coverage, not the per-row native coverage this item needs. |
| VM-INV-04 | Aggregate statistics are derived from rows, not hand-kept fields. | VERIFIED (scripts/check_vm_matrix.py) |
| VM-INV-05 | Automated consistency checks in CI prevent contradictory classifications. Phase 1 work; not a publication gate. | VERIFIED locally; CI run pending |

## Owner amendment 2026-12-27: test artifact cleanup

Permanent policy in AGENTS.md. Not a publication gate.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| ART-01 | Each run uses a unique isolated temporary directory and tracks its files and subprocesses. | PARTIALLY_VERIFIED: harness web build, GUI test state and Sono-GCC covered. 2026-12-28: `python -m unittest` over `scripts/test_sono_artifacts.py`, `test_check_doc_links.py`, `test_classify_change.py`, `test_headless_protocol.py` (TEMP redirected): 48 tests OK. |
| ART-02 | Disposable artifacts are removed after success, failure, cancellation and timeout, with handles and subprocesses closed first. | PARTIALLY_VERIFIED: tests for success, failure, cancellation; timeout path and browser harnesses other than one not re-run. 2026-12-28 same run: success, failure and cancellation tests in `test_sono_artifacts.py` pass; timeout path not run. |
| ART-03 | Confirmed abandoned test directories from interrupted runs are detected and removed; owner files, fixtures, goldens, research records, active worker directories and shared caches never are; in TestingSuite only designated test-owned subdirectories. | PARTIALLY_VERIFIED: dead-owner sweeps added; the test that wrote performance records now uses a store removed on success, failure and early exit (tests); a killed test process still relies on the sweep. 2026-12-28: sweep tests in `test_sono_artifacts.py` pass against the redirected TEMP only; no sweep was run on the user's real TEMP. |
| ART-04 | An explicit retain-artifacts option exists, off by default; reports, evidence, benchmark and certification records and retained diagnostics are preserved. | PARTIALLY_VERIFIED: --retain-artifacts and SONO_RETAIN_TEST_ARTIFACTS in the harness. 2026-12-28: retain-argument, retain-environment and explicit-override tests pass. |
| ART-05 | Existing test infrastructure is audited and corrected, with regression tests for cleanup after success, failure and cancellation. | PARTIALLY_VERIFIED: scripts/sono_artifacts.py and tests; src performance-store tests remain. 2026-12-28: `test_sono_artifacts.py` (part of the 48-test run above) passes; `src` performance-store tests not run. |
| ART-06 | Disk usage of unusually large test campaigns is recorded and unexpected growth investigated; large caches and fixtures are not duplicated without need. | PARTIALLY_VERIFIED: %TEMP% 413 test-owned items (about 125 MB), 410 removed; target 57 GB is a shared cache, untouched. 2026-12-28 read-only count: 9 `sono-*` items in the user's %TEMP%; none removed. Disk-usage record not taken. |

## Owner clarification 2026-12-27: finding dispositions and phase mapping

Scope confirmation for the existing four phases; no new campaign or gate.
Completed investigations are not restarted.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| VM-DISP-01 | Every B1 to B8 finding (discrepancy, suspected defect, missing implementation, unverified fallback, open semantic question, compilation coverage gap) is listed once in a register with a disposition and supporting evidence: fixed, confirmed open, refuted, unresolved with the exact uncertainty, accepted limitation, or not applicable. Detail stays local; a public-safe summary is tracked. | PARTIALLY_VERIFIED: register of 97 findings built from records (audit section 18); not re-reproduced |
| VM-DISP-02 | Phase 1 turns statically established findings into executable tests with independent expectations. | PARTIALLY_VERIFIED: B2, B3 endpoints, B4, B5 (incl. JumpLoop and SwitchInteger) and six B6 cases executed in Rust. WASM JIT findings (B2-D1..D5, B4-DV1..5, B5-DV1..4; 19 cases) are emitted by `emits_findings_parity_test_module` and run by web/scripts/watch-jit-findings-run.mjs, wired into the CI fast-check job; expectations are guarded by `findings_jit_manifest_matches_testing_vm`. 3 cases agree; 16 confirmed JIT divergences are registered with their observed values and fail the run on new or stale entries (`actual=NaN` for Divide, Unlerp and Min; B4-DV1 Copy returns the source block; B4-DV2 Pre/Post swapped; shifted host bridges receive 3 or 4 operands; B5-DV1/2 return 1; B5-DV4 returns the selector). Six B6 cases await established behaviour or evidence; no-stage read-only write (B4-DV6) needs review. Production discrepancies are not yet closed (VM-DISP-03) |
| VM-DISP-03 | Phase 2 closes every confirmed production discrepancy on every applicable backend; Phase 3 revisits every coverage gap and fallback, optimizing where profiling justifies it, and records why any remains. | NOT_YET_IMPLEMENTED |
| VM-DISP-04 | Register entries still open at v1.2.0 publication carry forward under CF-01. | NOT_YET_IMPLEMENTED |

## Owner clarification 2026-12-27: experimental function discretion

Applies to the existing 91 experimental functions. No new instructions and no
architecture redesign. Protection of independently verified Testing VM
semantics is unchanged.

| ID | Acceptance criterion | Status |
| --- | --- | --- |
| XP-01 | Their semantics may be defined and clarified, ambiguities resolved, implementations corrected and optimized, and mathematical tests written without per-item owner decisions. Significant semantic decisions are documented. | STANDING_CONSTRAINT |
| XP-02 | Preserve intentional functionality, official-function precedence, Strict-mode isolation and the Additive / FullExperimental distinction. | STANDING_CONSTRAINT |
| XP-03 | Official compatibility has substantially higher priority. Experimental verification and optimization are reasonable and proportionate, follow the same phase order, skip disproportionate edge cases and do not delay publication. | NOT_YET_IMPLEMENTED |
| XP-04 | Release readiness is judged independently of experimental completeness, conformance and performance; experimental testing and fixes continue and unfinished work carries forward. Experimental defects affecting Strict mode, default rendering, stability or official compatibility are ordinary renderer defects. Labels, disabled defaults and isolation stay. | STANDING_CONSTRAINT |

Testing VM coverage after the 2026-12-27 additions: 189 of 191 inventory names
(8 `independent`, 181 `partly-assumed`); the two missing names have no official
page. This is coverage, not verification.

## Owner amendment 2026-12-27: worker concurrency during the VM campaign

Supersedes the three- and five-worker statements and temporary exceptions above.
Normally at most 3 active workers. Throughout the four-phase VM campaign at most
5 in total: the 2 extra slots are for VM work only (research, Testing VM
verification, conformance testing, production correctness, performance,
optimization, VM visual regression), non-VM work holds at most 3, and the limit
returns to 3 when the VM campaign concludes. Haiku-first delegation, Sonnet
review, phase ordering, approval boundaries and publication policy are
unchanged.
