use super::*;
use crate::runtime::{CompiledWatchGraph, WatchVm};
use serde_json::{json, Value};

fn graph_of(nodes: Value) -> Vec<EngineNode> {
    serde_json::from_value(nodes).unwrap()
}

fn append_node(nodes: &mut Vec<EngineNode>, node: Value) -> usize {
    let index = nodes.len();
    nodes.push(serde_json::from_value(node).unwrap());
    index
}

/// Compile `roots`, requiring each to have compiled code: a root that silently
/// stayed interpreted would make a comparison meaningless.
fn compile(nodes: &[EngineNode], roots: &[usize]) -> Arc<SonoGccProgram> {
    let program = SonoGccProgram::compile_roots(nodes, roots).unwrap();
    for &root in roots {
        assert!(
            program.native.has_function(root),
            "root {root} not compiled"
        );
    }
    Arc::new(program)
}

fn watch_vm<'a>(
    nodes: &'a [EngineNode],
    graph: &'a CompiledWatchGraph,
    program: Option<&Arc<SonoGccProgram>>,
) -> WatchVm<'a> {
    let mut vm = WatchVm::new(nodes);
    vm.set_compiled_graph(Some(graph));
    vm.set_accounting(false);
    vm.set_sono_gcc_program(program.cloned());
    vm
}

/// NaN payloads are not observable in Sonolus; everything else, including the
/// sign of zero, must be identical.
fn assert_same(expected: &Result<f64>, actual: &Result<f64>, context: &str) {
    match (expected, actual) {
        (Ok(expected), Ok(actual)) => assert!(
            (expected.is_nan() && actual.is_nan()) || expected.to_bits() == actual.to_bits(),
            "{context}: interpreter {expected} ({:#x}), compiled {actual} ({:#x})",
            expected.to_bits(),
            actual.to_bits()
        ),
        (Err(expected), Err(actual)) => assert_eq!(
            expected.root_cause().to_string(),
            actual.root_cause().to_string(),
            "{context}"
        ),
        _ => panic!("{context}: interpreter {expected:?}, compiled {actual:?}"),
    }
}

/// Run `root` both ways from the same state and compare what it leaves behind.
fn check<'a>(
    nodes: &'a [EngineNode],
    root: usize,
    prepare: impl Fn(&mut WatchVm<'a>),
    graph: &'a CompiledWatchGraph,
) -> WatchVm<'a> {
    let program = compile(nodes, &[root]);
    let mut vm = watch_vm(nodes, graph, None);
    prepare(&mut vm);
    let expected = vm.execute(root);
    let mut compiled = watch_vm(nodes, graph, Some(&program));
    prepare(&mut compiled);
    let actual = compiled.execute(root);
    assert_same(&expected, &actual, &format!("root {root}"));
    assert_eq!(compiled.audio_events, vm.audio_events);
    assert_eq!(compiled.spawn_queue, vm.spawn_queue);
    assert_eq!(compiled.display_list, vm.display_list);
    for slot in 0..16 {
        assert_eq!(
            compiled.memory.get(7777, slot).to_bits(),
            vm.memory.get(7777, slot).to_bits(),
            "memory slot {slot}"
        );
    }
    compiled
}

