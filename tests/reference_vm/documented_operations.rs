//! Testing VM: literal expectations for documented operation rules that had no literal test
//! (Phase 1 evidence review, batch two).
//!
//! Expectations come only from the official Sonolus engine-spec pages, accessed 2026-12-27
//! (<https://wiki.sonolus.com/engine-specs/functions/...>). None of the pages carries a version
//! statement. Where the 1.1.5 compiler's constant-folding (`sonolus.js-compiler`, release commit
//! `cecea6d2f0`, "Support Sonolus 1.1.5") is cited, it is a second official source and is noted
//! per test. Passing these tests is documentation-supported agreement, not independent
//! verification of the 1.1.5 application.
//!
//! Covered: shifted and pointed memory variants (equivalences and return rules), `SetAdd`,
//! `Execute`, `Execute0`, `Block`/`Break`, `And`/`Or`/`Not`, `Trunc`/`Ceil`/`Floor`, `Clamp`,
//! `Lerp`/`LerpClamped`, `Remap`/`RemapClamped`, the variadic folds, `Min`/`Max`, `Negate`/`Abs`,
//! `StackPush`/`StackPop`, `Get` on a missing block, and `StreamGetPreviousKey`.
//!
//! Not asserted here (documented differences, see `docs/REFERENCE_VM.md`): the stack setters'
//! return values (the official pages say `value` or the pointer; the Testing VM returns 0), and
//! `Min`/`Max`/`Sign`/`Round` with NaN or ties, which the official pages do not specify.

use super::*;

const TEMP: f64 = 10000.0;

