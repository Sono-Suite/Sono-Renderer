//! Exhaustive comparison of the production backends with the Testing VM.
//!
//! Every executed instruction of the conformance matrix runs with many operand
//! counts and special values, in every lifecycle stage, and inside random
//! compositions. Results, all memory and recorded host requests must agree with
//! the Testing VM. Expected values come only from the Testing VM.
//!
//! Not compared here, because the Testing VM does not model them: curved-draw
//! geometry (it records operands only), draws whose sprite id names no sprite,
//! the sizes of data-dependent blocks, slots past one entity's row, and
//! operand counts it rejects but production accepts (the application's
//! behaviour for them is not established).
// Expected values are written out as numbers on purpose.
#![allow(clippy::approx_constant)]

use super::*;
use renderer::runtime::{ParticleEffectEvent, WatchVm};
use renderer::vm_test_entry::{loaded, with_backend};
use renderer::watch_runtime::LifecycleStage;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;

const SEED: u32 = 0x1234_5678;

const BLOCKS: [i64; 30] = [
    1000, 1001, 1002, 1003, 1004, 1005, 1006, 2000, 2001, 2002, 2003, 2004, 2005, 3000, 4000, 4001,
    4002, 4003, 4004, 4005, 4006, 4101, 4102, 4105, 4106, 5000, 5001, 10000, 999, 6000,
];

const SPECIAL: [f64; 40] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    2.0,
    -2.0,
    3.0,
    4.0,
    5.0,
    7.0,
    0.5,
    -0.5,
    1.5,
    2.5,
    -2.5,
    0.1,
    0.25,
    0.75,
    100.0,
    -100.0,
    4093.0,
    4094.0,
    4096.0,
    10000.0,
    16_777_217.0,
    1.0e9,
    2_147_483_647.0,
    2_147_483_648.0,
    -2_147_483_649.0,
    4_294_967_296.0,
    1.0e20,
    1.0e39,
    -1.0e39,
    1.0e-46,
    f64::MIN_POSITIVE,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    6.283_185_307_179_586,
    0.999_999_9,
];

fn value(rng: &mut Rng) -> f64 {
    match rng.usize(10) {
        0..=3 => *rng.choice(&SPECIAL),
        4..=6 => rng.usize(9) as f64 - 2.0,
        7 => (rng.usize(4000) as f64 - 2000.0) / 16.0,
        8 => *rng.choice(&BLOCKS) as f64,
        _ => rng.usize(40) as f64,
    }
}

fn address(rng: &mut Rng) -> f64 {
    match rng.usize(8) {
        0 => value(rng),
        1 => 10000.0,
        _ => *rng.choice(&BLOCKS) as f64,
    }
}

fn graph_value(g: &mut Graph, v: f64) -> usize {
    // Graph constants are JSON numbers, so non-finite values are built.
    if v.is_finite() {
        return g.val(v);
    }
    let zero = g.val(0.0);
    let numerator = g.val(if v.is_nan() {
        0.0
    } else if v > 0.0 {
        1.0
    } else {
        -1.0
    });
    g.call("Divide", &[numerator, zero])
}

#[derive(Default)]
struct Report {
    compared: usize,
    lenient: BTreeSet<String>,
    failures: BTreeMap<String, String>,
}

struct Seeds {
    memory: Vec<(i64, usize, f64)>,
}

fn seeds(rng: &mut Rng) -> Seeds {
    let mut memory = Vec::new();
    for block in [2000_i64, 2001, 4000, 4001, 4002, 10000, 1001, 2002, 3000] {
        for slot in 0..6 {
            let v = value(rng);
            if v.is_finite() {
                memory.push((block, slot, f64::from(v as f32)));
            }
        }
    }
    Seeds { memory }
}

const BPM: [(f64, f64); 2] = [(0.0, 120.0), (4.0, 60.0)];
const SCALE_BEATS: [(f64, f64); 3] = [(0.0, 1.0), (2.0, 0.5), (6.0, 2.0)];
// The same changes on the time axis, worked out by hand from BPM.
const SCALE_TIMES: [(f64, f64); 3] = [(0.0, 1.0), (1.0, 0.5), (4.0, 2.0)];
const SCALED: [(f64, f64); 3] = [(0.0, 0.0), (1.0, 1.0), (4.0, 2.5)];
const STREAM: [(f64, f64); 3] = [(1.0, 10.0), (2.0, 20.0), (3.5, -1.0)];