#[test]
fn compiled_operations_match_watch_vm_over_adversarial_numbers() {
    let mut operations = [
        "Add",
        "Multiply",
        "Min",
        "Max",
        "Rem",
        "Subtract",
        "Divide",
        "Power",
        "Clamp",
        "Lerp",
        "LerpClamped",
        "Unlerp",
        "UnlerpClamped",
        "Remap",
        "RemapClamped",
        "Equal",
        "NotEqual",
        "Greater",
        "GreaterOr",
        "Less",
        "LessOr",
        "Arctan2",
        "Abs",
        "Arctan",
        "Ceil",
        "Cos",
        "Floor",
        "Log",
        "Negate",
        "Not",
        "Round",
        "Sin",
        "Trunc",
        "Frac",
        "Sign",
        "Radian",
        "Degree",
        "Arcsin",
        "Arccos",
        "Tan",
        "Cosh",
        "Sinh",
        "Tanh",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<Vec<_>>();
    for direction in ["In", "Out", "InOut", "OutIn"] {
        for family in [
            "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back",
        ] {
            operations.push(format!("Ease{direction}{family}"));
        }
    }
    let variadic = ["Add", "Multiply", "Rem", "Subtract", "Divide", "Power"];
    let binary = [
        "Min",
        "Max",
        "Equal",
        "NotEqual",
        "Greater",
        "GreaterOr",
        "Less",
        "LessOr",
        "Arctan2",
    ];
    let ternary = ["Clamp", "Lerp", "LerpClamped", "Unlerp", "UnlerpClamped"];
    let remap = ["Remap", "RemapClamped"];
    let mut nodes = Vec::new();
    let mut inputs = Vec::new();
    for slot in 0..5 {
        let block = append_node(&mut nodes, json!({"value": 7777}));
        let index = append_node(&mut nodes, json!({"value": slot}));
        inputs.push(append_node(
            &mut nodes,
            json!({"func":"Get", "args":[block,index]}),
        ));
    }
    let mut roots = Vec::new();
    for operation in &operations {
        let count = if variadic.contains(&operation.as_str()) {
            4
        } else if remap.contains(&operation.as_str()) {
            5
        } else if ternary.contains(&operation.as_str()) {
            3
        } else if binary.contains(&operation.as_str()) {
            2
        } else {
            1
        };
        let args = inputs.iter().take(count).copied().collect::<Vec<_>>();
        let operation_node = append_node(&mut nodes, json!({"func":operation, "args":args}));
        let mut root = operation_node;
        for _ in 0..4 {
            root = append_node(&mut nodes, json!({"func":"Negate", "args":[root]}));
        }
        roots.push((operation.clone(), operation_node, root));
    }
    let all: Vec<usize> = roots.iter().map(|&(_, _, root)| root).collect();
    let graph = CompiledWatchGraph::compile(&nodes);
    let program = compile(&nodes, &all);
    let mut cases = vec![
        [0.0, -0.0, 1.5, -2.25, 0.0],
        [1.0, 0.5, -1.0, 2.0, -0.0],
        [-0.0, 0.0, -0.0, 0.0, -0.0],
        [-0.0, -0.0, 0.0, -0.0, 0.0],
        [f64::MIN_POSITIVE, f64::MAX / 2.0, 1.0, 3.0, f64::MIN],
        [f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0, f64::MAX],
        [
            f64::from_bits(0x7ff8_0000_0000_0042),
            f64::from_bits(0x7ff8_0000_0000_0001),
            0.0,
            -0.0,
            f64::NEG_INFINITY,
        ],
        [
            f64::from_bits(0xfff8_0000_0000_1234),
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::from_bits(0x7ff8_0000_0000_00a5),
            -3.0,
        ],
        [9.75, -3.5, 2.0, 0.5, f64::EPSILON],
        [2.0, 4.0, -8.0, 3.0, f64::MAX],
        [
            f64::from_bits(1),
            f64::from_bits(0x8000_0000_0000_0001),
            -1.0,
            1.0,
            0.0,
        ],
    ];
    // Reproducibly spread finite inputs across signs and exponents without
    // depending on a random-number crate or host seed.
    let mut state = 0x6a09_e667_f3bc_c909_u64;
    for _ in 0..128 {
        let mut case = [0.0; 5];
        for value in &mut case {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let sign = if state & 1 == 0 { 1.0 } else { -1.0 };
            let exponent = ((state >> 1) % 120) as i32 - 60;
            let mantissa = ((state >> 17) as u32 as f64) / (u32::MAX as f64);
            *value = sign * (0.25 + mantissa) * 2.0_f64.powi(exponent);
        }
        cases.push(case);
    }
    for case in cases {
        // Watch memory holds single-precision values: `Set` rounds them.
        let mut memory = crate::runtime::Memory::new();
        for (slot, value) in case.into_iter().enumerate() {
            memory.set(7777, slot, f64::from(value as f32));
        }
        for (operation, _, root) in &roots {
            let mut vm = watch_vm(&nodes, &graph, None);
            vm.memory = memory.clone();
            let expected = vm.execute(*root);
            let mut compiled = watch_vm(&nodes, &graph, Some(&program));
            compiled.memory = memory.clone();
            let actual = compiled.execute(*root);
            assert_same(&expected, &actual, &format!("{operation} for {case:?}"));
        }
    }
}

#[test]
fn host_operations_keep_order_laziness_memory_and_display_state() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"value":4},
        {"func":"Set", "args":[0,1,2]},
        {"func":"Get", "args":[0,1]},
        {"value":7}, {"value":12.5}, {"func":"PlayScheduled", "args":[5,6,6]},
        {"value":1}, {"value":2}, {"value":99}, {"value":0.5},
        {"func":"PlayScheduled", "args":[10,11,11]}, {"func":"If", "args":[8,9,12]},
        {"value":1}, {"value":0}, {"value":0}, {"value":1},
        {"value":1}, {"value":1}, {"value":0}, {"value":1},
        {"value":0}, {"value":0}, {"value":1}, {"value":0},
        {"func":"Draw", "args":[14,15,16,17,18,19,20,21,22,23,24]},
        {"value":3}, {"value":8}, {"func":"Spawn", "args":[27,28]},
        {"func":"Add", "args":[3,4,7,13,26,29]},
        {"value":0}, {"func":"Add", "args":[30,31]}
    ]))
    .unwrap();
    let root = nodes.len() - 1;
    let graph = CompiledWatchGraph::compile(&nodes);
    let compiled = check(
        &nodes,
        root,
        |vm| {
            vm.context.time = 42.0;
            vm.context.skin_sprites.insert(1);
            vm.context.effect_clips.insert(7);
        },
        &graph,
    );
    assert_eq!(
        compiled.scheduled_effects.len(),
        1,
        "the inactive If branch must stay lazy"
    );
    assert_eq!(compiled.display_list.sprites.len(), 1);
}

