//! VM-TEST-03: thin per-backend execution adapters for comparison harnesses.
//!
//! The adapters exist only to run one graph through a backend and report the
//! outcome, the complete relevant block state and an execution class. They never
//! supply an expected value. Expected values live in hand-written tables and
//! are checked against RefVm and against each reachable backend.
//!
//! Execution classes (VM-TEST-04):
//! - `Direct`: the backend executed the graph through its own evaluator.
//! - `Fallback`: the backend executed the graph through another evaluator
//!   (for example a compiled region calling back into the interpreter).
//! - `Rejected`: the backend returned an error for the graph.
//! - `Unreachable`: no public test API reaches the backend. These entries are
//!   listed in `UNREACHABLE_BACKENDS` and are never reported as verified.
//!
//! Only `WatchVm::new` (interpreter, no compiled graph attached) is reachable
//! from integration tests. `CompiledWatchGraph` is `pub(crate)`, Sono-GCC needs
//! `set_sono_gcc_program` (pub(crate)) and a native toolchain, and the browser
//! WASM JIT lives in a separate crate. Those need a test-only accessor proposed
//! in `src/` (not edited by this suite).

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExecutionClass {
    Direct,
    #[allow(dead_code)]
    Fallback,
    Rejected,
    #[allow(dead_code)]
    Unreachable,
}

/// Complete state of one block after a run, as value bits. Zero-valued slots
/// are omitted: a read of an unwritten slot returns 0, so both are equivalent.
pub(super) type BlockState = BTreeMap<usize, u64>;

pub(super) struct BackendRun {
    pub(super) outcome: Result<f64, String>,
    pub(super) class: ExecutionClass,
    pub(super) block: BlockState,
}

/// Backends that no public test API reaches. Each entry is a reason, not a
/// result: none of them is verified by this suite.
pub(super) const UNREACHABLE_BACKENDS: &[(&str, &str)] = &[
    (
        "compiled-graph",
        "the compiled-graph module in src/runtime is pub(crate); no public test entry point",
    ),
    (
        "sono-gcc",
        "the native program setter is pub(crate); precompile needs rustc and a native toolchain",
    ),
    (
        "wasm-jit",
        "the browser JIT lives in web/crates/renderer-core, a separate crate not built by this suite",
    ),
];

fn normalize_block(entries: impl Iterator<Item = (usize, f64)>) -> BlockState {
    entries
        .filter(|(_, value)| value.to_bits() != 0)
        .map(|(slot, value)| (slot, value.to_bits()))
        .collect()
}

/// Reference run (RefVm). This is the expectation source for hand-written
/// composition cases only through its own documented semantics; it is compared
/// against literal expectations, never used to derive them.
pub(super) fn ref_run(
    nodes: &[EngineNode],
    entry: usize,
    preset: &[(i64, usize, f64)],
    block: i64,
) -> BackendRun {
    let mut vm = RefVm::new(nodes);
    for &(b, slot, value) in preset {
        vm.set_mem(b, slot, value);
    }
    let outcome = vm.execute(entry).map_err(|e| e.to_string());
    let state = normalize_block(
        vm.memory
            .iter()
            .filter(|((b, _), _)| *b == block)
            .map(|((_, slot), value)| (*slot, *value)),
    );
    let class = if outcome.is_ok() {
        ExecutionClass::Direct
    } else {
        ExecutionClass::Rejected
    };
    BackendRun {
        outcome,
        class,
        block: state,
    }
}

/// Interpreter run through the public `WatchVm::execute` path. Used only in
/// comparison harnesses (guard: `differential_` prefix).
pub(super) fn differential_interpreter_run(
    nodes: &[EngineNode],
    entry: usize,
    preset: &[(i64, usize, f64)],
    block: i64,
) -> BackendRun {
    let mut vm = WatchVm::new(nodes);
    for &(b, slot, value) in preset {
        vm.memory.set(b, slot, value);
    }
    let outcome = vm.execute(entry).map_err(|e| format!("{e:#}"));
    let state = normalize_block(vm.memory.entries_for_block(block).into_iter());
    let class = if outcome.is_ok() {
        ExecutionClass::Direct
    } else {
        ExecutionClass::Rejected
    };
    BackendRun {
        outcome,
        class,
        block: state,
    }
}
