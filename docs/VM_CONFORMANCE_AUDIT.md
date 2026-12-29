# VM Conformance Audit (Phase 1: Testing VM)

Status: Section 1–10 are the **original read-only audit** (no source, test, benchmark, cargo, or git writes). Section 11 records the **later Testing VM extension** (VM-1 plan packages P2–P5, partial). Owned artifacts: this file and `docs/vm-conformance-matrix.json`.

Spec target: **Sonolus 1.1.5** (owner correction). v1.1.4 is historical comparison only and does not define correctness.

> **Dated note (2026-12-28), superseded figures.** Current state, from `docs/vm-conformance-matrix.json` (`scripts/check_vm_matrix.py`: 191 official, 91 experimental, 0 findings): **189 official entries executed** by the Testing VM and **2 missing** (`BeatToStartingScaledTime`, `BeatToTimeScale`, code-only names not in the official set); evidence **8 `independent`, 181 `partly-assumed`**, 0 `production-derived`. `DrawCurved*` (6) and `AddLifeScheduled` are implemented in `tests/reference_vm/curved_and_scheduled.rs`. Paint and Print are not in the matrix (not Watch operations, per `docs/REFERENCE_VM.md`). The denied-write divergence is **resolved** (silent skip, §13.2). Earlier figures are historical and superseded: the counts and gap lists in §1–§4, §6 (items 1 and 8), §8 (last bullet), §9, §11–§13, §16 and §17, including the "9 missing" count, the "RefVm still returns an error" statements (§12.5, §12.6) and the denied-write items in §4, §6.1, §8 and §11. §9 file names for packages P4, P5, P7 and P9 were not used: the implemented files are `tests/reference_vm/streams_loops.rs`, `effects.rs` and `backend_runs.rs`; `backend_diff.rs`, `experimental.rs`, `loops.rs` and `streams.rs` do not exist. The current status is in `docs/REFERENCE_VM.md`.

Companion matrix: [`docs/vm-conformance-matrix.json`](vm-conformance-matrix.json) (191 official inventory entries + 91 experimental entries).

## 1. Scope and method

- Testing VM = `RefVm` in `tests/reference_vm_oracle.rs` (2,607 lines, 24 `#[test]` functions), documented in `docs/REFERENCE_VM.md`.
- Production paths inventoried: native interpreter `src/runtime.rs` (+ `src/runtime/*.rs`), compiled graph `src/runtime/compiled_graph.rs`, Sono-GCC `src/sono_gcc/*.rs`, browser Watch-to-WASM JIT `web/crates/renderer-core/src/watch_wasm_jit.rs`.
- Experimental VM: `src/experimental_vm/*.rs` (registry, dispatch, bulk, bezier, integer, linalg, scalar_math, memory, tests).
- Official inventory: `src/runtime/op_policy.rs::watch_operation_implementation` literal names (152) + the 36 generated `Ease*` names + three further names found only in code (`AddLifeScheduled`, `BeatToStartingScaledTime`, `BeatToTimeScale`) = **191**, which matches the "current 191-name inventory" cited in `docs/CONFORMANCE.md:47`. The three extra names are not in `op_policy`'s literal list and are not in `RefVm`.
- Matrix generation: a scratchpad script (`matrix.py`, not committed) searched for quoted names and match cases. Literal-match detection missed multi-line match arms and prefix dispatch (`name.starts_with`); those were corrected by hand and are flagged in the JSON (`native_note`). Treat per-line citations as approximate (±a few lines).
- No Sonolus wiki text is pinned in the repository. `docs/CONFORMANCE.md` and `docs/REFERENCE_VM.md` cite wiki URLs, but the wiki was **not fetched** in this audit. Per-instruction expected semantics are therefore marked `uncertain` unless the value is established by 1.1.5 compatibility research or by an explicit RefVm test rationale. This is a real limitation, not a verified result.

## 2. Inventory counts

### Official Watch instructions (target 1.1.5)

| Measure | Count |
| --- | ---: |
| Official inventory entries | 191 (152 literal + 36 `Ease*` + 3 code-only) |
| Native interpreter (literal or prefix dispatch) | 189 (missing: `BeatToStartingScaledTime`, `BeatToTimeScale`) |
| Native interpreter, `AddLifeScheduled` | present (`src/runtime.rs:917, 2603`) |
| WASM JIT host/bridge or literal arm present | 152 (absent: 39, see §5; includes literal-search misses and code-only names) |
| sono_gcc literal arm present | 126 |
| Compiled graph explicit mapping (`watch_op_from_name`) | 91 explicit; the rest fall to `WatchOp::Generic` (`compiled_graph.rs:223`) |
| Testing VM (`RefVm`) implemented | **160** at audit time; **182** after §11 |
| Testing VM missing | **31** at audit time; **9** after §11 |
| Official entries with no quoted-name test mention | 2 (`BeatToStartingScaledTime`, `BeatToTimeScale`) |

Counts are literal-search based and should be re-verified by a compiled/test run in Phase 2; they are not runtime evidence.

### Experimental instructions

- **91 confirmed** (`src/experimental_vm/registry.rs`, 91 unique quoted names; each has a dispatch arm in the experimental dispatch modules).
- Testing VM coverage: **0 / 91**.
- 48 of 91 have no quoted-name mention in `src/experimental_vm/tests.rs` (listed in the JSON, `coverage_gap`). Examples: `IsNaN`, `IsFinite`, `IsInfinite`, `SignBit`, `CopySign`, `Expm1`, `Log1p`, `Cbrt`, `RoundEven`, `Saturate`, `Smootherstep`, `Asinh`, `Acosh`, `Atanh`, `Factorial`, `Binomial`, `Vec3Normalize`, `Mat4Mul`, `QuatMul`, `QuatNormalize`, all `Reduce*`, `Bulk{Subtract,Multiply,Divide,Min,Max,Clamp,Lerp}`, `PrefixSum`, `ArrayReverse`.
- No experimental name collides with an official 1.1.5 name (checked against the `op_policy` literal set). Collision-freedom holds **by name only**; precedence in Additive mode still needs a runtime test.

## 3. Testing VM status by family

| Family | RefVm state | Notes |
| --- | --- | --- |
| Scalar arithmetic, comparisons, logic | implemented, differential | f32 boundary folds; `Mod` = `fmodf(fmodf(l,r)+r,r)` (matches 1.1.5 compatibility research) |
| Math (`Floor`…`Degree`) | implemented | `Round` = ties-away (`f64::round`); `Sign` = `signum` (see §6) |
| Control flow | implemented | `Break(count, value)` unwind; `Switch*`; `While`/`DoWhile` |
| Memory direct/shifted/pointed | implemented | denied writes are silent skips (resolved, §13.2) |
| Judgment | implemented | `Judge` arg order and boundary inclusion not verified against spec |
| Easing (36) | implemented via prefix match `ref_ease` | Bounce family not in official 36 and not in RefVm |
| Stack (14) | implemented | layout `fp=4094, sp=4095` from archived v1.1.4 stack layout; v1.1.5 only partly verified |
| Watch no-ops `StreamSet`, `ExportValue` | implemented | match v1.1.5 compatibility research (return 0.0, evaluate operands) |
| Debug / resource queries | implemented | empty resource sets only in default `WatchVm` |
| Draw / Play / PlayScheduled / Spawn | implemented as `RefEffect` recording | no differential against `WatchVm` (public API limits) |
| **Random, RandomInteger** | implemented after §11 (P2), sequence assumed | interval/bound evidence only; PRNG seed and mapping are assumptions |
| **TimeTo*, BeatTo*** (six of eight; code-only `BeatToStartingScaledTime`, `BeatToTimeScale` still **missing**) | implemented after §11 (P3) | explicit host maps; time-0 anchor and boundary convention assumed |
| **Stream{Has,GetValue,GetNextKey,GetPreviousKey}** | implemented after §11 (P4) | host-injected stream tables |
| **PlayLooped*, StopLooped*, JumpLoop** | implemented after §11 (P4/P5) | instance-id origin assumed |
| **DrawCurved\*** (6 variants) | implemented (`tests/reference_vm/curved_and_scheduled.rs`); geometry not evaluated | operands recorded in order |
| **Spawn/Move/DestroyParticleEffect** | implemented after §11 (P5) | instance-id origin assumed |
| **AddLifeScheduled** | implemented (`curved_and_scheduled.rs`), preprocess only | `time` meaning unresolved |
| Experimental 91 | **missing** | none in RefVm |

