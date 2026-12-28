# Testing VM test architecture, migration record and reproduction

Status: Phase 1 record for VM-TEST-01 and VM-TEST-14 (2026-12-27). The Testing VM is the
independent semantic reference. Production backends are never the expected-value source.
Semantics and expectations are defined in [REFERENCE_VM.md](REFERENCE_VM.md); evidence
classes are in `docs/vm-conformance-matrix.json`. Compatibility research records are kept in
the local TestingSuite workspace and are not part of this repository.

## 1. Audit of the existing infrastructure (VM-TEST-01)

| Component | Location | Role | Finding |
| --- | --- | --- | --- |
| RefVm oracle and literal tests | `tests/reference_vm_oracle.rs` (crate root) and `tests/reference_vm/oracle_*.rs` | Minimal spec-oriented reference VM, comparison helpers, differential and seeded tests | Split by VM-TEST-13 (section 7); previously one 3,533-line file; holds the oracle, the state comparison and most differential tests in one file |
| Reference modules | `tests/reference_vm/*.rs` (16 files as of 2026-12-28, `#[path]`-mounted by the oracle) | Hand-written literal expectations per family (time, random, streams, effects, curved, documented operations, findings, composition, write permissions, B6 cases) | Expectations are literals; the modules are scanned by the guard |
| Guard | `tests/reference_vm/guard.rs` | Fails if a scanned reference module uses a forbidden production helper or non-allowlisted path | Scanned set excludes the comparison modules by design |
| Execution adapters | `tests/reference_vm/backend_adapters.rs`, `tests/reference_vm/backend_runs.rs` | Run one graph through the interpreter, compiled graph and Sono-GCC; report outcome, block state and execution class | Reaches production only through `renderer::vm_test_entry` (`src/vm_test_entry.rs`, `#[doc(hidden)]`) |
| Finding registry | `tests/reference_vm/findings_dispositions.rs` | Executable cases for statically established B2 to B5 findings; interpreter known-discrepancy list | Interpreter known list is empty |
| Routing and inventory | `tests/vm_matrix_routing.rs`, `docs/vm-conformance-matrix.json`, `scripts/check_vm_matrix.py` | Source-read routes, Sono-GCC eligibility probe, consistency checks | Routes are source-read except the Sono-GCC probe |
| Direction guard | `scripts/check_reference_direction.py` | Flags tracked text that makes a production backend the semantic authority | Text check only |
| Generated report | `scripts/generate_vm_test_report.py` → `docs/VM_TEST_REPORT.md`, `docs/vm-test-report.json` | Per-operation, per-backend classification derived from the matrix and the registries | Added in this pass (VM-TEST-12) |
| WASM JIT parity runners | `web/scripts/watch-jit-parity-run.mjs` (parity module, 39 cases) and `web/scripts/watch-jit-findings-run.mjs` (findings module, 19 cases) | Node runners for the modules emitted by `emits_live_execution_parity_test_module` and `emits_findings_parity_test_module` in `web/crates/renderer-core/src/watch_wasm_jit.rs` | Both run in the CI fast-check job. The findings runner's known list fails on new or stale entries; the parity runner's list does not |
| Skip reporting | `tests/support/skip_report.rs` | Visible skip records for missing fixtures or capabilities | Used by the GUI and fixture tests |
| Benchmarks | `tests/bench_*.rs`, `tests/scoring_state_at_benchmark.rs` | `#[ignore]` release-only measurements | Not run by CI; no reusable benchmark module yet |

Duplication is deliberate where it protects independence: the reference modules carry their
own f32-boundary and `Mod` helpers rather than importing production ones (recorded per row in
the matrix, `testing_vm_expected_values_independent`). Shared helpers between reference
modules were not consolidated (VM-TEST-13 split the file only; see section 7).

Stale information corrected in this pass:
- `tests/reference_vm/backend_adapters.rs` listed the compiled graph and Sono-GCC as
  unreachable. Both are reached through `renderer::vm_test_entry`. The list now names only
  the WASM JIT.
- `web/scripts/watch-jit-parity-run.mjs` listed `mod_zero` as a known divergence although the
  case passes. The entry was removed; its expected value is unchanged.

## 2. Target architecture

Layers, from the reference outward. Each layer may depend only on the layers above it.

1. **Expectations (independent).** Literal tables in `tests/reference_vm/*.rs` and the
   oracle file. Sources: official wiki pages (accessed 2026-12-27) and recorded compatibility
   research. No value comes from `WatchVm`, the compiled graph, Sono-GCC, the JIT or `RefVm`
   output.
