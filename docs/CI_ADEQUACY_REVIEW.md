# CI workflow adequacy review (CA-2-02 to CA-2-14)

Reviewed 2026-12-28 at `dev` `3eec8547` by reading `.github/workflows/ci.yml` and `.github/workflows/release.yml`. Read-only: no workflow was run or changed. Line numbers refer to `ci.yml` unless marked `release.yml`.

Scope rule: a review row is `VERIFIED` when this document gives a verdict for the criterion, with the step cited. The gaps found are not fixed here; they are recorded for `CA-2-15` (workflow coverage improvement), which stays `PARTIALLY_VERIFIED`.

## Key facts from the workflows

- `ci.yml` runs `cargo test --lib` (unit tests only) on Windows (`windows-x86_64`, line 293) and only filtered `--lib` tests on Linux (`linux-x86_64`, lines 337-346). The integration tests under `tests/*.rs` are run in CI only for `reference_vm_oracle` and `vm_matrix_routing` (lines 140, 295).
- The full suite (`cargo test --locked --no-fail-fast`) and `cargo clippy --locked --all-targets` run only in `release.yml` (lines 281-285), and only on a release.
- `cargo fmt --all -- --check` runs in `fast-check` (line 134) and `linux-x86_64` (line 338). No clippy step exists in `ci.yml`.
- `macos-build` (lines 379-399) runs `cargo check` (with and without `svelte-ui`) and `cargo test --lib chart_presentation::` only. It is skipped when `skip_macos` is set.
- No `ci.yml` step selects or requires a GPU adapter. The hosted runners used (`ubuntu-24.04`, `windows-2022`, `macos-latest`) provide none, so no WGPU render is exercised in CI.
- `ci.yml` records the skipped local-fixture tests in `target/test-skips.log` (Windows, lines 296-307) through `tests/support/skip_report.rs`.
- The Windows package and its smoke test (`package-windows.ps1`, `smoke-test-windows-package.ps1`) run only in `release.yml` (lines 322-330). Linux packaging and smoke test run in `ci.yml` (lines 347-371).

## Verdicts

| Row | Area | Verdict | Step or line cited |
| --- | --- | --- | --- |
| CA-2-02 | Windows builds and tests | Builds and runs: release `renderer` build, headless protocol v1, `cargo test --lib`, VM oracle. Not covered: integration tests under `tests/*.rs` (except the VM oracle) and the Windows package, which runs in `release.yml` only. | `ci.yml` 288-295; `release.yml` 322-330 |
| CA-2-03 | Linux builds and tests | Builds, `fmt`, `svelte-ui` check, packaging and packaged smoke test, headless protocol. Not covered: full `--lib` suite and integration tests (only filtered `--lib` tests run in `ci.yml`; full suite in `release.yml` 284-286). | `ci.yml` 309-377 |
| CA-2-04 | macOS builds and tests | Not adequate. Only `cargo check` (two feature sets) and the chart-presentation tests run; no CPU or WGPU render, no headless protocol. The job was cancelled with no runner on earlier runs (CA-2-04 row, not investigated to a cause). | `ci.yml` 379-399 |
| CA-2-05 | Native CPU rendering | Partly covered. CPU rasterisation unit tests run in the Windows `--lib` step and in `release.yml`. Integration CPU-versus-reference tests in `tests/` (for example `tests/m0.rs`) are not run in `ci.yml`. | `ci.yml` 293; `release.yml` 284-286 |
| CA-2-06 | WGPU rendering where available | Not covered by CI. No step needs a GPU adapter, so WGPU tests either skip or are not reached on hosted runners; the skip log would show skips but the log is not read for GPU cases here. Needs a local GPU run (owner hardware). | `ci.yml` (no GPU step); `ci.yml` 296-307 |
| CA-2-07 | Browser and WASM builds | Covered: `browser-renderer-wasm` builds and validates the artifact set (line 469), and `browser-renderer-production` runs web tests, type checks, `nse:verify` and the standalone build on Ubuntu and Windows. `browser-jit-parity` covers the WASM JIT parity modules (lines 401-443). | `ci.yml` 444-534 |
| CA-2-08 | Standalone Node-only web builds | Covered: `test:standalone-build` runs in `browser-renderer-production` (line 514), and `release.yml` packages and smoke-tests the Node-only deployment (lines 369-389). | `ci.yml` 513-514; `release.yml` 369-389 |
| CA-2-09 | Experimental Svelte desktop builds | Compile check only: `cargo check --features svelte-ui` on Linux (line 340) and macOS (line 397). The Windows job does not build `svelte-ui`. No runtime test of the Svelte desktop runs in CI. | `ci.yml` 340, 397 |
| CA-2-10 | Frontend tests and type checking | Covered: `npm test` and `npm run check` in `browser-renderer-production` (lines 505-510) and in `fast-check` for non-integration branches (line 149). | `ci.yml` 147-149, 505-510 |
| CA-2-12 | Formatting and lint | Formatting covered (`ci.yml` 134, 338). Clippy is not in `ci.yml`; it runs only in `release.yml` (line 284). The lint decision is still open (owner or agent decision under the delegated-decisions rule), so the verdict is: not covered on push or pull request. | `ci.yml` 134, 338; `release.yml` 284 |
| CA-2-13 | Packaging and artifact integrity | Linux: packaged and smoke-tested in `ci.yml`, with the SHA-256 check (line 355). Windows: packaged and smoke-tested only in `release.yml` (lines 322-330). Release checksums and attestations: `release.yml` 471-477. Node web package: smoke-tested in `release.yml` (lines 378-389). | `ci.yml` 347-371; `release.yml` 322-330, 471-477 |
| CA-2-14 | Regression and differential testing | Covered on Windows and in `release.yml`: `differential_parity` is a `src/runtime/tests` module in the lib test target (`src/runtime/tests.rs:3-4`). Linux runs only filtered lib tests. The VM oracle runs on Windows and Linux (`ci.yml` 140, 295). Integration differential tests outside the lib target are not run on push. | `src/runtime/tests.rs:3-4`; `ci.yml` 140, 293, 295 |

## Gaps carried to CA-2-15 (not fixed here)

1. `ci.yml` does not run the full `cargo test` suite (integration tests under `tests/`) on any platform on push or pull request; `release.yml` does, on a release only.
2. No clippy in `ci.yml`.
3. No WGPU or GPU execution in CI; hosted runners have no adapter.
4. Windows packaging and smoke test run only in `release.yml`.
5. `macos-build` is a compile check plus one module test; its cancelled runs have no recorded cause.
6. `svelte-ui` is compile-checked on Linux and macOS only, with no runtime test.

## Checks run

Read-only reading of the two workflow files and `src/runtime/tests.rs`, `tests/support/skip_report.rs`. No `gh` run, build or test was used for this document.
