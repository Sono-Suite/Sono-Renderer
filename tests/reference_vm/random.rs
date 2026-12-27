//! Testing VM: `Random` and `RandomInteger` (VM-1 plan package P2; revised 2026-12-27).
//!
//! Evidence classes (mirrored in `docs/vm-conformance-matrix.json`, field `evidence`):
//!
//! INDEPENDENT (official contract):
//! - `Random(min,max)` returns a value in the inclusive interval `[min,max]`;
//!   `RandomInteger(min,max)` returns an integer in the half-open `[min,max)`.
//!   Both take exactly two arguments. Source: Engine Specs pages pinned in
//!   `artifacts/conformance/watch-random.json`.
//!
//! Established by compatibility research.
//! Established by compatibility research.
//! - `GetRandom` and `GetRandomInteger` load the 32-bit state
//!   word first and use that pre-step word for the sample. The step is
//!   `x ^= x << 13; x ^= x >> 17; x ^= x << 5`, stored back. The triple is confirmed.
//! - `Random` unit sample: `0x3F800000` with `bfxil ... #9, #23` from the sample, so
//!   `u = asfloat(0x3F800000 | (sample >> 9)) - 1.0`; then `(max - min) * u + min` in
//!   Single precision, with no clamp.
//! - `GetRandomInteger`: `span = max - min` (32-bit), `offset = (sample * span) >> 32`
//!   (`umull` then `lsr #32`), `result = min + offset` (32-bit). There is NO
//! Established by compatibility research.
//! Established by compatibility research.
//! Established by compatibility research.
//!: each bound is `saturating conversion` (truncate, saturate, NaN -> 0), and +Inf
//!   selects `0x80000000` through `FCMP`/`CSEL`. NaN is not equal to +Inf, so NaN -> 0.
//!   -Inf saturates to int32 minimum.
//! - The result is converted to Single.
//!
//! PARTLY-ASSUMED (1.1.5 static):
//! - Per-context state selection (`LevelWatchContext` offsets 860/928 pick a state
//!   from a per-thread pool). RefVm keeps one state per run.
//!
//! NOT ESTABLISHED (rejected as evidence):
//! - Seed. `ContextUtils.InitializeRandoms` seeds each random state from
//!   `UnityEngine.Random.value * 2^32` (`Random.get_value`, `0x4F800000`,
//!   `FCVTZU`), so 1.1.5 has no fixed, repository-visible seed. The `TEST_FIXTURE_STATE`
//!   below is a test fixture that makes RefVm runs repeatable. It is not an official
//!   value and no sequence-level expectation is asserted.
//! - Per-context state selection (`LevelWatchContext` offsets 860/928 pick a state
//!   from a per-thread pool). RefVm keeps one state per run.
//!
//! - `RandomInteger` has no empty-range check in 1.1.5 (the span is a wrapping
//!   32-bit difference) and the integer result is converted to Single.
//!
//! PRODUCTION-DERIVED (policy, not official):
//! - `Random` with non-finite or reversed bounds returns an error. 1.1.5 does not
//!   show a check in the decoded path, so this is unspecified and RefVm fails closed.
//!   Production shares this policy.

use super::*;

/// FIXTURE ONLY: a non-zero xorshift32 state so that RefVm runs are repeatable.
/// This is not 1.1.5 evidence (see the module note on seeding).
pub(super) const TEST_FIXTURE_STATE: u32 = 0x2545_F491;

/// One xorshift32 step (shift triple 13, 17, 5). The state must stay non-zero.
pub(super) fn xorshift32_step(state: &mut u32) -> u32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

/// Returns the pre-step state word and advances the generator. 1.1.5 `GetRandom` and
/// `GetRandomInteger` both derive the sample from the word loaded before the xorshift step.
fn take_sample(vm: &mut RefVm<'_>) -> u32 {
    let sample = vm.random_state;
    xorshift32_step(&mut vm.random_state);
    sample
}

/// `Random` unit sample, following the 1.1.5 `GetRandom` mantissa construction:
/// `asfloat(0x3F800000 | (sample >> 9)) - 1.0`, which lies in `[0, 1)`.
fn unit_sample_mantissa(vm: &mut RefVm<'_>) -> f32 {
    let bits = 0x3F80_0000_u32 | (take_sample(vm) >> 9);
    f32::from_bits(bits) - 1.0
}

