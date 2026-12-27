//! Hand-written literal expectations for comparison and judgement operations.
//!
//! Sources of the expected values (none is production output, RefVm output or
//! a copy of a production table):
//! - Comparisons: the mathematical ordering of finite binary32 values, with
//!   results 1.0 for true and 0.0 for false. Signed zeros are equal, because
//!   `-0.0 == 0.0` in IEEE 754 comparison. NaN and infinity are not tabled here
//!   (their results are statically established only, not literal-tested).
//! - Judge and JudgeSimple: the inclusive-window rule recorded in the matrix
//!   (perfect > great > good > miss; bounds inclusive; distance = source minus
//!   destination). The windows use exact binary fractions (1/16, 1/8, 1/4) so
//!   the expected results do not depend on binary32 rounding.
//!
//! Each table is checked by `check_literal_cases` against RefVm and WatchVm.
//! Agreement with WatchVm is a consistency check, never the source of an
//! expected value.

use super::*;

/// Finite operands only; each row is (operation, operands, expected result).
pub(super) const EQUAL_LITERALS: &[LiteralCase] = &[
    ("Equal", &[1.0, 1.0], 1.0),
    ("Equal", &[1.0, 2.0], 0.0),
    ("Equal", &[-1.0, 1.0], 0.0),
    ("Equal", &[-2.0, -2.0], 1.0),
    ("Equal", &[0.0, -0.0], 1.0),
    ("Equal", &[-0.0, 0.0], 1.0),
    ("Equal", &[0.0, 0.0], 1.0),
    ("Equal", &[1.0e-30, 0.0], 0.0),
    ("Equal", &[LITERAL_F32_MAX, LITERAL_F32_MAX], 1.0),
    ("Equal", &[LITERAL_F32_MAX, -LITERAL_F32_MAX], 0.0),
];

pub(super) const NOT_EQUAL_LITERALS: &[LiteralCase] = &[
    ("NotEqual", &[1.0, 1.0], 0.0),
    ("NotEqual", &[1.0, 2.0], 1.0),
    ("NotEqual", &[-1.0, 1.0], 1.0),
    ("NotEqual", &[-2.0, -2.0], 0.0),
    ("NotEqual", &[0.0, -0.0], 0.0),
    ("NotEqual", &[-0.0, 0.0], 0.0),
    ("NotEqual", &[1.0e-30, 0.0], 1.0),
    ("NotEqual", &[LITERAL_F32_MAX, -LITERAL_F32_MAX], 1.0),
];

pub(super) const GREATER_LITERALS: &[LiteralCase] = &[
    ("Greater", &[2.0, 1.0], 1.0),
    ("Greater", &[1.0, 2.0], 0.0),
    ("Greater", &[1.0, 1.0], 0.0),
    ("Greater", &[0.0, -0.0], 0.0),
    ("Greater", &[-0.0, 0.0], 0.0),
    ("Greater", &[-1.0, -2.0], 1.0),
    ("Greater", &[1.0e-30, 0.0], 1.0),
    ("Greater", &[0.0, -1.0e-30], 1.0),
    ("Greater", &[LITERAL_F32_MAX, -LITERAL_F32_MAX], 1.0),
];

pub(super) const GREATER_OR_LITERALS: &[LiteralCase] = &[
    ("GreaterOr", &[1.0, 1.0], 1.0),
    ("GreaterOr", &[2.0, 1.0], 1.0),
    ("GreaterOr", &[1.0, 2.0], 0.0),
    ("GreaterOr", &[0.0, -0.0], 1.0),
    ("GreaterOr", &[-0.0, 0.0], 1.0),
    ("GreaterOr", &[-1.0, -2.0], 1.0),
    ("GreaterOr", &[-2.0, -1.0], 0.0),
    ("GreaterOr", &[0.0, -1.0e-30], 1.0),
];

pub(super) const LESS_LITERALS: &[LiteralCase] = &[
    ("Less", &[1.0, 2.0], 1.0),
    ("Less", &[2.0, 1.0], 0.0),
    ("Less", &[1.0, 1.0], 0.0),
    ("Less", &[0.0, -0.0], 0.0),
    ("Less", &[-0.0, 0.0], 0.0),
    ("Less", &[-2.0, -1.0], 1.0),
    ("Less", &[-1.0e-30, 0.0], 1.0),
    ("Less", &[-LITERAL_F32_MAX, LITERAL_F32_MAX], 1.0),
];