Note: a literal-match search initially reported `IncrementPostPointed`, `DecrementPrePointed` and `IncrementPreShifted` as missing; they are implemented in multi-line arms of `RefVm` and are corrected in the JSON.

## 4. Gaps ranked by risk

1. **Random / RandomInteger** (highest): PRNG determinism is a release-visible behaviour; RefVm has zero coverage while native, sono_gcc and WASM implement it. The 1.1.5 compatibility research (xorshift32, saturating conversion, `+Inf → i32::MIN`) is the only spec anchor.
2. **Denied-write semantics**: resolved 2026-12-28 (silent skip in RefVm, §13.2).
3. **Time/beat conversions** (`TimeTo*`, `BeatTo*`): 8 of 191 entries, no RefVm coverage, and two of them exist only in WASM JIT plus the host bridge.
4. **Stream operations** (`StreamHas`, `StreamGet*`): no RefVm coverage; semantics depend on stream tables.
5. **Looped audio and curved drawing**: effect-level recording missing in RefVm; geometry of `DrawCurved*` unverified.
6. **Stack layout**: the layout is v1.1.4-derived. v1.1.5 comparison covered 17 selected methods only.
7. **Easing Bounce family**: present in WASM JIT (`watch_wasm_jit.rs:521`, id 34) but not native, not RefVm, and not in the official 36 list. Parity gap or spec omission; unresolved.
8. **Experimental 91**: no Testing VM, 48 untested by name.

## 5. Coverage gaps by backend (summary)

- **Native only, no WASM literal found**: `Degree`, `Radian`, `Judge`, `JudgeSimple`, `StreamSet`, `ExportValue`, `SetAddPointed`, `SetDividePointed`, `SetModPointed`, `SetMultiplyPointed`, `SetPowerPointed`, `SetRemPointed`, `SetSubtractPointed`, `IncrementPrePointed`, `IncrementPostPointed`, `DecrementPrePointed`, `DecrementPostPointed`, `BeatToStartingBeat`, `DrawCurved*`, Stack family, `AddLifeScheduled`. Some are likely multi-line arms or handled by a different name in WASM; **verify before concluding** (the JSON marks `Degree`, `Radian`, `Judge`, `JudgeSimple` for verification).
- **sono_gcc absent**: `DrawCurved*`, `ExportValue`, `Judge`, `JudgeSimple`, `StreamSet`, `Random`, `RandomInteger`, Stack family, `Ease*` (prefix-dispatched; verify).
- **Compiled graph**: 91 explicit mappings; the remainder fall through `WatchOp::Generic` (`src/runtime/compiled_graph.rs:223`). Whether `Generic` re-enters the native interpreter for every name was not traced; treat as unverified.

## 6. Suspected semantic discrepancies (NOT confirmed)

1. **Denied `Set` write** (suspected, evidence-backed): v1.1.5 compatibility research (see CONFORMANCE) shows a denied write is a silent skip returning `value`. Production matches this (`src/runtime.rs:1317` comment: "the write is silently skipped"). RefVm `set_mem_checked` returns `Err` (`tests/reference_vm_oracle.rs:183-187`) and `ref_vm_lifecycle_write_denials_*` asserts the error path. **RefVm is outdated against 1.1.5.**
2. **`Sign(0.0)`** (suspected, unverified against spec): `value.signum()` returns `+1.0` for `+0.0` in Rust (native `src/runtime.rs:3007, 4216`; RefVm `tests/reference_vm_oracle.rs` `"Sign" => v.signum()`). A mathematically conventional `sign(0) = 0` is common, but the 1.1.5 wiki text was not fetched, so this may be correct. **Shared assumption, so agreement gives no evidence.**
3. **`Frac`** (suspected, unverified): RefVm and production use `v - trunc(v)`; `v - floor(v)` is the other common convention. Negative inputs differ. Spec text unknown.
4. **`Round` tie rule** (documented assumption): ties-away-from-zero. Spec unspecified.
5. **`Log`** (unverified): natural log assumed; base not pinned.
6. **Bounce easing** (suspected parity gap): WASM JIT accepts `EaseIn/Out/InOut/OutInBounce`; native and RefVm reject them. Whether Bounce is an official 1.1.5 name is unverified.
7. **`BeatToStartingScaledTime`, `BeatToTimeScale`, `AddLifeScheduled`** (suspected inventory gap): present in code but absent from the `op_policy` literal list. Either the inventory is incomplete, or these are non-official extensions. The "191 official" claim depends on them.
8. **`Mod` on signed zero and NaN**: formula matches 1.1.5 evidence; edge behaviour (signed zero result, NaN propagation) is not tested in RefVm beyond the special-float test.
9. **Easing outside [0,1]**: RefVm does not clamp; behaviour in the 1.1.5 client is unverified.
10. **Stack pointer/frame layout** (suspected v1.1.4-era assumption): fixed block 10000 slots 4094/4095 derived from the archived v1.1.4 stack layout. 1.1.5 is only partly verified.

## 7. Independence assessment

Evidence about how independent the Testing VM is from production:

- **Own implementation, not imported.** `RefVm` imports only `renderer::runtime::WatchVm` (for differential runs), `renderer::watch::EngineNode`, `serde_json`, and standard collections. It does not call `CompiledWatchGraph`, Sono-GCC, the WASM JIT, `Memory::entity_mem`, or internal helpers. The header and `docs/REFERENCE_VM.md` state this.
- **Duplicated numeric helpers, not shared.** `f32_boundary` and `math_mod_f32` are re-implemented in the test file. Their formulas match production, which is a convergence the audit cannot distinguish from a copied error.
- **Shared assumptions.** `Sign` via `signum`, `Round` via `f64::round`, `Frac` via `trunc`, and the `Judge` argument convention were chosen independently by both sides, with no spec text pinned. Agreement on these is **not evidence**.
- **Easing formulas.** `RefVm::ref_ease` and `src/runtime/easing.rs` both implement the standard Penner-style formulas. `easing.rs` also contains its own test-only `reference_*` functions (lines 142–300), which are production-adjacent, not independent. The "36 curves match independent reference vectors" test is therefore not independent of the production file.
- **Expected values.** Hand-written `ref_vm_*` tests hard-code values such as `Mod(-7,3)=2`, `Rem(-7,3)=-1`, `Set` return value, `Inc/Dec` pre/post. These were justified inline but not against a pinned spec. Differential tests (`differential_*`) compare RefVm to `WatchVm::execute` only, not to compiled, sono_gcc, or WASM.
- **Error-kind parity** is checked by substring classification of error messages on both sides (`classify_vm_error`), which is weak: both messages come from the same author's vocabulary.
- **Backend coverage.** `RefVm` is compared only to the native interpreter. Compiled, sono_gcc and WASM JIT are not compared to `RefVm` at all.
- **Verdict:** RefVm is independent in code structure but not in specification source or in shared numeric conventions. Its tests can detect implementation drift in production; they cannot establish 1.1.5 conformance on their own.

