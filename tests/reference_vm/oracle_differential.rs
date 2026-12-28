//! Production consistency tests (section 2): `RefVm` against `renderer::runtime::WatchVm`. Agreement
//! is not independent evidence; see docs/REFERENCE_VM.md.

use super::*;

// =========================================================================
// 2. Production consistency tests: RefVm vs public renderer::runtime::WatchVm
// (agreement is not independent evidence; see docs/REFERENCE_VM.md)
// =========================================================================

#[test]
fn differential_arithmetic_math_and_logic() {
    let mut g = Graph::new();
    let a = g.val(3.5);
    let b = g.val(-2.25);
    let c = g.val(0.35);
    let d = g.val(10.0);
    let e = g.val(20.0);

    let two = g.val(2.0);
    let one_five = g.val(1.5);
    let fifteen = g.val(15.0);
    let twenty_five = g.val(25.0);
    let zero = g.val(0.0);
    let hundred = g.val(100.0);
    let twelve_five = g.val(12.5);
    let fifty = g.val(50.0);
    let ninety = g.val(90.0);
    let pi = g.val(std::f64::consts::PI);

    let entries = vec![
        ("Add", g.call("Add", &[a, b, c])),
        ("Subtract", g.call("Subtract", &[a, b, c])),
        ("Multiply", g.call("Multiply", &[a, b, c])),
        ("Divide", g.call("Divide", &[a, b])),
        ("Mod", g.call("Mod", &[b, a])),
        ("Rem", g.call("Rem", &[b, a])),
        ("Power", g.call("Power", &[a, two])),
        ("Negate", g.call("Negate", &[b])),
        ("Abs", g.call("Abs", &[b])),
        ("Min", g.call("Min", &[a, b])),
        ("Max", g.call("Max", &[a, b])),
        ("Clamp", g.call("Clamp", &[a, c, d])),
        ("Lerp", g.call("Lerp", &[d, e, c])),
        ("LerpClamped", g.call("LerpClamped", &[d, e, one_five])),
        ("Unlerp", g.call("Unlerp", &[d, e, fifteen])),
        (
            "UnlerpClamped",
            g.call("UnlerpClamped", &[d, e, twenty_five]),
        ),
        (
            "Remap",
            g.call("Remap", &[d, e, zero, hundred, twelve_five]),
        ),
        (
            "RemapClamped",
            g.call("RemapClamped", &[d, e, zero, hundred, fifty]),
        ),
        ("Floor", g.call("Floor", &[b])),
        ("Ceil", g.call("Ceil", &[b])),
        ("Round", g.call("Round", &[a])),
        ("Trunc", g.call("Trunc", &[b])),
        ("Frac", g.call("Frac", &[b])),
        ("Sign", g.call("Sign", &[b])),
        ("Sin", g.call("Sin", &[c])),
        ("Cos", g.call("Cos", &[c])),
        ("Tan", g.call("Tan", &[c])),
        ("Arcsin", g.call("Arcsin", &[c])),
        ("Arccos", g.call("Arccos", &[c])),
        ("Arctan", g.call("Arctan", &[a])),
        ("Arctan2", g.call("Arctan2", &[a, b])),
        ("Sinh", g.call("Sinh", &[c])),
        ("Cosh", g.call("Cosh", &[c])),
        ("Tanh", g.call("Tanh", &[c])),
        ("Log", g.call("Log", &[a])),
        ("Radian", g.call("Radian", &[ninety])),
        ("Degree", g.call("Degree", &[pi])),
        ("Equal", g.call("Equal", &[a, a])),
        ("NotEqual", g.call("NotEqual", &[a, b])),
        ("Greater", g.call("Greater", &[a, b])),
        ("GreaterOr", g.call("GreaterOr", &[a, a])),
        ("Less", g.call("Less", &[b, a])),
        ("LessOr", g.call("LessOr", &[b, b])),
        ("Not", g.call("Not", &[zero])),
        ("And", g.call("And", &[a, b, c])),
        ("Or", g.call("Or", &[zero, b, c])),
    ];

    for (name, entry) in entries {
        assert_parity_with_memory(&g.nodes, entry, &[], &[], name);
    }
}

