# Testing Strategy

Authoritative summary of Sono-Renderer's four validation tiers, known gaps, and reporting rules.

## Tiers

| Tier | Entry Points | Scope |
| --- | --- | --- |
| **Fast** | CI `fast-check` (`.github/workflows/ci.yml`), `scripts/test_harness.py development` | `cargo fmt --check`, fast native unit tests, `npm test && npm run check`. |
| **Standard** | `scripts/test_harness.py integration`, CI `windows-x86_64`, `linux-x86_64`, `browser-renderer-production` | Native release builds, `renderer-core` tests, WASM artifact build + binding check, standalone Node-only web build, Windows real-browser presentation test. |
| **Extended** | `scripts/test_harness.py conformance` / `full` | Adds `--release --ignored` `real_chart_qualification` and `scoring_state_at_benchmark`, plus `native-wasm` differential parity. |
| **Release acceptance** | `scripts/test_harness.py release`, `scripts/verify-release-certification.py`, `scripts/check-stable-release-readiness.mjs` | All 10 required jobs clean on exact SHA, pinned fixture SHA-256 verification, matching WASM build/package hashes, Windows + Linux reports, and `docs/CONFORMANCE.md` all `VERIFIED`/`NOT APPLICABLE`. |

Note (2026-12-28): no workflow runs `scripts/check-stable-release-readiness.mjs`; it is a manual check.

## Reporting Rules

- Job-level `summary` tracks `passed` / `failed` / `skipped` / `unsupported` / `unverified`.
- Test-case-level `test_case_summary` tracks `passed` / `failed` / `ignored` / `skipped` / `filtered` / `unsupported` / `unexecuted` so ignored/skipped tests never hide inside a green job row.
- Golden baselines are immutable and SHA-256 verified (`validate_golden`); nothing auto-regenerates them.

## Current Known Gaps

1. CI `fast-check` skips 4 SFX tests (`.github/workflows/ci.yml:137`; the line was `:129` on 2026-12-26 and has moved, re-checked 2026-12-28); they run only in Windows integration.
2. ~~`scripts/test-harness.json` has `"golden_manifests": []` — no golden manifest is enrolled yet.~~ **Stale; corrected 2026-12-26:** `scripts/test-harness.json` enrolls `tests/golden/presentation-timeline-sync.manifest.json` (the tracker's golden-enrollment row records this as Verified).
3. Windows CI runs `cargo test --lib` (omitting `--tests` integration suites); Linux CI runs only 3 targeted tests.
4. `browser-renderer-production` duplicates `npm test && npm run check` across Ubuntu and Windows.
5. ~~`ParticleBlendMode::Additive` needs pixel-level CPU/GPU parity tests (`src/gpu_render.rs`).~~ **Partly addressed; corrected 2026-12-26:** a CPU↔GPU additive-particle parity test exists (`src/gpu_render.rs`, `additive_particle_sprites_match_cpu_and_differ_from_normal`). Whether it meets the pixel-level standard for every blend path has not been re-verified.
6. ~~Unified `ChartPresentationConfig` needs real end-to-end MP4 verification (`Intro → Chart → AP Results`).~~ **Evidence exists; corrected 2026-12-26:** `src/video_export/tests.rs` contains `real_chart_presentation_intro_and_ap_results_export`, recorded in the campaign tracker as passing. Interactive presentation acceptance remains `OWNER_DEFERRED`.

## Headless GUI Part II — Preview Boogaloo

Planned automated preview & GUI verification integrated across Phases 3, 5, and 6 (exercising real production rendering paths — no separate test-only renderer):

- **Headless Preview Harness:** Load real charts/engines/resources, start/pause/resume/seek with a controlled clock, capture frames at exact timestamps, mutate render/watermark/presentation settings during playback, switch intro/gameplay/results previews, resize/aspect-ratio changes, verify MV sync, and detect crashes, deadlocks, stale frames, and resource leaks.
- **GUI Automation:** Exercise real `egui` (offscreen/virtual display) and future experimental Svelte (`wry`/`tao`/headless browser) controls, IPC/event handlers, screenshots at deterministic states, profile persistence, and interface switching. Explicitly separate genuinely headless tests from graphical-session tests.
- **Preview Parity:** Compare captured preview frames against exported frames under identical resources, config, resolution, and timestamps across CPU/WebGPU, native/browser, MV/gimmick charts, watermark animations, unified presentation, paused updates, and repeated seeking.

## GPU test policy (owner, 2026-12-27)

Hardware video encoding and decoding (NVIDIA; AMD and Intel experimental) is used by default whenever available. GPU output need not match CPU output pixel for pixel; speed is preferred; GPU tests only guard against catastrophic faults.

Existing GPU-versus-CPU pixel tolerances stay in place until the tests are amended.
New GPU tests guard only against catastrophic faults. CPU output expectations are unchanged.

## Verification note (2026-12-28, Owner G)

- Known gap 1 is accurate: `.github/workflows/ci.yml` line 137 skips four SFX tests in `fast-check`.
- CI on `dev` (checked with read-only `gh run list` and `gh run view`): the latest runs on `dev` ended in `failure` at run level (for example runs `52344138399`, `52343364748`, `52339955023`, `52336482421`). In the run checked, the failure was not attributed to a job: the `fast-check` job showed `skipped` and `macos-build` showed `cancelled`. The cause is not established. Investigate before treating `dev` as green.
- Run `52351137946` (`dev` HEAD `4221c9f9`) was in progress when checked.
- NC-01 to NC-09 baseline: `docs/VM_CONFORMANCE_AUDIT.md` section 17 (per-implementation table, denominator 191). It is not a complete repeat (NC-09 is outstanding).
