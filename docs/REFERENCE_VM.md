# Reference VM Correctness Oracle

`tests/reference_vm_oracle.rs` (with the modules under `tests/reference_vm/oracle_*.rs`) provides a permanent, independent, test-only
**Reference VM (`RefVm`)** for differential correctness testing of
Sono-Renderer's Sonolus 1.1.5 Watch execution against the public
`renderer::runtime::WatchVm` API.

## Purpose & Baseline

- **Baseline revision:** `e19098cb082be4444445ef1024bf2dacca9dd17d5`
- **Target behavior:** Sonolus 1.1.5 Watch. Additional compatibility research, detailed investigation records and supporting
  evidence are maintained in the local TestingSuite workspace and are not included
  in the public repository; recorded contracts are in `artifacts/conformance/`; no proprietary client code is committed.
- **Zero production overhead:** lives strictly in `tests/` as a Cargo
  integration test with zero new dependencies and no changes to `src/`.
- **Evidence classes:** every implemented instruction is classified in
  `docs/vm-conformance-matrix.json` (`evidence`: `independent`,
  `partly-assumed` or `production-derived`) with its sources and assumptions.
  Agreement with `WatchVm` is not conformance evidence for a
  `production-derived` or `partly-assumed` expectation.
  As of 2026-12-28 the matrix (`docs/vm-conformance-matrix.json`, checked by `scripts/check_vm_matrix.py`) records 189 of 191 official entries as executed; only 8 are `independent`: `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr`, `Judge` and `JudgeSimple`. The other 181 are `partly-assumed`. The differential tests in this file are not independent evidence for those 181. (Earlier counts of 182 and 174 in `docs/VM_CONFORMANCE_AUDIT.md` are superseded.)
- **Strict independence:** does not call `CompiledWatchGraph::eval_compiled`,
  Sono-GCC, WASM JIT, `Memory::entity_mem`, or any internal runtime memory or
  numeric helper.

## Correctness Evidence Hierarchy

The Testing VM is the independent semantic reference. No production backend is
authoritative. Production results are consistency checks only.

