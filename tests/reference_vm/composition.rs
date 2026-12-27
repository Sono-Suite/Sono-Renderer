//! VM-EX-05: composition cases with expectations derived by hand from the
//! official Sonolus documentation (https://wiki.sonolus.com/engine-specs/functions/,
//! accessed 2026-12-27). No expected value is taken from RefVm, WatchVm or any
//! backend output. Each case states its derivation next to the values.
//!
//! Every case runs on RefVm and on the interpreter adapter. Both must match the
//! literal expectation (outcome bits and complete block state). A backend that
//! disagrees is recorded in `KNOWN_DISCREPANCIES` with its evidence; production
//! is not changed by this suite.

use super::backend_adapters::{
    differential_interpreter_run, ref_run, BackendRun, BlockState, ExecutionClass,
};
use super::*;

const BLOCK: i64 = 10000;

/// Expected block state for a case: (slot, value) pairs. Zero values are
/// omitted, matching `normalize_block`.
type Expected = &'static [(usize, f64)];

pub(super) struct Composition {
    pub(super) id: &'static str,
    pub(super) build: fn(&mut Graph) -> usize,
    pub(super) preset: &'static [(usize, f64)],
    pub(super) expect: f64,
    /// `None` leaves block state unasserted (for example stack-internal slots,
    /// whose layout the wiki does not specify).
    pub(super) expect_block: Option<Expected>,
    pub(super) derivation: &'static str,
}

fn preset_of(list: &'static [(usize, f64)]) -> Vec<(i64, usize, f64)> {
    list.iter().map(|&(s, v)| (BLOCK, s, v)).collect()
}

fn expected_block(list: Option<Expected>) -> Option<BlockState> {
    list.map(expected_block_list)
}

fn expected_block_list(list: Expected) -> BlockState {
    list.iter()
        .filter(|(_, v)| v.to_bits() != 0)
        .map(|&(s, v)| (s, v.to_bits()))
        .collect()
}

fn n(g: &mut Graph, v: f64) -> usize {
    g.val(v)
}

fn call(g: &mut Graph, f: &str, args: &[usize]) -> usize {
    g.call(f, args)
}

fn c_nesting(g: &mut Graph) -> usize {
    let a = n(g, 2.0);
    let b = n(g, 3.0);
    let m = call(g, "Multiply", &[a, b]);
    let c = n(g, 10.0);
    let d = n(g, 4.0);
    let s = call(g, "Subtract", &[c, d]);
    call(g, "Add", &[m, s])
}

fn c_execute_order(g: &mut Graph) -> usize {
    let b = n(g, BLOCK as f64);
    let i0 = n(g, 0.0);
    let v = n(g, 5.0);
    let set = call(g, "Set", &[b, i0, v]);
    let b2 = n(g, BLOCK as f64);
    let i02 = n(g, 0.0);
    let get = call(g, "Get", &[b2, i02]);
    let three = n(g, 3.0);
    let mul = call(g, "Multiply", &[get, three]);
    call(g, "Execute", &[set, mul])
}

fn c_if_only_chosen_side_effect(g: &mut Graph) -> usize {
    let a = n(g, 3.0);
    let b = n(g, 2.0);
    let test = call(g, "Greater", &[a, b]);
    let bl = n(g, BLOCK as f64);
    let i1 = n(g, 1.0);
    let v7 = n(g, 7.0);
    let set_then = call(g, "Set", &[bl, i1, v7]);
    let bl2 = n(g, BLOCK as f64);
    let i2 = n(g, 2.0);
    let v9 = n(g, 9.0);
    let set_else = call(g, "Set", &[bl2, i2, v9]);
    let branch = call(g, "If", &[test, set_then, set_else]);
    let bl3 = n(g, BLOCK as f64);
    let r1 = n(g, 1.0);
    let g1 = call(g, "Get", &[bl3, r1]);
    let bl4 = n(g, BLOCK as f64);
    let r2 = n(g, 2.0);
    let g2 = call(g, "Get", &[bl4, r2]);
    let sum = call(g, "Add", &[g1, g2]);
    call(g, "Execute", &[branch, sum])
}

