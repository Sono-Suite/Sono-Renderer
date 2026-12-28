# Production compilation coverage

Which instructions each compiled backend executes itself. This is **not**
semantic conformance: a compiled instruction can be wrong, and a correct
instruction can run only on the interpreter. Conformance evidence is in
[the conformance matrix](vm-conformance-matrix.json) and
[audit](VM_CONFORMANCE_AUDIT.md). Neither record proves the other.

Backends: compiled graph, Sono-GCC, browser Watch-to-WASM JIT. The last two are
experimental and disabled by default.

Classes, per instruction and backend: `direct`, `partial` (only some forms or
arities), `intentional fallback` (context, side effects or architecture; reason
recorded), `unsupported`, `divergent`, `unverified`. A `direct` or `partial`
entry needs a test that shows the compiled path ran.

## Recorded so far

From reading code during investigation batches B1 to B3; nothing here has been
confirmed by executing the compiled path, so every entry is also `unverified`.

Dated note (2026-12-28): the table below was re-read against the source
(`src/sono_gcc/codegen.rs`, `src/sono_gcc.rs`, `web/crates/renderer-core/src/watch_wasm_jit.rs`)
and the routes in `docs/vm-conformance-matrix.json`. The earlier "no dispatch"
and "not recorded" cells for Sono-GCC and the WASM JIT were wrong. Sono-GCC
dispatches every easing family through `ease_parts`, and `Radian`, `Degree` and
`Arctan2` have Sono-GCC arms. The WASM JIT maps `Sinh`, `Cosh`, `Tanh`, `Arctan2`
and all 36 easings to host-bridge identifiers (`watch_wasm_jit.rs` around line 512),
not to inline arms. Cells marked "per matrix" were not re-read in this pass.

| Instructions | Compiled graph | Sono-GCC | WASM JIT |
| --- | --- | --- | --- |
| `Judge`, `JudgeSimple`, `StreamSet`, `ExportValue` | no arm | no arm | no arm |
| `Sinh`, `Cosh`, `Tanh` | no arm | arm (`codegen.rs:73`, `:510`) | host bridge (id 35) |
| Easing: 8 `Quad` and `Cubic` names | arm | arm (`ease_parts`) | host bridge |
| Easing: the other 28 names | no arm | arm (`ease_parts`) | host bridge |
| `Radian`, `Degree` | no arm | arm (`codegen.rs:504-505`) | no arm |
| `Arctan2` | arm (per matrix) | arm (`codegen.rs:480`) | host bridge (id 35) |

The full per-instruction matrix is filled in batch by batch.

## Choosing what to compile

After semantics are established, profile representative real engines. Work on
gaps that materially affect performance: frequently executed instructions,
expensive fallback boundaries, and operations that stop larger regions from
being compiled. Coverage percentage is not a goal. Any expansion preserves the
independently established Testing VM behavior and is checked by actual compiled
execution, differential tests, representative workloads and the post-VM visual
regression audit (VR rows in [the tracker](CAMPAIGN_TRACKER.md)).
