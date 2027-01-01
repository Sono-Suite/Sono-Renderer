//! Literal expectations for arithmetic, unary and rounding operations (hand-written values; not
//! produced by `RefVm` or by `WatchVm`).

use super::*;

// =========================================================================
// Literal expectations for arithmetic, unary and rounding operations
// (hand-written values; not produced by RefVm or by WatchVm)
// =========================================================================

pub(crate) type LiteralCase = (&'static str, &'static [f64], f64);

pub(crate) const LITERAL_RAW_BLOCK: i64 = 10000;

// Hand-written expectations. Expected NaN means "any NaN". Subnormal inputs
// and zero-argument calls are excluded because their behaviour is not
/// established.
pub(crate) const LITERAL_F32_MAX: f64 = f32::MAX as f64;
pub(crate) const LITERAL_TWO_POW_MINUS_24: f64 = 5.9604644775390625e-8;
pub(crate) const LITERAL_TWO_POW_MINUS_23: f64 = 1.1920928955078125e-7;
pub(crate) const LITERAL_TWO_POW_24: f64 = 16777216.0;

pub(crate) const ADD_LITERALS: &[LiteralCase] = &[
    ("Add", &[1.0, 2.0], 3.0),
    ("Add", &[-1.5, 0.25], -1.25),
    ("Add", &[-0.0, -0.0], -0.0),
    ("Add", &[-0.0, 0.0], 0.0),
    ("Add", &[0.0, -0.0], 0.0),
    ("Add", &[-0.0], -0.0),
    ("Add", &[0.0], 0.0),
    ("Add", &[LITERAL_TWO_POW_24, 1.0], LITERAL_TWO_POW_24),
    ("Add", &[16777218.0, 1.0], 16777220.0),
    ("Add", &[1.0, LITERAL_TWO_POW_MINUS_24], 1.0),
    (
        "Add",
        &[1.0, LITERAL_TWO_POW_MINUS_23],
        1.00000011920928955078125,
    ),
    ("Add", &[LITERAL_F32_MAX, LITERAL_F32_MAX], f64::INFINITY),
    (
        "Add",
        &[-LITERAL_F32_MAX, -LITERAL_F32_MAX],
        f64::NEG_INFINITY,
    ),
    ("Add", &[f64::INFINITY, 1.0], f64::INFINITY),
    ("Add", &[f64::INFINITY, f64::NEG_INFINITY], f64::NAN),
    ("Add", &[f64::NAN, 1.0], f64::NAN),
    ("Add", &[1.0, 1.0, LITERAL_TWO_POW_24], 16777218.0),
    ("Add", &[LITERAL_TWO_POW_24, 1.0, 1.0], LITERAL_TWO_POW_24),
    ("Add", &[1.0, 2.0, 3.0, 4.0], 10.0),
    ("Add", &[-0.0, 0.0, -0.0], 0.0),
];

pub(crate) const SUBTRACT_LITERALS: &[LiteralCase] = &[
    ("Subtract", &[5.0, 3.0], 2.0),
    ("Subtract", &[3.0, 5.0], -2.0),
    ("Subtract", &[0.0, 0.0], 0.0),
    ("Subtract", &[-0.0, 0.0], -0.0),
    ("Subtract", &[-0.0, -0.0], 0.0),
    ("Subtract", &[0.0, -0.0], 0.0),
    ("Subtract", &[16777218.0, 1.0], LITERAL_TWO_POW_24),
    ("Subtract", &[f64::INFINITY, 1.0], f64::INFINITY),
    ("Subtract", &[1.0, f64::INFINITY], f64::NEG_INFINITY),
    ("Subtract", &[f64::INFINITY, f64::INFINITY], f64::NAN),
    (
        "Subtract",
        &[LITERAL_F32_MAX, -LITERAL_F32_MAX],
        f64::INFINITY,
    ),
    ("Subtract", &[f64::NAN, 1.0], f64::NAN),
];

pub(crate) const MULTIPLY_LITERALS: &[LiteralCase] = &[
    ("Multiply", &[2.0, 3.0], 6.0),
    ("Multiply", &[-2.0, 3.0], -6.0),
    ("Multiply", &[-0.0, 5.0], -0.0),
    ("Multiply", &[-0.0, -5.0], 0.0),
    ("Multiply", &[0.0, -5.0], -0.0),
    ("Multiply", &[f64::INFINITY, 0.0], f64::NAN),
    ("Multiply", &[f64::INFINITY, -2.0], f64::NEG_INFINITY),
    ("Multiply", &[LITERAL_F32_MAX, 2.0], f64::INFINITY),
    ("Multiply", &[f64::NAN, 0.0], f64::NAN),
    (
        "Multiply",
        &[1.00000011920928955078125, 1.00000011920928955078125],
        1.0000002384185791015625,
    ),
    ("Multiply", &[2.0, 3.0, 4.0], 24.0),
];

