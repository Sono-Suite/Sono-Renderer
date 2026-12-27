# VM Conformance Audit (Phase 1: Testing VM)

Status: Section 1–10 are the **original read-only audit** (no source, test, benchmark, cargo, or git writes). Section 11 records the **later Testing VM extension** (VM-1 plan packages P2–P5, partial). Owned artifacts: this file and `docs/vm-conformance-matrix.json`.

Spec target: **Sonolus 1.1.5** (owner correction). v1.1.4 is historical comparison only and does not define correctness.

Companion matrix: [`docs/vm-conformance-matrix.json`](vm-conformance-matrix.json) (191 official inventory entries + 91 experimental entries).

## 1. Scope and method

- Testing VM = `RefVm` in `tests/reference_vm_oracle.rs` (2,607 lines, 24 `#[test]` functions), documented in `docs/REFERENCE_VM.md`.
- Production paths inventoried: native interpreter `src/runtime.rs` (+ `src/runtime/*.rs`), compiled graph `src/runtime/compiled_graph.rs`, Sono-GCC `src/sono_gcc/*.rs`, browser Watch-to-WASM JIT `web/crates/renderer-core/src/watch_wasm_jit.rs`.
- Experimental VM: `src/experimental_vm/*.rs` (registry, dispatch, bulk, bezier, integer, linalg, scalar_math, memory, tests).
- Official inventory: `src/runtime/op_policy.rs::watch_operation_implementation` literal names (152) + the 36 generated `Ease*` names + three further names found only in code (`AddLifeScheduled`, `BeatToStartingScaledTime`, `BeatToTimeScale`) = **191**, which matches the "current 191-name inventory" cited in `docs/CONFORMANCE.md:47`. The three extra names are not in `op_policy`'s literal list and are not in `RefVm`.
- Matrix generation: a scratchpad script (`matrix.py`, not committed) searched for quoted names and arms. Literal-arm detection missed multi-line match arms and prefix dispatch (`name.starts_with`); those were corrected by hand and are flagged in the JSON (`native_note`). Treat per-line citations as approximate (±a few lines).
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
| Memory direct/shifted/pointed | implemented | denied-write behaviour is **outdated** (§6.1) |
| Judgment | implemented | `Judge` arg order and boundary inclusion not verified against spec |
| Easing (36) | implemented via prefix arm `ref_ease` | Bounce family not in official 36 and not in RefVm |
| Stack (14) | implemented | layout `fp=4094, sp=4095` from archived v1.1.4 ABI; v1.1.5 only partly verified |
| Watch no-ops `StreamSet`, `ExportValue` | implemented | match v1.1.5 compatibility research (return 0.0, evaluate operands) |
| Debug / resource queries | implemented | empty resource sets only in default `WatchVm` |
| Draw / Play / PlayScheduled / Spawn | implemented as `RefEffect` recording | no differential against `WatchVm` (public API limits) |
| **Random, RandomInteger** | implemented after §11 (P2), sequence assumed | interval/bound evidence only; PRNG seed and mapping are assumptions |
| **TimeTo*, BeatTo*** (six of eight; code-only `BeatToStartingScaledTime`, `BeatToTimeScale` still **missing**) | implemented after §11 (P3) | explicit host maps; time-0 anchor and boundary convention assumed |
| **Stream{Has,GetValue,GetNextKey,GetPreviousKey}** | implemented after §11 (P4) | host-injected stream tables |
| **PlayLooped*, StopLooped*, JumpLoop** | implemented after §11 (P4/P5) | instance-id origin assumed |
| **DrawCurved\*** (6 variants) | **still missing** (§11) | operand layout not in repository evidence |
| **Spawn/Move/DestroyParticleEffect** | implemented after §11 (P5) | instance-id origin assumed |
| **AddLifeScheduled** (code-only) | **still missing** (§11) | native-only; official status unverified |
| Experimental 91 | **missing** | none in RefVm |

