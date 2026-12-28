use super::super::*;
use crate::runtime::CompiledWatchGraph;
use crate::watch::EngineNode;
use serde_json::json;

struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn usize(&mut self, max: usize) -> usize {
        (self.next() as usize) % max
    }

    fn choice<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.usize(items.len())]
    }
}

struct GraphBuilder {
    nodes: Vec<EngineNode>,
}

impl GraphBuilder {
    fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    fn val(&mut self, v: f64) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(EngineNode {
            func: None,
            args: Vec::new(),
            value: Some(json!(v)),
            extra: Default::default(),
        });
        idx
    }

    fn call(&mut self, func: &str, args: &[usize]) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(EngineNode {
            func: Some(func.to_owned()),
            args: args.iter().map(|&a| json!(a)).collect(),
            value: None,
            extra: Default::default(),
        });
        idx
    }

    fn edge_leaf(&mut self, rng: &mut XorShift64) -> usize {
        match rng.usize(12) {
            0 => self.val(0.0),
            1 => self.val(-0.0),
            2 => {
                let z = self.val(0.0);
                self.call("Divide", &[z, z]) // NaN
            }
            3 => {
                let o = self.val(1.0);
                let z = self.val(0.0);
                self.call("Divide", &[o, z]) // +Inf
            }
            4 => {
                let no = self.val(-1.0);
                let z = self.val(0.0);
                self.call("Divide", &[no, z]) // -Inf
            }
            5 => self.val(1e-100),
            6 => self.val(1e100),
            7 => self.val(std::f64::consts::PI),
            8 => self.val(-std::f64::consts::FRAC_PI_2),
            _ => {
                let raw = ((rng.next() % 401) as f64 - 200.0) * 0.25;
                self.val(raw)
            }
        }
    }

    fn gen_expr(&mut self, rng: &mut XorShift64, depth: usize) -> usize {
        if depth == 0 || (depth <= 2 && rng.usize(4) == 0) {
            return self.edge_leaf(rng);
        }

        match rng.usize(10) {
            // Unary math / trig / libm
            0 | 1 => {
                let op = *rng.choice(&[
                    "Abs", "Sign", "Negate", "Not", "Frac", "Floor", "Ceil", "Round", "Sin", "Cos",
                    "Tan", "Sinh", "Cosh", "Tanh", "Arcsin", "Arccos", "Arctan", "Log",
                ]);
                let a = self.gen_expr(rng, depth - 1);
                self.call(op, &[a])
            }
            // Binary arithmetic & math
            2 | 3 => {
                let op = *rng.choice(&[
                    "Add", "Subtract", "Multiply", "Divide", "Mod", "Power", "Min", "Max",
                    "Arctan2",
                ]);
                let a = self.gen_expr(rng, depth - 1);
                let b = self.gen_expr(rng, depth - 1);
                self.call(op, &[a, b])
            }
            // Comparisons
            4 => {
                let op = *rng.choice(&[
                    "Equal",
                    "NotEqual",
                    "Greater",
                    "GreaterOr",
                    "Less",
                    "LessOr",
                ]);
                let a = self.gen_expr(rng, depth - 1);
                let b = self.gen_expr(rng, depth - 1);
                self.call(op, &[a, b])
            }
            // Variadic arithmetic / boolean
            5 => {
                let op = *rng.choice(&["Add", "Multiply", "And", "Or"]);
                let arity = 2 + rng.usize(3);
                let args: Vec<usize> = (0..arity).map(|_| self.gen_expr(rng, depth - 1)).collect();
                self.call(op, &args)
            }
            // Conditionals
            6 => {
                let cond = self.gen_expr(rng, depth - 1);
                let t_br = self.gen_expr(rng, depth - 1);
                let f_br = self.gen_expr(rng, depth - 1);
                self.call("If", &[cond, t_br, f_br])
            }
            // Clamp / Lerp / Unlerp
            7 => {
                let op = *rng.choice(&["Clamp", "Lerp", "LerpClamped", "Unlerp", "UnlerpClamped"]);
                let a = self.gen_expr(rng, depth - 1);
                let b = self.gen_expr(rng, depth - 1);
                let c = self.gen_expr(rng, depth - 1);
                self.call(op, &[a, b, c])
            }
            // Remap / RemapClamped
            8 => {
                let op = *rng.choice(&["Remap", "RemapClamped"]);
                let args: Vec<usize> = (0..5).map(|_| self.gen_expr(rng, depth - 1)).collect();
                self.call(op, &args)
            }
            // SwitchWithDefault
            _ => {
                let disc = self.gen_expr(rng, depth - 1);
                let c0 = self.val(0.0);
                let v0 = self.gen_expr(rng, depth - 1);
                let c1 = self.val(1.0);
                let v1 = self.gen_expr(rng, depth - 1);
                let def = self.gen_expr(rng, depth - 1);
                self.call("SwitchWithDefault", &[disc, c0, v0, c1, v1, def])
            }
        }
    }
}

