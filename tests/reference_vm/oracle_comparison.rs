//! Comparison harness: complete-state comparison of `RefVm` against the production `WatchVm`
//! consistency subject. Production output is compared, never used as an expected value.

use super::*;

pub(crate) fn assert_parity_with_memory(
    nodes: &[EngineNode],
    entry: usize,
    initial_mem: &[(i64, usize, f64)],
    watched_slots: &[(i64, usize)],
    context: &str,
) -> (f64, Vec<RefEffect>) {
    let mut ref_vm = RefVm::new(nodes);
    let mut prod_vm = WatchVm::new(nodes);
    for &(b, s, v) in initial_mem {
        ref_vm.set_mem(b, s, v);
        prod_vm.memory.set(b, s, v);
    }
    let ref_res = ref_vm.execute(entry);
    let prod_res = prod_vm.execute(entry);
    let mut mismatches = Vec::new();
    match (&ref_res, &prod_res) {
        (Ok(rv), Ok(pv)) => {
            if !same_f64_bits(*pv, *rv) {
                mismatches.push(format!("result: RefVm {} / WatchVm {}", fx(*rv), fx(*pv)));
            }
        }
        (Err(re), Err(pe)) => {
            let pe_msg = pe.to_string();
            let ref_kind = classify_vm_error(re);
            let prod_kind = classify_vm_error(&pe_msg);
            if prod_kind != ref_kind {
                mismatches.push(format!(
                    "error kind: RefVm {ref_kind:?} ({re}) / WatchVm {prod_kind:?} ({pe_msg})"
                ));
            }
        }
        _ => panic!(
            "{context}: Ok/Err divergence!\n  RefVm:  {ref_res:?}\n  WatchVm: {prod_res:?}\n  nodes: {nodes:?}"
        ),
    }
    // Memory and effects are compared on both the success and the error path.
    mismatches.extend(state_mismatches(
        &ref_vm,
        &prod_vm,
        nodes,
        watched_slots,
        initial_mem,
    ));
    assert!(
        mismatches.is_empty(),
        "{context}: complete-state mismatches:\n  {}\n  nodes: {nodes:?}",
        mismatches.join("\n  ")
    );
    let value = ref_res.as_ref().map_or(0.0, |v| *v);
    (value, ref_vm.effects)
}

/// Bit-exact f64 equality where all NaNs compare equal.
pub(crate) fn same_f64_bits(actual: f64, expected: f64) -> bool {
    (actual.is_nan() && expected.is_nan()) || actual.to_bits() == expected.to_bits()
}

/// Canonical text for an f64: bit pattern, with every NaN folded to one form.
pub(crate) fn fx(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else {
        format!("{:016x}", value.to_bits())
    }
}

pub(crate) fn fx_list(values: &[f64]) -> String {
    values.iter().map(|&v| fx(v)).collect::<Vec<_>>().join(",")
}

/// Integer-valued literal numbers in the graph: the candidate memory blocks
/// that a production write can target without being named by RefVm.
pub(crate) fn literal_integer_blocks(nodes: &[EngineNode]) -> BTreeSet<i64> {
    nodes
        .iter()
        .filter_map(|n| n.value.as_ref()?.as_f64())
        .filter(|v| v.fract() == 0.0 && v.abs() < 1.0e6)
        .map(|v| v as i64)
        .collect()
}

/// Comparable effect records, as (category, canonical text). Looped-audio,
/// particle and memory-trace records are excluded here; they are compared by
/// the dedicated differential tests in `reference_vm/effects.rs`.
pub(crate) fn ref_effect_records(effects: &[RefEffect]) -> Vec<(&'static str, String)> {
    effects
        .iter()
        .filter_map(|e| match e {
            RefEffect::Draw {
                sprite_id,
                corners,
                z,
                alpha,
            } => {
                let flat: Vec<f64> = corners.iter().flatten().copied().collect();
                Some((
                    "draw",
                    format!(
                        "{} {} {} {}",
                        fx(*sprite_id),
                        fx_list(&flat),
                        fx_list(z),
                        fx(*alpha)
                    ),
                ))
            }
            RefEffect::Spawn { archetype_id, data } => Some((
                "spawn",
                format!("{} [{}]", fx(*archetype_id), fx_list(data)),
            )),
            RefEffect::Play {
                clip_id,
                min_distance,
                scheduled_time: None,
            } => Some(("play", format!("{} {}", fx(*clip_id), fx(*min_distance)))),
            RefEffect::Play {
                clip_id,
                min_distance,
                scheduled_time: Some(time),
            } => Some((
                "scheduled-play",
                format!("{} {} {}", fx(*clip_id), fx(*min_distance), fx(*time)),
            )),
            RefEffect::DebugLog { value } => Some(("debug-log", fx(*value))),
            RefEffect::DebugPause => Some(("debug-pause", String::new())),
            _ => None,
        })
        .collect()
}

