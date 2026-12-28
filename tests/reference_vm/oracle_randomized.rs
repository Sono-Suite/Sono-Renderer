//! Deterministic seeded randomized differential testing (section 3, 5 seeds x 50 graphs).
//!
//! Reproduction (VM-TEST-08): every case is generated from a fixed seed and case index, so
//! `seed` and `case` in a failure message regenerate the same graph with
//! `generate_random_expr(&mut Graph::new(), &mut Rng(seed), 3)` after `case` earlier draws
//! of the same seed. A failing graph is also reduced (`reduce_graph`) to a smaller graph
//! that still diverges, and the reduced graph is printed in the failure message.

use super::*;

/// Non-panicking divergence check between RefVm (the expectation source) and the WatchVm
/// consistency subject. Returns the first observed difference, or `None` when the result
/// (bit-exact, NaN equal to NaN), the Ok/Err outcome and the watched state all agree.
pub(crate) fn differential_divergence(
    nodes: &[EngineNode],
    entry: usize,
    init: &[(i64, usize, f64)],
    watched: &[(i64, usize)],
) -> Option<String> {
    let mut ref_vm = RefVm::new(nodes);
    let mut prod_vm = WatchVm::new(nodes);
    for &(block, slot, value) in init {
        ref_vm.set_mem(block, slot, value);
        prod_vm.memory.set(block, slot, value);
    }
    let ref_res = ref_vm.execute(entry);
    let prod_res = prod_vm.execute(entry);
    match (&ref_res, &prod_res) {
        (Ok(r), Ok(p)) => {
            if !(r.is_nan() && p.is_nan()) && r.to_bits() != p.to_bits() {
                return Some(format!("result: RefVm {r} / WatchVm {p}"));
            }
        }
        (Err(_), Err(_)) => {}
        (r, p) => {
            return Some(format!(
                "Ok/Err: RefVm {} / WatchVm {}",
                if r.is_ok() { "Ok" } else { "Err" },
                if p.is_ok() { "Ok" } else { "Err" }
            ));
        }
    }
    state_mismatches(&ref_vm, &prod_vm, nodes, watched, init)
        .into_iter()
        .next()
        .map(|m| format!("state: {m}"))
}

/// Greedy reduction (VM-TEST-08): repeatedly replaces one call node with the constant 0 and
/// keeps the replacement while `still_fails` holds, until no single replacement does. The
/// node indices are kept, so the entry node is unchanged and the result stays a valid graph
/// (every argument still refers to an earlier node). Deterministic for a given input.
pub(crate) fn reduce_graph(
    nodes: &[EngineNode],
    still_fails: impl Fn(&[EngineNode]) -> bool,
) -> Vec<EngineNode> {
    let mut current = nodes.to_vec();
    loop {
        let mut progressed = false;
        for index in 0..current.len() {
            if current[index].func.is_none() {
                continue;
            }
            let mut candidate = current.clone();
            candidate[index] = EngineNode {
                func: None,
                args: Vec::new(),
                value: Some(json!(0.0)),
                extra: BTreeMap::new(),
            };
            if still_fails(&candidate) {
                current = candidate;
                progressed = true;
                break;
            }
        }
        if !progressed {
            return current;
        }
    }
}

// =========================================================================
// 3. Deterministic seeded randomized differential testing (5 seeds × 50)
// =========================================================================

