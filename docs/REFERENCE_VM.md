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
| Scalar arithmetic (18) | `Add`, `Subtract`, `Multiply`, `Divide`, `Mod`, `Rem`, `Power`, `Negate`, `Abs`, `Min`, `Max`, `Clamp`, `Lerp`, `LerpClamped`, `Unlerp`, `UnlerpClamped`, `Remap`, `RemapClamped` | Differential (partly-assumed); `Min`, `Max`, `Clamp`, `Lerp`, `Mod`, `Rem`, `Round` and others are not independent | `Min`/`Max` ignore a NaN operand and return the second operand on a tie (including signed zeros). `Clamp` applies the upper then the lower bound (NaN `x` gives `hi`; inverted bounds give `lo`). Clamped ratios map NaN to 1. `RemapClamped` clamps the result to the ordered output bounds. `Power` returns NaN for a NaN operand or `Power(-1, ±Inf)` and never returns `-0` for a zero result. |
| Comparisons & logic (9) | `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr`, `Not`, `And`, `Or` | Mixed: `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr` are independent; `Not`, `And`, `Or` are partly-assumed | `And` yields the deciding or last operand's own value; `Or` yields the first non-zero operand, else the last. NaN is true. |
| Math (19) | `Floor`, `Ceil`, `Round`, `Trunc`, `Frac`, `Sign`, `Sin`, `Cos`, `Tan`, `Arcsin`, `Arccos`, `Arctan`, `Arctan2`, `Sinh`, `Cosh`, `Tanh`, `Log`, `Radian`, `Degree` | Differential (partly-assumed) | `Round` rounds halves to even. `Radian` and `Degree` multiply by binary32 constants. Transcendentals, `Power` and the easing curves use single-precision routines (`tests/reference_vm/float_math.rs`, compatibility research), not the host math library. |
| Control flow (11) | `Execute`, `Execute0`, `If`, `While`, `DoWhile`, `Block`, `Break`, `Switch`, `SwitchWithDefault`, `SwitchInteger`, `SwitchIntegerWithDefault` | Differential (partly-assumed) | `While`/`DoWhile` yield the zero condition value and are not `Break` levels. `Break` truncates its count; a count below 1 or above the open `Block` depth is ignored and yields the value. |
| Memory direct/shifted/pointed | `Get`, `Set`, `GetShifted`, `SetShifted`, `GetPointed`, `SetPointed`, `SetAdd*`, `SetSubtract*`, `SetMultiply*`, `SetDivide*`, `SetMod*`, `SetRem*`, `SetPower*`, `IncrementPre*`, `IncrementPost*`, `DecrementPre*`, `DecrementPost*` | Differential (partly-assumed); denied writes are silent skips (resolved 2026-12-27, see Evidence Review) | Block ids must match exactly; indices, offsets and strides truncate toward zero (NaN 0, `+Inf` int minimum) with 32-bit wrapping. An address that names nothing reads 0 and ignores writes. Every operand runs before memory is read. |
| Memory copy (1) | `Copy` | Differential (partly-assumed) | Operands truncate; the destination range is clipped to writable slots and overlaps copy like a move. Source slots outside the block read 0 (unverified). |
| Judgment (2) | `Judge`, `JudgeSimple` | Verified (independent, compatibility research) | Returns `1.0` (Perfect), `2.0` (Great), `3.0` (Good), `0.0` (Miss). Windows are inclusive; see the matrix for evidence and limits. |
| Easing (36) | `Ease{In,Out,InOut,OutIn}{Sine,Quad,Cubic,Quart,Quint,Expo,Circ,Back,Elastic}` | Compatibility research | Inputs clamp to [0, 1] (NaN 1); curves are evaluated in binary32. `InOutBack` has no 1.525 factor and `InOutElastic` uses the 10.75 phase. |
| Stack (14) | `StackInit`, `StackEnter`, `StackLeave`, `StackGrow`, `StackPush`, `StackPop`, `StackGet`, `StackSet`, `StackGetFrame`, `StackSetFrame`, `StackGetPointer`, `StackSetPointer`, `StackGetFramePointer`, `StackSetFramePointer` | Differential (partly-assumed); layout v1.1.4-derived | Pointers and offsets truncate like indices; an address outside the 4096 slots reads 0 and ignores writes. Logical indices -1 and -2 reach the pointer slots. The pointer setters yield their operand unchanged. |
| Watch no-ops (2) | `StreamSet`, `ExportValue` | Differential (partly-assumed) | Evaluate all operands for side effects and return `0.0` (1.1.5 compatibility research). |
| Debug & queries (5) | `DebugLog`, `DebugPause`, `HasSkinSprite`, `HasEffectClip`, `HasParticleEffect` | Differential (partly-assumed) | Recorded in `RefEffect`; default `WatchVm` has empty resource sets. `DebugPause` arguments never run. |
| External effects (4) | `Draw`, `Play`, `PlayScheduled`, `Spawn` | Documented | An immediate `Play` does nothing in Watch. A request the stage may not make (render, audio, particle, spawn, life) is dropped after its operands run. |
| Enforced block permissions & checkpoints | `RefStage` write table + `checkpoint()`/`restore()` | Documented | Tested in `ref_vm_enforced_memory_policy_and_checkpoint_restore`; public `WatchVm` does not expose lifecycle-stage setter directly. |
| Random (2) | `Random`, `RandomInteger` | Documented (partly-assumed) | `tests/reference_vm/random.rs`. The official Random page says inclusive, but the 1.1.5 construction is half-open (see Known Limitations); the 1.1.5 mantissa and multiply-high mappings are established from compatibility research; the seed is not established. Sequences are not compared. |
| Time/beat (8) | `BeatToTime`, `BeatToStartingTime`, `BeatToBPM`, `BeatToStartingBeat`, `TimeToScaledTime`, `TimeToStartingScaledTime`, `TimeToStartingTime`, `TimeToTimeScale` | Documented (partly-assumed) | `tests/reference_vm/time_beat.rs`. Binary32 results; no active change gives BPM 0 (so `BeatToTime` divides by zero), scale 1. A host BPM factor is unverified. |
| Streams (4) and JumpLoop | `StreamHas`, `StreamGetValue`, `StreamGetPreviousKey`, `StreamGetNextKey`, `JumpLoop` | Documented (partly-assumed) | `tests/reference_vm/streams_loops.rs`. NaN queries, duplicate keys (last wins) and binary32 interpolation. Stream tables are host-injected; a non-integer id names no stream. |
| Loop audio and particle effects (7) | `PlayLooped`, `PlayLoopedScheduled`, `StopLooped`, `StopLoopedScheduled`, `SpawnParticleEffect`, `MoveParticleEffect`, `DestroyParticleEffect` | Documented (partly-assumed) | `PlayLooped`/`StopLooped` do nothing. A scheduled loop or particle of a loaded resource yields 1 plus a random fraction from the `Random` state; otherwise 0. |
| Draw (1, optional z2-z4) | `Draw` | Documented (partly-assumed) | At least 11 operands; missing z2-z4 are 0 and operands after the 14th never run. |
| Curved draws (6) | `DrawCurvedB`, `DrawCurvedBT`, `DrawCurvedL`, `DrawCurvedLR`, `DrawCurvedR`, `DrawCurvedT` | Documented (partly-assumed) | `tests/reference_vm/curved_and_scheduled.rs`. Operands beyond the required minimum are padded with 0 or ignored, as for `Draw`. Geometry is not evaluated. |
| Scheduled life (1) | `AddLifeScheduled` | Documented (partly-assumed) | `tests/reference_vm/curved_and_scheduled.rs`. The value truncates to an integer. Stages other than `preprocess` drop the request; with no stage it fails closed (assumption). |
| **Still pending** | `BeatToStartingScaledTime`, `BeatToTimeScale` | Pending | Not on the official wiki (HTTP 404 on 2026-12-27). They are project extras, so removing them needs owner approval. |
| **Not applicable to Watch** | `Paint`, `Print` | Not applicable | Not Watch operations, so they are not in the matrix inventory. `Paint` (<https://wiki.sonolus.com/engine-specs/functions/paint>, accessed 2026-12-27) is "only available in tutorial". `Print` (<https://wiki.sonolus.com/engine-specs/functions/print>, accessed 2026-12-27) is "only available in preview". No Watch arm is added, and no behaviour is faked. |

## Backend Differential Matrix

| Test | Compared |
| --- | --- |
| `ref_vm_*` | `RefVm` vs official Sonolus expected values / policy / event recording |
| `differential_*` | `RefVm` vs public `renderer::runtime::WatchVm::execute` (return bits + final memory) |
| `differential_randomized_seeded_graphs` | `RefVm` vs `WatchVm` across 5 fixed seeds × 50 generated depth-3 graphs |
| `findings_testing_vm_expectations_hold` | `RefVm` vs independent expectations for the Phase 1 and 2 finding cases (`tests/reference_vm/findings_dispositions.rs`) |
| `differential_findings_interpreter_agrees_or_is_known` | `WatchVm` vs the same expectations. Mismatches must be listed in `KNOWN_INTERPRETER_DISCREPANCIES`, which fails on new or stale entries. |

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
- `And` stops at the first zero operand and yields it, else yields the last
  operand. `Or` yields the first non-zero operand, else the last operand.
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
- **`Draw` arity:** RefVm accepts 11 or more operands, evaluates at most 14 and pads missing
  depths with 0.
- **`Random` mapping and seed:** 1.1.5 `Random` maps state to `[0,1)`
  through the float mantissa construction, not `x / 2^32`. The seed comes from
  the engine random source during state initialisation, so the old fixed
  seed is a test fixture only.
- **Time/beat not-found paths:** RefVm returns zero BPM and scale 1.0 when no
  change is found. Compatibility research (2026-12-29) shows that no change is
  added before a chart's first one, so a chart whose first BPM change is after
  beat 0 (or has none) gets 0 from `BeatToBPM` and `BeatToStartingBeat`, and
  production now does the same. The time-scale defaults, `BeatToTime` and
  `BeatToStartingTime` before the first change are not independently confirmed.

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
- **Watch block permissions:** RefVm follows Sonolus 1.1.5 (compatibility research);
  `tests/reference_vm/block_write_permissions.rs` holds the literal table. Where 1.1.5
  differs from the official pages the application is followed: 4004 is writable at
  `preprocess` only (this replaces the owner decision of 2026-12-28 to follow the wiki;
  production follows the application as well, since 2027-01-01), 4104 and 1007 are not Watch blocks, and reads of
  4000-4006 at `updateSpawn` yield 0. The write rows of all eight callbacks, those reads, and
  the callbacks that accept `Spawn` and particle effects were checked on 1.1.5.
- **Scope of enforcement:** permissions apply only when a lifecycle stage is set. RefVm
  covers Watch; other Sonolus modes are outside this project's scope.
- **Surplus operands:** on an operation with a fixed operand count, 1.1.5 does not run
  surplus operands and they do not change the result. `DebugLog` is the exception and runs
  all of them. RefVm does the same. Variadic operations are unaffected.
- **Calls that constants show to do nothing:** 1.1.5 then runs every operand, surplus ones
  too: `Break` with a constant count of 0 or less; `Set`, `SetShifted`, `SetPointed` with a
  constant target the callback cannot write; a sound,
  particle or sprite call with a constant id that is not loaded. A write or `Break` then
  returns its last operand. RefVm does the same.
- **Constant reads:** a read or compound write whose constant address is not a block, or is
  the engine ROM, is a constant, so a zero computed from it is positive. Production's compiled backends
  keep a bare ROM read unchanged, so a ROM cell holding -0.0 stays negative there.
- **Switch shapes:** an unpaired operand is ignored and not run; `SwitchWithDefault` takes its
  last operand as the default.
- **Not established:** results with too few operands (RefVm rejects them),
  the `Random` state source, `Copy` source slots outside a block (1.1.5 returns leftover
  memory there, which no reference can reproduce; RefVm reads 0),
  data-dependent block sizes, and the `Or`, `Switch`, `Copy` and shifted-form special cases.
- **Stack setter return values:** `StackSet` and `StackSetFrame` return the assigned value
  (official pages, accessed 2026-12-27). RefVm does this, and so does the native interpreter
  (`src/runtime.rs`, re-checked 2026-12-28; the earlier "returns 0" finding is resolved for the
  interpreter). Compiled-graph and Sono-GCC returns were not re-checked in this review.
  `StackSetPointer` and `StackSetFramePointer` yield their operand (compatibility research,
  2027-01-01); the interpreter and compiled graph still return `0`.
- **Compiler constant folding disagreements (`sonolus.js-compiler`):** where its folding of
  `Round`, `Sign`, `Min`/`Max`, `Not` or `Clamp` differs from 1.1.5, RefVm follows the
  application. `Lerp` uses another formula there (`x*(1-s)+y*s`).
- **Literal tests for documented rules (2026-12-27):** `tests/reference_vm/documented_operations.rs` asserts the
  documented-and-matching shifted and pointed memory variants, `SetAdd`, `Execute`, `Execute0`, `Block`/`Break`,
  `And`/`Or`/`Not`, `Trunc`/`Ceil`/`Floor`, `Clamp`, `Lerp`/`LerpClamped`, `Remap`/`RemapClamped`, the variadic folds,
  `Min`/`Max`, `Negate`/`Abs`, `StackPush`/`StackPop`, `Get` on a missing block and `StreamGetPreviousKey`. These
  are documentation-supported, not independently verified.
- **Random upper bound (documented vs application, no semantic change):** the official Random page says the
  interval is inclusive of `max`. The 1.1.5 construction gives `[min, max)` except through f32 rounding, and
  RefVm follows the application construction, as the evidence hierarchy requires. This is recorded as a
  documented-vs-application discrepancy. `RandomInteger` is half-open in both the page and RefVm.
- **Denied and out-of-range writes** are silent skips that still yield the value, including
  past the end of Temporary Memory.
- **`RandomInteger` mask (2026-12-27):** compatibility research records
  conflicted on a `0x7FFFFFFF` mask after the shift. RefVm applies none,
  following the closer check. Agreement with production is a consistency
  observation only.
- **`Random` sample (resolved 2026-12-27):** both `Random` and `RandomInteger`
  use the pre-step state word; RefVm previously used the post-step word. No clamp in
  the low-level path; production's clamp is a no-op for Single bounds (not changed).
- **Random reversed and non-finite bounds:** `Random` has no bounds check (compatibility research,
  2027-01-01): the formula applies and the generator advances.
- **Random sequences:** not compared with any oracle. The 1.1.5 seed comes from
  the engine random source, so no fixed reference sequence is established.
- **Draw optional depths:** absent z2-z4 are 0 (compatibility research).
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
| 2027-01-01 | `And`, `Or`, `While`, `DoWhile`, `Break` | 1.1.5 | Owner-authorized. Compatibility research: result values and ignored `Break` counts. | `control_flow_compat.rs` |
| 2027-01-01 | Memory `Get`/`Set`/compound/increment/`Copy`, block 4004 write access | 1.1.5 | Owner-authorized. Compatibility research: address conversion, silent out-of-range access, operand order. Entity Input (4004) is writable at `preprocess` only, replacing the 2026-12-28 decision to follow the official pages. | `memory_compat.rs`, `block_write_permissions.rs` |
| 2027-01-01 | Stack operations | 1.1.5 | Owner-authorized. Compatibility research: conversion and out-of-range access. | `memory_compat.rs` |
| 2027-01-01 | `Power`, `Min`, `Max`, `Clamp`, clamped ratios, `RemapClamped`, `Round`, `Radian`, `Degree`, all easing | 1.1.5 | Owner-authorized. Compatibility research: edge values and binary32 evaluation. | `numeric_compat.rs`, `easing_interior.rs` |
| 2027-01-01 | Stream queries, time and beat conversions, `DebugPause` | 1.1.5 | Owner-authorized. Compatibility research: edge queries, precision, unrun arguments. | `numeric_compat.rs`, `time_beat.rs`, `control_flow_compat.rs` |
| 2027-01-01 | `Draw`, curved draws, `Play`, looped audio, particle spawn, scheduled life, stage-gated requests | 1.1.5 | Owner-authorized. Compatibility research: operand handling, no-ops, instance ids. | `effects.rs`, `curved_and_scheduled.rs`, `control_flow_compat.rs` |
| 2027-01-01 | Stack pointer setters, `Copy`, `Spawn`, resource and stream ids, `Random`, particle loop flag, debug calls | 1.1.5 | Owner-authorized. Compatibility research: second independent review; operand results, 32-bit wrapping and silent handling of ids that name nothing. | `memory_compat.rs`, `numeric_compat.rs`, `control_flow_compat.rs` |

As of v1.3.9 no known discrepancy between RefVm and a production backend is
recorded in `findings_dispositions.rs`, `backend_runs.rs` or `composition.rs`.
That is agreement on the tested cases, not proof of conformance.