## 8. v1.1.4 → v1.1.5 findings (owner correction)

Source: compatibility research (detailed records are maintained in the local TestingSuite workspace and are not public). No runtime evidence (no Android device run; CONFORMANCE states this).

- **Engine data:** `EngineWatchData` gains `EntityMemoryLength=64`, `EntityDataLength=32`, `EntitySharedMemoryLength=32` in 1.1.5. Renderer defaults match; serializer and allocation behaviour unverified.
- **Semantic fixes adopted for 1.1.5 (commit `5d14c16`)**: `EntityInput` preprocess-only; `Set` denied write silent skip; `StreamSet` no-op returning 0.0; `ExportValue` no-op; `Mod` exact binary32 `fmodf` formula; `Random`/`RandomInteger` xorshift32 with saturating bound conversion (`+Inf → i32::MIN`). Production implements these; RefVm implements `StreamSet`, `ExportValue`, and `Mod`, but **not** `Random`/`RandomInteger`, and **still encodes the pre-1.1.5 denied-write behaviour**.
- **Not established as unchanged:** stack layout, block-range semantics, callback scheduling order, and audio, particle and render lifecycle behaviour.
- **Outdated v1.1.4 assumptions identified** (requiring update, not yet changed):
  - `tests/reference_vm_oracle.rs` denied-write behaviour (§6.1): resolved (§13.2).
  - `docs/REFERENCE_VM.md` header: "Target behavior: Sonolus 1.1.5", but the stack and denied-write sections reflect older behaviour.
  - `docs/CONFORMANCE.md` stack row: "follows the archived v1.1.4 stack layout".
  - Stack layout constants in `RefVm` (`STACK_*`) and the native stack path.
  - Optimisation passes: compiled or fused paths based on v1.1.4 behaviour are unverified against 1.1.5.
  - Experimental registry: no explicit collision test against official 1.1.5 names beyond the name check here.
- **Unverified for 1.1.5**: the full set of `Ease*` names (Bounce family), `BeatToStartingScaledTime`, `BeatToTimeScale`, `AddLifeScheduled`, and time/stream tables.

## 9. Plan to complete the Testing VM (proposed package split)

Each package is one independent worker. File ownership is exclusive per package; shared-file edits go through package P0 only.

- **P0 — Spec pin (no code)**: fetch wiki Watch function and block pages for every name in the matrix; store the pinned text under `docs/` as an authoritative spec snapshot (new file, owned by P0). Resolve §6.2–§6.7 against it. Owner: docs/spec only.
- **P1 — Denied-write and memory semantics**: update `RefVm` denied-write to silent skip per 1.1.5; add tests for `Set*`, `Inc/Dec*`, `Copy`, `Get` out-of-range. Files: `tests/reference_vm_oracle.rs` (memory section only), `docs/REFERENCE_VM.md`.
- **P2 — Random and PRNG**: implement `Random`, `RandomInteger` in `RefVm` from the 1.1.5 xorshift32 evidence; add seeded vectors derived from the compatibility research. Files: `tests/reference_vm_oracle.rs` (new `random` module or appended section), `docs/REFERENCE_VM.md`.
- **P3 — Time and beat conversions**: implement `TimeTo*`, `BeatTo*` with explicit BPM/timescale inputs; decide on `BeatToStartingScaledTime`, `BeatToTimeScale`, `AddLifeScheduled` after P0. Files: new `tests/reference_vm/time_beat.rs` (new file) plus registry lines in `reference_vm_oracle.rs`.
- **P4 — Streams and loops**: `StreamHas`, `StreamGet*`, `PlayLooped*`, `StopLooped*`, `JumpLoop`. Files: new `tests/reference_vm/streams.rs`, `tests/reference_vm/loops.rs`.
- **P5 — Curved draw and particle effects**: `DrawCurved*`, `Spawn/Move/DestroyParticleEffect`, `SpawnParticleEffect` as effect records. Files: new `tests/reference_vm/effects.rs`.
- **P6 — Numeric edge set**: NaN, ±Inf, signed zero for every math op; `Sign`, `Frac`, `Round`, `Log` resolved by P0; `Judge` boundaries. Files: `tests/reference_vm_oracle.rs` (new `numeric_edges` section), no production edits.
- **P7 — Cross-backend differential**: extend differential harness to compiled graph, sono_gcc, WASM JIT where runnable on host (native only; WASM requires `npm --prefix web run renderer:wasm`, out of Phase 1). Files: new `tests/reference_vm/backend_diff.rs`.
- **P8 — Independence hardening**: remove duplicated numeric helpers where a spec-pinned constant exists; remove production-adjacent `reference_*` from `src/runtime/easing.rs` tests only if owner approves (production file owned by P8 only). Files: `src/runtime/easing.rs` tests section (only with owner approval).
- **P9 — Experimental 91**: per-name RefVm-independent expectations for the 48 uncovered names; collision and precedence tests in Additive mode. Files: `src/experimental_vm/tests.rs` (owned by P9), new `tests/reference_vm/experimental.rs`.

Owner decisions required before implementation:

1. Approve use of the wiki pin (P0) as the authoritative spec snapshot.
2. Decide whether Bounce easings are official 1.1.5 instructions.
3. Decide whether `BeatToStartingScaledTime`, `BeatToTimeScale`, `AddLifeScheduled` are official.
4. Approve editing `src/runtime/easing.rs` tests (P8).

## 10. Limitations of this audit

- No cargo run: no test was executed; all results are static source reading and literal searches.
- No wiki fetch: expected semantics are not spec-verified.
- No runtime or client evidence: 1.1.5 findings are compatibility research.
- Literal search is approximate; the JSON records hand corrections.
- The audit did not trace the `WatchOp::Generic` fallback in `compiled_graph.rs`.

## 11. Testing VM extension log (VM-1 plan packages P2–P5, partial)

> Superseded in part by §12 (2026-12-27 evidence review). The inconsistencies listed below are resolved there; the test counts in this section are historical.

Status: **partial.** 22 of the 31 missing official instructions now have RefVm implementations and tests. The 9 remaining are listed below with reasons. No production file was changed. No new VM instruction was added. No owner decision was resolved. The P0 wiki pin was **not** performed in this step: expectations come from the pinned Engine Specs contracts already recorded under `artifacts/conformance/` (summarised in the cited JSON files), not from a fresh fetch.

**Test result:** `cargo test --test reference_vm_oracle` → **49 passed, 0 failed, 0 ignored** (24 pre-existing `#[test]` functions + 25 new). New modules are declared with `#[path]` from `tests/reference_vm_oracle.rs`: `tests/reference_vm/random.rs` (5 tests), `time_beat.rs` (7), `streams_loops.rs` (8), `effects.rs` (5).

**Implemented (22):**