const STAGES: [Option<(RefStage, LifecycleStage)>; 9] = [
    None,
    Some((RefStage::Preprocess, LifecycleStage::Preprocess)),
    Some((RefStage::SpawnTime, LifecycleStage::SpawnTime)),
    Some((RefStage::DespawnTime, LifecycleStage::DespawnTime)),
    Some((RefStage::Initialize, LifecycleStage::Initialize)),
    Some((RefStage::UpdateSpawn, LifecycleStage::UpdateSpawn)),
    Some((RefStage::UpdateSequential, LifecycleStage::UpdateSequential)),
    Some((RefStage::UpdateParallel, LifecycleStage::UpdateParallel)),
    Some((RefStage::Terminate, LifecycleStage::Terminate)),
];

fn bits(v: f64) -> String {
    if v.is_nan() {
        "NaN".to_owned()
    } else {
        format!("{v:?}")
    }
}

fn list(values: &[f64]) -> String {
    values
        .iter()
        .map(|&v| bits(v))
        .collect::<Vec<_>>()
        .join(",")
}

/// Slots per entity in the data and shared memory arrays; the sweep runs entity 0.
const ENTITY_ROW: usize = 32;

/// Slots production holds in blocks whose size the Testing VM does not model.
fn modelled_size(block: i64) -> usize {
    match block {
        1002 | 1003 => 16,
        1004 => 8,
        1006 => 10,
        4001 | 4002 | 4101 | 4102 => ENTITY_ROW,
        _ => usize::MAX,
    }
}

fn names_sprite(id: f64) -> bool {
    let id = id as f32;
    id >= 0.0 && id.fract() == 0.0 && f64::from(id) <= f64::from(u32::MAX)
}

/// `(result, non-zero memory, host requests)`.
type Observation = (
    Result<String, String>,
    BTreeMap<(i64, usize), String>,
    Vec<String>,
);

fn reference(
    nodes: &[EngineNode],
    entry: usize,
    seeds: &Seeds,
    stage: Option<RefStage>,
) -> Observation {
    let mut vm = RefVm::new(nodes).with_max_evaluations(4000);
    if let Some(stage) = stage {
        vm = vm.with_lifecycle_stage(stage);
    }
    vm.entity_index = Some(0);
    for &(block, slot, v) in &seeds.memory {
        vm.set_mem(block, slot, v);
    }
    vm.random_state = SEED;
    vm.skin_sprites = [0, 1, 3].into();
    vm.effect_clips = [0, 1, 3].into();
    vm.particle_effects = [0, 1, 3].into();
    vm.archetype_count = Some(4);
    vm.bpm_changes = BPM.to_vec();
    vm.timescale_changes = SCALE_BEATS.to_vec();
    vm.host_streams.insert(1, STREAM.to_vec());
    let result = vm.execute(entry).map(bits).map_err(|e| e.to_string());
    let memory = vm
        .memory
        .iter()
        .filter(|(_, v)| v.to_bits() != 0)
        .map(|(&cell, &v)| (cell, bits(v)))
        .collect();
    let mut spawned = Vec::new();
    let mut requests = Vec::new();
    for effect in &vm.effects {
        match effect {
            RefEffect::DebugLog { value } => requests.push(format!("log {}", bits(*value))),
            RefEffect::DebugPause => requests.push("pause".to_owned()),
            RefEffect::Draw {
                sprite_id,
                corners,
                z,
                alpha,
            } if names_sprite(*sprite_id) => requests.push(format!(
                "draw {} [{}] [{}] {}",
                bits(*sprite_id + 0.0),
                list(corners.as_flattened()),
                list(z),
                bits(*alpha)
            )),
            RefEffect::Play {
                clip_id,
                min_distance,
                scheduled_time: Some(time),
            } if *clip_id >= 0.0 => requests.push(format!(
                "play {} {} {}",
                clip_id.trunc() as i64,
                bits(*time),
                bits(*min_distance)
            )),
            RefEffect::Spawn { archetype_id, data } => {
                requests.push(format!("spawn {} [{}]", *archetype_id as i64, list(data)))
            }
            RefEffect::LoopedPlay {
                instance_id,
                clip_id,
                start_time: Some(start),
            } => requests.push(format!(
                "loop {} {} {}",
                (*instance_id as f32).to_bits(),
                *clip_id as i64,
                bits(*start)
            )),
            RefEffect::LoopedStop {
                loop_id,
                end_time: Some(end),
            } => requests.push(format!(
                "stop {} {}",
                (*loop_id as f32).to_bits(),
                bits(*end)
            )),
            RefEffect::ParticleSpawn {
                instance_id,
                effect_id,
                corners,
                duration,
                looped,
            } => {
                spawned.push((*instance_id as f32).to_bits());
                requests.push(format!(
                    "particle {} [{}] {} {}",
                    *effect_id as i64,
                    list(corners.as_flattened()),
                    bits(*duration),
                    *looped != 0.0
                ));
            }
            RefEffect::ParticleMove {
                instance_id,
                corners,
            } => {
                let handle = (*instance_id as f32).to_bits();
                if let Some(order) = spawned.iter().position(|&h| h == handle) {
                    requests.push(format!("move {order} [{}]", list(corners.as_flattened())));
                }
            }
            RefEffect::ParticleDestroy { instance_id } => {
                let handle = (*instance_id as f32).to_bits();
                if let Some(order) = spawned.iter().position(|&h| h == handle) {
                    requests.push(format!("destroy {order}"));
                }
            }
            RefEffect::ScheduledLife { value, time } => {
                requests.push(format!("life {} {}", bits(*value), bits(*time)));
            }
            _ => {}
        }
    }
    requests.sort();
    (result, memory, requests)
}

