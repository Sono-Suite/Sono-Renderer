//! Deterministic seeded randomized differential testing (section 3, 5 seeds x 50 graphs).

use super::*;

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
            let context = format!("seed=0x{seed:016x} case={case_idx} entry={entry}");
            assert_parity_with_memory(&g.nodes, entry, &init, &watched, &context);
        }
    }
}