/// Bound conversion for `RandomInteger`, from the 1.1.5 Interpret evidence above.
/// `+Inf` selects int32 minimum; every other value is converted with a saturating truncation
/// (truncate toward zero, saturate, NaN -> 0).
fn bound_to_i32(value: f64) -> i32 {
    let single = value as f32;
    if single == f32::INFINITY {
        return i32::MIN;
    }
    // Rust `as` truncates toward zero, saturates and maps NaN to 0, like the conversion above.
    single as i32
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
            // Single-precision evaluation, operand order as in the 1.1.5 semantics:
            // span = max - min; result = span * u + min.
            let (lo32, hi32) = (lo as f32, hi as f32);
            let span = hi32 - lo32;
            let u = unit_sample_mantissa(vm);
            Ok(f64::from(span * u + lo32))
        }
        "RandomInteger" => {
            let lo = bound_to_i32(lo);
            let hi = bound_to_i32(hi);
            // 1.1.5 raw: neither path checks lo < hi. The span is the 32-bit wrapping
            // difference, so lo == hi yields lo and lo > hi wraps. The offset is bits 32..
            // of sample * span with no mask, and the 32-bit sum with lo is converted to
            // Single.
            let span = u64::from((hi as u32).wrapping_sub(lo as u32));
            let sample = u64::from(take_sample(vm));
            let offset = (sample * span) >> 32;
            let value = lo.wrapping_add(offset as u32 as i32);
            Ok(f64::from(value as f32))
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

    /// Non-finite values cannot be stored as JSON literals in `EngineNode`, so
    /// infinities and NaN are produced by `Divide(num, 0)` / `Divide(0, 0)`.
    fn divide_value(g: &mut Graph, num: f64, den: f64) -> usize {
        let a = g.val(num);
        let b = g.val(den);
        g.call("Divide", &[a, b])
    }

    /// Builds `RandomInteger(lo, hi)` with a computed lower bound.
    fn random_integer_with_lo(
        lo: impl Fn(&mut Graph) -> usize,
        hi: f64,
    ) -> (Vec<EngineNode>, usize) {
        let mut g = Graph::new();
        let a = lo(&mut g);
        let b = g.val(hi);
        let entry = g.call("RandomInteger", &[a, b]);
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
    fn ref_random_integer_empty_ranges_wrap_and_nan_is_zero() {
        // lo == hi: span 0, so the result is lo (no error; 1.1.5 has no empty-range check).
        let (nodes, entry) = binary_graph("RandomInteger", 5.0, 5.0);
        assert_eq!(both_ok(&nodes, entry).0, 5.0);
        // Fractional bounds that truncate to 0 and 0 also return 0.
        let (nodes, entry) = binary_graph("RandomInteger", 0.2, 0.9);
        assert_eq!(both_ok(&nodes, entry).0, 0.0);
        // Reversed bounds wrap: span = 2 - 6 in 32 bits, offset unmasked, result = 6 + offset
        // as int32. Every result is an integer in the int32 range.
        let (nodes, entry) = binary_graph("RandomInteger", 6.0, 2.0);
        let mut r = RefVm::new(&nodes);
        for _ in 0..64 {
            let v = r.execute(entry).unwrap();
            assert!(v.fract() == 0.0, "reversed bounds not integral: {v}");
            assert!(v >= f64::from(i32::MIN) && v <= f64::from(i32::MAX), "{v}");
        }
        // NaN bounds convert to 0 (NaN is not +Inf, so the select keeps the
        // converted result). [0, 3) is therefore the non-empty range.
        let (nodes, entry) = random_integer_with_lo(|g| divide_value(g, 0.0, 0.0), 3.0);
        let mut r = RefVm::new(&nodes);
        for _ in 0..64 {
            let v = r.execute(entry).unwrap();
            assert!((0.0..3.0).contains(&v), "NaN lower bound: {v}");
        }
        // Both NaN: span 0, result 0.
        let mut g = Graph::new();
        let a = divide_value(&mut g, 0.0, 0.0);
        let b = divide_value(&mut g, 0.0, 0.0);
        let entry = g.call("RandomInteger", &[a, b]);
        assert_eq!(RefVm::new(&g.nodes).execute(entry).unwrap(), 0.0);
    }

    #[test]
    fn ref_random_integer_infinite_bounds_follow_established_behaviour() {
        // +Inf lower bound selects int32 minimum; [MIN, 3) is non-empty.
        let (nodes, entry) = random_integer_with_lo(|g| divide_value(g, 1.0, 0.0), 3.0);
        let mut r = RefVm::new(&nodes);
        for _ in 0..256 {
            let v = r.execute(entry).unwrap();
            assert!(v >= f64::from(i32::MIN) && v < 3.0, "+Inf lower bound: {v}");
        }
        // Sanity: the fixture really is +Inf (Divide(1, 0)), not a missing node.
        let mut g2 = Graph::new();
        let inf = divide_value(&mut g2, 1.0, 0.0);
        assert_eq!(RefVm::new(&g2.nodes).execute(inf).unwrap(), f64::INFINITY);
        // -Inf saturates to int32 minimum by saturating conversion: [MIN, 0).
        let (nodes, entry) = random_integer_with_lo(|g| divide_value(g, -1.0, 0.0), 0.0);
        let mut r = RefVm::new(&nodes);
        for _ in 0..256 {
            let v = r.execute(entry).unwrap();
            assert!(v >= f64::from(i32::MIN) && v < 0.0, "-Inf lower bound: {v}");
        }
        // Finite overflow saturates the bound: 3e9 -> INT32_MAX, so the span is 2^31 - 1.
        let (nodes, entry) = binary_graph("RandomInteger", 0.0, 3.0e9);
        let mut r = RefVm::new(&nodes);
        for _ in 0..256 {
            let v = r.execute(entry).unwrap();
            // Single rounding of values near INT32_MAX may round up to 2^31.
            assert!(v >= 0.0 && v <= f64::from(i32::MAX), "saturated bound: {v}");
        }
    }

    #[test]
    fn ref_random_mapping_matches_decoded_1_1_5_constructions() {
        // Self-consistency of the decoded formulas for a known state.
        let state0 = 0x0123_4567_u32;
        let mut expected_state = state0;
        let step = xorshift32_step(&mut expected_state);

        // Random(0,1): u = asfloat(0x3F800000 | (sample >> 9)) - 1.0 with the PRE-step sample
        // (1.1.5 GetRandom loads the word before the xorshift step), result = span * u + min.
        let (nodes, entry) = binary_graph("Random", 0.0, 1.0);
        let mut r = RefVm::new(&nodes);
        r.random_state = state0;
        let got = r.execute(entry).unwrap();
        let u = f32::from_bits(0x3F80_0000 | (state0 >> 9)) - 1.0;
        assert_eq!(got.to_bits(), f64::from(u).to_bits());
        assert_eq!(
            r.random_state, step,
            "the step is still stored after the draw"
        );

        // RandomInteger(-5, 12): offset = (sample * 17) >> 32 with the pre-step sample, no mask.
        let (nodes, entry) = binary_graph("RandomInteger", -5.0, 12.0);
        let mut r = RefVm::new(&nodes);
        r.random_state = state0;
        let got = r.execute(entry).unwrap();
        let offset = (u64::from(state0) * 17) >> 32;
        assert_eq!(
            got,
            f64::from((-5_i32).wrapping_add(offset as u32 as i32) as f32)
        );
    }

    #[test]
    fn ref_random_integer_large_span_keeps_bit_31_of_the_offset() {
        // Span 4e9 (fits 32 bits). With sample 0xFFFF_FFFF the offset is about 4e9 >= 2^31.
        // Raw 1.1.5 has no 0x7FFFFFFF mask, so bit 31 survives into the result.
        let (nodes, entry) = binary_graph("RandomInteger", -2_000_000_000.0, 2_000_000_000.0);
        let mut r = RefVm::new(&nodes);
        r.random_state = 0xFFFF_FFFF;
        let got = r.execute(entry).unwrap();
        let offset = (0xFFFF_FFFF_u64 * 4_000_000_000_u64) >> 32;
        assert!(offset >= 1 << 31, "fixture must exceed 2^31: {offset}");
        let expected = (-2_000_000_000_i32).wrapping_add(offset as u32 as i32);
        assert_eq!(got, f64::from(expected as f32));
        // Single rounding may land on the exclusive bound 2e9 (the value is 1999999999.x).
        assert!(got >= -2_000_000_000.0 && got <= 2_000_000_000.0, "{got}");
    }

    #[test]
    fn ref_random_fixed_seed_is_deterministic_and_steps_xorshift32() {
        // Determinism for a fixed fixture state and an explicit xorshift32 step check.
        let mut s = TEST_FIXTURE_STATE;
        let first = xorshift32_step(&mut s);
        assert_ne!(first, TEST_FIXTURE_STATE);
        assert_ne!(s, 0);
        let mut t = TEST_FIXTURE_STATE;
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
        // Sequences are not compared (1.1.5 seeds from UnityEngine.Random; no fixed
        // sequence is established). Only interval shape, integrality and bound conversion.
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