Note: a literal-arm search initially reported `IncrementPostPointed`, `DecrementPrePointed` and `IncrementPreShifted` as missing; they are implemented in multi-line arms of `RefVm` and are corrected in the JSON.

## 4. Gaps ranked by risk

1. **Random / RandomInteger** (highest): PRNG determinism is a release-visible behaviour; RefVm has zero coverage while native, sono_gcc and WASM implement it. The 1.1.5 compatibility research (xorshift32, saturating conversion, `+Inf → i32::MIN`) is the only spec anchor.
2. **Denied-write semantics**: RefVm and the 1.1.5 compatibility research disagree (§6.1). Any test pinned to RefVm's current error behaviour is outdated.
3. **Time/beat conversions** (`TimeTo*`, `BeatTo*`): 8 of 191 entries, no RefVm coverage, and two of them exist only in WASM JIT plus the host bridge.
4. **Stream operations** (`StreamHas`, `StreamGet*`): no RefVm coverage; semantics depend on stream tables.
5. **Looped audio and curved drawing**: effect-level recording missing in RefVm; geometry of `DrawCurved*` unverified.
6. **Stack ABI**: the layout is v1.1.4-derived. v1.1.5 comparison covered 17 selected methods only.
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
10. **Stack pointer/frame layout** (suspected v1.1.4-era assumption): fixed block 10000 slots 4094/4095 derived from the archived v1.1.4 ABI. Only 17 normalized methods were compared for 1.1.5.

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

- **Added or changed types**: `EngineWatchData` gains `EntityMemoryLength=64`, `EntityDataLength=32`, `EntitySharedMemoryLength=32` in 1.1.5 (absent in 1.1.4). Renderer defaults match; serializer and allocation behaviour unverified.
- **Watch function types**: 193 in both versions, same names. 376 of 403 compared methods have identical normalized streams; **3 operation-sequence changes**: `SetPower.Optimize`, `SwitchIntegerWithDefault.Compile`, `Unlerp.Optimize`. These are the only function-level changes with changed operation sequences; **none of the three is a RefVm semantic test target yet**, and each needs a per-behaviour check.
- **Semantic fixes adopted from 1.1.5 evidence (commit `5d14c16`)**: `EntityInput` preprocess-only; `Set` denied write silent skip; `StreamSet` no-op returning 0.0; `ExportValue` no-op; `Mod` exact binary32 `fmodf` formula; `Random`/`RandomInteger` xorshift32 with `saturating conversion` / `+Inf → i32::MIN`. Production implements these; RefVm implements `StreamSet`, `ExportValue`, and `Mod`, but **not** `Random`/`RandomInteger`, and **still encodes the pre-1.1.5 denied-write behaviour**.
- **Stack ABI**: 17 selected `UnsafeStack`/`Node`/`UnsafeChunk` methods identical. Not proof of full ABI. Stack remains partially verified; the docs still describe it as v1.1.4 ABI.
- **LevelWatchContext** block read/write range and constructor/dispose differ in operation sequence; context offsets shifted (+848 → +864 in one range path). Block-range semantics for 1.1.5 are not fully mapped.
- **Callback ordering**: `LifetimeSystem.Prepare` changed operation sequence; callback scheduling order is **not established as unchanged**.
- **Audio, particle and render systems**: `AudioSystem` Start/Stop/Dispose, `ParticleCpuSystem`/`ParticleGpuSystem` Prepare/Run/Dispose, `RenderSystem` ctor differ. Outside the Watch VM instruction set, but relevant to `Play*`, `Spawn*ParticleEffect`.
- **Outdated v1.1.4 assumptions identified** (requiring update, not yet changed):
  - `tests/reference_vm_oracle.rs` denied-write behaviour (§6.1).
  - `docs/REFERENCE_VM.md` header: "Target behavior: Sonolus 1.1.5", but the stack and denied-write sections reflect older behaviour.
  - `docs/CONFORMANCE.md` stack row: "follows the archived v1.1.4 stack layout".
  - Stack layout constants in `RefVm` (`STACK_*`) and the native stack path.
  - Optimisation passes: `SetPower`, `SwitchIntegerWithDefault`, and `Unlerp` operation sequences changed in 1.1.5; any compiled or fused path built from the v1.1.4 sequences is unverified against 1.1.5.
  - Experimental registry: no explicit collision test against official 1.1.5 names beyond the name check here.