fn row(values: &[f64]) -> Vec<(usize, f64)> {
    values.iter().copied().enumerate().collect()
}

#[derive(Clone, Copy, Debug)]
enum Production {
    Interpreter,
    CompiledGraph,
    SonoGcc,
}

fn differential_production(
    backend: Production,
    nodes: &[EngineNode],
    entry: usize,
    seeds: &Seeds,
    stage: Option<LifecycleStage>,
) -> Observation {
    match backend {
        Production::Interpreter => observe(&mut WatchVm::new(&loaded(nodes)), entry, seeds, stage),
        _ => with_backend(nodes, entry, matches!(backend, Production::SonoGcc), |vm| {
            observe(vm, entry, seeds, stage)
        }),
    }
}

fn observe(
    vm: &mut WatchVm<'_>,
    entry: usize,
    seeds: &Seeds,
    stage: Option<LifecycleStage>,
) -> Observation {
    let mut rows = [vec![0.0; ENTITY_ROW], vec![0.0; ENTITY_ROW]];
    let mut rom = vec![0.0; 8];
    for &(block, slot, v) in &seeds.memory {
        match block {
            3000 => rom[slot] = v,
            // Entity 0's blocks are the first row of the entity arrays.
            4001 | 4101 => rows[0][slot] = v,
            4002 | 4102 => rows[1][slot] = v,
            _ => vm.memory.set(block, slot, v),
        }
    }
    let [data, shared] = rows;
    vm.context.engine_rom = std::sync::Arc::new(rom);
    *vm.context.entity_data_array.write().unwrap() = data;
    *vm.context.entity_shared_memory_array.write().unwrap() = shared;
    vm.context.entity_data_length = Some(ENTITY_ROW);
    vm.context.entity_shared_memory_length = Some(ENTITY_ROW);
    vm.context.entity_id = Some(0);
    vm.context.has_entity_data = true;
    vm.context.entity_data_array_writable = true;
    vm.context.has_entity_shared_memory = true;
    vm.context.lifecycle_stage = stage.map(|stage| stage as u8);
    vm.context
        .random_state
        .store(u64::from(SEED), Ordering::Relaxed);
    vm.context.skin_sprites = [0, 1, 3].into();
    vm.context.effect_clips = [0, 1, 3].into();
    vm.context.particle_effects = [0, 1, 3].into();
    vm.context.archetype_count = Some(4);
    vm.context.bpm_map = BPM.to_vec();
    vm.context.timescale_map = SCALE_TIMES.to_vec();
    vm.context.time_map = SCALED.to_vec();
    vm.context
        .streams
        .write()
        .unwrap()
        .insert((1, 0), STREAM.to_vec());
    let result = vm.execute(entry).map(bits).map_err(|e| format!("{e:#}"));
    let mut memory = BTreeMap::new();
    for block in BLOCKS {
        let values: Vec<(usize, f64)> = match block {
            1004 => {
                let values = *vm.context.runtime_background.read().unwrap();
                values.into_iter().enumerate().collect()
            }
            3000 => vm.context.engine_rom.iter().copied().enumerate().collect(),
            4001 | 4002 => Vec::new(),
            4101 => row(&vm.context.entity_data_array.read().unwrap()),
            4102 => row(&vm.context.entity_shared_memory_array.read().unwrap()),
            _ => vm.memory.entries_for_block(block),
        };
        for (slot, v) in values {
            if v.to_bits() != 0 {
                memory.insert((block, slot), bits(v));
            }
        }
    }
    let mut requests = Vec::new();
    for event in &vm.debug_events {
        let text = format!("{event:?}");
        match event {
            renderer::runtime::DebugEvent::Log { value, .. } => {
                requests.push(format!("log {}", bits(*value)));
            }
            _ if text.starts_with("Pause") => requests.push("pause".to_owned()),
            _ => requests.push(text),
        }
    }
    for draw in &vm.display_list.sprites {
        requests.push(format!(
            "draw {} [{}] [{}] {}",
            bits(draw.sprite_id as f64),
            list(draw.corners.as_flattened()),
            list(&draw.z),
            bits(draw.alpha)
        ));
    }
    for play in &vm.scheduled_effects {
        requests.push(format!(
            "play {} {} {}",
            play.clip_id,
            bits(play.time),
            bits(play.minimum_distance)
        ));
    }
    for spawn in &vm.spawn_queue {
        requests.push(format!(
            "spawn {} [{}]",
            spawn.archetype_id,
            list(&spawn.data)
        ));
    }
    for start in &vm.scheduled_looped_effects {
        requests.push(format!(
            "loop {} {} {}",
            start.instance_id,
            start.clip_id,
            bits(start.start_time)
        ));
    }
    for stop in &vm.scheduled_looped_effect_stops {
        requests.push(format!("stop {} {}", stop.instance_id, bits(stop.end_time)));
    }
    let mut spawned = Vec::new();
    for event in &vm.particle_events {
        match event {
            ParticleEffectEvent::Spawn(instance) => {
                spawned.push(instance.instance_id);
                requests.push(format!(
                    "particle {} [{}] {} {}",
                    instance.effect_id,
                    list(instance.corners.as_flattened()),
                    bits(instance.duration),
                    instance.is_looped
                ));
            }
            ParticleEffectEvent::Move {
                instance_id,
                corners,
            } => {
                let order = spawned.iter().position(|id| id == instance_id).unwrap();
                requests.push(format!("move {order} [{}]", list(corners.as_flattened())));
            }
            ParticleEffectEvent::Destroy { instance_id } => {
                let order = spawned.iter().position(|id| id == instance_id).unwrap();
                requests.push(format!("destroy {order}"));
            }
        }
    }
    for life in &vm.scheduled_life_changes {
        requests.push(format!("life {} {}", bits(life.value), bits(life.time)));
    }
    requests.sort();
    (result, memory, requests)
}

