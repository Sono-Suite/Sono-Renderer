# Scoring forecast state lookup benchmark

`tests/scoring_state_at_benchmark.rs` is an opt-in release benchmark for
`Forecast::state_at`. It uses the production `simulate` and `Forecast` types,
the checked-in Baumkuchen chart, and synthetic charts with 10,000 and 100,000
distinct note times. The test is ignored in ordinary runs and fails if the
Baumkuchen fixture is missing.

## Reproduce

From the repository root, build and run the benchmark in release mode, then
summarize its schema-1 JSON with the project harness:

```powershell
cargo test --locked --release --test scoring_state_at_benchmark -- --ignored --nocapture
python scripts/test_harness.py benchmark target/test-harness/scoring-state-at-samples.json --report target/test-harness/scoring-state-at-summary.json
```

The first command writes timing samples to the ignored `target/` directory.
The second command validates the sample shape and calculates medians. Keep the
generated reports as run artifacts; the tracked benchmark and this document
are the reproducible test definition and baseline summary.

## Queries and checks

Each workload is queried sequentially, with a fixed-seed pseudo-random order,
around sampled event boundaries, through repeated seeks to 64 evenly spaced
states, and at edge values. Boundary queries include the previous representable
float, the exact event time, and the next representable float. Edge queries
include negative time, zero and negative zero, first and last frame boundaries,
NaN, and both infinities. Event-boundary mixes can contain more than 512 queries
because each selected frame contributes three timestamps.

Before timing, every query is checked three times against an independent linear
reference. It requires the same frame identity or matching absence. Timed
checksums must match for each of seven measurements per lookup and query mix.
The test warms each lookup twice and alternates which lookup runs first to
reduce ordering bias.

The linear scan is the controlled known-broken performance mutant. The gate
requires production `state_at` to be at least four times faster than this
control on the 100,000-note repeated-seek mix. It also limits the production
repeated-seek median growth from 10,000 to 100,000 notes to 3.5 times. These are
relative gates; absolute nanoseconds vary with host, compiler, and system load.

To verify that the performance gate detects the known-broken path, route the
candidate lookup through the linear mutant. This command is expected to fail
the benchmark with a speedup below 4x:

```powershell
$env:SONO_STATE_AT_LINEAR_MUTANT = '1'
cargo test --locked --release --test scoring_state_at_benchmark -- --ignored --nocapture
Remove-Item Env:SONO_STATE_AT_LINEAR_MUTANT
```

The mutation check was observed to fail with `0.92x < 4.00x`; the ordinary
production run passed. The variable is test-only and does not change app code.

## Recorded baseline

Measured on Windows with Rust/Cargo 1.99.0. Seven trial medians from the latest
local run:

| Workload | Forecast frames | Repeated-seek `state_at` | Linear-scan control | Control / `state_at` |
|---|---:|---:|---:|---:|
| Baumkuchen | 756 | 52.73 ns/query | 242.77 ns/query | 4.60x |
| Synthetic 10k | 10,001 | 74.22 ns/query | 2,737.70 ns/query | 36.89x |
| Synthetic 100k | 100,001 | 113.28 ns/query | 41,912.30 ns/query | 369.98x |

The measured 100k/10k `state_at` scaling ratio was **1.53x**, below the 3.5x
gate. Exact frame-identity checks passed for all query mixes. The production
benchmark passed; the deliberate linear mutant failed the 4x gate.

Retained forecast storage was estimated at **300,901 bytes** for Baumkuchen,
**4,655,369 bytes** for synthetic 10k, and **37,903,001 bytes** for synthetic
100k. The estimate sums `Vec` capacities, owned strings, and diagnostic index
capacities. It excludes allocator bookkeeping, stack, temporary construction
peaks, process overhead, and unrelated application memory; it is not peak RSS.
`state_at` returns a reference and allocates no per-query result storage.

These numbers are one local baseline, not a cross-machine budget. Re-run the
benchmark on target platforms before comparing absolute times. The synthetic
workload measures lookup scaling and does not model chart parsing, rendering,
or total application memory.
