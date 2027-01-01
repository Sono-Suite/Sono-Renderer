//! Official-spec expected-value unit tests (section 1 of the Testing VM tests), independent of `WatchVm`.

use super::*;

// =========================================================================
// 1. Official-spec expected-value unit tests (independent of WatchVm)
// =========================================================================

#[test]
fn ref_vm_special_float_and_signed_zero_semantics() {
    let mut g = Graph::new();
    let block = g.val(10000.0);
    let unused = g.val(900.0);
    let empty = g.call("Get", &[block, unused]);
    let neg_zero = g.call("Negate", &[empty]);
    let pos_zero = g.val(0.0);
    let one = g.val(1.0);
    let neg_one = g.val(-1.0);

    // Single-arg Add preserves -0.0.
    let add_nz = g.call("Add", &[neg_zero]);
    // Division by zero follows IEEE-754.
    let div_pos = g.call("Divide", &[one, pos_zero]);
    let div_neg = g.call("Divide", &[neg_one, pos_zero]);
    let div_nan = g.call("Divide", &[pos_zero, pos_zero]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(add_nz).unwrap().to_bits(), (-0.0_f64).to_bits());
    assert_eq!(vm.execute(div_pos).unwrap(), f64::INFINITY);
    assert_eq!(vm.execute(div_neg).unwrap(), f64::NEG_INFINITY);
    assert!(vm.execute(div_nan).unwrap().is_nan());
}

#[test]
fn ref_vm_mod_vs_rem_negative_operands() {
    let mut g = Graph::new();
    let n7 = g.val(-7.0);
    let p3 = g.val(3.0);
    let p7 = g.val(7.0);
    let n3 = g.val(-3.0);
    let mod_np = g.call("Mod", &[n7, p3]);
    let mod_pn = g.call("Mod", &[p7, n3]);
    let mod_nn = g.call("Mod", &[n7, n3]);
    let rem_np = g.call("Rem", &[n7, p3]);
    let rem_pn = g.call("Rem", &[p7, n3]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(mod_np).unwrap(), 2.0);
    assert_eq!(vm.execute(mod_pn).unwrap(), -2.0);
    assert_eq!(vm.execute(mod_nn).unwrap(), -1.0);
    assert_eq!(vm.execute(rem_np).unwrap(), -1.0);
    assert_eq!(vm.execute(rem_pn).unwrap(), 1.0);
}

#[test]
fn ref_vm_set_returns_assigned_value_and_inc_pre_post_semantics() {
    let mut g = Graph::new();
    let blk = g.val(4000.0);
    let slot = g.val(3.0);
    let ten = g.val(10.0);
    let set_n = g.call("Set", &[blk, slot, ten]);
    let inc_pre = g.call("IncrementPre", &[blk, slot]);
    let inc_post = g.call("IncrementPost", &[blk, slot]);
    let dec_pre = g.call("DecrementPre", &[blk, slot]);
    let dec_post = g.call("DecrementPost", &[blk, slot]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(set_n).unwrap(), 10.0);
    assert_eq!(vm.execute(inc_pre).unwrap(), 10.0); // Pre returns old
    assert_eq!(vm.memory.get(&(4000, 3)).copied(), Some(11.0));
    assert_eq!(vm.execute(inc_post).unwrap(), 12.0); // Post returns new
    assert_eq!(vm.execute(dec_pre).unwrap(), 12.0); // Pre returns old
    assert_eq!(vm.execute(dec_post).unwrap(), 10.0); // Post returns new
}

#[test]
fn ref_vm_and_or_short_circuit_skips_side_effects() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let zero = g.val(0.0);
    let five = g.val(5.0);
    let write_side_effect = g.call("Set", &[blk, s0, five]);
    let and_short = g.call("And", &[zero, write_side_effect]);
    let or_short = g.call("Or", &[five, write_side_effect]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(and_short).unwrap(), 0.0);
    assert_eq!(vm.memory.get(&(10000, 0)), None);
    assert_eq!(vm.execute(or_short).unwrap(), 5.0);
    assert_eq!(vm.memory.get(&(10000, 0)), None);
}

#[test]
fn ref_vm_while_dowhile_nested_block_break_and_switch() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let five = g.val(5.0);
    let one = g.val(1.0);
    let two = g.val(2.0);
    let ninety_nine = g.val(99.0);
    let get_s0 = g.call("Get", &[blk, s0]);
    let cond = g.call("Less", &[get_s0, five]);
    let body = g.call("IncrementPost", &[blk, s0]);
    let while_n = g.call("While", &[cond, body]);

    // DoWhile runs body at least once even when test is false (0.0).
    let zero = g.val(0.0);
    let s1 = g.val(1.0);
    let dw_body = g.call("IncrementPost", &[blk, s1]);
    let dw = g.call("DoWhile", &[dw_body, zero]);

    // Nested Block + Break(2, 99.0) exits both blocks.
    let brk = g.call("Break", &[two, ninety_nine]);
    let inner_exec = g.call("Execute", &[brk, one]);
    let inner_blk = g.call("Block", &[inner_exec]);
    let outer_exec = g.call("Execute", &[inner_blk, two]);
    let outer_blk = g.call("Block", &[outer_exec]);

    // Switch*
    let v10 = g.val(10.0);
    let v20 = g.val(20.0);
    let sw = g.call("Switch", &[one, zero, v10, one, v20]);
    let sw_def = g.call(
        "SwitchWithDefault",
        &[five, zero, v10, one, v20, ninety_nine],
    );
    let sw_int = g.call("SwitchInteger", &[one, v10, v20]);
    let sw_int_def = g.call("SwitchIntegerWithDefault", &[five, v10, v20, ninety_nine]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(while_n).unwrap(), 0.0);
    assert_eq!(vm.memory.get(&(10000, 0)), Some(&5.0));
    assert_eq!(vm.execute(dw).unwrap(), 0.0);
    assert_eq!(vm.memory.get(&(10000, 1)), Some(&1.0));
    assert_eq!(vm.execute(outer_blk).unwrap(), 99.0);
    assert_eq!(vm.execute(sw).unwrap(), 20.0);
    assert_eq!(vm.execute(sw_def).unwrap(), 99.0);
    assert_eq!(vm.execute(sw_int).unwrap(), 20.0);
    assert_eq!(vm.execute(sw_int_def).unwrap(), 99.0);
}

#[test]
fn ref_vm_eval_limit_exhaustion_and_unsupported_op_error() {
    let mut g = Graph::new();
    let one = g.val(1.0);
    let inf_loop = g.call("While", &[one, one]);
    let mut vm = RefVm::new(&g.nodes).with_max_evaluations(25);
    let err = vm.execute(inf_loop).unwrap_err();
    assert!(err.contains("evaluation limit"), "unexpected error: {err}");

    let mut g2 = Graph::new();
    let bogus = g2.call("TotallyFakeOpcode", &[one]);
    let mut vm2 = RefVm::new(&g2.nodes);
    let err2 = vm2.execute(bogus).unwrap_err();
    assert!(
        err2.contains("unsupported opcode"),
        "unexpected error: {err2}"
    );
}