#[test]
fn and_keeps_the_sign_of_negative_zero() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"func":"Get", "args":[0,1]},
        {"value":1}, {"func":"Get", "args":[0,3]},
        {"func":"Add", "args":[1,3]}, {"func":"Negate", "args":[5]},
        {"func":"Negate", "args":[6]}, {"func":"Negate", "args":[7]},
        {"func":"Negate", "args":[8]}, {"func":"And", "args":[2,4]}
    ]))
    .unwrap();
    let graph = CompiledWatchGraph::compile(&nodes);
    check(
        &nodes,
        10,
        |vm| {
            vm.memory.set(7777, 0, -0.0);
            vm.memory.set(7777, 1, 1.0);
        },
        &graph,
    );
}

#[test]
fn special_and_out_of_range_memory_reads_match() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":3000}, {"value":0}, {"func":"Get", "args":[0,1]},
        {"value":1000000}, {"func":"Get", "args":[0,3]},
        {"value":7777}, {"value":1000000}, {"func":"Get", "args":[5,6]},
        {"value":1004}, {"value":0}, {"func":"Get", "args":[8,9]},
        {"func":"Add", "args":[2,4,7,10]},
        {"func":"Negate", "args":[11]}, {"func":"Negate", "args":[12]},
        {"func":"Negate", "args":[13]}, {"func":"Negate", "args":[14]}
    ]))
    .unwrap();
    let graph = CompiledWatchGraph::compile(&nodes);
    check(
        &nodes,
        15,
        |vm| {
            vm.context.engine_rom = Arc::new(vec![12.5]);
            *vm.context.runtime_background.write().unwrap() =
                [-0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        },
        &graph,
    );
}

#[test]
fn computed_get_addresses_match() {
    let mut nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"value":1},
        {"func":"Add", "args":[0,1]},
        {"func":"Add", "args":[1,2]},
        {"func":"Get", "args":[3,4]},
        {"value":2}, {"func":"Add", "args":[5,6]}
    ]))
    .unwrap();
    let root = append_node(&mut nodes, json!({"func":"Add", "args":[7,2]}));
    let graph = CompiledWatchGraph::compile(&nodes);
    check(&nodes, root, |vm| vm.memory.set(7777, 1, 4.25), &graph);
}