fn results_match(expected: &anyhow::Result<f64>, actual: &anyhow::Result<f64>) -> bool {
    match (expected, actual) {
        (Ok(e), Ok(a)) => (e.is_nan() && a.is_nan()) || e.to_bits() == a.to_bits(),
        (Err(e), Err(a)) => e.root_cause().to_string() == a.root_cause().to_string(),
        _ => false,
    }
}

#[test]
fn differential_parity_fuzzer_eval_vs_compiled_exact_bits() {
    let mut rng = XorShift64(0x504F_5254_5F46_555A);
    let mut compared = 0usize;
    let mut nan_count = 0usize;
    let mut inf_count = 0usize;

    for case in 0..256usize {
        let mut builder = GraphBuilder::new();
        let depth = 1 + (case % 4);
        let root = builder.gen_expr(&mut rng, depth);
        let compiled = CompiledWatchGraph::compile(&builder.nodes);

        let mut vm_oracle = WatchVm::new(&builder.nodes);
        vm_oracle.compiled_graph = None;
        let expected = vm_oracle.execute(root);

        let mut vm_compiled = WatchVm::new(&builder.nodes);
        vm_compiled.compiled_graph = Some(&compiled);
        let actual = vm_compiled.execute(root);

        if let Ok(v) = expected {
            if v.is_nan() {
                nan_count += 1;
            } else if v.is_infinite() {
                inf_count += 1;
            }
        }

        assert!(
            results_match(&expected, &actual),
            "case {case} mismatch:\n  expected (eval): {expected:?}\n  actual (compiled): {actual:?}\n  root={root} nodes={:?}",
            builder.nodes
        );
        compared += 1;
    }

    assert_eq!(compared, 256);
    assert!(nan_count > 0, "fuzzer should exercise NaN edge cases");
    assert!(inf_count > 0, "fuzzer should exercise Inf edge cases");
}

#[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
#[test]
fn differential_parity_fuzzer_sono_gcc_coverage_matches_node_count() {
    let mut rng = XorShift64(0x4743_435F_434F_5631);
    for case in 0..32usize {
        let mut builder = GraphBuilder::new();
        let depth = 1 + (case % 3);
        let _root = builder.gen_expr(&mut rng, depth);
        let op_cov = crate::sono_gcc::inspect_operation_coverage(&builder.nodes);
        let summary = crate::sono_gcc::inspect_coverage(&builder.nodes);
        assert_eq!(
            op_cov.len(),
            builder.nodes.len(),
            "case {case}: per-node coverage length must match node count"
        );
        assert_eq!(
            summary.graph_nodes,
            builder.nodes.len(),
            "case {case}: graph_nodes ({}) must match node count ({})",
            summary.graph_nodes,
            builder.nodes.len()
        );
    }
}