#[test]
fn shifted_memory_variants_follow_documented_index_and_return_rules() {
    // Official: GetShifted(id, x, y, s) = Get(id, x + y*s); SetShifted returns value;
    // IncrementPre/DecrementPre return the value before the change, IncrementPost/DecrementPost
    // return the value after it. Index 2 + 3*4 = 14.
    let mut g = Graph::new();
    let blk = g.val(TEMP);
    let x = g.val(2.0);
    let y = g.val(3.0);
    let s = g.val(4.0);
    let slot14 = g.val(14.0);
    let seven = g.val(7.0);
    let nine = g.val(9.0);
    let seed = g.call("Set", &[blk, slot14, seven]);
    let get_shifted = g.call("GetShifted", &[blk, x, y, s]);
    let inc_pre = g.call("IncrementPreShifted", &[blk, x, y, s]);
    let read_after_inc = g.call("Get", &[blk, slot14]);
    let inc_post = g.call("IncrementPostShifted", &[blk, x, y, s]);
    let dec_pre = g.call("DecrementPreShifted", &[blk, x, y, s]);
    let dec_post = g.call("DecrementPostShifted", &[blk, x, y, s]);
    let set_shifted = g.call("SetShifted", &[blk, x, y, s, nine]);
    let read_after_set = g.call("Get", &[blk, slot14]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(
        vm.execute(seed).unwrap(),
        7.0,
        "Set returns the assigned value"
    );
    assert_eq!(
        vm.execute(get_shifted).unwrap(),
        7.0,
        "GetShifted = Get(id, x+y*s)"
    );
    assert_eq!(
        vm.execute(inc_pre).unwrap(),
        7.0,
        "IncrementPreShifted returns the old value"
    );
    assert_eq!(
        vm.execute(read_after_inc).unwrap(),
        8.0,
        "IncrementPreShifted stores old+1"
    );
    assert_eq!(
        vm.execute(inc_post).unwrap(),
        9.0,
        "IncrementPostShifted returns the new value"
    );
    assert_eq!(
        vm.execute(dec_pre).unwrap(),
        9.0,
        "DecrementPreShifted returns the old value"
    );
    assert_eq!(
        vm.execute(dec_post).unwrap(),
        7.0,
        "DecrementPostShifted returns the new value"
    );
    assert_eq!(
        vm.execute(set_shifted).unwrap(),
        9.0,
        "SetShifted returns value"
    );
    assert_eq!(
        vm.execute(read_after_set).unwrap(),
        9.0,
        "SetShifted writes Get(id, x+y*s)"
    );
}

#[test]
fn pointed_memory_variants_follow_documented_equivalences() {
    // Official: GetPointed(id, index, offset) = Get(Get(id, index), Get(id, index+1) + offset);
    // SetPointed(id, index, offset, value) = Set(Get(id, index), Get(id, index+1) + offset, value);
    // IncrementPrePointed/DecrementPrePointed (and the Post forms) equal the unpointed operation
    // applied to that same target. The pointer block is 10000 and the pointed index is 3 + 2 = 5.
    let mut g = Graph::new();
    let blk = g.val(TEMP);
    let idx0 = g.val(0.0);
    let idx1 = g.val(1.0);
    let slot5 = g.val(5.0);
    let off = g.val(2.0);
    let ptr_block = g.val(TEMP);
    let ptr_index = g.val(3.0);
    let forty_two = g.val(42.0);
    let seed_ptr_block = g.call("Set", &[blk, idx0, ptr_block]);
    let seed_ptr_index = g.call("Set", &[blk, idx1, ptr_index]);
    let seed_target = g.call("Set", &[blk, slot5, forty_two]);
    let get_pointed = g.call("GetPointed", &[blk, idx0, off]);
    let inc_pre = g.call("IncrementPrePointed", &[blk, idx0, off]);
    let inc_post = g.call("IncrementPostPointed", &[blk, idx0, off]);
    let dec_pre = g.call("DecrementPrePointed", &[blk, idx0, off]);
    let dec_post = g.call("DecrementPostPointed", &[blk, idx0, off]);
    let read_target = g.call("Get", &[blk, slot5]);
    let eight = g.val(8.0);
    let setadd = g.call("SetAdd", &[blk, slot5, eight]);
    let read_after_setadd = g.call("Get", &[blk, slot5]);
    let fifty = g.val(77.0);
    let setpointed = g.call("SetPointed", &[blk, idx0, off, fifty]);
    let read_after_setpointed = g.call("Get", &[blk, slot5]);

    let mut vm = RefVm::new(&g.nodes);
    for seed in [seed_ptr_block, seed_ptr_index, seed_target] {
        vm.execute(seed).unwrap();
    }
    assert_eq!(
        vm.execute(get_pointed).unwrap(),
        42.0,
        "GetPointed reads the pointed slot"
    );
    assert_eq!(
        vm.execute(inc_pre).unwrap(),
        42.0,
        "IncrementPrePointed returns old"
    );
    assert_eq!(
        vm.execute(read_target).unwrap(),
        43.0,
        "IncrementPrePointed stores old+1"
    );
    assert_eq!(
        vm.execute(inc_post).unwrap(),
        44.0,
        "IncrementPostPointed returns new"
    );
    assert_eq!(
        vm.execute(dec_pre).unwrap(),
        44.0,
        "DecrementPrePointed returns old"
    );
    assert_eq!(
        vm.execute(dec_post).unwrap(),
        42.0,
        "DecrementPostPointed returns new"
    );
    assert_eq!(
        vm.execute(setadd).unwrap(),
        50.0,
        "SetAdd = Set(id, i, Add(Get, v)) returns value"
    );
    assert_eq!(
        vm.execute(read_after_setadd).unwrap(),
        50.0,
        "SetAdd stores the sum"
    );
    assert_eq!(
        vm.execute(setpointed).unwrap(),
        77.0,
        "SetPointed returns value"
    );
    assert_eq!(
        vm.execute(read_after_setpointed).unwrap(),
        77.0,
        "SetPointed writes the target"
    );
}

#[test]
fn execute_family_and_block_break_follow_documented_return_values() {
    let mut g = Graph::new();
    let one = g.val(1.0);
    let two = g.val(2.0);
    let three = g.val(3.0);
    let eight = g.val(8.0);
    let exec_last = g.call("Execute", &[one, two, three]);
    let exec0 = g.call("Execute0", &[one, two]);
    let brk = g.call("Break", &[one, eight]);
    let block_break = g.call("Block", &[brk]);
    let body_sum = g.call("Add", &[one, two]);
    let block_body = g.call("Block", &[body_sum]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(
        vm.execute(exec_last).unwrap(),
        3.0,
        "Execute returns the last value"
    );
    assert_eq!(vm.execute(exec0).unwrap(), 0.0, "Execute0 returns 0");
    assert_eq!(
        vm.execute(block_break).unwrap(),
        8.0,
        "Block returns the value of Break(1, 8)"
    );
    assert_eq!(
        vm.execute(block_body).unwrap(),
        3.0,
        "Block returns the body result"
    );
}

#[test]
fn logic_operations_follow_documented_return_values() {
    let mut g = Graph::new();
    let v = |g: &mut Graph, x: f64| g.val(x);
    let a = v(&mut g, 1.0);
    let b = v(&mut g, 2.0);
    let c = v(&mut g, 3.0);
    let zero = v(&mut g, 0.0);
    let five = v(&mut g, 5.0);
    let seven = v(&mut g, 7.0);
    let and_all = g.call("And", &[a, b, c]);
    let and_zero = g.call("And", &[a, zero, c]);
    let or_first = g.call("Or", &[zero, five, seven]);
    let or_none = g.call("Or", &[zero, zero]);
    let not_zero = g.call("Not", &[zero]);
    let not_three = g.call("Not", &[c]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(
        vm.execute(and_all).unwrap(),
        3.0,
        "And returns the last value when all are nonzero"
    );
    assert_eq!(
        vm.execute(and_zero).unwrap(),
        0.0,
        "And returns 0 when any value is 0"
    );
    assert_eq!(
        vm.execute(or_first).unwrap(),
        5.0,
        "Or returns the first nonzero value"
    );
    assert_eq!(
        vm.execute(or_none).unwrap(),
        0.0,
        "Or returns 0 when all values are 0"
    );
    assert_eq!(vm.execute(not_zero).unwrap(), 1.0, "Not returns 1 for 0");
    assert_eq!(
        vm.execute(not_three).unwrap(),
        0.0,
        "Not returns 0 otherwise"
    );
}

#[test]
fn integer_rounding_matches_documented_definitions_for_negative_input() {
    // Trunc: integer part. Ceil: smallest integer >= value. Floor: biggest integer <= value.
    // The 1.1.5 compiler's constant folding uses Math.trunc, Math.ceil and Math.floor, which agree.
    let mut g = Graph::new();
    let x = g.val(-2.5);
    let trunc = g.call("Trunc", &[x]);
    let ceil = g.call("Ceil", &[x]);
    let floor = g.call("Floor", &[x]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(trunc).unwrap(), -2.0, "Trunc(-2.5)");
    assert_eq!(vm.execute(ceil).unwrap(), -2.0, "Ceil(-2.5)");
    assert_eq!(vm.execute(floor).unwrap(), -3.0, "Floor(-2.5)");
}

#[test]
fn clamp_lerp_and_remap_follow_documented_return_values() {
    // Clamp: a if x < a, b if x > b, else x (official). Lerp: s interpolated between x and y.
    // LerpClamped and RemapClamped: "clamped" (official, bounds unstated); the 1.1.5 compiler
    // folds them with s and the unlerp result clamped to [0, 1], which these values follow.
    let mut g = Graph::new();
    let lo = g.val(1.0);
    let hi = g.val(2.0);
    let x_low = g.val(0.0);
    let x_high = g.val(5.0);
    let x_mid = g.val(1.5);
    let clamp_low = g.call("Clamp", &[x_low, lo, hi]);
    let clamp_high = g.call("Clamp", &[x_high, lo, hi]);
    let clamp_mid = g.call("Clamp", &[x_mid, lo, hi]);

    let ax = g.val(2.0);
    let by = g.val(6.0);
    let half = g.val(0.5);
    let one = g.val(1.0);
    let zero = g.val(0.0);
    let over = g.val(3.0);
    let under = g.val(-1.0);
    let lerp_half = g.call("Lerp", &[ax, by, half]);
    let lerp_zero = g.call("Lerp", &[ax, by, zero]);
    let lerp_one = g.call("Lerp", &[ax, by, one]);
    let lerpc_over = g.call("LerpClamped", &[ax, by, over]);
    let lerpc_under = g.call("LerpClamped", &[ax, by, under]);

    let a0 = g.val(0.0);
    let b10 = g.val(10.0);
    let c0 = g.val(0.0);
    let d100 = g.val(100.0);
    let x5 = g.val(5.0);
    let x15 = g.val(15.0);
    let remap_mid = g.call("Remap", &[a0, b10, c0, d100, x5]);
    let remapc_over = g.call("RemapClamped", &[a0, b10, c0, d100, x15]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(
        vm.execute(clamp_low).unwrap(),
        1.0,
        "Clamp below a returns a"
    );
    assert_eq!(
        vm.execute(clamp_high).unwrap(),
        2.0,
        "Clamp above b returns b"
    );
    assert_eq!(
        vm.execute(clamp_mid).unwrap(),
        1.5,
        "Clamp inside returns x"
    );
    assert_eq!(vm.execute(lerp_half).unwrap(), 4.0, "Lerp at s = 0.5");
    assert_eq!(vm.execute(lerp_zero).unwrap(), 2.0, "Lerp at s = 0 gives x");
    assert_eq!(vm.execute(lerp_one).unwrap(), 6.0, "Lerp at s = 1 gives y");
    assert_eq!(
        vm.execute(lerpc_over).unwrap(),
        6.0,
        "LerpClamped above 1 gives y"
    );
    assert_eq!(
        vm.execute(lerpc_under).unwrap(),
        2.0,
        "LerpClamped below 0 gives x"
    );
    assert_eq!(
        vm.execute(remap_mid).unwrap(),
        50.0,
        "Remap maps 5 in [0,10] to [0,100]"
    );
    assert_eq!(
        vm.execute(remapc_over).unwrap(),
        100.0,
        "RemapClamped maps 15 to the top"
    );
}

#[test]
fn variadic_folds_and_two_argument_functions_follow_documented_order() {
    // Add, Multiply, Subtract, Divide, Power: "from first to last" (left fold, official).
    // Power(2, 3, 2) = (2^3)^2 = 64 under the left fold. The compiler folds Power as a left reduce.
    // Min and Max: ordinary finite operands only (NaN is not specified by the official pages).
    let mut g = Graph::new();
    let one = g.val(1.0);
    let two = g.val(2.0);
    let three = g.val(3.0);
    let four = g.val(4.0);
    let ten = g.val(10.0);
    let eight = g.val(8.0);
    let two_b = g.val(2.0);
    let neg_one = g.val(-1.0);
    let minus_three = g.val(-3.0);
    let add = g.call("Add", &[one, two, three]);
    let multiply = g.call("Multiply", &[two, three, four]);
    let subtract = g.call("Subtract", &[ten, three, two]);
    let divide = g.call("Divide", &[eight, two, two_b]);
    let power = g.call("Power", &[two, three, two_b]);
    let min = g.call("Min", &[three, neg_one]);
    let max = g.call("Max", &[three, neg_one]);
    let negate = g.call("Negate", &[four]);
    let abs = g.call("Abs", &[minus_three]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(add).unwrap(), 6.0, "Add(1,2,3)");
    assert_eq!(vm.execute(multiply).unwrap(), 24.0, "Multiply(2,3,4)");
    assert_eq!(
        vm.execute(subtract).unwrap(),
        5.0,
        "Subtract(10,3,2) from first to last"
    );
    assert_eq!(
        vm.execute(divide).unwrap(),
        2.0,
        "Divide(8,2,2) from first to last"
    );
    assert_eq!(
        vm.execute(power).unwrap(),
        64.0,
        "Power(2,3,2) = (2^3)^2 under the left fold"
    );
    assert_eq!(vm.execute(min).unwrap(), -1.0, "Min(3,-1)");
    assert_eq!(vm.execute(max).unwrap(), 3.0, "Max(3,-1)");
    assert_eq!(vm.execute(negate).unwrap(), -4.0, "Negate(4)");
    assert_eq!(vm.execute(abs).unwrap(), 3.0, "Abs(-3)");
}

#[test]
fn stack_pop_returns_the_last_pushed_value_and_get_missing_block_is_zero() {
    // Official: StackPush(value) pushes and returns the stack pointer; StackPop returns the value
    // popped. Get returns 0 if the block does not exist. Stack layout and pointer values are not
    // documented, so only the value relations are asserted.
    let mut g = Graph::new();
    let init = g.call("StackInit", &[]);
    let seven = g.val(7.0);
    let nine = g.val(9.0);
    let push7 = g.call("StackPush", &[seven]);
    let push9 = g.call("StackPush", &[nine]);
    let pop_a = g.call("StackPop", &[]);
    let pop_b = g.call("StackPop", &[]);
    let missing_block = g.val(9999.0);
    let zero_index = g.val(0.0);
    let get_missing = g.call("Get", &[missing_block, zero_index]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(init).unwrap(), 0.0, "StackInit returns 0");
    vm.execute(push7).unwrap();
    vm.execute(push9).unwrap();
    assert_eq!(
        vm.execute(pop_a).unwrap(),
        9.0,
        "StackPop returns the last pushed value"
    );
    assert_eq!(
        vm.execute(pop_b).unwrap(),
        7.0,
        "StackPop returns the next value"
    );
    assert_eq!(
        vm.execute(get_missing).unwrap(),
        0.0,
        "Get on a missing block returns 0"
    );
}

#[test]
fn stream_get_previous_key_follows_documented_return_rule() {
    // Official: "Previous key in stream if exists, key otherwise." Keys are 2, 5, 8.
    // Equal-key strictness is not documented and is not asserted.
    let mut g = Graph::new();
    let id = g.val(7.0);
    let k4 = g.val(4.0);
    let k9 = g.val(9.0);
    let k2 = g.val(2.0);
    let prev4 = g.call("StreamGetPreviousKey", &[id, k4]);
    let prev9 = g.call("StreamGetPreviousKey", &[id, k9]);
    let prev2 = g.call("StreamGetPreviousKey", &[id, k2]);

    let mut vm = RefVm::new(&g.nodes);
    vm.add_stream(7.0, vec![(2.0, 10.0), (5.0, 20.0), (8.0, 30.0)]);
    assert_eq!(vm.execute(prev4).unwrap(), 2.0, "previous key of 4 is 2");
    assert_eq!(vm.execute(prev9).unwrap(), 8.0, "previous key of 9 is 8");
    assert_eq!(
        vm.execute(prev2).unwrap(),
        2.0,
        "no previous key: the key itself"
    );
}

/// <https://wiki.sonolus.com/engine-specs/functions/stack-set> and `.../stack-set-frame`:
/// both return the assigned value (accessed 2026-12-27). Compatibility research agrees
/// for `StackSet` and records nothing contrary for `StackSetFrame`.
#[test]
fn stack_setters_return_the_assigned_value() {
    for name in ["StackSet", "StackSetFrame"] {
        let mut g = Graph::new();
        let offset = g.val(0.0);
        let value = g.val(7.0);
        let entry = g.call(name, &[offset, value]);
        let mut vm = RefVm::new(&g.nodes);
        assert_eq!(vm.execute(entry), Ok(7.0), "{name}");
    }
}

// ---------------- Phase 1 documentation review, final batch (2026-12-27) ----------------
//
// Expectations below come only from the official Sonolus engine-spec pages
// (<https://wiki.sonolus.com/engine-specs/functions/<slug>>, accessed 2026-12-27) and from
// mathematical identities at the stated arguments. Official pages carry no version statement,
// so 1.1.5 applicability is the repository target. Passing these tests is documentation-supported
// agreement, not independent verification.

/// Evaluates one call node with literal operands and returns the RefVm result.
fn doc_eval_call(func: &str, vals: &[f64]) -> Result<f64, String> {
    let mut g = Graph::new();
    let ids: Vec<usize> = vals.iter().map(|&v| g.val(v)).collect();
    let entry = g.call(func, &ids);
    let mut vm = RefVm::new(&g.nodes);
    vm.execute(entry)
}

#[test]
fn trig_and_angle_conversions_follow_documented_definitions() {
    // Official: "Sin of `value`.", "Cos of `value`.", and so on for Tan, Arcsin, Arccos, Arctan,
    // Sinh, Cosh and Tanh. Radian: "Convert value from degree to radian." Degree: "Convert value
    // from radian to degree." The pages do not state the angle unit of the trigonometric
    // functions. The radian convention is an inference from the Radian and Degree pages, not a
    // statement on the trigonometric pages.
    let pi = std::f64::consts::PI;
    let cases: &[(&str, f64, f64)] = &[
        ("Sin", 0.0, 0.0),
        ("Sin", pi / 2.0, 1.0),
        ("Cos", 0.0, 1.0),
        ("Cos", pi, -1.0),
        ("Tan", 0.0, 0.0),
        ("Arcsin", 1.0, pi / 2.0),
        ("Arccos", 1.0, 0.0),
        ("Arctan", 1.0, pi / 4.0),
        ("Sinh", 0.0, 0.0),
        ("Cosh", 0.0, 1.0),
        ("Tanh", 0.0, 0.0),
        ("Radian", 180.0, pi),
        ("Radian", 90.0, pi / 2.0),
        ("Degree", pi, 180.0),
        ("Degree", pi / 2.0, 90.0),
    ];
    for &(func, arg, expected) in cases {
        let got = doc_eval_call(func, &[arg]).unwrap();
        assert!(
            (got - expected).abs() < 1e-6,
            "{func}({arg}) = {got}, expected {expected}"
        );
    }
    assert_eq!(
        doc_eval_call("Sin", &[0.0, 1.0]),
        Ok(0.0),
        "a surplus operand does not change the result"
    );
    assert!(
        doc_eval_call("Radian", &[]).is_err(),
        "Radian needs its argument"
    );
}

#[test]
fn surplus_operands_are_not_run_except_by_debug_log() {
    // 1.1.5 compiles a fixed-count function with its own count, so a surplus
    // operand never runs. DebugLog is the exception: all its operands run.
    for (func, logs) in [("Abs", 1), ("DebugLog", 2)] {
        let mut g = Graph::new();
        let first = g.val(1.0);
        let inner = g.val(2.0);
        let surplus = g.call("DebugLog", &[inner]);
        let entry = g.call(func, &[first, surplus]);
        let mut vm = RefVm::new(&g.nodes);
        vm.debug_enabled = true;
        vm.execute(entry).unwrap();
        // DebugLog records its own value after its operands have run.
        let expected = if func == "DebugLog" { logs } else { 0 };
        assert_eq!(vm.effects.len(), expected, "{func}");
    }
}

#[test]
fn set_compound_variants_follow_documented_equivalences() {
    // Official (accessed 2026-12-27): Set(id, index, Op(Get(id, index), value)) for the direct form;
    // Set(id, x + y * s, Op(Get(id, x + y * s), value)) for the shifted form; and, for the
    // pointed form, Set(Get(id, index), Get(id, index + 1) + offset, Op(...)). Each form
    // returns its value. Subtract, Multiply, Divide, Mod, Rem and Power are covered here.
    // Expected values are ordinary arithmetic on the stated operands.
    let cases: &[(&str, f64, f64, f64)] = &[
        // (operation, starting value, right-hand value, expected result)
        ("Subtract", 10.0, 4.0, 6.0),
        ("Multiply", 10.0, 4.0, 40.0),
        ("Divide", 10.0, 4.0, 2.5),
        ("Mod", 10.0, 4.0, 2.0),
        ("Rem", 10.0, 4.0, 2.0),
        ("Power", 10.0, 2.0, 100.0),
    ];
    for &(op, start, rhs, expected) in cases {
        // Direct form: slot 3 of block TEMP.
        {
            let mut g = Graph::new();
            let blk = g.val(TEMP);
            let s3 = g.val(3.0);
            let v_start = g.val(start);
            let v_rhs = g.val(rhs);
            let seed = g.call("Set", &[blk, s3, v_start]);
            let op_node = g.call(&format!("Set{op}"), &[blk, s3, v_rhs]);
            let read = g.call("Get", &[blk, s3]);
            let mut vm = RefVm::new(&g.nodes);
            vm.execute(seed).unwrap();
            assert_eq!(
                vm.execute(op_node).unwrap(),
                expected,
                "Set{op} returns the assigned value"
            );
            assert_eq!(
                vm.execute(read).unwrap(),
                expected,
                "Set{op} stores Op(Get, value)"
            );
        }
        // Shifted form: index 1 + 2 * 3 = 7.
        {
            let mut g = Graph::new();
            let blk = g.val(TEMP);
            let s7 = g.val(7.0);
            let x = g.val(1.0);
            let y = g.val(2.0);
            let s = g.val(3.0);
            let v_start = g.val(start);
            let v_rhs = g.val(rhs);
            let seed = g.call("Set", &[blk, s7, v_start]);
            let op_node = g.call(&format!("Set{op}Shifted"), &[blk, x, y, s, v_rhs]);
            let read = g.call("Get", &[blk, s7]);
            let mut vm = RefVm::new(&g.nodes);
            vm.execute(seed).unwrap();
            assert_eq!(
                vm.execute(op_node).unwrap(),
                expected,
                "Set{op}Shifted returns the assigned value"
            );
            assert_eq!(
                vm.execute(read).unwrap(),
                expected,
                "Set{op}Shifted writes Op(Get(id, x + y*s), value)"
            );
        }
        // Pointed form: block 4000 from slot 5 of TEMP; index 3 (slot 6 of TEMP) + offset 6 = 9.
        {
            let mut g = Graph::new();
            let p_blk = g.val(TEMP);
            let p5 = g.val(5.0);
            let p6 = g.val(6.0);
            let target = g.val(4000.0);
            let three = g.val(3.0);
            let nine = g.val(9.0);
            let offset = g.val(6.0);
            let v_start = g.val(start);
            let v_rhs = g.val(rhs);
            let ptr_block = g.call("Set", &[p_blk, p5, target]);
            let ptr_index = g.call("Set", &[p_blk, p6, three]);
            let seed = g.call("Set", &[target, nine, v_start]);
            let op_node = g.call(&format!("Set{op}Pointed"), &[p_blk, p5, offset, v_rhs]);
            let read = g.call("Get", &[target, nine]);
            let mut vm = RefVm::new(&g.nodes);
            vm.execute(ptr_block).unwrap();
            vm.execute(ptr_index).unwrap();
            vm.execute(seed).unwrap();
            assert_eq!(
                vm.execute(op_node).unwrap(),
                expected,
                "Set{op}Pointed returns the assigned value"
            );
            assert_eq!(
                vm.execute(read).unwrap(),
                expected,
                "Set{op}Pointed writes Op(Get(target, index + offset), value)"
            );
        }
    }
}

#[test]
fn draw_and_curved_draw_arity_follows_documented_parameter_lists() {
    // Official (accessed 2026-12-27): Draw takes id, x1..y4, z1, a, and optional z2, z3, z4 and
    // returns 0. DrawCurvedB, L, R and T take 14 required operands and 3 optional ones.
    // DrawCurvedBT and LR take 16 required and 3 optional. Curve geometry is not evaluated by
    // the reference, so only arity and the returned value are asserted here.
    let eleven: [f64; 11] = [1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0];
    let mut fourteen = eleven.to_vec();
    fourteen.extend_from_slice(&[2.0, 3.0, 4.0]);
    assert_eq!(doc_eval_call("Draw", &eleven).unwrap(), 0.0);
    assert_eq!(doc_eval_call("Draw", &fourteen).unwrap(), 0.0);
    assert!(
        doc_eval_call("Draw", &eleven[..10]).is_err(),
        "Draw needs its 11 required operands"
    );

    // 14 required: id, 8 corners, z1, a, n, p, q.
    let b14: Vec<f64> = vec![
        1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 4.0, 0.5, 0.5,
    ];
    let mut b17 = b14.clone();
    b17.extend_from_slice(&[2.0, 3.0, 4.0]);
    for func in ["DrawCurvedB", "DrawCurvedL", "DrawCurvedR", "DrawCurvedT"] {
        assert_eq!(
            doc_eval_call(func, &b14).unwrap(),
            0.0,
            "{func} 14 operands"
        );
        assert_eq!(
            doc_eval_call(func, &b17).unwrap(),
            0.0,
            "{func} 17 operands"
        );
        assert!(
            doc_eval_call(func, &b14[..13]).is_err(),
            "{func} needs its 14 required operands"
        );
    }

    // 16 required: the 14 above with a second p/q pair.
    let mut b16 = b14.clone();
    b16.extend_from_slice(&[0.25, 0.75]);
    let mut b19 = b16.clone();
    b19.extend_from_slice(&[2.0, 3.0, 4.0]);
    for func in ["DrawCurvedBT", "DrawCurvedLR"] {
        assert_eq!(
            doc_eval_call(func, &b16).unwrap(),
            0.0,
            "{func} 16 operands"
        );
        assert_eq!(
            doc_eval_call(func, &b19).unwrap(),
            0.0,
            "{func} 19 operands"
        );
        assert!(
            doc_eval_call(func, &b16[..15]).is_err(),
            "{func} needs its 16 required operands"
        );
    }
}

#[test]
fn effect_and_query_calls_return_documented_values_and_arity() {
    // Official (accessed 2026-12-27): Play, PlayScheduled, StopLooped, StopLoopedScheduled,
    // MoveParticleEffect, DestroyParticleEffect, DebugLog, DebugPause, StreamSet, ExportValue and
    // Spawn each return 0. HasSkinSprite, HasEffectClip and HasParticleEffect return 1 when the
    // resource is available and 0 otherwise. The reference holds no resources by default, so
    // those return 0 here.
    let cases: Vec<(&str, Vec<f64>)> = vec![
        ("Play", vec![3.0, 0.5]),
        ("PlayScheduled", vec![3.0, 10.0, 0.5]),
        ("StopLooped", vec![1.0]),
        ("StopLoopedScheduled", vec![1.0, 10.0]),
        (
            "MoveParticleEffect",
            vec![1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0],
        ),
        ("DestroyParticleEffect", vec![1.0]),
        ("DebugLog", vec![7.0]),
        ("DebugPause", vec![]),
        ("StreamSet", vec![1.0, 2.0, 3.0]),
        ("ExportValue", vec![0.0, 5.0]),
        ("Spawn", vec![1.0, 2.0, 3.0]),
        ("HasSkinSprite", vec![1.0]),
        ("HasEffectClip", vec![1.0]),
        ("HasParticleEffect", vec![1.0]),
    ];
    for (func, vals) in &cases {
        assert_eq!(
            doc_eval_call(func, vals).unwrap(),
            0.0,
            "{func} returns 0 (or 0 for an unavailable resource)"
        );
    }
    let short: Vec<(&str, Vec<f64>)> = vec![
        ("Play", vec![1.0]),
        ("PlayScheduled", vec![1.0, 2.0]),
        ("StopLooped", vec![]),
        ("MoveParticleEffect", vec![1.0; 8]),
        ("DestroyParticleEffect", vec![]),
        ("DebugLog", vec![]),
        ("HasSkinSprite", vec![]),
    ];
    for (func, vals) in &short {
        assert!(
            doc_eval_call(func, vals).is_err(),
            "{func} rejects {} operands",
            vals.len()
        );
    }
}

#[test]
fn looped_and_particle_instance_identifiers() {
    // Sonolus 1.1.5 Watch (compatibility research): PlayLooped starts nothing and yields 0.
    // A scheduled loop or particle of a loaded resource yields 1 plus a random fraction, so
    // successive calls differ.
    let mut g = Graph::new();
    let a3 = g.val(3.0);
    let looped = g.call("PlayLooped", &[a3]);
    let t10 = g.val(10.0);
    let scheduled = g.call("PlayLoopedScheduled", &[a3, t10]);
    let sp_vals: [f64; 11] = [5.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0];
    let sp_ids: Vec<usize> = sp_vals.iter().map(|&v| g.val(v)).collect();
    let particle = g.call("SpawnParticleEffect", &sp_ids);
    let mut vm = RefVm::new(&g.nodes);
    vm.effect_clips.insert(3);
    vm.particle_effects.insert(5);
    assert_eq!(vm.execute(looped), Ok(0.0));
    let ids: Vec<f64> = [scheduled, scheduled, particle, particle]
        .into_iter()
        .map(|entry| vm.execute(entry).unwrap())
        .collect();
    for (index, id) in ids.iter().enumerate() {
        assert!((1.0..=2.0).contains(id), "instance id {id}");
        assert!(
            !ids[..index].contains(id),
            "instance ids {ids:?} must differ"
        );
    }
}