| Plan package | Instructions | Module | Differential vs WatchVm |
| --- | --- | --- | --- |
| P2 | `Random`, `RandomInteger` | `random.rs` | property-only (shape, integrality, bound truncation); sequences not compared |
| P3 | `BeatToTime`, `BeatToStartingTime`, `BeatToBPM`, `BeatToStartingBeat`, `TimeToScaledTime`, `TimeToStartingScaledTime`, `TimeToStartingTime`, `TimeToTimeScale` | `time_beat.rs` | exact (after mapping fixture) |
| P4 | `StreamHas`, `StreamGetValue`, `StreamGetPreviousKey`, `StreamGetNextKey`, `JumpLoop` | `streams_loops.rs` | exact |
| P4/P5 | `PlayLooped`, `PlayLoopedScheduled`, `StopLooped`, `StopLoopedScheduled` | `effects.rs` | scheduled records and immediate instance order |
| P5 (partial) | `SpawnParticleEffect`, `MoveParticleEffect`, `DestroyParticleEffect` | `effects.rs` | spawn corner order, duration and loop fields |

**Still missing (9) and why:**

- `DrawCurvedB`, `DrawCurvedBT`, `DrawCurvedL`, `DrawCurvedLR`, `DrawCurvedR`, `DrawCurvedT`: the pinned contracts give geometry and arity ranges, but the operand layout is not in repository evidence (maintainer research record, not published). Pre-0.7.0 control-point behaviour is also unknown.
- `AddLifeScheduled`: code-only name (native interpreter; no `op_policy` literal; no WASM JIT). Official status unverified (owner decision 3).
- `BeatToStartingScaledTime`, `BeatToTimeScale`: code-only names (WASM JIT and host bridge only). Not an established official instruction (owner decision 3).

**Assumptions used (none is established by repository evidence; each is marked in the test file that uses it):**

- xorshift32 stepping with shifts (13, 17, 5); initial state `0x2545F491`; unit mapping `x / 2^32`; `Random(min,min)` consumes a generator step.
- Time 0 is anchored at the first BPM change; scaled time is anchored at 0 with scale 1 before the first time-scale change; a query exactly at a change boundary belongs to the new segment.
- Instance identifiers for looped audio and particle effects start at 1; tests compare them only by first-appearance order.
- `StreamGetValue` interpolation is linear. Stream tables are host-injected data, because `StreamSet` is a no-op in 1.1.5.
- `JumpLoop` stops on a Break signal the way the production interpreter does.

**Divergences found:** none. All 22 new differential comparisons agree with WatchVm, so no test is `#[ignore]`d. One mismatch appeared during development: `TimeToScaledTime(1.0)` differed (RefVm 1.0, WatchVm 0.5). It was a fixture error. The host keeps one scaled-time anchor per time-scale change, and the fixture had supplied only `(0, 0)`. The fixture was corrected, and the expectation was not changed.

**Evidence inconsistencies to resolve (not decided here):**

1. maintainer research record (not published) (checked 2026-12-06) describes a SplitMix64 generator as the current implementation. The current `src/runtime.rs` comment, `docs/CONFORMANCE.md` and this audit (§2–§8) describe xorshift32. The JSON is stale, or the code changed. RefVm follows the xorshift32 claim, and no sequence is compared.
2. `docs/CONFORMANCE.md` and §8 record "`+Inf -> i32::MIN`". This needed re-checking; until then RefVm treated non-finite `RandomInteger` bounds as unspecified.
3. `Draw`: the pinned Draw page (and the 1.1.2 release note) document optional `z2`–`z4`, but `RefVm` requires exactly 11 operands. This may be a stale RefVm arity. It is outside this step's scope and was not changed; it needs an owner or follow-up decision.
4. `docs/REFERENCE_VM.md` still describes the pre-1.1.5 denied-write behaviour and the old missing-instruction list. It is not among this step's owned files and was not edited.

**Owner decisions still open (§9):** 1 (wiki pin), 2 (Bounce easing), 3 (`BeatToStartingScaledTime`, `BeatToTimeScale`, `AddLifeScheduled`) and 4 (`easing.rs` tests). Decision 3 gates the three code-only names above.

## Addendum: owner amendment 2026-12-27: VM modification scope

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
  targeted fixes for a demonstrated missing feature, incorrect behavior,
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

## 12. Evidence review and separated counts (2026-12-27)

Scope: the 22 newest Testing VM instructions (Random, RandomInteger, time/beat, streams, JumpLoop, loop audio, particle effects), the four open inconsistencies in §11, and the owner's Testing VM authorization (addendum above). Owned files: `tests/reference_vm_oracle.rs`, `tests/reference_vm/**`, this file, `docs/vm-conformance-matrix.json`, `docs/REFERENCE_VM.md`. No production file was changed.

### 12.1 Counts (implementation and conformance kept separate)

| Measure | Count |
| --- | ---: |
| Official inventory entries | 191 |
| **Implementation:** Testing VM implements (official) | **182** |
| **Implementation:** Testing VM missing (official) | **9** (`DrawCurvedB`, `DrawCurvedBT`, `DrawCurvedL`, `DrawCurvedLR`, `DrawCurvedR`, `DrawCurvedT`, `AddLifeScheduled`, `BeatToStartingScaledTime`, `BeatToTimeScale`) |
| **Conformance:** `independent` evidence | **26** of 182 implemented (14% of the 191 inventory) at §12; **8** after §15 |
| **Conformance:** `partly-assumed` | **152** of 182 implemented at §12; **174** after §15 |
| **Conformance:** `production-derived` | **4** of 182 implemented (`Sign`, `Frac`, `Judge`, `JudgeSimple`) at §12; **0** after §13 and §15 |
| Experimental (91): Testing VM coverage | 0 |

The `evidence` field, its sources and its assumptions are in `docs/vm-conformance-matrix.json` (`evidence`, `evidence_sources`, `evidence_assumptions`, `evidence_note`). Legend: `independent` = fixed by an official contract, 1.1.5 compatibility research or unambiguous mathematics, with no production-derived convention; `partly-assumed` = some behaviour is evidenced and a convention, boundary, seed, origin or edge case is assumed; `production-derived` = taken from production behaviour or a convention shared with production. Agreement with `WatchVm` is not conformance evidence for the last two classes. The 152 `partly-assumed` count is coarse: a few entries have only a family-level source, and they are not individually re-audited here.

The newest 22 are all `partly-assumed`; none is `independent`.

### 12.2 Owner-listed suspect items, checked against sources

Evidence source for 1.1.5 was compatibility research (maintainer research record, not published). Only high-level observations are recorded here.

