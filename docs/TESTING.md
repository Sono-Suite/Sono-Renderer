# Testing and validation

This page describes the validation entry points. The [conformance matrix](CONFORMANCE.md)
and [package matrix](COMPATIBILITY.md) record results; this document records
how to reproduce them. Detailed historical reports remain under
[`docs/reports`](reports/README.md).

## Native Rust

From the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets
cargo test --locked --no-fail-fast
cargo build --locked --release
```

These commands validate the current host target. A Windows success does not
validate Linux. Run the same source on Ubuntu 24.04 LTS and execute the produced
Linux binary as required by [Building](BUILDING.md).

The focused native MV tests can be run with:

```sh
cargo test --locked --lib export_mv::tests::mv_ -- --nocapture
```

They use `ffmpeg::inspect_existing()` and do not install tools. On Linux, a
matching system `ffmpeg`/`ffprobe` pair on `PATH` is supported, matching the
production discovery path. If no usable pair exists, the integration tests
report that they were skipped; do not count a skipped run as Linux MV
validation.

## Browser and shared-runtime checks

From `web/`:

```sh
cargo test --locked --workspace
npm run renderer:wasm
npm run check
npm test
npm run build
```

Real browser parity scripts may require the desktop reference executable,
local chart/resource fixtures, installed Edge/Firefox, or FFmpeg/FFprobe. See
[`web/README.md`](../web/README.md),
[`web/docs/compatibility-status.md`](../web/docs/compatibility-status.md), and
[`web/docs/background-export.md`](../web/docs/background-export.md) for exact
commands and evidence boundaries.

## Cross-platform acceptance

Use the same package bytes, chart, time, dimensions, backend, and renderer
settings on Windows and Linux. Compare runtime counters and CPU frame pixels;
record GPU differences separately with a documented tolerance. Run the browser
implementation on the same semantic fixture and compare its Watch output with
the native CPU reference. A successful build, package parse, or test suite
without those comparisons is not runtime parity.

The final Linux run must use an actual Linux execution environment, with
Ubuntu 24.04 LTS as the baseline. WSL2 is acceptable when it runs that real
distribution; cross-compilation on Windows alone is not.

## Fixtures and outputs

`TestingSuite/` contains ignored local inputs and compatibility research material;
do not add, overwrite, or delete these fixtures during ordinary validation.
Use a temporary copy only when a test needs controlled archive mutation. Keep
generated outputs and machine-readable results in `artifacts/<topic>/`, record
fixture hashes and commands, and state when an ignored local input is absent.
Historical reports may cite generated files that are no longer present; the
[NLE artifact index](../artifacts/nle-validation/README.md) records that case.