fn compare(
    report: &mut Report,
    label: &str,
    detail: &dyn Fn() -> String,
    nodes: &[EngineNode],
    entry: usize,
    seeds: &Seeds,
    stage: Option<(RefStage, LifecycleStage)>,
) {
    let expected = reference(nodes, entry, seeds, stage.map(|s| s.0));
    // The Testing VM does not bound data-dependent blocks.
    let unmodelled = expected
        .1
        .keys()
        .any(|&(block, slot)| slot >= modelled_size(block));
    if unmodelled {
        return;
    }
    // Native code is compiled per graph, so it takes a sample of the cases.
    report.compared += 1;
    let mut backends = vec![Production::Interpreter, Production::CompiledGraph];
    if report.compared % native_stride() == 0 {
        backends.push(Production::SonoGcc);
    }
    for backend in backends {
        let actual = differential_production(backend, nodes, entry, seeds, stage.map(|s| s.1));
        let label = &format!("{label} [{backend:?}]");
        judge(report, label, detail, nodes, &expected, actual, stage);
    }
}

fn native_stride() -> usize {
    std::env::var("VM_SWEEP_NATIVE_STRIDE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(16)
}

fn judge(
    report: &mut Report,
    label: &str,
    detail: &dyn Fn() -> String,
    nodes: &[EngineNode],
    expected: &Observation,
    mut actual: Observation,
    stage: Option<(RefStage, LifecycleStage)>,
) {
    // Curved draws: the Testing VM records operands, not geometry.
    if nodes.iter().any(|n| {
        n.args.len() >= 14
            && n.func
                .as_deref()
                .is_some_and(|f| f.starts_with("DrawCurved"))
    }) {
        actual.2.retain(|request| !request.starts_with("draw "));
    }
    let difference = match (&expected.0, &actual.0) {
        // Both reject: state after an error is discarded by the host.
        (Err(_), Err(_)) => None,
        (Err(e), Ok(_)) => {
            report.lenient.insert(format!("{label}: {e}"));
            None
        }
        (Ok(v), Err(e)) => Some(format!("result: VM {v}, production error {e}")),
        (Ok(a), Ok(b)) if a != b => Some(format!("result: VM {a}, production {b}")),
        _ if expected.1 != actual.1 => {
            let only = |a: &BTreeMap<(i64, usize), String>, b: &BTreeMap<(i64, usize), String>| {
                a.iter()
                    .filter(|(k, v)| b.get(k) != Some(v))
                    .take(4)
                    .map(|(k, v)| format!("{k:?}={v}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            Some(format!(
                "memory: VM [{}], production [{}]",
                only(&expected.1, &actual.1),
                only(&actual.1, &expected.1)
            ))
        }
        _ if expected.2 != actual.2 => Some(format!(
            "requests: VM {:?}, production {:?}",
            expected.2, actual.2
        )),
        _ => None,
    };
    if let Some(difference) = difference {
        report.failures.entry(label.to_owned()).or_insert_with(|| {
            format!("{} stage {:?}: {difference}", detail(), stage.map(|s| s.0))
        });
    }
}

fn executed_names() -> Vec<String> {
    let matrix: serde_json::Value =
        serde_json::from_str(include_str!("../../docs/vm-conformance-matrix.json"))
            .expect("matrix JSON parses");
    matrix["official"]
        .as_array()
        .expect("official array")
        .iter()
        .filter(|row| row["testing_vm"].as_str() == Some("executed"))
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

/// Names whose first operand is a memory block.
fn addresses_memory(name: &str) -> bool {
    name.starts_with("Get")
        || name.starts_with("Set")
        || name.starts_with("Increment")
        || name.starts_with("Decrement")
        || name == "Copy"
}

fn finish(report: Report) {
    eprintln!(
        "conformance sweep: {} comparisons, {} lenient forms",
        report.compared,
        report.lenient.len()
    );
    if let Ok(path) = std::env::var("VM_SWEEP_LENIENT_OUT") {
        let text = report.lenient.into_iter().collect::<Vec<_>>().join("\n");
        std::fs::write(path, text).expect("write lenient report");
    }
    assert!(
        report.failures.is_empty(),
        "{} instructions differ from the Testing VM:\n{}",
        report.failures.len(),
        report
            .failures
            .iter()
            .map(|(name, detail)| format!("{name}: {detail}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn differential_every_instruction_over_special_values() {
    let mut report = Report::default();
    let mut rng = Rng(0x5eed_0001);
    for name in executed_names() {
        // Looping instructions need a graph that ends; see the composed test.
        if matches!(name.as_str(), "While" | "DoWhile" | "JumpLoop") {
            continue;
        }
        for arity in 0..=20_usize {
            let samples = if arity <= 3 { 400 } else { 60 };
            let mut rejected = 0;
            for sample in 0..samples {
                let values: Vec<f64> = (0..arity)
                    .map(|position| {
                        let block_operand = addresses_memory(&name)
                            && (position == 0 || (name == "Copy" && position == 2));
                        if block_operand {
                            address(&mut rng)
                        } else {
                            value(&mut rng)
                        }
                    })
                    .collect();
                let mut g = Graph::new();
                let args: Vec<usize> = values.iter().map(|&v| graph_value(&mut g, v)).collect();
                let root = g.call(&name, &args);
                let seeds = seeds(&mut rng);
                let stage = STAGES[(sample + arity) % STAGES.len()];
                let before = report.lenient.len();
                let expected = reference(&g.nodes, root, &seeds, stage.map(|s| s.0));
                rejected += usize::from(expected.0.is_err() && before == report.lenient.len());
                compare(
                    &mut report,
                    &name,
                    &|| format!("{name}({})", list(&values)),
                    &g.nodes,
                    root,
                    &seeds,
                    stage,
                );
                // A count the VM never accepts needs no more samples.
                if sample >= 20 && rejected == sample + 1 {
                    break;
                }
            }
        }
    }
    finish(report);
}

/// A random expression: constants, memory traffic, control flow and requests.
fn expression(g: &mut Graph, rng: &mut Rng, names: &[String], depth: usize) -> usize {
    if depth == 0 || rng.usize(4) == 0 {
        return graph_value(g, value(rng));
    }
    let child = |g: &mut Graph, rng: &mut Rng| expression(g, rng, names, depth - 1);
    let slot_block = [2000.0, 2001.0, 4000.0, 10000.0];
    match rng.usize(9) {
        0 => {
            let args: Vec<usize> = (0..2 + rng.usize(3)).map(|_| child(g, rng)).collect();
            g.call(
                rng.choice(&[
                    "Execute", "And", "Or", "Add", "Subtract", "Multiply", "Min", "Max",
                ]),
                &args,
            )
        }
        1 => {
            let args = [child(g, rng), child(g, rng), child(g, rng)];
            g.call(rng.choice(&["If", "Clamp", "Lerp", "LerpClamped"]), &args)
        }
        2 => {
            let block = g.val(*rng.choice(&slot_block));
            let slot = g.val(rng.usize(4) as f64);
            let v = child(g, rng);
            let op = rng.choice(&["Set", "SetAdd", "SetMultiply", "SetSubtract", "SetPower"]);
            g.call(op, &[block, slot, v])
        }
        3 => {
            let block = g.val(*rng.choice(&slot_block));
            let slot = g.val(rng.usize(4) as f64);
            let op = rng.choice(&["Get", "IncrementPost", "DecrementPre"]);
            g.call(op, &[block, slot])
        }
        4 => {
            let count = graph_value(g, *rng.choice(&[1.0, 2.0, 0.0, 1.9, -1.0, f64::NAN]));
            let body = child(g, rng);
            let breaking = g.call("Break", &[count, body]);
            let test = child(g, rng);
            let other = child(g, rng);
            let branch = g.call("If", &[test, breaking, other]);
            let last = child(g, rng);
            let sequence = g.call("Execute", &[branch, last]);
            g.call("Block", &[sequence])
        }
        5 => {
            // A counted loop over Temporary Memory slot 100 + depth.
            let block = g.val(10000.0);
            let slot = g.val((100 + depth) as f64);
            let zero = g.val(0.0);
            let reset = g.call("Set", &[block, slot, zero]);
            let limit = g.val(rng.usize(4) as f64);
            let read = g.call("Get", &[block, slot]);
            let test = g.call("Less", &[read, limit]);
            let step = g.call("IncrementPost", &[block, slot]);
            let body = child(g, rng);
            let both = g.call("Execute", &[step, body]);
            let op = rng.choice(&["While", "DoWhile"]);
            let args = if *op == "While" {
                [test, both]
            } else {
                [both, test]
            };
            let looped = g.call(op, &args);
            let sequence = g.call("Execute", &[reset, looped]);
            g.call("Block", &[sequence])
        }
        6 => {
            let mut args = vec![child(g, rng)];
            let op = rng.choice(&[
                "Switch",
                "SwitchWithDefault",
                "SwitchInteger",
                "SwitchIntegerWithDefault",
            ]);
            let count = if op.starts_with("SwitchInteger") {
                1 + rng.usize(3)
            } else {
                2 * (1 + rng.usize(2))
            };
            let extra = usize::from(op.ends_with("WithDefault"));
            for _ in 0..count + extra {
                args.push(child(g, rng));
            }
            g.call(op, &args)
        }
        7 => {
            let args: Vec<usize> = (0..11).map(|_| child(g, rng)).collect();
            let op = rng.choice(&["Draw", "SpawnParticleEffect", "Spawn"]);
            g.call(op, &args)
        }
        _ => {
            let name = rng.choice(names).clone();
            if matches!(name.as_str(), "While" | "DoWhile" | "JumpLoop") {
                return child(g, rng);
            }
            let args: Vec<usize> = (0..rng.usize(4)).map(|_| child(g, rng)).collect();
            g.call(&name, &args)
        }
    }
}

#[test]
fn differential_composed_expressions() {
    let mut report = Report::default();
    let mut rng = Rng(0x5eed_0002);
    let names = executed_names();
    for case in 0..60_000_usize {
        let mut g = Graph::new();
        let root = expression(&mut g, &mut rng, &names, 2 + case % 3);
        let seeds = seeds(&mut rng);
        let op = g.nodes[root]
            .func
            .clone()
            .unwrap_or_else(|| "value".to_owned());
        let nodes = serde_json::to_string(&g.nodes).unwrap_or_default();
        compare(
            &mut report,
            &format!("composed {op}"),
            &|| nodes.chars().take(900).collect(),
            &g.nodes,
            root,
            &seeds,
            STAGES[case % STAGES.len()],
        );
    }
    finish(report);
}

/// Particle handles returned by a spawn are the ones move and destroy accept.
#[test]
fn differential_particle_handle_round_trip() {
    let mut report = Report::default();
    let mut g = Graph::new();
    let args: Vec<usize> = (0..11).map(|v| g.val(f64::from(v % 2))).collect();
    let spawn = g.call("SpawnParticleEffect", &args);
    let mut moved = vec![spawn];
    moved.extend((0..8).map(|v| g.val(f64::from(v))));
    let move_root = g.call("MoveParticleEffect", &moved);
    let destroy_root = g.call("DestroyParticleEffect", &[spawn]);
    let mut rng = Rng(0x5eed_0003);
    for stage in STAGES {
        for root in [move_root, destroy_root] {
            let seeds = seeds(&mut rng);
            compare(
                &mut report,
                "particle handle",
                &|| format!("root {root}"),
                &g.nodes,
                root,
                &seeds,
                stage,
            );
        }
    }
    finish(report);
}

/// Production and the Testing VM transcribe the transcendental routines
/// separately; compare them bit for bit over random and structured inputs.
#[test]
fn transcendental_functions_match_bit_for_bit() {
    use crate::float_math as reference;
    use renderer::vm_test_entry::transcendental;

    type Unary = fn(f32) -> f32;
    let unary: [(&str, Unary); 10] = [
        ("Sin", reference::sin),
        ("Cos", reference::cos),
        ("Tan", reference::tan),
        ("Arcsin", reference::asin),
        ("Arccos", reference::acos),
        ("Arctan", reference::atan),
        ("Sinh", reference::sinh),
        ("Cosh", reference::cosh),
        ("Tanh", reference::tanh),
        ("Log", reference::log),
    ];
    // Every exponent with edge mantissas, both signs, then random bit patterns.
    let mut inputs = Vec::new();
    for high in 0..512u32 {
        for low in [0, 1, 0x3f_ffff, 0x40_0000, 0x7f_fffe, 0x7f_ffff] {
            inputs.push((high << 23) | low);
        }
    }
    let mut state = 0x9e37_79b9u32;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    for index in 0..400_000u32 {
        let bits = random();
        inputs.push(bits);
        // Moderate magnitudes, where charts live.
        inputs.push((bits & 0x807f_ffff) | ((110 + index % 36) << 23));
    }
    let same = |a: f32, b: f32| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan());
    let mut failures = Vec::new();
    for (index, &bits) in inputs.iter().enumerate() {
        let x = f32::from_bits(bits);
        for (name, function) in unary {
            let (expected, actual) = (function(x), transcendental(name, x, 0.0));
            if !same(expected, actual) && failures.len() < 20 {
                failures.push(format!("{name}({x:e}) = {actual:e}, expected {expected:e}"));
            }
        }
        // Pairs: a structured or random value against another from the list.
        let y = f32::from_bits(inputs[(index * 7919 + 13) % inputs.len()]);
        for (a, b) in [(x, y), (y, x), (x, (index % 17) as f32 - 8.0), (2.0, x)] {
            for (name, function) in [
                ("Power", reference::pow as fn(f32, f32) -> f32),
                ("Arctan2", reference::atan2),
            ] {
                let (expected, actual) = (function(a, b), transcendental(name, a, b));
                if !same(expected, actual) && failures.len() < 20 {
                    failures.push(format!(
                        "{name}({a:e}, {b:e}) = {actual:e}, expected {expected:e}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