- **xorshift32 constants (13, 17, 5):** consistent with the established three-step shift-xor on a 32-bit state; the seed remains unestablished.
- **Seed `0x2545F491`: not established, and removed as evidence.** The random-state initialisation seeds each state from the engine random source scaled by 2^32. So 1.1.5 has no fixed seed in the repository evidence. RefVm keeps the constant as `random::TEST_FIXTURE_STATE`, which is a fixture only. Consequence: no official sequence can be asserted from repository evidence.
- **Unit mapping:** RefVm used `x / 2^32`. 1.1.5 `Random` uses the float mantissa construction (`0x3F800000` OR a field, minus `1.0`), then `span * u + min` in Single precision. RefVm was changed to this (2026-12-27).
- **`RandomInteger` mapping:** `span = max - min` (32-bit), multiply-high offset plus `min`, with no empty-range check. RefVm was changed to this (previously `floor(u * span)` with a rejection of empty ranges). A 31-bit mask first recorded here was later withdrawn.
- **Time origin:** The time-origin initialisation accumulates segment times in double precision with the constant 60.0. The initial accumulator is not established, so the origin at the first change is `partly-assumed`.
- **Time-scale defaults:** The time-scale not-found path returns start 0, scale 1.0 and scaled start 0. The BPM not-found path returns a zero-filled change. RefVm now uses these defaults for the not-found cases (previously errors). Boundary predicates are only partly established.
- **Boundary handling:** a beat or time exactly on a change belongs to the new segment in RefVm. The FCMP predicate is partly established, so this is `partly-assumed`.
- **Instance identifiers:** official pages say "unique" and, for `SpawnParticleEffect`, "numeric handle origin is unspecified". RefVm starts at 1; that is an assumption and a production-derived habit. Not established.
- **Interpolation:** the official `StreamGetValue` page says "interpolated value between two keys". Compatibility research on Sonolus 1.1.4 shows linear interpolation for interior keys. The 1.1.5 key and value helpers are plain loads, and the search helper is not established. Linear is `partly-assumed` for 1.1.5.

### 12.3 Owner-listed inconsistencies: resolutions

1. **`+Inf` bound result.** Resolved: `+Inf` gives `i32::MIN` (a special case, not ordinary saturation). RefVm now returns `i32::MIN` for `+Inf`, saturates `-Inf` to `i32::MIN`, and rejects NaN (not fully established). **Divergence:** production rejects non-finite `RandomInteger` bounds (`src/runtime.rs` `random_integer_bound`). Not changed here.
2. **`Draw` optional z2–z4 arity.** Resolved: the 1.1.5 `Draw` definition carries operand counts 11 and 14, and the official Draw page documents optional z2–z4. RefVm accepts 11 or 14 (`z2..z4` map to TL, TR, BR). Counts 12 and 13 fail closed (unspecified). Production already accepts 11 or 14 (`src/runtime.rs` Draw match). Absent z2–z4 reuse z1 in both (production policy; the official text does not state it).
3. **Stale research record (not published).** Resolved as stale. It was checked on 2026-12-06 and records SplitMix64, a default seed `0x6a09e667f3bcc909` and "approximate" status. Current production (`src/runtime.rs` `next_unity_random_u32`) and CONFORMANCE both use xorshift32 with the 1.1.5 mappings. That artifact is outside this step's owned files and was **not edited**. Recommended: its owner should publish a refreshed artifact that records the 1.1.5 xorshift32 and mantissa evidence and the seeding finding above.
4. **Stale `docs/REFERENCE_VM.md`.** Updated: inventory, evidence classes, Random/time/stream/loop/effect status, Draw arity, and the open denied-write divergence.

### 12.4 Testing VM changes (classification per addendum §4)

| Class | Change | Files | Regression coverage |
| --- | --- | --- | --- |
| Testing VM correctness | `Random`: mantissa unit mapping (1.1.5 `Random`); fixture seed renamed `TEST_FIXTURE_STATE` | `tests/reference_vm/random.rs`, `tests/reference_vm_oracle.rs` | `ref_random_mapping_matches_established_1_1_5_behaviour`, interval tests |
| Testing VM correctness | `RandomInteger`: multiply-high offset with 31-bit mask, wrapping span (no empty-range error), Single result (Single conversion), `+Inf` select, NaN rejected | `tests/reference_vm/random.rs` | `ref_random_integer_infinite_bounds_follow_established_behaviour`, `ref_random_integer_empty_ranges_wrap_and_nan_is_rejected` |
| Testing VM correctness | `Draw`: accept 11 or 14 operands; per-corner z depths | `tests/reference_vm_oracle.rs` | `ref_vm_draw_optional_z_arity_and_corner_depths` |
| Testing VM correctness | Time/beat not-found defaults (`BeatToBPM`, `BeatToStartingBeat` → 0.0; `TimeTo*` → scale 1.0, anchor 0) | `tests/reference_vm/time_beat.rs` | `ref_beat_to_bpm_and_starting_anchors`, `ref_time_to_time_scale_and_starting_values` |
| Shared infrastructure | Matrix evidence fields; this section; `REFERENCE_VM.md` | docs | n/a |

Production: **not changed**. Differential tests were kept, but their agreement is labelled as production-derived where the expectation is a shared convention (for example the time-map fixture in `time_beat.rs`).

### 12.5 Divergences from production (reported, not changed)

- `RandomInteger` non-finite bounds: production rejects; RefVm (1.1.5 established select) returns `i32::MIN` for `+Inf`.
- `RandomInteger` mask: production has no `0x7FFFFFFF` mask (RefVm has it, from compatibility research). Affects spans of 2^31 or more only.
- `Random`: production clamps the result to `[min, max]`; the established 1.1.5 path shows no clamp (rounding only).
- `RandomInteger` empty ranges: production wraps like RefVm now does.
- Time/beat not-found: RefVm now follows the 1.1.5 default paths. Production behaviour for `TimeToTimeScale`, `BeatToBPM` before the first change was not re-checked in this step.
- Denied `Set` writes: production and RefVm both silently skip (RefVm corrected in the 2026-12-27 review; §13.2).
- Later owner decision (2026-12-28): never-writable blocks with no stage follow production in RefVm (not independent verification). On 2026-12-29 production `BeatToBPM` and `BeatToStartingBeat` were corrected to RefVm's 0.0 before the first change.

### 12.6 Still open

- `DrawCurved*` (6), `AddLifeScheduled`, `BeatToStartingScaledTime`, `BeatToTimeScale`: unchanged; owner decision 3 and a `DrawCurved*` operand source are still needed.
- Denied-write RefVm update (§6.1, §8): done (§13.2). The 1.1.5 `Set` static re-check is still open.
- Confirmation of the `Random` mantissa mapping by observed runtime behaviour.
- P0 wiki pin (owner decision 1) and Bounce easing (decision 2) are unchanged.
- Random sequences are not comparable with any official client; only shape and mapping are testable.
- Test status: see the run recorded in §12.7.

## 13. Low-level settlement and production corrections (2026-12-27)

Scope: the RandomInteger mask, Random clamp and bound conversion, the denied `Set` write, `Sign`, `Frac`, `Judge` and `JudgeSimple`. Evidence: compatibility research (maintainer research record, not published). Only behaviour is recorded here.

### 13.1 Settled by compatibility research