pub(crate) const NEGATE_LITERALS: &[LiteralCase] = &[
    ("Negate", &[2.5], -2.5),
    ("Negate", &[-2.5], 2.5),
    ("Negate", &[0.0], -0.0),
    ("Negate", &[-0.0], 0.0),
    ("Negate", &[f64::INFINITY], f64::NEG_INFINITY),
    ("Negate", &[f64::NEG_INFINITY], f64::INFINITY),
    ("Negate", &[LITERAL_F32_MAX], -LITERAL_F32_MAX),
    ("Negate", &[f64::NAN], f64::NAN),
];

pub(crate) const ABS_LITERALS: &[LiteralCase] = &[
    ("Abs", &[-3.5], 3.5),
    ("Abs", &[3.5], 3.5),
    ("Abs", &[-0.0], 0.0),
    ("Abs", &[0.0], 0.0),
    ("Abs", &[f64::NEG_INFINITY], f64::INFINITY),
    ("Abs", &[f64::INFINITY], f64::INFINITY),
    ("Abs", &[-LITERAL_F32_MAX], LITERAL_F32_MAX),
    ("Abs", &[f64::NAN], f64::NAN),
];

pub(crate) const NOT_LITERALS: &[LiteralCase] = &[
    ("Not", &[0.0], 1.0),
    ("Not", &[-0.0], 1.0),
    ("Not", &[1.0], 0.0),
    ("Not", &[-3.0], 0.0),
    ("Not", &[1.0e-30], 0.0),
    ("Not", &[LITERAL_F32_MAX], 0.0),
    ("Not", &[f64::INFINITY], 0.0),
    ("Not", &[f64::NEG_INFINITY], 0.0),
    ("Not", &[f64::NAN], 0.0),
];

