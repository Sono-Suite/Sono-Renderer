//! Lifecycle, memory policy, effect order, malformed graphs and numeric edge cases (section 4, continued).

use super::*;

#[test]
fn ref_vm_enforced_memory_policy_and_checkpoint_restore() {
    let mut g = Graph::new();
    let rom_blk = g.val(3000.0);
    let ent_blk = g.val(4000.0);
    let tmp_blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s_oob = g.val(4096.0);
    let v5 = g.val(5.0);
    let w_rom = g.call("Set", &[rom_blk, s0, v5]);
    let w_ent = g.call("Set", &[ent_blk, s0, v5]);
    let w_tmp_oob = g.call("Set", &[tmp_blk, s_oob, v5]);

    let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::UpdateSpawn);
    // Denied Set writes are silent skips per 1.1.5 (returns the value, memory unchanged).
    assert_eq!(vm.execute(w_rom).unwrap(), 5.0);
    assert_eq!(vm.execute(w_ent).unwrap(), 5.0);
    assert_eq!(vm.memory.get(&(3000, 0)), None);
    assert_eq!(vm.memory.get(&(4000, 0)), None);
    // A write past the last Temporary Memory slot is skipped like a denied one.
    assert_eq!(vm.execute(w_tmp_oob), Ok(5.0));
    assert!(vm.memory.is_empty());

    // Checkpoint & restore across UpdateParallel write.
    let mut vm2 = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::UpdateParallel);
    let snap = vm2.checkpoint();
    assert_eq!(vm2.execute(w_ent).unwrap(), 5.0);
    assert_eq!(vm2.memory.get(&(4000, 0)), Some(&5.0));
    vm2.restore(snap);
    assert_eq!(vm2.memory.get(&(4000, 0)), None);
}

#[test]
fn ref_vm_draw_optional_z_arity_and_corner_depths() {
    // At least eleven operands; missing z2-z4 are 0 and operands after the 14th are
    // ignored. Fourteen operands: z2, z3, z4 map to TL, TR, BR respectively.
    {
        let count = 10usize;
        let mut g = Graph::new();
        let vals: Vec<usize> = (0..count).map(|i| g.val(i as f64)).collect();
        let entry = g.call("Draw", &vals);
        assert!(
            RefVm::new(&g.nodes).execute(entry).is_err(),
            "Draw with {count} args"
        );
    }
    let mut g = Graph::new();
    let vals: Vec<usize> = (0..14).map(|i| g.val(i as f64)).collect();
    let entry = g.call("Draw", &vals);
    let mut vm = RefVm::new(&g.nodes);
    vm.skin_sprites.insert(0);
    assert_eq!(vm.execute(entry).unwrap(), 0.0);
    match &vm.effects[0] {
        RefEffect::Draw {
            sprite_id,
            z,
            alpha,
            ..
        } => {
            assert_eq!(*sprite_id, 0.0);
            assert_eq!(*z, [9.0, 11.0, 12.0, 13.0]);
            assert_eq!(*alpha, 10.0);
        }
        other => panic!("unexpected effect {other:?}"),
    }
    let mut g = Graph::new();
    let vals: Vec<usize> = (0..11).map(|i| g.val(i as f64)).collect();
    let entry = g.call("Draw", &vals);
    let mut vm = RefVm::new(&g.nodes);
    vm.skin_sprites.insert(0);
    vm.execute(entry).unwrap();
    match &vm.effects[0] {
        RefEffect::Draw { z, .. } => assert_eq!(*z, [9.0, 0.0, 0.0, 0.0]),
        other => panic!("unexpected effect {other:?}"),
    }
}