- **Unverified for 1.1.5**: the full set of `Ease*` names (Bounce family), `BeatToStartingScaledTime`, `BeatToTimeScale`, `AddLifeScheduled`, and time/stream tables.

## 9. Plan to complete the Testing VM (proposed package split)

Each package is one independent worker. File ownership is exclusive per package; shared-file edits go through package P0 only.

- **P0 — Spec pin (no code)**: fetch wiki Watch function and block pages for every name in the matrix; store the pinned text under `docs/` as an authoritative spec snapshot (new file, owned by P0). Resolve §6.2–§6.7 against it. Owner: docs/spec only.
- **P1 — Denied-write and memory semantics**: update `RefVm` denied-write to silent skip per 1.1.5; add tests for `Set*`, `Inc/Dec*`, `Copy`, `Get` out-of-range. Files: `tests/reference_vm_oracle.rs` (memory section only), `docs/REFERENCE_VM.md`.
- **P2 — Random and PRNG**: implement `Random`, `RandomInteger` in `RefVm` from the 1.1.5 xorshift32 evidence; add seeded vectors derived from the binary evidence. Files: `tests/reference_vm_oracle.rs` (new `random` module or appended section), `docs/REFERENCE_VM.md`.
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
- Literal-arm search is approximate; the JSON records hand corrections.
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

- `DrawCurvedB`, `DrawCurvedBT`, `DrawCurvedL`, `DrawCurvedLR`, `DrawCurvedR`, `DrawCurvedT`: the pinned contracts give geometry and arity ranges, but the operand layout is not in repository evidence (`artifacts/conformance/watch-draw-contract.json`). Pre-0.7.0 control-point behaviour is also unknown.
- `AddLifeScheduled`: code-only name (native interpreter; no `op_policy` literal; no WASM JIT). Official status unverified (owner decision 3).
- `BeatToStartingScaledTime`, `BeatToTimeScale`: code-only names (WASM JIT and host bridge only). Not an established official instruction (owner decision 3).

**Assumptions used (none is established by repository evidence; each is marked in the test file that uses it):**

- xorshift32 stepping with shifts (13, 17, 5); initial state `0x2545F491`; unit mapping `x / 2^32`; `Random(min,min)` consumes a generator step.
- Time 0 is anchored at the first BPM change; scaled time is anchored at 0 with scale 1 before the first time-scale change; a query exactly at a change boundary belongs to the new segment.
- Instance identifiers for looped audio and particle effects start at 1; tests compare them only by first-appearance order.
- `StreamGetValue` interpolation is linear. Stream tables are host-injected data, because `StreamSet` is a no-op in 1.1.5.
- `JumpLoop` stops on a Break signal the way `Execute` does.

**Divergences found:** none. All 22 new differential comparisons agree with WatchVm, so no test is `#[ignore]`d. One mismatch appeared during development: `TimeToScaledTime(1.0)` differed (RefVm 1.0, WatchVm 0.5). It was a fixture error. The host keeps one scaled-time anchor per time-scale change, and the fixture had supplied only `(0, 0)`. The fixture was corrected, and the expectation was not changed.

**Evidence inconsistencies to resolve (not decided here):**