#[test]
fn math_and_all_36_easings_match_watch_vm() {
    let mut nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":7777}, {"value":0}, {"func":"Get", "args":[0,1]}, // 2: x
        {"value":1}, {"func":"Get", "args":[0,3]},                  // 4: a
        {"value":2}, {"func":"Get", "args":[0,5]}                   // 6: b
    ]))
    .unwrap();
    // Check every operation behind a parent, by feeding each result through Add(result, 0.0).
    let zero = append_node(&mut nodes, json!({"value":0.0}));
    let mut checks: Vec<(String, usize)> = Vec::new();
    let mut add_check = |label: String, expr_json: serde_json::Value| {
        let expr = append_node(&mut nodes, expr_json);
        let root = append_node(&mut nodes, json!({"func":"Add", "args":[expr, zero]}));
        checks.push((label, root));
    };

    add_check("Mod".into(), json!({"func":"Mod", "args":[2, 4]}));
    add_check("Clamp".into(), json!({"func":"Clamp", "args":[2, 4, 6]}));
    add_check("Lerp".into(), json!({"func":"Lerp", "args":[2, 4, 6]}));
    add_check(
        "LerpClamped".into(),
        json!({"func":"LerpClamped", "args":[2, 4, 6]}),
    );

    for direction in ["In", "Out", "InOut", "OutIn"] {
        for family in [
            "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
        ] {
            let name = format!("Ease{direction}{family}");
            add_check(name.clone(), json!({"func":name, "args":[2]}));
        }
    }
    assert_eq!(checks.len(), 40);

    let roots: Vec<usize> = checks.iter().map(|&(_, root)| root).collect();
    let graph = CompiledWatchGraph::compile(&nodes);
    let program = compile(&nodes, &roots);
    let vectors: &[(f64, f64, f64)] = &[
        (0.0, 1.0, 0.5),
        (-0.0, 3.0, 0.25),
        (0.25, 2.0, -0.25),
        (0.5, 10.0, 1.25),
        (0.75, 10.0, 0.0),
        (1.0, 5.0, 1.0),
        (-0.25, 3.0, 0.5),
        (1.25, 3.0, 0.5),
        (-5.0, 3.0, 0.5),
        (5.0, 10.0, 0.0), // inverted Clamp bounds (a > b)
        (1.0, 0.0, 0.5),  // Mod div-by-zero -> NaN
        (f64::NAN, 1.0, 0.5),
        (f64::INFINITY, 2.0, 0.5),
        (f64::NEG_INFINITY, 2.0, 0.5),
        (f64::MIN_POSITIVE, 2.0, 0.5),
    ];

    for (label, root) in checks {
        for &(x, a, b) in vectors {
            let set = |vm: &mut WatchVm<'_>| {
                for (slot, value) in [x, a, b].into_iter().enumerate() {
                    vm.memory.set(7777, slot, f64::from(value as f32));
                }
            };
            let mut vm = watch_vm(&nodes, &graph, None);
            set(&mut vm);
            let mut compiled = watch_vm(&nodes, &graph, Some(&program));
            set(&mut compiled);
            assert_same(
                &vm.execute(root),
                &compiled.execute(root),
                &format!("{label}({x}, {a}, {b})"),
            );
        }
    }
}

#[test]
fn compiled_temporary_writes_do_not_leak_into_the_next_callback() {
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":10000}, {"value":5}, {"value":3}, {"value":4},
        {"func":"Add", "args":[2,3]}, {"func":"Add", "args":[3,3]},
        {"func":"Multiply", "args":[4,5]},
        {"func":"Set", "args":[0,1,6]},
        {"func":"Get", "args":[0,1]}
    ]))
    .unwrap();
    let graph = CompiledWatchGraph::compile(&nodes);
    let program = compile(&nodes, &[7, 8]);

    // A reused buffer is long enough for compiled code to write it directly.
    let mut scratch = (vec![0.0; 64], 0);
    let mut results = Vec::new();
    for root in [7, 8] {
        let mut vm = WatchVm::new(&nodes);
        vm.set_compiled_graph(Some(&graph));
        vm.set_accounting(false);
        vm.set_sono_gcc_program(Some(program.clone()));
        vm.set_fast_temp_memory(true);
        vm.set_temp_scratch(std::mem::take(&mut scratch.0), scratch.1);
        results.push(vm.execute(root).unwrap());
        scratch = vm.take_temp_scratch();
    }
    assert_eq!(results, [56.0, 0.0]);
}

#[test]
fn compiled_break_leaves_the_block_not_the_loop() {
    // Only a Block is a Break level: Break(1, 5) in a loop makes the Block 5.
    let nodes: Vec<EngineNode> = serde_json::from_value(json!([
        {"value":1}, {"value":5}, {"value":7},
        {"func":"Break", "args":[0,1]},
        {"func":"While", "args":[0,3]},
        {"func":"DoWhile", "args":[3,0]},
        {"value":10000}, {"value":0},
        {"func":"Add", "args":[1,2]}, {"func":"Multiply", "args":[8,8]},
        {"func":"Set", "args":[6,7,9]},
        {"func":"Execute", "args":[10,4,5,2]},
        {"func":"Block", "args":[11]}
    ]))
    .unwrap();
    let graph = CompiledWatchGraph::compile(&nodes);
    let program = compile(&nodes, &[12]);
    for native in [false, true] {
        let mut vm = WatchVm::new(&nodes);
        vm.set_compiled_graph(Some(&graph));
        vm.set_accounting(false);
        if native {
            vm.set_sono_gcc_program(Some(program.clone()));
        }
        assert_eq!(vm.execute(12).unwrap(), 5.0, "native={native}");
    }
}

