//! Expanded Sonolus 1.1.5 families (section 4): Judge, Copy, Stream, Ease*, Stack round trips.

use super::*;

// =========================================================================
// 4. Expanded Sonolus 1.1.5 families (Judge, Copy, Ease*, Stack*, Effects)
// =========================================================================

#[test]
fn differential_judge_and_judge_simple() {
    let mut g = Graph::new();
    let t_src = g.val(1.02);
    let t_dst = g.val(1.0);
    let n05 = g.val(-0.05);
    let p05 = g.val(0.05);
    let n10 = g.val(-0.10);
    let p10 = g.val(0.10);
    let n15 = g.val(-0.15);
    let p15 = g.val(0.15);
    let t_miss = g.val(1.50);

    let j_perf = g.call("Judge", &[t_src, t_dst, n05, p05, n10, p10, n15, p15]);
    let j_miss = g.call("Judge", &[t_miss, t_dst, n05, p05, n10, p10, n15, p15]);
    let t_great = g.val(1.08);
    let t_good = g.val(1.13);
    let js_perf = g.call("JudgeSimple", &[t_src, t_dst, p05, p10, p15]);
    let js_great = g.call("JudgeSimple", &[t_great, t_dst, p05, p10, p15]);
    let js_good = g.call("JudgeSimple", &[t_good, t_dst, p05, p10, p15]);
    let js_miss = g.call("JudgeSimple", &[t_miss, t_dst, p05, p10, p15]);

    for (name, entry) in [
        ("Judge perfect", j_perf),
        ("Judge miss", j_miss),
        ("JudgeSimple perfect", js_perf),
        ("JudgeSimple great", js_great),
        ("JudgeSimple good", js_good),
        ("JudgeSimple miss", js_miss),
    ] {
        assert_parity_with_memory(&g.nodes, entry, &[], &[], name);
    }
}

#[test]
fn differential_copy_overlapping_both_directions() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let s2 = g.val(2.0);
    let three = g.val(3.0);

    let copy_fwd = g.call("Copy", &[blk, s0, blk, s1, three]);
    let copy_bwd = g.call("Copy", &[blk, s2, blk, s0, three]);
    let init = vec![
        (10000, 0, 10.0),
        (10000, 1, 20.0),
        (10000, 2, 30.0),
        (10000, 3, 40.0),
        (10000, 4, 50.0),
    ];
    let watched: Vec<(i64, usize)> = (0..6).map(|s| (10000, s)).collect();
    assert_parity_with_memory(&g.nodes, copy_fwd, &init, &watched, "Copy forward overlap");
    assert_parity_with_memory(&g.nodes, copy_bwd, &init, &watched, "Copy backward overlap");
}

#[test]
fn differential_stream_set_export_value_debug_and_has_resources() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let id = g.val(7.0);
    let key = g.val(1.5);
    let v9 = g.val(9.0);
    let v12 = g.val(12.0);
    let write0 = g.call("Set", &[blk, s0, v9]);
    let write1 = g.call("Set", &[blk, s1, v12]);
    let ss = g.call("StreamSet", &[id, key, write0]);
    let ev = g.call("ExportValue", &[id, write1]);
    let dbg_log = g.call("DebugLog", &[v9]);
    let dbg_pause = g.call("DebugPause", &[]);
    let has_skin = g.call("HasSkinSprite", &[id]);
    let has_clip = g.call("HasEffectClip", &[id]);
    let has_part = g.call("HasParticleEffect", &[id]);
    let seq = g.call(
        "Execute",
        &[ss, ev, dbg_log, dbg_pause, has_skin, has_clip, has_part],
    );

    let (_, effects) = assert_parity_with_memory(
        &g.nodes,
        seq,
        &[],
        &[(10000, 0), (10000, 1)],
        "stream_export_dbg",
    );
    assert!(effects
        .iter()
        .any(|e| matches!(e, RefEffect::DebugLog { value } if *value == 9.0)));
    assert!(effects.iter().any(|e| matches!(e, RefEffect::DebugPause)));
}

#[test]
fn differential_all_36_ease_curves() {
    pub(crate) const DIRECTIONS: &[&str] = &["In", "Out", "InOut", "OutIn"];
    pub(crate) const FAMILIES: &[&str] = &[
        "Sine", "Quad", "Cubic", "Quart", "Quint", "Expo", "Circ", "Back", "Elastic",
    ];
    pub(crate) const XS: &[f64] = &[0.0, 0.25, 0.5, 0.75, 1.0];

    for dir in DIRECTIONS {
        for fam in FAMILIES {
            let name = format!("Ease{dir}{fam}");
            for &x in XS {
                let mut g = Graph::new();
                let xv = g.val(x);
                let n = g.call(&name, &[xv]);
                assert_parity_with_memory(&g.nodes, n, &[], &[], &format!("{name}({x})"));
            }
        }
    }
}

#[test]
fn differential_stack_lifecycle_round_trip() {
    let mut g = Graph::new();
    let two = g.val(2.0);
    let zero = g.val(0.0);
    let one = g.val(1.0);
    let v11 = g.val(11.0);
    let v22 = g.val(22.0);
    let v33 = g.val(33.0);

    let init = g.call("StackInit", &[]);
    let enter = g.call("StackEnter", &[two]);
    let set_f1 = g.call("StackSetFrame", &[one, v11]);
    let set_f2 = g.call("StackSetFrame", &[two, v22]);
    let push = g.call("StackPush", &[v33]);
    let pop = g.call("StackPop", &[]);
    let get_f1 = g.call("StackGetFrame", &[one]);
    let get_f2 = g.call("StackGetFrame", &[two]);
    let leave = g.call("StackLeave", &[]);
    let get_sp = g.call("StackGetPointer", &[]);
    let get_fp = g.call("StackGetFramePointer", &[]);
    let sum_a = g.call("Add", &[pop, get_f1]);
    let sum_b = g.call("Add", &[sum_a, get_f2]);
    let sum_c = g.call("Add", &[sum_b, get_sp]);
    let sum_d = g.call("Add", &[sum_c, get_fp]);
    let seq = g.call(
        "Execute",
        &[init, enter, set_f1, set_f2, push, sum_d, leave],
    );
    let _ = zero;

    assert_parity_with_memory(
        &g.nodes,
        seq,
        &[],
        &[(10000, STACK_FP_SLOT), (10000, STACK_SP_SLOT)],
        "stack_lifecycle",
    );
}