#[test]
fn differential_parity_denied_entity_memory_write_is_a_silent_skip_on_the_dense_path() {
    use crate::watch_runtime::LifecycleStage as Stage;

    // Entity Memory (4000) is read-only at updateSpawn. A denied Set must be a
    // silent skip that returns the assigned value (Testing VM and 1.1.5 rule),
    // including on the dense entity fast path used by the compiled graph.
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value": 4000}, {"value": 0}, {"value": 5.5},
        {"func": "Set", "args": [0, 1, 2]}
    ]))
    .unwrap();
    let compiled = CompiledWatchGraph::compile(&nodes);

    let mut vm_oracle = WatchVm::new(&nodes);
    vm_oracle.compiled_graph = None;
    vm_oracle.context.lifecycle_stage = Some(Stage::UpdateSpawn as u8);
    vm_oracle.context.entity_id = Some(0);
    vm_oracle.context.entity_memory_length = Some(1);
    vm_oracle.memory.set(4000, 0, -1.0);
    let expected = vm_oracle.execute(3);

    let mut vm_compiled = WatchVm::new(&nodes);
    // The compiled path runs only with accounting disabled.
    vm_compiled.set_accounting(false);
    vm_compiled.compiled_graph = Some(&compiled);
    vm_compiled.context.lifecycle_stage = Some(Stage::UpdateSpawn as u8);
    vm_compiled.context.entity_id = Some(0);
    vm_compiled.context.entity_memory_length = Some(1);
    vm_compiled.memory.set(4000, 0, -1.0);
    let actual = vm_compiled.execute(3);

    assert_eq!(
        expected.as_ref().ok().copied(),
        Some(5.5),
        "interpreter denied Set return"
    );
    assert!(
        results_match(&expected, &actual),
        "denied dense Set at updateSpawn: eval={expected:?} compiled={actual:?}"
    );
    assert_eq!(
        vm_oracle.memory.get(4000, 0),
        -1.0,
        "interpreter denied Set mutated memory"
    );
    assert_eq!(
        vm_compiled.memory.get(4000, 0),
        -1.0,
        "compiled denied Set mutated memory"
    );
}

#[test]
fn differential_parity_entity_input_writes_follow_the_watch_policy() {
    use crate::watch_runtime::LifecycleStage as Stage;

    // Entity Input (4004) is writable in every callback stage except updateSpawn.
    // Interpreter and compiled-graph evaluation must agree on the committed value.
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value": 4004}, {"value": 0}, {"value": 5.5},
        {"func": "Set", "args": [0, 1, 2]}
    ]))
    .unwrap();
    let compiled = CompiledWatchGraph::compile(&nodes);
    let stages = [
        Stage::Preprocess,
        Stage::SpawnTime,
        Stage::DespawnTime,
        Stage::UpdateSpawn,
        Stage::Initialize,
        Stage::UpdateSequential,
        Stage::UpdateParallel,
        Stage::Terminate,
    ];
    for stage in stages {
        let expected_memory = if stage == Stage::UpdateSpawn {
            -1.0
        } else {
            5.5
        };

        let mut vm_oracle = WatchVm::new(&nodes);
        vm_oracle.compiled_graph = None;
        vm_oracle.context.lifecycle_stage = Some(stage as u8);
        vm_oracle.memory.set(4004, 0, -1.0);
        let expected = vm_oracle.execute(3);

        let mut vm_compiled = WatchVm::new(&nodes);
        vm_compiled.compiled_graph = Some(&compiled);
        vm_compiled.context.lifecycle_stage = Some(stage as u8);
        vm_compiled.memory.set(4004, 0, -1.0);
        let actual = vm_compiled.execute(3);

        assert!(
            results_match(&expected, &actual),
            "Entity Input Set at {stage:?}: eval={expected:?} compiled={actual:?}"
        );
        assert_eq!(
            vm_oracle.memory.get(4004, 0),
            expected_memory,
            "interpreter Entity Input commit at {stage:?}"
        );
        assert_eq!(
            vm_compiled.memory.get(4004, 0),
            expected_memory,
            "compiled Entity Input commit at {stage:?}"
        );
    }
}

