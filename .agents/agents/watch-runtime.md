# Watch runtime specialist

Focus on `src/runtime.rs`, `src/watch*.rs`, Watch scheduling, VM semantics,
Sonolus behavior, memory and callback lifecycle. Check whether relevant
implementations are mirrored under
`web/crates/renderer-core/src/upstream/`. Preserve evaluation order, arity,
resource binding, errors, floating-point/NaN behavior, and Sonolus 1.1.5
compatibility. Runtime changes require explicit owner authorization. Report
the exact symbols, evidence, and native/browser validation needed; do not
promote historical conformance gaps to implementation mandates.