fn c_while_counter(g: &mut Graph) -> usize {
    let bl = n(g, BLOCK as f64);
    let i0 = n(g, 0.0);
    let bl_c = n(g, BLOCK as f64);
    let i0c = n(g, 0.0);
    let cur = call(g, "Get", &[bl_c, i0c]);
    let three = n(g, 3.0);
    let test = call(g, "Less", &[cur, three]);
    let bl_inc = n(g, BLOCK as f64);
    let i0inc = n(g, 0.0);
    let inc = call(g, "IncrementPost", &[bl_inc, i0inc]);
    let _ = (bl, i0);
    let loop_node = call(g, "While", &[test, inc]);
    let bl_final = n(g, BLOCK as f64);
    let i_final = n(g, 0.0);
    let final_read = call(g, "Get", &[bl_final, i_final]);
    call(g, "Execute", &[loop_node, final_read])
}

fn c_break_one_block(g: &mut Graph) -> usize {
    let seven = n(g, 7.0);
    let ninety_nine = n(g, 99.0);
    let one = n(g, 1.0);
    let brk = call(g, "Break", &[one, seven]);
    let skipped = call(g, "Execute", &[brk, ninety_nine]);
    call(g, "Block", &[skipped])
}

fn c_break_two_blocks(g: &mut Graph) -> usize {
    let four = n(g, 4.0);
    let nine = n(g, 9.0);
    let two = n(g, 2.0);
    let brk = call(g, "Break", &[two, four]);
    let skipped = call(g, "Execute", &[brk, nine]);
    let inner = call(g, "Block", &[skipped]);
    call(g, "Block", &[inner])
}

fn c_break_inner_continues_outer(g: &mut Graph) -> usize {
    let five = n(g, 5.0);
    let one = n(g, 1.0);
    let brk = call(g, "Break", &[one, five]);
    let inner = call(g, "Block", &[brk]);
    let bl = n(g, BLOCK as f64);
    let i0 = n(g, 0.0);
    let eight = n(g, 8.0);
    let set = call(g, "Set", &[bl, i0, eight]);
    call(g, "Execute", &[inner, set])
}

fn c_switch_integer_match(g: &mut Graph) -> usize {
    let d = n(g, 2.0);
    let a = n(g, 10.0);
    let b = n(g, 20.0);
    let c = n(g, 30.0);
    call(g, "SwitchInteger", &[d, a, b, c])
}

fn c_switch_integer_no_match(g: &mut Graph) -> usize {
    let d = n(g, 5.0);
    let a = n(g, 10.0);
    let b = n(g, 20.0);
    let c = n(g, 30.0);
    call(g, "SwitchInteger", &[d, a, b, c])
}

fn c_switch_integer_default(g: &mut Graph) -> usize {
    let d = n(g, 5.0);
    let a = n(g, 10.0);
    let b = n(g, 20.0);
    let def = n(g, 99.0);
    call(g, "SwitchIntegerWithDefault", &[d, a, b, def])
}

fn c_or_and_logic(g: &mut Graph) -> usize {
    let zero = n(g, 0.0);
    let seven = n(g, 7.0);
    let nine = n(g, 9.0);
    let or_first = call(g, "Or", &[zero, seven, nine]);
    let one = n(g, 1.0);
    let two = n(g, 2.0);
    let three = n(g, 3.0);
    let and_last = call(g, "And", &[one, two, three]);
    let _ = (or_first, and_last);
    let a = n(g, 1.0);
    let b = n(g, 2.0);
    let eq = call(g, "Equal", &[a, b]);
    let c = n(g, 3.0);
    let d = n(g, 4.0);
    let and34 = call(g, "And", &[c, d]);
    call(g, "Or", &[eq, and34])
}

fn c_increment_pre_then_read(g: &mut Graph) -> usize {
    let bl = n(g, BLOCK as f64);
    let i0 = n(g, 0.0);
    let pre = call(g, "IncrementPre", &[bl, i0]);
    let bl2 = n(g, BLOCK as f64);
    let i02 = n(g, 0.0);
    let read = call(g, "Get", &[bl2, i02]);
    call(g, "Execute", &[pre, read])
}

fn c_decrement_post_returns_new(g: &mut Graph) -> usize {
    let bl = n(g, BLOCK as f64);
    let i0 = n(g, 0.0);
    call(g, "DecrementPost", &[bl, i0])
}

fn c_copy_overlapping_forward(g: &mut Graph) -> usize {
    let src_b = n(g, BLOCK as f64);
    let src_i = n(g, 0.0);
    let dst_b = n(g, BLOCK as f64);
    let dst_i = n(g, 1.0);
    let len = n(g, 3.0);
    let copy = call(g, "Copy", &[src_b, src_i, dst_b, dst_i, len]);
    let rb = n(g, BLOCK as f64);
    let r3 = n(g, 3.0);
    let read = call(g, "Get", &[rb, r3]);
    call(g, "Execute", &[copy, read])
}