| Item | Low-level 1.1.5 evidence | Resolution |
| --- | --- | --- |
| `RandomInteger` mask | No mask applies | No mask. RefVm was changed; production already matched. |
| `RandomInteger` xorshift triple | Shift-xor steps of 13, 17 and 5 for both functions | Triple (13, 17, 5) is independent. The seed remains unestablished. |
| Sample word | Both functions use the state loaded before the step. | RefVm used the post-step word; fixed to pre-step. Production already did this. |
| `Random` unit and mapping | a 23-bit field inserted into `0x3F800000`, then `(max-min)*u + min` in Single, no clamp | Mapping confirmed. The production clamp is a no-op for Single bounds (proved: a rounded sum cannot exceed a Single maximum; 300,000 samples showed no overshoot). Left unchanged. |
| `RandomInteger` bounds | Saturating conversion per bound; +Inf gives int32 minimum; NaN -> 0 | Production already matches (no rejection). The old claim that production rejects these bounds was wrong. RefVm now also gives NaN -> 0. |
| Denied `Set` | The write is skipped and the value is returned | Silent skip. RefVm fixed; production already matched. |
| `Sign` | Sign interpretation: compare with 0, select 1/0 and -1/0, then subtract = (x>0) - (x<0) | Zero (either sign) and NaN give 0. Production was `signum` (+-0 -> +-1, NaN -> NaN): **production correctness fix**. |
| `Frac` | Frac interpretation: floor, then subtract: x - floor(x) | Production was `x - trunc(x)`: **production correctness fix**. Frac(-3.75) = 0.25. |
| `JudgeSimple` | argument order preserved; d = source - target in Single; tiers are inclusive `-max <= d <= max`; miss = 0; NaN = 0 | Matches production and RefVm, with one gap: the difference and operands were not rounded to Single. **Production correctness fix** (rounding, standard mode only): with source 1+2^-23 and target 2^-24, the Single difference is 1.0. |
| `Judge` (8 operands) | Compatibility research (an earlier reading was wrong). Single `source - target`; inclusive windows 1, 2, 3 in that order; 0 otherwise, including NaN. | Independent (resolved 2026-12-27). Production and RefVm already match. |

### 13.2 Changes by class

| Class | Change | Backends | Regression coverage |
| --- | --- | --- | --- |
| Production correctness (shared) | `Sign`: (x>0)-(x<0) | interpreter (`src/runtime.rs`), compiled graph (`src/runtime.rs` `WatchOp::Sign`), Sono-GCC (`src/sono_gcc/codegen.rs`), Watch-to-WASM JIT (`web/crates/renderer-core/src/watch_wasm_jit.rs` `emit_sign`) | `src/runtime/tests/math_ops.rs` `sign_zero_and_nan_yield_zero_per_sonolus_1_1_5`; differential parity suites; WASM parity node list |
| Production correctness (shared) | `Frac`: x - floor(x) | interpreter, compiled graph, Sono-GCC, WASM JIT (`f32.floor`) | `src/runtime/tests/math_ops.rs` `frac_returns_fractional_parts_for_positive_and_negative_finite_values` |
| Production correctness | `Judge`/`JudgeSimple`: Single rounding of operands and difference (standard mode; fp64 experimental memory unchanged) | interpreter only (Judge is not compiled, JIT or Sono-GCC) | `judge_simple_rounds_operands_and_difference_to_single`, `judge_rounds_operands_and_difference_to_single` |
| Testing VM correctness | denied `Set`/counter writes are silent skips | `tests/reference_vm_oracle.rs` | `ref_vm_lifecycle_denied_writes_are_silent_skips_per_1_1_5` |
| Testing VM correctness | `RandomInteger`: no mask; NaN -> 0; pre-step sample; `Random` pre-step sample | `tests/reference_vm/random.rs` | `ref_random_mapping_matches_established_1_1_5_behaviour`, `ref_random_integer_large_span_keeps_bit_31_of_the_offset`, `ref_random_integer_empty_ranges_wrap_and_nan_is_zero` |
| Testing VM correctness | `Sign`, `Frac`, `Judge` operand rounding | `tests/reference_vm_oracle.rs` | existing `differential_nan_inf_signed_zero_graphs` and Judge tests |
| Shared (docs) | matrix evidence classes, REFERENCE_VM.md, this section | docs | n/a |

### 13.3 Counts after this step

Implemented official entries (182): **independent 30** (was 26; added `Sign`, `Frac`, `JudgeSimple`, `Judge`), **partly-assumed 152** (unchanged), **production-derived 0** (was 4). **Superseded by §15:** independent 8, partly-assumed 174, production-derived 0. The matrix `evidence_counts_official_implemented` field matches. Sections 12.1 and 12.2 describe the earlier state.

### 13.4 Still open

- `Judge` (8-operand): resolved 2026-12-27, see §13.1. Source-first stack order remains the interpreter convention.
- Seeds and per-context state selection (unchanged).
- `Random` clamp: kept (no observable effect for Single bounds). Non-Single literal bounds could differ before storage. Not demonstrated.
- Non-Single literal operands are not rounded at argument load in general (a shared convention; no change here).

### 12.7 Verification

`cargo test --test reference_vm_oracle --target-dir target/ref-vm-oracle`: **52 passed, 0 failed, 0 ignored** (49 before this review, plus `ref_vm_draw_optional_z_arity_and_corner_depths`, `ref_random_mapping_matches_established_1_1_5_behaviour` and `ref_random_integer_infinite_bounds_follow_established_behaviour`; the empty-range test was rewritten as `ref_random_integer_empty_ranges_wrap_and_nan_is_rejected`). Run on the final sources. The library build was briefly broken by another worker's in-progress `src/config_profiles.rs` edit; this run was after that was fixed. Not run: any production or WASM test (out of scope).

## 14. Evidence provenance (2026-12-27)

Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository. The evidence behind sections 12 and 13 was re-checked against the official 1.1.5 release. This does not change any evidence class and does not cover client runtime behaviour.

## 15. Independence audit of the 30 entries previously marked independent (2026-12-27)

Scope: the 30 official entries that were marked independent before this audit. Method: the test expectations were reviewed against the available compatibility research. Supporting evidence is held privately and is not reproduced here.

### 15.1 What "independent" now requires

An entry is `independent` only when all three hold:

1. **Official source.** The semantic is fixed by a citable official source. No official documentation is pinned in the repository for these operations, so the source is compatibility research from the 1.1.5 client, recorded in the restricted research record.
2. **Literal expectation.** The test expectation is a value written by hand from item 1. It is not computed by the Testing VM, not by the production runtime, not by a copy of production's helpers, and not by a convention that production shared before the 2026-12-27 corrections.
3. **Edge cases.** Each edge case claimed is literal-tested or listed as a limitation.

Not counted as evidence: pure mathematical results (they do not establish client behaviour), Testing VM and production agreement, expectations changed in production and the Testing VM together, and observed official-client runtime behaviour (none is recorded in the repository for any of the 30).

`partly-assumed` means static or documentation evidence exists, but an expectation is differential-only, or a convention (library build, return value, variadic fold) is not established. `production-derived` means the expectation comes from production behaviour; none remains after this audit.

### 15.2 Result

- **Independent: 8** (was 30): `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr` (literal tables; the 0/1 result convention and NaN behaviour match the compatibility research), `Judge`, `JudgeSimple` (literal window tables; window order, inclusive bounds and NaN behaviour match).
- **Partly-assumed: 22**: differential-only entries with compatibility research (`Abs`, `Add`, `Subtract`, `Multiply`, `Negate`, `Not`, `Floor`, `Ceil`, `Trunc`); `Frac` and `Sign`, whose expectations were previously shared with production and were corrected on 2026-12-27 (now matched to compatibility research, still differential-only); the nine trigonometric and hyperbolic functions, which use the device math library in double precision (its build is not pinned); and `StreamSet` and `ExportValue` (return value; see 15.4).
- **Production-derived: 0.**
- Matrix counts: independent 8, partly-assumed 174, production-derived 0 (implemented total 182).

### 15.3 Behaviour established from compatibility research

- Operands are taken last-pushed first. Argument order therefore follows the order of the argument list.
- Binary arithmetic is single precision. Unary operations, `Floor`, `Ceil`, `Frac`, `Trunc` and `Sign` follow the conventions recorded in the matrix; `Sign` gives 0 for zero and NaN.
- Comparisons give 1 or 0, and NaN gives 0 for all ordering forms; `NotEqual` gives 1 for NaN.
- `Judge` and `JudgeSimple` use single-precision differences, inclusive windows in precedence order, and 0 for a miss or NaN.
- `StreamSet` and `ExportValue` evaluate their operands and produce no effect in 1.1.5.