#[test]
fn ref_vm_deterministic_external_effect_recording() {
    let mut g = Graph::new();
    let sprite = g.val(12.0);
    let z = g.val(1.0);
    let alpha = g.val(0.8);
    let c0 = g.val(0.0);
    let c1 = g.val(1.0);
    let draw = g.call("Draw", &[sprite, c0, c0, c0, c1, c1, c1, c1, c0, z, alpha]);
    let play = g.call("Play", &[sprite, c0]);
    let play_s = g.call("PlayScheduled", &[sprite, z, c0]);
    let spawn = g.call("Spawn", &[c1, alpha, z]);
    let seq = g.call("Execute", &[draw, play, play_s, spawn]);

    let mut vm = RefVm::new(&g.nodes);
    vm.skin_sprites.insert(12);
    vm.effect_clips.insert(12);
    assert_eq!(vm.execute(seq).unwrap(), 0.0);
    assert!(vm
        .effects
        .iter()
        .any(|e| matches!(e, RefEffect::Draw { sprite_id, .. } if *sprite_id == 12.0)));
    // Watch ignores an immediate Play.
    assert!(!vm.effects.iter().any(|e| matches!(
        e,
        RefEffect::Play {
            scheduled_time: None,
            ..
        }
    )));
    assert!(vm
        .effects
        .iter()
        .any(|e| matches!(e, RefEffect::Play { scheduled_time: Some(t), .. } if *t == 1.0)));
    assert!(vm.effects.iter().any(|e| matches!(e, RefEffect::Spawn { archetype_id, data } if *archetype_id == 1.0 && data.len() == 2)));
}

#[test]
fn ref_vm_lifecycle_denied_writes_are_silent_skips_per_1_1_5() {
    let mut g = Graph::new();
    let rom_blk = g.val(3000.0);
    // Entity Data: write denied outside preprocess, read permitted in this stage by both
    // official sources. (Entity Memory at updateSpawn has a disputed read permission.)
    let ent_blk = g.val(4001.0);
    let tmp_blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let s2 = g.val(2.0);
    let v5 = g.val(5.0);
    let ptr_slot = g.val(10.0);
    let ptr_off = g.val(1.0);

    // Direct writes
    let w_direct = g.call("Set", &[ent_blk, s0, v5]);
    let w_direct_add = g.call("SetAdd", &[rom_blk, s0, v5]);
    // Shifted writes
    let w_shifted = g.call("SetShifted", &[ent_blk, s1, s1, s2, v5]);
    let w_shifted_mul = g.call("SetMultiplyShifted", &[rom_blk, s0, s1, s2, v5]);
    // Pointed writes (pointer stored in writable temp block 10000)
    let w_pointed = g.call("SetPointed", &[tmp_blk, ptr_slot, ptr_off, v5]);
    let w_pointed_sub = g.call("SetSubtractPointed", &[tmp_blk, ptr_slot, ptr_off, v5]);
    // Counter ops (direct, shifted, pointed)
    let inc_pre = g.call("IncrementPre", &[ent_blk, s0]);
    let dec_post = g.call("DecrementPost", &[rom_blk, s0]);
    let inc_sh = g.call("IncrementPostShifted", &[ent_blk, s0, s1, s2]);
    let dec_sh = g.call("DecrementPreShifted", &[rom_blk, s0, s1, s2]);
    let inc_pt = g.call("IncrementPrePointed", &[tmp_blk, ptr_slot, ptr_off]);
    let dec_pt = g.call("DecrementPostPointed", &[tmp_blk, ptr_slot, ptr_off]);

    let mut vm = RefVm::new(&g.nodes).with_lifecycle_stage(RefStage::UpdateParallel);
    vm.set_mem(TEMP_BLOCK, 10, 4001.0);
    vm.set_mem(TEMP_BLOCK, 11, 2.0);

    for (name, entry) in [
        ("Set", w_direct),
        ("SetAdd", w_direct_add),
        ("SetShifted", w_shifted),
        ("SetMultiplyShifted", w_shifted_mul),
        ("SetPointed", w_pointed),
        ("SetSubtractPointed", w_pointed_sub),
        ("IncrementPre", inc_pre),
        ("DecrementPost", dec_post),
        ("IncrementPostShifted", inc_sh),
        ("DecrementPreShifted", dec_sh),
        ("IncrementPrePointed", inc_pt),
        ("DecrementPostPointed", dec_pt),
    ] {
        // Sonolus v1.1.5 Set.Execute: a denied write is skipped silently; no error.
        let value = vm
            .execute(entry)
            .unwrap_or_else(|e| panic!("{name} must not raise on a denied write: {e}"));
        assert!(value.is_finite(), "{name} returned {value}");
        if name == "Set" {
            assert_eq!(
                value, 5.0,
                "Set yields the assigned value even when skipped"
            );
        }
        if name == "SetAdd" {
            assert_eq!(value, 5.0, "SetAdd yields old + rhs even when skipped");
        }
    }
    assert_eq!(vm.memory.get(&(4001, 0)), None);
    assert_eq!(vm.memory.get(&(4001, 3)), None);
    assert_eq!(vm.memory.get(&(3000, 0)), None);
    assert!(!vm.effects.iter().any(|e| matches!(
        e,
        RefEffect::MemoryWrite { block, .. } if *block == 3000 || *block == 4001
    )));
}