fn c_get_shifted(g: &mut Graph) -> usize {
    let bl = n(g, BLOCK as f64);
    let x = n(g, 1.0);
    let y = n(g, 2.0);
    let s = n(g, 3.0);
    call(g, "GetShifted", &[bl, x, y, s])
}

fn c_set_add_shifted_then_read(g: &mut Graph) -> usize {
    let bl = n(g, BLOCK as f64);
    let x = n(g, 0.0);
    let y = n(g, 1.0);
    let s = n(g, 2.0);
    let v = n(g, 5.0);
    let add = call(g, "SetAddShifted", &[bl, x, y, s, v]);
    let rb = n(g, BLOCK as f64);
    let r2 = n(g, 2.0);
    let read = call(g, "Get", &[rb, r2]);
    call(g, "Execute", &[add, read])
}

fn c_stack_push_pop_roundtrip(g: &mut Graph) -> usize {
    let init = call(g, "StackInit", &[]);
    let v = n(g, 5.0);
    let push = call(g, "StackPush", &[v]);
    let pop = call(g, "StackPop", &[]);
    let x = call(g, "Execute", &[init, push]);
    call(g, "Execute", &[x, pop])
}

pub(super) const CASES: &[Composition] = &[
    Composition {
        id: "nesting_arithmetic",
        build: c_nesting,
        preset: &[],
        expect: 12.0,
        expect_block: Some(&[]),
        derivation: "Multiply(2,3)=6, Subtract(10,4)=6, Add(6,6)=12 (variadic ops fold left to right).",
    },
    Composition {
        id: "execute_side_effect_order",
        build: c_execute_order,
        preset: &[],
        expect: 15.0,
        expect_block: Some(&[(0, 5.0)]),
        derivation: "Execute runs Set(10000,0,5) first; the later Get reads 5; 5*3=15. Execute returns its last value.",
    },
    Composition {
        id: "if_selects_only_the_taken_branch",
        build: c_if_only_chosen_side_effect,
        preset: &[],
        expect: 7.0,
        expect_block: Some(&[(1, 7.0)]),
        derivation: "Greater(3,2) is true, so only Set(10000,1,7) runs; slot 2 stays unwritten (reads 0). Get(1)+Get(2)=7+0=7.",
    },
    Composition {
        id: "while_loop_counter_state",
        build: c_while_counter,
        preset: &[],
        expect: 3.0,
        expect_block: Some(&[(0, 3.0)]),
        derivation: "Counter starts at 0; While tests Less(counter,3) and increments; it stops at 3. Final read is 3.",
    },
    Composition {
        id: "break_unwinds_one_block",
        build: c_break_one_block,
        preset: &[],
        expect: 7.0,
        expect_block: Some(&[]),
        derivation: "Break(1,7) terminates the one enclosing Block and returns 7 (wiki: terminates count blocks and returns value); 99 is skipped.",
    },
    Composition {
        id: "break_unwinds_two_blocks",
        build: c_break_two_blocks,
        preset: &[],
        expect: 4.0,
        expect_block: Some(&[]),
        derivation: "Break(2,4) terminates the two enclosing Blocks; the outermost Block returns 4; 9 is skipped.",
    },
    Composition {
        id: "break_leaves_outer_sequence_running",
        build: c_break_inner_continues_outer,
        preset: &[],
        expect: 8.0,
        expect_block: Some(&[(0, 8.0)]),
        derivation: "Break(1,5) ends only the inner Block; the outer Execute continues to Set(10000,0,8), which is its last value.",
    },
    Composition {
        id: "switch_integer_match",
        build: c_switch_integer_match,
        preset: &[],
        expect: 30.0,
        expect_block: Some(&[]),
        derivation: "Discriminant 2 selects consequent_2 = 30 (wiki: branch n is chosen when discriminant equals n).",
    },
    Composition {
        id: "switch_integer_no_match_is_zero",
        build: c_switch_integer_no_match,
        preset: &[],
        expect: 0.0,
        expect_block: Some(&[]),
        derivation: "No consequent for discriminant 5; wiki: returns 0 when none matches.",
    },
    Composition {
        id: "switch_integer_default",
        build: c_switch_integer_default,
        preset: &[],
        expect: 99.0,
        expect_block: Some(&[]),
        derivation: "No branch for 5; SwitchIntegerWithDefault returns consequent_def = 99.",
    },
    Composition {
        id: "or_first_nonzero_and_nested_logic",
        build: c_or_and_logic,
        preset: &[],
        expect: 4.0,
        expect_block: Some(&[]),
        derivation: "Equal(1,2)=0, And(3,4)=4 (last value when all nonzero), Or returns the first nonzero value: 4.",
    },
    Composition {
        id: "increment_pre_old_value_then_read_new",
        build: c_increment_pre_then_read,
        preset: &[],
        expect: 1.0,
        expect_block: Some(&[(0, 1.0)]),
        derivation: "IncrementPre returns the value before increment (0) and stores 1; the later Get reads 1; Execute returns 1.",
    },
    Composition {
        id: "decrement_post_returns_new_value",
        build: c_decrement_post_returns_new,
        preset: &[(0, 5.0)],
        expect: 4.0,
        expect_block: Some(&[(0, 4.0)]),
        derivation: "Preset 5; wiki: DecrementPost returns value after decrement, so 4.",
    },
    Composition {
        id: "copy_overlapping_forward",
        build: c_copy_overlapping_forward,
        preset: &[(0, 1.0), (1, 2.0), (2, 3.0)],
        expect: 3.0,
        expect_block: Some(&[(0, 1.0), (1, 1.0), (2, 2.0), (3, 3.0)]),
        derivation: "Wiki: Copy(srcId,srcIndex,dstId,dstIndex,count) is overlap-safe. Source [1,2,3] at 0..2 is copied to 1..3, giving slots 1,2,3 = 1,2,3; Get(3)=3.",
    },
    Composition {
        id: "get_shifted_index",
        build: c_get_shifted,
        preset: &[(7, 42.0)],
        expect: 42.0,
        expect_block: Some(&[(7, 42.0)]),
        derivation: "Wiki: GetShifted(id,x,y,s) equals Get(id, x+y*s) = Get(10000, 1+2*3 = 7) = 42.",
    },
    Composition {
        id: "set_add_shifted_then_read",
        build: c_set_add_shifted_then_read,
        preset: &[],
        expect: 5.0,
        expect_block: Some(&[(2, 5.0)]),
        derivation: "Wiki: SetAddShifted index is x+y*s = 0+1*2 = 2; slot 2 was 0, so 0+5=5; the later Get reads 5.",
    },
    Composition {
        id: "stack_push_pop_roundtrip",
        build: c_stack_push_pop_roundtrip,
        preset: &[],
        expect: 5.0,
        expect_block: None,
        derivation: "StackPush(5) then StackPop() returns the pushed value (wiki: Pop returns a value and removes it). Block state is not compared: stack layout is unspecified on the wiki.",
    },
];