1. `artifacts/conformance/watch-random.json` (checked 2026-12-06) describes a SplitMix64 generator as the current implementation. The current `src/runtime.rs` comment, `docs/CONFORMANCE.md` and this audit (§2–§8) describe xorshift32 (Unity.Mathematics). The JSON is stale, or the code changed. RefVm follows the xorshift32 claim, and no sequence is compared.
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
- **Seed `0x2545F491`: not established, and removed as evidence.** `ContextUtils.txt` `InitializeRandoms` seeds each random state from `UnityEngine.Random.value * 2^32` (`Random.get_value`, `0x4F800000`, `FCVTZU`). So 1.1.5 has no fixed seed in the repository evidence. RefVm keeps the constant as `random::TEST_FIXTURE_STATE`, which is a fixture only. Consequence: no official sequence can be asserted from repository evidence.
- **Unit mapping:** RefVm used `x / 2^32`. 1.1.5 `Random` uses the float mantissa construction (`0x3F800000` OR a field, minus `1.0`), then `span * u + min` in Single precision. RefVm was changed to this (2026-12-27).
- **`RandomInteger` mapping:** `span = max - min` (32-bit), multiply-high offset plus `min`, with no empty-range check. RefVm was changed to this (previously `floor(u * span)` with a rejection of empty ranges). A 31-bit mask first recorded here was later withdrawn.
- **Time origin:** `ContextUtils.txt` `InitializeBPMChanges` accumulates segment times in double precision with the constant 60.0. The initial accumulator is not decoded, so the origin at the first change is `partly-assumed`.
- **Time-scale defaults:** `TimeScaleUtils.txt` not-found path returns start 0, scale 1.0 and scaled start 0. `BPMUtils.txt` not-found path returns a zero-filled change. RefVm now uses these defaults for the not-found cases (previously errors). Boundary predicates are only partly decoded.
- **Boundary handling:** a beat or time exactly on a change belongs to the new segment in RefVm. The FCMP predicate is partly decoded, so this is `partly-assumed`.
- **Instance identifiers:** official pages say "unique" and, for `SpawnParticleEffect`, "numeric handle origin is unspecified". RefVm starts at 1; that is an assumption and a production-derived habit. Not established.
- **Interpolation:** the official `StreamGetValue` page says "interpolated value between two keys". Compatibility research on Sonolus 1.1.4 shows linear interpolation for interior keys. The 1.1.5 key and value helpers are plain loads, and the search helper is not established. Linear is `partly-assumed` for 1.1.5.

### 12.3 Owner-listed inconsistencies: resolutions

1. **`+Inf` bound result.** Resolved: `+Inf` gives `i32::MIN` (a special case, not ordinary saturation). RefVm now returns `i32::MIN` for `+Inf`, saturates `-Inf` to `i32::MIN`, and rejects NaN (not fully established). **Divergence:** production rejects non-finite `RandomInteger` bounds (`src/runtime.rs` `random_integer_bound`). Not changed here.
2. **`Draw` optional z2–z4 arity.** Resolved: the 1.1.5 `Functions/Draw.txt` Compile path carries operand counts 11 and 14, and the official Draw page documents optional z2–z4. RefVm accepts 11 or 14 (`z2..z4` map to TL, TR, BR). Counts 12 and 13 fail closed (unspecified). Production already accepts 11 or 14 (`src/runtime.rs` Draw arm). Absent z2–z4 reuse z1 in both (production policy; the official text does not state it).
3. **Stale `artifacts/conformance/watch-random.json`.** Resolved as stale. It was checked on 2026-12-06 and records SplitMix64, a default seed `0x6a09e667f3bcc909` and "approximate" status. Current production (`src/runtime.rs` `next_unity_random_u32`) and CONFORMANCE both use xorshift32 with the 1.1.5 mappings. That artifact is outside this step's owned files and was **not edited**. Recommended: its owner should publish a refreshed artifact that records the 1.1.5 xorshift32 and mantissa evidence and the seeding finding above.
4. **Stale `docs/REFERENCE_VM.md`.** Updated: inventory, evidence classes, Random/time/stream/loop/effect status, Draw arity, and the open denied-write divergence.