#[test]
fn differential_nan_inf_signed_zero_graphs() {
    let mut g = Graph::new();
    let zero = g.val(0.0);
    let neg_zero = g.val(-0.0);
    let one = g.val(1.0);
    let neg_one = g.val(-1.0);
    let two = g.val(2.0);
    let neg_two_five = g.val(-2.5);
    let pos_sub = g.val(f64::from(f32::from_bits(1)));
    let neg_sub = g.val(-f64::from(f32::from_bits(1)));

    // Construct NaN, +Inf, -Inf via IEEE-754 operations (JSON has no NaN/Inf literals).
    let nan = g.call("Divide", &[zero, zero]);
    let pos_inf = g.call("Divide", &[one, zero]);
    let neg_inf = g.call("Divide", &[neg_one, zero]);

    let specials = [
        ("nan", nan),
        ("pos_inf", pos_inf),
        ("neg_inf", neg_inf),
        ("neg_zero", neg_zero),
        ("pos_zero", zero),
        ("pos_sub", pos_sub),
        ("neg_sub", neg_sub),
    ];

    for (name, v) in specials {
        for op in [
            "Negate", "Abs", "Not", "Floor", "Ceil", "Round", "Trunc", "Frac", "Sign",
        ] {
            let entry = g.call(op, &[v]);
            assert_parity_with_memory(&g.nodes, entry, &[], &[], &format!("{op}({name})"));
        }
        let clamp_n = g.call("Clamp", &[v, neg_one, one]);
        assert_parity_with_memory(&g.nodes, clamp_n, &[], &[], &format!("Clamp({name},-1,1)"));
        let clamp_neg_zero = g.call("Clamp", &[v, neg_zero, one]);
        assert_parity_with_memory(
            &g.nodes,
            clamp_neg_zero,
            &[],
            &[],
            &format!("Clamp({name},-0.0,1)"),
        );
    }

    let pairs = [
        ("nan", nan, "one", one),
        ("one", one, "nan", nan),
        ("nan", nan, "nan", nan),
        ("pos_inf", pos_inf, "neg_inf", neg_inf),
        ("pos_inf", pos_inf, "zero", zero),
        ("neg_inf", neg_inf, "pos_inf", pos_inf),
        ("pos_inf", pos_inf, "pos_inf", pos_inf),
        ("neg_zero", neg_zero, "pos_zero", zero),
        ("pos_zero", zero, "neg_zero", neg_zero),
        ("neg_zero", neg_zero, "neg_zero", neg_zero),
        ("pos_sub", pos_sub, "neg_sub", neg_sub),
        ("neg_sub", neg_sub, "two", two),
        ("neg_two_five", neg_two_five, "neg_zero", neg_zero),
    ];

    for (an, a, bn, b) in pairs {
        for op in [
            "Add",
            "Subtract",
            "Multiply",
            "Divide",
            "Mod",
            "Rem",
            "Min",
            "Max",
            "Equal",
            "NotEqual",
            "Greater",
            "GreaterOr",
            "Less",
            "LessOr",
            "And",
            "Or",
        ] {
            let entry = g.call(op, &[a, b]);
            assert_parity_with_memory(&g.nodes, entry, &[], &[], &format!("{op}({an},{bn})"));
        }
    }
}