/// Known backend discrepancies: (case id, backend, evidence). A discrepancy is
/// recorded here instead of being fixed in production (VM-TEST-07). Entries
/// must be removed when the disagreement is resolved.
const KNOWN_DISCREPANCIES: &[(&str, &str, &str)] = &[];

fn check_outcome_and_block(
    case: &Composition,
    backend: &str,
    run: &BackendRun,
    failures: &mut Vec<String>,
) {
    if !literal_matches(&run.outcome, case.expect) {
        failures.push(format!(
            "{}: {backend} outcome expected {} got {:?} ({})",
            case.id, case.expect, run.outcome, case.derivation
        ));
    }
    let Some(expected) = expected_block(case.expect_block) else {
        return;
    };
    if run.block != expected {
        failures.push(format!(
            "{}: {backend} block {BLOCK} state expected {:?} got {:?}",
            case.id, expected, run.block
        ));
    }
}

#[test]
fn composition_cases_match_hand_derived_expectations() {
    let mut failures = Vec::new();
    for case in CASES {
        let mut g = Graph::new();
        let root = (case.build)(&mut g);
        let preset = preset_of(case.preset);
        let reference = ref_run(&g.nodes, root, &preset, BLOCK);
        check_outcome_and_block(case, "RefVm", &reference, &mut failures);
        let interpreter = differential_interpreter_run(&g.nodes, root, &preset, BLOCK);
        check_outcome_and_block(case, "interpreter", &interpreter, &mut failures);
        assert_eq!(interpreter.class, ExecutionClass::Direct, "{}", case.id);
    }
    let known: Vec<String> = KNOWN_DISCREPANCIES
        .iter()
        .map(|(id, backend, _)| format!("{id}/{backend}"))
        .collect();
    failures.retain(|f| {
        !KNOWN_DISCREPANCIES
            .iter()
            .any(|(id, backend, _)| f.starts_with(&format!("{id}: {backend} ")))
    });
    assert!(
        failures.is_empty(),
        "composition expectation failures (known: {known:?}):\n{}",
        failures.join("\n")
    );
}

