//! Testing VM: `Random` and `RandomInteger` (VM-1 plan package P2).
//!
//! Evidence used for the expected behaviour:
//! - Interval shape from the official Engine Specs pages pinned in
//!   `artifacts/conformance/watch-random.json`: `Random(min,max)` returns a value
//!   in the inclusive interval `[min,max]`; `RandomInteger(min,max)` returns an
//!   integer in the half-open interval `[min,max)`. Both take exactly two arguments.
//! - Bound conversion for `RandomInteger`: static AArch64 inspection of the 1.1.4
//!   client converts each Single bound to int32 with `saturating conversion` (round toward zero),
//!   recorded in `artifacts/conformance/watch-random.json` (not a live differential).
//! - Generator stepping: the xorshift32 step recorded for the 1.1.5 client in
//!   `docs/CONFORMANCE.md` / `docs/VM_CONFORMANCE_AUDIT.md`. The triple (13, 17, 5)
//!   is the standard xorshift32 used by Unity.Mathematics.Random; it is not
//!   reproduced from a repository artifact.
//!
//! ASSUMPTIONS (not established by any evidence in the repository, so no
//! sequence-level expectation is asserted):
//! - the initial generator state / seed used by the 1.1.5 client;
//! - the mapping from a raw 32-bit step to a unit-interval float;
//! - the exact integer mapping inside `RandomInteger` (rejection vs modulo);
//! - whether a degenerate `Random(min,min)` consumes a generator step.
//! Tests therefore check interval shape, integrality, bound conversion,
//! arity, operand order and determinism for a fixed seed, never a specific
//! sequence. Non-finite bounds and reversed/empty ranges are unspecified and
//! are asserted only as errors on the reference side.

use super::*;

/// ASSUMPTION: initial xorshift32 state. The repository has no seed evidence.
pub(super) const ASSUMED_INITIAL_STATE: u32 = 0x2545_F491;

/// One xorshift32 step (shift triple 13, 17, 5). The state must stay non-zero.
pub(super) fn xorshift32_step(state: &mut u32) -> u32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

/// ASSUMPTION: unit-interval mapping `x / 2^32`, always in `[0, 1)`.
fn unit_sample(vm: &mut RefVm<'_>) -> f64 {
    f64::from(xorshift32_step(&mut vm.random_state)) / 4_294_967_296.0
}

/// Single-precision bound conversion toward zero (saturating conversion evidence). Non-finite
/// or out-of-int32 bounds are unspecified and rejected.
fn bound_to_i32_toward_zero(value: f64) -> Result<i32, String> {
    let single = value as f32;
    if !single.is_finite() {
        return Err(format!("RandomInteger bound is non-finite: {value}"));
    }
    let truncated = f64::from(single).trunc();
    if truncated < f64::from(i32::MIN) || truncated > f64::from(i32::MAX) {
        return Err(format!("RandomInteger bound outside int32: {value}"));
    }
    Ok(truncated as i32)
}