pub(crate) fn prod_effect_records(vm: &WatchVm<'_>) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for d in &vm.display_list.sprites {
        let flat: Vec<f64> = d.corners.iter().flatten().copied().collect();
        out.push((
            "draw",
            format!(
                "{} {} {} {}",
                fx(d.sprite_id as f64),
                fx_list(&flat),
                fx_list(&d.z),
                fx(d.alpha)
            ),
        ));
    }
    for s in &vm.spawn_queue {
        out.push((
            "spawn",
            format!("{} [{}]", fx(s.archetype_id as f64), fx_list(&s.data)),
        ));
    }
    for a in &vm.audio_events {
        if let AudioEffectEvent::Play {
            clip_id,
            minimum_distance,
            ..
        } = a
        {
            out.push((
                "play",
                format!("{} {}", fx(*clip_id as f64), fx(*minimum_distance)),
            ));
        }
    }
    for s in &vm.scheduled_effects {
        out.push((
            "scheduled-play",
            format!(
                "{} {} {}",
                fx(s.clip_id as f64),
                fx(s.minimum_distance),
                fx(s.time)
            ),
        ));
    }
    for d in &vm.debug_events {
        match d {
            DebugEvent::Log { value, .. } => out.push(("debug-log", fx(*value))),
            DebugEvent::Pause { .. } => out.push(("debug-pause", String::new())),
        }
    }
    out
}

/// Every difference in memory and comparable effects between the two VMs.
pub(crate) fn state_mismatches(
    ref_vm: &RefVm<'_>,
    prod_vm: &WatchVm<'_>,
    nodes: &[EngineNode],
    watched_slots: &[(i64, usize)],
    initial_mem: &[(i64, usize, f64)],
) -> Vec<String> {
    let mut out = Vec::new();

    // Memory: union of candidate blocks; slots compared over the union, with
    // absent entries read as +0.0 on both sides.
    let mut blocks = literal_integer_blocks(nodes);
    blocks.extend(watched_slots.iter().map(|&(b, _)| b));
    blocks.extend(initial_mem.iter().map(|&(b, _, _)| b));
    blocks.extend(ref_vm.memory.keys().map(|&(b, _)| b));
    for block in blocks {
        let prod: BTreeMap<usize, f64> = prod_vm
            .memory
            .entries_for_block(block)
            .into_iter()
            .collect();
        let refs: BTreeMap<usize, f64> = ref_vm
            .memory
            .iter()
            .filter(|(&(b, _), _)| b == block)
            .map(|(&(_, s), &v)| (s, v))
            .collect();
        let slots: BTreeSet<usize> = prod.keys().chain(refs.keys()).copied().collect();
        for slot in slots {
            let r = refs.get(&slot).copied().unwrap_or(0.0);
            let p = prod.get(&slot).copied().unwrap_or(0.0);
            if !same_f64_bits(p, r) {
                out.push(format!(
                    "memory[{block}, {slot}]: RefVm {} / WatchVm {}",
                    fx(r),
                    fx(p)
                ));
            }
        }
    }

    // Effects: per category, in record order.
    let ref_records = ref_effect_records(&ref_vm.effects);
    let prod_records = prod_effect_records(prod_vm);
    let categories = [
        "draw",
        "spawn",
        "play",
        "scheduled-play",
        "debug-log",
        "debug-pause",
    ];
    for category in categories {
        let r: Vec<&String> = ref_records
            .iter()
            .filter(|(c, _)| *c == category)
            .map(|(_, t)| t)
            .collect();
        let p: Vec<&String> = prod_records
            .iter()
            .filter(|(c, _)| *c == category)
            .map(|(_, t)| t)
            .collect();
        if r != p {
            out.push(format!(
                "effects[{category}]: RefVm {} record(s) {r:?} / WatchVm {} record(s) {p:?}",
                r.len(),
                p.len()
            ));
        }
    }
    out
}

#[test]
fn state_comparison_detects_seeded_memory_and_effect_differences() {
    // The complete-state helper must flag differences, not pass vacuously.
    let mut g = Graph::new();
    let block = g.val(10000.0);
    let index = g.val(3.0);
    let value = g.val(2.5);
    let entry = g.call("Set", &[block, index, value]);
    let nodes = g.nodes;

    let mut ref_vm = RefVm::new(&nodes);
    let mut prod_vm = WatchVm::new(&nodes);
    ref_vm.execute(entry).unwrap();
    prod_vm.execute(entry).unwrap();
    assert!(state_mismatches(&ref_vm, &prod_vm, &nodes, &[], &[]).is_empty());

    // Seeded RefVm-only memory write in a block that no node names directly.
    ref_vm.set_mem(77, 5, 1.0);
    let mismatches = state_mismatches(&ref_vm, &prod_vm, &nodes, &[], &[]);
    assert!(
        mismatches.iter().any(|m| m.starts_with("memory[77, 5]")),
        "seeded memory difference not detected: {mismatches:?}"
    );

    // Seeded RefVm-only debug record.
    ref_vm.effects.push(RefEffect::DebugLog { value: 4.0 });
    let mismatches = state_mismatches(&ref_vm, &prod_vm, &nodes, &[], &[]);
    assert!(
        mismatches
            .iter()
            .any(|m| m.starts_with("effects[debug-log]")),
        "seeded effect difference not detected: {mismatches:?}"
    );
}
