//! Hidden test entry points for the Testing VM comparison harness (VM-TEST-03).
//!
//! These functions run one Watch graph through a specific production backend
//! and return the outcome, the root's execution class and a block's state. They
//! are `#[doc(hidden)]`, have no effect on production callers, and never supply
//! expected values. Only integration tests call them.

use crate::runtime::{CompiledWatchGraph, WatchVm};
use crate::sono_gcc::SonoGccProgram;
use crate::watch::EngineNode;
use std::sync::Arc;

/// Outcome of one root execution through a production backend.
#[derive(Debug, Clone, PartialEq)]
pub struct TestRun {
    pub outcome: Result<f64, String>,
    /// True when the root node is executed by the backend's own fast path
    /// (compiled op for the compiled graph, native region callback for Sono-GCC).
    pub root_direct: bool,
    /// Non-zero slots of `block` after the run, as `(slot, value)`.
    pub block: Vec<(usize, f64)>,
    /// Why Sono-GCC did not provide a native program for this graph (for
    /// example "no compilable Watch regions"). `None` when a program exists.
    /// Production then runs the graph on the VM, so the run is a fallback.
    pub native_error: Option<String>,
}

fn apply_preset(vm: &mut WatchVm<'_>, preset: &[(i64, usize, f64)]) {
    for &(block, slot, value) in preset {
        vm.memory.set(block, slot, value);
    }
}

fn collect_block(vm: &WatchVm<'_>, block: i64) -> Vec<(usize, f64)> {
    vm.memory
        .entries_for_block(block)
        .into_iter()
        .filter(|(_, value)| value.to_bits() != 0)
        .collect()
}

/// Execute `entry` through the compiled graph (`CompiledWatchGraph`) with the
/// interpreter as its generic fallback.
pub fn run_compiled_graph(
    nodes: &[EngineNode],
    entry: usize,
    preset: &[(i64, usize, f64)],
    block: i64,
) -> TestRun {
    let graph = CompiledWatchGraph::compile(nodes);
    let mut vm = WatchVm::new(nodes);
    vm.set_compiled_graph(Some(&graph));
    apply_preset(&mut vm, preset);
    let outcome = vm.execute(entry).map_err(|e| format!("{e:#}"));
    TestRun {
        outcome,
        root_direct: graph.root_is_direct(entry),
        block: collect_block(&vm, block),
        native_error: None,
    }
}

/// Execute `entry` through Sono-GCC. When native compilation is refused or
/// fails, the run is performed on the VM as production does (`root_direct`
/// false, `native_error` set), so the caller classifies it as a fallback.
pub fn run_sono_gcc(
    nodes: &[EngineNode],
    entry: usize,
    preset: &[(i64, usize, f64)],
    block: i64,
) -> TestRun {
    let program = compile_program(nodes);
    let graph = CompiledWatchGraph::compile(nodes);
    let mut vm = WatchVm::new(nodes);
    vm.set_compiled_graph(Some(&graph));
    let (root_direct, native_error) = match &program {
        Ok(program) => {
            vm.set_sono_gcc_program(Some(program.clone()));
            (program.has_callback(entry), None)
        }
        Err(error) => (false, Some(error.clone())),
    };
    apply_preset(&mut vm, preset);
    let outcome = vm.execute(entry).map_err(|e| format!("{e:#}"));
    TestRun {
        outcome,
        root_direct,
        block: collect_block(&vm, block),
        native_error,
    }
}

/// Compile (or fetch from the process/disk cache) the Sono-GCC program for
/// `nodes`. Refuses experimental names exactly like `sono_gcc::precompile`.
fn compile_program(nodes: &[EngineNode]) -> Result<Arc<SonoGccProgram>, String> {
    if crate::experimental_vm::graph_uses_implemented_experimental(
        nodes.iter().filter_map(|node| node.func.as_deref()),
    ) {
        return Err("sono_gcc compilation is restricted to Strict mode".to_owned());
    }
    SonoGccProgram::compile_cached_detailed_with_progress(nodes, || {})
        .map(|result| result.program)
        .map_err(|e| format!("{e:#}"))
}

/// Run a whole batch graph through Sono-GCC once: the result reports, for each
/// root, whether it has a native region callback. Used to measure native
/// coverage without one native compilation per root.
pub fn sono_gcc_native_roots(nodes: &[EngineNode], roots: &[usize]) -> Result<Vec<bool>, String> {
    let program = compile_program(nodes)?;
    Ok(roots
        .iter()
        .map(|&root| program.has_callback(root))
        .collect())
}