2. **Testing VM (`RefVm`).** Readable reference implementation in the oracle file. Strict
   independence: no `CompiledWatchGraph`, Sono-GCC, JIT, `Memory::entity_mem` or runtime numeric
   helpers.
3. **Adapters.** One function per backend returning `BackendRun { outcome, class, block }`.
   The class is `Direct`, `Fallback`, `Rejected` or `Unreachable`. Adapters never supply an
   expected value.
4. **Comparison tests.** Differential runs that compare outcome and block state against layer 1
   or 2. Known disagreements are listed, and a list entry that starts agreeing fails the test.
5. **Reporting.** Generated from the matrix and registries (`generate_vm_test_report.py`), with
   the classification labels defined in `docs/VM_TEST_REPORT.md`.

Experimental functions (91 registry entries) are outside the official report (VM-EX-06).

## 3. Migration decisions

- **Keep** the oracle file and the reference modules as the independent layer. No restructuring
  was performed in this pass, so no coverage was moved or dropped.
- **Adopt** `vm_test_entry` as the only production entry point for comparison tests. It is hidden
  from docs and has no production callers.
- **Keep** known-discrepancy lists as explicit, reviewed lists that fail on drift in both
  directions, rather than silently ignoring mismatches.
- **Generate** the report from rows. Aggregate counts are not hand-kept.
- **Split** the oracle file into the modules in section 7 (VM-TEST-13) as a pure move: test names,
  expectations, assertions and tolerances are unchanged. Helper consolidation was not done;
  duplication that protects independence stays.
- **Do not** add the WASM JIT to Rust tests. It lives in a separate crate; execution stays in the
  Node runner until a parity emitter is reachable without editing `web/crates` (see section 5).

## 4. Coverage changes in this pass

- Added `findings_compiled_graph_and_sono_gcc_agree_or_are_known`
  (`tests/reference_vm/backend_runs.rs`). It runs the Rust-reachable finding cases (B2, B3-F06
  easing endpoints, B4, B5; 104 cases) through the compiled graph and Sono-GCC against the same
  Testing VM literals: 208 runs, all agreeing in scalar outcome. The compiled graph executed 40
  runs directly and 64 through its fallback. Sono-GCC reported `fallback` for all 104 roots
  (VM-cut execution, not a native callback). Block state is not compared here.
- `findings_dispositions.rs`: `Case`, its fields, `cases()` and `within()` are `pub(super)` so
  the backend test can reuse the same expectations. No expectation changed.
- Report and runner cleanup as described in section 1.
- No production source was changed.

## 5. Limitations

- **WASM JIT finding cases** (B2-D1..D5, B4-DV1..5, B5-DV1..4) are executed by the findings
  runner. Their graphs are emitted by `emits_findings_parity_test_module`, and the expected values
  are checked against this registry by `findings_jit_manifest_matches_testing_vm`. The runner's
  existing roots cover several operations with different operands (for example
  `rem_large_quotient` is `1e8 rem 3`, not B2-D5). They are not substitutes for the finding cases.
  The sixteen JIT findings that disagreed with the Testing VM were corrected in Phase 2 item 1 (VM-DISP-03),
  and the findings runner's known list is now empty. The parity runner's known list is empty too. Two parity
  expectations changed with official evidence: `inc_pre_post` (IncrementPre returns the value before the
  increment, per the official function page) and `jumploop` (the last branch's value is returned, per the official
  JumpLoop page); both were C-convention or pre-fix observations.
- **Evidence.** 8 of 189 executed operations are `independent`; 181 are `partly-assumed`.
  Agreement with `WatchVm` is not independent evidence.
- **Modes (VM-TEST-09).** `tests/reference_vm/mode_contracts.rs` holds literal contracts for the
  activation matrix, official precedence, cache namespaces, compiler eligibility and FP64 storage;
  `mode_backends.rs` compares production `src/experimental_vm` with them. The Testing VM itself
  is Strict-only. It executes no Additive or FullExperimental instruction, and the registry has no
  Override or Legacy entries, so those precedence rules are not exercised.
- **Real-engine callbacks (VM-TEST-10).** Effect records (draw, play, spawn, debug) are compared
  in `tests/reference_vm/effects.rs`. Scoring and rendered-output tests are separate and not
  driven by Testing VM expectations.
- **Scalar outcome.** The finding-backend test compares the root value only. Block state, memory
  traces and break signals are not compared there.
- **Unresolved semantics** are not guessed: the 4004 write rule, reads of 4000-4006 at
  `updateSpawn`, the denied-write return value and the random seeding are recorded in the
  reference modules and in `REFERENCE_VM.md`.