pub(crate) fn generate_random_expr(g: &mut Graph, rng: &mut Rng, depth: usize) -> usize {
    pub(crate) const CONSTS: &[f64] = &[-3.0, -1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.5, 7.0];
    pub(crate) const BLOCKS: &[f64] = &[4000.0, 5000.0, 10000.0];
    pub(crate) const SLOTS: &[f64] = &[0.0, 1.0, 2.0, 3.0];

    if depth == 0 {
        return match rng.usize(3) {
            0 => g.val(*rng.choice(CONSTS)),
            _ => {
                let b = g.val(*rng.choice(BLOCKS));
                let s = g.val(*rng.choice(SLOTS));
                g.call("Get", &[b, s])
            }
        };
    }

    match rng.usize(10) {
        0 => {
            let op = *rng.choice(&["Add", "Subtract", "Multiply"]);
            let a = generate_random_expr(g, rng, depth - 1);
            let b = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[a, b])
        }
        1 => {
            let op = *rng.choice(&["Min", "Max", "Equal", "Greater", "Less"]);
            let a = generate_random_expr(g, rng, depth - 1);
            let b = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[a, b])
        }
        2 => {
            let op = *rng.choice(&["Negate", "Abs", "Floor", "Ceil", "Not"]);
            let a = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[a])
        }
        3 => {
            let c = generate_random_expr(g, rng, depth - 1);
            let t = generate_random_expr(g, rng, depth - 1);
            let f = generate_random_expr(g, rng, depth - 1);
            g.call("If", &[c, t, f])
        }
        4 => {
            let op = *rng.choice(&["And", "Or"]);
            let a = generate_random_expr(g, rng, depth - 1);
            let b = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[a, b])
        }
        5 => {
            let b = g.val(*rng.choice(BLOCKS));
            let s = g.val(*rng.choice(SLOTS));
            let v = generate_random_expr(g, rng, depth - 1);
            g.call("Set", &[b, s, v])
        }
        6 => {
            let op = *rng.choice(&["SetAdd", "SetSubtract"]);
            let b = g.val(*rng.choice(BLOCKS));
            let s = g.val(*rng.choice(SLOTS));
            let v = generate_random_expr(g, rng, depth - 1);
            g.call(op, &[b, s, v])
        }
        7 => {
            let op = *rng.choice(&[
                "IncrementPre",
                "IncrementPost",
                "DecrementPre",
                "DecrementPost",
            ]);
            let b = g.val(*rng.choice(BLOCKS));
            let s = g.val(*rng.choice(SLOTS));
            g.call(op, &[b, s])
        }
        8 => {
            let a = generate_random_expr(g, rng, depth - 1);
            let b = generate_random_expr(g, rng, depth - 1);
            g.call("Execute", &[a, b])
        }
        _ => g.val(*rng.choice(CONSTS)),
    }
}

#[test]
fn differential_randomized_seeded_graphs() {
    pub(crate) const SEEDS: &[u64] = &[
        0x1234_5678,
        0xDEAD_BEEF,
        0xCAFE_BABE,
        0x0BAD_F00D,
        0xFEED_FACE,
    ];
    let watched: Vec<(i64, usize)> = [4000_i64, 5000, 10000]
        .into_iter()
        .flat_map(|b| (0..4_usize).map(move |s| (b, s)))
        .collect();

    for &seed in SEEDS {
        let mut rng = Rng(seed);
        for case_idx in 0..50 {
            let mut g = Graph::new();
            let entry = generate_random_expr(&mut g, &mut rng, 3);
            let init = vec![(4000, 0, 1.0), (5000, 1, -2.0), (10000, 2, 3.0)];
            if let Some(reason) = differential_divergence(&g.nodes, entry, &init, &watched) {
                let reduced = reduce_graph(&g.nodes, |candidate| {
                    differential_divergence(candidate, entry, &init, &watched).is_some()
                });
                let reduced_reason = differential_divergence(&reduced, entry, &init, &watched)
                    .unwrap_or_else(|| "no longer diverges".to_owned());
                panic!(
                    "randomized divergence: seed=0x{seed:016x} case={case_idx} entry={entry} \
                     (depth 3, {} nodes)\n  reason: {reason}\n  reduced ({} call nodes -> \
                     constants where still diverging): {reduced_reason}\n  reduced graph: {}",
                    g.nodes.len(),
                    reduced.iter().filter(|n| n.func.is_some()).count(),
                    serde_json::to_string(&reduced).unwrap_or_default()
                );
            }
        }
    }
}

#[test]
fn reduction_keeps_the_failing_node_and_drops_the_rest() {
    // Seeded fake failure: a graph "fails" while it still contains a Set call. The reducer
    // must keep exactly that call and replace every other call with a constant.
    let mut g = Graph::new();
    let a = g.val(1.0);
    let b = g.val(2.0);
    let sum = g.call("Add", &[a, b]);
    let block = g.val(10000.0);
    let index = g.val(0.0);
    let set = g.call("Set", &[block, index, sum]);
    g.call("Min", &[set, a]);
    let fails = |nodes: &[EngineNode]| nodes.iter().any(|n| n.func.as_deref() == Some("Set"));
    let reduced = reduce_graph(&g.nodes, fails);
    let calls: Vec<&str> = reduced.iter().filter_map(|n| n.func.as_deref()).collect();
    assert_eq!(calls, vec!["Set"], "reduced graph: {reduced:?}");
    assert_eq!(reduced.len(), g.nodes.len(), "node indices must be stable");
    assert!(fails(&reduced));
}