pub(crate) const FLOOR_LITERALS: &[LiteralCase] = &[
    ("Floor", &[3.75], 3.0),
    ("Floor", &[-3.75], -4.0),
    ("Floor", &[-2.5], -3.0),
    ("Floor", &[-0.5], -1.0),
    ("Floor", &[0.5], 0.0),
    ("Floor", &[-0.0], -0.0),
    ("Floor", &[LITERAL_TWO_POW_24], LITERAL_TWO_POW_24),
    ("Floor", &[LITERAL_F32_MAX], LITERAL_F32_MAX),
    ("Floor", &[f64::INFINITY], f64::INFINITY),
    ("Floor", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
    ("Floor", &[f64::NAN], f64::NAN),
];

pub(crate) const CEIL_LITERALS: &[LiteralCase] = &[
    ("Ceil", &[3.25], 4.0),
    ("Ceil", &[-3.25], -3.0),
    ("Ceil", &[2.5], 3.0),
    ("Ceil", &[0.5], 1.0),
    ("Ceil", &[-0.5], -0.0),
    ("Ceil", &[-0.0], -0.0),
    ("Ceil", &[0.0], 0.0),
    ("Ceil", &[-LITERAL_F32_MAX], -LITERAL_F32_MAX),
    ("Ceil", &[f64::INFINITY], f64::INFINITY),
    ("Ceil", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
    ("Ceil", &[f64::NAN], f64::NAN),
];

pub(crate) const TRUNC_LITERALS: &[LiteralCase] = &[
    ("Trunc", &[3.75], 3.0),
    ("Trunc", &[-3.75], -3.0),
    ("Trunc", &[2.5], 2.0),
    ("Trunc", &[-2.5], -2.0),
    ("Trunc", &[0.5], 0.0),
    ("Trunc", &[-0.5], -0.0),
    ("Trunc", &[-0.0], -0.0),
    ("Trunc", &[LITERAL_TWO_POW_24], LITERAL_TWO_POW_24),
    ("Trunc", &[LITERAL_F32_MAX], LITERAL_F32_MAX),
    ("Trunc", &[f64::INFINITY], f64::INFINITY),
    ("Trunc", &[f64::NEG_INFINITY], f64::NEG_INFINITY),
    ("Trunc", &[f64::NAN], f64::NAN),
];

pub(crate) const FRAC_LITERALS: &[LiteralCase] = &[
    ("Frac", &[3.75], 0.75),
    ("Frac", &[-3.75], 0.25),
    ("Frac", &[4.0], 0.0),
    ("Frac", &[0.5], 0.5),
    ("Frac", &[-0.5], 0.5),
    ("Frac", &[-0.0], 0.0),
    (
        "Frac",
        &[-LITERAL_TWO_POW_MINUS_24],
        0.999999940395355224609375,
    ),
    ("Frac", &[LITERAL_F32_MAX], 0.0),
    ("Frac", &[f64::INFINITY], f64::NAN),
    ("Frac", &[f64::NEG_INFINITY], f64::NAN),
    ("Frac", &[f64::NAN], f64::NAN),
];

pub(crate) const SIGN_LITERALS: &[LiteralCase] = &[
    ("Sign", &[2.0], 1.0),
    ("Sign", &[-2.0], -1.0),
    ("Sign", &[1.0e-30], 1.0),
    ("Sign", &[-1.0e-30], -1.0),
    ("Sign", &[0.0], 0.0),
    ("Sign", &[-0.0], 0.0),
    ("Sign", &[LITERAL_F32_MAX], 1.0),
    ("Sign", &[-LITERAL_F32_MAX], -1.0),
    ("Sign", &[f64::INFINITY], 1.0),
    ("Sign", &[f64::NEG_INFINITY], -1.0),
    ("Sign", &[f64::NAN], 0.0),
];

pub(crate) struct LiteralBatch {
    pub(crate) graph: Graph,
    pub(crate) raw: Vec<(usize, f64)>,
    pub(crate) roots: Vec<usize>,
}

impl LiteralBatch {
    pub(crate) fn new() -> Self {
        Self {
            graph: Graph::new(),
            raw: Vec::new(),
            roots: Vec::new(),
        }
    }

    /// Non-finite operands cannot be written as JSON numbers, so they are
    /// preset in temporary memory and read back with `Get`.
    pub(crate) fn value(&mut self, value: f64) -> usize {
        // A -0.0 constant reads as +0.0, so it comes from memory like the non-finite values.
        if value.is_finite() && value.to_bits() != (-0.0_f64).to_bits() {
            return self.graph.val(value);
        }
        self.stored(value)
    }

    /// An operand read from memory, so that it is not a constant.
    fn stored(&mut self, value: f64) -> usize {
        let slot = self.raw.len();
        self.raw.push((slot, value));
        let block = self.graph.val(LITERAL_RAW_BLOCK as f64);
        let index = self.graph.val(slot as f64);
        self.graph.call("Get", &[block, index])
    }

    pub(crate) fn push_case(&mut self, case: &LiteralCase) {
        // A -0.0 that is constant also reads as +0.0, so a case that expects
        // -0.0 computes it at run time.
        let computed = case.2.to_bits() == (-0.0_f64).to_bits();
        let args: Vec<usize> = case
            .1
            .iter()
            .map(|&v| {
                if computed {
                    self.stored(v)
                } else {
                    self.value(v)
                }
            })
            .collect();
        let root = self.graph.call(case.0, &args);
        self.roots.push(root);
    }
}

pub(crate) fn literal_matches(actual: &Result<f64, String>, expected: f64) -> bool {
    match actual {
        Ok(value) if expected.is_nan() => value.is_nan(),
        Ok(value) => value.to_bits() == expected.to_bits(),
        Err(_) => false,
    }
}

pub(crate) fn check_literal_cases(op: &str, cases: &[LiteralCase]) {
    let mut batch = LiteralBatch::new();
    for case in cases {
        assert_eq!(case.0, op, "table entry under the wrong operation");
        batch.push_case(case);
    }
    let nodes = batch.graph.nodes.clone();
    let mut failures = Vec::new();

    for (case, &root) in cases.iter().zip(&batch.roots) {
        let mut ref_vm = RefVm::new(&nodes);
        for &(slot, value) in &batch.raw {
            ref_vm.set_mem(LITERAL_RAW_BLOCK, slot, value);
        }
        let ref_outcome = ref_vm.execute(root).map_err(|e| e.to_string());
        if !literal_matches(&ref_outcome, case.2) {
            failures.push(format!(
                "RefVm: {op}{:?} expected {:?}, got {ref_outcome:?}",
                case.1, case.2
            ));
        }

        let mut prod_vm = WatchVm::new(&nodes);
        for &(slot, value) in &batch.raw {
            prod_vm.memory.set(LITERAL_RAW_BLOCK, slot, value);
        }
        let prod_outcome = prod_vm.execute(root).map_err(|e| format!("{e:#}"));
        if !literal_matches(&prod_outcome, case.2) {
            failures.push(format!(
                "WatchVm: {op}{:?} expected {:?}, got {prod_outcome:?}",
                case.1, case.2
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "literal expectation mismatches:\n{}",
        failures.join("\n")
    );
}

#[test]
fn literal_add_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Add", ADD_LITERALS);
}

#[test]
fn literal_subtract_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Subtract", SUBTRACT_LITERALS);
}

#[test]
fn literal_multiply_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Multiply", MULTIPLY_LITERALS);
}

#[test]
fn literal_negate_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Negate", NEGATE_LITERALS);
}

#[test]
fn literal_abs_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Abs", ABS_LITERALS);
}

#[test]
fn literal_not_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Not", NOT_LITERALS);
}

#[test]
fn literal_floor_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Floor", FLOOR_LITERALS);
}

#[test]
fn literal_ceil_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Ceil", CEIL_LITERALS);
}

#[test]
fn literal_trunc_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Trunc", TRUNC_LITERALS);
}

#[test]
fn literal_frac_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Frac", FRAC_LITERALS);
}

#[test]
fn literal_sign_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Sign", SIGN_LITERALS);
}