pub(super) const LESS_OR_LITERALS: &[LiteralCase] = &[
    ("LessOr", &[1.0, 1.0], 1.0),
    ("LessOr", &[1.0, 2.0], 1.0),
    ("LessOr", &[2.0, 1.0], 0.0),
    ("LessOr", &[0.0, -0.0], 1.0),
    ("LessOr", &[-0.0, 0.0], 1.0),
    ("LessOr", &[-1.0, -2.0], 0.0),
    ("LessOr", &[-2.0, -1.0], 1.0),
    ("LessOr", &[0.0, 1.0e-30], 1.0),
];

// Judge operands: source, destination, then perfect, great and good bounds
// (lo, hi). Distance is source minus destination. Windows are 1/16, 1/8 and 1/4.
pub(super) const JUDGE_LITERALS: &[LiteralCase] = &[
    (
        "Judge",
        &[1.0, 1.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        1.0,
    ),
    (
        "Judge",
        &[0.0, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        1.0,
    ),
    (
        "Judge",
        &[0.0625, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        1.0,
    ),
    (
        "Judge",
        &[-0.0625, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        1.0,
    ),
    (
        "Judge",
        &[0.125, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        2.0,
    ),
    (
        "Judge",
        &[-0.125, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        2.0,
    ),
    (
        "Judge",
        &[0.25, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        3.0,
    ),
    (
        "Judge",
        &[-0.25, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        3.0,
    ),
    (
        "Judge",
        &[0.5, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        0.0,
    ),
    (
        "Judge",
        &[-0.5, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        0.0,
    ),
    (
        "Judge",
        &[1.0, 0.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        0.0,
    ),
    (
        "Judge",
        &[0.0, 1.0, -0.0625, 0.0625, -0.125, 0.125, -0.25, 0.25],
        0.0,
    ),
];

// JudgeSimple operands: source, destination, then the perfect, great and good
// half-widths. Expected results match JUDGE_LITERALS with symmetric windows.
pub(super) const JUDGE_SIMPLE_LITERALS: &[LiteralCase] = &[
    ("JudgeSimple", &[1.0, 1.0, 0.0625, 0.125, 0.25], 1.0),
    ("JudgeSimple", &[0.0, 0.0, 0.0625, 0.125, 0.25], 1.0),
    ("JudgeSimple", &[0.0625, 0.0, 0.0625, 0.125, 0.25], 1.0),
    ("JudgeSimple", &[-0.0625, 0.0, 0.0625, 0.125, 0.25], 1.0),
    ("JudgeSimple", &[0.125, 0.0, 0.0625, 0.125, 0.25], 2.0),
    ("JudgeSimple", &[-0.125, 0.0, 0.0625, 0.125, 0.25], 2.0),
    ("JudgeSimple", &[0.25, 0.0, 0.0625, 0.125, 0.25], 3.0),
    ("JudgeSimple", &[-0.25, 0.0, 0.0625, 0.125, 0.25], 3.0),
    ("JudgeSimple", &[0.5, 0.0, 0.0625, 0.125, 0.25], 0.0),
    ("JudgeSimple", &[-0.5, 0.0, 0.0625, 0.125, 0.25], 0.0),
    ("JudgeSimple", &[1.0, 0.0, 0.0625, 0.125, 0.25], 0.0),
    ("JudgeSimple", &[0.0, 1.0, 0.0625, 0.125, 0.25], 0.0),
];

#[test]
fn literal_equal_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Equal", EQUAL_LITERALS);
}

#[test]
fn literal_not_equal_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("NotEqual", NOT_EQUAL_LITERALS);
}

#[test]
fn literal_greater_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Greater", GREATER_LITERALS);
}

#[test]
fn literal_greater_or_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("GreaterOr", GREATER_OR_LITERALS);
}

#[test]
fn literal_less_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Less", LESS_LITERALS);
}

#[test]
fn literal_less_or_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("LessOr", LESS_OR_LITERALS);
}

#[test]
fn literal_judge_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("Judge", JUDGE_LITERALS);
}

#[test]
fn literal_judge_simple_expectations_hold_for_reference_and_watch_vm() {
    check_literal_cases("JudgeSimple", JUDGE_SIMPLE_LITERALS);
}