#[test]
fn ref_vm_rejects_malformed_and_cyclic_graphs() {
    // 1. Cyclic node graph (node 0 -> node 0)
    let cyclic = vec![EngineNode {
        func: Some("Negate".to_owned()),
        args: vec![json!(0)],
        value: None,
        extra: BTreeMap::new(),
    }];
    let mut vm_cyclic = RefVm::new(&cyclic).with_max_evaluations(32);
    let err = vm_cyclic.execute(0).unwrap_err();
    assert!(
        err.contains("evaluation limit") || err.contains("recursion limit"),
        "unexpected cyclic error: {err}"
    );

    // 2. Out-of-bounds node index
    let oob = vec![EngineNode {
        func: Some("Negate".to_owned()),
        args: vec![json!(99)],
        value: None,
        extra: BTreeMap::new(),
    }];
    let mut vm_oob = RefVm::new(&oob);
    let err = vm_oob.execute(0).unwrap_err();
    assert!(err.contains("out of bounds"), "unexpected oob error: {err}");

    // 3. Non-integer argument
    let non_int = vec![EngineNode {
        func: Some("Negate".to_owned()),
        args: vec![json!(1.5)],
        value: None,
        extra: BTreeMap::new(),
    }];
    let mut vm_non_int = RefVm::new(&non_int);
    let err = vm_non_int.execute(0).unwrap_err();
    assert!(
        err.contains("not a node index"),
        "unexpected non-integer arg error: {err}"
    );

    // 4. Node missing both value and func
    let empty_node = vec![EngineNode {
        func: None,
        args: Vec::new(),
        value: None,
        extra: BTreeMap::new(),
    }];
    let mut vm_empty = RefVm::new(&empty_node);
    let err = vm_empty.execute(0).unwrap_err();
    assert!(
        err.contains("neither value nor func"),
        "unexpected empty node error: {err}"
    );

    // 5. max_depth exhaustion via deep acyclic chain
    let mut g = Graph::new();
    let mut cur = g.val(1.0);
    for _ in 0..=32 {
        cur = g.call("Negate", &[cur]);
    }
    let mut vm_depth = RefVm::new(&g.nodes).with_max_depth(32);
    let err = vm_depth.execute(cur).unwrap_err();
    assert!(
        err.contains("recursion limit"),
        "unexpected max_depth error: {err}"
    );
}

#[test]
fn ref_vm_break_unwind_clears_signal_for_subsequent_calls() {
    let mut g = Graph::new();
    let one = g.val(1.0);
    let two = g.val(2.0);
    let v42 = g.val(42.0);
    let v99 = g.val(99.0);
    let v7 = g.val(7.0);

    // Multi-level Break(2, 42) inside Block(Block(Execute(Break(2, 42), 99))).
    let brk2 = g.call("Break", &[two, v42]);
    let inner_seq = g.call("Execute", &[brk2, v99]);
    let inner_blk = g.call("Block", &[inner_seq]);
    let outer_blk = g.call("Block", &[inner_blk]);

    // Unmatched Break(1, 7) outside any Block.
    let unmatched = g.call("Break", &[one, v7]);

    // Clean follow-up Block returning 99.
    let clean_blk = g.call("Block", &[v99]);

    let mut vm = RefVm::new(&g.nodes);
    assert_eq!(vm.execute(outer_blk).unwrap(), 42.0);
    assert_eq!(vm.break_signal, None);
    assert_eq!(vm.block_depth, 0);
    assert_eq!(vm.execute(clean_blk).unwrap(), 99.0);
    assert_eq!(vm.break_signal, None);

    // A Break with no Block to leave does nothing and yields its value (1.1.5).
    assert_eq!(vm.execute(unmatched).unwrap(), 7.0);
    assert_eq!(vm.break_signal, None);
    assert_eq!(vm.block_depth, 0);
    assert_eq!(vm.execute(clean_blk).unwrap(), 99.0);
    assert_eq!(vm.execute(v7).unwrap(), 7.0);
}