### 12.4 Testing VM changes (classification per addendum §4)

| Class | Change | Files | Regression coverage |
| --- | --- | --- | --- |
| Testing VM correctness | `Random`: mantissa unit mapping (1.1.5 `GetRandom`); fixture seed renamed `TEST_FIXTURE_STATE` | `tests/reference_vm/random.rs`, `tests/reference_vm_oracle.rs` | `ref_random_mapping_matches_decoded_1_1_5_constructions`, interval tests |
| Testing VM correctness | `RandomInteger`: multiply-high offset with 31-bit mask, wrapping span (no empty-range error), Single result (Single conversion), `+Inf` select, NaN rejected | `tests/reference_vm/random.rs` | `ref_random_integer_infinite_bounds_follow_established_behaviour`, `ref_random_integer_empty_ranges_wrap_and_nan_is_rejected` |
| Testing VM correctness | `Draw`: accept 11 or 14 operands; per-corner z depths | `tests/reference_vm_oracle.rs` | `ref_vm_draw_optional_z_arity_and_corner_depths` |
| Testing VM correctness | Time/beat not-found defaults (`BeatToBPM`, `BeatToStartingBeat` → 0.0; `TimeTo*` → scale 1.0, anchor 0) | `tests/reference_vm/time_beat.rs` | `ref_beat_to_bpm_and_starting_anchors`, `ref_time_to_time_scale_and_starting_values` |
| Shared infrastructure | Matrix evidence fields; this section; `REFERENCE_VM.md` | docs | n/a |

Production: **not changed**. Differential tests were kept, but their agreement is labelled as production-derived where the expectation is a shared convention (for example the time-map fixture in `time_beat.rs`).

### 12.5 Divergences from production (reported, not changed)

- `RandomInteger` non-finite bounds: production rejects; RefVm (1.1.5 decoded select) returns `i32::MIN` for `+Inf`.
- `RandomInteger` mask: production has no `0x7FFFFFFF` mask (RefVm has it, from compatibility research). Affects spans of 2^31 or more only.
- `Random`: production clamps the result to `[min, max]`; the decoded 1.1.5 path shows no clamp (rounding only).
- `RandomInteger` empty ranges: production wraps like RefVm now does.
- Time/beat not-found: RefVm now follows the 1.1.5 default paths. Production behaviour for `TimeToTimeScale`, `BeatToBPM` before the first change was not re-checked in this step.
- Denied `Set` writes: production follows 1.1.5 (silent skip). RefVm **still** returns an error (outdated; open, not changed in this step; see `docs/REFERENCE_VM.md`).

### 12.6 Still open

- `DrawCurved*` (6), `AddLifeScheduled`, `BeatToStartingScaledTime`, `BeatToTimeScale`: unchanged; owner decision 3 and a `DrawCurved*` operand source are still needed.
- Denied-write RefVm update (§6.1, §8) and the 1.1.5 `Set` static re-check.
- Raw-byte confirmation of the `RandomInteger` mask and of the `GetRandom` bit field.
- P0 wiki pin (owner decision 1) and Bounce easing (decision 2) are unchanged.
- Random sequences are not comparable with any official client; only shape and mapping are testable.
- Test status: see the run recorded in §12.7.

## 13. Raw-byte settlement and production corrections (2026-12-27)

Scope: the RandomInteger mask, Random clamp and bound conversion, the denied `Set` write, `Sign`, `Frac`, `Judge` and `JudgeSimple`. Evidence: compatibility research (maintainer research record, not published). Only behaviour is recorded here.

### 13.1 Settled by raw bytes

