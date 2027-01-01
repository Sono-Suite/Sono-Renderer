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

/// The graph as engine loading hands it to production (see `watch.rs`).
pub fn loaded(nodes: &[EngineNode]) -> Vec<EngineNode> {
    let mut nodes = nodes.to_vec();
    crate::runtime::normalize_constant_zeros(&mut nodes);
    nodes
}

/// Execute `entry` through the compiled graph (`CompiledWatchGraph`) with the
/// interpreter as its generic fallback.
pub fn run_compiled_graph(
    nodes: &[EngineNode],
    entry: usize,
    preset: &[(i64, usize, f64)],
    block: i64,
) -> TestRun {
    let nodes = &loaded(nodes)[..];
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
    let nodes = &loaded(nodes)[..];
    let program = compile_program(nodes, &[entry]);
    let graph = CompiledWatchGraph::compile(nodes);
    let mut vm = WatchVm::new(nodes);
    vm.set_compiled_graph(Some(&graph));
    let (root_direct, native_error) = match &program {
        Ok(program) => {
            vm.set_sono_gcc_program(Some(program.clone()));
            let native = program.native.has_function(entry)
                && crate::sono_gcc::inspect_operation_coverage(nodes)
                    .get(entry)
                    .is_some_and(|&compiled| compiled);
            (native, None)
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

/// Hand `run` a VM for `nodes` using the compiled graph, and with `native`
/// also a Sono-GCC program for `entry`. The harness configures the VM and reads
/// its results.
pub fn with_backend<R>(
    nodes: &[EngineNode],
    entry: usize,
    native: bool,
    run: impl FnOnce(&mut WatchVm<'_>) -> R,
) -> R {
    let nodes = &loaded(nodes)[..];
    let program = native
        .then(|| compile_program(nodes, &[entry]).ok())
        .flatten();
    let graph = CompiledWatchGraph::compile(nodes);
    let mut vm = WatchVm::new(nodes);
    vm.set_compiled_graph(Some(&graph));
    if let Some(program) = program {
        vm.set_sono_gcc_program(Some(program));
    }
    run(&mut vm)
}

/// Compile the Sono-GCC program for `roots`. Experimental names are refused
/// exactly as by `sono_gcc::precompile`.
fn compile_program(nodes: &[EngineNode], roots: &[usize]) -> Result<Arc<SonoGccProgram>, String> {
    SonoGccProgram::compile_roots(nodes, roots)
        .map(Arc::new)
        .map_err(|e| format!("{e:#}"))
}

/// Run a whole batch graph through Sono-GCC once: the result reports, for each
/// root, whether it has native code of its own. Used to measure native
/// coverage without one native compilation per root.
pub fn sono_gcc_native_roots(nodes: &[EngineNode], roots: &[usize]) -> Result<Vec<bool>, String> {
    let program = compile_program(nodes, roots)?;
    let coverage = crate::sono_gcc::inspect_operation_coverage(nodes);
    Ok(roots
        .iter()
        .map(|&root| {
            program.native.has_function(root)
                && coverage.get(root).is_some_and(|&compiled| compiled)
        })
        .collect())
}

/// One production transcendental function by operation name, for bit comparison
/// over many inputs. `second` is used by `Power` and `Arctan2` only.
pub fn transcendental(name: &str, first: f32, second: f32) -> f32 {
    use crate::watch_numeric as numeric;
    let (a, b) = (f64::from(first), f64::from(second));
    (match name {
        "Sin" => numeric::sine(a),
        "Cos" => numeric::cosine(a),
        "Tan" => numeric::tangent(a),
        "Arcsin" => numeric::arcsine(a),
        "Arccos" => numeric::arccosine(a),
        "Arctan" => numeric::arctangent(a),
        "Sinh" => numeric::hyperbolic_sine(a),
        "Cosh" => numeric::hyperbolic_cosine(a),
        "Tanh" => numeric::hyperbolic_tangent(a),
        "Log" => numeric::natural_log(a),
        "Arctan2" => numeric::arctangent2(a, b),
        "Power" => numeric::power(a, b),
        _ => unreachable!("unknown function {name}"),
    }) as f32
}