#[test]
fn differential_memory_blocks_4000_5000_10000_and_boundary_slots() {
    for &block in &[4000_i64, 5000, 10000] {
        for &slot in &[0_usize, 15, 4095, 4096] {
            let mut g = Graph::new();
            let b = g.val(block as f64);
            let s = g.val(slot as f64);
            let v1 = g.val(42.5);
            let v2 = g.val(7.25);

            let set_n = g.call("Set", &[b, s, v1]);
            let add_n = g.call("SetAdd", &[b, s, v2]);
            let inc_pre = g.call("IncrementPre", &[b, s]);
            let inc_post = g.call("IncrementPost", &[b, s]);
            let dec_pre = g.call("DecrementPre", &[b, s]);
            let dec_post = g.call("DecrementPost", &[b, s]);
            let get_n = g.call("Get", &[b, s]);
            let seq = g.call(
                "Execute",
                &[set_n, add_n, inc_pre, inc_post, dec_pre, dec_post, get_n],
            );

            assert_parity_with_memory(
                &g.nodes,
                seq,
                &[],
                &[(block, slot)],
                &format!("block={block} slot={slot}"),
            );
        }
    }
}

#[test]
fn differential_shifted_and_pointed_memory_ops() {
    let mut g = Graph::new();
    let b10000 = g.val(10000.0);
    let b4000 = g.val(4000.0);
    let x = g.val(2.0);
    let y = g.val(3.0);
    let stride = g.val(5.0); // slot = 17
    let val = g.val(11.0);
    let four = g.val(4.0);
    let set_sh = g.call("SetShifted", &[b10000, x, y, stride, val]);
    let add_sh = g.call("SetAddShifted", &[b10000, x, y, stride, four]);
    let inc_sh = g.call("IncrementPostShifted", &[b10000, x, y, stride]);
    let get_sh = g.call("GetShifted", &[b10000, x, y, stride]);

    // Pointer at (10000, 10) -> (4000, 5), offset 2 => target (4000, 7)
    let p_idx = g.val(10.0);
    let p_idx_1 = g.val(11.0);
    let p_off = g.val(2.0);
    let five = g.val(5.0);
    let nineteen = g.val(19.0);
    let two = g.val(2.0);
    let setup_b = g.call("Set", &[b10000, p_idx, b4000]);
    let setup_i = g.call("Set", &[b10000, p_idx_1, five]);
    let set_pt = g.call("SetPointed", &[b10000, p_idx, p_off, nineteen]);
    let mul_pt = g.call("SetMultiplyPointed", &[b10000, p_idx, p_off, two]);
    let inc_pt = g.call("IncrementPrePointed", &[b10000, p_idx, p_off]);
    let get_pt = g.call("GetPointed", &[b10000, p_idx, p_off]);

    let seq = g.call(
        "Execute",
        &[
            set_sh, add_sh, inc_sh, get_sh, setup_b, setup_i, set_pt, mul_pt, inc_pt, get_pt,
        ],
    );
    assert_parity_with_memory(
        &g.nodes,
        seq,
        &[],
        &[(10000, 17), (10000, 10), (10000, 11), (4000, 7)],
        "shifted_and_pointed",
    );
}

#[test]
fn differential_control_flow_suite() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let limit = g.val(4.0);
    let get_s0_a = g.call("Get", &[blk, s0]);
    let get_s0_b = g.call("Get", &[blk, s0]);
    let cond = g.call("Less", &[get_s0_a, limit]);
    let add_s1 = g.call("SetAdd", &[blk, s1, get_s0_b]);
    let inc_s0 = g.call("IncrementPost", &[blk, s0]);
    let step = g.call("Execute", &[add_s1, inc_s0]);
    let loop_n = g.call("While", &[cond, step]);
    let get_s1 = g.call("Get", &[blk, s1]);
    let v10 = g.val(10.0);
    let v20 = g.val(20.0);
    let v30 = g.val(30.0);
    let sw = g.call("SwitchIntegerWithDefault", &[get_s1, v10, v20, v30]);
    let one = g.val(1.0);
    let v77 = g.val(77.0);
    let v99 = g.val(99.0);
    let brk = g.call("Break", &[one, v77]);
    let body = g.call("Execute", &[loop_n, sw, brk, v99]);
    let blk_n = g.call("Block", &[body]);
    assert_parity_with_memory(
        &g.nodes,
        blk_n,
        &[],
        &[(10000, 0), (10000, 1)],
        "control_flow",
    );
}