#[test]
fn ref_vm_records_exact_read_write_side_effect_order() {
    let mut g = Graph::new();
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let s1 = g.val(1.0);
    let s2 = g.val(2.0);
    let s3 = g.val(3.0);
    let two = g.val(2.0);

    // Build all nodes before borrowing `g.nodes` for `RefVm`.
    let g0 = g.call("Get", &[blk, s0]);
    let g1 = g.call("Get", &[blk, s1]);
    let add_n = g.call("Add", &[g0, g1]);
    let g1_b = g.call("Get", &[blk, s1]);
    let set_add = g.call("SetAdd", &[blk, s0, g1_b]);
    let inc_pre = g.call("IncrementPre", &[blk, s0]);
    let inc_post = g.call("IncrementPost", &[blk, s0]);
    let copy_n = g.call("Copy", &[blk, s0, blk, s2, two]);
    let _ = s3;

    // 1. Add(Get(0), Get(1)): reads slot 0 then slot 1.
    let mut vm = RefVm::new(&g.nodes);
    vm.set_mem(10000, 0, 10.0);
    vm.set_mem(10000, 1, 20.0);
    assert_eq!(vm.execute(add_n).unwrap(), 30.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 10.0,
            },
            RefEffect::MemoryRead {
                block: 10000,
                slot: 1,
                value: 20.0,
            },
        ]
    );

    // 2. SetAdd(10000, 0, Get(1)): reads rhs slot 1, then target slot 0, then writes slot 0.
    assert_eq!(vm.execute(set_add).unwrap(), 30.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 1,
                value: 20.0,
            },
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 10.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 0,
                old: 10.0,
                new: 30.0,
            },
        ]
    );

    // 3. IncrementPre(10000, 0): reads 30, writes 31, returns 30.
    assert_eq!(vm.execute(inc_pre).unwrap(), 30.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 30.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 0,
                old: 30.0,
                new: 31.0,
            },
        ]
    );

    // 4. IncrementPost(10000, 0): reads 31, writes 32, returns 32.
    assert_eq!(vm.execute(inc_post).unwrap(), 32.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 31.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 0,
                old: 31.0,
                new: 32.0,
            },
        ]
    );

    // 5. Copy(10000, 0, 10000, 2, 2): copies like a move, here from the last slot down.
    assert_eq!(vm.execute(copy_n).unwrap(), 0.0);
    assert_eq!(
        vm.effects,
        vec![
            RefEffect::MemoryRead {
                block: 10000,
                slot: 1,
                value: 20.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 3,
                old: 0.0,
                new: 20.0,
            },
            RefEffect::MemoryRead {
                block: 10000,
                slot: 0,
                value: 32.0,
            },
            RefEffect::MemoryWrite {
                block: 10000,
                slot: 2,
                old: 0.0,
                new: 32.0,
            },
        ]
    );
}

#[test]
fn differential_subnormals_and_boundary_conversions() {
    let mut g = Graph::new();
    let min_pos = g.val(f64::from(f32::MIN_POSITIVE));
    let half_min_pos = g.val(f64::from(f32::MIN_POSITIVE) / 2.0);
    let neg_min_pos = g.val(-f64::from(f32::MIN_POSITIVE));
    let f32_max = g.val(f64::from(f32::MAX));
    let neg_f32_max = g.val(-f64::from(f32::MAX));
    let two = g.val(2.0);
    let zero = g.val(0.0);
    let one = g.val(1.0);
    let neg_one = g.val(-1.0);

    let subnormal_div = g.call("Divide", &[min_pos, two]);
    let pos_overflow = g.call("Multiply", &[f32_max, two]);
    let neg_overflow = g.call("Multiply", &[neg_f32_max, two]);
    let pos_div_zero = g.call("Divide", &[one, zero]);
    let neg_div_zero = g.call("Divide", &[neg_one, zero]);
    let zero_div_zero = g.call("Divide", &[zero, zero]);

    for (label, entry) in [
        ("f32::MIN_POSITIVE", min_pos),
        ("f32::MIN_POSITIVE / 2.0 literal", half_min_pos),
        ("-f32::MIN_POSITIVE", neg_min_pos),
        ("Divide(MIN_POSITIVE, 2.0)", subnormal_div),
        ("overflow +Inf", pos_overflow),
        ("overflow -Inf", neg_overflow),
        ("1 / 0", pos_div_zero),
        ("-1 / 0", neg_div_zero),
        ("0 / 0", zero_div_zero),
    ] {
        assert_parity_with_memory(&g.nodes, entry, &[], &[], label);
        for op in ["Negate", "Abs", "Sign", "Not"] {
            let n = g.call(op, &[entry]);
            assert_parity_with_memory(&g.nodes, n, &[], &[], &format!("{op}({label})"));
        }
    }

    // Subnormal stored to memory and read back.
    let blk = g.val(10000.0);
    let s0 = g.val(0.0);
    let store = g.call("Set", &[blk, s0, subnormal_div]);
    let load = g.call("Get", &[blk, s0]);
    let roundtrip = g.call("Execute", &[store, load]);
    assert_parity_with_memory(
        &g.nodes,
        roundtrip,
        &[],
        &[(10000, 0)],
        "subnormal memory roundtrip",
    );
}