/// Dispatch for `Random` and `RandomInteger`. Arity is checked before operands
/// are evaluated, matching the other RefVm operations.
pub(super) fn eval(vm: &mut RefVm<'_>, index: usize, func: &str) -> Result<f64, String> {
    let count = vm.nodes[index].args.len();
    require_arity(func, count, 2)?;
    let args = vm.eval_all_args(index)?;
    let (lo, hi) = (args[0], args[1]);
    match func {
        "Random" => {
            if !lo.is_finite() || !hi.is_finite() {
                return Err(format!("Random bounds must be finite, got {lo}, {hi}"));
            }
            if lo > hi {
                return Err(format!("Random bounds reversed: {lo} > {hi}"));
            }
            let u = unit_sample(vm);
            Ok(lo + u * (hi - lo))
        }
        "RandomInteger" => {
            let lo = bound_to_i32_toward_zero(lo)?;
            let hi = bound_to_i32_toward_zero(hi)?;
            if lo >= hi {
                return Err(format!("RandomInteger range is empty: [{lo}, {hi})"));
            }
            let span = i64::from(hi) - i64::from(lo);
            let u = unit_sample(vm);
            let offset = (u * span as f64).floor() as i64;
            Ok((i64::from(lo) + offset.clamp(0, span - 1)) as f64)
        }
        other => Err(format!("random dispatch received {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs one graph on RefVm and WatchVm with the same entry point. Both
    /// sides are expected to succeed; the returned value comes from RefVm.
    fn both_ok(nodes: &[EngineNode], entry: usize) -> (f64, f64) {
        let mut r = RefVm::new(nodes);
        let mut p = WatchVm::new(nodes);
        let rv = r.execute(entry).expect("RefVm must succeed");
        let pv = p.execute(entry).expect("WatchVm must succeed");
        (rv, pv)
    }

    /// Builds `func(lo, hi)` as the entry node.
    fn binary_graph(func: &str, lo: f64, hi: f64) -> (Vec<EngineNode>, usize) {
        let mut g = Graph::new();
        let a = g.val(lo);
        let b = g.val(hi);
        let entry = g.call(func, &[a, b]);
        (g.nodes, entry)
    }

    #[test]
    fn ref_random_interval_shape_and_arity_errors() {
        // Inclusive [min,max] over many draws, checked on both interpreters.
        let (nodes, entry) = binary_graph("Random", -3.5, 7.25);
        let mut r = RefVm::new(&nodes);
        let mut p = WatchVm::new(&nodes);
        for _ in 0..512 {
            let rv = r.execute(entry).unwrap();
            let pv = p.execute(entry).unwrap();
            assert!((-3.5..=7.25).contains(&rv), "RefVm out of range: {rv}");
            assert!((-3.5..=7.25).contains(&pv), "WatchVm out of range: {pv}");
        }
        // Degenerate interval returns the bound itself.
        let (nodes, entry) = binary_graph("Random", 2.5, 2.5);
        assert_eq!(both_ok(&nodes, entry).0, 2.5);
        // Arity is fixed at two; one and three operands are rejected.
        for args in [1usize, 3] {
            let mut g = Graph::new();
            let vals: Vec<usize> = (0..args).map(|i| g.val(i as f64)).collect();
            let entry = g.call("Random", &vals);
            assert!(RefVm::new(&g.nodes).execute(entry).is_err());
        }
        // Reversed bounds are unspecified: RefVm reports an error, and so does production.
        let (nodes, entry) = binary_graph("Random", 1.0, 0.0);
        assert!(RefVm::new(&nodes).execute(entry).is_err());
        assert!(WatchVm::new(&nodes).execute(entry).is_err());
    }

    #[test]
    fn ref_random_integer_half_open_and_trunc_toward_zero() {
        // Fractional bounds are truncated toward zero: [-2.7, 3.9) -> [-2, 3).
        let (nodes, entry) = binary_graph("RandomInteger", -2.7, 3.9);
        let mut seen = BTreeSet::new();
        let mut r = RefVm::new(&nodes);
        for _ in 0..1024 {
            let v = r.execute(entry).unwrap();
            assert_eq!(v.fract(), 0.0, "RandomInteger must be integral: {v}");
            assert!((-2.0..3.0).contains(&v), "RefVm outside [-2,3): {v}");
            seen.insert(v as i64);
        }
        // Every value in the half-open range is reachable over many draws.
        assert_eq!(seen, (-2..3).collect::<BTreeSet<i64>>());
        // Production uses the same bound conversion: its values stay in [-2,3).
        let mut p = WatchVm::new(&nodes);
        for _ in 0..256 {
            let v = p.execute(entry).unwrap();
            assert!((-2.0..3.0).contains(&v), "WatchVm outside [-2,3): {v}");
        }
        // Unit range [min, min+1) returns min.
        let (nodes, entry) = binary_graph("RandomInteger", 4.0, 5.0);
        assert_eq!(both_ok(&nodes, entry).0, 4.0);
    }

    #[test]
    fn ref_random_integer_rejects_empty_and_non_finite_ranges() {
        // Empty ranges: [5,5) and reversed bounds.
        for (lo, hi) in [(5.0, 5.0), (6.0, 2.0), (0.2, 0.9)] {
            let (nodes, entry) = binary_graph("RandomInteger", lo, hi);
            assert!(RefVm::new(&nodes).execute(entry).is_err(), "[{lo},{hi})");
        }
        // Non-finite bounds are unspecified: RefVm rejects them.
        let (nodes, entry) = binary_graph("RandomInteger", f64::INFINITY, 3.0);
        assert!(RefVm::new(&nodes).execute(entry).is_err());
    }

    #[test]
    fn ref_random_fixed_seed_is_deterministic_and_steps_xorshift32() {
        // Determinism for a fixed seed and an explicit xorshift32 step check.
        let mut s = ASSUMED_INITIAL_STATE;
        let first = xorshift32_step(&mut s);
        assert_ne!(first, ASSUMED_INITIAL_STATE);
        assert_ne!(s, 0);
        let mut t = ASSUMED_INITIAL_STATE;
        assert_eq!(xorshift32_step(&mut t), first);

        let (nodes, entry) = binary_graph("RandomInteger", 0.0, 1000.0);
        let run = || {
            let mut r = RefVm::new(&nodes);
            (0..32)
                .map(|_| r.execute(entry).unwrap())
                .collect::<Vec<f64>>()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn differential_random_and_random_integer_properties() {
        // Sequences are not compared (seed and mapping are assumptions). Only
        // interval shape, integrality and bound conversion are checked.
        for (func, lo, hi) in [
            ("Random", 0.0, 1.0),
            ("Random", -10.5, -2.0),
            ("RandomInteger", 0.0, 10.0),
            ("RandomInteger", -7.9, 2.2),
        ] {
            let (nodes, entry) = binary_graph(func, lo, hi);
            let mut p = WatchVm::new(&nodes);
            let mut r = RefVm::new(&nodes);
            for _ in 0..64 {
                let pv = p.execute(entry).unwrap();
                let rv = r.execute(entry).unwrap();
                for v in [rv, pv] {
                    assert!(v.is_finite(), "{func}({lo},{hi}) produced {v}");
                    if func == "RandomInteger" {
                        assert_eq!(v.fract(), 0.0);
                        let (a, b) = (lo.trunc(), hi.trunc());
                        assert!(v >= a && v < b, "{func}({lo},{hi}) -> {v}");
                    } else {
                        assert!(v >= lo && v <= hi, "{func}({lo},{hi}) -> {v}");
                    }
                }
            }
        }
    }
}