#[allow(dead_code)] // unused where the 3-way test is compiled out (wasm32, browser-core)
/// Visible skip record: prints a `SKIPPED` line (shown with `--nocapture`) and
/// appends it to `<target>/test-skips.log`, which CI prints after the test step.
/// Mirrors `tests/support/skip_report.rs`; kept local because `src/` cannot
/// include files from `tests/`.
fn report_skip(test: &str, reason: &str) {
    use std::io::Write;
    eprintln!("SKIPPED {test}: {reason}");
    let path = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => std::path::PathBuf::from(dir).join("test-skips.log"),
        None => std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-skips.log"),
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "SKIPPED {test}: {reason}");
    }
}

#[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
#[test]
fn differential_parity_fuzzer_3way_eval_compiled_sono_gcc() {
    use std::sync::Arc;

    // Combine 32 deterministic seeded expression trees into a single graph so
    // `SonoGccProgram::compile` runs only once (using the isolated test cache).
    let mut rng = XorShift64(0x3357_4159_5041_5249);
    let mut builder = GraphBuilder::new();
    let mut roots = Vec::with_capacity(32);
    for case in 0..32usize {
        let depth = 1 + (case % 3);
        roots.push(builder.gen_expr(&mut rng, depth));
    }

    let program = match crate::sono_gcc::SonoGccProgram::compile(&builder.nodes) {
        Ok((program, _, _, _)) => Arc::new(program),
        Err(err) => {
            let msg = format!("{err:#}");
            if cfg!(not(windows))
                || msg.contains("only on Windows")
                || msg.contains("not found")
                || msg.contains("No such file")
                || msg.contains("cannot find")
            {
                report_skip(
                    "differential_parity_fuzzer_3way_eval_compiled_sono_gcc",
                    &format!("sono_gcc unsupported on this host ({msg})"),
                );
                return;
            }
            panic!("SonoGccProgram::compile failed unexpectedly: {msg}");
        }
    };

    let compiled = CompiledWatchGraph::compile(&builder.nodes);
    let mut native_regions_checked = 0usize;
    let mut nan_count = 0usize;
    let mut inf_count = 0usize;
    let mut ok_count = 0usize;

    for (case, &root) in roots.iter().enumerate() {
        let mut vm_oracle = WatchVm::new(&builder.nodes);
        vm_oracle.compiled_graph = None;
        let expected = vm_oracle.execute(root);

        let mut vm_compiled = WatchVm::new(&builder.nodes);
        vm_compiled.compiled_graph = Some(&compiled);
        let actual_compiled = vm_compiled.execute(root);

        let mut vm_gcc = WatchVm::new(&builder.nodes);
        vm_gcc.compiled_graph = None;
        vm_gcc.set_sono_gcc_program(Some(Arc::clone(&program)));
        let actual_gcc = vm_gcc.execute(root);

        if program.region(root).is_some() {
            native_regions_checked += 1;
        }
        if let Ok(v) = expected {
            ok_count += 1;
            if v.is_nan() {
                nan_count += 1;
            } else if v.is_infinite() {
                inf_count += 1;
            }
        }

        assert!(
            results_match(&expected, &actual_compiled),
            "3-way case {case} (eval vs compiled) mismatch:\n  eval={expected:?}\n  compiled={actual_compiled:?}\n  root={root}"
        );
        assert!(
            results_match(&expected, &actual_gcc),
            "3-way case {case} (eval vs sono_gcc) mismatch:\n  eval={expected:?}\n  sono_gcc={actual_gcc:?}\n  root={root} region={}",
            program.region(root).is_some()
        );
    }

    assert!(
        native_regions_checked > 0,
        "expected at least one fuzzed root to execute via a compiled sono_gcc region"
    );
    eprintln!(
        "differential_parity_fuzzer_3way_eval_compiled_sono_gcc: {} roots, {ok_count} evaluated, {nan_count} NaN, {inf_count} infinite (expected-value coverage)",
        roots.len()
    );
    assert_eq!(roots.len(), 32, "fuzzer must generate 32 roots");
    assert!(
        nan_count > 0 || inf_count > 0,
        "fuzzer must cover special values (NaN or infinity) in the expected results"
    );
    assert!(
        ok_count > 0,
        "at least one fuzzed root must evaluate without error on the interpreter oracle"
    );
}