### 15.4 Production discrepancies (reported, not changed)

- No confirmed value discrepancy in the 30 operations for the interpreter.
- `StreamSet` and `ExportValue`: the compiled form pushes 0 after the operation, so the 0 return is consistent with the compatibility research. Closed as no divergence.
- Trigonometric results may differ in the last bit from the device math library; not measured.

### 15.5 Not established

- Zero-argument behaviour of the variadic operations.
- Literal coverage of NaN and infinite inputs for the comparisons, and of signed zero for `Floor`, `Ceil` and `Trunc`.
- Subnormal behaviour of the official runtime.
- The math library build used by the official client.
- Official-client runtime behaviour for any of the 30 (none recorded).

### 16. Progress (VM compatibility investigation)

Batches: B0 inventory; B1 the 30 entries; B2 scalar and math; B3 easing; B4 memory and Set-family operations; B5 control flow and stack; B6 random, judge, time, beat, timescale and streams; B7 draw, particle, audio, spawn, debug and export; B8 the remaining operations.

| Batch | Done | Total | Status |
| --- | --- | --- | --- |
| B0 inventory | closed | 192 inventory names; 191 matrix entries | Proposed authoritative set: 191 operations (enum minus `Constant`, minus `BeatToStartingScaledTime` and `BeatToTimeScale`, plus `Paint` and `Print`). Pending review. |
| B1 the 30 | 30 | 30 | Classified in section 15. Per-backend comparison partly done (interpreter checked; compiled graph, Sono-GCC and WASM JIT pending). |
| B2 scalar and math | 0 | remaining | Not started. |
| B3-B8 | 0 | remaining | Not started. |

Open items: per-backend comparison for B1 and B2; zero-argument behaviour of the variadic operations (proposed: production should match the client decision, to be reviewed); Set-family per-variant analysis (B4).

## 16. Reviewed Testing VM baseline (2026-12-27)

A read-only audit, reviewed by the orchestrator. Implementation coverage and
independently established correctness are separate measures.

**Coverage (2026-12-28 status; the 2026-12-27 figures below it are historical).** The Testing VM
executes 189 of the 191 matrix entries. Missing: `BeatToStartingScaledTime` and `BeatToTimeScale`,
which are code-only project extras and not established as official. The six `DrawCurved*` operations
and `AddLifeScheduled` are implemented. `Paint` and `Print` are not Watch operations and are not in the
matrix. The 2026-12-27 list in this paragraph is kept as history only.

**Evidence (2026-12-28 matrix).** 8 entries are classed `independent` and 181 `partly-assumed`, 0 `production-derived`.

- `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr`: mathematical
  definition with hand-written literal tables.
- `Judge`, `JudgeSimple`: re-reviewed against compatibility research on
  2026-12-27 and supported (argument order, Single difference, inclusive
  windows, NaN gives 0). Compile-side operand order is not established. The
  production tests listed among their matrix sources are not independent and
  are to be removed from that list.
- The matrix has no `production-derived` entry although some behaviour is a
  production or unspecified policy (absent `Draw` depths, reversed `Random`
  bounds, fractional `JumpLoop` selectors). Reclassification is open work.
- No entry becomes verified because implementations agree.

**Unsettled semantics** (do not treat as established): beat and time queries
before the first change; stack pointer and `StackSet` return values; `Break`
across loops; `And` and `Or` results; `JumpLoop` selectors; denied-write block
table; draw, audio and particle sentinel ids; `Min`, `Max`, `Clamp` and `Rem`
on exceptional inputs; `Round` ties; stack layout (v1.1.4-derived); random seed
and instance identifiers; easing values (no official check); last bits of the
transcendental functions.

**Stale matrix notes to correct:** literal tables now exist for `Add` to `Trunc`;
easing expectations exist as formulas; several line references have moved.

**WASM JIT (2026-12-28 run, superseding the 30/9 count).** `web/scripts/watch-jit-parity-run.mjs`, run against the module emitted by `cargo +1.99.0 test -p renderer-core --lib emits_live_execution_parity_test_module` (from `web/`): **39 of 39 cases pass, 0 known divergences, 0 failures**, with `KNOWN_DIVERGENCES` empty and the expectations unchanged. The earlier "30 of 39, 9 differ" was the 2026-12-27 run, before the JIT corrections; it is historical. The 39 cases agreeing with the Testing VM's documented values is not independent evidence for the `partly-assumed` rows. The 2026-12-28 run was not compared with `VM_TEST_REPORT.md` beyond its "0 known divergences" line.
 A difference is not a confirmed defect where the
Testing VM behaviour is itself unsettled.

## 17. Per-implementation comparison baseline (2026-12-27)

Compiled from existing research records; the orchestrator re-ran the matrix
validator (191 rows) but did not re-derive individual rows. The per-operation
matrix is kept in the local TestingSuite workspace. The official inventory was
reconciled for this list; categories overlap only where stated.

Correction (same day): the suspected difference in writes to read-only blocks
without a lifecycle stage is **not** protected behaviour. The affected entries
are `partly-assumed`; it is under investigation and unchanged.

Second correction: **do not use the compilation coverage figures below for
Sono-GCC or the WASM JIT.** The reconciled `vm-conformance-matrix.json` records
80 of 191 names eligible for Sono-GCC by its static classifier (not 44 direct or
partial), and for the JIT 76 direct, 76 host-bridge and 39 absent by source
reading. The two records define the classes differently and neither executed
native Sono-GCC or JIT code; they are to be reconciled in Phase 1. Testing VM
coverage agrees: 182 executed, 9 missing.

### Per-implementation verdicts (instruction level; denominator = 191 official operations)

| Category | Testing VM | Watch interpreter | Compiled graph | Sono-GCC | Watch-to-WASM JIT | Browser WASM runtime |
|---|---|---|---|---|---|---|
| Verified agreement with native | 6 (3.1%) | 6 (3.1%) | 0 (0.0%) | 0 (0.0%) | 0 (0.0%) | 0 (0.0%) |
| Confirmed semantic divergence from native | 0 (0.0%) | 0 (0.0%) | 0 (0.0%) | 0 (0.0%) | 4 (2.1%) | 0 (0.0%) |
| Divergence from official documentation (overlaps other rows; counted by flag) | 6 (3.1%) | 6 (3.1%) | 0 (0.0%) | 0 (0.0%) | 22 (11.5%) | 6 (3.1%) |
| Agreement with documentation, unverified against native | 37 (19.4%) | 36 (18.8%) | 41 (21.5%) | 6 (3.1%) | 13 (6.8%) | 36 (18.8%) |
| Suspected divergence requiring investigation | 49 (25.7%) | 23 (12.0%) | 1 (0.5%) | 0 (0.0%) | 36 (18.8%) | 23 (12.0%) |
| Implemented but insufficiently verified | 90 (47.1%) | 124 (64.9%) | 49 (25.7%) | 38 (19.9%) | 29 (15.2%) | 130 (68.1%) |
| Intentional fallback (not direct coverage) | 0 (0.0%) | 0 (0.0%) | 97 (50.8%) | 122 (63.9%) | 106 (55.5%) | 0 (0.0%) |
| Unsupported, rejected or missing | 7 (3.7%) | 0 (0.0%) | 1 (0.5%) | 23 (12.0%) | 1 (0.5%) | 0 (0.0%) |
| Not applicable to Watch mode | 2 (1.0%) | 2 (1.0%) | 2 (1.0%) | 2 (1.0%) | 2 (1.0%) | 2 (1.0%) |