- **CI.** CI runs `reference_vm_oracle`, `vm_matrix_routing`, `check_reference_direction.py`,
  `check_vm_matrix.py`, the report check, both WASM JIT parity runners and the manifest guard.
  It does not run the `#[ignore]` benchmarks.

## 6. Reproduction

Use a dedicated target directory so the oracle build does not share the main build cache.
Commands are run from the repository root.

```text
cargo test --locked --test reference_vm_oracle --target-dir target/ref-vm-oracle
cargo test --locked --test reference_vm_oracle --target-dir target/ref-vm-oracle findings_compiled_graph_and_sono_gcc -- --nocapture
cargo test --locked --test reference_vm_oracle --target-dir target/ref-vm-oracle mode_
cargo test --locked --test vm_matrix_routing --target-dir target/ref-vm-oracle
python scripts/check_vm_matrix.py
python scripts/check_vm_matrix.py --self-test
python scripts/check_reference_direction.py
python scripts/generate_vm_test_report.py
python scripts/generate_vm_test_report.py --check
cargo fmt --all -- --check
node web/scripts/watch-jit-parity-run.mjs --require
cargo test --locked --manifest-path web/Cargo.toml -p renderer-core --lib emits_findings_parity_test_module
node web/scripts/watch-jit-findings-run.mjs --require
cargo test --locked --test reference_vm_oracle --target-dir target/ref-vm-oracle findings_jit_manifest
```

The JIT runner needs `artifacts/native-export-cycle/browser-vm-profile/parity-test.wasm`. Rebuild
it with `cargo test -p renderer-core --lib emits_live_execution_parity_test_module` run from
`web/` (the `artifacts/` directory is ignored by Git). `--require` makes a missing module a
failure rather than a skip.

Failure triage: a `reference_vm_oracle` failure in a literal test means the Testing VM or its
expectation is wrong or the production output changed; check the source of the expectation
before changing anything. A `KNOWN` or `stale` message is a registry mismatch, not a test
fix. The report `--check` fails after any change to the matrix or the registries until the
generator is re-run.

## 7. Oracle module ownership (VM-TEST-13)

`tests/reference_vm_oracle.rs` is the crate root of the `reference_vm_oracle` test target. It holds
the module declarations, the re-exports the modules share, and the limit constants. The oracle
itself lives in the modules below, all mounted with `#[path]` and all scanned by
`tests/reference_vm/guard.rs`. The split was a pure move: the set of test function names (134) is
identical before and after, and every test passes.

| Module | Owns |
| --- | --- |
| `oracle_core.rs` | `RefStage`, the lifecycle block read and write policy, `RefEffect` and the `RefVm` interpreter. Expected values are never taken from production code. |
| `oracle_helpers.rs` | Easing and f32/`Mod` helpers, the graph builder, the seeded PRNG and error classification. Deliberately independent of production helpers. |
| `oracle_comparison.rs` | Complete-state comparison of `RefVm` with the `WatchVm` consistency subject, and its self-test. Production output is compared, never used as an expected value. |
| `oracle_unit.rs` | Section 1: official-spec expected-value unit tests, independent of `WatchVm`. |
| `oracle_differential.rs` | Section 2: production consistency tests (arithmetic, memory, shifted and pointed memory, control flow). |
| `oracle_randomized.rs` | Section 3: deterministic seeded randomized differential graphs. |
| `oracle_families.rs` | Section 4: Judge, Copy, streams, Ease*, stack round trips. |
| `oracle_lifecycle.rs` | Section 4 remainder: lifecycle and memory policy, effect order, malformed and cyclic graphs, break unwind, NaN, Inf and subnormal graphs. |
| `oracle_literals.rs` | Hand-written literal tables for arithmetic, unary and rounding operations. Read by `backend_runs.rs` and the matrix checks. |
| `oracle_matrix_probe.rs` | Executed `RefVm` probe of every official matrix row (`matrix_probe_refvm_execution_status_matches_matrix`). |

Ownership rules: a new reference test goes in the module for its family; a new file under
`tests/reference_vm/` must be listed in `guard.rs` (`SCANNED_MODULES`) or in `COMPARISON_MODULES`,
and the guard's classification test fails otherwise. Matrix source references
(`testing_vm_source_ref`) were re-pointed to the new locations. The `tests_mentioning` tallies in
`docs/vm-conformance-matrix.json` still name `tests/reference_vm_oracle.rs(N)` and were not
recounted per module; they are not checked by `scripts/check_vm_matrix.py`.