| Item | Raw 1.1.5 (address) | Resolution |
| --- | --- | --- |
| `RandomInteger` mask | No mask applies | No mask. RefVm was changed; production already matched. |
| `RandomInteger` xorshift triple | `eor`/`lsl #13`, `lsr #17`, `lsl #5` in both `GetRandom` and `GetRandomInteger` | Triple (13, 17, 5) is independent. The seed remains unestablished. |
| Sample word | Both functions use the state loaded before the step. | RefVm used the post-step word; fixed to pre-step. Production already did this. |
| `Random` unit and mapping | `bfxil #9,#23` into `0x3F800000`, then `(max-min)*u + min` in Single, no clamp | Mapping confirmed. The production clamp is a no-op for Single bounds (proved: a rounded sum cannot exceed a Single maximum; 300,000 samples showed no overshoot). Left unchanged. |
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
| Testing VM correctness | `RandomInteger`: no mask; NaN -> 0; pre-step sample; `Random` pre-step sample | `tests/reference_vm/random.rs` | `ref_random_mapping_matches_decoded_1_1_5_constructions`, `ref_random_integer_large_span_keeps_bit_31_of_the_offset`, `ref_random_integer_empty_ranges_wrap_and_nan_is_zero` |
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

## 14. Binary provenance correction (2026-12-27)

Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository. The evidence behind sections 12 and 13 was re-checked against the official 1.1.5 release. This does not change any evidence class and does not cover client runtime behaviour.

## 15. Independence audit of the 30 entries previously marked independent (2026-12-27)

Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.

## 15. Independence audit of the 30 `independent` entries (2026-12-27)

Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.

### 15.1 What "independent" now requires

An entry is `independent` only when all three hold:

1. **Official source.** The semantic is fixed by a citable official source. No official documentation is pinned in the repository for these operations, so the source is compatibility research from the 1.1.5 client, recorded in the restricted research record.
2. **Literal expectation.** The test expectation is a value written by hand from item 1. It is not computed by `RefVm`, not by `WatchVm`, not by a copy of production's helpers (`f32_boundary` and `math_mod_f32` are duplicates), and not by a convention that production shared before the 2026-12-27 corrections.
3. **Edge cases.** Each edge case claimed is literal-tested or listed as a limitation.

Not counted as evidence: pure IEEE or mathematical results (they do not establish Sonolus behaviour), `RefVm`/`WatchVm` agreement, expectations changed in production and `RefVm` together, and observed official-client behaviour (none is recorded in the repository for any of the 30).

`partly-assumed` means binary or documentation evidence exists, but an expectation is differential-only, or a convention (libm build, return value, variadic fold) is not established. `production-derived` means the expectation comes from production behaviour; none remains after this audit.

### 15.2 Result

- **Independent: 8** (was 30): `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr` (literal tables in `math_ops.rs`; binary NaN and 0/1 conventions match), `Judge`, `JudgeSimple` (literal window tables in `control_flow.rs`; binary order, inclusive windows and NaN→0 match).
- **Partly-assumed: 22** (152 previously partly-assumed, plus 22 downgraded from independent = 174): 
  - Differential-only, binary-evidenced: `Abs`, `Add`, `Subtract`, `Multiply`, `Negate`, `Not`, `Floor`, `Ceil`, `Trunc`.
  - Previously shared with production, now binary-evidenced but still RefVm-only: `Frac` (was `x - trunc(x)`) and `Sign` (was `signum`), both corrected on 2026-12-27.
  - Libm-dependent: `Sin`, `Cos`, `Tan`, `Arcsin`, `Arccos`, `Arctan`, `Sinh`, `Cosh`, `Tanh`. The binary computes the function in double with the device libm, then rounds to single. That libm build is not pinned, and the test references are Rust `f64`.
  - Return value unestablished: `StreamSet`, `ExportValue` (see 15.4).
- **Production-derived: 0.**
- Counts updated in the matrix (`evidence_counts_official_implemented`: independent 8, partly-assumed 174, production-derived 0; implemented total 182).

### 15.3 Behaviour established from compatibility research