Shares over the applicable denominator (189) for the non-N/A categories:

| Category | Testing VM | Watch interpreter | Compiled graph | Sono-GCC | Watch-to-WASM JIT | Browser WASM runtime |
|---|---|---|---|---|---|---|
| Verified agreement with native | 3.2% | 3.2% | 0.0% | 0.0% | 0.0% | 0.0% |
| Confirmed semantic divergence from native | 0.0% | 0.0% | 0.0% | 0.0% | 2.1% | 0.0% |
| Divergence from official documentation (overlaps other rows; counted by flag) | 3.2% | 3.2% | 0.0% | 0.0% | 11.6% | 3.2% |
| Agreement with documentation, unverified against native | 19.6% | 19.0% | 21.7% | 3.2% | 6.9% | 19.0% |
| Suspected divergence requiring investigation | 25.9% | 12.2% | 0.5% | 0.0% | 19.0% | 12.2% |
| Implemented but insufficiently verified | 47.6% | 65.6% | 25.9% | 20.1% | 15.3% | 68.8% |
| Intentional fallback (not direct coverage) | 0.0% | 0.0% | 51.3% | 64.6% | 56.1% | 0.0% |
| Unsupported, rejected or missing | 3.7% | 0.0% | 0.5% | 12.2% | 0.5% | 0.0% |

Direct or partial execution (fallback never counted):

| Implementation | Direct or partial | Share of 191 |
|---|---|---|
| Testing VM | 182 | 95.3% |
| Watch interpreter | 189 | 99.0% |
| Compiled graph | 91 | 47.6% |
| Sono-GCC | 44 | 23.0% |
| Watch-to-WASM JIT | 82 | 42.9% |
| Browser WASM runtime | 189 | 99.0% |

'Verified agreement' means agreement with an independently written expectation that follows compatibility research, with an executed check. No runtime observation of the official client is recorded for any operation, so no entry is runtime-verified.

## 18. Finding dispositions (VM-DISP-01, 2026-12-27)

Compiled from existing compatibility research records; findings were not
re-reproduced. A valid register means its files, test names and commits exist,
not that each disposition is re-verified. The register stays in the local
TestingSuite workspace. An operation can appear under several dispositions,
because it can have several findings. The JIT parity cases marked as known
divergences do not fail a run and are not regression tests.

Total findings: 97

### By disposition

| Disposition | Count |
| --- | ---: |
| accepted-limitation | 0 |
| confirmed-open | 34 |
| fixed | 7 |
| not-applicable | 3 |
| refuted | 3 |
| unresolved | 50 |

### By kind

| Kind | Count |
| --- | ---: |
| coverage-gap | 8 |
| discrepancy | 33 |
| missing-implementation | 2 |
| open-semantic-question | 38 |
| suspected-defect | 12 |
| unverified-fallback | 4 |

### By target phase

| Phase | Count |
| --- | ---: |
| Phase 1 | 63 |
| Phase 2 | 27 |
| Phase 3 | 6 |
| Phase 4 | 1 |

### By batch

| Batch | Findings | With executed verification |
| --- | ---: | ---: |
| B1 | 6 | 0 |
| B2 | 11 | 6 |
| B3 | 6 | 0 |
| B4 | 13 | 0 |
| B5 | 18 | 0 |
| B6 | 13 | 0 |
| B7 | 12 | 0 |
| B8 | 5 | 0 |
| OTHER | 13 | 0 |

### Operations by disposition

- **confirmed-open**: AddLifeScheduled, And, Arctan2, BeatToBPM, BeatToStartingBeat, BeatToTime, Clamp, Copy, Cosh, DecrementPost, DecrementPostShifted, DecrementPre, DecrementPreShifted, Degree, Divide, DrawCurved*, DrawCurvedB, DrawCurvedBT, DrawCurvedL, DrawCurvedLR, DrawCurvedR, DrawCurvedT, Ease* (36 operations), Ease* (36 operations; compiled only for EaseInQuad, EaseOutQuad, EaseInOutQuad, EaseOutInQuad, EaseInCubic, EaseOutCubic, EaseInOutCubic, EaseOutInCubic), ExportValue, Frac, GetShifted, Host-bridged operations, IncrementPost, IncrementPostShifted, IncrementPre, IncrementPreShifted, Judge, JudgeSimple, JumpLoop, Lerp, LerpClamped, Max, Min, Mod, Or, Paint, Print, Radian, Random, RandomInteger, Rem, Remap, Round, Set, SetAdd, SetAddPointed (compound family), SetAddShifted, SetMultiply, SetPointed, SetShifted, SetSubtract, Sign, Sinh, StreamGetNextKey, StreamGetPreviousKey, StreamGetValue, StreamSet, SwitchInteger, Tanh, TimeToScaledTime, Unlerp
- **fixed**: DecrementPost, Draw, Frac, IncrementPostShifted, IncrementPre, IncrementPrePointed, Judge, JudgeSimple, Random, RandomInteger, Set, SetAdd, SetPointed, SetShifted, Sign
- **not-applicable**: AddLifeScheduled, Random, RandomInteger
- **refuted**: Judge, RandomInteger, Unlerp
- **unresolved**: Add, AddLifeScheduled, And, Arccos, Arcsin, Arctan, Arctan2, BeatToBPM, BeatToStartingBeat, BeatToStartingScaledTime, BeatToStartingTime, BeatToTime, BeatToTimeScale, Break, Copy, Cos, Cosh, DebugLog, DebugPause, Decrement, Destroy, Divide, DoWhile, Draw, DrawCurvedB, DrawCurvedBT, DrawCurvedL, DrawCurvedLR, DrawCurvedR, DrawCurvedT, Ease* (36 operations), EaseInBack, EaseInBounce, EaseInElastic, EaseInOut* (9 families), EaseInOutBack, EaseInOutBounce, EaseInOutElastic, EaseOutBack, EaseOutBounce, EaseOutElastic, EaseOutIn* (9 families), EaseOutInBack, EaseOutInBounce, EaseOutInElastic, Execute0, Frac, Get, HasEffectClip, HasParticleEffect, HasSkinSprite, Host-bridged operations with arguments (e.g. BeatToTime, Play, IncrementPost), If, Increment, JumpLoop, Log, Max, Min, Mod, Move, Multiply, Or, Play, PlayLooped, PlayLoopedScheduled, PlayScheduled, Pointed, Pop, Power, Push, Random, RandomInteger, Rem, Remap, Set, Set (block 4004), SetAdd, Sin, Sinh, Spawn, SpawnParticleEffect, StackGet, StackSet, StackSetFramePointer, StackSetPointer, StopLoopedScheduled, StreamGetValue, Subtract, Tan, Tanh, TimeToScaledTime, TimeToTimeScale, While

### Coverage of the record

- Batches with no recorded findings: none
- Batches with no executed verification (static records only): B1, B3, B4, B5, B6, B7, B8, OTHER

Fixed entries cite a repository commit and a regression test that exists in the tree.
Entries marked unresolved list the exact uncertainty in the local register.