1. Official Sonolus 1.1.5 specification and verified client behavior
   (<https://wiki.sonolus.com/>). Where established version-specific
   application behavior contradicts the specification, the application
   behavior is followed and the discrepancy is recorded.
2. `RefVm` (`tests/reference_vm/oracle_core.rs`) — minimal, readable, spec-oriented
   oracle with explicit errors for unsupported opcodes and optional enforced
   lifecycle-stage memory permissions.
3. Production desktop interpreter (`WatchVm::eval` / `WatchVm::execute` in
   `src/runtime.rs`) — primary production implementation and fallback for the
   optimized backends. It is a production consistency reference only, never a
   semantic reference, and its output is never an expected value.
4. Optimized backends (`CompiledWatchGraph`, `src/sono_gcc.rs`, browser WASM
   JIT in `web/crates/renderer-core/src/watch_wasm_jit.rs`).

## Architecture

- **Memory:** plain `BTreeMap<(i64, usize), f64>` keyed by `(block, slot)`.
  Supports optional `with_lifecycle_stage(RefStage)` enforcing the official
  Sonolus 1.1.5 Watch block write-permission table and `10000` capacity (`4096`),
  plus `checkpoint()` / `restore()` snapshots.
- **Accounting:** explicit `evaluations` / `max_evaluations`, `depth` /
  `max_depth`, `block_depth`, and `break_signal: Option<(usize, f64)>`.
- **Side-effect log:** `Vec<RefEffect>` recording `MemoryRead`, `MemoryWrite`,
  `Break`, `DebugLog`, `DebugPause`, `Draw`, `Play`, and `Spawn`.
- **Stack layout:** block `10000` slots `4094` (frame pointer) and `4095`
  (stack pointer), growing downward from `4093`. Derived from the archived
  v1.1.4 stack layout; 1.1.5 is only partly verified.
- **Random state:** xorshift32 (shifts 13, 17, 5) with a test-only fixture
  seed (`random::TEST_FIXTURE_STATE`). The 1.1.5 client seeds each state from
  the engine random source, so no official seed exists to copy.
- **Fail-closed:** unsupported or unknown opcodes return `Err(...)` rather than
  silently returning `0.0`.

## Versioned Behavioral Inventory (Sonolus 1.1.5)

Status legend:
- **Verified:** differentially tested bit-for-bit against `renderer::runtime::WatchVm::execute` in `tests/reference_vm/oracle_differential.rs` and `tests/reference_vm/oracle_randomized.rs`. This is a production consistency check, not independent evidence unless the matrix also says `independent`. Only the eight matrix entries classed `independent` (`Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr`, `Judge`, `JudgeSimple`) are independent; the status column above names the matrix class where a family label would otherwise suggest more. Where a row says Verified but the matrix says `partly-assumed`, the matrix governs and the row is labelled `Differential (partly-assumed)`. Where the expected values were derived from production output, the row is a consistency check only.
- **Documented:** implemented in `RefVm` per official Sonolus 1.1.5 contract and covered by unit tests (not yet differentially compared against `WatchVm::execute` due to public-API surface).
- **Pending:** not yet implemented in `RefVm`.
- **Documented (partly-assumed):** implemented with official or static 1.1.5 support for part of the behaviour; the remaining assumptions are listed in the matrix.

| Family | Operations | Status | Notes |
| --- | --- | --- | --- |
| Scalar arithmetic (18) | `Add`, `Subtract`, `Multiply`, `Divide`, `Mod`, `Rem`, `Power`, `Negate`, `Abs`, `Min`, `Max`, `Clamp`, `Lerp`, `LerpClamped`, `Unlerp`, `UnlerpClamped`, `Remap`, `RemapClamped` | Differential (partly-assumed); `Min`, `Max`, `Clamp`, `Lerp`, `Mod`, `Rem`, `Round` and others are not independent | Binary32 boundary rounding; `Mod` uses `((lhs % rhs) + rhs) % rhs` in `f32`; `Unlerp(min, max, value)`. |
| Comparisons & logic (9) | `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr`, `Not`, `And`, `Or` | Mixed: `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr` are independent; `Not`, `And`, `Or` are partly-assumed | `And` short-circuits on `== 0.0` (else last operand); `Or` short-circuits on `!= 0.0` (else `0.0`). |
| Math (19) | `Floor`, `Ceil`, `Round`, `Trunc`, `Frac`, `Sign`, `Sin`, `Cos`, `Tan`, `Arcsin`, `Arccos`, `Arctan`, `Arctan2`, `Sinh`, `Cosh`, `Tanh`, `Log`, `Radian`, `Degree` | Differential (partly-assumed) | `Round` uses Rust `f64::round` (ties away from zero; spec leaves ties unspecified). |
| Control flow (11) | `Execute`, `Execute0`, `If`, `While`, `DoWhile`, `Block`, `Break`, `Switch`, `SwitchWithDefault`, `SwitchInteger`, `SwitchIntegerWithDefault` | Differential (partly-assumed) | Multi-level `Break(count, value)` unwinds `count` enclosing `Block`/`While`/`DoWhile` scopes. |
| Memory direct/shifted/pointed | `Get`, `Set`, `GetShifted`, `SetShifted`, `GetPointed`, `SetPointed`, `SetAdd*`, `SetSubtract*`, `SetMultiply*`, `SetDivide*`, `SetMod*`, `SetRem*`, `SetPower*`, `IncrementPre*`, `IncrementPost*`, `DecrementPre*`, `DecrementPost*` | Differential (partly-assumed); denied writes are silent skips (resolved 2026-12-27, see Evidence Review) | `Set*` returns assigned value; `*Pre*` returns old; `*Post*` returns new. |
| Memory copy (1) | `Copy` | Differential (partly-assumed) | Overlap-safe snapshot copy tested in both forward and backward directions. |
| Judgment (2) | `Judge`, `JudgeSimple` | Verified (independent, compatibility research) | Returns `1.0` (Perfect), `2.0` (Great), `3.0` (Good), `0.0` (Miss). Windows are inclusive; see the matrix for evidence and limits. |
| Easing (36) | `Ease{In,Out,InOut,OutIn}{Sine,Quad,Cubic,Quart,Quint,Expo,Circ,Back,Elastic}` | Differential (partly-assumed); no official numeric check | Tested at `0.0`, `0.25`, `0.5`, `0.75`, `1.0`. |
| Stack (14; pointer setter return values are unresolved, see Known Limitations) | `StackInit`, `StackEnter`, `StackLeave`, `StackGrow`, `StackPush`, `StackPop`, `StackGet`, `StackSet`, `StackGetFrame`, `StackSetFrame`, `StackGetPointer`, `StackSetPointer`, `StackGetFramePointer`, `StackSetFramePointer` | Differential (partly-assumed); layout v1.1.4-derived | Block `10000` downward-growing layout (`fp=4094`, `sp=4095`, base `4093`). |
| Watch no-ops (2) | `StreamSet`, `ExportValue` | Differential (partly-assumed) | Evaluate all operands for side effects and return `0.0` (1.1.5 compatibility research). |
| Debug & queries (5) | `DebugLog`, `DebugPause`, `HasSkinSprite`, `HasEffectClip`, `HasParticleEffect` | Differential (partly-assumed) | Recorded in `RefEffect`; default `WatchVm` has empty resource sets. |
| External effects (4) | `Draw`, `Play`, `PlayScheduled`, `Spawn` | Documented | Deterministic `RefEffect` recording in `RefVm`; differential check requires public `WatchVm` context hooks. |
| Enforced block permissions & checkpoints | `RefStage` write table + `checkpoint()`/`restore()` | Documented | Tested in `ref_vm_enforced_memory_policy_and_checkpoint_restore`; public `WatchVm` does not expose lifecycle-stage setter directly. |
| Random (2) | `Random`, `RandomInteger` | Documented (partly-assumed) | `tests/reference_vm/random.rs`. The official Random page says inclusive, but the 1.1.5 construction is half-open (see Known Limitations); the 1.1.5 mantissa and multiply-high mappings are established from compatibility research; the seed is not established. Sequences are not compared. |
| Time/beat (8) | `BeatToTime`, `BeatToStartingTime`, `BeatToBPM`, `BeatToStartingBeat`, `TimeToScaledTime`, `TimeToStartingScaledTime`, `TimeToStartingTime`, `TimeToTimeScale` | Documented (partly-assumed) | `tests/reference_vm/time_beat.rs`. Not-found defaults follow the 1.1.5 static return paths. Time anchor and change boundary are assumptions. |
| Streams (4) and JumpLoop | `StreamHas`, `StreamGetValue`, `StreamGetPreviousKey`, `StreamGetNextKey`, `JumpLoop` | Documented (partly-assumed) | `tests/reference_vm/streams_loops.rs`. Stream tables are host-injected. Fractional or non-finite `JumpLoop` selectors return 0; this convention is shared with production, so the row is classed partly-assumed under the matrix legend. |
| Loop audio and particle effects (7) | `PlayLooped`, `PlayLoopedScheduled`, `StopLooped`, `StopLoopedScheduled`, `SpawnParticleEffect`, `MoveParticleEffect`, `DestroyParticleEffect` | Documented (partly-assumed) | `tests/reference_vm/effects.rs`. Instance identifiers start at 1 (assumption; official origin unspecified). |
| Draw (1, optional z2-z4) | `Draw` | Documented (partly-assumed) | Accepts 11 operands, or 14 with z2-z4. Counts 12 and 13 fail closed. Absent z2-z4 reuse z1 (production policy). |
| Curved draws (6) | `DrawCurvedB`, `DrawCurvedBT`, `DrawCurvedL`, `DrawCurvedLR`, `DrawCurvedR`, `DrawCurvedT` | Documented (partly-assumed) | `tests/reference_vm/curved_and_scheduled.rs`. Operand order and arity from the official pages (accessed 2026-12-27). Accepted counts: 14 or 17 (`B`, `L`, `R`, `T`), 16 or 19 (`BT`, `LR`). Operands are recorded; the curve geometry is not evaluated (see Known Limitations). |
| Scheduled life (1) | `AddLifeScheduled` | Documented (partly-assumed) | `tests/reference_vm/curved_and_scheduled.rs`. Arguments `value, time`, returns `0`, callable only in `preprocess`. Accepted only in the `Preprocess` stage; other stages, and a context with no stage, fail closed (assumption for the no-stage case). The meaning of `time` is unresolved. |
| **Still pending** | `BeatToStartingScaledTime`, `BeatToTimeScale` | Pending | Not on the official wiki (HTTP 404 on 2026-12-27). They are project extras, so removing them needs owner approval. |
| **Not applicable to Watch** | `Paint`, `Print` | Not applicable | Not Watch operations, so they are not in the matrix inventory. `Paint` (<https://wiki.sonolus.com/engine-specs/functions/paint>, accessed 2026-12-27) is "only available in tutorial". `Print` (<https://wiki.sonolus.com/engine-specs/functions/print>, accessed 2026-12-27) is "only available in preview". No Watch arm is added, and no behaviour is faked. |

## Backend Differential Matrix

| Test | Compared |
| --- | --- |
| `ref_vm_*` | `RefVm` vs official Sonolus expected values / policy / event recording |
| `differential_*` | `RefVm` vs public `renderer::runtime::WatchVm::execute` (return bits + final memory) |
| `differential_randomized_seeded_graphs` | `RefVm` vs `WatchVm` across 5 fixed seeds × 50 generated depth-3 graphs |
| `findings_testing_vm_expectations_hold` | `RefVm` vs independent expectations for the Phase 1 and 2 finding cases (`tests/reference_vm/findings_dispositions.rs`) |
| `differential_findings_interpreter_agrees_or_is_known` | `WatchVm` vs the same expectations. Mismatches must be listed in `KNOWN_INTERPRETER_DISCREPANCIES`, which fails on new or stale entries. The list is empty. |

## Numerical Semantics

- Values are rounded to binary32 at Watch boundaries via `f64::from(v as f32)`.
- Variadic arithmetic (`Add`, `Subtract`, `Multiply`, `Divide`, `Power`, `Rem`)
  folds left-to-right with a binary32 rounding step after each operation;
  single-argument `Add(-0.0)` preserves `-0.0`.
- `Mod` implements the Sonolus 1.1.5 mathematical modulus in `f32`:
  `((lhs % rhs) + rhs) % rhs`. `Rem` is the truncating remainder `lhs % rhs` (the sign follows `lhs`), not IEEE 754 remainder.
- `Set*` returns the newly assigned value.
- `IncrementPre*` / `DecrementPre*` return the old value; `*Post*` return the
  new value.
- `And` short-circuits on `== 0.0` (returning `0.0`), else returns the last
  operand. `Or` short-circuits on `!= 0.0` (returning that operand), else `0.0`.
- Comparisons treat `NaN` via IEEE-754 ordering rules; differential assertions
  treat any two `NaN`s as equivalent and compare finite/infinite/zero values by
  exact `f64::to_bits`.

## Randomized Testing Methodology

`differential_randomized_seeded_graphs` uses a deterministic xorshift64 PRNG with
5 fixed seeds (`0x1234_5678`, `0xDEAD_BEEF`, `0xCAFE_BABE`, `0x0BAD_F00D`,
`0xFEED_FACE`), generating 50 depth-3 expression trees per seed covering
arithmetic, comparisons, logic (including short-circuit `And`/`Or`), `If`,
`Execute`, `Get`/`Set`, `SetAdd`/`SetSubtract`, and `Increment*`/`Decrement*`
over blocks `4000`, `5000`, and `10000`. Failures print the seed, case index,
entry node, and exact value or memory-slot bit divergence.

## Official Sonolus Specification References

- Sonolus Wiki: <https://wiki.sonolus.com/>
- Engine Watch Functions: <https://wiki.sonolus.com/engine-specs/functions/>
- Engine Watch Blocks: <https://wiki.sonolus.com/engine-specs/watch-blocks/overview>

## Evidence Review (2026-12-27)

Resolved on evidence, with the sources in the matrix:

- **`RandomInteger` +Inf:** an infinite upper conversion is special-cased: `+Inf`
  gives `i32::MIN` rather than saturating to `INT32_MAX`. RefVm returns `i32::MIN`
  for `+Inf`, saturates `-Inf`, and converts NaN to 0. Updated 2026-12-27 from
  compatibility research.
- **`Draw` arity:** 1.1.5 `Draw` takes 11 or 14 operands. RefVm accepts 11 or 14. Counts 12 and 13 are rejected.
- **`Random` mapping and seed:** 1.1.5 `Random` maps state to `[0,1)`
  through the float mantissa construction, not `x / 2^32`. The seed comes from
  the engine random source during state initialisation, so the old fixed
  seed is a test fixture only.
- **Time/beat not-found paths:** RefVm returns zero BPM and scale 1.0 when no
  change is found, except `BeatToBPM` below. It is still open whether 1.1.5 can
  receive a change list that starts after beat 0, and the time-scale defaults and
  the other beat functions are not independently confirmed.
- **Owner decision (2026-12-28): `BeatToBPM` before the first change** returns the
  first change's BPM, and is an error with no BPM changes, as production does.
  Compatibility research supports zero BPM for the lookup itself, so this is an
  owner choice and not independently verified behaviour.

## How to Run

```powershell
cargo test --test reference_vm_oracle
```

(On Windows with MSVC, run inside a `vcvars64.bat` environment. To avoid
contending with another build's target directory, pass
`--target-dir target/ref-vm-oracle`.)

## Known Limitations

- `RefVm` tests `WatchVm::execute` through the public API only; it does not
  directly invoke `CompiledWatchGraph`, Sono-GCC, or the browser WASM JIT
  (those remain covered by their existing parity suites).
- Pending: `BeatToStartingScaledTime` and `BeatToTimeScale` (see the inventory table).
- **`DrawCurved*` geometry is not evaluated.** The official pages give the
  bilinear control-point rule (bottom-left at (-1,-1), top-right at (1,1)) and
  Bezier edges, but no formula for the `p`/`q` mapping, no subdivision rule for `n`,
  and no meaning for `z1..z4`. RefVm records the operands in order. The exact remaining
  uncertainty is this geometry.
- **`AddLifeScheduled` time** is recorded but its meaning is unresolved.
- **Easing endpoints** use a 1e-12 tolerance in the finding tests. The standard
  formulas (for example `EaseOutBack` at 0) give about 2.2e-16 in binary64 rather than
  exact 0. This is formula rounding, not a semantic difference.
- **Phase 2 and 3 backends not executable from `tests/`:** the WASM JIT runs only in
  the browser harness, and the compiled graph is not public. Their finding cases are
  listed in `NOT_EXECUTABLE_HERE` with the reason and are not claimed as verified or refuted.
- **Sono-GCC `SwitchInteger` (B5-DV5, reachability):** `SwitchInteger` is a VM cut in
  the region builder. No native region is formed for a graph whose only compiled
  operations are cut, and a native region reaches the switch through the VM. The
  inline arm is therefore not dispatched in the tested shapes, so its truncation
  cannot be triggered through dispatch. The documented 0 for a fractional
  discriminant holds on the fallback route (`backend_runs.rs`).
- **B6-RC cases not written:** RC-B6-01, 05, 06, 08, 11 and 12, for the reasons in
  `tests/reference_vm/b6_regression_cases.rs`. RC-B6-02, 03, 04, 07, 09 and 10 are written.
- **Read-only block writes with no lifecycle stage (finding B4-DV6):** by owner
  decision (2026-12-28) RefVm skips writes to 1001, 2002, 3000, 4003 and 4103 when
  no stage is set, as the interpreter does. Whether an official callback can run
  with no stage is not established.
- **Watch block permissions (documentation-supported, not independently verified):** all
  29 documented blocks follow the official write table (accessed 2026-12-27) in every
  stage; `tests/reference_vm/block_write_permissions.rs` holds the literal table. Changes
  made on 2026-12-27: 1006 and 4106 became preprocess-only, and 4004 became writable at
  every stage except `updateSpawn`.
  Production (2026-12-27, Phase 2): 1006 and 4106 are now preprocess-only in
  `src/watch_block_policy.rs`, and the Runtime UI Configuration block is written at 1006 (it was
  written at 1007, which the official wiki does not use; the real engines read 1006). Production
  also follows the 2026-12-28 owner decision for 4004 (see below).
  **Owner decision (2026-12-28): Entity Input (4004) follows the wiki** (writable at every stage
  except `updateSpawn`), as the Testing VM does. Production now matches: `src/watch_block_policy.rs`
  allows 4004 at every stage except `updateSpawn` (commit `be3388e3` on `dev`). FIX-19 is resolved.
- **Entity Input (4004) writes, official sources disagree:** the wiki overview and block
  page allow seven stages. Sonolus's compiler (`sonolus.js-compiler`, commit "Support
  Sonolus 1.1.5") declares it writable at `preprocess` only. The application's behaviour
  is not established. RefVm follows the documentation, by the owner's decision of 2026-12-28.
  The real engines in TestingSuite write 4004 only during preprocess; that observation does not
  settle the question, so the matrix row stays `partly-assumed`.
- **Reads of blocks 4000-4006 at `updateSpawn` (open conflict):** the overview read table
  denies them; each block's own page allows them. Under an enforced stage, RefVm rejects
  such a read as unresolved. All other documented block and stage reads are allowed.
- **Scope of enforcement:** permissions apply only when a lifecycle stage is set. RefVm
  covers Watch; other Sonolus modes are outside this project's scope.
- **Unofficial IDs in RefVm (open):** RefVm 1007 and 4104 appear in neither the official
  block pages nor the compiler. Their preprocess-only entries are unverified and unchanged.
- **Phase 2 production findings (`src/watch_block_policy.rs`):** 1006 and 4106 are preprocess-only;
  4004 follows the wiki (every stage except `updateSpawn`), matching the Testing VM (FIX-19, resolved).
- **Stack setter return values:** `StackSet` and `StackSetFrame` return the assigned value
  (official pages, accessed 2026-12-27). RefVm does this, and so does the native interpreter
  (`src/runtime.rs`, re-checked 2026-12-28; the earlier "returns 0" finding is resolved for the
  interpreter). Compiled-graph and Sono-GCC returns were not re-checked in this review.
  **Open:** the pages for `StackSetPointer` and `StackSetFramePointer` say they return the pointer,
  while compatibility research records that they push nothing. RefVm and the interpreter both return
  `0` for these two; no test asserts either value.
- **Second official source disagreements (compiler constant folding, `sonolus.js-compiler` 1.1.5 support
  commit `cecea6d2f0`; not changed, wiki silent unless stated):** `Round` (compiler `Math.round` breaks ties
  toward +Inf; RefVm rounds ties away from zero, so `Round(-2.5)` is -2 in the compiler and -3 in RefVm);
  `Sign(NaN)` (compiler NaN; RefVm 0); `Min`/`Max` with NaN (compiler propagates NaN; RefVm ignores it, as
  Rust `f64::min`/`max` do); `Not(NaN)` (compiler 1; RefVm and the literal wiki text, "1 if value is 0", give 0);
  `Clamp` with `a > b` and `x > b` (compiler `Math.max(a, Math.min(b, x))` gives `a`; RefVm gives `b`).
  Re-checked 2026-12-28: the wiki Clamp page gives `a` if `x < a`, `b` if `x > b`, `x` otherwise, and
  states no precedence when `a > b`. Read literally, `x >= a > b` with `x > b` gives `b`, which is what
  RefVm returns, but the compiler gives `a`. The two official sources conflict and the application
  behaviour is not established, so RefVm is unchanged and the row stays `partly-assumed`.
  `Arctan2` is supported by the compiler's `Math.atan2(y, x)`, so the literal wiki wording "Arctan of y / x"
  is the only text that differs from RefVm's `atan2(y, x)`. `Lerp` uses a different formula in the compiler
  (`x*(1-s)+y*s`) from RefVm (`a+(b-a)*t`); the two agree in real arithmetic, and the difference is f32 rounding only.
- **Literal tests for documented rules (2026-12-27):** `tests/reference_vm/documented_operations.rs` asserts the
  documented-and-matching shifted and pointed memory variants, `SetAdd`, `Execute`, `Execute0`, `Block`/`Break`,
  `And`/`Or`/`Not`, `Trunc`/`Ceil`/`Floor`, `Clamp`, `Lerp`/`LerpClamped`, `Remap`/`RemapClamped`, the variadic folds,
  `Min`/`Max`, `Negate`/`Abs`, `StackPush`/`StackPop`, `Get` on a missing block and `StreamGetPreviousKey`. These
  are documentation-supported, not independently verified.
- **Random upper bound (documented vs application, no semantic change):** the official Random page says the
  interval is inclusive of `max`. The 1.1.5 construction gives `[min, max)` except through f32 rounding, and
  RefVm follows the application construction, as the evidence hierarchy requires. This is recorded as a
  documented-vs-application discrepancy. `RandomInteger` is half-open in both the page and RefVm.
- `Round` tie-breaking matches Rust's `f64::round` (Sonolus documents nearest
  integer without specifying tie-breaking).
- **Denied writes (resolved 2026-12-27):** a write the writable-range table denies is
  a silent skip that still returns the assigned value. RefVm now skips silently;
  production already did. Only Temporary Memory overflow is still an error.
  Correction note (2026-12-27): compatibility research supports skipping a write
  outside the writable range. It does not establish the denied-block table or the
  behaviour without a lifecycle stage, and agreement with production is not
  evidence for either. `Set` entries remain `partly-assumed`.
- **`RandomInteger` mask (2026-12-27):** compatibility research records
  conflicted on a `0x7FFFFFFF` mask after the shift. RefVm applies none,
  following the closer check. Agreement with production is a consistency
  observation only.
- **`Random` sample (resolved 2026-12-27):** both `Random` and `RandomInteger`
  use the pre-step state word; RefVm previously used the post-step word. No clamp in
  the low-level path; production's clamp is a no-op for Single bounds (not changed).
- **Random reversed and non-finite bounds (2026-12-28):** RefVm returns an error for these. That is an
  unspecified policy, not an official or 1.1.5 result, and it is no longer asserted by any test
  (`tests/reference_vm/random.rs`); the WatchVm error check was a production-consistency assertion
  and was removed. The 1.1.5 `Random` helper was not shown to contain a bounds check.
- **Random sequences:** not compared with any oracle. The 1.1.5 seed comes from
  the engine random source, so no fixed reference sequence is established.
- **Draw optional depths:** absent z2-z4 reuse z1. The official page does not state this.
- **Stack layout:** v1.1.4-derived (see Architecture).
- **`Sign` and `Frac` (resolved 2026-12-27, production correctness):** 1.1.5 compatibility research gives
  `Sign` = (x>0) - (x<0), so zero and NaN give 0, and `Frac` = x - floor(x).
  Production and every backend changed to match; RefVm too.
- **`JudgeSimple` (resolved 2026-12-27):** compatibility research gives inclusive `-max <= source - target <= max`
  tiers 1/2/3 and 0 on a miss, with Single operands. Production and RefVm now round
  operands and the difference to Single (standard mode).
- **`Judge` (resolved 2026-12-27):** the compatibility research for `Judge` confirms the inclusive
  tier windows, order, Single arithmetic and 0 on NaN. Production and RefVm match.

### Documentation review, final batch (2026-12-27)

Scope: 103 `partly-assumed` official rows: trigonometric and hyperbolic functions, `Radian`, `Degree`, the 18 `Set*` compounds (Subtract, Multiply, Divide, Mod, Rem and Power, each direct, Shifted and Pointed), `Draw` and the six `DrawCurved*` operations, the play, spawn, particle, scheduled, debug and query operations, the stream and export operations, the time and beat conversions, and the 36 easings. The brief counted 94 remaining rows; the 18 compounds without a literal expectation were added, so the count here is 103.

Sources: official wiki pages (`https://wiki.sonolus.com/engine-specs/functions/<slug>`, accessed 2026-12-27) and the second official source, `sonolus.js-compiler` at commit `cecea6d2f0`. Each row records its classification in `official_documentation_check_2026_12_27` in `docs/vm-conformance-matrix.json`. The `evidence` field is unchanged.

- **documented-and-matches (60):** the official text states the operation and RefVm implements it. Where no literal expectation existed, one was added in `tests/reference_vm/documented_operations.rs`: `trigonometric_and_angle_conversions_follow_documented_definitions`, `set_compound_variants_follow_documented_equivalences`, `draw_and_curved_draw_arity_follows_documented_parameter_lists`, `effect_and_query_calls_return_documented_values_and_arity` and `looped_and_particle_instance_identifiers_are_unique_per_kind`. Rows already covered by literal tests elsewhere name them in the matrix.
- **documented-and-differs (1): `Arctan2`.** The wiki page reads "Arctan of `y` / `x`". The second official source and RefVm use two-argument `atan2(y, x)`. The official sources conflict, so RefVm is unchanged and the conflict is recorded here. The private research records state that the quadrant and zero cases are not established, so no application observation settles it.
- **not documented (42):** the 36 easings (the official page gives no curve formulas and points to an external site); `StreamGetValue` (no interpolation formula; linear interpolation is an assumption); and `BeatToTime`, `BeatToStartingTime`, `TimeToScaledTime`, `TimeToStartingScaledTime` and `TimeToStartingTime` (one-line definitions with no time anchor or integration rule).

Corrections: none in this batch, so there is no Phase 2 production note. Three matrix source URLs returned HTTP 404 and were replaced (`draw-curved-bt`, `draw-curved-lr`, `beat-to-bpm`).

Limits: all rows are documentation-supported, not independently verified. The trigonometric angle unit is inferred from the `Radian` and `Degree` pages, not stated on the trigonometric pages. The compiler source for the easing curves was not located, so the easing rows have no second official numeric source.

## Updating compatibility for new Sonolus releases

Standing maintenance procedure; it adds no release gate. For each new release:

1. **Acquire.** Download the official release artifact and verify its version,
   provenance and cryptographic hash.
2. **Investigate.** Establish changes to official VM semantics: new, removed or
   modified instructions and behavioral differences from the previously
   supported version.
3. **Update the Testing VM.** Implement established changes independently,
   update the conformance matrix and add regression tests with independently
   justified expected results.
4. **Regression-test production.** Run differential tests against every
   applicable production backend; investigate divergences and fix compatibility.
5. **Validate.** Run real-chart integration tests, rendering regressions and
   relevant performance benchmarks.
6. **Record.** Update supported-version declarations, evidence classifications
   and known limitations.

Reuse earlier analysis and unchanged semantic evidence where equivalence has
been established. The Testing VM is an independent, correctness-first reference:
never change its expected behavior merely to match production. Preserve
historical version evidence, keep compatibility research distinct from observed
official-client runtime behavior, and record provenance accurately. Do not
publish or bundle official client code or proprietary client contents.

## Compatibility maintenance for new Sonolus releases

When a new Sonolus version is released:

1. **Acquire:** obtain the official release artifact, verify its version, provenance and cryptographic hash, and record them.
2. **Investigate:** establish changes to official VM semantics: new, removed or modified operations, and behavioural differences from the previously supported version.
3. **Update the Testing VM:** implement established behavioural changes independently, update the conformance matrix, and add regression tests with independently justified expected results.
4. **Regression-test production:** run differential tests against every applicable production VM backend, investigate divergences, and implement necessary compatibility fixes.
5. **Validate:** run real-chart integration tests, rendering regressions and relevant performance benchmarks.
6. **Record:** update supported-version declarations, evidence classifications and known limitations.

Reuse previous analysis and unchanged semantic evidence where equivalence has been established. The Testing VM remains an independent, correctness-first reference; its expected behaviour is never changed merely to match production output. Historical version evidence is preserved, and compatibility research is kept distinct from observed official-client runtime behaviour. Detailed research records are kept outside the tracked repository under the repository's documentation policy.

## Reference direction (permanent)

**The Testing VM is always the independent semantic reference. Production
implementations are never the reference for Testing VM semantics.** The
dependency is one-way: production conforms to the independently established
reference. This applies to every instruction, execution mode, supported Sonolus
version and current or future production backend, in all investigations,
regression tests, differential tests, compiler optimizations and version
upgrades. The same rule is in `AGENTS.md`.

- Establish Testing VM semantics from official application behavior, official
  specifications and appropriately classified supporting evidence. Where
  version-specific application behavior contradicts the specification, record
  the discrepancy and follow the application.
- Never derive an expected result from production output, and never change the
  Testing VM to remove a production conformance failure.
- Agreement between production backends does not establish correctness.
  Agreement between the Testing VM and production is not by itself independent
  verification.
- On a discrepancy, check both against independent evidence. Correct production
  where the established reference shows a defect. If independent evidence shows
  the Testing VM is wrong, follow the correction procedure; protected semantics
  need explicit owner authorization.
- Reference code and expected-value calculations must not use production
  execution helpers where sharing would compromise independence.
- The Testing VM puts correctness, clarity and traceability first. Production
  backends may be optimized aggressively while preserving established semantics.

## Testing VM protection

Standing maintenance policy; it adds no release gate. The Testing VM puts
correctness, independence, readability and stability ahead of performance and is
not optimized for execution speed. This supersedes earlier wording that invited
efficiency improvements to it.

Protection applies instruction by instruction, to entries classed `independent`
in `docs/vm-conformance-matrix.json`, for the Sonolus version they were verified
against. Incomplete and partly verified instructions stay open to investigation
and correction under the authorized VM work.

Protection covers the individually established and verified behaviour, not
everything an implementation happens to do: an assumed, documented-only or
provisionally tested behaviour is not protected by being in `RefVm`. Correct it
only after sufficient independent evidence is established and reviewed, with
independently derived regression tests, never merely to match production.

The Testing VM is a reference for real, version-specific Sonolus behavior, not
only for the published specification. When the official specification and the
established behavior of the corresponding official release disagree, the
application's behavior takes precedence, and the discrepancy is recorded with its
sources and affected versions. Prefer direct official-client runtime observation
where practical and label it separately from other evidence. Investigate
ambiguous behavior before changing semantics, and do not apply newer behavior to
earlier versions. Production backends conform to the established,
version-specific Testing VM behavior.

For a protected instruction:

- Do not change its reference behavior without explicit owner authorization.
- Do not change it merely to match production or to resolve a failing
  differential test. Investigate the production divergence against the
  established reference first.
- A proposed semantic correction needs independently justified evidence.
- Keep version-specific behavior when adding support for a newer release.
- Additional regression tests and non-semantic test infrastructure changes are
  allowed when the established behavior is preserved.

Record each authorized semantic change below with its justification, affected
versions and regression coverage.

| Date | Instruction | Versions | Change and justification | Regression coverage |
| --- | --- | --- | --- | --- |
| (none) | | | | |