- **Operand stack.** The pop helper 0x4064EE0 (→ 0x3741D38) reads a single from a LIFO float stack; the first pop is the last-pushed operand. The Judge and JudgeSimple mappings show that the first argument is pushed first.
- Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.

### 15.4 Production discrepancies (reported, not changed)

- **No confirmed value discrepancy** in the 30 ops. `Frac`, `Sign`, `Judge`, `JudgeSimple`, the comparisons, `Not`, `Floor`, `Ceil` and `Trunc` match the binary.
- **Unresolved, possible divergence:** `StreamSet` and `ExportValue`. Production returns and pushes 0.0 (`src/runtime.rs` ~1803–1826). The official Interpret pushes nothing. Whether the compile side emits a constant 0 was not decoded (`Functions/StreamSet.txt`, `Functions/ExportValue.txt`).
- **Not measured:** trig last-bit differences. Production uses host Rust `f64` methods; the official client uses the device libm.

### 15.5 Not established

- Variadic fold order and arity for `Add`, `Subtract`, `Multiply` (`Functions/*.txt` Compile not decoded).
- Compile-side argument push order (inferred from the pop mapping).
- Single rounding of the difference in Judge/JudgeSimple: binary-established, differential-tested only.
- Literal coverage of NaN and ±Inf for the comparisons, and of signed zero for `Floor`, `Ceil`, `Trunc`.
- FPCR flush-to-zero state of the official runtime (subnormal behaviour).
- The libm build used by the official client (trig bit-exactness).
- Official client runtime behaviour for any of the 30: none recorded.
- Return value of `StreamSet` and `ExportValue` (15.4).

## 16. Binary-level investigation progress (VM-BIN-01..12)

Scope extension approved 2026-12-27 (tracker VM-BIN in docs/CAMPAIGN_TRACKER.md). Batches: B0 inventory; B1 the 30 entries; B2 scalar/math; B3 easing; B4 memory and Set-family; B5 control flow and stack; B6 random, judge, time, beat, timescale, streams; B7 draw, particle, audio, spawn, debug, export; B8 the rest, including the nine not in the Testing VM. Evidence kinds are kept separate: mathematics, documentation, static binary, runtime (none). Classifications are proposals until Sonnet reviews them.

| Batch | Done | Total | Status | Open items |
| --- | --- | --- | --- | --- |
| Compatibility research (details not public) | | | | |
| B1 the 30 | 30 | 30 | Classified in §15 (8 independent, 22 partly-assumed). Per-backend comparison only partly done: interpreter (runtime.rs) checked by reading for most ops; compiled graph, Sono-GCC and WASM JIT not compared. | Compiled/Sono-GCC/WASM comparison for the 30; Functions/*.txt Compile for variadic order. |
| B2-B8 | 0 | remaining | Not started. | Per batch. |

Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
- Machine-level classes with no node meaning: Push, Push0, PushInt, Pop, Get0, Set0, Set0D, SetD, Jump, JumpIfEqual, JumpIfFalse, JumpIfTrue, JumpTable, BlockEnter, BlockLeave.
- Non-runtime dump classes: Constant, FunctionUtils.
- Node-level candidates outside the 191 catalog: Paint, Print (both Function and Instruction dumps), MapId (Instruction dump only).
- Control-flow nodes with no Instruction class (compiled to jumps): And, Or, Execute, Execute0, If, Switch, SwitchInteger, SwitchIntegerWithDefault, SwitchWithDefault, While, DoWhile, Block, JumpLoop.
- Catalog entries with no dump: BeatToStartingScaledTime, BeatToTimeScale.

Matrix field: `binary_inventory_b0`. Helper findings table: to be added in B2.

### 16.1 B0 and B2 follow-up (2026-12-27)

- Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
- Not done: variadic order and arity for Add/Subtract/Multiply (Functions/Add.txt Compile); the compiled-graph, Sono-GCC and WASM JIT comparisons for B1; any B2 scalar entry.
