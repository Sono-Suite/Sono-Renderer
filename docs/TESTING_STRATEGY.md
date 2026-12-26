# Testing Strategy

Authoritative summary of Sono-Renderer's four validation tiers, known gaps, and reporting rules.

## Tiers

| Tier | Entry Points | Scope |
| --- | --- | --- |
| **Fast** | CI `fast-check` (`.github/workflows/ci.yml`), `scripts/test_harness.py development` | `cargo fmt --check`, fast native unit tests, `npm test && npm run check`. |
| **Standard** | `scripts/test_harness.py integration`, CI `windows-x86_64`, `linux-x86_64`, `browser-renderer-production` | Native release builds, `renderer-core` tests, WASM artifact build + binding check, standalone Node-only web build, Windows real-browser presentation test. |
| **Extended** | `scripts/test_harness.py conformance` / `full` | Adds `--release --ignored` `real_chart_qualification` and `scoring_state_at_benchmark`, plus `native-wasm` differential parity. |
| **Release acceptance** | `scripts/test_harness.py release`, `scripts/verify-release-certification.py`, `scripts/check-stable-release-readiness.mjs` | All 10 required jobs clean on exact SHA, pinned fixture SHA-256 verification, matching WASM build/package hashes, Windows + Linux reports, and `docs/CONFORMANCE.md` all `VERIFIED`/`NOT APPLICABLE`. |

## Reporting Rules

- Job-level `summary` tracks `passed` / `failed` / `skipped` / `unsupported` / `unverified`.
- Test-case-level `test_case_summary` tracks `passed` / `failed` / `ignored` / `skipped` / `filtered` / `unsupported` / `unexecuted` so ignored/skipped tests never hide inside a green job row.
- Golden baselines are immutable and SHA-256 verified (`validate_golden`); nothing auto-regenerates them.

## Current Known Gaps

1. CI `fast-check` skips 4 SFX tests (`.github/workflows/ci.yml:128`); they run only in Windows integration.
2. `scripts/test-harness.json` has `"golden_manifests": []` — no golden manifest is enrolled yet.
3. Windows CI runs `cargo test --lib` (omitting `--tests` integration suites); Linux CI runs only 3 targeted tests.
4. `browser-renderer-production` duplicates `npm test && npm run check` across Ubuntu and Windows.
5. `ParticleBlendMode::Additive` needs pixel-level CPU/GPU parity tests (`src/gpu_render.rs`).
6. Unified `ChartPresentationConfig` needs real end-to-end MP4 verification (`Intro → Chart → AP Results`).