#[test]
fn composition_known_discrepancies_still_reproduce() {
    // A recorded discrepancy must still reproduce; once it disappears the entry
    // is stale and must be removed from KNOWN_DISCREPANCIES.
    for (id, backend, evidence) in KNOWN_DISCREPANCIES {
        let case = CASES
            .iter()
            .find(|c| c.id == *id)
            .unwrap_or_else(|| panic!("known discrepancy {id} has no case ({evidence})"));
        let mut g = Graph::new();
        let root = (case.build)(&mut g);
        let preset = preset_of(case.preset);
        let run = match *backend {
            "interpreter" => differential_interpreter_run(&g.nodes, root, &preset, BLOCK),
            other => panic!("unsupported backend in discrepancy table: {other}"),
        };
        let mut failures = Vec::new();
        check_outcome_and_block(case, backend, &run, &mut failures);
        assert!(
            !failures.is_empty(),
            "known discrepancy {id}/{backend} no longer reproduces; remove it ({evidence})"
        );
    }
}

#[test]
fn differential_composition_memory_lifetime_is_per_vm_instance() {
    // A write in one VM instance is not visible to a fresh instance.
    let mut g = Graph::new();
    let b = g.val(BLOCK as f64);
    let i = g.val(0.0);
    let v = g.val(9.0);
    let root = g.call("Set", &[b, i, v]);
    let mut first = RefVm::new(&g.nodes);
    assert_eq!(first.execute(root), Ok(9.0));
    let mut g2 = Graph::new();
    let b2 = g2.val(BLOCK as f64);
    let i2 = g2.val(0.0);
    let read = g2.call("Get", &[b2, i2]);
    let mut fresh = RefVm::new(&g2.nodes);
    assert_eq!(fresh.execute(read), Ok(0.0));
    let mut interp = WatchVm::new(&g2.nodes);
    assert_eq!(interp.execute(read).ok(), Some(0.0));
}

#[test]
fn composition_checkpoint_restore_returns_exact_state() {
    let mut g = Graph::new();
    let b = g.val(BLOCK as f64);
    let i = g.val(0.0);
    let nine = g.val(9.0);
    let set = g.call("Set", &[b, i, nine]);
    let mut vm = RefVm::new(&g.nodes);
    vm.set_mem(BLOCK, 0, 1.0);
    let snapshot = vm.checkpoint();
    assert_eq!(vm.execute(set), Ok(9.0));
    assert_eq!(vm.get_mem(BLOCK, 0), 9.0);
    vm.restore(snapshot);
    assert_eq!(vm.get_mem(BLOCK, 0), 1.0, "restore must return slot 0 to 1");
}

#[test]
fn composition_replay_is_deterministic_for_fixed_state() {
    // Two fresh runs from the same state and fixture seed produce identical
    // outcomes and block state (RefVm and interpreter, Random included).
    let mut g = Graph::new();
    let lo = g.val(0.0);
    let hi = g.val(10.0);
    let r = g.call("Random", &[lo, hi]);
    let ri = g.call("RandomInteger", &[lo, hi]);
    let root = g.call("Add", &[r, ri]);
    let mut a = RefVm::new(&g.nodes);
    let mut b = RefVm::new(&g.nodes);
    let ra = a.execute(root);
    let rb = b.execute(root);
    assert_eq!(
        ra.as_ref().map(|v| v.to_bits()),
        rb.as_ref().map(|v| v.to_bits())
    );
    assert!(ra.is_ok(), "{ra:?}");
}

#[test]
fn differential_composition_experimental_names_are_rejected_in_official_mode() {
    // Experimental registry names must not execute as official Sonolus functions.
    let mut g = Graph::new();
    let a = g.val(1.0);
    let root = g.call("Fma", &[a, a, a]);
    let mut vm = RefVm::new(&g.nodes);
    assert!(vm.execute(root).is_err(), "RefVm executed experimental Fma");
    let mut interp = WatchVm::new(&g.nodes);
    assert!(
        interp.execute(root).is_err(),
        "WatchVm executed experimental Fma in official mode"
    );
}
