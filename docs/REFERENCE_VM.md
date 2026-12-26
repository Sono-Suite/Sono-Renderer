# Reference VM Correctness Oracle

`tests/reference_vm_oracle.rs` provides a permanent, independent, test-only
**Reference VM (`RefVm`)** for differential correctness testing of
Sono-Renderer's Sonolus 1.1.5 Watch execution against the public
`renderer::runtime::WatchVm` API.

## Purpose & Baseline

- **Baseline revision:** `e19098cb082be4444445ef1024bf2dacca9dd17d5`
- Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
- **Zero production overhead:** lives strictly in `tests/` as a Cargo
  integration test with zero new dependencies and zero changes to `src/`.
- **Strict independence:** does not call `CompiledWatchGraph::eval_compiled`,
  Sono-GCC, WASM JIT, `Memory::entity_mem`, or any internal runtime memory or
  numeric helper.

## Correctness Authority Hierarchy

1. Official Sonolus 1.1.5 specification and verified client behavior
   (<https://wiki.sonolus.com/>).
2. `RefVm` (`tests/reference_vm_oracle.rs`) — minimal, readable, spec-oriented
   oracle with explicit errors for unsupported opcodes and optional enforced
   lifecycle-stage memory permissions.
3. Production desktop interpreter (`WatchVm::eval` / `WatchVm::execute` in
   `src/runtime.rs`) — authoritative runtime oracle for downstream engines.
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
  (stack pointer), growing downward from `4093`.
- **Fail-closed:** unsupported or unknown opcodes return `Err(...)` rather than
  silently returning `0.0`.

## Versioned Behavioral Inventory (Sonolus 1.1.5)

Status legend:
- **Verified:** differentially tested bit-for-bit against `renderer::runtime::WatchVm::execute` in `tests/reference_vm_oracle.rs`.
- **Documented:** implemented in `RefVm` per official Sonolus 1.1.5 contract and covered by unit tests (not yet differentially compared against `WatchVm::execute` due to public-API surface).
- **Pending:** not yet implemented in `RefVm`.

| Family | Operations | Status | Notes |
| --- | --- | --- | --- |
| Scalar arithmetic (18) | `Add`, `Subtract`, `Multiply`, `Divide`, `Mod`, `Rem`, `Power`, `Negate`, `Abs`, `Min`, `Max`, `Clamp`, `Lerp`, `LerpClamped`, `Unlerp`, `UnlerpClamped`, `Remap`, `RemapClamped` | Verified | Binary32 boundary rounding; `Mod` uses `((lhs % rhs) + rhs) % rhs` in `f32`; `Unlerp(min, max, value)`. |
| Comparisons & logic (9) | `Equal`, `NotEqual`, `Greater`, `GreaterOr`, `Less`, `LessOr`, `Not`, `And`, `Or` | Verified | `And` short-circuits on `== 0.0` (else last operand); `Or` short-circuits on `!= 0.0` (else `0.0`). |
| Math (19) | `Floor`, `Ceil`, `Round`, `Trunc`, `Frac`, `Sign`, `Sin`, `Cos`, `Tan`, `Arcsin`, `Arccos`, `Arctan`, `Arctan2`, `Sinh`, `Cosh`, `Tanh`, `Log`, `Radian`, `Degree` | Verified | `Round` uses Rust `f64::round` (ties away from zero; spec leaves ties unspecified). |
| Control flow (11) | `Execute`, `Execute0`, `If`, `While`, `DoWhile`, `Block`, `Break`, `Switch`, `SwitchWithDefault`, `SwitchInteger`, `SwitchIntegerWithDefault` | Verified | Multi-level `Break(count, value)` unwinds `count` enclosing `Block`/`While`/`DoWhile` scopes. |
| Memory direct/shifted/pointed | `Get`, `Set`, `GetShifted`, `SetShifted`, `GetPointed`, `SetPointed`, `SetAdd*`, `SetSubtract*`, `SetMultiply*`, `SetDivide*`, `SetMod*`, `SetRem*`, `SetPower*`, `IncrementPre*`, `IncrementPost*`, `DecrementPre*`, `DecrementPost*` | Verified | `Set*` returns assigned value; `*Pre*` returns old; `*Post*` returns new. |
| Memory copy (1) | `Copy` | Verified | Overlap-safe snapshot copy tested in both forward and backward directions. |
| Judgment (2) | `Judge`, `JudgeSimple` | Verified | Returns `1.0` (Perfect), `2.0` (Great), `3.0` (Good), `0.0` (Miss). |
| Easing (36) | `Ease{In,Out,InOut,OutIn}{Sine,Quad,Cubic,Quart,Quint,Expo,Circ,Back,Elastic}` | Verified | Tested at `0.0`, `0.25`, `0.5`, `0.75`, `1.0`. |
| Stack (14) | `StackInit`, `StackEnter`, `StackLeave`, `StackGrow`, `StackPush`, `StackPop`, `StackGet`, `StackSet`, `StackGetFrame`, `StackSetFrame`, `StackGetPointer`, `StackSetPointer`, `StackGetFramePointer`, `StackSetFramePointer` | Verified | Block `10000` downward-growing layout (`fp=4094`, `sp=4095`, base `4093`). |
| Watch no-ops (2) | `StreamSet`, `ExportValue` | Verified | Evaluate all operands for side effects and return `0.0`. |
| Debug & queries (5) | `DebugLog`, `DebugPause`, `HasSkinSprite`, `HasEffectClip`, `HasParticleEffect` | Verified | Recorded in `RefEffect`; default `WatchVm` has empty resource sets. |
| External effects (4) | `Draw`, `Play`, `PlayScheduled`, `Spawn` | Documented | Deterministic `RefEffect` recording in `RefVm`; differential check requires public `WatchVm` context hooks. |
| Enforced block permissions & checkpoints | `RefStage` write table + `checkpoint()`/`restore()` | Documented | Tested in `ref_vm_enforced_memory_policy_and_checkpoint_restore`; public `WatchVm` does not expose lifecycle-stage setter directly. |
| Remaining families | `DrawCurved*`, `PlayLooped*`, `StopLooped*`, `SpawnParticleEffect`/`MoveParticleEffect`/`DestroyParticleEffect`, `StreamHas`/`StreamGet*`, `JumpLoop`, `Random*`, `TimeTo*`/`BeatTo*` | Pending | Require either runtime stream/BPM/timescale tables or additional `RefEffect` schemas. |

## Backend Differential Matrix

| Test | Compared |
| --- | --- |
| `ref_vm_*` | `RefVm` vs official Sonolus expected values / policy / event recording |
| `differential_*` | `RefVm` vs public `renderer::runtime::WatchVm::execute` (return bits + final memory) |
| `differential_randomized_seeded_graphs` | `RefVm` vs `WatchVm` across 5 fixed seeds × 50 generated depth-3 graphs |

## Numerical Semantics

- Values are rounded to binary32 at Watch boundaries via `f64::from(v as f32)`.
- Variadic arithmetic (`Add`, `Subtract`, `Multiply`, `Divide`, `Power`, `Rem`)
  folds left-to-right with a binary32 rounding step after each operation;
  single-argument `Add(-0.0)` preserves `-0.0`.
- `Mod` implements the Sonolus 1.1.5 mathematical modulus in `f32`:
  `((lhs % rhs) + rhs) % rhs`. `Rem` implements IEEE remainder (`lhs % rhs`).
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
- Engine Watch Functions: <https://wiki.sonolus.com/engine-specs/functions/overview>
- Engine Watch Blocks: <https://wiki.sonolus.com/engine-specs/watch-blocks/overview>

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
- Remaining instruction families (`DrawCurved*`, `PlayLooped*`, `StopLooped*`,
  particle effects, `StreamHas`/`StreamGet*`, `JumpLoop`, `Random*`,
  `TimeTo*`/`BeatTo*`) are listed as **Pending** above.
- `Round` tie-breaking matches Rust's `f64::round` (Sonolus documents nearest
  integer without specifying tie-breaking).