#[test]
fn recursive_graphs_are_refused_rather_than_run_natively() {
    // Node 1 adds itself: native code would run out of stack.
    let nodes = graph_of(json!([
        {"value":1},
        {"func":"Add", "args":[0,2]},
        {"func":"Add", "args":[0,1]}
    ]));
    assert!(SonoGccProgram::compile_roots(&nodes, &[1])
        .map_or(true, |program| { !program.native.has_function(1) }));
}

/// A one-callback engine whose graph no other test shares.
fn watch_data(marker: u64) -> WatchData {
    serde_json::from_value(json!({
        "nodes": [
            {"value": marker}, {"value": 1},
            {"func":"Add", "args":[0,1]}, {"func":"Add", "args":[2,1]}
        ],
        "archetypes": [{"name": "A", "updateParallel": {"index": 3}}]
    }))
    .unwrap()
}

#[test]
fn process_cache_probe_misses_without_compiling() {
    let watch = watch_data(0x5eed_0001);
    assert!(SonoGccProgram::compile_if_process_cached(&watch)
        .unwrap()
        .is_none());
}

#[test]
fn repeated_precompiles_share_one_program() {
    let watch = watch_data(0x5eed_0002);
    let first = precompile(&watch).unwrap();
    assert_eq!(first.cache_hit, CacheHit::None);
    assert_eq!(first.compiled_regions, 1);
    let second = precompile_with_progress(&watch, || panic!("compiled twice")).unwrap();
    assert_eq!(second.cache_hit, CacheHit::Process);
    assert_eq!(first.cache_key, second.cache_key);
    assert_eq!(first.compiled_operations, second.compiled_operations);
}

#[test]
fn a_compiler_panic_leaves_the_runtime_on_the_interpreter() {
    let watch = watch_data(0x5eed_0003);
    let level: crate::formats::LevelData = serde_json::from_value(json!({"entities":[]})).unwrap();
    let mut runtime = crate::watch_runtime::WatchRuntime::new(&watch, &level).unwrap();
    PANIC_IN_COMPILER.set(true);
    runtime.set_execution_mode(WatchExecutionMode::SonoGcc);
    let status = runtime.execution_mode_status();
    assert!(
        status.contains("falling back to Sono VM: the compiler panicked: forced compiler panic"),
        "{status}"
    );
    // The process cache is still usable: the same graph compiles afterwards.
    assert_eq!(precompile(&watch).unwrap().cache_hit, CacheHit::None);
}

#[test]
fn switching_to_compiled_code_at_any_frame_changes_nothing() {
    // Each frame adds the time to entity memory and draws at that sum.
    let watch: WatchData = serde_json::from_value(serde_json::json!({
        "archetypes":[{"name":"Worker","updateSequential":{"index":9}}],
        "nodes":[
            {"value":4000}, {"value":0}, {"value":1001}, {"value":1},
            {"func":"Get","args":[0,1]}, {"func":"Get","args":[2,1]},
            {"func":"Add","args":[4,5]}, {"func":"Set","args":[0,1,6]},
            {"func":"Draw","args":[3,4,4,4,4,4,4,4,4,3,3]},
            {"func":"Execute","args":[7,8]}
        ]
    }))
    .unwrap();
    let level: crate::formats::LevelData = serde_json::from_value(serde_json::json!({
        "entities":[{"archetype":"Worker","data":[]}]
    }))
    .unwrap();
    const FRAMES: usize = 6;
    // `None` stays interpreted; `Some(k)` has its program from frame `k`.
    let run = |switch_at: Option<usize>| {
        let mut runtime = crate::watch_runtime::WatchRuntime::new(&watch, &level).unwrap();
        runtime.context.skin_sprites.insert(1);
        let slot = Arc::new(OnceLock::new());
        if switch_at.is_some() {
            runtime.await_program(PendingProgram::Compiling(Arc::clone(&slot)));
        }
        let frames: Vec<String> = (0..FRAMES)
            .map(|frame| {
                if switch_at == Some(frame) {
                    let compiled =
                        SonoGccProgram::compile_cached_detailed_with_progress(&watch, || {});
                    assert!(slot.set(Ok(compiled.unwrap())).is_ok());
                }
                let report = runtime.frame(frame as f64 * 0.25).unwrap();
                assert_eq!(report.display_list.sprites.len(), 1);
                assert_eq!(
                    runtime.has_compiled_program(),
                    switch_at.is_some_and(|switch| frame >= switch)
                );
                format!("{:?}", report.display_list)
            })
            .collect();
        frames
    };
    let interpreted = run(None);
    assert_ne!(interpreted[1], interpreted[FRAMES - 1]);
    for switch_at in 0..FRAMES {
        assert_eq!(run(Some(switch_at)), interpreted, "switch at {switch_at}");
    }
}
